# EXOBOX 1.2.0 — Organizer UX Redesign + Real Catalog Integration

تاریخ گزارش: 2026-12-24 · شاخه: `feature/storage-completion` · نسخه هدف: `1.2.0`

## ۱. وضعیت UX قبل و بعد

| بخش | قبل | بعد |
|---|---|---|
| ساختار | ۳ تب: اسکن/شناسایی، بازبینی تطبیق‌ها، پیش‌نمایش و اجرا | ۶ صفحه: داشبورد، اسکن منابع، شناسایی و تطبیق، مدیریت نسخه‌ها، پیش‌نمایش سازمان‌دهی، اجرا و گزارش |
| معرفی فایل‌ها | ردیف متنی بدون پوستر | کارت با پوستر واقعی کاتالوگ، عنوان فارسی/انگلیسی، سال، ژانر، کشور، امتیاز تطبیق، روش تطبیق و وضعیت کتابخانه |
| اطلاعات کاتالوگ | فقط چند فیلد در نتیجه تطبیق | پنل جزئیات کامل: پوستر، عنوان فارسی/انگلیسی/aka، سال، امتیاز IMDb، ژانر، کشور، کارگردان، بازیگران، خلاصه، شناسه IMDb/TMDb، فصل‌ها و قسمت‌ها، کیفیت‌ها و نسخه‌های کاتالوگ |
| جست‌وجوی دستی | یک فیلد متنی که دوباره `organizer_identify_media` را صدا می‌زد | جست‌وجوی زنده در `catalog.sqlite3` با صفحه‌بندی، فیلتر نوع/سال، پوستر و انتخاب مستقیم رکورد واقعی |
| تصمیم‌ها | ذخیره در `localStorage` | ذخیره در فایل مستقل `organizer_state.json` (اتمی) با پشتیبان `localStorage`؛ Manual Override با فلگ `manual` |
| اسکن | بدون پیشرفت واقعی و بدون دکمه توقف | رویداد پیشرفت واقعی `organizer-scan-progress` از Rust + دکمه توقف با پرچم اتمیک |
| نسخه‌ها | وجود نداشت | گروه‌بندی نسخه‌ها (کیفیت/دوبله/زیرنویس/زبان اصلی) با تشخیص تکراری واقعی بدون حذف خودکار |
| اجرا و گزارش | فقط شمارش موفق/ناموفق ثبت در صف | گزارش زنده از موتور انتقال با وضعیت فارسی و پیشرفت بر اساس بایت واقعی |

> تصاویر «قبل» و «بعد» در این محیط قابل تهیه نبود (GUI ویندوزی در دسترس نبود). برای مرور بصری، برنامه را اجرا و بخش «سازمان‌دهنده هوشمند» را باز کنید؛ این مورد VERIFIED نیست.

## ۲. منابع Catalog کشف‌شده

| منبع | مسیر | حجم | وضعیت |
|---|---|---|---|
| SQLite کاتالوگ | `catalog/catalog.sqlite3` | 2,646,016 بایت | منبع اصلی، فقط‌خواندنی |
| WAL/SHM | `catalog/catalog.sqlite3-wal` (0 بایت)، `-shm` | 32 KB | همراه دیتابیس |
| JSONL | `catalog/catalog.jsonl` | 5 رکورد | خلاصه خروجی |
| Manifest/Report | `catalog/manifest.json`، `catalog/report.json`، `catalog/INTEGRATION.md` | — | مستندات/آمار |
| پوسترها | `catalog/media/posters/*.webp` | 5 فایل، 348 KB | واقعی |
| بنرها | `catalog/media/banners/*.webp` | 5 فایل، 344 KB | واقعی |
| تریلرها | `catalog/media/trailers/*.mp4` | 5 فایل، 17 MB | واقعی |
| مردم | `catalog/media/people/` | خالی | — |
| اسکرپر | `catalog_scraper/` | کد پایتون + تست | ابزار تولید کاتالوگ |

هیچ SQLite یا JSONL دیگری در پروژه پیدا نشد (به‌جز `docs/qa/CATALOG_IDENTITY_CONFLICTS.csv` که فایل QA است).

## ۳. آمار واقعی `catalog.sqlite3`

- نسخه اسکیما در `meta`: `3` (اسکرپر `1.1.0`، ساخته‌شده `2026-12-16T16:18:16+00:00`) — فایل `INTEGRATION.md` قدیمی نسخه ۱/۵ عنوان را گزارش می‌دهد و به‌روز نیست.
- جدول‌ها و شمار رکورد: `titles`=5، `titles_fts`=5، `links`=16، `assets`=10، `trailers`=5، `versions`=3، `sources`=4، `site_counters`=12، `items_state`=11243، `people`=0، `title_people`=0، `subtitles`=0، `review_queue`=0، `meta`=3.
- نما: `v_catalog`=5.
- عنوان یکتا: 5 (فیلم=1، سریال=4). رکورد تکراری «Falling Skies 2011» با همان `imdb_id=tt1462059` دو بار در `titles` وجود دارد (داده اسکرپر دست‌نخورده ماند).
- پوستر: 5 پوستر موفق برای 5 عنوان (۱۰۰٪). بنر: 5. تریلر: 5.
- پوشش فیلدها: `title_fa` برای 4 از 5 (Falling Skies بدون عنوان فارسی)، `title_en` برای 5، ژانر برای 5، کشور برای 5، `imdb_rating` برای 4، `imdb_id` برای 4، `tmdb_id` برای 0، `people/title_people` خالی (بازیگران/کارگردان در این کاتالوگ نیستند).
- درصد اطلاعات ناقص: `tmdb_id` 100٪ خالی، `people/cast` 100٪ خالی، `title_fa` 20٪ خالی؛ سایر فیلدهای اصلی پرشده.
- جست‌وجو: FTS5 روی `titles(title_fa,title_en,aka)` فعال است؛ ایندکس‌ها: `idx_titles_norm_year`، `idx_links_filename`، `idx_titles_imdb`/`tmdb_id` (در DB واقعی ایندکس‌های imdb/tmdb ساخته نشده‌اند؛ FTS و LIKE استفاده می‌شود).

