# EXOBOX — STAGE 14 — گزارش ممیزی و نقشه پیاده‌سازی Organizer

- **نسخه فعلی پروژه:** `1.2.0` (بدون تغییر در این مرحله)
- **شاخه:** `feature/storage-completion`
- **پایه:** `6661f9b4695ab1e51253ccf52c940c755954d54b`
- **نوع این مرحله:** فقط ممیزی کد و طراحی (Phase A + Phase D). هیچ کد، Migration، حذف یا جابه‌جایی فایلی انجام نشد.
- **وضعیت‌ها:** `متصل` (پیاده و در مسیر واقعی استفاده می‌شود) · `پیاده اما متصل نیست` · `جزئی` · `ندارد` · `مسدود`

---

## 1. ممیزی معماری فعلی (Phase A)

| قابلیت | محل کد | وضعیت واقعی | شاهد / محدودیت |
|---|---|---|---|
| اسکنر فایل/پوشه | `src-tauri/src/commands/scanner.rs` | جزئی، متصل | `scan_movie_impl`، `scan_folder_impl`، `scan_path_impl`؛ فرمان‌های `scan_movie_file`، `scan_series_folder`، `scan_media_path`، `pick_media_*` در `lib.rs` ثبت شده‌اند و UI از `scan_media_path`/`pick_media_folder` استفاده می‌کند (`src/lib/desktop/media.ts`). هر بار فقط یک فایل یا یک پوشه را می‌خواند؛ نه اسکن کل درایو، نه اسکن افزایشی، نه ثبت زمان فایل/حجم در DB. فایل‌های غیرقابل‌دسترس با `flatten()` بی‌صدا رد می‌شوند. |
| اسکن با FFprobe و کش پایدار | `scanner.rs::scan_folder_cached`، `scan_path_cached`، `probe_cache.rs` | پیاده اما متصل نیست | `scan_folder_cached` و `probe_cached` فقط از `mover::add_new_episodes_inner` و تست‌ها صدا زده می‌شوند؛ فرمان‌های اسکن UI از مسیر نام‌محور بدون Probe استفاده می‌کنند. |
| جدول/اسکیمای کتابخانه | `src-tauri/src/db/migrations/001_init.sql`، `002_film2media.sql`، `db/mod.rs` (SCHEMA_VERSION=3) | متصل | `media_items`، `seasons`، `media_cast`، `actors`، `storage_drives`، `f2m_items`/`f2m_assets`؛ جدول‌های زمان اجرا: `video_probe_cache` (ساخته‌شده در `probe_cache::ensure_cache_table`)، `transfer_journal`، `storage_jobs`، `storage_reservations`، `inbox_folders`، `extension_queue`، و جدول‌های موتور (`transfer_jobs`، `transfer_files`، `transfer_queue_state`، `storage_reservations`). پشتیبان پیش از Migration: `db/backup.rs` (`backup_before_migration` در `db::init_with_options`). |
| یکپارچگی کاتالوگ | `commands/catalog.rs`، `film2media.rs` | متصل (برای مرور/دانلود) | `catalog_sync` داده `catalog.sqlite3` را به `f2m_items` همگام می‌کند؛ جستجوی عنوان در `f2m_list_items` و `v_catalog` روی DB کاتالوگ است. تطبیق URL با کاتالوگ: `catalog_match_url`. **هیچ تابع تطبیق «فایل/نام فایل با کاتالوگ» وجود ندارد.** |
| هویت درایو و Volume GUID | `commands/disk_identity.rs` | متصل (برای هاردها/صف) | `probe_root` روی ویندوز از `GetVolumePathNameW`، `GetVolumeNameForVolumeMountPointW`، `GetVolumeInformationW`، `GetDiskFreeSpaceExW`، `IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS`، `IOCTL_STORAGE_QUERY_PROPERTY` استفاده می‌کند. `VolumeSnapshot` شامل `stable_id` (`vol:<guid>`/`serial:<hex>`)، `physical_disks`، `bus_type`، `media_type`، `role`، `connected`، `removable`، `read_only` است. `resolve_binding` و `remap_root` (تغییر حرف E→J، تعویض هارد، آفلاین) تابع خالص و تست‌شده‌اند، اما **فقط در تست‌ها و استخراج/بازبینی فرمان‌ها استفاده می‌شوند؛ بازنویسی خودکار مسیرهای کتابخانه (remap) متصل نیست.** |
| تشخیص Physical Disk | `disk_identity.rs::share_physical_disk`، `transfer_queue.rs::physical_disk_key_for` | جزئی | کلید دیسک فیزیکی از `physical_disks` ساخته و در `transfer_jobs.disk_key/source_disk_key` ذخیره می‌شود و موتور هم‌زمانی/قفل دیسک را بر همان اساس دارد. شمارشگر/محدودیت تعداد کار هم‌زمان بر اساس نوع دستگاه (HDD/SSD/USB) در کد UI/موتور تعریف نشده است. |
| ffprobe واقعی + کش | `probe_cache.rs` | پیاده اما متصل نیست (به اسکن UI) | کش `video_probe_cache` با کلید مسیر + اندازه + `modified_ms`؛ Semaphore داخلی با سقف ۲؛ مهلت ۳۰ ثانیه؛ شمارنده اتمی اجرای واقعی. استخراج می‌کند: مدت، عرض/ارتفاع، codec ویدئو، **فقط codec اولین استریم صوت**، وجود صوت/تصویر، کانتینر، چرخش. **فهرست استریم‌های صوت (زبان/کانال) و استریم‌های زیرنویس استخراج نمی‌شود.** |
| تطبیق با کتابخانه/کاتالوگ | `media.rs::find_matching_id` | جزئی | فقط ادغام تکراری در کتابخانه بر اساس `normalize_title` + سال؛ `enrichment.rs` جستجوی TMDb بر اساس عنوان/سال (`enrich_for`). تطبیق فازی، `title_id`، تطبیق بر اساس متادیتای فنی: **ندارد**. |
| جابه‌جایی/انتقال دستی | `mover.rs::move_media_to_drive` | متصل، اما خارج از TransferEngine | `move_media_to_drive_inner` هنوز `copy_file`/`transfer_entries` محلی خود را دارد (کپی موقت، SHA-256، ژورنال، رزرو با `reserve_for_volume`). فرمان‌های صف (`enqueue_transfer_job`) و Inbox و Add-new-episodes از موتور استفاده می‌کنند. |
| افزودن قسمت جدید | `mover.rs::add_new_episodes_inner` | متصل به موتور | `scan_folder_cached` + Manifest + `enqueue_manifest_job` + `engine.run_job_now`؛ فقط قسمت‌های تازه را منتقل می‌کند و تعارض همنام را گزارش می‌دهد. |
| Manifest موتور | `transfer_engine/src/lib.rs` (`enqueue_manifest`)، `transfer_queue.rs::enqueue_manifest_job` | متصل | انواع کار: `media`، `add_episodes`، `inbox`. `recover()` در راه‌اندازی، `revalidate_recovered_jobs`، رویداد `transfer-queue` به UI، `run_job_now`. |
| Finalization انتقال | `lib.rs::initialize` → `mover::finalize_queue_job` | متصل | برای `add_episodes` → `finalize_add_episodes`؛ `inbox` → `finalize_inbox`؛ بقیه → `write_sidecars` + `UPDATE media_items` + `seasons.folder_path` در تراکنش؛ idempotent برای تکرار پس از خطا. |
| رزرو ظرفیت | `transfer_engine` (`storage_reservations` در enqueue/release)، `drives.rs::reserve_for_volume`، `reserved_by_volume` | متصل | موتور هنگام enqueue رزرو می‌سازد و در پایان آزاد/مصرف می‌کند؛ لایه فرمان هم پیش از enqueue با `real_volume_space` و حاشیه امن بررسی می‌کند. |
| صف پایدار، Pause/Resume/Cancel، بازیابی | `transfer_engine/src/lib.rs`، `transfer_queue.rs`، `TransferQueuePanel.tsx` | متصل | جدول `transfer_jobs`/`transfer_files`؛ فرمان‌های start/pause/resume/skip/cancel/retry/priority/open؛ رویدادهای زنده. جزئیات نقص‌های باقی‌مانده در `STORAGE-1.2.0.md` آمده است. |
| UI آرشیو/Organizer | `src/components/IncompleteOrganizer.tsx`، `DrivesWorkspace.tsx`، `InboxWorkspace.tsx`، `TransferQueuePanel.tsx` | جزئی | `IncompleteOrganizer` برای تکمیل/افزودن اثر است، نه مرتب‌سازی آرشیو. `InboxWorkspace` فقط پوشه‌های Inbox را اسکن و منتقل می‌کند. `DrivesWorkspace` انتقال دستی/صف و هاردها را نشان می‌دهد. **صفحه «اسکن کتابخانه آرشیو + Dry Run + قواعد مقصد» وجود ندارد.** |

