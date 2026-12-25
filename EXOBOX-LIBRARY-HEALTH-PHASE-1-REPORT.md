# EXOBOX 1.2.0 — Library Health Check — گزارش اجرای Phase 1

- تاریخ: ۲۰۲۶-۱۲-۲۵
- شاخه: `feature/storage-completion`
- کامیت‌های کد: `9f3c415` (پیاده‌سازی اصلی) و `22be51d` (رفع خطای کامپایل `FileSpec`)
- `main`: `b95e0de` — دست‌نخورده
- CI ویندوز: **run `51832814814` روی `22be51d` — completed / success**
- Release: **EXOBOX Windows development 1.2.0 — build 33**، Commit `22be51de7d9c43571d971d6f4448b1ae8b40106f`، NSIS SHA-256 `92f55ec22041d9b75991b58e32b477d460e61ac5ceae8895b624b75d1e133ea5`
- `.vibe-changes/`: در این محیط وجود ندارد (BLOCKED)؛ مستندات ریشه به‌روزرسانی شدند.

## 1. کارهای انجام‌شده

### بک‌اند Rust
- ماژول جدید `src-tauri/src/commands/library_health.rs`:
  - چهار جدول افزایشی: `library_health_runs`، `library_health_records`، `library_health_files` (با `UNIQUE(media_id, normalized_path)`)، `library_health_events`.
  - `SCHEMA_VERSION` از ۴ به ۵؛ `db::init_with_options` قبل از Migration با `backup::backup_before_migration` بکاپ می‌گیرد. Migration فقط `CREATE TABLE/INDEX IF NOT EXISTS` است و ستون/جدول موجودی را تغییر نمی‌دهد.
  - `save_library`/Organizer جدول‌های سلامت را نمی‌نویسند؛ تاریخچه سلامت جدا از `media_items` است.
  - بررسی هر فایل به‌صورت مستقل: وجود، نوع (فایل/پوشه)، اندازه، خوانایی با `File::open` (بدون خواندن کامل یا SHA-256)، مسیر مورد انتظار در برابر مسیر واقعی، هویت Volume، mtime.
  - وضعیت‌های مجاز: `healthy`, `missing`, `offline`, `permission_denied`, `path_changed`, `corrupt`, `unknown`, `pending_verification`.
  - `probe_root`/`mount_root_for`/`connected_volume_roots` از `disk_identity.rs`؛ تطبیق تغییر حرف درایو با `remap_path_text` روی ریشه mount جدید همان Volume.
  - رکورد چندفایلی: پشتیبانی از `primary_file_path`، `source_path`، `target_folder_path`، `seasons.episode_files_json`، پوشه فصل (گسترش فقط‌خواندنی)، فایل‌های چند Volume. یک فایل مفقود باعث missing شدن کل سریال/فیلم نمی‌شود؛ رکورد ترکیبی `unknown` با پیام تفکیک می‌شود. `active_in_library=0` فقط وقتی همه فایل‌ها missing باشند.
  - اتصال مجدد خودکار فقط با شواهد قوی و یکتا: همان Volume تأییدشده، همان نام فایل، اندازه مورد انتظار برابر با اندازه واقعی و خوانا. در غیر این صورت `missing` با `recovery_state=needs_review` و کاندیدها. تطبیق فقط بر اساس نام مشابه انجام نمی‌شود.
  - تنها نوشتن مجاز در `media_items`: به‌روزرسانی `primary_file_path`/`source_path` وقتی مسیر قدیمی دقیقاً برابر مسیر تاریخی باشد (بدون درج/حذف رکورد، بدون تغییر هویت/کاتالوگ). `delete_media_item` استفاده نمی‌شود.
  - محدوده‌ها: `all`، `drive` (بر اساس `storage_drives.root_path` و `drive_id`)، `folder`؛ بررسی افزایشی (size+mtime به‌عنوان hint)، پیشرفت، لغو امن بدون بازنویسی وضعیت قبلی، اجرای نیمه‌کاره پس از ری‌استارت `interrupted` می‌شود و رکوردها دست‌نخورده می‌مانند.
  - `corrupt` فقط برای فایل ۰ بایتی که اندازه غیرصفر ثبت شده؛ فایل موجود غیرقابل‌خواندن `permission_denied` یا `unknown` می‌شود، نه `corrupt`.
  - شش فرمان Tauri: `library_health_start`, `library_health_cancel`, `library_health_status`, `library_health_history`, `library_health_records`, `library_health_record_detail` + رویداد `library-health-progress`.