## ۴. زنجیره واقعی اتصال

```
UI (OrganizerWorkspace)
  → invoke('organizer_catalog_search' | 'organizer_catalog_title' | 'organizer_identify_batch' | 'organizer_identify_media')
  → Rust (src-tauri/src/commands/organizer.rs)
  → open_catalog_ro(catalog.sqlite3)  (read_only=true, PRAGMA نویسی ندارد)
  → SQLite: titles / titles_fts / links / assets / versions / title_people
  → نتیجه + مسیر پوستر محلی → CatalogPoster (convertFileSrc)
```

- مسیر کاتالوگ با `resolve_catalog_dir` تعیین می‌شود: مسیر تنظیمات کاربر → `app_dir/catalog` → `catalog/` پروژه یا نصب. همین مسیر در `initialize` برای دامنه تصاویر مجاز می‌شود.
- کاتالوگ هیچ‌گاه نوشته نمی‌شود (`read_only(true)`). Library جدا در `cinematec.db` (`media_items`) نگه داشته می‌شود و فقط هنگام تأیید نهایی از مسیر موجود `upsert_media_item → enqueue_transfer_job → start_transfer_queue` استفاده می‌شود.

## ۵. فرمان‌های جدید یا اصلاح‌شده

| فرمان | نوع | توضیح |
|---|---|---|
| `organizer_catalog_search` | جدید | جست‌وجوی آفلاین فارسی/انگلیسی/عنوان اصلی/سال + فیلتر نوع + صفحه‌بندی واقعی + پوستر + `tookMs` |
| `organizer_catalog_title` | جدید | جزئیات کامل یک عنوان با شناسه داخلی (شامل کارگردان، بازیگران، خلاصه کامل، فصل‌ها، نسخه‌ها) |
| `organizer_catalog_info` | اصلاح | افزودن تعداد پوستر/بنر/نسخه، پوشش عنوان‌ها، مسیر واقعی کاتالوگ |
| `organizer_identify_media` / `organizer_identify_batch` | اصلاح | استفاده از `resolve_catalog_dir` + غنی‌سازی نتیجه با کارگردان/بازیگران/خلاصه/نسخه‌ها/کیفیت‌ها |
| `organizer_scan_sources` | اصلاح | رویداد پیشرفت `organizer-scan-progress` و پرچم توقف |
| `organizer_scan_cancel` | جدید | توقف اسکن فقط‌خواندنی |
| `organizer_load_state` / `organizer_save_state` | جدید | ذخیره اتمی تصمیم‌ها/Manual Override/آخرین اسکن در `organizer_state.json` (جدا از دیتابیس‌ها) |

ثبت همه در `src-tauri/src/lib.rs` انجام شد.

## ۶. نتایج تست

### تست‌های Rust Organizer (`cargo test organizer`)
- ۱۵ تست قبلی + ۵ تست جدید = ۱۹ تست سازمان‌دهنده (شامل normalize/ranking).
- تست‌های جدید روی **کپی موقت از `catalog/catalog.sqlite3` واقعی**:
  1. `real_catalog_search_persian_english_original_and_year`: «وریتی»، «Verity»، «Primeval»، سال «2026»، صفحه‌بندی ۲×۲ روی ۵ عنوان، و مقایسه بایت‌به‌بایت فایل DB قبل/بعد (اثبات فقط‌خواندنی بودن).
  2. `real_catalog_identify_matches_movie_series_and_details`: تطبیق فیلم Verity با ژانر/کشور/پوستر واقعی؛ فایل Falling Skies S01E02 به‌خاطر وجود دو رکورد تکراری در کاتالوگ واقعی → `needs_review` با دو کاندیدا و کاندید دارای لینک قسمت‌ها (فصل ۱ شامل قسمت ۲)؛ سال متفاوت → `needs_review`؛ فیلم با نشانه فصل/قسمت → عدم تطبیق خودکار؛ فایل ناشناس → `unmatched`؛ جزئیات کامل با id.
  3. `real_catalog_info_reports_posters_and_coverage`: 5 عنوان، 5 پوستر، FTS فعال، مسیر کاتالوگ.
  4. `organizer_state_file_keeps_manual_decisions`: حفظ تصمیم دستی در فایل و رد داده نامعتبر.