---

## 2. اجزای قابل استفاده مجدد

- `src-tauri/transfer_engine/` — موتور واحد انتقال: صف پایدار، Manifest (`EnqueueManifestRequest`/`ManifestEntry`)، رزرو ظرفیت، SHA-256، فایل موقت، Pause/Resume/Cancel/Retry، بازیابی پس از قطع، هم‌زمانی بر اساس دیسک فیزیکی، Finalizer.
- `src-tauri/src/commands/mover.rs` — `finalize_queue_job`، `finalize_add_episodes`، `finalize_inbox`، `write_sidecars`، `validate_destination`، `register_added_episodes`.
- `src-tauri/src/commands/transfer_queue.rs` — `enqueue_manifest_job`، `revalidate_recovered_jobs`، پل فرمان‌های صف.
- `src-tauri/src/commands/disk_identity.rs` — `probe_root`، `VolumeSnapshot`، `resolve_binding`، `remap_root`، `physical_disks`، `auto_archive_eligibility`.
- `src-tauri/src/commands/probe_cache.rs` — `probe_cached`، `probe_file_full`، `video_probe_cache`.
- `src-tauri/src/commands/scanner.rs` — `clean_media_title`، `scan_folder_cached`، `scan_path_cached`، `parse_season_number`، `is_animation_name`؛ `commands/video_role.rs` — `classify`، `VideoRole`، تشخیص تریلر/نمونه/قسمت/فیلم.
- `src-tauri/src/commands/drives.rs` — `build_relative_path` (الگوی مسیر فعلی)، `compute_storage_plan`، `reserve_for_volume`، `safety_margin_bytes`، `volume_key_for`، `real_volume_space`.
- `src-tauri/src/commands/media.rs` — `upsert_item`، `load_item`، `fetch_library`؛ `db/backup.rs` — پشتیبان پیش از Migration.
- `src-tauri/src/commands/inbox.rs` — الگوی موجود «اسکن → پیش‌نمایش → تأیید → Manifest به موتور → Finalization».
- `src/components/TransferQueuePanel.tsx`، `DrivesWorkspace.tsx`، `InboxWorkspace.tsx` و `src/lib/desktop/api.ts` — الگوی UI و فراخوانی IPC.
- `src-tauri/src/commands/catalog.rs` / `film2media.rs` — داده کاتالوگ (`f2m_items`: عنوان، عنوان اصلی، سال، نوع، ژانر، کشور) برای تطبیق.

