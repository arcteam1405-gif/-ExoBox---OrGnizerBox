# EXOBOX 1.2.0 — Library Health Check — Phase 0 Audit

- تاریخ: ۲۰۲۶-۱۲-۲۵
- شاخه: `feature/storage-completion`
- HEAD بررسی‌شده: `a7b7f8e` (remote هم‌تراز؛ `git ls-remote` بررسی شد)
- `main`: `b95e0de` — دست‌نخورده
- آخرین CI ویندوز روی این شاخه: run `51806038514` روی `17e7392` — completed / success — Release **build 31**، NSIS SHA-256 `54177f253b1ed57f6f2382251c4735a114822c2b9485bbd766fef5e9cd065f23`.
- دامنه این مرحله: **فقط ممیزی؛ هیچ کدی، اسکیما، فایل یا پایگاه‌داده‌ای تغییر نکرد.**
- `.vibe-changes/` در این محیط وجود ندارد/BLOCKED؛ مستندات در ریشه به‌روزرسانی می‌شوند.

> هر ادعای این گزارش از خواندن کد واقعی روی همین شاخه است. هیچ تستی در این مرحله اجرا نشد (ممیزی فقط‌خواندنی). GUI ویندوز، نصب build 31 و آرشیو واقعی **NOT VERIFIED** هستند.

---

## 1. خلاصه اجرایی

EXOBOX برای Library Health Check زیرساخت‌های مفیدی دارد، اما هیچ قابلیت یکپارچه‌ای برای «بررسی سلامت کتابخانه» وجود ندارد:

| حوزه مورد نیاز | چه چیزی واقعاً در کد هست | وضعیت برای Health Check |
|---|---|---|
| Library Scanner | `library_scanner.rs` با جدول‌های `library_scan_roots/runs/files`، اسکن افزایشی، آفلاین‌امن، تشخیص Volume mismatch، Cancel، بازیابی اسکن قطع‌شده | موجود ولی **جدا از `media_items`**؛ هیچ UI مصرف‌کننده ندارد؛ SHA-256 ندارد |
| اسکیمای DB/رسانه | `001_init.sql` + ستون‌های افزایشی `migrate_path_indexes`؛ `media_items`، `seasons`، `trash_items`، `transfer_jobs`، `storage_volumes`، `library_scan_*` | ستون/جدول «سلامت، هش محتوا، وضعیت پوستر/بک‌دراپ» وجود ندارد |
| تطبیق کاتالوگ | `organizer.rs` (`organizer_identify_media/batch`، `load_poster_path`، `catalog_search_at`) روی `catalog.sqlite3`؛ `series_id` از Stage C | موجود؛ برای اعتبارسنجی artwork باید بازاستفاده شود |
| دریافت/کش artwork | `enrichment.rs` (جستجو/جزئیات TMDB، دانلود پوستر به `poster-cache` به‌صورت data URL، برگرداندن `backdropUrl` فقط به‌صورت لینک)، `local_assets.rs` (پوستر/بک‌دراپ/بنر محلی)، `mover.rs::save_poster` | **بک‌دراپ دانلود/کش/ذخیره نمی‌شود**؛ وضعیت مستقل Poster/Backdrop وجود ندارد؛ اعتبارسنجی سخت‌گیرانه شناسه/سال/عنوان و بکاپ قبل از جایگزینی وجود ندارد |
| تشخیص تکراری | فقط `scripts/audit_duplicates.py` برای **رکوردهای عنوان کاتالوگ** (غیرمخرب، بدون هش فایل) | تشخیص تکراری فایل رسانه با SHA-256 وجود ندارد |
| ابزار SHA-256 | `mover.rs::sha256_of` (خصوصی)، `trash.rs::sha256_file` (خصوصی)، `db/backup.rs::sha256_file` (عمومی) | تابع مشترک/مدل هش برای اسکن کتابخانه وجود ندارد؛ هیچ جدول هش فایل رسانه نیست |
| TransferEngine | `src-tauri/transfer_engine` (صف پایدار، Pause/Resume/Cancel/Retry/Skip، بی‌اثر بودن restart، هم‌زمانی بر اساس دیسک فیزیکی، Verify)، `commands/transfer_queue.rs`، `commands/mover.rs` | قابل بازاستفاده؛ اما هیچ API عمومی برای «به Trash بردن یک فایل تأییدشده» بیرون از جریان انتقال نیست |
| Trash و Restore | `trash.rs` (`trash_transfer_source`، `restore_trash_item_at`، `purge_*`)، `TrashWorkspace.tsx` | قابل بازاستفاده و سخت‌گیرانه (اندازه/SHA-256/هویت Volume/عدم overwrite). `trash_transfer_source` فقط internal است و Tauri command نیست |
| هویت Volume و ذخیره‌سازی | `disk_identity.rs` (`probe_root`، `storage_volumes`، `remap_root`/`resolve_binding`)، `drives.rs::get_storage_overview` | هویت پایدار موجود است؛ گزارش مسیر ذخیره‌سازی فقط capacity/free/reserved/title_count دارد. media size/dup/missing/uncatalogued/reclaimable ندارد |
| Recovery و Journal | `library_scan_runs` (تاریخچه اسکن، `interrupted`)، `transfer_jobs` + `transfer_journal`، `trash_items`، `storage_jobs` | «Recovery Center» برای رسانه‌های مفقود و «Operation History» واحد سلامت وجود ندارد |
| UI و ناوبری کتابخانه | `App.tsx`، `AppSidebar.tsx`، `navigation.ts`، `MediaGrid.tsx` | نمای کتابخانه هیچ وضعیت دسترسی فایل ندارد و موارد مفقود را جدا نمی‌کند؛ هیچ ورودی «Library Health Check» وجود ندارد؛ APIهای `library_scan_*` در `api.ts`/`types.ts` هستند ولی **هیچ UI مصرف‌کننده ندارند** |