- نتیجه نهایی `cargo test --manifest-path src-tauri/Cargo.toml organizer`: **19 passed; 0 failed** (exit 0).
- `npx tsc --noEmit`: exit 0 · `npm run build:web`: exit 0 (فقط هشدار اندازه chunk).

### تست‌های پذیرش ۱–۱۷ (نگاشت به شواهد)

| # | تست | نتیجه | شواهد/توضیح |
|---|---|---|---|
| 1 | جست‌وجوی فیلم با نام فارسی | PASS (تست Rust روی DB واقعی) | «وریتی» → فیلم `6d74fd0e...` |
| 2 | جست‌وجوی همان فیلم با نام انگلیسی | PASS (تست Rust) | «Verity» → همان id |
| 3 | جست‌وجوی Original Title | PASS (تست Rust) | «Primeval» → «دوران کهن» (`title_en` عنوان اصلی این کاتالوگ است؛ ستون جداگانه Original Title وجود ندارد) |
| 4 | جست‌وجو با سال انتشار | PASS (تست Rust) | «2026» → Verity؛ فیلتر سال هم در UI هست |
| 5 | نمایش پوستر واقعی | بخشی: Rust مسیر واقعی `.webp` موجود را برمی‌گرداند؛ نمایش در GUI تست نشد | `real_catalog_*` وجود فایل پوستر را تأیید کرد |
| 6 | نمایش ژانر و کشور واقعی | PASS در Rust (`جنایی/درام/معمایی`، `United States`)؛ نمایش UI تست نشد | تست `real_catalog_identify...` |
| 7 | تطبیق فایل با رکورد Catalog | PASS | `Verity.2026.1080p.WEB-DL.Farsi.Dubbed.mkv` و `Falling.Skies.S01E02...` |
| 8 | انتخاب دستی از نتایج Catalog | پیاده‌شده؛ تست UI واقعی انجام نشد | `CatalogDetailPanel` نتیجه جست‌وجو را به `organizer_catalog_title` و سپس تصمیم `manual:true` وصل می‌کند |
| 9 | تشخیص فیلم هم‌نام با سال متفاوت | PASS | `Verity.2020.mkv` → `needs_review` |
| 10 | تشخیص فیلم و سریال | PASS | فایل S01E02 سمت سریال هدایت می‌شود (و به‌خاطر رکورد تکراری Falling Skies در کاتالوگ، طبق سیاست عدم حدس، `needs_review` با کاندیدای سریال دارای قسمت‌ها)؛ فیلم با S01E01 تطبیق خودکار نمی‌گیرد |
| 11 | تشخیص نسخه‌های متفاوت | پیاده‌شده در فرانت (`analyzeVersions`)؛ تست رفتاری UI انجام نشد | گروه‌بندی کیفیت 480/720/1080/2160 و دوبله/زیرنویس/زبان اصلی |
| 12 | ذخیره Manual Override | PASS در Rust (فایل وضعیت)؛ مسیر UI تست نشد | `organizer_save_state` اتمی + `manual:true` |
| 13 | بازکردن مجدد و حفظ تصمیم‌ها | پیاده‌شده (بارگذاری از `organizer_state.json` + localStorage)؛ تست راه‌اندازی مجدد واقعی انجام نشد | `organizer_load_state` |
| 14 | جست‌وجو بدون اینترنت | PASS در Rust (بدون شبکه؛ فقط SQLite محلی) | `catalog_search_at` هیچ درخواست شبکه‌ای ندارد |
| 15 | فایل‌های ناموجود در Catalog | PASS | `Some.Unknown.Film.1999.mkv` → `unmatched` |
| 16 | عدم تغییر اطلاعات Catalog | PASS | مقایسه بایت‌به‌بایت DB کپی‌شده قبل/بعد + اتصال `read_only` |
| 17 | عدم حذف رکوردهای Library | PASS در طراحی/کد: Organizer فقط `upsert_media_item` می‌خواند و هیچ فرمان حذف صدا نمی‌زند؛ تست حذف انجام نشد | `delete_media_item` هیچ‌جا در Organizer صدا زده نمی‌شود |

## ۷. سرعت جست‌وجو

- `searchOrganizerCatalog` مدت واقعی هر جست‌وجو را از Rust (`Instant::now`) برمی‌گرداند و UI آن را به میلی‌ثانیه نشان می‌دهد.
- زمان اندازه‌گیری‌شده روی کاتالوگ ۵ عنوانی این پروژه چشمگیر نیست (چند میلی‌ثانیه، در تست‌ها کل مجموعه در حدود 0.17 ثانیه اجرا شد)؛ کاتالوگ بزرگ واقعی کاربر در این محیط موجود نبود، پس عدد آن VERIFIED نیست.
- ایندکس‌های موجود استفاده می‌شوند: `idx_titles_norm_year`، `idx_links_filename`، `idx_titles_type`، `idx_assets_title`، FTS5. در نبود ایندکس `imdb_id`/`tmdb_id`، جست‌وجوی شناسه‌ها روی کاتالوگ بزرگ می‌تواند کند باشد (ستون‌های `imdb_id`/`tmdb_id` در DB واقعی ایندکس ندارند و Migration روی آن ممنوع است).

## ۸. وضعیت آفلاین

