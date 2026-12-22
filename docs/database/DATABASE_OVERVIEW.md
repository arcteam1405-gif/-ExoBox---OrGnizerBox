# نمای کلی پایگاه‌داده EXOBOX

## ۱. هویت پایگاه‌داده‌های شناسایی‌شده

| پایگاه‌داده | مسیر | نقش | اسکیما / نسخه | وضعیت |
|---|---|---|---|---|
| کاتالوگ تولید | `D:\DOWNBOX\data\catalog.sqlite3` (+ `-wal`، `-shm`) | کاتالوگ واقعی ۱۶٬۲۱۵ عنوان | schema 4، scraper 1.1.3 | `VERIFIED` فقط‌خواندنی؛ تغییر نکرده |
| بکاپ کاتالوگ | `D:\DOWNBOX\data\catalog.sqlite3.bak-20261219` | بکاپ پیش از فاز ۱ | — | `REPORTED`/موجود (۴۰۲MB) |
| کاتالوگ pilot پروژه | `catalog/catalog.sqlite3` | پایگاه‌داده کوچک ۵ عنوانی داخل پروژه | schema 3، scraper 1.1.0 | `VERIFIED` فقط‌خواندنی |
| پایگاه‌داده برنامه | `%APPDATA%\com.cinematec.organizer\cinematec.db` | کتابخانه/اسکن/درایو/دانلود برنامه دسکتاپ، نه کاتالوگ اسکرپر | — | `REPORTED` (۷۷MB) |
| بکاپ‌های فاز ۱ | `docs/qa/backups/catalog_prod_before_phase1_20261220-100003.sqlite3` | بکاپ بومی SQLite | یکپارچگی ok، FK=0 | `VERIFIED` (sha256 در گزارش فاز ۱) |

## ۲. قواعد اتصال و نگهداری

- موتور: SQLite با `PRAGMA journal_mode=WAL`, `foreign_keys=ON`, `busy_timeout=30000`,
  `synchronous=NORMAL` (`store.py`).
- جست‌وجوی متن: جدول مجازی FTS5 `titles_fts` روی `title_fa, title_en, aka` با تریگرهای
  `titles_ai`/`titles_au`/`titles_ad`؛ جست‌وجوی مدیریتی `Store.search_titles` از نرمال‌سازی
  `exo_norm` استفاده می‌کند.
- نمای `v_catalog`: مسیر پوستر/بنر/تریلر، کیفیت‌های موجود، پرچم‌های `has_*` و `is_complete` را محاسبه می‌کند.
- مسیرهای رسانه‌ای نسبی و نسبت به پوشه `catalog` هستند (`media/posters/...`, `media/banners/...`,
  `media/trailers/...`, `media/people/...`).
- `Store` نسخه اسکیمای جدیدتر از کد را بدون تغییر رد می‌کند (`store.py` تابع مهاجرت) و مهاجرت‌ها
  در تراکنش با rollback اجرا می‌شوند.

## ۳. تفاوت اسکیمای ۵ کد با تولید (اسکیمای ۴)

کد فعلی `SCHEMA_VERSION = 5` است؛ دیتابیس تولید در فاز ۱/۳ هنوز اسکیمای ۴ بود:
- جداول جدید: `title_age_ratings`، `content_warnings`
- ستون جدید `titles`: `age_rating_status` و ستون‌های `media_type` (در snapshot اسکیمای ۴ موجود بود؛
  `age_rating_status`/جداول جدید نبودند)
- ایندکس‌های جدید فاز ۳: `idx_titles_imdb`, `idx_titles_tmdb`, `idx_titles_documentary`,
  `idx_titles_age_status`, `idx_versions_title`, `idx_sources_title`, `idx_links_title`, `idx_subtitles_title`
- پایگاه‌داده pilot پروژه حتی قدیمی‌تر (schema 3) است و `errors` و `title_age_ratings`/`content_warnings`
  و ستون‌های جدید را ندارد.

> جمع‌بندی: اسکیمای کامل و معتبر برای مستندسازی، اسکیمای ۵ در `store.py` است. هیچ مهاجرتی روی
> تولید/pilot اجرا نشد. جزئیات در [DATABASE_MIGRATIONS.md](DATABASE_MIGRATIONS.md).

## ۴. خلاصه آماری (تولید — snapshot 2026-12-20)

| جدول | ردیف |
|---|---:|
| `titles` | 16,215 |
| `sources` | 22,532 |
| `links` | 230,555 |
| `versions` | 21,579 |
| `assets` | 43,773 |
| `trailers` | 13,859 |
| `subtitles` | 13,635 |
| `items_state` | 37,554 |
| `people` | 25,052 |
| `title_people` | 30,815 |
| `errors` | 256 |
| `review_queue` | 0 |

جزئیات کامل، تفکیک منابع/نوع/مستند و اختلاف تاریخی ۱۲۴ در [DATABASE_STATISTICS.md](DATABASE_STATISTICS.md).

## ۵. ماژول‌های مرتبط

- نوشتن/خواندن اصلی: `catalog_scraper/store.py`؛ هماهنگ‌سازی: `runner.py`, `pipeline.py`؛
  رسانه/وضعیت: `media.py`, `media_state.py`؛ متادیتا: `metadata.py`, `age_rating.py`, `people.py`.
- ابزارهای فقط‌خواندنی: `scripts/audit_duplicates.py`, `audit_media_consistency.py`,
  `audit_ratings.py`, `bench_phase3.py`.
- سمت دسکتاپ: `src-tauri/src/db/mod.rs` و `commands/catalog.rs` (اتصال/کاتالوگ؛ [آزمون‌ها](../qa/rust_after.log)).

## ۶. سیاست دسترسی

- در ابزارهای ممیزی، اتصال با `mode=ro`/`immutable` انجام می‌شود؛ هیچ UPDATE/DELETE/INSERT روی
  تولید انجام نشده است.
- تغییر داده فقط با بکاپ تازه، dry-run، تأیید صریح کاربر و تراکنش/rollback مجاز است.
- فایل‌های WAL/lock و `state/cookies_*.json` داده حساس/عملیاتی‌اند و در مستندات نقل نمی‌شوند.