نتیجه: Library Health Check یک **افزونه افزایشی** روی همین معماری است، نه بازنویسی. هیچ‌کدام از تصمیم‌های تأییدشده کاربر با مانع معماری روبه‌رو نیست، اما چند شکاف واقعی باید پر شود (بخش ۳ و ۴).

---

## 2. بررسی واقعی مسیرها (file:line)

### 2.1 Library Scanner
- `src-tauri/src/commands/library_scanner.rs`
  - اسکیما: جدول‌های `library_scan_roots`، `library_scan_runs`، `library_scan_files` (`ensure_schema`, حدود خط ۳۹). ستون‌ها: `status` (`present`/`removed`)، `size_bytes`، `modified_ms`، `role`، `volume_id`. **ستون هش وجود ندارد.**
  - `scan_root_at` (حدود ۳۹۷): WalkDir فقط‌خواندنی؛ فیلتر ویدیو با `video_role::accepts_name`؛ پردازش دسته‌ای و افزایشی بر اساس `size + modified`؛ سقف `SCAN_FILE_LIMIT`.
  - آفلاین‌امن: اگر ریشه موجود نباشد وضعیت `offline` و هیچ فایلی `removed` نمی‌شود (حدود ۴۱۲).
  - هویت Volume: `saved_root_volume` + `data_manager::check_saved_identity`؛ در `volume_mismatch` توقف fail-closed و بدون علامت‌زدن حذف (حدود ۴۵۰).
  - حذف فقط پس از اسکن کامل آنلاین و Volume تأییدشده (حدود ۶۹۰)؛ اسکن لغوشده/ناقص حذف علامت نمی‌زند.
  - `recover_interrupted_runs` (حدود ۲۴۶): ران‌های `running` بعد از قطع برنامه `interrupted` می‌شوند.
  - فرمان‌ها (انتهای فایل): `library_scan_start/cancel/status/history/files`. در `lib.rs` ثبت شده‌اند.
- **نکته مهم:** Scanner فقط فایل‌های روی دیسک را در `library_scan_files` ثبت می‌کند و **به `media_items` وصل نیست**. هیچ کدی `library_scan_files.removed` را به رکورد رسانه یا نمای کتابخانه منتقل نمی‌کند. `enrichment`/`probe_cache` هم در این اسکن استفاده نمی‌شوند.
- تست‌ها: ۷ تست در `library_scanner::tests` (شامل آفلاین، mismatch، Cancel، interrupted، چند Volume).

### 2.2 اسکیمای پایگاه‌داده و `media_items`
- `db/migrations/001_init.sql`: `storage_drives` (با `root_path`, `capacity_bytes`, `used_bytes`)، `media_items`، `seasons`، `actors`، `media_cast`، `site_profiles`.
- `db/mod.rs`:
  - `SCHEMA_VERSION = 4` (خط ۱۷)؛ پیش از هر ارتقا اگر DB وجود داشته باشد `backup::backup_before_migration` اجرا می‌شود (حدود ۶۶) و در صورت شکست بکاپ، Migration متوقف می‌شود. این مکانیزم آماده Phase 1 است (افزایش نسخه + بکاپ خودکار).
  - `migrate_path_indexes` (حدود ۱۶۳): ستون‌های افزایشی `primary_file_path`، `poster_path`، `trailer_path`، `metadata_path`، `age_rating`، `is_kids`، `needs_review`، و Stage C: `series_id`، `season_number`، `episode_number`، `episode_title`، `media_role`؛ `seasons.folder_path`.
  - جدول‌های دیگر در `init`: `inbox_folders`, `extension_queue`, `transfer_journal`, `storage_reservations`, `storage_jobs`, `transfer_engine::schema` (`transfer_jobs`, `transfer_files`), `library_scan_*`، `trash_items`.