- جست‌وجو، شناسایی، جزئیات، پوستر و فصل/قسمت‌ها همه از `catalog.sqlite3` و `catalog/media/` محلی خوانده می‌شوند؛ هیچ وابستگی شبکه‌ای وجود ندارد.
- وقتی کاتالوگ در دسترس نباشد، UI پیام مشخص «در دسترس نیست» می‌دهد و اسکن فایل‌ها را به‌عنوان «در انتظار شناسایی/بدون تطبیق» نگه می‌دارد.

## ۹. Build و تحویل

- `npx tsc --noEmit`: exit 0 · `npm run build:web`: exit 0 · `cargo test organizer`: 19 passed, 0 failed · `cargo test --lib` کامل اجرا نشد (فقط فیلتر Organizer).
- بیلد ویندوز x64 نسخه `1.2.0` موفق بود (پروفایل release، 15m 48s، پوشه `src-tauri/target-p3` به‌خاطر قفل بودن exe قبلی توسط برنامه در حال اجرا):
  - `cinematec-organizer.exe` — 16,836,608 بایت — SHA-256 `0b0b268f0ba3926c4061314ac7b86cdaa4bf9af11cfa8220efc9c4bb85601989`
  - `Cinematec Mac_1.2.0_x64-setup.exe` (NSIS) — 9,842,132 بایت — SHA-256 `ef09a158f252b321cdb801264688c0e3ba0492a3a936f10ee1a53cb48680db93`
  - `Cinematec Mac_1.2.0_x64_en-US.msi` — 11,268,096 بایت — SHA-256 `bed356013daff0119f606593f798577e1b09348722a796f0f2df2980d7f676ab`
- نصب روی نسخه 1.1.9 انجام نشد. هیچ Push/Merge انجام نشد (طبق بند ۱۳ پرامپت، نیازمند گزارش و اجازه مالک است). محیط ایزوله: `organizer_state.json` در `app_dir` جدا از کاتالوگ است و تصمیم‌ها به `cinematec.db` عملیاتی نوشته نمی‌شوند؛ برای اثبات جداسازی، در تست‌ها فقط کپی موقت دیتابیس کاتالوگ استفاده شد. با این حال اجرای هم‌زمان نسخه جدید روی همان `%APPDATA%\com.cinematec.organizer` نسخه 1.1.9 می‌تواند فایل‌های همان پوشه را تغییر دهد؛ بنابراین نصب/اجرای نسخه جدید کنار 1.1.9 توصیه نمی‌شود مگر با پروفایل/کاربر ویندوزی جدا.

## ۱۰. مشکلات باقی‌مانده

- تست تعاملی UI (کلیک‌کردن، بازکردن مجدد برنامه، نمایش پوستر و صفحات) انجام نشد چون GUI ویندوزی در این محیط در دسترس نیست.
- کاتالوگ واقعی فقط ۵ عنوان و بدون `people/title_people`، `tmdb_id` و ستون Original Title جداگانه دارد؛ نمایش بازیگران/کارگردان تا زمانی که اسکرپر این داده‌ها را پر کند خالی می‌ماند.
- رکورد تکراری Falling Skies در خود کاتالوگ (اسکرپر) باعث `needs_review` می‌شود؛ داده کاتالوگ تغییر داده نشد.
- نام‌گذاری استاندارد فایل/پوشه مقصد و قالب `Season NN` مثل قبل به موتور مسیریابی موجود واگذار شده و تغییر نکرده است.
- ایندکس `imdb_id`/`tmdb_id` در کاتالوگ واقعی وجود ندارد و طبق محدودیت، Migration روی آن انجام نشد.
- بیلد در پوشه هدف پیش‌فرض و `target-p2` تا وقتی برنامه در حال اجراست با قفل فایل شکست می‌خورد؛ این بیلد از `CARGO_TARGET_DIR=src-tauri/target-p3` استفاده شد (به `.gitignore` اضافه شد).

## ۱۱. Series Intelligence & Episode Organization

