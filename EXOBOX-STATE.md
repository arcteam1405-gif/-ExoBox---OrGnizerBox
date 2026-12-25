# EXOBOX 1.2.0 — STATE (پایان Stage B)

- تاریخ: ۲۰۲۶-۱۲-۲۵
- شاخه: `feature/storage-completion`
- HEAD شروع این ادامه: `b2590e7` (Remote هم‌تراز)
- `main`: `b95e0de` — دست‌نخورده
- کامیت‌های کد: `ea1a0e7` (شناسایی Stage B)، `22b6499` (UI/کنترل‌ها/Preview)
- Remote `feature/storage-completion`: `22b6499` (+ کامیت مستندات `[skip ci]` روی آن)
- CI ویندوز: **run #28 روی `22b6499` موفق (completed/success)** — همه تست‌های TS/Stage B/Rust/TransferEngine/بیلد NSIS و انتشار.
- Release: EXOBOX Windows development 1.2.0 **build 28**، Commit `22b6499`؛ NSIS SHA-256 `8eeedede48824640b9e0506b619bc3bfe98e66c0deb4f1dd48f3339c0637c6b8`.
- تغییرات کلیدی: تکمیل B1–B6 در Rust/TS، سقف ۴ والد، عنوان پوشه برای `Series Name/Season 1/episode.mkv`، گروه قدیمی چندفرمتی با سال شمسی/شماره گمشده/بدون شماره جعلی، Root-aware grouping، `SeriesOrganizationPanel` با درخت و کنترل‌های پایدار، `ReadOnlyPreviewPanel` فقط‌خواندنی، ذخیره `manualGroups` در `organizer_state.json`.
- تست‌های محلی پاس: tsc، build:web، Stage B identification ۸، Stage B UI/model ۹، architecture ۱۰، path ۱۷، normalize ۱۱، series ۱۱، fsutil ۵، rustfmt parse، git diff --check.
- محدودیت: crate اصلی Tauri روی Linux VM compile نشد (وابستگی سیستمی/کریت آفلاین)؛ CI ویندوز مرجع است.
- NOT VERIFIED: GUI ویندوز، کلیک واقعی کنترل‌ها/درخت، اسکن آرشیو/هارد/کاتالوگ واقعی، نصب build 28.
- `.vibe-changes/` وجود ندارد/BLOCKED؛ مستندات ریشه (`EXOBOX-HANDOFF.md`، `EXOBOX-STATE.md`، `EXOBOX-NEXT.md`، `EXOBOX-LOG.md`) ساخته شدند.
- قواعد حفظ‌شده: TransferEngine، mover، Trash، DB/Migration، main و آرشیو واقعی تغییر نکردند؛ هیچ انتقال واقعی انجام نشد.

## به‌روزرسانی ۲۰۲۶-۱۲-۲۵ — رفع باگ‌های Organizer (نام سریال/فصل/شماره‌دار)
- گزارش کامل: `EXOBOX-ORGANIZER-DEBUG-HANDOFF.md`
- رفع: عنوان گروه از والد بالاتر (نه `Season 01`) در `batch_folder_title` (Rust) و `resolveTitleFolder` (TS)؛ سال میلادی والد به‌عنوان شاهد در `parsed_year`؛ رد پوشه‌های عمومی/فنی/فصل؛ کلید گروه Root-aware بدون تغییر.
- رفع: `analyze_legacy_folder` دیگر صرفاً با شماره فایل سریال قطعی اعلام نمی‌کند؛ بدون هویت پوشه معتبر (و با `large_file_hint` بزرگ) نیازمند بررسی است؛ TS هم‌راستا شد و الگوی `explicit` تشخیص داده می‌شود.
- تست‌ها: tsc=0، build:web=0، path=17، architecture=10، Stage B identification=8، Stage B organizer=9، regression جدید=7، Rust standalone series=12، rustfmt parse=0، diff-check=0.
- کامیت‌ها: `2b55910` (اصلاح اصلی)، `ba02939` (جدا کردن نام‌های عمومی پوشه از نام فایل؛ حفظ عنوان `Movie`).
- CI ویندوز run #29 روی `2b55910` یک تست موجود (`Movie.2024`) را شکست داد و رفع شد؛ **run #30 روی `ba02939` — completed/success**.
- Release: EXOBOX Windows development 1.2.0 **build 30**، Commit `ba029398be48a639effe1fca061d89e792443a16`؛ NSIS SHA-256 `1b17028f88cd7cc9c9c2dd8f52abefe6467562ac2accc0ba9da692185c7fc62c`.
- NOT VERIFIED: GUI واقعی ویندوز، اسکن فایل/آرشیو واقعی، نصب build 30. build 28 این اصلاحات را ندارد.