- `media_items` مکان‌های فایل/مسیر: `source_path`، `target_folder_path`، `primary_file_path`، `poster_path`، `trailer_path`، `metadata_path`، `media_format`، `primary_file_name`، `drive_id`، `total_size_bytes`؛ و `seasons.folder_path`/`episode_files_json`؛ `media_files` JSON (`primary_file_path`, `total_size_bytes`, ... در `models.rs`).
- چیزهایی که **در DB نیست**: هش محتوای فایل رسانه، وضعیت سلامت/دسترسی، وضعیت مستقل پوستر/بک‌دراپ، زمان آخرین بررسی، تاریخچه عملیات سلامت، مسیر کش‌شده فایل‌های مفقود، «کپی پشتیبان عمدی».
- `drive_id` تنها پیوند رکورد به هارد است؛ هویت Volume در `storage_drives.volume_guid/volume_serial` و جدول `storage_volumes` نگهداری می‌شود. رکوردهای قدیمی می‌توانند بدون هویت Volume باشند → بررسی سلامت باید محافظه‌کار باشد.

### 2.3 تطبیق کاتالوگ
- کاتالوگ جدا در `catalog.sqlite3` (مسیر با `data_manager::resolve_catalog` / `organizer::resolve_catalog_dir`).
- `organizer.rs`:
  - `identify_media_at` / `identify_batch_at` (حدود ۲۰۱۴ / ۱۹۷۶) با کاتالوگ آفلاین + `sidecar`؛ شناسه‌ها `imdb_id`/`tmdb_id` از `titles`؛ `poster_path` از جدول `assets` با `kind='poster' AND status='ok'` (`load_asset_path`/`load_poster_path`، حدود ۵۰۵–۵۲۸).
  - Stage C `media_items.series_id` شناسه کاتالوگ را حفظ می‌کند.
  - `ranking.rs` تطبیق بر اساس شناسه و عنوان/سال.
- `catalog_scraper/store.py`: جدول `assets` فقط `kind IN ('poster','banner','actor_photo')` دارد (خطوط ۱۲۷–۱۴۱) — **backdrop در کاتالوگ نیست**؛ بک‌دراپ فقط از TMDB `enrichment` می‌آید.
- `movies/series` در `media_items` `tmdb_id` دارند؛ بعضی رکوردها `series_id` (کاتالوگ) دارند.

### 2.4 دریافت و کش artwork
- `enrichment.rs`:
  - `enrich_inner`: TMDB search (`pick_match` با امتیاز عنوان/سال) → details → پوستر `image.tmdb.org` دانلود و در `app_dir/poster-cache/{kind}-{tmdb_id}-{hash}.{ext}` ذخیره و به‌صورت data URL برگردانده می‌شود (`download_poster_data_url`). `backdrop_url` فقط لینک متنی از TMDB است؛ **دانلود/کش/ذخیره دیسکی ندارد**.
  - `from_local_folder` → `local_assets::discover`: پوستر/بک‌دراپ/بنر/تریلر/متادیتای داخل پوشه را می‌خواند (`LocalAssets`). پوستر به data URL تبدیل می‌شود.
  - اعتبارسنجی تطبیق فقط امتیاز عنوان/سال است؛ تأیید سخت‌گیرانه `tmdb_id`/`catalog_id` در مقابل شناسه موجود رکورد انجام نمی‌شود.
- `local_assets.rs`: نام‌های شناخته‌شده پوستر/بک‌دراپ/بنر/تریلر (خطوط ۱۲–۳۲)، `discover` (خط ۳۲۴). این فهرست مستقیماً برای «وجود/صحت artwork محلی» قابل استفاده است.
- `mover.rs`: `save_poster` (خط ۵۰۰) پوستر را هنگام بسته‌بندی پوشه مقصد می‌نویسد؛ فقط وقتی `outcome.poster.is_none()` (خط ۸۰۲) و در حالت `!overwrite` پوستر موجود بازاستفاده می‌شود (`existing.poster`). اما `save_poster` خودش فایل `poster.{ext}` را بدون بکاپ می‌نویسد و در حالت `overwrite=true` (مسیر بازنویسی) می‌تواند پوستر موجود را عوض کند — برای Phase 4 باید مسیر امن Brush/بکاپ اضافه شود.
- در نمای کتابخانه: `MediaGrid.tsx`/`Dashboard.tsx`/`MovieDetailsDrawer` از `item.posterUrl` استفاده می‌کنند؛ `PosterImage` در خطای تصویر fallback نشان می‌دهد. `backdropUrl` فقط در `MovieTheater` به‌عنوان پوستر بزرگ استفاده می‌شود. وضعیت «پوستر هست/نیست» فقط از رشته `posterUrl` استنباط می‌شود (`utils/completeness.ts`) — نه از فایل واقعی روی دیسک.

### 2.5 تشخیص تکراری
- جست‌وجوی کد: هیچ تشخیص تکراری فایل رسانه‌ای در Rust/TS وجود ندارد.
- تنها ابزار: `scripts/audit_duplicates.py` — ممیزی **رکوردهای عنوان کاتالوگ** (SQLite read-only)، طبقه‌بندی `confirmed_duplicate/high_confidence/ambiguous/...`، بدون هش فایل و بدون UI.
- SHA-256 موجود:
  - `src-tauri/src/commands/mover.rs::sha256_of` (خصوصی) — تأیید کپی مقصد در انتقال.
  - `src-tauri/src/commands/trash.rs::sha256_file` (خصوصی) — انتقال به Trash و بازیابی.
  - `src-tauri/src/db/backup.rs::sha256_file` (عمومی، همگام) — بکاپ DB.
  - کتابخانه `sha2` در crate موجود است.