- **Previous behavior:** batch identification received only filename as `raw_name`; relative folder structure (`Season 01`, Persian `فصل`, `Extras`) was dropped before the parser. Numbered files such as `01.mkv` had no folder season evidence; scanner could guess seasons from folder order; `MediaItem` had no persisted series/season/episode fields; destination paths had no season folder; UI called same quality+audio "real duplicate" without SHA-256.
- **Reproduced defects and root causes:** `identify_batch_with_pool` used `raw_name = filename` only; `normalize.rs` lacked Persian and folder-based season/episode patterns; folder title was not used for root-level `SxxExx` files (fixed in `ee5b06c`); `video_role.rs` had no extras-folder context; `drives.rs`/`buildMediaItem` had no season destination contract.
- **Architecture changes:** `IdentifyMediaRequest` and `OrganizerBatchFile` carry `path`, `root`, `relative_path`; folder context builder merges parent series title, explicit season folder, extras folder and filename evidence; filename and folder season conflicts force `needs_review`; `SxxExx` files at series root inherit parent folder title; extras/ambiguous bare numbers are not auto-identified; movie candidates with episode evidence are not auto-matched; missing Catalog episodes remain matched with `episodeKnown=false` and a warning; existing TransferEngine path (`upsertLibraryItem` + `enqueueTransferJob`) is unchanged.
- **Data model and migration:** additive nullable `media_items` columns `series_id`, `season_number`, `episode_number`, `episode_title`, `media_role` via `ensure_column`; existing movie rows remain valid; no Catalog DB writes in tests.
- **Parser patterns:** `S01E01`, `S1E1`, `S01.E01`, `S01_E01`, `1x01`/`01x01`, `E01`, `Episode 01`, `Season 01 Episode 01`, Persian `فصل`/`قسمت` with ASCII/Persian/Arabic-Indic digits and written Persian ordinals; incidental years/resolutions/channel numbers/extras markers are guarded.
- **Folder rules:** explicit `Season N`/`S0N`/`S N`/`Season. N.`/Persian `فصل` folders only; alphabetical or bare-number folders never become seasons; extras, bonus, trailers, samples, subtitles, artwork, technical folders are excluded from seasons.
- **Destination planning:** series with known season gets `Season NN` in the existing path template; unknown season adds no season folder; dry run warns on existing destination files and duplicate destination paths; Windows case-insensitive checks remain on the existing path comparison; no real rename or overwrite occurs.
- **Safety guarantees:** no automatic deletion, no overwrite, no edition merge, no source modification before TransferEngine verification; manual explanations and warnings are displayed in `CatalogDetailPanel`; manual season/episode corrections save with the decision; all tests used isolated temporary databases.
- **Test coverage:** 6 parser tests, 19 video-role tests locally; Windows CI runs organizer/scanner/video-role tests (27 organizer tests, scanner and video-role suites) plus TS check, Vite build and Rust check. Windows installer build status is recorded in the implementation report.
- **Remaining limitations:** `Show.101` 3-digit convention not enabled; no SHA-256 content-duplicate UI; filenames are preserved (no episode renaming); performance on 10,000 files not measured; real archive not scanned; Windows GUI restart/transfer not interactively tested. See `ORGANIZER-SERIES-INTELLIGENCE-REPORT.md`.

## ۱۲. Real-World Archive Pattern Support (Addendum)

- **Real release names:** `Al.Hashasheen.S01E02.720p.WEBRip.Farsi.Sub.Film2Media.mkv`, `Kizilcik-Serbeti.S05E139.HardSub.540p.WEB-DL.Farsi.Dubbed.Film2Media.mkv`, `Wednesday.S02E01.480p.WEB-DL.Farsi.Dubbed.2Dooble.Film2Media.mkv`, and `You-Are-The-One-I-Love-S01E11-DUB_480.mp4` are mandatory regression fixtures. Hyphens/dots/underscores are title separators; episode 139 is preserved; title stops before release markers.
- **Separate release metadata:** `release` in the identification result carries quality (480/540/720/1080/2160), source (`WEB-DL`, `WEBRip`, `BluRay`, `HDRip`), audio (`dubbed`, `dual_audio`, `original`), subtitle (`sub`, `hardsub`, `softsub`), language (`farsi`, `english`), release group, container, and edition (`2Dubbed`, `3Dubbed`, `4Dooble`, `5Dubbed`). `Farsi.Sub` never implies dubbing. Tags are evidence; FFprobe stream languages are read separately (`audio_languages`, `subtitle_languages` in probe cache and scanner) and are empty when unavailable.
- **Short season folders + numeric episodes:** `Game of Thrones/s1/01.mkv`, `s2/01.mkv`, `Black Mirror/s3/04.mkv`, `بامداد خمار/s2/14.mp4` work with `s1`/`s2`/`S01`/`Season 01` folders. The scanner now checks every parent component (not only the first folder) for an explicit season folder, so nested series seasons scanned from an archive root keep numeric episodes. A numeric filename without an explicit season folder is never turned into an episode or auto-identified.
- **Persian folders and conflicts:** Persian folder names (`حشاشین`, `ونزدی`, `بامداد خمار`) and Persian episode paths (`فصل اول/قسمت ۰۱.mp4`, `فصل دوم/قسمت ۰۵.mkv`, `فصل ۲/قسمت ۱۳.mp4`, written `قسمت اول`/`قسمت پنجم`) are parsed. Folder season and filename season are compared: agreement increases confidence and is written in the explanation; disagreement returns `needs_review` with a conflict.
- **Metadata sidecars (read-only):** `metadata.json` is parsed with `serde_json`; `tvshow.nfo` is parsed with a tolerant namespace-aware XML tag reader (handles comments, attributes, `uniqueid type=imdb/tmdb`, malformed/unclosed tags without panic). Fields: title, original title, year, IMDb ID, TMDb ID, media type. Presence of `poster.jpg`, `poster.webp`, `trailer.mp4`, `MM_PLAY_TIME.ini` is recorded in `sidecar.foundFiles`; they never become episodes. Sidecar values are evidence with their own source label (`metadata.json`, `tvshow.nfo`), not blind truth. No sidecar is modified (tests verify bytes unchanged).
- **Safety for mixed archives:** a shared archive root or `Downloads` folder is not read as a series sidecar folder; only the file's parents and the series folder (relative path with at most two parts) are checked. `Verity.2026.Bolum.2.1080p.WEB-DL.Film2Media.mkv` stays a movie; hash/audio/unrelated files are ignored by the scan; trailer and extras stay review/extra.
- **Test coverage:** parser tests cover all four real release examples and edition/sub/dub separation; organizer tests cover 17 real-archive cases, sidecar folder metadata, trailer exclusion, conflict/agreement, Bolum movie, ambiguous numbers and proposed destinations via `drives::build_relative_path`; scanner tests cover `s1`/`s2` numeric episodes, mixed roots and sidecar/trailer exclusion. Results are in `ORGANIZER-SERIES-INTELLIGENCE-REPORT.md`.
- **Remaining limitations:** sidecar preference over a differing folder title relies on Catalog match; release tags can differ from real streams (FFprobe languages are used only where probe data exists); sidecar detection does not parse `MM_PLAY_TIME.ini` timestamps; no real archive was touched.