---

## 3. اجزای موجود نیست (شکاف‌ها)

1. **کتابخانه اسکن ذخیره‌شده:** جدول ریشه‌های اسکن (درایو/پوشه + هویت Volume)، جدول فایل‌های کتابخانه با مسیر نسبی دقیق، اندازه، زمان‌ها، نقش، متادیتای فنی، وضعیت اسکن؛ اسکن افزایشی (فقط تغییرات).
2. **اسکن کل درایو به‌صورت فقط‌خواندنی با مدیریت درایو آفلاین:** «آفلاین ≠ حذف‌شده» و علامت‌گذاری فایل‌های هنگام قطع هارد.
3. **استخراج کامل متادیتا:** فهرست استریم‌های صوت (زبان/کدک/کانال) و زیرنویس‌ها (زبان/نوع) از FFprobe.
4. **موتور تطبیق با کاتالوگ:** تطبیق عنوان دقیق، عنوان اصلی، سال، `title_id`، شماره فصل/قسمت، امتیاز اطمینان و مسیر «نیازمند بررسی دستی».
5. **تشخیص تکراری/نسخه:** تشخیص نسخه‌های مختلف (کیفیت/دوبله/زیرنویس) و جلوگیری از ادغام خودکار عناوین مشابه.
6. **قواعد سازمان‌دهی:** قالب مقصد قابل تنظیم برای فیلم و سریال (کشور/ژانر/سال/نسخه/فصل/قسمت) و ویرایشگر آن؛ الگوی فعلی هارد فقط `{type}/{subtype}/{country}/{title}` است و برای سریال پوشه فصل/نام قسمت را استاندارد نمی‌کند.
7. **برنامه‌ریز Dry Run:** ساخت پیش‌نمایش (مبدأ، مقصد پیشنهادی، عنوان کاتالوگ، اطمینان، حجم، تکراری، تعارض مقصد، ظرفیت لازم، نوع عملیات)، تأیید/رد/ویرایش مقصد/اصلاح تطبیق/حذف از برنامه/ذخیره برنامه.
8. **اجرای Organizer:** تبدیل برنامه تأییدشده به کارهای Manifest موتور، حذف مبدأ فقط پس از تأیید مقصد و ثبت نهایی، جلوگیری از بازنویسی.
9. **ثبت نهایی کتابخانه برای Organizer:** ثبت/به‌روزرسانی رکوردهای آرشیو پس از Organizer + تاریخچه کامل عملیات + گزارش.
10. **UI Organizer:** صفحه اسکن، قواعد، Dry Run، تاریخچه عملیات. هیچ فرمان یا UI مرتبط در `lib.rs` وجود ندارد.
11. **یکپارچه‌سازی مسیر دستی:** `move_media_to_drive` هنوز موتور محلی خود را دارد؛ برای Organizer نباید از آن استفاده شود.
12. **بازنویسی خودکار مسیر پس از تغییر حرف درایو:** `resolve_binding`/`remap_root` آماده‌اند اما به کتابخانه/اسکن متصل نیستند.