- `media.mp4`/Stage D (نسخه‌های با کیفیت مختلف، چند صدا، زیرنویس) طبق مستندات قبلی پیاده‌سازی نشده؛ کلیدهای هویت Stage C (`episode_identity_key`/`file_identity_key`) برای جدا نگه‌داشتن نسخه‌ها و قسمت‌ها قابل بازاستفاده‌اند.

### 2.6 TransferEngine و mover
- `src-tauri/transfer_engine/src/lib.rs`: صف پایدار در `transfer_jobs`/`transfer_files`؛ `recover()` در استارتاپ (`lib.rs` خطوط حدود ۲۰۸–۲۳۵) کارهای `running/finalizing/cancelling` را بازیابی می‌کند؛ Pause/Resume/Cancel/Skip/Retry/priority؛ محدودسازی هم‌زمانی بر اساس دیسک فیزیکی؛ temp file + Verify؛ اتصال Finalizer و Trash handler تزریق می‌شود.
- `commands/transfer_queue.rs`: فرمان‌های `enqueue_transfer_job` و کنترل‌های صف؛ `revalidate_recovered_jobs`؛ اعتبارسنجی مقصد/فضا/هویت هارد/گیت سریال Stage C.
- `commands/mover.rs`: `move_media_to_drive`, `add_new_episodes`, `download_media_assets`, `finalize_queue_job` و مسیر قدیمی atomic move. `transfer_journal` در مسیر قدیمی `mover.rs` نوشته می‌شود (حدود ۱۲۳۹)؛ صف جدید جدول خودش را دارد.
- قابلیت‌های قابل بازاستفاده برای Health Check: `trash_transfer_source` (بدون Tauri command)، `transfer_engine::validate_destination`/`scan_source_entries`، مکانیزم SHA-256، recovery پس از قطع.
- محدودیت: هیچ API برای «انجام عملیات گروهی با تأیید کاربر و ثبت در تاریخچه سلامت» وجود ندارد؛ باید لایه نازک جدید روی همین سرویس‌ها ساخته شود (بدون موتور حذف جدید).

### 2.7 Trash و Restore
- `trash.rs`: جدول `trash_items` (`state`: `recoverable/restored/purged`، `original_volume_id`, `sha256`, `reason`, `operation`, `media_id`...).
  - `trash_transfer_source` (خط ۴۷۸): فقط فایل موجود، اندازه تأییدشده، SHA-256، انتقال تأییدشده به پوشه `app_dir/trash/items/{id}/...`، ثبت رکورد پس از موفقیت فایل؛ در شکست ثبت، فایل برمی‌گردد.
  - `restore_trash_item_at` (حدود ۶۱۰): بررسی اندازه و SHA-256 فایل Trash، آفلاین‌بودن/تغییر هویت درایو اصلی، جلوگیری از overwrite، انتقال تأییدشده و rollback DB در خطا.
  - `purge_trash_item_at`/`purge_trash_items_at`: حذف دائمی با تأیید صریح (command جدا).
  - فرمان‌ها: `trash_list_items`, `trash_restore_item`, `trash_purge_item`, `trash_purge_items` (در `lib.rs`). `trash_transfer_source` فرمان نیست.
- `TrashWorkspace.tsx`: فهرست، فیلترها (`recoverable/restored/purged/missing`)، انتخاب گروهی، بازیابی/حذف دائمی با تأیید.
- برای پاک‌سازی تکراری‌ها: باید یک command جدید (مثلاً «trash approved duplicate») فقط به `trash_transfer_source` وصل شود و هیچ موتور حذف جدیدی ساخته نشود.

### 2.8 هویت Volume و گزارش ذخیره‌سازی
- `disk_identity.rs`: `VolumeSnapshot` (stable_id, volume_guid, volume_serial, physical_disks, drive_letter, mount_paths, file_system, media_type, bus_type, total/free, read_only, connected, removable, role, identity_confirmed)؛ `probe_root` (خط ۵۷۸) روی ویندوز از WinAPI؛ `record_volume`/`list_volumes` روی جدول `storage_volumes` (خطوط ۶۶۳–۷۶۹)؛ `remap_root` (خط ۹۶) و `resolve_binding` (خط ۱۲۵) برای پیدا کردن Volume در حرف درایو جدید؛ `unique_volume_key`.
- `data_manager::check_saved_identity` / `SavedIdentityCheck::{Match, Mismatch, Unknown}` برای مقایسه هویت ذخیره‌شده؛ `remap_catalog_dir` برای جابه‌جایی Root کاتالوگ. `commands/data_manager.rs` (16 تست).
- `drives.rs::get_storage_overview` (خط ۸۷۳): برای هر هارد `DriveCapacityView` (capacity, free, reserved, allocatable, fill, title_count, online, identity_status: confirmed/replaced/offline/unknown). جمع ظرفیت فقط Volumeهای آنلاین یکتا. `real_volume_space`.
- شکاف‌ها برای Phase 5: حجم رسانه‌های کتابخانه، حجم تکراری‌های دقیق، تعداد مفقودها، فایل‌های بی‌کاتالوگ (فایل‌های `library_scan_files` که به هیچ `media_items` وصل نیستند)، فضای قابل بازپس‌گیری با تفکیک «کپی پشتیبان عمدی».