## ۱۳. Phase 1 — مدیر داده مرکزی (Central Data Manager)

- وضعیت: `IMPLEMENTED` / `TESTED` (تست خودکار ویندوزی)؛ GUI و نصب ایزوله تأیید نشده. گزارش کامل: `EXOBOX-PHASE1-DATA-MANAGER-REPORT.md`.
- ماژول جدید `src-tauri/src/commands/data_manager.rs` با ۶ فرمان: `data_manager_status`, `data_manager_check_integrity`, `data_manager_select_catalog_dir`, `data_manager_pick_catalog_dir`, `data_manager_bind_volume`, `data_manager_backup_catalog`.
- مسیر داده تنظیم‌شده دیگر در حالت آفلاین/نبود دیتابیس به پوشه پیش‌فرض یا کاتالوگ پروژه برنمی‌گردد؛ حالت‌های `ok` / `missing` / `offline` / `volume_mismatch` / `invalid` گزارش می‌شوند و خواندن Organizer در حالت غیر `ok` متوقف می‌شود.
- هویت پایدار درایو با `storage_volume_id` (از `disk_identity::probe_root`) در `settings.json` ذخیره می‌شود (فیلد جدید، سازگار با تنظیمات قبلی).
- بررسی یکپارچگی با `PRAGMA quick_check` فقط‌خواندنی؛ پشتیبان با `VACUUM INTO` روی اتصال فقط‌خواندنی در `<catalog_dir>/Backups/` و تأیید سلامت نسخه پشتیبان. هیچ `catalog.sqlite3` جدیدی ساخته نمی‌شود.
- تست‌ها: `cargo test data_manager` → 8 passed, 0 failed؛ `cargo test organizer` → 38 passed, 0 failed؛ `npx tsc --noEmit` و `npm run build:web` موفق. بیلد نصب‌کننده در این مرحله دوباره اجرا نشد.

## ۱۴. Phase 1 Hardening (EXOBOX 1.2.0)

- `resolve_catalog` اکنون سه‌حالته بررسی هویت درایو را انجام می‌دهد: تطابق، عدم تطابق و «هویت فعلی قابل تشخیص نیست». حالت جدید `volume_unverified` در صورت وجود هویت ثبت‌شده و تشخیص‌نشدن قطعی هویت فعلی، خواندن کاتالوگ را متوقف می‌کند (fail closed).
- تغییر حرف درایو با همان هویت پایدار: `remap_catalog_dir` دنباله مسیر را روی ریشه جدید همان Volume بازمی‌سازد (`source = configured-remapped`). هیچ بایتی از کاتالوگ تغییر نمی‌کند.
- فرمان‌های قدیمی `catalog_set_storage_dir` و `catalog_pick_storage_dir` (مصرف‌کننده واقعی UI: `Film2MediaWorkspace.tsx` → `pickCatalogStorageDir`) پس از موفقیت، کاتالوگ را با `data_manager::select_catalog_at` اعتبارسنجی می‌کنند و `storage_volume_id` را ثبت می‌کنند؛ در صورت شکست، تنظیمات قبلی بازگردانده می‌شود. این دو فرمان تا مهاجرت کامل UI حذف نشدند.
- `backup_catalog_at`: خواندن تعداد عنوان‌های منبع پیش از پشتیبان (خطا به‌جای صفر)، `VACUUM INTO` فقط‌خواندنی، `PRAGMA quick_check` روی نسخه پشتیبان، مقایسه تعداد عنوان‌های منبع و پشتیبان، بررسی اندازه غیرصفر و SHA-256، حذف فایل ناقص در هر خطا و عدم تغییر کاتالوگ منبع. سه تست رگرسیون شکست اضافه شد.
- گردش‌کار CI ویندوز برای کامیت `500c52c` (run `51602620202`) موفق بود: Organizer/scanner/video-role tests، cargo check، بیلد NSIS و MSI، آپلود آرتیفکت (20,933,885 بایت) و انتشار prerelease.

## ۱۵. Phase 2 — Incremental Library Scanner (EXOBOX 1.2.0)