- `disk_identity.rs`: توابع تست `test_register_volume_id`, `test_unregister_volume_id`, `test_register_offline_root`, `test_registered_volume_roots`, `registered_root_match`؛ `mount_root_for` و `connected_volume_roots`؛ شاخه تست `probe_root` برای ریشه آفلاین.
- سیم‌کشی: `commands/mod.rs`، `db/mod.rs` (نسخه ۵ + `ensure_schema`)، `lib.rs` (ثبت فرمان‌ها + `recover_interrupted_runs` در استارتاپ).

### رابط کاربری
- `src/components/LibraryHealthWorkspace.tsx` و `src/components/libraryHealth/model.ts`:
  - انتخاب محدوده (کل کتابخانه/هارد/پوشه)، شروع بررسی، توقف امن، به‌روزرسانی.
  - کارت‌های جمع‌بندی: کل رکوردها، سالم، مفقود، آفلاین، بدون دسترسی، مسیر تغییرکرده، نامشخص، ناسالم، بررسی‌نشده.
  - نوار پیشرفت، آخرین زمان بررسی، آخرین اجرا و تاریخچه اجراها.
  - فهرست رکوردها با فیلتر و جست‌وجو؛ پنل جزئیات با فایل‌ها، مسیر مورد انتظار/واقعی، Volume، Root، حجم، پیام، وضعیت بازیابی، کاندیدها و تاریخچه تغییر وضعیت.
  - فقط‌خواندنی؛ هیچ عمل جابه‌جایی/حذف ندارد.
- اتصال: `types/media.ts` (`health`)، `navigation.ts`، `AppSidebar.tsx`، `App.tsx` (heading، رندر با `WorkspaceErrorBoundary`)، `src/lib/desktop/api.ts` و `types.ts`.

### CI و تست‌ها
- `.github/workflows/windows-release.yml`: افزودن فیلترهای `library_health::`, `disk_identity::`, `data_manager::`, `enrichment::`, `local_assets::`؛ مرحله `Library Health Phase 1 UI checks`. فیلترهای قبلی حذف/تضعیف نشدند.
- `scripts/library-health-ui-test.ts` جدید.

## 2. فهرست دقیق فایل‌های تغییریافته

جدید:
- `src-tauri/src/commands/library_health.rs`
- `src/components/LibraryHealthWorkspace.tsx`
- `src/components/libraryHealth/model.ts`
- `scripts/library-health-ui-test.ts`
- `EXOBOX-LIBRARY-HEALTH-PHASE-1-REPORT.md`

ویرایش‌شده:
- `.github/workflows/windows-release.yml`
- `src-tauri/src/commands/disk_identity.rs`
- `src-tauri/src/commands/mod.rs`
- `src-tauri/src/db/mod.rs`
- `src-tauri/src/lib.rs`
- `src/App.tsx`
- `src/components/layout/AppSidebar.tsx`
- `src/components/layout/navigation.ts`
- `src/lib/desktop/api.ts`
- `src/lib/desktop/types.ts`
- `src/types/media.ts`
- مستندات: `EXOBOX-LIBRARY-HEALTH-AUDIT.md`, `EXOBOX-STATE.md`, `EXOBOX-NEXT.md`, `EXOBOX-HANDOFF.md`, `EXOBOX-LOG.md`

## 3. تست‌های مصنوعی (فقط پوشه موقت؛ بدون آرشیو واقعی)