### 2.9 Recovery و Operation Journal
- `library_scan_runs` تاریخچه اسکن + وضعیت `interrupted` + `recover_interrupted_runs`.
- `transfer_jobs`/`transfer_files` + `recover()` موتور انتقال + `transfer_journal` (مسیر قدیمی mover).
- `trash_items` وضعیت بازیابی/حذف.
- **وجود ندارد:** مرکز بازیابی رسانه‌های مفقود؛ جست‌وجوی فایل جابه‌جاشده و اتصال مجدد به همان `media_id`؛ تاریخچه یکپارچه «عملیات سلامت» (verify/duplicate cleanup/artwork repair/recovery).

### 2.10 UI و ناوبری کتابخانه
- `App.tsx`: `workspaceMode`ها در `navigation.ts`؛ کتابخانه با `libraryFilters` روی همان آرایه `library` فیلتر می‌شود (حدود ۴۹۶) و هیچ بررسی دسترسی/فایل ندارد. `load_app_snapshot` کتابخانه را از SQLite می‌خواند.
- `AppSidebar.tsx` (گروه‌ها حدود ۷۰–۱۳۲): اصلی؛ کتابخانه: همه/فیلم/سریال/انیمیشن/علاقه‌مندی؛ سازمان‌دهی (Organizer، موارد ناقص، پوشه‌های خام، افزودن، بازیگران)؛ ذخیره‌سازی (هاردها، صف انتقال، تاریخچه انتقال، سطل بازیافت)؛ منابع داده (پایگاه‌داده فیلم‌ها، اعتبارسنجی متادیتا، افزونه‌ها)؛ سامانه.
- ورودی «Library Health Check» وجود ندارد. `MetadataVerification.tsx` فقط فیلدهای متادیتا (پوستر/کارگردان/...) را با TMDB مقایسه می‌کند، نه فایل واقعی.
- APIهای `library_scan_*` در `api.ts` (خطوط ۹۷۴–۱۰۱۶) و `types.ts` هستند اما **هیچ کامپوننتی آن‌ها را import نمی‌کند**.
- `files.rs::inspect_paths` (خط ۲۰۸) دسته‌ای مسیرها را بررسی می‌کند و در Organizer و Drives استفاده شده — نه در نمای کتابخانه.
- `files.rs::PathStatus` (خط ۱۸): `available | missing | offline | permission_denied | unknown`. برای Phase 1 کافی نیست (`path_changed` و `corrupt` و هویت Volume ندارد).

### 2.11 رفتارهای حساس برای حفاظت داده
- `media::delete_media_item` (خط ۱۴۲۸) رکورد `media_items` را **مستقیماً و بدون Trash حذف می‌کند** (فایل روی دیسک را حذف نمی‌کند). در Health Check نباید برای موارد مفقود استفاده شود.
- `files::reconcile_moved_inner` وضعیت `organization_status` را از `moved` به `ready` برمی‌گرداند؛ یک mutation است و Verification فقط‌خواندنی نباید آن را صدا بزند.
- `media::save_library`/`upsert_media_item` فیلدهای مسیر/هویت ذخیره‌شده را با `StoredPaths`/`keep_path` حفظ می‌کنند؛ اگر وضعیت سلامت داخل `media_items` گذاشته شود باید همین مکانیزم حفظ یا جدول جدا برای سلامت استفاده شود (پیشنهاد: جدول جدا).
- `delete_drive` در `drives.rs` وجود دارد؛ در راستای «حذف نکردن هویت کاتالوگ/رکورد» باید در مراحل بعد فقط روی داده‌های سلامت اثر بگذارد.

---

## 3. شکاف‌ها نسبت به هر فاز