- ماژول جدید `src-tauri/src/commands/library_scanner.rs` با جدول‌های افزایشی در همان دیتابیس کتابخانه (`cinematec.db`): `library_scan_roots`، `library_scan_runs` (تاریخچه) و `library_scan_files` (کش اندازه/زمان تغییر هر فایل).
- اسکن افزایشی: فایل بدون تغییر دوباره پردازش نمی‌شود؛ فایل جدید، تغییرکرده و حذف‌شده (فقط پس از اسکن کامل و آنلاین Volume تأییدشده) از هم جدا می‌شوند. درایو آفلاین یا هویت نامطابق هرگز فایل‌ها را حذف‌شده علامت نمی‌زند.
- معیارهای واقعی پیشرفت: discovered، processed، remaining، files per second، current directory، added/modified/unchanged/removed/skipped/errors؛ رویداد `library-scan-progress`.
- لغو امن و ادامه افزایشی؛ بازیابی پس از قطع برنامه (`interrupted`)؛ هم‌زمانی محدود (4) و نوشتن دسته‌ای SQLite (هر 200 ردیف در یک تراکنش)؛ فقط‌خواندنی برای فایل‌های منبع؛ بدون FFprobe اضافه (طبقه‌بندی با `video_role`).
- فرمان‌ها: `library_scan_start`، `library_scan_cancel`، `library_scan_status`، `library_scan_history`، `library_scan_files`. توابع API فرانت‌اند اضافه شد؛ اتصال به UI Organizer در فازهای بعد.
- تست‌ها: 7 تست در `library_scanner` (اسکن اول، اسکن افزایشی، آفلاین/اتصال مجدد، لغو، بازیابی پس از ری‌استارت، چند Volume، درخت 100 فایلی) + 16 تست `data_manager` + 38 تست `organizer`. GUI و هارد واقعی تأییدنشده است.

## ۱۶. Internal Trash + Organizer folder-context fix (2026-12-24)

- جدول افزایشی `trash_items` (اسکیما ۴، با بکاپ پیش از مهاجرت) و ماژول `commands/trash.rs`: انتقال امن به `app_data_dir/trash/items/<uuid>/<file>`، ثبت مسیر/Volume/حجم/SHA-256/دلیل/Job، بازیابی با بررسی هویت درایو، SHA و تعارض بدون بازنویسی، و حذف دائمی فقط با تأیید صریح (فردی/گروهی)؛ بدون پاک‌سازی یا انقضای خودکار.
- TransferEngine در Move پس از تأیید مقصد و Finalizer، مبدأ را به Trash handler می‌سپارد؛ شکست handler مبدأ را دست‌نخورده می‌گذارد. مسیر قدیمی `mover.rs` و «افزودن قسمت جدید» هم در برنامه واقعی به همین سطل متصل شدند؛ Copy Only مبدأ را تغییر نمی‌دهد.
- صفحه «سطل بازیافت» با فیلتر/آمار/جزئیات و اقدام‌های Restore/Permanent delete اضافه شد.
- Organizer: `strip_extension` دیگر `Dark.S01`/`Movie.2024` را نمی‌برد و پوشه‌های دارای عنوان+فصل، فصل را به شناسایی می‌دهند؛ تست‌های batch برای `Dark/S01E01.mkv`، پوشه فارسی، `Dark.S01/01.mkv` و ورودی بدون `relativePath` اضافه شد.
- تست‌های اجراشده: `transfer_engine` (۳+۲۵ passed محلی)، تست مستقل `normalize` (۹ passed)، `tsc --noEmit` و `npm run build:web` موفق. در GitHub Actions run #21 (کامیت `8fe2a1f`، Windows GNU): `Main Tauri Rust check`، Core Rust tests شامل organizer/scanner/video_role/trash/mover، TransferEngine tests، و ساخت نصاب‌های NSIS و MSI همگی موفق شدند. نصب واقعی و بازبینی بصری UI روی ویندوز انجام نشده است. جزئیات Installer: `EXOBOX-Setup-windows-x64.exe` (9,916,514 بایت، SHA-256 `f0131218851050012d901033868779493886728b974bb775a27e7f091ac016ed`) و `EXOBOX-Setup-windows-x64.msi` (11,386,880 بایت، SHA-256 `1b5c5208f50656c403806f97b0a72e457b6957337f580282a0ef1882674ee55d`). جزئیات کامل در `EXOBOX-TRASH-AND-ORGANIZER-REPORT.md`.

## ۱۷. Phase 2 — Move اتمیک همان Volume با هویت واقعی Volume + تطبیق فایل‌های باقی‌مانده (۲۰۲۶-۱۲-۲۴)