---

## 4. تغییرات لازم در پایگاه‌داده (پیشنهادی، اجرا نشده)

همه افزایشی و تکرارپذیر (`CREATE TABLE IF NOT EXISTS`، `ensure_column`)، بدون دست‌زدن به جدول‌ها و رکوردهای قبلی، همراه با پشتیبان پیش از Migration و افزایش `SCHEMA_VERSION`:

- `library_roots`: `id`، `drive_id`، `root_path`، `volume_guid`/`stable_id`، `physical_disks_json`، `role`، `last_scan_at`، `last_scan_status`.
- `library_files`: `id`، `root_id`، `relative_path`، `file_name`، `size_bytes`، `modified_ms`، `role`، `media_type_guess`، `season_number`، `episode_number`، `title_guess`، `year_guess`، `probe_id`/`probe_json` (شامل استریم‌های صوت/زیرنویس)، `last_seen_scan_id`، `missing_since` (فقط وقتی درایو آنلاین است)، `needs_review`.
- `scan_runs`: `id`، `root_id`، `started_at`، `finished_at`، `mode` (full/incremental)، `state`، `files_seen`، `files_new`، `files_changed`، `errors_json`.
- `organize_rules`: `id`، `name`، `media_scope` (movie/series/animation)، `template`، `priority`، `enabled`.
- `organize_plans`: `id`، `created_at`، `state` (draft/approved/executing/done/cancelled)، `rules_snapshot_json`.
- `organize_items`: `id`، `plan_id`، `library_file_id`، `source_path`، `proposed_destination`، `final_destination`، `catalog_title_id`، `catalog_title`، `match_confidence`، `match_state` (matched/review/confirmed/rejected)، `duplicate_status`، `conflict_status`، `operation_type` (move/copy/skip)، `required_bytes`، `decision` (pending/approved/rejected/excluded/edited)، `transfer_job_id`، `error`.
- `organize_operations`: تاریخچه کامل عملیات (plan/item، منبع، مقصد، SHA-256، زمان، نتیجه، job_id).
- ستون‌های لازم روی `seasons`/`media_items` در صورت نیاز به ثبت مستقیم Organizer: `organizer_plan_id` (یا فقط ثبت از طریق `organize_operations` و `upsert_item` موجود؛ بدون تغییر اسکیمای موجود در گام اول).
- تغییر در جدول موتور لازم نیست: از `kind = 'organize'` در `transfer_jobs` و `payload` استفاده می‌شود.