### Phase 1 — Library Verification (پیاده‌سازی نشده)
- نیاز به بررسی هر `media_items`: وجود فایل/پوشه، هویت Volume (از `drive_id` → `storage_drives.volume_guid/serial`، `storage_volumes`، `drive_id` نامعتبر)، مسیر واقعی (ترکیب `primary_file_path`، `target_folder_path`، `source_path`، `media_files` JSON، `seasons`)، اندازه واقعی در برابر `total_size_bytes`، خوانایی، صحت رسانه (FFprobe در صورت وجود، وگرنه heuristic/unknown)، هویت کاتالوگ (`series_id`/`tmdb_id`/`title+year`).
- وضعیت‌های لازم: `healthy, missing, offline, permission_denied, path_changed, corrupt, unknown` — دو مورد آخر در کد فعلی نیست؛ `path_changed` با `disk_identity::remap_root`/`resolve_binding` قابل تشخیص است (Volume تأییدشده روی حرف درایو جدید).
- قواعد حیاتی: Volume آفلاین هرگز missing نشود؛ Volume تأییدشده اما مسیر رفته → `path_changed`؛ رکوردها هرگز حذف نشوند؛ آرشیو واقعی دست‌نخورده بماند؛ Verification فقط‌خواندنی و مقاوم به قطع (ذخیره تدریجی پیشرفت).
- ذخیره نتیجه: جدول افزایشی جدید (مثلاً `library_health_checks`/`media_health`) یا ستون افزایشی — با حفظ جدایی از `StoredPaths` و افزایش `SCHEMA_VERSION` تا بکاپ خودکار Migration اجرا شود.

### Phase 2 — Duplicate Detection (پیاده‌سازی نشده)
- نیاز به کاندیدسازی با نام فایل + اندازه دقیق + متادیتا (و در صورت وجود مدت/کدک از `probe_cache`) و سپس **فقط** SHA-256 کامل برای اثبات یکسانی محتوایی.
- هیچ هش فایل رسانه‌ای در DB نیست؛ کش هش (path/size/mtime → sha256) باید افزایشی باشد و با تغییر فایل باطل شود.
- نیاز به تشخیص و تفکیک: عنوان یکسان با فایل متفاوت؛ نام+اندازه یکسان با محتوای متفاوت (باید رد شود)؛ یکسان بایت‌به‌بایت؛ نسخه‌های با کیفیت متفاوت (جدا بمانند؛ کلیدهای Stage C کمک می‌کنند)؛ کپی‌های پشتیبان عمدی روی Volumeهای مجزا (جدا بمانند مگر تأیید صریح).
- انتخاب کپی canonical: سلامت/دسترسی/فراوانی ارجاع کاتالوگ/مسیر ذخیره‌سازی.
- پاک‌سازی تأییدشده: فقط از مسیر `trash_transfer_source` (نیاز به wrapper فرمان با تأیید صریح)؛ هیچ حذف دائمی خودکار و هیچ موتور حذف جدید.
- UI مرور تکراری‌ها: همه مکان‌ها، هویت Volume، اندازه، هش، سلامت، کپی پیشنهادی، فضای قابل بازپس‌گیری تخمینی.

### Phase 3 — Missing Media Recovery (پیاده‌سازی نشده)
- نمای فعال کتابخانه (App.tsx) باید موارد `missing` را پنهان کند (نه `offline`) بدون حذف رکورد؛ `fa`/`library` هنوز ستون/فیلتر سلامت ندارد.
- Recovery Center: حفظ `media_id`، `series_id`، متادیتا، artwork، مسیرهای تاریخی؛ جست‌وجوی فایل‌های جابه‌جاشده با مسیر قبلی/نام/اندازه/هش/عنوان و سال/متادیتای فنی؛ اتصال مجدد به همان رکورد (به‌روزرسانی مسیر و هویت Volume، بدون رکورد جدید)؛ بازبینی دستی برای موارد نامطمئن.
- زیرساخت قابل بازاستفاده: `library_scanner` (فهرست فایل‌ها)، `probing`/`local_assets`، `media::upsert_item` (حفظ هویت Stage C)، `files::inspect_paths`.

### Phase 4 — Artwork Repair (پیاده‌سازی نشده)
- وضعیت مستقل Poster و Backdrop وجود ندارد. پوستر در `poster_url` (اغلب data URL) و `poster_path` ذخیره می‌شود؛ بک‌دراپ فقط `backdrop_url` (لینک) و مسیر محلی در `local_assets` است. برای کتابخانه، محل ذخیره بک‌دراپ و کش آن وجود ندارد.
- بازاستفاده از `enrichment.rs`/`tmdb.rs`/`catalog` (`assets kind='poster'` با `status='ok'`) و `local_assets::discover`.
- نیاز به اعتبارسنجی دقیق تطبیق (عنوان + سال + `tmdb_id`/catalog id) پیش از پذیرش نتیجه؛ حفظ artwork معتبر موجود؛ عدم جایگزینی با تطبیق نامطمئن؛ بکاپ قبل از هر جایگزینی تأییدشده؛ وضعیت retry/error مستقل.

### Phase 5 — Storage Audit (پیاده‌سازی نشده)
- `get_storage_overview` فقط capacity/free/reserved/fill/title_count دارد.
- نیاز به گزارش هر Volume: capacity، used/free، حجم رسانه‌های کتابخانه، حجم تکراری‌های دقیق، تعداد مفقود، فایل‌های بی‌کاتالوگ، فضای قابل بازپس‌گیری — با «کسر نکردن» کپی‌های پشتیبان عمدی از reclaimable.

