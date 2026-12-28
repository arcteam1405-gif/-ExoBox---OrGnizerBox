# EXOBOX — گزارش مرحله ۱۵-A — اتصال پایگاه‌داده اسکرپر به Organizer

- **نسخه:** `1.2.0`
- **شاخه:** `feature/storage-completion`
- **پایه:** `68ac48db9cf57eec0e7d7289ffa62aeb85c254dd`
- **دامنه این مرحله:** فقط فاز `15-A` — شناسایی و اتصال پایگاه‌داده آفلاین کاتالوگ برای شناسایی فیلم و سریال. هیچ کد کپی/انتقال/حذف فایل و هیچ تغییر اسکیمای پایگاه‌داده نوشته نشد.

## 1. یافته‌های پایگاه‌داده اسکرپر

| مورد | مقدار |
|---|---|
| محل پیش‌فرض در برنامه | پوشه `catalog` در داده برنامه (`catalog_storage_dir` از تنظیمات) + `catalog.sqlite3` |
| محل پروژه (مستندات) | `catalog/catalog.sqlite3` (فایل واقعی در مخزن نیست؛ فقط `catalog/INTEGRATION.md`) |
| سازنده و مرجع اسکیما | `catalog_scraper/store.py` — `SCHEMA_VERSION = 5` |
| موتور وابسته | `src-tauri/src/commands/catalog.rs` (اتصال فقط‌خواندنی موجود: `open_catalog_ro`) |

جدول‌های اصلی: `titles`، `titles_fts` (FTS5 روی `title_fa, title_en, aka`)، `links`، `assets`، `trailers`، `sources`، `versions`، `people`، `title_people`، `subtitles`، `meta`.

ستون‌های `titles` که برای شناسایی استفاده می‌شوند: `id`، `type` (movie/series)، `title_fa`، `title_en`، `title_en_norm`، `aka`، `year`، `imdb_id`، `tmdb_id`، `genres`، `countries`، `imdb_rating`، `synopsis_short`، `synopsis_full`، `has_dub`، `has_hardsub`، `has_sub`، `latest_season`، `latest_episode`.

اطلاعات سریال/فصل/قسمت: جدول `links` با ستون‌های `title_id`، `season`، `episode`، `quality`، `filename_norm`، `url_raw`.

ایندکس‌های موجود که کوئری‌ها روی آن‌ها اجرا می‌شوند:
`idx_titles_norm_year(title_en_norm, year)`، `idx_titles_imdb(imdb_id)`، `idx_titles_tmdb(tmdb_id)`، `idx_links_filename(filename_norm)`، و ایندکس FTS5 روی `titles_fts`.

## 2. معماری اتصال (بدون کاتالوگ دوم)

پایگاه‌داده اسکرپر **دست‌نخورده و فقط‌خواندنی** باز می‌شود (`read_only(true)` + `max_connections(1)`). هیچ جدول، ستون یا رکورد جدیدی به `catalog.sqlite3` اضافه نمی‌شود و پایگاه‌داده دوم ساخته نشد.

ماژول جدید `src-tauri/src/commands/organizer.rs` با دو زیرماژول خالص:
- `organizer/normalize.rs`: نرمال‌سازی ارقام فارسی/عربی، یکسان‌سازی ی/ک، `title_norm`، `filename_norm` و پارس نام ریلیز (عنوان، سال، فصل/قسمت، کیفیت، دوبله/زیرنویس) هم‌قاعده با `catalog_scraper/utils.py`.
- `organizer/ranking.rs`: امتیازدهی و تصمیم‌گیری اطمینان.

ترتیب شناسایی:
1. **شناسه خارجی:** `imdb_id` (از درخواست یا متن نام فایل) و `tmdb_id` روی ایندکس‌های `imdb_id`/`tmdb_id`.
2. **نام فایل ریلیز:** `filename_norm` روی ایندکس `links.filename_norm`.
3. **عنوان انگلیسی نرمال‌شده:** تطابق دقیق با `titles.title_en_norm`.
4. **عنوان فارسی و عنوان جایگزین (`aka`):** جستجوی FTS5 با عبارت امن، سپس مقایسه دقیق نرمال‌شده در Rust (شامل تمایز فقط-فاصله مثل `SpiderMan`/`Spider Man`).

امتیاز و تصمیم:
- آستانه تطابق خودکار: `0.85`؛ حاشیه لازم تا نفر دوم: `0.08`.
- سال درخواست: سال برابر `+0.04`، ±۱ `-0.05`، بیشتر از ۱ سال `-0.30`، سال نامعلوم `-0.10`.
- نوع (فیلم/سریال): تطابق `+0.02`، تعارض `-0.20`؛ وجود نشانه فصل/قسمت نوع سریال را ترجیح می‌دهد.
- نتیجه یکی از `matched` / `needs_review` / `unmatched` / `unavailable` است. در `needs_review` عنوانی انتخاب نمی‌شود و فهرست کاندیدها برای بازبینی برمی‌گردد. **هیچ نتیجه‌ای در این مرحله ذخیره نمی‌شود.**