---

## 5. فایل‌هایی که باید تغییر کنند (پیشنهادی، اجرا نشده)

**Rust — جدید:**
- `src-tauri/src/commands/organizer.rs` (یا پوشه `organizer/`: `scanner.rs`، `matching.rs`، `classifier.rs`، `duplicates.rs`، `rules.rs`، `planner.rs`، `executor.rs`، `finalize.rs`).
- Migration افزایشی جدید در `src-tauri/src/db/` (فایل SQL + فراخوانی در `db/mod.rs`).

**Rust — تغییر:**
- `src-tauri/src/commands/mod.rs` — ثبت ماژول.
- `src-tauri/src/lib.rs` — ثبت فرمان‌ها و وصل‌کردن Finalizer برای `kind = "organize"` در `initialize` (`mover::finalize_queue_job` یا تابع جدید `organizer::finalize_organize_job`).
- `src-tauri/src/commands/probe_cache.rs` — استخراج فهرست استریم‌های صوت/زیرنویس و ذخیره در `video_probe_cache` (ستون افزایشی JSON یا جدول جدید).
- `src-tauri/src/commands/scanner.rs` — بازاستفاده از `clean_media_title`/`classify`؛ افزودن توابع کمکی مشترک بدون تغییر رفتار اسکن فعلی.
- `src-tauri/src/commands/transfer_queue.rs` — افزودن پارامترهای Manifest برای مقصد دلخواه (بدون وابستگی به `media_items` موجود) یا فرمان اختصاصی Organizer با همان `enqueue_manifest_job` و قفل/رزرو.
- `src-tauri/src/commands/mover.rs` — فقط در صورت نیاز به الگوی Finalization مشترک؛ مسیر `move_media_to_drive` دست‌نخورده می‌ماند مگر در مرحله بعد.

**فرانت‌اند — جدید/تغییر:**
- `src/components/OrganizerWorkspace.tsx` + زیرکامپوننت‌های Dry Run/Rules/History.
- `src/components/Sidebar.tsx`، `src/App.tsx` — افزودن صفحه Organizer (بدون تغییر سایر صفحات).
- `src/lib/desktop/api.ts`، `src/lib/desktop/types.ts` — فرمان‌های جدید.

**مستندات:**
- `STORAGE-1.2.0.md` یا گزارش جدید نسخه (پس از پیاده‌سازی).

---

## 6. نقاط اتصال با TransferEngine

- **ورود کار:** `TransferEngine::enqueue_manifest` با `EnqueueManifestRequest` (مبدأ، `destination_root`، `allowed_root`، `volume_key`، `disk_key`، `source_disk_key`، `mode`، `kind = "organize"`، `payload` شامل شناسه‌های `plan_id`/`item_id`)؛ یا `transfer_queue::enqueue_manifest_job` که قفل سریال، بررسی هویت Volume GUID، بررسی ظرفیت با `storage_reservations` و حاشیه امن را انجام می‌دهد.
- **قواعد موتور که باید حفظ شوند:** ممنوعیت بازنویسی (`validate_destination`، نبود مقصد)، فایل موقت اختصاصی، بررسی مستقل اندازه و SHA-256 مقصد، حذف مبدأ فقط پس از تأیید کامل، بازیابی پس از قطع، رزرو/آزادسازی ظرفیت، Finalizer idempotent.
- **Finalization:** پس از آنکه موتور فایل‌ها را تحویل داد، `organize` باید در یک تراکنش رکورد کتابخانه (`media_items`/`seasons` یا `library_files`)، `organize_items`/`organize_operations` را به‌روزرسانی کند. در حالت `copy_only` هیچ رکوردی جابه‌جا/حذف نمی‌شود.
- **رویدادها و کنترل‌ها:** رویداد `transfer-queue` و فرمان‌های Pause/Resume/Cancel/Retry موجود دوباره استفاده می‌شوند؛ UI Organizer فقط مشاهده/کنترل همان صف را می‌دهد.
- **جلوگیری از کار تکراری:** بررسی `active_duplicate` بر اساس `media_id`/`drive_id`/`kind`/`mode` برای Organizer باید بر اساس `plan_id`/`item_id` یا منبع باشد تا دو کار برای یک فایل ساخته نشود.

