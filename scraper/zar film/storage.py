"""Private, portable catalog store. This never edits an EXOBOX database."""
import hashlib
import io
import json
import os
import re
from pathlib import Path
import sqlite3
import tempfile
from urllib.parse import unquote, urlsplit
from zipfile import ZipFile

from PIL import Image, ImageOps

from plugins import zarfilm as zf

MB = 1024 * 1024


def dump(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), allow_nan=False)


def atomic(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        name = Path(tmp.name)
        try:
            tmp.write(data)
            tmp.flush()
            os.fsync(tmp.fileno())
        except BaseException:
            tmp.close()
            name.unlink(missing_ok=True)
            raise
    try:
        os.replace(name, path)
    finally:
        name.unlink(missing_ok=True)


class Store:
    def __init__(self, root):
        self.root = Path(root)
        self.root.mkdir(exist_ok=True, parents=True)
        self.db = sqlite3.connect(self.root / "zarfilm.sqlite3", timeout=10)
        self.db.row_factory = sqlite3.Row
        self.db.executescript("""
        PRAGMA journal_mode=WAL;
        PRAGMA foreign_keys=ON;
        CREATE TABLE IF NOT EXISTS queue (
            url TEXT PRIMARY KEY, kind TEXT NOT NULL, modified TEXT NOT NULL,
            state TEXT NOT NULL DEFAULT 'pending', attempts INTEGER NOT NULL DEFAULT 0,
            reason TEXT NOT NULL DEFAULT '', checked TEXT);
        CREATE INDEX IF NOT EXISTS queue_by_state ON queue(state,kind);
        CREATE TABLE IF NOT EXISTS titles (
            url TEXT PRIMARY KEY, level TEXT NOT NULL, type TEXT NOT NULL,
            title_en TEXT, title_fa TEXT, year INTEGER, imdb_id TEXT,
            metadata TEXT NOT NULL, updated TEXT DEFAULT CURRENT_TIMESTAMP);
        CREATE INDEX IF NOT EXISTS by_imdb ON titles(imdb_id);
        CREATE INDEX IF NOT EXISTS by_year ON titles(type,year);
        CREATE TABLE IF NOT EXISTS assets (
            url TEXT REFERENCES titles(url), role TEXT NOT NULL, origin TEXT NOT NULL,
            source TEXT, status TEXT NOT NULL, file_path TEXT, bytes INTEGER, width INTEGER,
            height INTEGER, note TEXT, PRIMARY KEY(url,role,origin));
        CREATE INDEX IF NOT EXISTS asset_status ON assets(status);
        CREATE TABLE IF NOT EXISTS maps (
            url TEXT PRIMARY KEY, modified TEXT, state TEXT, found INTEGER, note TEXT);
        CREATE TABLE IF NOT EXISTS enrichment (
            url TEXT PRIMARY KEY REFERENCES titles(url), status TEXT, tmdb_id INTEGER,
            youtube TEXT, checked TEXT DEFAULT CURRENT_TIMESTAMP);
        CREATE VIEW IF NOT EXISTS possible_duplicates AS
            SELECT imdb_id,type,COUNT(*) AS n FROM titles WHERE imdb_id IS NOT NULL
            GROUP BY imdb_id,type HAVING COUNT(*)>1;
        """)

    def close(self):
        self.db.close()

    def queue(self, url, kind, modified=""):
        self.db.execute("""
        INSERT INTO queue(url,kind,modified) VALUES (?,?,?)
        ON CONFLICT(url) DO UPDATE SET modified=excluded.modified, state='pending', attempts=0,
            reason='' WHERE excluded.modified<>'' AND queue.modified<>excluded.modified
        """, (url, kind, modified))

    def mark(self, url, state, reason=""):
        self.db.execute("""UPDATE queue SET state=?,reason=?,attempts=attempts+1,
                           checked=CURRENT_TIMESTAMP WHERE url=?""", (state, reason, url))

    def put(self, row, level):
        url = row["url"]
        if level == "card":
            old = self.db.execute("SELECT level,metadata FROM titles WHERE url=?", (url,)).fetchone()
            if old:
                if old["level"] == "detail":
                    return
                prev = json.loads(old["metadata"])
                row = {**prev, **{k: v for k, v in row.items() if v}}
        self.db.execute("""
            INSERT INTO titles(url,level,type,title_en,title_fa,year,imdb_id,metadata)
            VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(url) DO UPDATE SET level=excluded.level,
            type=excluded.type,title_en=excluded.title_en,title_fa=excluded.title_fa,
            year=excluded.year,imdb_id=excluded.imdb_id,metadata=excluded.metadata,
            updated=CURRENT_TIMESTAMP
        """, (url, level, row["type"], row.get("title_en"), row.get("title_fa"), row.get("year"),
              row.get("imdb_id"), dump(row)))
        if level == "detail":
            for role in ("poster", "banner", "trailer"):
                src = row.get(role + "_url")
                if role == "trailer":
                    clips = row.get("trailers", [])
                    src = next((x["url"] for x in clips if x["kind"] == "direct"),
                               clips[0]["url"] if clips else "")
                self.db.execute("""
                INSERT INTO assets(url,role,origin,source,status) VALUES(?,?,'zarfilm',?,?)
                ON CONFLICT(url,role,origin) DO UPDATE SET source=excluded.source,
                status=excluded.status,file_path=NULL,bytes=NULL,width=NULL,height=NULL,note=NULL
                WHERE assets.source IS NOT excluded.source
                """, (url, role, src or "", "pending" if src else "not_listed"))

    def asset(self, url, role, origin, source, status, path=None, size=0, dims=(None, None), note=""):
        self.db.execute("INSERT OR REPLACE INTO assets VALUES(?,?,?,?,?,?,?,?,?,?)",
                        (url, role, origin, source, status, path, size, *dims, note))

    def filename(self, url, role, origin):
        digest = hashlib.sha256((url + "|" + origin).encode()).hexdigest()[:32]
        ext = "mp4" if role == "trailer" else "webp"
        return f"media/{role}s/{digest}.{ext}"

    def image(self, url, role, origin, source, raw, preview=False):
        if len(raw) > 18 * MB:
            raise ValueError("image_size")
        with Image.open(io.BytesIO(raw), formats=("JPEG", "PNG", "WEBP")) as img:
            if img.width * img.height > 32_000_000 or min(img.size) < 60:
                raise ValueError("image_dimensions")
            img.load()
            image = ImageOps.exif_transpose(img).convert("RGB")
            image.thumbnail((600, 900) if role == "poster" else (1280, 720), Image.Resampling.LANCZOS)
            out = io.BytesIO()
            image.save(out, format="WEBP", quality=89, method=5)
        raw = out.getvalue()
        with Image.open(io.BytesIO(raw)) as verify:
            verify.load()
            dims = verify.size
        path = self.filename(url, role, origin)
        atomic(self.root / path, raw)
        self.asset(url, role, origin, source, "preview" if preview else "ok", path, len(raw), dims)

    def audit(self):
        with self.db:
            for a in self.db.execute("SELECT * FROM assets WHERE status IN ('ok','preview')").fetchall():
                path = (self.root / a["file_path"]).resolve()
                if not path.is_relative_to(self.root.resolve()):
                    raise ValueError("invalid_path_in_store")
                try:
                    valid = path.is_file() and path.stat().st_size == a["bytes"]
                    if valid and a["role"] != "trailer":
                        with Image.open(path) as img:
                            img.load()
                            valid = img.size == (a["width"], a["height"])
                    elif valid:
                        from media import probe
                        probe(path)
                except (ValueError, OSError):
                    valid = False
                if not valid:
                    self.db.execute("""UPDATE assets SET status='failed',note='missing_or_invalid_file',
                        file_path=NULL WHERE url=? AND role=? AND origin=?""",
                        (a["url"], a["role"], a["origin"]))

    def export(self):
        def counts(table, keys):
            rows = self.db.execute(f"SELECT {keys},COUNT(*) FROM {table} GROUP BY {keys} ORDER BY {keys}")
            return {" / ".join(r[:-1]): r[-1] for r in rows}
        report = {"version": zf.VERSION, "titles": counts("titles", "level,type"),
                  "queue": counts("queue", "state"), "sitemaps": counts("maps", "state"),
                  "assets": counts("assets", "origin,role,status"), "tmdb": counts("enrichment", "status"),
                  "duplicate_imdb_groups": self.db.execute("SELECT COUNT(*) FROM possible_duplicates").fetchone()[0]}
        report["coverage"] = dict(self.db.execute("""
            SELECT COUNT(*) AS details, COUNT(imdb_id) AS with_imdb,
                COUNT(CASE WHEN json_array_length(metadata,'$.trailers')>0 THEN 1 END) AS with_trailer_link,
                COUNT(CASE WHEN EXISTS (SELECT 1 FROM assets a WHERE a.url=t.url
                    AND role='poster' AND status='ok') THEN 1 END) AS local_posters,
                COUNT(CASE WHEN EXISTS (SELECT 1 FROM assets a WHERE a.url=t.url
                    AND role='banner' AND status='ok') THEN 1 END) AS local_banners,
                COUNT(CASE WHEN EXISTS (SELECT 1 FROM assets a WHERE a.url=t.url
                    AND role='trailer' AND status='ok') THEN 1 END) AS local_trailers
            FROM titles t WHERE t.level='detail'
        """).fetchone())
        report["notes"] = dict(self.db.execute("""SELECT note, COUNT(*) FROM assets
            WHERE note IS NOT NULL AND note<>'' GROUP BY note ORDER BY note"""))
        for level, file in (("card", "cards.jsonl"), ("detail", "catalog.jsonl")):
            tmp = self.root / (file + ".part")
            with tmp.open("w", encoding="utf-8", newline="\n") as out:
                for t in self.db.execute("SELECT url,metadata FROM titles WHERE level=? ORDER BY url", (level,)):
                    record = json.loads(t["metadata"])
                    record["record_level"] = level
                    record["media"] = [dict(a) for a in self.db.execute(
                        "SELECT role,origin,source,status,file_path,bytes,width,height,note FROM assets WHERE url=? ORDER BY role,origin",
                        (t["url"],))]
                    extra = self.db.execute("SELECT status,tmdb_id,youtube FROM enrichment WHERE url=?", (t["url"],)).fetchone()
                    if extra:
                        record["tmdb_enrichment"] = dict(extra)
                    out.write(dump(record) + "\n")
            os.replace(tmp, self.root / file)
        atomic(self.root / "report.json", json.dumps(report, ensure_ascii=False, indent=2).encode())
        return report


def import_zip(store, path):
    """Read selected members without extraction or execution of saved scripts."""
    summary = {"html": 0, "ignored": 0, "detail": 0, "image_errors": 0}
    with ZipFile(path) as z:
        if len(z.infolist()) > 100_000 or sum(x.file_size for x in z.infolist()) > 2_000 * MB:
            raise ValueError("archive_limit")
        members = {x.filename: x for x in z.infolist() if not x.is_dir()}
        if len(members) != sum(not x.is_dir() for x in z.infolist()):
            raise ValueError("duplicate_zip_member")
        seen = set()

        def local_image(imgs, filename, url, role, preview):
            if (url, role, preview) in seen:
                return
            folder = filename.rpartition("/")[0]
            for img in imgs:
                src = urlsplit(zf.attr(img, "src"))
                if src.scheme or src.netloc or not src.path.startswith("./"):
                    continue
                rel = unquote(src.path[2:])
                if "_files/" not in rel or ".." in rel or "\\" in rel or rel.startswith("/"):
                    continue
                member = members.get((folder + "/" if folder else "") + rel)
                if member and 0 < member.file_size <= 18 * MB:
                    try:
                        store.image(url, role, "zip_preview" if preview else "zip", "", z.read(member), preview)
                        seen.add((url, role, preview))
                        return
                    except (ValueError, OSError, Image.DecompressionBombError):
                        summary["image_errors"] += 1

        for filename, member in members.items():
            if not filename.lower().endswith((".html", ".htm")):
                continue
            summary["html"] += 1
            if member.file_size > 8 * MB:
                summary["ignored"] += 1
                continue
            raw = z.read(member).decode("utf-8-sig", "replace")
            saved = zf.match(r"saved from url=\(\d+\)(https://[^\s<>]+)", raw[:1000])
            if saved and (not zf.site_url(saved) or re.search(r"^/(?:account|members?|cast|actor|dashboard)(?:/|$)", urlsplit(saved).path)):
                summary["ignored"] += 1
                continue
            doc = zf.page(raw)
            url = zf.site_url(zf.pick(doc.xpath('//link[@rel="canonical"]/@href')) or saved)
            if not url:
                summary["ignored"] += 1
                continue
            is_detail = zf.by_class(doc, "main_single") is not None or bool(zf.schema(doc))
            if not is_detail and urlsplit(url).path not in ("/", "/all-movie/", "/series/"):
                summary["ignored"] += 1
                continue
            with store.db:
                if is_detail:
                    row = zf.parse_detail(raw, url)
                    summary["detail"] += 1
                    store.put(row, "detail")
                    for role, imgs in zf.detail_images(doc).items():
                        local_image(imgs, filename, row["url"], role, False)
                for card, img, role in zf.cards(doc, url):
                    store.put(card, "card")
                    local_image([img], filename, card["url"], role, True)
    return summary