۱۸ تست Rust در `library_health::tests` (همه در CI ویندوز پاس):
1. `healthy_movie_is_verified_with_volume_identity` (سالم + هویت Volume + بررسی افزایشی دوم)
2. `missing_movie_on_online_volume_is_missing` (مفقود روی حجم آنلاین؛ active=0)
3. `offline_volume_is_never_missing` (کل Volume آفلاین → offline، active=1)
4. `drive_letter_change_with_stable_volume_identity_is_path_changed` (تغییر mount با هویت پایدار)
5. `permission_denied_and_type_errors_are_not_missing` (نگاشت خطا + پوشه به‌جای فایل)
6. `file_moved_to_another_folder_is_path_changed_via_scanner` (جابه‌جایی + اسکنر موجود)
7. `multiple_episodes_in_one_series_are_verified` (چند قسمت یک سریال)
8. `multiple_versions_of_one_episode_stay_independent` (چند نسخه یک قسمت)
9. `one_missing_episode_does_not_mark_whole_series_missing` (یک قسمت مفقود → unknown، نه missing)
10. `multiple_movie_versions_are_verified_independently` (چند نسخه فیلم)
11. `unknown_historical_volume_identity_is_not_missing` (هویت تاریخی نامشخص → unknown)
12. `interrupted_scan_recovers_without_touching_previous_states` (اجرای قطع‌شده)
13. `cancelled_scan_keeps_previous_states_and_rescan_after_recovery_restores` (لغو + اسکن مجدد + بازیابی)
14. `recovered_file_reconnects_to_original_record_without_duplicates` (اتصال مجدد به همان رکورد)
15. `series_files_on_two_volumes_verify_independently` (فایل‌های یک سریال روی دو Volume)
16. `drive_and_folder_scopes_limit_verified_records` (محدوده هارد/پوشه)
17. `zero_byte_file_is_corrupt_not_missing` (فایل ۰ بایت → corrupt)
18. `database_migration_backs_up_previous_version_and_keeps_tables` (بکاپ نسخه ۴→۵ + چهار جدول)
- تست «بدون رکورد تکراری» در تست ۱۴ و ۱۵ با شمارش `media_items` و حفظ `media_id`/`tmdb_id` پوشش داده شده است.

## 4. نتایج بررسی‌ها

- محلی: `npx tsc --noEmit` موفق؛ `npm run build:web` موفق؛ `npx tsx scripts/library-health-ui-test.ts` ۷ بررسی موفق.
- CI ویندوز (run `51832814814`، کامیت `22be51d`): **completed / success**.
  - TS check، همه تست‌های Organizer/Stage B/Stage C، Library Health UI checks (۷)، Web build، TransferEngine tests: موفق.
  - Main Tauri Rust check: موفق.
  - Core Rust tests شامل `organizer::`, `scanner::`, `library_health::`, `disk_identity::`, `data_manager::`, `enrichment::`, `local_assets::`, `video_role::`, `trash::`, `mover::`, `files::`: موفق.
  - Build NSIS و MSI، انتشار prerelease build 33: موفق.
- اجرای قبلی روی `9f3c415` (run `51831624296`) در Rust check با یک خطای کامپایل (`FileSpec: Default`) شکست خورد؛ در `22be51d` رفع شد.

## 5. ریسک‌ها و محدودیت‌ها

- **GUI ویندوز تأیید نشده**: صفحه «سلامت کتابخانه» فقط با تست SSR/model بررسی شده و در برنامه واقعی ویندوز باز و دیده نشده است.
- **تست‌های Rust فقط در CI ویندوز**: روی این ماشین `cargo`/`rustc` نیست؛ نتیجه تست‌ها از CI گرفته شده است.
- خطای Permission Denied در تست مصنوعی به‌صورت واقعی روی ACL ویندوز ساخته نشد؛ نگاشت خطا به‌صورت unit و مسیرهای نوع/خوانایی تست شد. رفتار واقعی ACL ویندوز هنوز روی ویندوز تأیید نشده است.
- تأیید واقعی Volume/تغییر حرف درایو در `probe_root` ویندوزی (kernel32) به شبیه‌سازی تستی `disk_identity` وابسته است؛ روی هارد واقعی آزمایش نشده است.
- اتصال مجدد پوشه‌های بدون فهرست فایل (folder anchor) خودکار انجام نمی‌شود و `missing` می‌ماند؛ برای سریال‌های قدیمی که فقط `folder_path` دارند و پوشه جابه‌جا شده، بازبینی دستی لازم است.
- اگر Volume آفلاین باشد ولی رکورد هیچ هویت Volume ثبت‌شده نداشته باشد، وضعیت `offline`/`unknown` می‌شود (محافظه‌کارانه)؛ تشخیص missing برای این رکوردهای قدیمی نیازمند شواهد بیشتر است.
- اجرای واقعی `save_library`/Organizer برای بررسی عدم بازنویسی سلامت در GUI انجام نشد؛ جدایی جدول‌ها در سطح اسکیما و کد رعایت شده است.
- `.vibe-changes/` همچنان در دسترس نیست.

## 6. توقف

Phase 1 تمام شد. Phase 2 (تشخیص تکراری) و Phase 3 (تعمیر Artwork) شروع نشده‌اند. منتظر تأیید کاربر.