---

## 7. ریسک‌ها و کنترل‌های ایمنی

- **اسکن اولیه فقط‌خواندنی:** هیچ نوشتن/تغییر/حذفی در فاز اسکن؛ فقط INSERT/UPDATE در جداول اسکن.
- **درایو آفلاین:** اگر Volume با `stable_id`/GUID پیدا نشد یا `connected=false`، ریشه «آفلاین» علامت می‌خورد؛ هیچ فایلی «حذف‌شده» یا «خالی» ثبت نمی‌شود. تشخیص حذف فقط پس از اسکن کامل موفق همان ریشه انجام می‌شود.
- **تطبیق با اطمینان پایین:** هر تطبیق زیر آستانه یا مبهم به `needs_review` می‌رود؛ ادغام خودکار عناوین مشابه ممنوع؛ تغییر عنوان کاتالوگ فقط دستی.
- **تغییر مسیر آرشیو:** فقط با تأیید صریح برنامه Dry Run؛ هیچ جابه‌جایی خودکاردسته‌ای در اجرا.
- **حفاظت از داده:** پیش‌نمایش تعارض مقصد (فایل موجود)، جلوگیری از بازنویسی، بررسی حجم و رزرو پیش از اجرا، حذف مبدأ فقط پس از تأیید هش مقصد و ثبت موفق پایگاه‌داده، نگه‌داشتن مبدأ در `copy_only`.
- **پایگاه‌داده:** پشتیبان پیش از Migration (`backup_before_migration`)، Migration فقط افزایشی، ذخیره بخشی کتابخانه همچنان upsert است.
- **فایل‌های ناشناخته/غیرقابل‌دسترس:** خطای دسترسی در `scan_runs.errors_json` ثبت و رد می‌شود؛ هیچ حذف خودکار یا پاک‌سازی آرشیو وجود ندارد.
- **یک موتور:** Organizer نباید کپی/حذف مستقیم داشته باشد؛ اجرا فقط از طریق `transfer_engine`.

---

## 8. مراحل پیاده‌سازی پیشنهادی

1. **اسکلت داده و ممیزی:** Migration افزایشی جدول‌های اسکن/کتابخانه + پشتیبان؛ تست init روی کپی DB قدیمی.
2. **اسکن کل درایو (فقط‌خواندنی):** پیمایش ریشه‌ها با `disk_identity`، ذخیره مسیر نسبی/اندازه/زمان/نقش، اسکن افزایشی، مدیریت آفلاین و خطاها.
3. **متادیتای فنی:** اتصال `probe_cache` به اسکن کتابخانه + افزودن استریم صوت/زیرنویس؛ بنچمارک روی پوشه بزرگ.
4. **تطبیق کاتالوگ و طبقه‌بندی:** عنوان/عنوان اصلی/سال/شماره فصل-قسمت + فازی + امتیاز اطمینان + صف بررسی دستی.
5. **تشخیص تکراری/نسخه و قواعد:** تشخیص نسخه‌ها، قالب‌های قابل تنظیم فیلم/سریال، اعتبارسنجی نام پوشه/فایل ویندوز.
6. **Dry Run:** تولید پیش‌نمایش، تعارض‌ها، ظرفیت، ذخیره/بازخوانی برنامه، تأیید/رد/ویرایش.
7. **اجرا از طریق موتور:** Manifest، رزرو، Finalizer Organizer، ثبت کتابخانه و تاریخچه، تست‌های قطع/بازیابی.
8. **UI Organizer و گزارش‌ها:** صفحه اسکن، Dry Run، قواعد، تاریخچه، کنترل صف.
9. **سخت‌سازی و پذیرش:** تست روی کپی داده، بررسی نسخه `1.2.0` یا نسخه بعدی و ساخت نصاب.

---

## 9. برنامه تست و معیار پذیرش

