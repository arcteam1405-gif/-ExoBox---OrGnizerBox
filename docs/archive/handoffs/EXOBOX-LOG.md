# EXOBOX 1.2.0 — LOG (نشست تکمیل Stage B)

تاریخ: ۲۰۲۶-۱۲-۲۵ · شاخه: `feature/storage-completion`

1. بررسی واقعی GitHub در شروع: Remote `feature/storage-completion = b2590e7`، `main = b95e0de`، اختلاف محلی/remote صفر؛ CI قبلی run #27 روی `88aef5e` موفق. تغییرات Stage B قبلی uncommitted بودند و حفظ شدند. فایل‌های Handoff مستقل و `.vibe-changes/` وجود نداشتند.
2. خواندن گزارش‌ها و بررسی Diff Agent قبلی: موتور Stage B در Rust/TS اضافه شده بود اما UI مصرف‌کننده نداشت؛ سقف والد و چند باگ شناسایی شد.
3. تکمیل/اصلاح Backend: سقف ۴ والد، `Series Name/Season 1/episode.mkv`، رد پوشه‌های technical، Root-aware key در batch، `missing_original_numbers`، `is_generic_title`، حفظ سال شمسی و شاهد گروه؛ تست‌های Rust اضافه/به‌روزرسانی شد.
4. تکمیل Frontend/UI: مدل تصمیم دستی پایدار (`groupKey/groupTitle/removedFromGroup/keepUnnumbered` + `ManualGroupOverride`)، `legacyFolderGroups` کامل، `seriesTreesFromEntries`، `buildReadOnlyPreview`، کامپوننت `SeriesOrganizationPanel` (درخت، گروه‌ها، کنترل‌ها، خطاها) و `ReadOnlyPreviewPanel` فقط‌خواندنی؛ اتصال در `OrganizerWorkspace` و ذخیره/بازیابی `manualGroups` در `organizer_state.json`.
5. تست RED→GREEN: تست‌های جدید TS (۸ identification + ۹ UI/model/SSR) و Rust؛ سه شکست واقعی در مسیر کار دیده و اصلاح شد (شاهد batch تک‌ردیفی، شمارش گروه‌های تک‌فایل/فصل، ناپدید شدن گروه نادیده‌گرفته‌شده). همه تست‌های محلی و regression پاس شدند.
6. بررسی‌های محلی: `npx tsc --noEmit`، `npm run build:web`، Stage B identification ۸، Stage B UI/model ۹، architecture ۱۰، path ۱۷، normalize ۱۱، series ۱۱، fsutil ۵، rustfmt parse ۵ فایل، `git diff --check` — همه موفق.
7. Commit/Push: `ea1a0e7` (Backend/شناسایی Stage B) و `22b6499` (UI/کنترل‌ها/Preview)؛ push فقط به `feature/storage-completion` (fast-forward)؛ `main` دست‌نخورده.
8. CI ویندوز: run #28 روی `22b6499` — completed / success؛ Stage B identification/UI، Core Rust tests، Main Tauri Rust check، TransferEngine tests و build/انتشار موفق. Release build 28 با Commit `22b6499` و NSIS SHA-256 `8eeedede48824640b9e0506b619bc3bfe98e66c0deb4f1dd48f3339c0637c6b8` منتشر شد.
9. ثبت مستندات: به‌روزرسانی `EXOBOX-STAGE-B-IDENTIFICATION-REPORT.md` و `EXOBOX-MASTER-ROADMAP.md`؛ ساخت `EXOBOX-HANDOFF.md`، `EXOBOX-STATE.md`، `EXOBOX-NEXT.md`، `EXOBOX-LOG.md`؛ `.vibe-changes/` BLOCKED/موجود نیست.
10. توقف طبق مأموریت: GUI ویندوز/آرشیو/هارد واقعی NOT VERIFIED؛ هیچ Stage C/Storage/انتقال/Artwork شروع نشد.

