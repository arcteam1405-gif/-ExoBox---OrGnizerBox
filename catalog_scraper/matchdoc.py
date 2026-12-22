"""M8 - generate INTEGRATION.md for the desktop app (real stats, real SQL)."""

from __future__ import annotations

from pathlib import Path
from typing import Any

from .config import Settings
from .store import SCHEMA_VERSION, Store, SCRAPER_VERSION
from .utils import filename_norm, utc_now


def build_markdown(store: Store, settings: Settings) -> str:
    stats = store.stats()
    queue = store.queue_counts()
    counters = {site.key: store.counters(site.key) for site in settings.active_sites()}
    examples = [row for row in store.conn.execute(
        "SELECT filename_norm, quality, episode, title_id FROM links "
        "WHERE filename_norm <> '' ORDER BY checked_at DESC LIMIT 10")]

    lines: list[str] = []
    add = lines.append
    add("# اتصال کاتالوگ به نرم‌افزار دسکتاپ")
    add("")
    add(f"نسخه اسکیما: `{SCHEMA_VERSION}` · نسخه اسکرپر: `{SCRAPER_VERSION}` · "
        f"ساخته‌شده: {utc_now()}")
    add("")
    add(f"پایگاه‌داده: `{settings.db_path.name}` (SQLite, WAL). همه مسیرهای رسانه **نسبی** "
        f"نسبت به `{settings.catalog}` هستند.")
    add("")
    add("## آمار فعلی")
    add("")
    add("| مورد | تعداد |")
    add("|---|---|")
    for key, value in stats.items():
        if isinstance(value, dict):
            for site, count in value.items():
                add(f"| {key}.{site} | {count:,} |".replace(",", "٬"))
        else:
            add(f"| {key} | {value:,} |".replace(",", "٬"))
    add("")
    if counters:
        add("## شمارنده‌های خود سایت‌ها (برای مقایسه پوشش)")
        add("")
        for site, values in counters.items():
            if not values:
                continue
            add(f"**{site}**")
            add("")
            for section, count in list(values.items())[:15]:
                add(f"- {section}: {count:,}".replace(",", "٬"))
            add("")
    if queue:
        add("## وضعیت صف")
        add("")
        for site, values in queue.items():
            add(f"- {site}: " + ", ".join(f"{k}={v}" for k, v in values.items()))
        add("")

    add("## ۱) استراتژی اول: تطبیق نام فایل (میلی‌ثانیه)")
    add("")
    add("نام فایل آرشیو کاربر عیناً همان نام ریلیز سایت است. ستون `links.filename_norm` "
        "نام فایل را بدون توکن کیفیت/کدک/گروه ذخیره می‌کند تا فایل 1080p کاربر هم به "
        "ردیف 480/720 وصل شود.")
    add("")
    add("```sql")
    add("-- نام فایل را با تابع filename_norm (همان قاعده‌ی پایتون) نرمال کن، سپس:")
    add("SELECT l.id, l.title_id, l.quality, l.season, l.episode, l.url_raw,")
    add("       t.title_fa, t.title_en, t.year, t.type, t.has_dub, t.has_hardsub")
    add("FROM links l JOIN titles t ON t.id = l.title_id")
    add("WHERE l.filename_norm = ?   -- idx_links_filename");
    add("LIMIT 1;")
    add("```")
    add("")
    add("قاعده‌ی نرمال‌سازی (باید در Rust هم عیناً پیاده شود):")
    add("")
    add("1. پسوند فایل حذف شود.")
    add("2. ارقام فارسی/عربی → ASCII، همه‌چیز lowercase.")
    add("3. `[ ] ( ) { } _` → نقطه.")
    add("4. توکن‌های ریلیز حذف شوند: `480p 720p 1080p 2160p 4k web-dl webrip bluray bdrip hdrip "
        "dvdrip x264 x265 h264 hevc 10bit aac ac3 dts farsi dubbed dual sub hardsub film2media zf "
        "zardfilm abrtech byndr`.")
    add("5. نقطه‌های تکراری جمع شوند؛ فاصله → نقطه.")
    if examples:
        add("")
        add("نمونه‌های واقعی داخل همین DB:")
        add("")
        add("| filename_norm | کیفیت | قسمت |")
        add("|---|---|---|")
        for row in examples:
            add(f"| `{row['filename_norm'][:70]}` | {row['quality']} | {row['episode'] or '-'} |")
    add("")

    add("## ۲) استراتژی دوم: پارس نام فایل")
    add("")
    add("```text")
    add(r"Sword.and.Silence.S01E09.1080p.WEB-DL.Farsi.Sub.Film2Media.mkv")
    add(r"  -> title='Sword and Silence'  S01E09  year=null")
    add(r"  -> titles(title_en_norm='sword and silence', year±1)  -> امتیاز 0.9")
    add("```")
    add("")
    add("```sql")
    add("SELECT * FROM titles WHERE title_en_norm = ? AND year BETWEEN ? AND ?;")
    add("SELECT id, title_fa, title_en, year FROM titles_fts WHERE titles_fts MATCH ? LIMIT 10;")
    add("```")
    add("")
    add("امتیاز اطمینان پیشنهادی: exact=1.0، سال ±۱=0.9، fuzzy≥0.85=0.7، کمتر=unmatched.")
    add("")

    add("## ۳) کوئری‌های آماده")
    add("")
    add("```sql")
    add("-- گرید آماده (یک SELECT برای کل صفحه):")
    add("SELECT * FROM v_catalog WHERE type = 'movie' ORDER BY year DESC LIMIT 60;")
    add("")
    add("-- جستجوی فارسی:")
    add("SELECT id, title_fa, title_en, year FROM titles_fts WHERE titles_fts MATCH ?;")
    add("")
    add("-- لینک‌های یک سریال/قسمت:")
    add("SELECT season, episode, quality, url_raw, status FROM links")
    add("WHERE title_id = ? ORDER BY season, episode, quality DESC;")
    add("")
    add("-- فیلموگرافی یک بازیگر:")
    add("SELECT t.title_fa, t.title_en, t.year, tp.role_type, tp.character_name")
    add("FROM title_people tp JOIN titles t ON t.id = tp.title_id")
    add("WHERE tp.person_id = ? ORDER BY t.year DESC;")
    add("```")
    add("")

    add("## ۴) سیاست تازگی لینک")
    add("")
    add("لینک‌ها snapshot هستند؛ هاست دانلود مخصوص اشتراک کاربر است (`host_scope=user_domain`) "
        "و ممکن است عوض شود. اگر برنامه هنگام دانلود 403/404/503 گرفت:")
    add("")
    add("1. `sources.url` همان رکورد را باز کن (صفحه اصلی آیتم) و لینک تازه را بگیر.")
    add("2. یا دستور `python -m catalog_scraper refresh --title-id <id>` را صدا بزن.")
    add("3. `status` هر لینک: `unverified` (چک نشده)، `ok`، `dead`، `needs_login`.")
    add("")
    add("نکته: اعتبارسنجی لینک از IP غیرایرانی ممکن است 503 بدهد؛ چنین لینکی `dead` نمی‌شود، "
        "`unverified` می‌ماند.")
    add("")

    add("## ۵) دوبله و زیرنویس")
    add("")
    add("`versions.audio` دو مقدار دارد: `dubbed_dual` (دوبله/دو زبانه) و `hardsub` "
        "(زیرنویس چسبیده). تعداد قسمت دوبله و زیرنویس می‌تواند فرق کند؛ "
        "`versions.episodes_count` را جدا بخوان. `titles.has_dub` / `has_hardsub` "
        "فقط خلاصه‌ی سریع برای فیلتر گرید است.")
    add("")

    add("## ۶) بازکردن دیتابیس")
    add("")
    add("```text")
    add("sqlite3 file:" + str(settings.db_path) + "?mode=ro")
    add("PRAGMA query_only = ON;")
    add("SELECT value FROM meta WHERE key = 'schema_version';")
    add("```")
    add("")
    add("مسیرها: `media/posters/{id}.webp`، `media/banners/{id}.webp`، "
        "`media/people/{id}.webp`، `media/trailers/{id}.mp4` — همیشه نسبت به پوشه `catalog/`.")
    add("")
    return "\n".join(lines)


def write_integration_md(store: Store, settings: Settings) -> Path:
    path = settings.catalog / "INTEGRATION.md"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(build_markdown(store, settings), encoding="utf-8")
    return path
