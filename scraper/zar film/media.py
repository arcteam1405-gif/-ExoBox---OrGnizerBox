"""Public images and explicitly advertised short trailers. Never process full-title players."""
import json
import math
from pathlib import Path
import re
import shutil
import subprocess
from tempfile import TemporaryDirectory
from urllib.parse import urlsplit

from PIL import Image

from network import Skip, StopRun, validate_target
from plugins import zarfilm as zf
from storage import MB, atomic


def probe(path):
    if not shutil.which("ffprobe"):
        raise StopRun("ffprobe_not_installed")
    args = ["ffprobe", "-v", "error", "-protocol_whitelist", "file", "-f", "mov",
            "-select_streams", "v:0", "-show_entries", "stream=width,height:format=duration",
            "-of", "json", str(path)]
    try:
        data = json.loads(subprocess.run(args, check=True, capture_output=True, timeout=30).stdout)
        video = data["streams"][0]
        dims = int(video["width"]), int(video["height"])
        seconds = float(data["format"]["duration"])
        if not (math.isfinite(seconds) and 0 < seconds <= 300 and min(dims) > 0 and max(dims) <= 4096):
            raise ValueError("outside_trailer_bounds")
        return seconds, dims
    except (subprocess.SubprocessError, KeyError, IndexError, TypeError) as exc:
        raise ValueError("invalid_video") from exc


def convert_clip(raw):
    if raw[4:8] != b"ftyp":
        raise ValueError("not_mp4")
    with TemporaryDirectory() as temp:
        source, output = Path(temp) / "input.mp4", Path(temp) / "clip.mp4"
        source.write_bytes(raw)
        seconds, dims = probe(source)
        if len(raw) <= 8 * MB:
            return raw, dims
        if not shutil.which("ffmpeg"):
            raise Skip("ffmpeg_required")
        bitrate = min(2100, max(95, int(7.2 * MB * 8 / seconds / 1000) - 64))
        cmd = ["ffmpeg", "-v", "error", "-nostdin", "-protocol_whitelist", "file", "-f", "mov",
               "-i", str(source), "-map", "0:v:0", "-map", "0:a:0?", "-map_metadata", "-1",
               "-vf", r"scale=min(960\,iw):-2", "-c:v", "libx264", "-pix_fmt", "yuv420p",
               "-b:v", f"{bitrate}k", "-maxrate", f"{bitrate}k", "-bufsize", f"{2 * bitrate}k",
               "-threads", "2", "-c:a", "aac", "-b:a", "64k", "-movflags", "+faststart", str(output)]
        try:
            subprocess.run(cmd, check=True, capture_output=True, timeout=600)
        except subprocess.SubprocessError as exc:
            raise ValueError("transcode_failed") from exc
        actual, dims = probe(output)
        if abs(seconds - actual) > 1 or output.stat().st_size > 8 * MB:
            raise ValueError("duration_or_size_check_failed")
        return output.read_bytes(), dims


def trailer_url(reader, source):
    if zf.trailer_kind(source) == "direct":
        validate_target(source, "clip")
        return source
    if not re.fullmatch(r"/play/\d+/trailer/?", urlsplit(source).path):
        raise Skip("reference_only")
    doc = zf.page(reader.fetch(source, "player", 3 * MB))
    if re.search(r"خرید اشتراک|اشتراک تهیه|اشتراک ویژه لازم|وارد حساب", zf.text(doc)):
        raise Skip("subscription_or_signin_required")
    for raw in doc.xpath("//video/@src|//video/source/@src"):
        link = zf.absolute(raw, source)
        if link:
            try:
                validate_target(link, "clip")
                return link
            except Skip:
                continue
    raise Skip("no_explicit_public_trailer_mp4")


def handle_assets(store, reader, url, retry=False):
    for a in store.db.execute("SELECT * FROM assets WHERE origin='zarfilm' AND url=?", (url,)).fetchall():
        role, source = a["role"], a["source"]
        if not source or a["status"] == "ok" or (a["status"] != "pending" and not retry):
            continue
        if store.db.execute("SELECT 1 FROM assets WHERE url=? AND role=? AND status='ok'",
                            (url, role)).fetchone():
            continue
        try:
            if role in ("poster", "banner"):
                raw = reader.fetch(source, "image", 18 * MB)
                with store.db:
                    store.image(url, role, "zarfilm", source, raw)
            elif role == "trailer":
                clip = trailer_url(reader, source)
                if not shutil.which("ffprobe"):
                    raise Skip("ffprobe_required")
                data, dims = convert_clip(reader.fetch(clip, "clip", 80 * MB))
                path = store.filename(url, role, "zarfilm")
                atomic(store.root / path, data)
                with store.db:
                    store.asset(url, role, "zarfilm", source, "ok", path, len(data), dims)
        except Skip as exc:
            note = str(exc)
            status = "blocked" if note == "robots_disallowed" else "link_only"
            if note.startswith("http_") or note.endswith("_required") and note.startswith("ff"):
                status = "failed"
            with store.db:
                store.asset(url, role, "zarfilm", source, status, note=note)
        except (ValueError, OSError, Image.DecompressionBombError) as exc:
            with store.db:
                store.asset(url, role, "zarfilm", source, "failed", note=type(exc).__name__)


def media_queue(store, reader, kind, limit, retry=False):
    rows = store.db.execute("""SELECT DISTINCT a.url FROM assets a JOIN titles t ON t.url=a.url
        WHERE a.origin='zarfilm' AND a.source<>'' AND (t.type=? OR ?='both')
        AND (a.status='pending' OR (? AND a.status IN ('failed','link_only','blocked')))
        AND NOT EXISTS(SELECT 1 FROM assets b WHERE b.url=a.url AND b.role=a.role AND b.status='ok')
        ORDER BY a.url LIMIT ?""", (kind, kind, retry, limit)).fetchall()
    for i, row in enumerate(rows, 1):
        handle_assets(store, reader, row["url"], retry)
        if i == 1 or i % 10 == 0 or i == len(rows):
            print(f"Media {i}/{len(rows)}", flush=True)