- **اسکن:** یک ریشه با فایل‌های مصنوعی واقعی (مفیلم/سریال/تریلر/نمونه/`.part`/فایل بدون دسترسی) — مسیر نسبی یکسان، نقش درست، فایل `.part` نادیده، تعداد/حجم درست. اسکن دوم بدون تغییر → هیچ فایل جدید/تغییر یافته؛ افزودن یک فایل → فقط همان فایل.
- **آفلاین:** قطع دسترسی ریشه (شبیه‌سازی با هویت ترتیب‌شده یا تست تابع خالص) → ریشه آفلاین، هیچ رکورد «حذف‌شده»؛ بازگشت ریشه → همان رکوردها.
- **کش:** اسکن دوم بدون تغییر → شمارنده `ffprobe_execution_count` افزایش نمی‌یابد؛ تغییر فایل → Probe دوباره.
- **تطبیق:** عنوان دقیق/عنوان اصلی/سال/فصل-قسمت؛ دو عنوان مشابه با سال متفاوت ادغام نشوند؛ مورد مبهم → نیازمند بررسی.
- **Dry Run:** پیش‌نمایش شامل همه ستون‌های خواسته‌شده؛ تعارض مقصد و کمبود ظرفیت پیش از اجرا مشخص؛ ویرایش/رد/تأیید ذخیره شود.
- **اجرا:** حذف مبدأ فقط پس از تأیید مقصد و ثبت DB؛ `copy_only` مبدأ را حفظ کند؛ مقصد موجود بازنویسی نشود؛ قطع در میانه و `recover()` ادامه دهد؛ کار تکراری ساخته نشود؛ تاریخچه کامل ثبت شود.
- **رگرسیون:** تست‌های موجود Rust و `tsc --noEmit` و `npm run build:web` پاس بمانند؛ نصب آزمایشی NSIS/MSI.
- **معیار پذیرش:** هیچ عملیات واقعی بدون برنامه تأییدشده اجرا نشود؛ هیچ فایل آرشیوی بدون تأیید تغییر نکند؛ شمارش کل فایل‌ها/حجم قبل و بعد از اجرای Organizer با تاریخچه قابل تطبیق باشد؛ صفر حذف خودکار.

---

## 10. وابستگی‌ها و الزامات ساخت ویندوز

- **زنجیره ابزار فعلی (تأییدشده در نشست بیلد):** Windows 11 x64؛ Node v26.13.0 / npm 11.20.0؛ Rust/Cargo 1.100.1؛ تولچین GNU `stable-x86_64-pc-windows-gnu` با MinGW در `D:\tools\mingw64\bin` (dlltool/strip/windres/gcc)؛ Tauri CLI در `node_modules/.bin/tauri`؛ NSIS-3.13 و WixTools-3.14.1 کش‌شده در `%LOCALAPPDATA%\tauri`؛ WebView2 موجود.
- **الزام مسیر:** `windres` با مسیر دارای فاصله (`exobox apps 2`) خطا می‌دهد؛ بیلد باید از مسیر بدون فاصله انجام شود (مثل `subst X:` که در بیلد قبلی استفاده و پس از آن حذف شد).
- **وابستگی‌های جدید:** هیچ crate یا کتابخانه جدیدی لازم نیست (SQLite موجود، FFprobe از `resolve_tool("ffprobe")`، SHA-256 با `sha2`، هم‌زمانی با `tokio`/`sqlx`).
- **FFprobe/FFmpeg:** در زمان اجرا از محیط/کنار برنامه/مسیرهای رایج پیدا می‌شوند (`trailer_opt::resolve_tool`)؛ برای اسکن کتابخانه باید نبود آن با پیام روشن و `failed=true` مدیریت شود.
- **پشتیبان‌گیری:** مسیر AppData واقعی (`%APPDATA%\com.cinematec.organizer\cinematec.db`) نباید در تست دست بخورد؛ تست‌ها فقط روی پوشه موقت.
- **نسخه:** در این مرحله کد تغییر نکرد؛ نسخه پروژه `1.2.0` است و نصاب ساخته‌شده در انتهای این مرحله نیز نسخه `1.2.0` دارد.