## به‌روزرسانی ۲۰۲۶-۱۲-۲۵ — Stage C (هویت مستقل و UPSERT ایمن)
- گزارش کامل: `EXOBOX-STAGE-C-IDENTITY-REPORT.md` · کامیت کد: `4adb289` (پایه `c944225`، `main` دست‌نخورده `b95e0de`).
- افزوده‌شده: `organizer/identity.rs` (کلیدهای مستقل Series/Season/Episode/File؛ قسمت بدون شماره کلید فایل)، `identity_matches` ایمن‌تر (نام فایل + هویت سریال/قسمت)، `insert_item`/`merge_media` حفظ هویت در payload ناقص، `mediaIdentityKeys` در TS و fallback سال‌دار `seriesIdentityOf`، کلید مشترک `aggregateSeries`/`analyzeVersions`.
- تست‌ها: Stage C identity ۶ پاس؛ Stage B ID ۸؛ Stage B UI ۹؛ debug ۷؛ architecture ۱۰؛ path ۱۷؛ tsc=0؛ build:web=0. تست‌های Rust جدید (۶ identity + ۳ DB) فقط CI ویندوز (کامپایلر محلی نیست).
- NOT VERIFIED: CI برای `4adb289`، GUI ویندوز، نصب/اسکن آرشیو واقعی. `.vibe-changes/` BLOCKED.
- CI ویندوز run `51806038514` روی `17e7392` (شامل کد `4adb289`): **completed / success**؛ همه تست‌های TS/Rust جدید و بیلد/انتشار موفق. Release **build 31**، NSIS SHA-256 `54177f253b1ed57f6f2382251c4735a114822c2b9485bbd766fef5e9cd065f23`. GUI/آرشیو واقعی همچنان NOT VERIFIED.

## به‌روزرسانی ۲۰۲۶-۱۲-۲۵ — Library Health Check Phase 0 (فقط ممیزی)
- گزارش: `EXOBOX-LIBRARY-HEALTH-AUDIT.md` — تاریخ ۲۰۲۶-۱۲-۲۵، شاخه `feature/storage-completion` HEAD `a7b7f8e`، `main` `b95e0de`؛ **هیچ کدی/اسکیما/فایلی تغییر نکرد**.
- خلاصه: زیرساخت‌های قابل بازاستفاده (Scanner افزایشی، هویت Volume، Trash/Restore، TransferEngine، Enrichment/TMDB/کاتالوگ، Backup/Migration) موجودند؛ اما Health Check یکپارچه وجود ندارد: نبود جدول/مدل سلامت و SHA-256 رسانه، جدا بودن Scanner از `media_items`، نبود تشخیص تکراری فایلی، نبود وضعیت مستقل Poster/Backdrop و کش بک‌دراپ، نبود Recovery Center و UI/ناوبری Health، نبود گزارش کامل Storage Audit.
- تست اجراشده در Phase 0: هیچ (ممیزی فقط‌خواندنی). CI قدیمی build 31 موفق بود. GUI/آرشیو واقعی NOT VERIFIED؛ `.vibe-changes/` BLOCKED.
- مرحله بعد: توقف تا تأیید صریح کاربر برای Phase 1.