### Phase 6 — Unified Health UI (پیاده‌سازی نشده)
- نیاز به ورودی جدید در ناوبری کتابخانه (WorkspaceMode/NavTarget جدید در `navigation.ts`، `AppSidebar.tsx`، `App.tsx`) با: خلاصه سلامت، بررسی فایل، Recovery Center، تعمیر artwork، مرور تکراری، ممیزی ذخیره‌سازی، تاریخچه عملیات.
- همه اقدام‌های جابه‌جایی/حذف باید تأیید صریح کاربر بگیرند؛ پیشرفت/لغو/ازسرگیری/تلاش مجدد/خطای دقیق؛ الگوی UI موجود (نمایش خطای فارسی، توقف با Cancel، warning کارت‌ها) قابل الگوبرداری است.

### تست‌ها و CI
- شش اسکریپت تست TS در `scripts/` (Organizer path/architecture/Stage B/C/debug) + تست‌های Rust ماژول‌ها (شمارش فعلی: `backend_tests` ۵۹، `organizer` ۳۹، `video_role` ۲۰، `data_manager` ۱۶، `scanner` ۱۳، `series` ۱۲، `normalize` ۱۱، `disk_identity` ۱۰، `files` ۱۰، `trash` ۹، `library_scanner` ۷، `mover` ۷، …).
- CI `.github/workflows/windows-release.yml`: فیلترهای تست Rust فعلی `organizer::`, `scanner::`, `video_role::`, `trash::`, `mover::`, `files::` هستند (فیلتر `scanner::` ماژول `library_scanner` را هم به‌صورت substring پوشش می‌دهد). **تست‌های `disk_identity::`, `data_manager::`, `enrichment::`, `local_assets::` در این فیلترها نیستند.** ماژول‌های جدید Health Check باید مراحل تست مخصوص خود را در workflow بگیرند.
- هیچ `rustc`/`cargo` روی Linux VM نیست؛ کامپایل/تست Rust فقط در CI ویندوز. تست TS با `npx tsx` و typecheck با `npx tsc --noEmit` محلی اجرا می‌شود.
- تست‌های سناریویی موردنیاز (missing/offline/تغییر حرف درایو/permission/duplicates/… ) هنوز نوشته نشده‌اند؛ همه باید synthetic و در پوشه موقت باشند و به آرشیو واقعی دست نزنند.

---

## 4. ریسک‌ها و تصمیم‌های طراحی پیشنهادی برای فازهای بعد

1. **رکوردهای قدیمی بدون هویت Volume:** `drive_id` ممکن است NULL یا هارد بدون `volume_guid` باشد. قانون پیشنهادی: اگر ریشه درایو موجود نیست و هویت قابل تأیید نیست → `unknown`/`offline` محافظه‌کارانه، هرگز `missing` تا زمانی که وجود نبود مسیر روی Volume آنلاین و تأییدشده اثبات شود.
2. **تغییر حرف درایو:** ابتدا با هویت Volume (`storage_volumes`/`storage_drives`) `path_changed` تشخیص داده شود و مسیر جدید از `remap_root` پیشنهاد شود؛ `missing` فقط وقتی Volume همان است و تأیید شده و مسیر نیست.
3. **چند مسیر برای یک رکورد سریال:** یک رکورد `series` ممکن است چند فایل (فصل‌ها) داشته باشد. Verification باید همه مسیرهای شناخته‌شده را بررسی کند و بدترین وضعیت را با جزئیات هر منبع برگرداند (یک فایل مفقود ≠ کل سریال مفقود، مگر همه فایل‌ها مفقود باشند).
4. **افزایش اسکیما:** فقط جدول‌های افزایشی جدید (CREATE TABLE IF NOT EXISTS) + `SCHEMA_VERSION` بالاتر تا `backup_before_migration` بکاپ بگیرد؛ هیچ ستون موجودی حذف/تغییر نوع نشود. تست Migration/بکاپ موجود (`db::backup`/`backend_tests`) باید سبز بماند.
5. **جداسازی وضعیت سلامت از `save_library`:** وضعیت بررسی در جدول جدا نگه داشته شود تا ذخیره‌های UI آن را پاک/بازنویسی نکنند؛ رکورد `media_items` دست‌نخورده بماند.
6. **هش:** تابع SHA-256 مشترک (مثلاً در `fsutil` یا ماژول health) اضافه شود یا `mover`/`trash` روی همان الگو بمانند؛ محاسبه باید غیرمسدودکننده/دسته‌ای و قابل Cancel و ازسرگیری باشد و فقط پس از رد کردن کاندیدهای اندازه/نام اجرا شود.
7. **پاک‌سازی تکراری:** فرمان جدید فقط روی `trash_transfer_source` (یا افزودن دلیل/عملکرد به همان) متصل شود؛ تأیید صریح کاربر در UI + مسیر/هش/اندازه در سرور دوباره اعتبارسنجی شود؛ کپی‌های Backup روی Volume متفاوت به‌صورت پیش‌فرض از پاک‌سازی مستثنا بمانند.
8. **پوستر/بک‌دراپ:** پیش از هر جایگزینی، فایل معتبر موجود بکاپ شود (مثلاً در پوشه پشتیبان artwork در `app_dir` یا کنار فایل با نام پشتیبان)؛ وضعیت Poster و Backdrop در DB جدا ثبت شود؛ پذیرش نتیجه فقط با تطبیق قابل اعتماد؛ شکست شبکه/تطبیق وضعیت retry/error بدهد و artwork موجود را تغییر ندهد.
9. **FFprobe:** برای صحت محتوا اختیاری است؛ اگر موجود نباشد وضعیت `corrupt` نباید بر اساس حدس زده شود (حداکثر `unknown` با دلیل). `probe_cache` می‌تواند کش شود.
10. **حجم/عملیات طولانی:** اسکن و هش محاسبه می‌توانند طولانی باشند؛ الگوی `library_scan_start/cancel/status` + رویداد Tauri و وضعیت `interrupted` پس از restart مناسب است.