- **مبنای شروع:** ریموت `0288e39` (شامل `749af04`)، `main` = `9e490bf`. گزارش ممیزی و نقشه راه: `EXOBOX-PHASE0-AUDIT.md` و `EXOBOX-MASTER-ROADMAP.md`.
- **موتور انتقال:** فیلدهای اختیاری `source_volume_id`/`destination_volume_id` در درخواست‌ها؛ ستون افزایشی `same_volume` در `transfer_jobs`؛ `request_same_volume` فقط برای `move` با دو هویت تأییدشده و برابر. رزرو فضای اضافه برای این حالت ۰ است (در enqueue، `reserve_again` و `release_terminal_reservations`).
- **rename اتمیک:** در Move همان Volume فایل با `tokio::fs::rename` جابه‌جا می‌شود (بدون `.part`/کپی/SHA مجدد/رکورد Trash)؛ اندازه مقصد بررسی می‌شود و در عدم تطابق تلاش بازگردانی به مبدأ انجام می‌شود. در شکست rename مبدأ دست‌نخورده است و مسیر کپی تأییدشده ادامه می‌یابد. اگر مقصد از قبل با حجم/هش ثبتی بخواند و مسیر مبدأ نباشد (قطع بین rename و ثبت DB)، کار با `done` تأییدشده ادامه می‌یابد.
- **میزبان:** `fsutil::same_volume` روی ویندوز از هویت واقعی Volume (`disk_identity::probe_root`) استفاده می‌کند و در هویت تأییدنشده `false` برمی‌گرداند (مسیر کپی ایمن). `transfer_queue.rs` با `volume_identity_token` هویت را به موتور می‌دهد و بررسی فضای اضافه را فقط برای Move همان‌Volume رد می‌کند (enqueue/retry/recovery). `mover.rs` در مسیر واقعی Move همان‌Volume هم rename اتمیک می‌کند (`transfer_entries_with_volume`).
- **Organizer:** دکمه/فیلتر/کارت داشبورد «تطبیق فایل‌های باقی‌مانده» با `isRemainingEntry`؛ موارد مشکوک خودکار تأیید نمی‌شوند و تصمیم دستی/نادیده‌گرفتن حفظ می‌شود.
- **تست‌ها:** `cargo test` موتور → ۳ unit + ۲۹ سناریو (شامل ۲۴ rename اتمیک، ۲۵ تعارض بدون بازنویسی، ۲۶ کپی+Trash بین Volume، ۲۷ بازیابی پس از قطع)؛ تست جدید `mover::`؛ اسکریپت مسیر Organizer → ۱۷ پاس؛ `tsc --noEmit` و `npm run build:web` موفق. **CI ویندوز run #25 روی `588756d`: completed/success — VERIFIED** (TypeScript check، Organizer path integrity checks، Web build، TransferEngine tests، Main Tauri Rust check، Core Rust tests شامل `mover::`، NSIS/MSI و build 25). نصاب‌ها: `EXOBOX-Setup-windows-x64.exe` (9,922,272 بایت، SHA-256 `8f0592e71e568a8fffee3ba38e3e71295785baaef78670f302ce38fcc69fc06f`) و `EXOBOX-Setup-windows-x64.msi` (11,395,072 بایت، SHA-256 `f95034dd321ac739240799ba0a49cc9552c46ea3fa9d6ea30ac7690205cc0e9b`). تست دستی GUI/نصب/هارد واقعی ویندوز NOT VERIFIED.

## ۱۸. Organizer & Series Intelligence Architecture Correction (2026-12-25)

- **Branch/commit:** `feature/storage-completion`; commits `acf6259`, `214cf8f`, `88aef5e` (+ docs `[skip ci]`); `main` untouched (`b95e0de`). No schema change, no migration, no change to `transfer_engine`/`mover.rs`, no data deleted.
- **Root causes fixed:** BUG-011 `identity_matches` merged distinct episode/version files by title+type+year (and dropped the new id) → physical source/primary path and series/season/episode identity now win; `upsert_item` returns the stored id and the UI refuses to enqueue if it differs. BUG-012 `insert_item` used `DELETE FROM seasons` → additive UPSERT merge of season rows (episode-file union, non-shrinking count, preserved folder path/name). BUG-013 `is_file_leaf` treated any dotted segment as a file and folder names lost trailing words as fake extensions → pure `organizer/series.rs` (`is_file_leaf`, `folder_title_candidate`, `merge_episode_files`, `merge_episode_count`, `same_destination_text`, `organizer_series_block_reason`) and `normalize::parse_folder_name`. BUG-014 preview vs backend path drift → pure `src/utils/destinationPlan.ts` mirroring Rust rules; backend compares `expectedDestination` at enqueue and stops on mismatch; series identity guard in UI and backend.
- **Logical aggregation:** `aggregateSeries` builds Series → Season → Episode → files/extras from per-file MediaItems; versions of one episode stay together; unknown season/episode never becomes fake Season 01 / Episode 01; extras excluded from episodes.
- **Tests:** standalone `rustc --test` (normalize + series) 18 passed; `npx tsx scripts/organizer-series-architecture-test.ts` 10 checks; `scripts/organizer-path-integrity-test.ts` 17 checks; 5 new Rust tests in `organizer::tests`; `npx tsc --noEmit`; `npm run build:web`.
- **CI:** run `51723260864` on `88aef5e` completed / success (TS checks, organizer series checks, web build, TransferEngine tests, main Rust check, core Rust tests incl. new organizer tests, NSIS/MSI build, build 27 prerelease). Earlier run `51722105128` failed only on the new `Series.Name` test and was fixed by `88aef5e`.
  - `EXOBOX-Setup-windows-x64.exe` — 9,925,692 bytes — SHA-256 `ecea2214ce32f60009d5acc8523d26ace4b9e00a6b0ecbd0348b586594a51f64`
  - `EXOBOX-Setup-windows-x64.msi` — 11,399,168 bytes — SHA-256 `7ff1f4f79fb3615e47b859bcd71bbb10e58ef191de7b16bf459da4e5b3d50f72`
- **Not verified:** installer install, Windows GUI and real-drive tests (Dark multi-season, Copy Only, Pause/Resume/Recovery) — BLOCKED in the Linux VM. See `EXOBOX-ORGANIZER-SERIES-ARCHITECTURE-REPORT.md`.