## ۲۰۲۶-۱۲-۲۵ — Organizer debugging (باگ عنوان والد و شماره‌دار)
1. ممیزی Phase 1: `batch_file_parent` در Rust و `parentFolderOfEntry` در TS فقط آخرین والد (`Season 01`) را برمی‌گرداندند؛ سال والد در `parsed_year` استفاده نمی‌شد؛ `analyze_legacy_folder` هر گروه شماره‌دار را سریال قطعی می‌گرفت و `large_file_hint` بی‌اثر بود؛ `folder_title_candidate` پوشه‌های عمومی مانند `Series`/`Folder` را رد نمی‌کرد.
2. اصلاح Backend: `batch_folder_title` (حداکثر ۴ والد، رد فصل/فنی/عمومی)، عنوان `Title (Year)` در گروه، سال والد در `parsed_year`، `is_generic_title` با عدد انتهایی، `analyze_legacy_folder` نیازمند هویت پوشه برای شماره‌دارها.
3. اصلاح Frontend: `resolveTitleFolder` در `model.ts` هم‌راستا با Rust؛ `originalFolderName` از پوشه صاحب عنوان؛ `seriesLikely` و الگوی `explicit` هم‌راستا؛ کلید Root-aware تغییر نکرد.
4. تست‌ها: `scripts/organizer-debug-regression-test.ts` جدید ۷ پاس؛ Rust `series.rs` ۱۲ پاس؛ همه تست‌های قبلی TS (path 17، architecture 10، Stage B ID 8، Stage B UI 9) و tsc/build:web/diff-check پاس. `cargo check` محلی به‌دلیل offline نبودن crate `base64` ممکن نشد.
5. CI ویندوز: run #29 روی `2b55910` به‌دلیل شکست تست موجود `Movie.2024` (بعد از عمومی‌گرفتن `Movie`) FAILED شد؛ `is_generic_folder_name` از `is_generic_title` جدا شد و `Movie` معتبر ماند (`ba02939`). run #30 روی `ba02939` — completed/success؛ Release build 30 با NSIS SHA-256 `1b17028f88cd7cc9c9c2dd8f52abefe6467562ac2accc0ba9da692185c7fc62c` منتشر شد. گزارش کامل: `EXOBOX-ORGANIZER-DEBUG-HANDOFF.md`.

## ۲۰۲۶-۱۲-۲۵ — Stage C (هویت سریال/فصل/قسمت/فایل، عدم ادغام اشتباه، UPSERT حفظ‌کننده)
1. بررسی کارهای قبلی: Remote `feature/storage-completion = c944225` (Stage B + CI build 30 موفق)، `main = b95e0de`. Stage B کامل بود؛ GUI ویندوز هنوز NOT VERIFIED.
2. شکاف‌ها: `identity_matches` با `primary_file_name` متفاوت یا فایل بدون شماره در یک فصل ادغام می‌کرد؛ `seriesIdentityOf` fallback بدون سال؛ کلید قسمت TS در درخت و نسخه‌ها یکی نبود؛ UPSERT ناقص هویت سریال/قسمت/فصل ذخیره‌شده را پاک می‌کرد.
3. پیاده‌سازی افزایشی: ماژول خالص `organizer/identity.rs` (Series→Season→Episode→File keys)، اتصال در `media.rs` (`identity_matches`، `StoredPaths`، `insert_item`، `merge_media`)، TS (`mediaIdentityKeys`، fallback سال‌دار `seriesIdentityOf`، کلید مشترک `aggregateSeries`/`analyzeVersions`)، تست `scripts/organizer-stage-c-identity-test.ts` (۶ بررسی) و ۳ تست DB organizer + ۶ تست identity Rust؛ مرحله CI جدید.
4. تست RED→GREEN: تست Stage C اول شکست خورد (export نبود)؛ سپس همه پاس. محلی: tsc=0، build:web=0، Stage C=6، Stage B ID=8، Stage B UI=9، debug regression=7، architecture=10، path=17، diff-check=0.
5. محدودیت: `rustc`/`cargo` روی VM نیست؛ تست‌های Rust جدید فقط در CI ویندوز اجرا می‌شوند. Database/Migration/TransferEngine/Trash/mover تغییر نکردند؛ هیچ فایل واقعی تغییر نکرد.
6. کامیت کد `4adb289` روی `feature/storage-completion`؛ `main` دست‌نخورده. گزارش: `EXOBOX-STAGE-C-IDENTITY-REPORT.md`.
7. Push: `c944225..db3658f` به `feature/storage-completion` (fast-forward، بدون Force)؛ `main` دست‌نخورده. این کامیت ثبت وضعیت Push، CI ویندوز برای کد `4adb289` را فعال می‌کند.
8. CI ویندوز run `51806038514` روی `17e7392`: completed/success — Stage C identity (۶)، Stage B (۸/۹)، debug (۷)، architecture (۱۰)، path (۱۷)، TransferEngine tests، Main Tauri Rust check، Core Rust tests (شامل تست‌های جدید identity/stage_c) و بیلد/انتشار موفق. Release build 31 (NSIS SHA-256 `54177f253b1ed57f6f2382251c4735a114822c2b9485bbd766fef5e9cd065f23`). GUI/آرشیو واقعی NOT VERIFIED.