## 3. فرمان‌های جدید Tauri

| فرمان | ورودی | خروجی |
|---|---|---|
| `organizer_catalog_info` | — | مسیر DB، وجود، نسخه اسکیما، شمارش عنوان/فیلم/سریال/لینک/افراد/منبع، وجود FTS، ستون‌های موجود/غایب، ایندکس‌ها |
| `organizer_identify_media` | `{ request: { rawName?, title?, year?, season?, episode?, imdbId?, tmdbId?, kind? } }` | نتیجه شناسایی، عنوان کامل (شامل پوستر، ژانر، کشور، امتیاز، فصل‌ها و قسمت‌های موجود در `links`)، کاندیدها، `episodeKnown` |

در `src/lib/desktop/api.ts` و `types.ts` نیز پوشش TypeScript اضافه شد: `getOrganizerCatalogInfo()` و `identifyMediaInCatalog(request)`.

## 4. فایل‌های تغییرکرده

- **جدید:** `src-tauri/src/commands/organizer.rs`
- **جدید:** `src-tauri/src/commands/organizer/normalize.rs`
- **جدید:** `src-tauri/src/commands/organizer/ranking.rs`
- **جدید:** `ORGANIZER-STAGE15A-REPORT.md`
- **تغییر جزئی:** `src-tauri/src/commands/catalog.rs` — فقط `pub(crate)` شدن `CATALOG_DB` و `open_catalog_ro` برای استفاده مجدد.
- **تغییر:** `src-tauri/src/commands/mod.rs` — ثبت ماژول `organizer`.
- **تغییر:** `src-tauri/src/lib.rs` — ثبت دو فرمان جدید.
- **تغییر:** `src/lib/desktop/types.ts` و `src/lib/desktop/api.ts` — نوع‌ها و توابع فراخوانی.

بدون Migration، بدون تغییر `Cargo.toml`، بدون crate جدید، بدون تغییر در `catalog_scraper` یا داده‌های کاتالوگ.

## 5. بررسی‌ها و تست‌های اجراشده

| بررسی | نتیجه |
|---|---|
| خروجی مرجع `catalog_scraper/utils.py` روی نمونه‌های واقعی | ثبت شد (`verity.2026`، `falling.skies.s01e01`، `sword.and.silence.s01e09` و پارس فصل/قسمت) تا پیاده‌سازی Rust با آن مقایسه شود؛ خود Rust اجرا نشد |
| اجرای SQLهای ماژول روی پایگاه‌داده ساخته‌شده با `SCHEMA` واقعی نسخه ۵ (Python sqlite3 + FTS5) | همه کوئری‌ها موفق: شناسه IMDb/TMDb، `filename_norm`، `title_en_norm`، FTS5 فارسی، فصل/قسمت `links`، پوستر `assets`، `PRAGMA index_list` |
| `npm run build:web` | ناموفق (`vite: not found`) چون `node_modules` در این Worktree نصب نیست؛ TypeScript تغییرکرده هم‌ارزی‌سنجی نشد |

### تست‌نشده (VERIFIED نیستند)
- **کامپایل Rust:** در این محیط Linux ابزار Rust/Cargo و کتابخانه‌های GTK/WebKit و تولچین ویندوز نصب نیستند؛ `cargo check`/`cargo test` اجرا نشد. یعنی کد جدید Rust هنوز کامپایل نشده است.
- **تست‌های واحد نوشته‌شده** (در `normalize.rs` ۴ تست، `ranking.rs` ۵ تست، `organizer.rs` ۴ تست با SQLite موقت) نوشته شده‌اند اما اجرا نشده‌اند.
- **GUI و شناسایی روی کاتالوگ واقعی مالک:** اجرا نشد.
- **ثبت در `.vibe-changes`:** مخزن خصوصی از این محیط بدون احراز هویت قابل Clone نبود؛ `STATE.md`/`NEXT.md`/`changes/` خوانده یا به‌روزرسانی نشدند.

## 6. قدم بعدی پیشنهادی

1. روی ویندوز از مسیر بدون فاصله (مثل `subst X:`) اجرا شود: `cargo check --manifest-path src-tauri/Cargo.toml`، سپس `cargo test --manifest-path src-tauri/Cargo.toml organizer` و رفع هر خطای کامپایل/تست.
2. آزمون دستی `organizer_catalog_info` و `organizer_identify_media` روی `catalog.sqlite3` واقعی.
3. سپس فاز بعدی Stage 15: سقوط به منابع خارجی (IMDb/TMDb مجاز) فقط وقتی داده محلی کافی نیست، و بخش Incomplete برای موارد نامطمئن — با حفظ قاعده «هیچ ذخیره خودکار حدسی».