---

## 5. پیشنهاد اجرای فاز ۱ (پس از تأیید کاربر)

فقط در صورت دستور صریح بعدی شروع شود:

1. تست‌های RED: تست‌های Rust (unit/synthetic DB) برای وضعیت‌های `healthy/missing/offline/permission_denied/path_changed/corrupt/unknown`، آفلاین‌نبودنِ missing، عدم حذف رکورد، و عدم تغییر `media_items`؛ تست‌های TS برای منطق نمایش/فیلتر در صورت وجود.
2. ماژول جدید `src-tauri/src/commands/library_health.rs` (فقط‌خواندنی) + `ensure_schema` افزایشی با جدول‌های بررسی/جزئیات؛ `SCHEMA_VERSION` از ۴ به ۵ برای بکاپ خودکار.
3. حل مسیر و هویت Volume یک رکورد (بازاستفاده از `disk_identity`, `data_manager::check_saved_identity`, `files.rs`)، بررسی خوانایی/اندازه، FFprobe اختیاری، بررسی هویت کاتالوگ.
4. فرمان‌های شروع/لغو/وضعیت/نتیجه + رویداد پیشرفت؛ بدون هیچ تغییر فایل/DB رسانه‌ای.
5. ثبت در مستندات و CI؛ تست‌ها فقط synthetic؛ گزارش صادقانه از NOT VERIFIED (GUI ویندوز، آرشیو واقعی).

---

## 6. وضعیت‌هایی که باید پس از تأیید کاربر تأیید شود

- تأیید build 31 روی ویندوز با کپی فایل آزمایشی (طبق `EXOBOX-NEXT.md`) هنوز انجام نشده و در این ممیزی قابل انجام نیست.
- `.vibe-changes/` همچنان BLOCKED است.

## 7. جمع‌بندی

- مسیر فعلی شاخه و CI/Release بررسی و تأیید شد؛ `main` دست‌نخورده است.
- هیچ قابلیت Health Check کامل وجود ندارد، اما همه اجزای پایه (Scanner افزایشی، هویت Volume، Trash/Restore، TransferEngine، Enrichment/TMDB/کاتالوگ، Backup/Migration) در کد واقعی موجود و قابل بازاستفاده‌اند.
- بزرگ‌ترین شکاف‌ها: نبود جدول/مدل سلامت و هش رسانه، جدا بودن Scanner از `media_items`، نبود UI/ناوبری Health، نبود Recovery Center، نبود وضعیت مستقل Poster/Backdrop و بک‌دراپ دانلودی، و نبود تشخیص تکراری فایلی.
- آماده شروع Phase 1 پس از تأیید صریح کاربر.

---

## 8. پیاده‌سازی Phase 1 (۲۰۲۶-۱۲-۲۵) — انجام‌شده

- کامیت‌های کد: `9f3c415` و `22be51d` روی `feature/storage-completion`؛ `main` دست‌نخورده (`b95e0de`).
- ماژول `src-tauri/src/commands/library_health.rs` با جدول‌های افزایشی `library_health_runs/records/files/events`، `SCHEMA_VERSION=5` و بکاپ قبل از Migration، بررسی فقط‌خواندنی هر فایل، پشتیبانی چندفایلی/چندVolume، حفاظت آفلاین و اتصال مجدد ایمن پیاده شد.
- UI جدید «سلامت کتابخانه» (`LibraryHealthWorkspace.tsx` + `libraryHealth/model.ts`) اضافه شد؛ فقط‌خواندنی.
- CI: فیلترهای `library_health::`, `disk_identity::`, `data_manager::`, `enrichment::`, `local_assets::` اضافه شدند. Run `51832814814` روی `22be51d`: **completed / success** (شامل ۱۸ تست Rust جدید، ۷ تست UI، بیلد NSIS/MSI و انتشار build 33).
- گزارش کامل، فهرست فایل‌ها، نتایج تست و ریسک‌ها: `EXOBOX-LIBRARY-HEALTH-PHASE-1-REPORT.md`.
- GUI ویندوز و آرشیو/هارد واقعی NOT VERIFIED. Phase 2/3 شروع نشده است.