## به‌روزرسانی ۲۰۲۶-۱۲-۲۵ — Library Health Check Phase 1 (انجام‌شده)
- گزارش کامل: `EXOBOX-LIBRARY-HEALTH-PHASE-1-REPORT.md`
- کامیت‌های کد: `9f3c415` (پیاده‌سازی) و `22be51d` (رفع کامپایل `FileSpec`)؛ Remote `feature/storage-completion = 22be51d` (+ کامیت مستندات)؛ `main = b95e0de` دست‌نخورده.
- افزوده‌شده: ماژول `library_health.rs` (جدول‌های افزایشی سلامت، `SCHEMA_VERSION=5` + بکاپ Migration، بررسی فقط‌خواندنی، ۸ وضعیت، چندفایلی/چندVolume، اتصال مجدد ایمن با `library_scan_files`، محدوده all/drive/folder، افزایشی، لغو/قطعی امن، ۶ فرمان Tauri)، توابع تست/ریشه در `disk_identity.rs`، UI «سلامت کتابخانه» + API/تایپ، تست UI و ۱۸ تست Rust مصنوعی، فیلترهای جدید CI.
- تست‌های محلی: `tsc --noEmit` موفق، `build:web` موفق، `library-health-ui-test.ts` ۷ پاس.
- CI ویندوز run `51832814814` روی `22be51d`: **completed / success** — Rust check، Core Rust tests (شامل `library_health::`، `disk_identity::`، `data_manager::`، `enrichment::`، `local_assets::`)، تست UI، بیلد NSIS/MSI و انتشار موفق.
- Release: **EXOBOX Windows development 1.2.0 build 33**، Commit `22be51d`، NSIS SHA-256 `92f55ec22041d9b75991b58e32b477d460e61ac5ceae8895b624b75d1e133ea5`.
- NOT VERIFIED: GUI واقعی ویندوز، دیدار بصری صفحه سلامت، آرشیو/هارد/ACL واقعی ویندوز، اجرای واقعی `save_library` در GUI. Phase 2/3 شروع نشده؛ `.vibe-changes/` BLOCKED.

## به‌روزرسانی ۲۰۲۶-۱۲-۲۵ — اصلاحات تکمیلی Library Health Phase 1
- گزارش کامل: بخش ۷ در `EXOBOX-LIBRARY-HEALTH-PHASE-1-REPORT.md`
- کامیت‌های کد: `3aba4c3`, `df9ce4a`, `a2493a4`, `b3558a4`؛ Remote `feature/storage-completion = b3558a4` (+ کامیت مستندات `[skip ci]`)؛ `main = b95e0de` دست‌نخورده.
- افزوده/اصلاح شد: فیلتر `active_in_library` در `fetch_library` و `search`؛ نمای کامل `fetch_library_including_inactive` و فرمان `load_library_archive`؛ استفاده از نمای کامل در dedupe/upsert/export؛ `RecoveryCenterWorkspace` جدید + آیتم نوار کناری «بازیابی کتابخانه»؛ فرمان `library_health_confirm_path` برای تأیید دستی مسیر با اعتبارسنجی، رد مسیر تکراری، حفظ ID و ثبت تاریخچه؛ کاندیدهای اسکنر برای رکوردهای legacy بدون هویت Volume (فقط `needs_review`، هرگز خودکار)؛ ستون‌های افزایشی `readable/size_matches/container_signature/stream_decodable` + خواندن محدود ۶۴ بایت اول برای سرآیند محفظه (بدون ادعای اعتبارسنجی کامل/دکود)؛ به‌روزرسانی متن UI؛ ۶ تست Rust جدید (مجموع ۲۴) و ۲ بررسی UI جدید (مجموع ۹).
- تست‌های محلی: `tsc --noEmit` = 0؛ `build:web` = 0؛ `library-health-ui-test.ts` = ۹ پاس؛ `git diff --check` = 0.
- CI ویندوز run `51847532938` روی `b3558a4`: **completed / success** — Rust check، Core Rust tests (شامل ۲۴ تست `library_health::` و همه فیلترهای قبلی)، تست UI (۹)، TS/Organizer checks، Web build، TransferEngine، NSIS/MSI و انتشار موفق.
- Release: **EXOBOX Windows development 1.2.0 build 37**، Commit `b3558a4`، NSIS SHA-256 `deb33e861735c1927e96ffd6f4ead52cfc99e605bb3111f0332a04e8769cbeaa`، MSI SHA-256 `4723be36bdb6d1215ec9097e3558cf4945942fcb0e0fd36e31a0ecd69d556379`.
- NOT VERIFIED: GUI واقعی ویندوز و دیدار بصری صفحه سلامت/بازیابی، ACL/Volume واقعی ویندوز، خروجی گرفتن واقعی از UI (فرمان و هندلر آماده‌اند). Phase 2/3 شروع نشده؛ `.vibe-changes/` BLOCKED.