## ۲۰۲۶-۱۲-۲۵ — Library Health Phase 1
1. پیاده‌سازی ماژول `library_health.rs` (جدول‌های افزایشی، ۸ وضعیت، چندفایلی/چندVolume، حفاظت آفلاین، اتصال مجدد ایمن، محدوده/لغو/قطعی، ۶ فرمان Tauri)؛ `SCHEMA_VERSION=5` با بکاپ Migration.
2. UI «سلامت کتابخانه» (فقط‌خواندنی) + API/تایپ + SSR/model test؛ اتصال به AppSidebar/App.
3. ۱۸ تست Rust مصنوعی + ۷ تست UI؛ فیلترهای CI جدید (`library_health::`, `disk_identity::`, `data_manager::`, `enrichment::`, `local_assets::`).
4. کامیت‌ها `9f3c415`، `22be51d`؛ CI run `51831624296` روی `9f3c415` با یک خطای کامپایل شکست خورد؛ رفع در `22be51d`؛ run `51832814814` completed/success؛ Release build 33 (NSIS SHA-256 `92f55ec22041d9b75991b58e32b477d460e61ac5ceae8895b624b75d1e133ea5`).
5. گزارش کامل: `EXOBOX-LIBRARY-HEALTH-PHASE-1-REPORT.md`. GUI/آرشیو واقعی NOT VERIFIED. Phase 2/3 شروع نشد.

## ۲۰۲۶-۱۲-۲۵ — اصلاحات تکمیلی Library Health Phase 1
1. یکپارچگی کتابخانه فعال: فیلتر `active_in_library = 0` در `media::fetch_library` و `search`؛ `fetch_library_including_inactive` + فرمان `load_library_archive` برای dedupe/upsert/export؛ حفظ ردیف `media_items` و ID اصلی؛ به‌روزرسانی خودکار کتابخانه فعال پس از اسکن/بازیابی در UI.
2. بازبینی همه نماها: کتابخانه/علاقه‌مندی/جست‌وجو/اخیر/ناقص/جزئیات/Organizer/export همگی با وضعیت سلامت سازگار شدند (علاقه‌مندی بر اساس ID حفظ می‌شود؛ بکاپ کامل DB همه رکوردها را دارد).
3. Recovery Center جدید + فرمان `library_health_confirm_path`: کاندیدهای اسکنر برای legacy folder anchor فقط `needs_review`؛ تأیید دستی با اعتبارسنجی مسیر، رد مسیر تکراری/متعلق به رکورد دیگر، حفظ چندفایل/چندVolume، بدون درج رکورد جدید، ثبت تاریخچه.
4. شفاف‌سازی یکپارچگی: ستون‌های افزایشی `readable/size_matches/container_signature/stream_decodable`؛ خواندن محدود ۶۴ بایت اول برای سرآیند؛ UI صریحاً عدم اعتبارسنجی کامل محفظه و عدم دکود جریان را نشان می‌دهد. هیچ فایلی به‌خاطر سرآیند ناشناخته corrupt نشد.
5. تست‌ها: ۶ تست Rust جدید (مجموع ۲۴ در `library_health::tests`) و ۲ بررسی UI جدید (مجموع ۹)؛ همه در CI پاس. محلی: tsc=0، build:web=0، UI=9، diff-check=0.
6. کامیت‌ها: `3aba4c3`، `df9ce4a` (رفع borrow)، `a2493a4` (حفظ `needs_review` برای unknown)، `b3558a4` (رفع spec تکراری پوشه). CI run `51844074371` و `51845001273` و `51846293192` به‌ترتیب با ۱ خطای کامپایل و ۲ تست legacy شکست خوردند و هر سه علت واقعی رفع شد (تست‌ها تضعیف نشدند).
7. CI نهایی run `51847532938` روی `b3558a4`: **completed / success**؛ Release build 37 (Commit `b3558a4`، NSIS SHA-256 `deb33e861735c1927e96ffd6f4ead52cfc99e605bb3111f0332a04e8769cbeaa`، MSI SHA-256 `4723be36bdb6d1215ec9097e3558cf4945942fcb0e0fd36e31a0ecd69d556379`). GUI/ACL/Volume واقعی ویندوز NOT VERIFIED؛ Phase 2/3 شروع نشد.
