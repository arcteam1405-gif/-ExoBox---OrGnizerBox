# گزارش اجرایی نسخه 1.2.0 سینماتک مک — مدیریت هاردها، تشخیص نقش ویدئو و حفاظت از آرشیو

این فایل تنها گزارش انسانی این نسخه است و پس از هر تغییر معنادار به‌روزرسانی می‌شود.
وضعیت‌ها: `VERIFIED` (سناریوی واقعی اجرا و نتیجه مشاهده شد) · `TESTED` (تست محدود/شبیه‌سازی) · `IMPLEMENTED` (تغییر انجام شد، اجرا نشد) · `FAILED` · `BLOCKED`.

## مرحله ۰ — بازتولید روی نسخه پایه

| زمان و مرحله | فایل/تابع | مسئله و تغییر | فرمان دقیق یا مراحل تست | محیط و داده تست | انتظار و نتیجه واقعی | وضعیت | باقی‌مانده |
|---|---|---|---|---|---|---|---|
| 2026-12-22 · مرحله ۰ | `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.lock`, `package-lock.json` | نسخه پایه بررسی شد: همه `1.1.9` هستند؛ نصاب موجود `installer/Cinematec-Mac_1.1.9_x64-setup.exe` و سورس جلوتر نیست. | `grep -rn "1\.1\.9\|1\.2\.0" package.json src-tauri/Cargo.toml src-tauri/tauri.conf.json src-tauri/Cargo.lock package-lock.json` | ویندوز، ریشه `G:\ExoBox\exobox apps 2\orgnizerbox`؛ مخزن Git نیست | نسخه پایه `1.1.9` تأیید شد؛ نسخه‌های `1.2.0` دیگر در `Cargo.lock` مربوط به وابستگی‌های دیگرند. | VERIFIED | ارتقا به 1.2.0 انجام شد (مرحله ۸) |
| 2026-12-22 · مرحله ۰ | زنجیره ساخت Rust | کشف محیط: `stable-x86_64-pc-windows-gnu` با `D:\tools\mingw64\bin` (شامل `as.exe`) کار می‌کند؛ msvc روی سیستم لینکر/SDK کامل ندارد؛ `TEMP=/tmp` باعث خطای `dlltool: CreateProcess` می‌شود. | `export PATH="/d/tools/mingw64/bin:$HOME/.cargo/bin:$PATH"; export CARGO_TARGET_DIR="$HOME/AppData/Local/Temp/exo119"; cargo +stable-x86_64-pc-windows-gnu check --offline --target x86_64-pc-windows-gnu` | همان سیستم، کش وابستگی‌های 1.1.9 در `%TEMP%/exo119` | `cargo check` پایه: `Finished dev profile ... EXIT=0` (۷ دقیقه، لاگ `%TEMP%/cargo_check_base.log`). | VERIFIED | — |
| 2026-12-22 · مرحله ۰ | `scanner.rs::scan_folder_impl` | **بازتولید با خواندن کد:** همه فایل‌های ویدئویی از جمله `trailer.mp4` در `files`، `root_files` و `episode_files` قرار می‌گیرند؛ فیلم + تریلر به سریال تبدیل می‌شود. | بازبینی کد پایه + تست‌های `scanner::tests` و `video_role::tests` | سورس 1.1.9 | علت اثبات‌شده در سطح کد؛ فهرست `episode_files` هیچ فیلتر نقشی نداشت. | VERIFIED (شاهد کد) | اصلاح شد (مرحله ۲) |
| 2026-12-22 · مرحله ۰ | `local_assets.rs::discover/find_nested` | **بازتولید با خواندن کد:** `find_nested(folder, &["trailer.mp4"])` تریلر اولین زیرپوشه را به اثر نسبت می‌داد، حتی پوشه نامرتبط. | بازبینی کد `discover` و `find_nested` | سورس 1.1.9 | علت اثبات‌شده کد؛ به‌تنهایی اثبات‌کننده پخش قسمت اول نیست. | VERIFIED (شاهد کد) | اصلاح شد (مرحله ۲) |
| 2026-12-22 · مرحله ۰ | `mover.rs::move_media_to_drive` | **بازتولید با خواندن کد:** در مسیر `same_volume` تابع `rename` پیش از هر بررسی `delete_source` اجرا می‌شد؛ یعنی کپی روی همان پارتیشن مبدأ را حذف می‌کرد. `remove_dir_all` برای مبدأ، `.part` ثابت مشترک و `used_bytes` کورکورانه نیز وجود داشت. | بازبینی کد + تست `mover::tests::copy_mode_on_same_volume_keeps_source_intact` | سورس 1.1.9 | علت اثبات‌شده کد و تست واقعی روی مسیر موقت ویندوز. | VERIFIED | اصلاح شد (مرحله ۱) |
| 2026-12-22 · مرحله ۰ | `media.rs::persist_library/upsert_item` | **بازتولید با خواندن کد:** `persist_library` ابتدا `DELETE FROM media_items` را اجرا می‌کرد؛ `seasons`، `media_cast` و `extension_queue` (با CASCADE) حذف و دوباره درج می‌شدند. `upsert_item` ردیف تکراری را بیرون تراکنش حذف می‌کرد. | بازبینی کد + تست `persist_library_preserves_relations_and_extension_queue` | سورس 1.1.9 | علت اثبات‌شده کد. | VERIFIED | اصلاح شد (مرحله ۱) |
| 2026-12-22 · مرحله ۰ | `playback.rs::collect_sources`، `MovieTheater.tsx` | **بازتولید با خواندن کد:** `collect_sources` مسیر `trailer_path` را بدون کنترل نقش می‌پذیرفت؛ اگر به `01.mp4` اشاره کند همان قسمت به‌جای تریلر پخش می‌شود. `trailer_in_folder` هم هر `trailer.mp4` را بدون کنترل نقش قبول می‌کرد. پخش فیلم/تریلر در `MovieTheater` جدا بود (mode movie/trailer). | بازبینی کد + تست `commands::playback::tests` | سورس 1.1.9 | علت اثبات‌شده کد؛ داده تصویر مرجع بدون بازتولید زنده «خطای مسیریابی قطعی» نامیده نشد. | VERIFIED (شاهد کد) | اصلاح شد (مرحله ۲) |

### نقشه تولیدکننده/مصرف‌کننده مسیر پخش و تریلر (پایه 1.1.9)

| داده | تولیدکننده | مصرف‌کننده | قاعده انتخاب پایه |
|---|---|---|---|
| `media_items.trailer_path` / `trailerUrl` | `mover.rs::move_media_to_drive` (write_sidecars)، `download_media_assets`، `trailers.rs::download_trailer_for_media`، `save_library` از UI | `playback.rs::existing_file`، `MovieTheater.tsx`، `PreviewInspector`، `catalog.rs` | نخستین مسیر موجود روی دیسک، بدون کنترل نقش |
| `trailer.mp4` پوشه | `trailers.rs`، `mover.rs::save_trailer`، `local_assets.rs::discover` | `playback.rs::trailer_in_folder`، `local_assets` | اولین نام منطبق در پوشه یا هر زیرپوشه، بدون کنترل نقش و بدون تطبیق اثر |
| `primary_file_path` / `movie_path` | `scanner.rs`، `media.rs`، `mover.rs` | `playback.rs::existing_file`→`video_in_folder` (بزرگ‌ترین فایل) | مسیر ثبت‌شده یا بزرگ‌ترین ویدئوی پوشه |
| `episode_files` | `scanner.rs::scan_folder_impl` (همه فایل‌های ویدئویی)، `mediaScanner.ts` | `mover.rs`، `media.rs`، UI | همه فایل‌های ویدئویی بدون تفکیک تریلر/نمونه |
| `organization_status='moved'` | `mover.rs`، `save_library` | `DrivesWorkspace.tsx`، `resolve_transfer_source` | وضعیت DB حتی اگر هارد قطع باشد |

## مرحله ۱ — بستن مسیرهای خطرناک و حفظ داده‌های قبلی

| زمان و مرحله | فایل/تابع | مسئله و تغییر | فرمان/مراحل تست | داده تست | نتیجه | وضعیت | باقی‌مانده |
|---|---|---|---|---|---|---|---|
| 2026-12-22 · مرحله ۱ | `mover.rs::move_media_to_drive`, `transfer_entries`, `copy_file`, `validate_destination`, `journal_write`, `refresh_drive_usage` | Copy و Move صریح تفکیک شد: `delete_source=false` همیشه `copy_file` (حتی همان Volume) و هیچ تغییری در `media_items`/`drive_id`/`seasons` نمی‌دهد؛ `move_source=true` روی همان Volume فقط وقتی مقصد مجاز/خالی باشد `rename` می‌کند. فایل موقت `<name>.<uuid>.part` با `create_new`؛ SHA-256 مقصد مستقل + بازبینی هویت/هش مبدأ پیش از حذف؛ حذف تک‌فایل تأییدشده؛ پوشه فقط با `remove_dir` اگر خالی؛ `remove_dir_all` حذف شد؛ هر مرحله در جدول جدید `transfer_journal` ثبت می‌شود؛ به‌جای افزودن کورکورانه `used_bytes`، ظرفیت واقعی Volume دوباره خوانده می‌شود. | `cargo +stable-x86_64-pc-windows-gnu test ... commands::mover::tests` | مسیر موقت ویندوز، فایل ۶۴KB و ۱۰ بایت | تست copy روی همان Volume: مبدأ با همان محتوا باقی ماند، مقصد ساخته شد، هیچ `.part` نماند. تست move همان Volume: مبدأ حذف و مقصد سالم. تست validate: مقصد برابر/داخل مبدأ/خارج ریشه رد شد. خطای DB پس از انتقال: پیام «کپی/انتقال فایل‌ها تأیید شد اما ثبت پایگاه‌داده ناموفق بود (پاک‌سازی/ثبت باقی مانده)». | TESTED | تست قطع برنامه/قفل فایل/دیسک پر با ابزار واقعی انجام نشد |
| 2026-12-22 · مرحله ۱ | `media.rs::persist_library`, `insert_item`, `upsert_item` | `insert_item` به `INSERT ... ON CONFLICT(id) DO UPDATE` تبدیل شد؛ فصل‌ها فقط برای همان `media_id` بازنویسی می‌شوند؛ `persist_library` فقط شناسه‌های حذف‌شده از ورودی را حذف می‌کند (حذف صریح)؛ `upsert_item` کاملاً داخل یک تراکنش ادغام می‌کند، شناسه رکورد قبلی را حفظ و صف افزونه را منتقل می‌کند. | `cargo ... test ... persist_library_preserves_relations_and_extension_queue`, `persist_replaces_rows_and_cascades`, `duplicate_items_are_merged_into_one_row_and_paths_survive` | SQLite آزمایشی در پوشه موقت | رکورد به‌روزرسانی شد و `seasons`، `media_cast` و `extension_queue` حفظ شدند (شمارش ۱/۱/۱). | TESTED | تست مهاجرت/بازیابی WAL و قطع برق واقعی انجام نشد |
| 2026-12-22 · مرحله ۱ | `db/mod.rs` | جدول‌های `transfer_journal`, `storage_reservations`, `storage_jobs` و ستون‌های `storage_drives.volume_guid/volume_serial/is_enabled/min_free_bytes` با `CREATE TABLE IF NOT EXISTS`/`ensure_column` افزایشی و تکرارپذیر اضافه شدند. | `cargo test backend_tests::db_init_*` | پایگاه موقت | تست‌های init و مهاجرت قدیمی پاس شدند. | TESTED | پشتیبان‌گیری خودکار پیش از مهاجرت و بازیابی روی کپی 1.1.9 انجام نشد |

**تأیید مرحله ۱:** TESTED — Copy مبدأ را حفظ می‌کند و Move فقط فایل تأییدشده را حذف می‌کند (تست واقعی روی دیسک موقت). حذف/ثبت در قطع برنامه، قفل فایل، دیسک پر، تغییر مبدأ، خطای DB و ارتقای DB 1.1.9 با بازیابی واقعی هنوز آزمون نشده است.

## مرحله ۲ — موتور مشترک تشخیص نقش ویدئو

| زمان و مرحله | فایل/تابع | مسئله و تغییر | تست | داده تست | نتیجه | وضعیت | باقی‌مانده |
|---|---|---|---|---|---|---|---|
| 2026-12-22 · مرحله ۲ | `video_role.rs` (جدید) | تصمیم‌گیر واحد `classify(name, size, probe, ctx)` با نقش‌های `MainMovie/Episode/Trailer/ShortPreview/SampleExtra/Unknown/Invalid`؛ قواعد مرز مدت ۱۲۰/۳۰۰ ثانیه، مرز حجم دقیق ۱۰۰٬۰۰۰٬۰۰۰ بایت (هشدار فقط)، ارقام فارسی/عربی/لاتین، الگوهای S01E01/1x01/E01/Episode/قسمت/فصل، شماره خالی فقط در پوشه سریال، سال تنها قسمت نیست، تضاد «قسمت+تریلر» نیازمند بررسی، Sample/پشت‌صحنه تریلر نیست، نام عمومی/بی‌نام خودکار انتخاب نمی‌شود. | `cargo ... test commands::video_role::tests` | fixture متادیتا (مدت/حجم) | ۱۹ تست مستقل شامل جدول مرزها، ۱۱۹٫۹/۱۲۰/۳۰۰/۳۰۰٫۱، حجم مرزی، ارقام فارسی، تضاد، نقش دستی. | TESTED | تست ffprobe واقعی برای هر فایل و کش probe پیاده نشد |
| 2026-12-22 · مرحله ۲ | `scanner.rs::scan_folder_impl`, `ScannedFile`, `ScanResult` | اسکنر از `classify` عبور می‌کند؛ `trailer_files` جدا شد؛ تریلر/نمونه/نامشخص وارد `episode_files` و فیلم اصلی نمی‌شوند؛ فیلم+تریلر فیلم می‌ماند؛ فایل `.part` نادیده گرفته می‌شود؛ `role`/`role_reasons`/`needs_review` در نتیجه اسکن. | `cargo ... test commands::scanner::tests` | پوشه‌های موقت با ۱۲ قسمت + تریلر، فیلم+تریلر+پوستر، فایل بی‌نام، S01E01.Trailer | ۱۲ قسمت بدون تریلر خالی؛ با تریلر: ۱۲ قسمت و تریلر جدا؛ فیلم+تریلر: یک فیلم، صفر فصل، تریلر جدا؛ فایل بی‌نام: بدون فیلم اصلی و نیازمند بررسی؛ تضاد: نیازمند بررسی. | TESTED | probe واقعی ffprobe هنگام اسکن اضافه نشد (اسکن نام‌محور + ساختار پوشه) |
| 2026-12-22 · مرحله ۲ | `local_assets.rs::discover/find_nested_season_trailer` | جست‌وجوی تریلر در زیرپوشه فقط برای پوشه با نام فصل (Season/فصل/S01) مجاز شد؛ زیرپوشه نامرتبط رد می‌شود. | `cargo ... test nested_trailer_in_unrelated_folder_is_rejected` | پوشه موقت «Other Show/trailer.mp4» و «Season 01/trailer.mp4» | تریلر پوشه نامرتبط نادیده گرفته شد؛ تریلر پوشه فصل پذیرفته شد. | TESTED | — |
| 2026-12-22 · مرحله ۲ | `playback.rs::collect_sources`, `validate_trailer_candidate`, `MovieTheater.tsx`, `playback.ts` | ارجاع تریلر پیش از پخش اعتبارسنجی می‌شود: نام باید صریح تریلر باشد (نه نمونه/قسمت) و مسیر با `movie_path`، `primary_file_path`، یا هر `episode_files` یکی نباشد. در تضاد `trailer_path` خالی و `trailerBlocked=true` با دلیل برمی‌گردد؛ «تریلر موجود نیست» نمایش داده می‌شود؛ هیچ fallback تریلر→قسمت اول/فیلم اصلی وجود ندارد (تأیید بازبینی `MovieTheater`: `mode==='movie' ? movieUrl : trailerUrl`). | `cargo ... test commands::playback::tests` | پوشه سریال با `trailer_path=Season 01/01.mp4`؛ سریال بدون تریلر؛ فیلم با trailer.mp4 | مورد «آقازاده» (trailer_path=01.mp4): تریلر مسدود، `trailerBlocked=true` و هشدار «پخش تریلر مسدود شد»؛ پخش قسمت مستقل (`moviePath`) سالم؛ سریال بدون تریلر: `trailer_path=None`؛ تریلر معتبر انتخاب شد. | TESTED | اجرای واقعی پلیر ویندوز/Tauri و تست UI انجام نشد → VERIFIED نیست |

**تأیید مرحله ۲:** TESTED — قواعد نقش و مسیر پخش با تست‌های واقعی Rust پاس شده‌اند؛ پخش واقعی در اپ ویندوز و ffprobe روی فایل‌های واقعی آرشیو انجام نشده است.

## مرحله ۴/۵ — هویت، ظرفیت، تخصیص و رزرو (بخشی)

| زمان و مرحله | فایل/تابع | مسئله و تغییر | تست | داده تست | نتیجه | وضعیت | باقی‌مانده |
|---|---|---|---|---|---|---|---|
| 2026-12-22 · مرحله ۴/۵ | `drives.rs::real_volume_space`, `volume_key_for`, `safety_margin_bytes`, `predicted_fill_percent`, `evaluate_destinations`, `compute_plan_for`, `compute_storage_plan`, `get_storage_overview` | ظرفیت واقعی Sysinfo هر بار خوانده می‌شود؛ کلید Volume (حرف/مسیر) برای جلوگیری از جمع دوباره دو ریشه؛ حاشیه امن `H=max(5GiB, ceil(10%×B))`؛ شرط `min(F,A)>=R+B+H` با جمع `u128`؛ پُری پیش‌بینی `100×(C-F+R+B)/C` معیار اصلی انتخاب؛ در فاصله ≤۱ واحد درصد ترجیح کشور/پیش‌فرض/شناسه؛ سیاست کودک/دسته/آفلاین محدودیت قطعی با دلیل فارسی؛ همه مسیرها (خودکار/دستی/پیش‌نمایش) از همین تابع. نمای صفحه با جمع Volumeهای آنلاین یکتا. | `cargo ... test backend_tests::capacity_model_matches_required_examples`, `destination_evaluation_reports_reasons_and_manual_filter`, `routing_*` | اعداد مثال سند: ۲۰۰۰/۴۰۰۰ GiB و ورودی ۱۰۰ GiB؛ ۲٫۶۹ در برابر ۰٫۷۲۳ GiB | پُری ۶۵٪ و ۵۲٫۵٪ محاسبه شد؛ ورودی ۲٫۶۹ روی فضای ۰٫۷۲۳ رد شد؛ مقصد آفلاین/دسته نامناسب با دلیل رد شد؛ انتخاب کشوری/دسته در تست قدیمی پاس شد. | TESTED | هویت Volume GUID/شماره دیسک با API ویندوز و تست تغییر E→J و تعویض هارد پیاده/آزمون نشد؛ صفحه هنوز هم‌زمان‌سازی/صف پایدار UI کامل ندارد |
| 2026-12-22 · مرحله ۵ | `drives.rs::reserve_job_inner`, `reserve_storage_job`, `cancel_storage_job`, `list_storage_jobs` | رزرو در SQLite با قفل async برای سریال‌سازی تصمیم و تراکنش کوتاه: جمع رزروهای فعال Volume، بررسی تازه فضای قابل تخصیص، ثبت `storage_jobs` و `storage_reservations`. | `cargo ... test concurrent_reservations_allow_only_one_for_same_volume`, `reservations_are_counted_once_across_two_roots_on_same_volume` | SQLite موقت؛ دو درخواست ۶۰ GiB هم‌زمان با ۱۰۰ GiB آزاد | فقط یکی موفق شد؛ دیگری با پیام کمبود فضا رد شد و جمع رزرو ۶۰ GiB ماند. با دو ریشه هم‌Volume رزرو اول لحاظ شد. | TESTED | رزرو به فایل واقعی/صخره‌بندی صف متصل نشد؛ تست DB/AZ قطع برق، تغییر حرف درایو و لغو میان کار انجام نشد |

**تأیید مرحله ۴/۵ (جزئی):** TESTED — مدل ظرفیت و رزرو هم‌زمان روی SQLite موقت اثبات شد. هویت فیزیکی دیسک/Volume با API ویندوز، کش ۵ثانیه‌ای، رزرو-مصرف‌شده واقعی هنگام نوشتن، صف کامل کار با توقف/ادامه/تلاش مجدد و اتصال به انتقال واقعی پیاده نشده است.

## مرحله ۶ — صفحه «هاردها و انتقال» (بخشی)

| زمان و مرحله | فایل/تابع | مسئله و تغییر | تست | نتیجه | وضعیت | باقی‌مانده |
|---|---|---|---|---|---|---|
| 2026-12-22 · مرحله ۶ | `DrivesWorkspace.tsx`, `api.ts`, `playback.ts` | فیلترهای «نیازمند بررسی»، «بدون تریلر»، «کمبود فضا»، «آفلاین»، «در صف» اضافه شد. کارت هارد از `get_storage_overview` ظرفیت/آزاد/رزرو/قابل تخصیص/پُری/تعداد عنوان یکتا و دلیل آفلاین با دکمه «مشاهده دلیل» را نمایش می‌دهد؛ جمع بالا فقط Volumeهای آنلاین یکتا. پیام «تریلر نیازمند بررسی» در پلیر. `getStorageOverview` و `computeStoragePlan` در API اضافه شد. | `npm run build:web` → موفق (۶۸۶٫۶۳ kB)؛ `npx tsc --noEmit` بدون خطا در `src/`. | ظاهر صفحه در اپ دسکتاپ مشاهده نشد. | IMPLEMENTED | پیش‌نمایش «مرتب‌سازی خودکار»، پیش‌نمایش متعادل‌سازی فقط‌خواندنی، «باز کردن پوشه» به‌جای انتقال تکراری، نمایش جداسازی سه مسیر فعلی/ثبت‌شده/پیشنهادی، دکمه‌های جدا پخش قسمت/تریلر در ردیف، تأیید دستی نقش و تست UI ۱۵۸ اثر انجام نشد |

## مرحله ۷ — کنترل فضای تریلر

| زمان و مرحله | فایل/تابع | مسئله و تغییر | تست | نتیجه | وضعیت | باقی‌مانده |
|---|---|---|---|---|---|---|
| 2026-12-22 · مرحله ۷ | `trailer_opt.rs` (جدید), `trailers.rs::download_trailer_to_folder`, `mover.rs::save_trailer` | تریلر تازه تحت مدیریت برنامه: فایل `<20,000,000` بایت بدون هیچ تغییری حفظ (حتی 1080p)؛ برابر/بزرگ‌تر → FFmpeg دو گذر H.264/yuv420p/AAC/faststart، ارتفاع ≤۴۸۰ زوج بدون بزرگ‌نمایی، حفظ نسبت/چرخش، بودجه `8×19MB/duration` منهای صوت ۹۶kbps و ۲٪ سربار، بدون بریدن انتها؛ خروجی موقت اختصاصی در همان پوشه؛ اعتبارسنجی ffprobe (ویدئو، ارتفاع، مدت با اختلاف ≤۱ ثانیه، حجم)؛ یک تلاش دوباره با هدف ۱۸MB؛ خطا فایل اصلی را تغییر نمی‌دهد؛ یافتن ffmpeg/ffprobe از env/کنار برنامه/PATH/مسیرهای رایج؛ در yt-dlp خروجی ردشده حذف و خطا برگشت داده می‌شود. | `cargo ... test commands::trailer_opt::tests` | مرز دقیق ۲۰٬۰۰۰٬۰۰۰ بایت، فایل کوچک، محاسبه بیت‌ریت، ارتفاع، تست واقعی FFmpeg 1080p | تست واقعی FFmpeg/ffprobe: ویدئوی مصنوعی 1080p بزرگ‌تر از ۲۰MB ساخته شد و خروجی بهینه‌شده < ۲۰MB با ارتفاع ≤۴۸۰ و مدت منطبق تولید شد؛ فایل اصلی دست‌نخورده ماند (نتیجه دقیق در بخش خروجی تست). | TESTED | فهرست بهینه‌سازی آرشیو قدیمی و تبدیل با انتخاب کاربر پیاده نشد؛ تست قطع برق/دو درخواست هم‌زمان و شمارنده درخواست/FFmpeg انجام نشد |

**تأیید مرحله ۷:** TESTED — تبدیل واقعی FFmpeg روی یک fixture و مرزها پاس شد. بهینه‌سازی آرشیو قدیمی با رضایت کاربر و بررسی‌های هم‌زمانی/قطع انجام نشد.

## مرحله ۸ — نسخه، تست نهایی و نصب‌کننده

| مورد | نتیجه | وضعیت |
|---|---|---|
| ارتقای نسخه به `1.2.0` | `package.json`، دو ورودی بالای `package-lock.json`، `src-tauri/Cargo.toml`، ورودی `cinematec-organizer` در `Cargo.lock` و `tauri.conf.json` همگی `1.2.0` شدند. شناسه، نام محصول و مسیر app_data تغییر نکرد. | IMPLEMENTED (تأیید در بیلد) |
| تست Rust | `cargo check` پایه موفق. `cargo test --target x86_64-pc-windows-gnu` اجرای اول: ۱۱۵ پاس / ۷ شکست. رفع: حذف مضاعف فایل rename‌شده در `mover.rs`، نقش تریلر بدون probe و نام عمومی در `video_role.rs`، اصلاح انتظار تست حاشیه ۱۰٪ و شماره خالی. اجرای نهایی: **122 passed; 0 failed** (۹٫۹۲ ثانیه، شامل تست واقعی FFmpeg 1080p→<20MB). | VERIFIED (تست واحد یکپارچه) |
| تست پایتون/اسکرپر | به اسکرپر و دانلودر کامل دست زده نشد. | خارج از دامنه |
| بیلد وب | `npm run build:web` موفق؛ `npx tsc --noEmit` بدون خطای `src/`. | VERIFIED |
| نصاب ویندوز 1.2.0 | تلاش اول بیلد به‌علت انتخاب خودکار toolchain پیش‌فرض msvc برای build scriptها شکست خورد (`link.exe` GNU). با `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu` و `PATH=/d/tools/mingw64/bin:$HOME/.cargo/bin:$PATH`، `npx tauri build --target x86_64-pc-windows-gnu --bundles nsis` موفق شد. خروجی: `installer/Cinematec-Mac_1.2.0_x64-setup.exe`، ۹٬۵۹۷٬۳۶۵ بایت، FileVersion/ProductVersion=1.2.0 (بررسی با PowerShell)، SHA-256=`89fbcde07150cab82fa9579fcdabb919b9c49145efeef6f52d6255517de80bbd`. نصاب 1.1.9 در محل خود دست‌نخورده ماند. | VERIFIED (ساخت و فراداده بسته) |
| تست نصب/ارتقا/پخش روی ماشین جدا | انجام نشد. | BLOCKED (ماشین آزمون جدا در دسترس این اجرا نیست) |
| تست اسکرپر پایتون (عدم تداخل) | `python -m pytest catalog_scraper/tests -q --basetemp="$TEMP/cat_pytest_v120" -p no:cacheprovider` → **289 passed in 60.49s**. به اسکرپر، دانلودر کامل، موتور چندفلشی و سرور لینوکس تغییری داده نشد. | VERIFIED (تست موجود) |

### نمونه‌های واقعی خواسته‌شده

1. **انتخاب هارد:** در تست `capacity_model_matches_required_examples`، دو مقصد ۲۰۰۰ و ۴۰۰۰ GiB با مصرف ۱۲۰۰ و ۲۰۰۰ GiB و ورودی ۱۰۰ GiB: پُری پیش‌بینی‌شده ۶۵٪ و ۵۲٫۵٪ محاسبه شد و دومی (کمترین پُری) اولویت گرفت. ورودی ۲٫۶۹ GiB روی هارد با ۰٫۷۲۳ GiB آزاد با شرط `min(F,A)>=R+B+H` (حاشیه امن ۵ GiB) رد شد، حتی با ترجیح کشور/انتخاب دستی. رزرو هم‌زمان دو درخواست ۶۰ GiB روی ۱۰۰ GiB آزاد: فقط یکی موفق شد.
2. **جلوگیری از پخش قسمت اول به‌جای تریلر:** تست `commands::playback::tests::trailer_path_pointing_to_episode_is_blocked`: اثر سریال با `trailer_path = Season 01/01.mp4` → خروجی `trailerPath=None`، `trailerBlocked=true`، هشدار «ارجاع تریلر به فایل اصلی/قسمت «01.mp4» اشاره می‌کند؛ پخش تریلر مسدود شد»، و `moviePath` برای پخش مستقل قسمت سالم ماند. تست اسکنر: پوشه با ۱۲ قسمت `01.mp4`..`12.mp4` در `Season 01` و `trailer.mp4` → ۱۲ قسمت، تریلر جدا در `trailer_files` و خارج از `episode_files`.

### خلاصه کوتاه تحویل

- **علت‌های اثبات‌شده:** (۱) `scanner.rs` همه ویدئوها را قسمت/فیلم می‌گرفت؛ (۲) `local_assets.rs` تریلر هر زیرپوشه را می‌پذیرفت؛ (۳) `playback.rs` مسیر `trailer_path` را بدون کنترل نقش پخش می‌کرد؛ (۴) `mover.rs` در کپی روی همان Volume مبدأ را rename می‌کرد و `remove_dir_all` داشت؛ (۵) `media.rs` کل ردیف‌ها را حذف/درج می‌کرد و روابط CASCADE از دست می‌رفت؛ (۶) `save_trailer`/`trailers.rs` سقف ۲۰MB نداشتند.
- **فرضیه‌های تأییدنشده:** خطای مسیریابی «آقازاده» در داده واقعی و رفتار فایل `01.mp4` در «زخم کاری» بدون بازتولید زنده اثبات نشد؛ فقط سازوکار کد و با fixture تست شد.
- **تأیید مراحل:** مرحله ۰ VERIFIED (شاهد کد+محیط)؛ مرحله ۱ TESTED؛ مرحله ۲ TESTED؛ مرحله ۳ IMPLEMENTED (پارسر/مدل نقش و فیلتر آماده، فرمان «بررسی آرشیو موجود» و بازگشت تراکنشی کامل پیاده نشد)؛ مرحله ۴ IMPLEMENTED (هویت GUID/دیسک فیزیکی و تست تغییر حرف پیاده/آزمون نشد)؛ مرحله ۵ TESTED جزیی؛ مرحله ۶ IMPLEMENTED (UI مشاهده نشد)؛ مرحله ۷ TESTED؛ مرحله ۸ VERIFIED برای بیلد وب، تست Rust 122 پاس، pytest 289 پاس، ساخت نصاب؛ نصب/ارتقا/پخش واقعی BLOCKED.
- **مهاجرت/سازگاری:** جدول‌ها و ستون‌های جدید فقط افزایشی‌اند؛ `insert_item` upsert شد؛ حذف صریح برای ردیف‌های حذف‌شده لازم است. پشتیبان‌گیری خودکار پیش از ارتقای DB و آزمون بازگشت انجام نشد. نسخه محصول 1.2.0 شد؛ شناسه برنامه، نام محصول و مسیر داده ثابت ماند؛ تست‌های اسکرپر بدون تغییر پاس شدند.
- **خارج از دامنه / باقی‌مانده:** هویت فیزیکی دیسک/Volume با API ویندوز، صف کامل کار با توقف/ادامه/تلاش مجدد و اتصال به انتقال واقعی، «بررسی آرشیو موجود» با پشتیبان و بازگشت، بهینه‌سازی آرشیو قدیمی تریلر با رضایت کاربر، تبلت/شبکه/سرور لینوکس، دانلودر کامل.
- **نسخه و نصاب:** نسخه `1.2.0` · مسیر: `G:\ExoBox\exobox apps 2\orgnizerbox\installer\Cinematec-Mac_1.2.0_x64-setup.exe` · اندازه: ۹٬۵۹۷٬۳۶۵ بایت · زمان ساخت: `2026-12-22T10:12:09Z` (UTC) · SHA-256: `89fbcde07150cab82fa9579fcdabb919b9c49145efeef6f52d6255517de80bbd` · اجرای نسخه نصب‌شده: انجام نشد (نصب نشد).
- **راهنمای کوتاه مالک:**
  1. **بازبینی آرشیو قبلی:** فعلاً فرمان یکجای «بررسی آرشیو موجود» با پیش‌نمایش و بازگشت پیاده نشده؛ فعلاً اسکن پوشه نقش‌ها را در `files`/`trailer_files` گزارش می‌کند و ارجاع‌های مشکوک تریلر در پلیر مسدود و «نیازمند بررسی» علامت‌گذاری می‌شوند.
  2. **تنظیم نقش هارد:** در صفحه «هاردها و انتقال» ویرایش هارد دسته‌های مجاز، کشورها و الگوی مسیر را تعیین می‌کند؛ ترجیح کشور امتیاز ترجیح است و در فاصله ≤۱٪ پُری عمل می‌کند، ولی دسته مجاز/سیاست کودک/فضای کافی/آنلاین بودن محدودیت قطعی‌اند. رزرو و ظرفیت واقعی پس از ذخیره از دکمه «به‌روزرسانی»/بارگذاری صفحه خوانده می‌شود.
  3. **افزودن قسمت جدید:** پوشه سریال را با قسمت‌های جدید دوباره اسکن کنید؛ فقط فایل‌های با نقش قسمت وارد فصل می‌شوند و تریلر جدا می‌ماند. جریان «افزودن فقط قسمت ۱۳ به سریال منتقل‌شده» بدون انتقال کامل پیاده نشد.
  4. **تفاوت شبیه‌سازی و اجرا:** `computeStoragePlan`/پیش‌نمایش فقط خواندنی است و رزرو یا انتقالی نمی‌سازد؛ ثبت واقعی رزرو فقط با `reserveStorageJob` انجام می‌شود و انتقال فایل فقط با دکمه انتقال و فرمان `move_media_to_drive` اجرا می‌شود (کپی برای مشتری با `deleteSource=false` هیچ تغییری در آرشیو و پایگاه‌داده نمی‌دهد؛ انتقال با `deleteSource=true` فایل تأییدشده را جابه‌جا و وضعیت moved را ثبت می‌کند).



---

## ادامه توسعه 1.2.0 — نشست دوم (حفظ آرشیو، تریلر واقعی، افزودن قسمت جدید)

| زمان | بخش و فایل | تغییر | فرمان دقیق یا مراحل UI | داده آزمایشی | انتظار و نتیجه واقعی | وضعیت | کار باقی‌مانده |
|---|---|---|---|---|---|---|---|
| 2026-12-22T14:30Z | `src-tauri/src/commands/media.rs::persist_library`, `remove_media_items` | قرارداد ذخیره از «جایگزینی کل فهرست» به «فقط upsert» تغییر کرد: شناسه غایب از ورودی ناقص، پوشه قطع‌شده، صفحه فیلترشده یا لیست خالی هرگز حذف نمی‌شود. حذف فقط با `remove_media_items(ids)` یا `delete_media_item` و شناسه معلوم انجام می‌شود. تست قدیمی «ذخیره خالی = حذف همه» به حذف صریح تغییر کرد. | `cd src-tauri && cargo test --offline --target x86_64-pc-windows-gnu -- --test-threads=2` | DB موقت SQLite/WAL؛ تست `saving_partial_library_does_not_shrink_archive`: ۳ عنوان، ذخیره ۱ عنوان و سپس لیست خالی؛ تست `saving_158_of_10000_preserves_other_rows_and_relations`: ۱۰٬۰۰۰ عنوان، ویرایش ۱۵۸ عنوان | ۳ عنوان پس از ذخیره بخشی و لیست خالی باقی ماند؛ فصل/بازیگر/صف افزونه سالم. در تست ۱۰٬۰۰۰ عنوان: پس از ذخیره ۱۵۸ ویرایش، ۱۰٬۰۰۰ عنوان ماند، ۱۵۸ ویرایش‌شده و ۹٬۸۴۲ عنوان دیگر با فصل/بازیگر/صف افزونه دست‌نخورده. | TESTED (تست واقعی SQLite موقت) | بازیابی از backup/WAL و قطع برق واقعی تست نشد؛ snapshot خودکار پیش از ارتقای schema اضافه نشد |
| 2026-12-22T14:30Z | `src-tauri/src/commands/mover.rs::add_new_episodes_inner`, `add_new_episodes`, `src/lib/desktop/media.ts`, `src/components/DrivesWorkspace.tsx` | فرمان «افزودن قسمت جدید» برای سریال منتقل‌شده: اسکن پوشه ورودی با موتور نقش، مقایسه با فایل‌های مقصد، انتقال فقط قسمت‌های تازه به پوشه فصل موجود (پوشه موجود تعارض نیست)، فایل همنام هم‌اندازه skip و همنام متفاوت تعارض بدون بازنویسی؛ ثبت قسمت‌ها در DB با `upsert_item` بدون دست‌زدن به قبلی‌ها؛ دکمه «افزودن قسمت جدید» در ردیف سریال منتقل‌شده در DrivesWorkspace. | `cargo test ... add_new_episodes_transfers_only_new_episode_and_never_touches_old`؛ `npx tsc --noEmit`؛ `npm run build:web` | پوشه موقت: ۱۲ قسمت قدیمی در مقصد + پوشه ورودی ۱ تا ۱۳؛ تست واقعی فایل‌های کوچک | ۱۲ فایل قدیمی با همان هش و mtime ماندند؛ فقط `Season 01/13.mp4` منتقل شد؛ DB ۱۳ قسمت یکتا با `episodeCount=13`؛ اجرای دوم `addedFiles=[]` و `skippedExisting=12` و هیچ نوشتنی نکرد. | TESTED (فرمان/هسته واقعی؛ دکمه UI مشاهده نشد) | اجرای واقعی دکمه در اپ دسکتاپ و حالت‌های تعارض/قطع هارد تست نشد |
| 2026-12-22T14:30Z | `src-tauri/src/commands/playback.rs::collect_sources`, `src-tauri/src/backend_tests.rs::real_video_with_wrong_name_from_scan_to_playback_blocks_episode_as_trailer` | تست واقعی FFmpeg: ساخت mp4 با نام `01.mp4` و `02.mp4` در `Season 01`، اسکن پوشه، ساخت اثر با ارجاع اشتباه `trailer_path=Season 01/01.mp4`، ذخیره در SQLite، بارگذاری و حل منابع پخش؛ سپس افزودن `trailer.mp4` واقعی و اسکن دوباره. | `cargo test ... real_video_with_wrong_name_from_scan_to_playback_blocks_episode_as_trailer` | ویدئوهای واقعی ساخته‌شده با `ffmpeg -f lavfi -i color=c=black:s=160x120:d=... -c:v libx264 -pix_fmt yuv420p -movflags +faststart` در پوشه موقت | اسکن اول: ۲ قسمت و صفر تریلر؛ پخش تریلر مسدود (`trailer_blocked=true`، علت شامل «مسدود») و `movie_path` سالم؛ پس از افزودن تریلر واقعی: اسکن دوم `trailer.mp4` را در `trailer_files` آورد و پخش `trailer_path=trailer.mp4` را انتخاب کرد. | TESTED (مسیر واقعی فایل+DB تا مدل پخش) | کلیک واقعی در پلیر Tauri/ویندوز و ffprobe در اسکن انجام نشد → VERIFIED نیست |
| 2026-12-22T14:32Z | بررسی کامل پروژه | `npx tsc --noEmit` → ۹۳ خطا همه در `extension/VectorTrace-main/...` (پیش‌موجود)؛ خطای `src/` صفر. `npm run build:web` → موفق `✓ built in 713ms`، خروجی `dist/assets/index-CGRUruFK.js 688.70 kB`. `cargo test --offline --target x86_64-pc-windows-gnu -- --test-threads=2` → **126 passed; 0 failed** (۱۳٫۹۷ ثانیه) شامل تست واقعی FFmpeg تریلر و تست‌های بالا. تست پایتون `catalog_scraper` در این نشست بدون تغییر اجرا شد: **289 passed in 37.66s**. | دستورهای بالا | کل تست‌های Rust موجود و جدید | همه ۱۲۶ تست Rust پاس شدند؛ تست‌های اسکرپر پایتون ۲۸۹ پاس (در ابتدای نشست هم تأیید شده بود). | TESTED | تست UI (Vitest/Playwright) وجود ندارد؛ اجرای GUI انجام نشد |
| 2026-12-22T14:51Z | نصاب آزمایشی 1.2.0 (نشست دوم) | `npx tauri build --target x86_64-pc-windows-gnu --bundles nsis` با `PATH=/d/tools/mingw64/bin:$HOME/.cargo/bin:$PATH`، `CARGO_TARGET_DIR=$HOME/AppData/Local/Temp/exo119`، `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu`. دو شکست میانی بیلد: نبود `bindgen.rs` در خروجی release `libsqlite3-sys` و نبود کتابخانه `WebView2Loader.dll.lib` در خروجی `webview2-com-sys` (پاک‌سازی/بازساخت پکیج‌ها رفع شد). خروجی بیرون Git کپی شد. | `npx tauri build --target x86_64-pc-windows-gnu --bundles nsis` | سورس commit `687cb31` روی شاخه `feature/storage-completion` + گزارش (working tree فقط گزارش پس از commit) | بیلد موفق؛ `Cinematec-Mac_1.2.0_x64-setup.exe`، ۹٬۴۷۷٬۷۲۲ بایت (9.04 MiB)، FileVersion/ProductVersion=1.2.0، SHA-256=`3c74b930cb6a134b2bd4386460499712700a4519c99ab6c09aa3375de41a3e6b`، زمان بسته 2026-12-22 18:21:08 +0330. مسیر: `G:\ExoBox\exobox apps 2\cinematec-builds\cinematec-1.2.0-20261222-687cb31\Cinematec-Mac_1.2.0_x64-setup.exe`. نصاب‌های قبلی در `installer/` دست‌نخورده ماندند. | VERIFIED (ساخت بسته و فراداده) | نصب پاک/ارتقا از 1.1.9 روی VM انجام نشد (BLOCKED: VM جدا در دسترس نیست) |

**تأیید مرحله (نشست دوم):** TESTED — سه خروجی اول خواسته‌شده (تست تکرارپذیر عدم کوچک‌شدن آرشیو در ذخیره بخشی/۱۰٬۰۰۰ عنوان، تست ویدئوی واقعی FFmpeg از اسکن تا مدل پخش با مسدودکردن قسمت به‌جای تریلر، و جریان «افزودن قسمت جدید» تا انتقال فایل واقعی) پیاده و با تست واقعی پاس شدند. نصاب 1.2.0 دوباره با موفقیت ساخته شد (خارج از Git).

**موارد باز این نشست (TODO/BLOCKED، نه VERIFIED):**
- کلیک واقعی در UI دسکتاپ برای «افزودن قسمت جدید»، دکمه تریلر و اجرای پلیر: BLOCKED (اجرای GUI دیسکتاپ انجام نشد).
- snapshot سازگار WAL پیش از ارتقا + `integrity_check`/`foreign_key_check` روی مسیر ایزوله + آزمون بازیابی 1.1.9: TODO/BLOCKED (DB واقعی 1.1.9 در دسترس نیست؛ fixture قدیمی ساخته نشد).
- چهار نقطه بازیابی پس از بستن اجباری، Pause/Resume/Skip/Retry/Cancel صف، اتصال رزرو به انتقال واقعی: TODO (از نشست قبل باز است).
- ffprobe واقعی در اسکن با کش پایدار و اجرای محدود هم‌زمان؛ هویت هارد فیزیکی/Volume GUID با API ویندوز؛ بررسی آرشیو موجود با پیش‌نمایش/برگشت؛ پیش‌نمایش متعادل‌سازی؛ بهینه‌سازی آرشیو قدیمی تریلر با رضایت کاربر: TODO.
- تست‌های UI و لینت (پروژه اسکریپت lint/test UI ندارد؛ `npm run lint` همان `tsc --noEmit` است و ۹۳ خطای پیش‌موجود `extension/` دارد).

## ادامه روی دستگاه بعدی

- **شاخه:** `feature/storage-completion` (از `main`؛ commit پایه `9e490bf`).
- **آخرین commit سورس قبل از ثبت این گزارش:** `687cb31` — «Protect archive on partial saves and add new episodes to moved series» (شامل `media.rs`، `mover.rs`، `playback.rs`، `backend_tests.rs`، `lib.rs`، `media.ts`، `DrivesWorkspace.tsx`).
- **وضعیت working tree:** فقط `STORAGE-1.2.0.md` پس از commit ویرایش شده و در commit جداگانه ثبت می‌شود؛ تغییرات کد ثبت‌شده‌اند. هیچ Push انجام نشد (نیازمند مجوز صریح مالک).
- **کار انجام‌شده این نشست:** قرارداد upsert-only برای `persist_library` + `remove_media_items`؛ `add_new_episodes_inner`/فرمان/دکمه UI؛ تست واقعی FFmpeg اسکن→SQLite→مدل پخش؛ ۱۲۶ تست Rust پاس؛ بیلد وب پاس؛ نصاب آزمایشی 1.2.0 خارج از Git ساخته شد.
- **فایل‌های نیمه‌کاره:** ندارد؛ تغییرات کد commit شده‌اند.
- **آخرین تست:** `cargo test --offline --target x86_64-pc-windows-gnu -- --test-threads=2` → 126 passed, 0 failed (log: `%TEMP%/cargo_test_run6.log`). `npm run build:web` موفق. `npx tsc --noEmit` فقط ۹۳ خطای پیش‌موجود `extension/VectorTrace-main` دارد.
- **موانع:** اجرای GUI/Tauri واقعی روی ویندوز، VM برای نصب/ارتقا، DB واقعی 1.1.9، هارد USB واقعی در دسترس این نشست نبودند.
- **اولین اقدام دقیق بعدی:** (۱) بازیابی snapshot پیش از ارتقا با `VACUUM INTO` یا Online Backup + تست `integrity_check` و `foreign_key_check` در `db/mod.rs` پیش از `ALTER TABLE`؛ (۲) اتصال `move_media_to_drive`/`add_new_episodes` به رزرو `reserve_job_inner` در یک تراکنش و اجرای صف با Pause/Resume/Cancel؛ (۳) افتراق هویت Volume GUID/دیسک فیزیکی با API ویندوز؛ (۴) اجرای دستی سناریوی ۱۲→۱۳ در نسخه نصب‌شده روی VM.

---

## نشست سوم — پشتیبان‌گیری/بازیابی، هویت هارد، اتصال رزرو، تشخیص محتوا و FFprobe واقعی (2026-12-22)

| زمان (UTC) و مرحله | فایل‌های تغییرکرده | علت و نحوه پیاده‌سازی | دستور تست | داده و محیط تست | نتیجه واقعی | وضعیت | محدودیت‌های باقی‌مانده |
|---|---|---|---|---|---|---|---|
| 2026-12-22T16:00Z · مرحله ۱ (پشتیبان‌گیری/بازیابی) | `src-tauri/src/db/backup.rs` (جدید)، `src-tauri/src/db/mod.rs`، `src-tauri/src/storage_tests.rs` (جدید)، `src-tauri/src/lib.rs` | `init_with_options`/`init`: پیش از هر Migration روی پایگاه‌داده موجود، اگر `PRAGMA user_version` کمتر از `SCHEMA_VERSION=3` بود، بکاپ با `VACUUM INTO` (اسنپ‌شات تراکنشی سازگار با WAL) ساخته می‌شود؛ فراداده (زمان، نسخه schema مبدأ/مقصد، اندازه، SHA-256، سالم بودن، تعداد عنوان‌ها، اثر انگشت) در `backups/*.db.json` ثبت می‌شود؛ سلامت با `PRAGMA integrity_check` و `PRAGMA foreign_key_check` بررسی می‌شود؛ شکست بکاپ/سلامت، Migration را متوقف می‌کند؛ بکاپ تکراری با اثر انگشت (اندازه+mtime فایل DB و WAL) جلوگیری می‌شود؛ سیاست نگه‌داری `backup-policy.json` (پیش‌فرض ۳ نسخه، سقف ۲۰ GiB، آخرین نسخه سالم هرگز حذف نمی‌شود)؛ `restore_backup` پیش از جایگزینی بکاپ ایمنی `pre-restore` می‌گیرد، هش و سلامت بکاپ را بررسی می‌کند، فایل‌های `-wal`/`-shm` را پاک و اسکیما را بازیابی می‌کند و نتیجه را با `integrity_check`/`foreign_key_check` تأیید می‌کند؛ پس از موفقیت `user_version=3` ثبت می‌شود. | `cd src-tauri && cargo test --offline --target x86_64-pc-windows-gnu storage_tests -- --test-threads=1` | پایگاه‌داده آزمایشی مشابه 1.1.9 در پوشه موقت (۱۰٬۰۰۰ عنوان، ۱۵٬۰۰۰ فصل، ۱٬۰۰۰ بازیگر، ۱۰٬۰۰۰ `media_cast`) در حالت WAL با `wal_autocheckpoint=0` | ۴ تست پاس: (۱) `backup_before_migration_captures_wal_and_is_not_duplicated`: فایل `-wal` غیرخالی بود، بکاپ ۱۰٬۰۰۰ عنوان داشت، سالم بود، init دوم بکاپ تکراری نساخت؛ (۲) `failed_migration_restores_backup_with_integrity_and_foreign_keys`: شکست شبیه‌سازی‌شده Migration، بازیابی واقعی روی مسیر آزمایشی، `integrity_check=ok`، `foreign_key_check` خالی، شمارش‌های ۱۰٬۰۰۰/۱۵٬۰۰۰/۱۰٬۰۰۰/۱٬۰۰۰ و صفر ردیف یتیم، اسکیمای 1.1.9 برگشت و Migration مجدد موفق با حفظ داده؛ (۳) `backup_failure_blocks_migration_and_keeps_legacy_data`: مسدودکردن پوشه بکاپ → خطا، پایگاه‌داده دست‌نخورده و `user_version=0`؛ (۴) `backup_retention_limits_growth_and_keeps_latest_healthy`: با retention=2 فقط ۲ بکاپ ماند، با سقف حجم فقط آخرین سالم ماند، retention=0 به ۱ اصلاح شد. | TESTED (تست واقعی SQLite/WAL در مسیر موقت؛ بازیابی واقعی انجام شد) | بازیابی روی کپی DB عملیاتی 1.1.9 واقعی و قطع برق واقعی انجام نشد (BLOCKED: DB واقعی در این نشست در دسترس نیست)؛ فرمان Tauri برای بازیابی/فهرست بکاپ در UI اضافه نشد |
| 2026-12-22T16:20Z · مرحله ۲ (هویت هارد) | `src-tauri/src/commands/disk_identity.rs` (جدید)، `src-tauri/src/commands/drives.rs`، `src-tauri/src/commands/mod.rs` | لایه سه‌سطحی Physical Disk / Volume / Storage Root: فراخوانی مستقیم kernel32 (بدون crate جدید) شامل `GetVolumePathNameW`، `GetVolumeNameForVolumeMountPointW`، `GetVolumeInformationW` (شامل FILE_READ_ONLY_VOLUME)، `GetDiskFreeSpaceExW`، `DeviceIoControl` برای `IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS` (شماره دیسک‌های فیزیکی) و `IOCTL_STORAGE_QUERY_PROPERTY` (SeekPenalty → HDD/SSD، BusType/RemovableMedia → SATA/NVMe/USB/ATA/RAID). شناسه پایدار `vol:<guid>` (یا `serial:<hex>`، وگرنه `unknown:<path>`) جای حرف درایو؛ `volume_key_for` حالا شناسه پایدار می‌دهد و `legacy_volume_key_for` مسیر قبلی است؛ منطق خالص `resolve_binding` (Confirmed/LetterChanged/Replaced/Offline/UnknownIdentity)، `remap_root` با پشتیبانی مسیر فارسی/فاصله، `auto_archive_eligibility` (SSD سیستم‌عامل، فلش مشتری، دیسک ناشناخته و فقط‌خواندنی خودکار وارد آرشیو نمی‌شوند)، `share_physical_disk`، ذخیره `storage_volumes` در SQLite و ثبت `volume_guid/volume_serial` در `storage_drives` هنگام ذخیره تنظیمات؛ اتصال به `evaluate_destinations` (محدودیت انتخاب خودکار)، `get_storage_overview` (نوع هارد/اتصال/نقش/وضعیت هویت) و `reserve_for_volume` (تعویض هارد روی همان حرف → خطا و مسدود شدن انتقال). | `cargo test --offline --target x86_64-pc-windows-gnu disk_identity -- --test-threads=1` و سپس کل مجموعه | تست شبیه‌سازی با نمونه‌های Volume + اجرای واقعی Probe روی درایو C: در تست‌های رزرو | ۱۰ تست پاس: تغییر E→J (بازنویسی مسیر `آرشیو فیلم‌ها\هارد اصلی` به J)، تعویض هارد روی همان حرف (Replaced)، آفلاین، اتصال مجدد تأییدشده، دو ریشه روی یک Volume (یک کلید)، دو Volume روی یک دیسک فیزیکی، فقط‌خواندنی/فضای ناکافی، SSD سیستم/فلش/ناشناخته غیرمجاز، مسیر فارسی با فاصله، هویت نامشخص. | TESTED (منطق با نمونه شبیه‌سازی‌شده؛ فراخوانی API روی C: اجرا شد) | آزمون واقعی سخت‌افزاری با چند هارد USB و سناریوهای تغییر حرف E→J، قطع و اتصال، تعویض هارد و انواع دیسک انجام نشد (BLOCKED: هارد USB واقعی در دسترس نیست)؛ اعمال خودکار مسیر جدید (LetterChanged) در انتقال واقعی هنوز به‌صورت خودکار مسیرها را در DB بازنویسی نمی‌کند |
| 2026-12-22T16:25Z · مرحله ۳ (اتصال رزرو به انتقال) | `src-tauri/src/commands/drives.rs` (`reserve_for_volume`، `finish_job`، `mark_job_state`، `available_space_for_transfer`)، `src-tauri/src/commands/mover.rs` (`move_media_to_drive_inner`، `add_new_episodes_inner`، `transfer_entries`) | همه مسیرهای انتقال واقعی (انتقال دستی/کپی مشتری از `move_media_to_drive` و «افزودن قسمت جدید») پیش از نوشتن هر بایت از `reserve_for_volume` عبور می‌کنند: بررسی هویت Volume و تعویض هارد، فضای تازه، رزروهای دیگر و ثبت اتمیک Job+رزرو در SQLite؛ Move درون همان Volume با Rename فقط ۰ بایت اضافه رزرو می‌کند و Copy/Move بین دو Volume کل حجم را؛ اگر Rename شکست بخورد و به Copy تبدیل شود آزادِ فضای مقصد دوباره با حاشیه امن بررسی می‌شود؛ پس از انتقال موفق Job=`completed` و رزرو=`consumed`، در خطا Job=`failed` و رزرو=`released`. | `cargo test --offline --target x86_64-pc-windows-gnu storage_transfer_tests -- --test-threads=1` | دو اثر با فایل واقعی ۶۴ KiB، سقف مصنوعی ۵ GiB + ۱۲۸ KiB آزاد و یک رزرو فعال ۶۴ KiB دیگر، اجرای هم‌زمان دو `move_media_to_drive_inner` با `tokio::join!` | `reservation_rejects_second_real_transfer_before_any_write` پاس: دقیقاً یک انتقال موفق شد؛ انتقال ردشده با پیام «فضای قابل تخصیص ... کافی نیست» متوقف شد و پوشه مقصد آن هیچ فایلی نداشت (حتی یک بایت) و Job نساخت؛ Job موفق `completed` و رزروش `consumed`؛ رزرو عملیات دیگر `reserved` ماند؛ فایل موفق سالم بود. | TESTED | صف واقعی با Pause/Resume/Skip/Retry/Cancel و بازیابی پس از قطع برنامه پیاده نشد (TODO) |
| 2026-12-22T16:28Z · مرحله ۷ (تشخیص تکراری با محتوا) | `src-tauri/src/commands/mover.rs` (`add_new_episodes_inner`) | همنام‌بودن اندازه کافی نیست: برای فایل‌های همنام در مقصد با اندازه برابر، SHA-256 مبدأ و مقصد مقایسه می‌شود (هش فقط برای همان فایل‌های هم‌نام/هم‌اندازه، نه کل آرشیو)؛ محتوای یکسان = skip، محتوای متفاوت = تعارض با پیام «محتوای متفاوت» و بدون بازنویسی؛ فایل مبدأ حفظ می‌شود. | همان فرمان `storage_transfer_tests` | مقصد با `01.mp4` (AAAA) و `03.mp4` (same-content)؛ ورودی با `01.mp4` (BBBB، همان اندازه)، `02.mp4` تازه، `03.mp4` یکسان | `add_new_episodes_compares_hash_for_same_name_and_size` پاس: فقط `02.mp4` اضافه شد؛ `03.mp4` skip؛ `01.mp4` تعارض گزارش شد؛ مقصد همچنان AAAA و ورودی BBBB ماند؛ `result.ok=false`؛ رزرو/Job تکمیل شد. | TESTED | تست UI واقعی دکمه انجام نشد |
| 2026-12-22T16:35Z · مرحله ۸ (FFprobe واقعی و کش) | `src-tauri/src/commands/probe_cache.rs` (جدید)، `src-tauri/src/commands/scanner.rs` (`scan_folder_cached`، `scan_path_cached`، `scan_folder_core`)، `src-tauri/src/commands/mod.rs` | اجرای واقعی FFprobe (JSON) برای Duration/Width/Height/Video&Audio codec/Streams/Container/Rotation/FileSize با محدودیت هم‌زمانی Semaphore (۲) و کش پایدار در جدول `video_probe_cache` بر کلید (مسیر، اندازه، زمان تغییر)؛ اسکن مجدد فایل بدون تغییر FFprobe را دوباره اجرا نمی‌کند؛ شمارنده اتمی `ffprobe_execution_count` برای تست؛ اسکنر با `probe_available=true` و مدت واقعی از `classify` عبور می‌کند؛ `add_new_episodes_inner` هم از اسکن کش‌دار استفاده می‌کند. | همان فرمان `storage_transfer_tests` | فایل‌های واقعی ساخته‌شده با FFmpeg: `01.mp4`/`02.mp4` (۲ ثانیه)، `trailer.mp4` ۳۶۰ ثانیه، سپس تریلر واقعی ۹۰ ثانیه‌ای؛ ویدئوی ۳۶۰ ثانیه‌ای `Movie (2024).mp4` + تریلر ۹۰ ثانیه‌ای | دو تست پاس: (۱) `real_ffprobe_blocks_six_minute_trailer_and_caches_results`: اسکن اول ۳ اجرای FFprobe؛ تریلر ۶ دقیقه‌ای نقش Trailer نگرفت، `needs_review=true` و دلیل شامل «مدت» بود و در `trailer_files` نبود؛ اسکن دوم ۰ اجرای تازه (۳ ردیف کش)؛ پس از جایگزینی با تریلر ۹۰ ثانیه‌ای فقط ۱ اجرای تازه و تریلر شناخته شد؛ اطلاعات کامل Probe از کش (مدت ≈۹۰، ۱۶۰×۱۲۰، h264، container، حجم)؛ ذخیره DB، بازخوانی و `collect_sources` تریلر معتبر را انتخاب و پخش فیلم را حفظ کرد؛ اسکن چهارم ۰ اجرای تازه. (۲) `movie_with_valid_probe_roles_and_db_roundtrip`: فیلم اصلی ۳۶۰ ثانیه‌ای MainMovie، تریلر ۹۰ ثانیه‌ای Trailer معتبر، اسکن دوم از کش با ۰ اجرای تازه. | TESTED (FFprobe/FFmpeg واقعی) | اتصال Probe به `scan_movie_file`، `scan_media_path`، `pick_media_media_folder` و API فرمان‌ها هنوز به `scan_folder_cached` تغییر کامل نکرده (فقط موتور و `add_new_episodes`)؛ تست UI/پلیر واقعی انجام نشد |
| 2026-12-22T16:38Z · مرحله ۱۱ (جداسازی TypeScript) | `tsconfig.json` | بررسی شد: `extension/VectorTrace-main` یک پروژه مستقل افزونه مرورگر (WXT با `package.json`/`tsconfig.json`/`package-lock.json` خودش) است و در `src/`، `vite.config.ts` یا `package.json` ارجاعی به آن نیست. ریشه TypeScript با `include` صریح فایل‌های برنامه و `exclude` شامل `dist`، `node_modules`، `src-tauri`، `extension` جدا شد. هیچ فایلی حذف یا خطایی پنهان نشد. | `npx tsc --noEmit`؛ `npm run build:web` | کل پروژه | `npx tsc --noEmit`: خروجی خالی، صفر خطا (۹۳ خطای قبلی مربوط به پروژه جانبی بود و دیگر در محدوده بررسی برنامه نیست)؛ `npm run build:web` موفق. | VERIFIED | — |
| 2026-12-22T16:41Z · جمع‌بندی تست‌ها | — | اجرای کل مجموعه Rust پس از همه تغییرات؛ تست‌های پایتون بدون تغییر. | `cd src-tauri && cargo test --offline --target x86_64-pc-windows-gnu -- --test-threads=2` (log: `%TEMP%/cargo_test_run8.log`)؛ `python -m pytest catalog_scraper/tests -q ...` | کل تست‌های Rust (۱۲۶ قبلی + ۴ بکاپ + ۴ انتقال/کش + ۱۰ هویت = ۱۴۴) | **144 passed; 0 failed** (۱۲٫۴۵s). در اجرای میانی (قبل از ثبت ریشه مصنوعی در تست‌های مسیریابی) ۳ تست قدیمی مسیریابی به‌دلیل سیاست «SSD سیستم‌عامل آرشیو نمی‌شود» شکست خوردند؛ تست‌ها با ثبت ریشه موقت به‌عنوان «هارد آرشیو شبیه‌سازی‌شده» (نه حذف/تضعیف بررسی هویت) اصلاح شدند و مجدداً پاس شدند. | TESTED | — |

**تأیید مرحله‌ها (نشست سوم):** مرحله ۱ TESTED (ساخت بکاپ WAL، شکست Migration، بازیابی واقعی، integrity/foreign_key و ۱۰٬۰۰۰ عنوان در مسیر موقت)؛ مرحله ۲ TESTED در سطح منطق + اجرای API روی C:، سخت‌افزار واقعی BLOCKED؛ مرحله ۳ TESTED (رزرو واقعی پیش از نوشتن در`move_media_to_drive`/`add_new_episodes`)؛ مرحله ۷ TESTED؛ مرحله ۸ TESTED با FFprobe/FFmpeg واقعی و ثبت تعداد اجرا؛ مرحله ۱۱ VERIFIED؛ کل تست‌ها ۱۴۴ پاس.

**کارهای باقی‌مانده این دستور (TODO/BLOCKED — به‌عنوان تکمیل‌شده معرفی نمی‌شوند):**
- مرحله ۴: موتور کامل صف پایدار با حالت‌های QUEUED..CANCELLED و فرمان‌های Start/Pause/Resume/Skip/Skip Job/Cancel/Retry/Retry Failed Files/Change Priority/Open Destination/Clear Completed و کنترل واقعی نوشتن (TODO).
- مرحله ۵: اتصال `transfer_journal` به بازیابی پس از قطع برق/بستن برنامه، فایل موقت با شناسه Job، اصلاح رزروها و ۱۰ سناریوی آزمون (TODO).
- مرحله ۲: اجرای خودکار بازنویسی مسیر پس از تغییر حرف تأییدشده و آزمون سخت‌افزار واقعی (TODO/BLOCKED).
- مرحله ۶: مدیریت هم‌زمانی بر اساس Physical Disk، Shared Read/Fan-out (TODO).
- مرحله ۸: سیم‌کشی کامل فرمان‌های اسکن به `scan_folder_cached`/`scan_path_cached` (TODO).
- مرحله ۹: دکمه «بررسی آرشیو موجود» با گزارش خواندنی، بکاپ پیش از اصلاح، برگشت نگاشت و بهینه‌سازی تریلر قدیمی ≥۲۰MB (TODO).
- مرحله ۱۰: نمایش نوع هارد/نقش/وضعیت هویت و صف کامل در UI، سه مسیر جدا، پیش‌نمایش متعادل‌سازی Dry Run (TODO؛ فیلدهای جدید Backend آماده است).
- مرحله ۱۱: اجرای واقعی GUI دسکتاپ و کلیک‌های UI و پلیر (BLOCKED: دسکتاپ/VM در دسترس این نشست نیست).
- مرحله ۱۲: بنچمارک‌های واقعی انتقال/اسکن/SHA-256 و مقایسه با Robocopy (TODO).
- مرحله ۱۴: بیلد نهایی جدید فقط پس از تکمیل مراحل قابل اجرا؛ در این نشست نصاب جدید ساخته نشد (طبق قانون ۱) و نصاب‌های قبلی دست‌نخورده ماندند.
- Push و ادغام با main انجام نشد؛ فقط commit محلی روی `feature/storage-completion`.

## ادامه توسعه در نشست بعدی

- **شاخه Git:** `feature/storage-completion` (از `main`؛ commit پایه `9e490bf`؛ آخرین commit معتبر پیش از این گزارش `98143db`؛ commit کد این نشست پس از این گزارش ثبت می‌شود).
- **آخرین مرحله کامل:** مرحله ۹ نشست قبل نبود؛ در این نشست مراحل ۱ (پشتیبان/بازیابی)، بخشی از ۲ (هویت هارد)، ۳ (اتصال رزرو به انتقال واقعی)، ۷ (محتوای تکراری) و ۸ (FFprobe واقعی + کش) پیاده و تست شدند؛ مرحله ۱۱ (جداسازی TypeScript) هم کامل شد.
- **مرحله در حال انجام:** مرحله ۴ (موتور صف انتقال) — هنوز شروع نشده.
- **کارهای انجام‌نشده:** صف واقعی Pause/Resume/Skip/Retry/Cancel (مرحله ۴)، بازیابی پس از قطع (مرحله ۵)، هم‌زمانی بر اساس دیسک فیزیکی و Fan-out (مرحله ۶)، سیم‌کشی کامل اسکن فرمان‌ها (مرحله ۸)، بررسی آرشیو موجود (مرحله ۹)، UI (مرحله ۱۰)، تست GUI (مرحله ۱۱)، بنچمارک (مرحله ۱۲)، بیلد نهایی (مرحله ۱۴).
- **فایل‌های تغییرکرده:** `src-tauri/src/db/backup.rs` (جدید)، `src-tauri/src/db/mod.rs`، `src-tauri/src/commands/disk_identity.rs` (جدید)، `src-tauri/src/commands/probe_cache.rs` (جدید)، `src-tauri/src/commands/drives.rs`، `src-tauri/src/commands/mover.rs`، `src-tauri/src/commands/scanner.rs`، `src-tauri/src/commands/mod.rs`، `src-tauri/src/lib.rs`، `src-tauri/src/backend_tests.rs`، `src-tauri/src/storage_tests.rs` (جدید)، `src-tauri/src/storage_transfer_tests.rs` (جدید)، `tsconfig.json`، `STORAGE-1.2.0.md`.
- **آخرین آزمایش:** `cargo test --offline --target x86_64-pc-windows-gnu -- --test-threads=2` → **144 passed, 0 failed** (log: `%TEMP%/cargo_test_run8.log`). `npx tsc --noEmit` → صفر خطا. `npm run build:web` → موفق. تست‌های پایتون تغییر نکردند.
- **خطاهای باقی‌مانده:** هشدارهای dead_code قدیمی در `video_role.rs`؛ خطای مسیریابی/پخش واقعی UI تست نشده؛ ۳ تست مسیریابی قدیمی نیازمند ثبت ریشه شبیه‌سازی‌شده به‌عنوان هارد آرشیو شدند.
- **اولین اقدام لازم برای ادامه:** پیاده‌سازی موتور صف واقعی در Backend (جدول/ستون‌های `storage_jobs`: kind، priority، total_files، done_files، total_bytes، transferred_bytes، verified_bytes، سرعت/ETA، retry_count، error، started_at/finished_at، reserve_state، verify_state، current_file) با کنترل اتمیک Pause/Cancel/Skip در حلقه `copy_file` و فرمان‌های Start/Pause/Resume/Skip/Skip Job/Cancel/Retry/Retry Failed Files/Change Priority/Open Destination/Clear Completed؛ سپس اتصال آن به `move_media_to_drive_inner`/`add_new_episodes_inner` و بازیابی `transfer_journal` در شروع برنامه (مرحله ۵).
- **موانع:** هارد USB واقعی، VM/دسکتاپ برای اجرای GUI و DB عملیاتی 1.1.9 در دسترس نیستند.

<!-- ادامه نشست صف انتقال -->

## مرحله ۹ — موتور صف واقعی انتقال، بازیابی پس از قطع و هم‌زمانی بر اساس دیسک فیزیکی

**محیط و شاخه این اجرا (مهم):** این نشست در محیط ابری لینوکس (Ubuntu 24.04، Rust 1.100.1، بدون GTK/WebKit و بدون toolchain ویندوز) روی مخزن متصل اجرا شد. شاخه کاری `freebuff/a69008788661ab089de41dc6` و Commit پایه `9e490bf` («ExoBox v.1.0.0») بود؛ Commitهای `9f526c1` و `459c0e2` روی شاخه `feature/storage-completion` در این مخزن در دسترس نبود (فقط `main` و Commit پایه موجود بود). بنابراین مطالب همین گزارش (مراحل ۰ تا ۸) به‌عنوان وضعیت پایه خوانده و توسعه از همان ادامه شد. هیچ Push/Merge با `main` انجام نشد. نسخه محصول (`1.2.0`)، نصاب قبلی و آرشیو واقعی تغییر نکردند.

### فایل‌های تغییرکرده

| نوع | فایل | توضیح |
|---|---|---|
| جدید | `src-tauri/transfer_engine/Cargo.toml`, `src/.../lib.rs`, `src/.../schema.rs`, `tests/scenarios.rs` | crate مستقل موتور صف (`exobox-transfer-engine`، بدون وابستگی Tauri تا جدا قابل ساخت و آزمایش باشد) |
| جدید | `src-tauri/src/commands/transfer_queue.rs` | فرمان‌های Tauri لایه نازک روی موتور |
| جدید | `src/components/TransferQueuePanel.tsx` | پنل «صف واقعی انتقال» با تمام دکمه‌های عملیاتی |
| تغییر | `src-tauri/Cargo.toml` | وابستگی مسیر `transfer_engine` |
| تغییر | `src-tauri/src/db/mod.rs` | `transfer_engine::schema::ensure(&pool)` (افزایشی، `CREATE TABLE IF NOT EXISTS`) |
| تغییر | `src-tauri/src/state.rs` | فیلد `transfer: Arc<TransferEngine>` |
| تغییر | `src-tauri/src/lib.rs` | ساخت موتور، وصل‌کردن ثبت نهایی به `mover::finalize_queue_job`، رویداد `transfer-queue`، بازیابی و شروع خودکار در استارت، ثبت ۱۳ فرمان جدید |
| تغییر | `src-tauri/src/commands/mod.rs` | `pub mod transfer_queue` |
| تغییر | `src-tauri/src/commands/mover.rs` | `finalize_queue_job` (ثبت نهایی idempotent برای حالت move: sidecar + به‌روزرسانی `media_items`/`seasons` + journal) |
| تغییر | `src/lib/desktop/api.ts` | نوع `TransferJobView` و ۱۳ تابع IPC صف |
| تغییر | `src/components/DrivesWorkspace.tsx` | دکمه «انتقال به هارد» در دسکتاپ کار واقعی در صف ثبت و شروع می‌کند؛ نمایش پنل صف؛ به‌روزرسانی وضعیت اثر فقط از رویداد تکمیل واقعی Backend |

### معماری جدید

- **جدول‌های جدید (افزایشی):** `transfer_jobs` (یک کار = یک اثر روی یک مقصد با `priority`, `mode`, `state`, `disk_key`, `source_disk_key`, `volume_key`, شمارنده‌ها، پیام/خطا، `finalized`)، `transfer_files` (هر فایل با `state`: `pending/copying/verifying/done/failed/skipped`، `sha256`، `copied_bytes`، `temp_path`، `attempts`، `error`)، `transfer_queue_state` (توقف سراسری صف). رزرو از جدول موجود `storage_reservations` با `job_id` کار استفاده و در پایان/لغو آزاد می‌شود.
- **چرخه کار:** `queued → running → finalizing → completed`؛ شاخه‌ها: `paused` (ادامه از همان بایت)، `failed` (با علت)، `cancelled`، `skipped`. Start/Pause/Resume/Skip File/Skip Job/Cancel/Retry/Retry Failed Files/Clear Completed/تغییر اولویت همه در Backend واقعی عمل می‌کنند.
- **ایمنی فایل:** کپی در فایل موقت اختصاصی `.<name>.<uuid>.part` با `sync_all`، بررسی اندازه و SHA-256 مستقل مقصد، سپس `rename` به نام نهایی. در حالت `move`، حذف مبدأ فقط **پس از تأیید همه فایل‌ها + موفقیت ثبت نهایی** و با بررسی دوباره اندازه/هش مقصد و مبدأ انجام می‌شود؛ پوشه فقط اگر خالی باشد حذف می‌شود. در `copy_only` مبدأ هرگز حذف یا تغییر نام نمی‌شود.
- **بازیابی پس از قطع:** در استارت، کارهای `running/finalizing/cancelling` شناسایی می‌شوند؛ کار به `queued` (یا لغو) و فایل‌های `copying/verifying` به `pending` با حفظ `temp_path`/`copied_bytes` برمی‌گردند. فایل‌های `done` دوباره کپی نمی‌شوند (فقط اندازه/هش مقصد بررسی می‌شود؛ در صورت ناسازگاری دوباره در صف قرار می‌گیرد). فایل‌های موقت باقی‌مانده (از جمله `.part` بی‌صاحب) فقط گزارش می‌شوند و هرگز خودکار حذف نمی‌شوند. در پایان، همه فایل‌های `pending` از فایل موقت موجود ادامه می‌دهند.
- **ثبت نهایی و شکست DB:** `finalize_queue_job` idempotent است؛ اگر شکست بخورد کار `failed` می‌شود ولی فایل‌ها در مقصد تأییدشده و مبدأ دست‌نخورده می‌ماند. `Retry` فقط ثبت نهایی و حذف مبدأ را تکرار می‌کند و فایل‌ها دوباره کپی نمی‌شوند (`files_reused_verified`).
- **هم‌زمانی:** کلید `disk_key` دیسک فیزیکی مقصد است (ویندوز: شماره Disk فیزیکی از `Get-Partition` با کش و fallback حرف درایو؛ لینوکس: دستگاه بلوکی والد از `/sys/dev/block`). قیدها: حداکثر `max_parallel_jobs=3`، حداکثر ۱ کار فعال روی هر دیسک مقصد، حداکثر ۱ کار فعال روی هر دیسک مبدأ (کنترل فشار خواندن/نوشتن HDD)؛ دیسک‌های مستقل موازی‌اند؛ خطای یک کار روی کارهای دیگر اثری ندارد؛ بافر هر کار ثابت `1 MiB` است؛ موتور و UI روی ترد جدا هستند و UI مسدود نمی‌شود.
- **صف و رابط:** پنل «صف واقعی انتقال» عنوان اثر، نام فایل جاری، مبدأ، مقصد، درصد، سرعت، حجم منتقل‌شده/باقی‌مانده، زمان تخمینی، وضعیت، شمارش فایل‌ها، اولویت و علت خطا را از `list_transfer_jobs`/رویداد `transfer-queue` نشان می‌دهد. «انتقال به هارد» در دسکتاپ دیگر یک‌باره کپی نمی‌کند؛ کار واقعی در صف ثبت و شروع می‌شود و «منتقل‌شده» فقط با رویداد تکمیل واقعی Backend در UI منعکس می‌شود.

### تست‌های اجراشده و نتایج واقعی

همه تست‌ها در پوشه موقت با فایل‌های ساختگی اجرا شدند:
`cd src-tauri/transfer_engine && cargo test -- --nocapture --test-threads=1`
نتیجه نهایی: **۳ تست واحد + ۱۶ تست سناریو = ۱۹ پاس، ۰ شکست** (حدود ۲۲ ثانیه). متریک‌ها از اجرای آخر (`/tmp/engine_tests_final.log`):

| سناریو | اندازه (بایت) | SHA-256 (فایل شاخص) | زمان | سرعت متوسط | VmHWM کل فرایند | موفق/ناموفق | مبدأ | مقصد |
|---|---|---|---|---|---|---|---|---|
| ۱. یک فایل بزرگ ۴۸MiB | 50,331,648 | `411f4b99…aa0e8ae` | 1299ms | 38.7 MB/s | 98,288 KB | 1/0 | دست‌نخورده | تأییدشده |
| ۲. ۲۰ فایل کوچک | 2,811,440 | `ff1322f8…b9b121c` | 731ms | 3.8 MB/s | 98,288 KB | 20/0 | دست‌نخورده | تأییدشده |
| ۳. فصل کامل ۱۲ قسمت + تریلر | 3,185,742 | `f617b175…41138f8` | 425ms | 7.5 MB/s | 98,288 KB | 13/0 | دست‌نخورده | تأییدشده |
| ۴+۵. توقف در ۳۱٫۳٪ و ادامه | 33,554,432 | `92bddce4…b46a0b1` | 2174ms (ادامه 1280ms) | 15.4 MB/s | 98,288 KB | 1/0 | دست‌نخورده | تأییدشده؛ فایل موقت حفظ و از همان بایت ادامه یافت |
| ۶. Skip فایل جاری | 41,943,040 | `cc18a913…cc36bfb` | — | — | 98,288 KB | 1/0 + ۱ ردشده | فایل ردشده در مبدأ ماند | فایل اول غایب، فایل دوم تأییدشده |
| ۷. Cancel کار | 33,554,432 | `c5276d42…09ba94` | — | — | 111,372 KB | 0/0 | دست‌نخورده | غایب؛ فایل موقت خودِ کار حذف شد |
| ۸. Retry فایل ناموفق | 2,097,152 | `2c247789…fad324` | — | — | 111,372 KB | 1/1 | دست‌نخورده | پس از رفع تضاد تأییدشده |
| ۹. قطع مقصد + ایزوله بودن | 4,194,304 | `863279ea…69bf0a` | — | — | 111,372 KB | 1/1 | مبدأ کار ناموفق حفظ شد | مقصد B تأیید؛ مقصد A موقت حفظ |
| ۱۰. پر شدن مقصد (شبیه‌سازی) + ادامه | 6,291,456 | `0b8379af…d61b` | — | — | 111,372 KB | 1/1 | دست‌نخورده | پس از Retry از موقت، تأییدشده |
| ۱۱+۱۲. بستن اجباری، اجرای مجدد، بازیابی | 19,922,944 | `871ccd0c…7ef61` | — | — | 111,372 KB | 3 (۲ کپی + ۱ بازاستفاده) /0 | دست‌نخورده | تأییدشده؛ فایل تأییدشده قبلی دوباره کپی نشد؛ `.orphan.random.part` حفظ شد |
| ۱۳. سه مقصد موازی | 37,748,736 | (هر سه تأییدشده) | 1616ms | 23.3 MB/s | 111,392 KB | 3/0 | دست‌نخورده | هر سه تأییدشده؛ هم‌پوشانی ≥۲ کار فعال مشاهده شد |
| ۱۴. تکرار پس از موفقیت | 3,145,728 | `16771287…c367` | — | — | 111,392 KB | 1/0 (۰ کپی جدید، ۱ بازاستفاده) | دست‌نخورده | بدون تغییر (mtime ثابت) |
| ثبت نهایی DB ناموفق + Retry | 1,572,864 | `dd7b0fc1…7d716` | — | — | 111,392 KB | 2/1 | فقط پس از ثبت نهایی موفق حذف شد | تأییدشده |
| قید دیسک/اولویت | — | — | — | — | — | پاس | — | اولویت بالاتر اول شروع شد؛ دو کار هم‌دیسک سریال شدند |
| اعتبارسنجی مقصد ناامن | — | — | — | — | — | پاس | — | مقصد داخل مبدأ/خارج ریشه رد شد |
| Fan-out (بنیچ‌مارک) | 50,331,648 | — | سریال‌شده 16ms / موازی 14ms | ~3.1GB/s در برابر ~3.4GB/s | — | — | — | روی همان فایل‌سیستم VM تقریباً برابر |

**توجه به تفسیر متریک‌ها:** مقادیر RAM «VmHWM کل فرایند تست» است، نه فقط موتور؛ بافر موتور `1MiB` به‌ازای هر کار فعال است. تست‌های ۰۱ تا ۰۳ سرعت واقعی موتور (کپی ۱MiB + `sync_all` + دو بار SHA-256) را نشان می‌دهند. در تست‌های ۰۶ تا ۱۴ مقدار `duration_ms=0` یعنی متریک آن سناریو روی مسیر اصلی اندازه‌گیری نشده (زمان‌بندی داخلی برای آن‌ها ثبت نشده)، نه انتقال صفر؛ خروجی هر تست با assertهای محتوایی تأیید شده است.

### یکی‌سازی Fan-out (بنچمارک و تصمیم)

- **بنچمارک:** سه فایل ۱۶MiB روی همان فایل‌سیستم VM: اجرای محدود/سریال ۱۶ms (۳٫۱۰GB/s) در برابر اجرای هم‌زمان ۱۴ms (۳٫۳۹GB/s) — اختلاف در حد نویز کش/صفحه‌بندی VM است و برای HDD/فلش واقعی قابل استناد نیست.
- **طراحی پیشنهادی:** Fan-out به‌صورت N کار مستقل (یکی برای هر مقصد) با همان مبدأ و `disk_key` جدا؛ قید فعلی «۱ کار فعال روی هر دیسک مقصد و ۱ خواندن روی دیسک مبدأ» به‌طور خودکار فشار HDD را کنترل می‌کند؛ به‌جای یک کار چندمقصدی، هر مقصد رزرو/وضعیت/Retry مستقل دارد و شکست یکی بقیه را خراب نمی‌کند.
- **وضعیت:** طراحی و بنچمارک مقدماتی انجام شد؛ پیاده‌سازی Fan-out **TODO** است تا روی دستگاه واقعی با چند فلش USB و دیسک‌های مستقل بنچمارک شود.

### اجرای UI و بیلد

- `npx tsc --noEmit`: هیچ خطایی در `src/` نبود (فقط خطاهای ازپیش‌موجود پوشه `extension/VectorTrace-main` گزارش شد که به این تغییرات مربوط نیست).
- `npm run build:web`: موفق (`✓ built in 887ms`).
- اندازه/ظاهر پنل جدید در اپ دسکتاپ **دیده نشد** (اجرای اپ دسکتاپ در این محیط لینوکسی بدون GTK/WebKit ممکن نبود) → نمایش UI تأییدنشده است.
- **کامپایل کامل crate اصلی Tauri انجام نشد** چون کتابخانه‌های سیستمی WebKitGTK/GTK و toolchain ویندوز در دسترس نبودند. crate موتور (`src-tauri/transfer_engine`) کامل کامپایل و تست شد و فایل‌های تغییرکرده crate اصلی با `rustfmt` از نظر نحو (parse) بررسی و بدون خطای نحو بودند؛ اما خطاهای نوعی احتمالی crate اصلی فقط با `cargo check` روی دستگاه ویندوز روشن می‌شوند.

### وضعیت TODO / IMPLEMENTED / TESTED / VERIFIED

| قابلیت | وضعیت | توضیح |
|---|---|---|
| صف پایدار SQLite + اولویت + Start/Pause/Resume/Skip File/Skip Job/Cancel/Retry/Retry Failed Files/Clear Completed | TESTED (موتور) + IMPLEMENTED (Tauri/UI) | ۱۹ تست موتور پاس؛ فرمان‌ها و UI کامپایل کامل Tauri نشده‌اند |
| بازیابی پس از قطع برنامه/بستن اجباری + عدم کپی مجدد فایل تأییدشده + حفظ فایل موقت مشکوک | TESTED | تست ۱۱+۱۲ با abort واقعی تسک و اتصال تازه SQLite |
| قطع مقصد و پر شدن فضای مقصد | TESTED (شبیه‌سازی خطا) | تزریق خطای نوشتن؛ قطع فیزیکی USB/پر شدن واقعی Volume آزمون نشد |
| شکست ثبت نهایی DB و Retry بدون کپی مجدد + حذف مبدأ فقط پس از تأیید | TESTED | finalizer آزمایشی با شکست؛ ثبت‌کننده واقعی `finalize_queue_job` در اپ اجرا نشد |
| هم‌زمانی بر اساس دیسک فیزیکی و ایزوله بودن خطا | TESTED (موتور با کلید دیسک صریح) | تشخیص دیسک فیزیکی واقعی ویندوز (PowerShell) آزمون نشد |
| حافظه محدود و غیرمسدودکننده بودن UI | TESTED (بافر ثابت، تسک async) / IMPLEMENTED (UI) | مصرف RAM و پاسخ‌گویی UI در اپ دسکتاپ اندازه‌گیری نشد |
| اتصال کامل UI به Backend و نمایش همه فیلدها/دکمه‌ها | IMPLEMENTED | فقط typecheck و build وب؛ مشاهده و کلیک واقعی در اپ انجام نشد |
| Fan-out یک فایل به چند فلش | بنچمارک/طراحی انجام شد؛ پیاده‌سازی TODO | نیازمند بنچمارک روی سخت‌افزار واقعی |
| بیلد نهایی/نصاب/نسخه | انجام نشد (طبق محدودیت) | نسخه `1.2.0` و نصاب قبلی دست‌نخورده |

### ادامه روی دستگاه بعدی (دستگاه ویندوز مالک)

1. روی ویندوز در ریشه `G:\ExoBox\exobox apps 2\orgnizerbox` دستورهای زیر را اجرا کنید تا کامپایل کامل crate اصلی و تست‌های قبلی + جدید تأیید شوند:
   - `export PATH="/d/tools/mingw64/bin:$HOME/.cargo/bin:$PATH"; RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu cargo test --target x86_64-pc-windows-gnu`
   - اگر خطای نوعی در `lib.rs`/`transfer_queue.rs`/`mover.rs` بود، ابتدا همان را رفع کنید (موتور مستقل تست‌شده است).
2. اپ را با `npm run build:web` و سپس آزمون دستی دسکتاپ اجرا کنید: یک فیلم را از صفحه «هاردها و انتقال» به صف بفرستید، Pause/Resume/Skip/Cancel/Retry را روی فایل واقعی ببینید و در میانه انتقال برنامه را از Task Manager ببندید و دوباره باز کنید؛ باید کار در صف بازیابی شود، فایل تأییدشده دوباره کپی نشود و `.part` مشکوک حذف نشود.
3. سپس با دو هارد/فلش واقعی، هم‌زمانی و Fan-out را بنچمارک کنید و نتیجه را در همین بخش ثبت کنید.
4. Commitهای این کار روی شاخه فعلی ساخته نشده‌اند (طبق دستور، Commit فقط در صورت درخواست کاربر). فایل‌های تغییرکرده در `git status` فهرست شده‌اند.

---

## مرحله ۱۰ — ممیزی Git، یکپارچه‌سازی شاخه‌ها و اصلاحات بازیابی/رزرو

**محیط:** این اجرا در همان محیط ابری لینوکس (`/workspace/chats/a69008788661ab089de41dc6`) است، نه رایانه ویندوزی `G:\ExoBox\exobox apps 2\orgnizerbox`. به همین دلیل تست‌های بومی ویندوز، دیتابیس عملیاتی، نصاب، GUI و هارد واقعی اجرا نشدند. هیچ فایل آرشیوی یا دیتابیس عملیاتی تغییر نکرد.

### الف) وضعیت Git و ادغام امن

- **مسیر Workspace:** `/workspace/chats/a69008788661ab089de41dc6` (کلون/محیط ابری متصل به GitHub؛ پروژه محلی ویندوز در دسترس این محیط نیست).
- **Commitهای پایه و شاخه‌ها:**
  - `9e490bf` — ExoBox v.1.0.0 (پایه مشترک).
  - `feature/storage-completion` روی GitHub: `687cb31` ← `98143db` ← `9f526c1` ← `459c0e2`. اکنون در مخزن محلی Fetch شد و شاخه محلی `feature/storage-completion` از روی آن ساخته شد.
  - `freebuff/a69008788661ab089de41dc6`: Commit `2820866` (صف انتقال، ساخته‌شده روی `9e490bf`) — Push قبلی روی همین شاخه انجام شده بود و دست‌نخورده باقی است.
  - `main`: همان `9e490bf`؛ Merge یا Push روی آن انجام نشد.
- **یکپارچه‌سازی:** Commit صف انتقال با `cherry-pick 2820866` روی `origin/feature/storage-completion` اعمال شد و Commit `c32fb15` ساخته شد. تنها تعارض متنی در `STORAGE-1.2.0.md` بود که با حفظ کامل گزارش‌های هر دو مسیر حل شد. هیچ Reset، Force Push، حذف شاخه یا حذف Commit انجام نشد.
- **نتیجه:** نسخه صحیح پروژه اکنون شامل هر دو مسیر است: قابلیت‌های حفاظت/هویت دیسک/بکاپ/FFprobe از `feature/storage-completion` + موتور صف انتقال. ادامه توسعه بدون از دست رفتن تغییرات قبلی ممکن است.

### ب) بررسی تداخل معماری و مسیرهای انتقال

| مسیر واقعی انتقال | وضعیت اتصال | توضیح |
|---|---|---|
| دکمه «انتقال به هارد» در `DrivesWorkspace.tsx` | متصل به موتور | `enqueue_transfer_job` + `start_transfer_queue`؛ پنل صف رویداد واقعی را نمایش می‌دهد |
| پنل صف (`TransferQueuePanel.tsx`) | متصل به موتور | Start/Pause/Resume/Skip/Cancel/Retry/Priority/Clear/Open Destination از فرمان‌های واقعی |
| `App.tsx::autoOrganizeRegisteredItem` | **هنوز مستقیم** | از `move_media_to_drive` (copy-only) استفاده می‌کند؛ باید به Job از نوع copy_only در موتور منتقل شود |
| `driveOrganizer.ts::executeBrowserDriveTransfer` (دسکتاپ) | **هنوز مستقیم** | در دسکتاپ `move_media_to_drive` را صدا می‌زند؛ مسیرهای `IncompleteOrganizer` و مرتب‌سازی را پوشش می‌دهد |
| `mover.rs::add_new_episodes` | **هنوز مستقیم** | منطق کپی مستقل خود دارد؛ باید نوع Job تخصصی با Manifest در موتور شود |
| `inbox.rs::transfer_inbox_items` | **هنوز مستقیم** | انتقال فایل با rename/copy مستقل؛ باید به موتور وصل شود |
| پوستر/تریلر/متادیتا (`trailers.rs`, `catalog.rs`, `write_sidecars`) | عمداً مستثنا | فایل‌های جانبی مدیریت‌شده و کوچک با بهینه‌سازی/دانلود؛ انتقال آرشیو ویدیویی نیستند |
| `mover.rs::move_media_to_drive` (قدیمی) | هنوز باقی است | به‌عنوان مسیر سازگاری مسیرهای بالا؛ نباید مسیر انتقال جدیدی به آن اضافه شود |

**جمع‌بندی:** فقط مسیر اصلی صفحه «هاردها و انتقال» از موتور واحد عبور می‌کند. مسیرهای خودکار/گروهی/قسمت جدید/Inbox هنوز به موتور وصل نشده‌اند؛ این موارد TODO صریح هستند و IMPLEMENTED گزارش نمی‌شوند.

### ج) اصلاحات انجام‌شده در این مرحله

| فایل | تغییر | وضعیت |
|---|---|---|
| `src-tauri/transfer_engine/src/lib.rs` | آزادسازی رزرو در همه مسیرهای شکست (شکست فایل، شکست ثبت نهایی، خطای اجرا، خطای حذف مبدأ)؛ `recover` رزرو کارهای پایانی را آزاد و رزرو کارهای فعال را دوباره فعال می‌کند؛ پیش از ادامه فایل موقت، پیشوند آن با مبدأ مقایسه می‌شود و در صورت تغییر مبدأ فایل موقت قدیمی حفظ و از فایل تازه شروع می‌شود؛ Cancel/Skip هنگام حذف مبدأ جلوی حذف بیشتر را می‌گیرد | TESTED (تست موتور) |
| `src-tauri/transfer_engine/tests/scenarios.rs` | رفع نامعینی تست ۰۹ (خطای یک‌باره تزریقی با سریال‌کردن دو کار)؛ افزودن تست ۱۵ (آزادسازی رزرو در شکست/لغو و پاک‌سازی در بازیابی) و تست ۱۶ (تغییر محتوای مبدأ هنگام توقف) | 21 پاس / 0 شکست |
| `src-tauri/src/commands/transfer_queue.rs` | قفل سریال برای بررسی فضا+ثبت کار (جلوگیری از رزرو دوباره هم‌زمان)؛ بررسی Volume GUID ثبت‌شده در برابر هارد فعلی پیش از صف؛ کلید دیسک فیزیکی از `disk_identity::probe_root`؛ فرمان `open_transfer_destination`؛ `revalidate_recovered_jobs` برای بررسی هویت هارد پس از بازیابی | IMPLEMENTED (کامپایل crate اصلی روی ویندوز انجام نشد) |
| `src-tauri/src/lib.rs` | ثبت فرمان `open_transfer_destination` و فراخوانی `revalidate_recovered_jobs` پس از بازیابی | IMPLEMENTED (فقط بررسی نحو) |
| `src/lib/desktop/api.ts`, `src/components/TransferQueuePanel.tsx` | افزودن `openTransferDestination` و دکمه واقعی Open Destination | IMPLEMENTED (typecheck و build وب پاس؛ مشاهده UI انجام نشد) |

### د) تست‌های اجراشده در این محیط

- `cd src-tauri/transfer_engine && cargo test --offline -- --nocapture --test-threads=1` → **3 unit + 18 scenario = 21 passed, 0 failed** (حدود 23 ثانیه). شامل همه ۱۴ سناریوی خواسته‌شده، آزادسازی رزرو، و جلوگیری از دوختن پیشوند قدیمی پس از تغییر مبدأ.
- `npx tsc --noEmit` → بدون خطا در `src/` (فقط خطاهای ازپیش‌موجود `extension/VectorTrace-main`).
- `npm run build:web` → موفق (`✓ built in 1.49s`).
- بررسی نحو فایل‌های تغییرکرده crate اصلی با `rustfmt --emit stdout` → بدون خطای نحو.

### ه) تست‌های انجام‌نشده و دلایل

- **ویندوز/کامپیوتر مالک:** `cargo check`, `cargo test --target x86_64-pc-windows-msvc` (و در این پروژه `--target x86_64-pc-windows-gnu` طبق گزارش‌های قبلی)، اجرای GUI، تست واقعی دو هارد/فلش، قطع اتصال فیزیکی، تغییر حرف E→J، تعویض هارد، پر شدن واقعی Volume، بستن اجباری برنامه با Task Manager. این محیط ویندوز و هارد واقعی ندارد.
- **کامپایل کامل crate اصلی Tauri:** به‌دلیل نبود GTK/WebKit و toolchain ویندوز در VM انجام نشد؛ ممکن است خطای نوعی فقط روی ویندوز دیده شود.
- **دیتابیس عملیاتی و آرشیو:** بدون دست‌زدن؛ Backup/Restore واقعی روی دیتابیس مالک اجرا نشد.
- **تست‌های Regression مسیرهای یکپارچه‌نشده:** برای `autoOrganizeRegisteredItem`، `add_new_episodes`، `Inbox` و `driveOrganizer` تست جدیدی اجرا نشد.

### و) مشکلات باقی‌مانده (TODO / BLOCKED)

1. **اتصال کامل مسیرها به موتور واحد:** انتقال خودکار ثبت اثر (`App.tsx`)، مرتب‌سازی/انتقال گروهی (`driveOrganizer`/`IncompleteOrganizer`)، «افزودن قسمت جدید» (`mover.rs::add_new_episodes`) و انتقال Inbox هنوز از موتور واحد استفاده نمی‌کنند.
2. **رزرو واقعی در بازیابی:** رزرو کارهای بازیابی‌شده در سطح موتور آزاد/فعال می‌شود، اما اعتبارسنجی کامل «فضای آزاد واقعی + حاشیه امن + هویت هارد» برای هر Job بازیابی‌شده در شروع برنامه فقط برای هویت هارد پیاده شد؛ بازمحاسبه ظرفیت TODO است.
3. **Fan-out چندمقصدی:** طراحی و بنچمارک مقدماتی آماده است؛ پیاده‌سازی نیازمند بنچمارک روی هاردهای واقعی است.
4. **تست و کامپایل ویندوز، GUI و سخت‌افزار:** BLOCKED در این محیط؛ باید روی کامپیوتر مالک انجام شود.
5. **مستندات معماری/جدول‌ها/IPC:** این بخش در `STORAGE-1.2.0.md` ثبت شد؛ به‌روزرسانی `TAURI_RUST_BACKEND.md` و `DESKTOP.md` برای فرمان‌های جدید انجام نشد.

### ز) وضعیت نهایی قابلیت‌ها

| قابلیت | وضعیت |
|---|---|
| موتور صف پایدار SQLite، اولویت، Pause/Resume/Skip/Cancel/Retry، بازیابی، SHA-256، هم‌زمانی دیسک فیزیکی | TESTED (تست موتور) |
| رزرو در شکست/لغو و پاک‌سازی رزرو پایانی در بازیابی | TESTED (تست موتور) |
| جلوگیری از ادامه با مبدأ تغییرکرده | TESTED (تست موتور) |
| اتصال به Tauri، هویت دیسک، قفل رزرو هم‌زمان، Open Destination | IMPLEMENTED (کامپایل crate اصلی انجام نشد) |
| پنل صف و دکمه‌های واقعی | IMPLEMENTED (build وب پاس؛ GUI مشاهده نشد) |
| یکپارچه‌سازی کامل همه مسیرهای انتقال | NOT IMPLEMENTED (بخش «ب» و «و») |
| تست واقعی ویندوز/هارد/GUI | BLOCKED (محیط) |

### ح) دستورهای ویندوز برای ادامه

```powershell
cd "G:\ExoBox\exobox apps 2\orgnizerbox"
git status
git branch -a
# پس از دریافت شاخه/Commit:
npx tsc --noEmit
npm run build:web
cd src-tauri
cargo check
cargo test
cargo test --target x86_64-pc-windows-msvc
# سپس: اجرای اپ، تست دستی صف، Pause/Resume، بستن اجباری، بازیابی، و تست با دو هارد واقعی
```

**نتیجه حفاظت داده‌ها:** در این محیط به دیتابیس عملیاتی، آرشیو، نصاب یا فایل‌های اصلی دست زده نشد. تغییرات فقط در کد منبع و گزارش روی شاخه `feature/storage-completion` (Commitهای محلی) است.

---

## مرحله ۱۱ — یکپارچه‌سازی مسیرهای باقی‌مانده و بازاعتبارسنجی ظرفیت (۲۰۲۶-۱۲-۲۲)

### الف) یکپارچه‌سازی انجام‌شده

| مسیر پیشین | وضعیت جدید | تغییر | تست |
|---|---|---|---|
| `App.tsx::autoOrganizeRegisteredItem` | متصل به موتور (Job از نوع `copy_only`) | `enqueueTransferJob({ deleteSource: false })` + `startTransferQueue`؛ انتظار برای رویداد واقعی `transfer-queue` (یا خواندن `listTransferJobs` برای رفع race)؛ وضعیت `moved` فقط پس از `state='completed'` واقعی در state محلی ثبت می‌شود. اگر کار ناموفق/لغو شود یا ثبت در صف خطا بدهد، اثر دست‌نخورده می‌ماند. مبدأ هرگز حذف نمی‌شود. | `tsc --noEmit` پاس؛ تست UI/BACKEND واقعی انجام نشد |
| `IncompleteOrganizer.tsx` دکمه «انتقال به هارد» | متصل به موتور (Job از نوع `move`) | در دسکتاپ `enqueueTransferJob({ deleteSource: true })` + `startTransferQueue` و پیام صف؛ الگوی یکسان با `DrivesWorkspace`؛ وضعیت `moved` را فقط ثبت نهایی Backend (`finalize_queue_job`) تغییر می‌دهد. مسیر وب (File System Access) دست‌نخورده مانده. | `tsc --noEmit` پاس؛ تست UI انجام نشد |
| `transfer_queue.rs::revalidate_recovered_jobs` | بازاعتبارسنجی ظرفیت اضافه شد | پس از بازیابی، برای هر کار `queued/paused`: فضای آزاد واقعی Volume منهای رزروهای دیگر همان Volume، در برابر مجموع `size_bytes` فایل‌های باقی‌مانده به‌علاوه `safety_margin_bytes(total_bytes)`. اگر کم باشد کار `failed` می‌شود، پیام ثبت می‌شود و رزرو آزاد می‌شود. | فقط بررسی نحو (`rustfmt`)؛ کامپایل crate اصلی و تست ویندوز انجام نشد |
| `TAURI_RUST_BACKEND.md`, `DESKTOP.md` | به‌روزرسانی شد | جدول فرمان‌های صف (از جمله `enqueue_transfer_job`, `open_transfer_destination`)، توضیح مسیر سازگاری قدیمی و مسیرهای متصل/غیرمتصل | مشاهده دستی |

### ب) وضعیت مسیرهای انتقال پس از این مرحله

| مسیر | وضعیت |
|---|---|
| دکمه «انتقال به هارد» در `DrivesWorkspace` | متصل به موتور (از مرحله ۱۰) |
| دکمه «انتقال به هارد» در `IncompleteOrganizer` | متصل به موتور (این مرحله) |
| ثبت خودکار اثر در `App.tsx` (کپی فقط) | متصل به موتور (این مرحله) |
| پنل «صف واقعی انتقال» | متصل به موتور |
| `driveOrganizer.ts::executeBrowserDriveTransfer` (دسکتاپ) | فقط مسیر سازگاری/وب؛ در دسکتاپ فراخوان اصلی (`IncompleteOrganizer`) دیگر به آن نمی‌رسد؛ `DrivesWorkspace` هم پیش از آن صف را صدا می‌زند. `moveMediaToDriveNative` هنوز استفاده می‌شود اما مسیر جدیدی به آن اضافه نشد. |
| `mover.rs::add_new_episodes` | **هنوز مستقیم — NOT IMPLEMENTED**؛ منطق کپی مستقل (به‌هم‌ریزی نام فایل و فصل موجود) نیازمند نوع Job تخصصی با Manifest در موتور است |
| `inbox.rs::transfer_inbox_items` | **هنوز مستقیم — NOT IMPLEMENTED**؛ انتقال rename/copy مستقل و مدل داده متفاوت (بدون `media_items` از پیش موجود) |
| پوستر/تریلر/متادیتا | عمداً مستثنا |

### ج) تست‌ها

- `npx tsc --noEmit` → بدون خطا در `src/` (خطاهای `server.ts`/`trigger` مربوط به وابستگی نصب‌نشده `@trigger.dev/sdk` و ازپیش‌موجود است، نه این تغییر).
- `npm run build:web` → موفق (`✓ built in 1.54s`).
- `src-tauri/src/commands/transfer_queue.rs` → بررسی نحو با `rustfmt --emit stdout` بدون خطا.
- تست موتور (`cargo test --offline -- --nocapture --test-threads=1`) در این مرحله دوباره اجرا نشد چون کد موتور تغییر نکرد؛ نتیجه مرحله ۱۰ (21 پاس / 0 شکست) به قوت خود باقی است.
- **انجام نشد:** کامپایل crate اصلی Tauri، `cargo test` ویندوزی، GUI و تست سخت‌افزاری دو هارد/فلش واقعی.

### د) TODO باقی‌مانده

1. **انتقال `add_new_episodes` به موتور:** نیازمند نوع Job «افزودن قسمت» با Manifest فایل‌های تازه/تعارض‌ها و ثبت نهایی افزایشی؛ تست Regression موجود (`add_new_episodes_transfers_only_new_episode_and_never_touches_old`) باید بدون تضعیف پاس بماند.
2. **انتقال `inbox.rs` به موتور:** نیازمند تعریف Job بدون `media_item` قبلی یا ساخت اثر پیش از صف.
3. **حذف تدریجی مسیر قدیمی `move_media_to_drive`/`moveMediaToDriveNative`** پس از اطمینان از تست ویندوز.
4. **تست و کامپایل ویندوز، GUI و سخت‌افزار واقعی:** BLOCKED در این محیط.
5. **Fan-out چندمقصدی:** فقط طراحی/بنچمارک مقدماتی؛ نیازمند بنچمارک واقعی.

### ه) وضعیت نهایی قابلیت‌ها

| قابلیت | وضعیت |
|---|---|
| موتور صف پایدار SQLite، بازیابی، کنترل‌ها، رزرو، هویت هارد | TESTED (تست موتور) |
| بازاعتبارسنجی ظرفیت کارهای بازیابی‌شده | IMPLEMENTED (فقط بررسی نحو) |
| اتصال چهار مسیر رابط کاربری (DrivesWorkspace، IncompleteOrganizer، App auto copy-only، پنل صف) | IMPLEMENTED (typecheck/build وب پاس؛ GUI مشاهده نشد) |
| `add_new_episodes` و `Inbox` در موتور واحد | NOT IMPLEMENTED |
| تست واقعی ویندوز/هارد/GUI | BLOCKED (محیط) |

---

## مرحله ۱۲ — تکمیل موتور واحد انتقال (افزودن قسمت جدید و Inbox) — ۲۰۲۶-۱۲-۲۲

### الف) معماری جدید
- **موتور واحد:** در `transfer_engine` نوع کار تخصصی اضافه نشد؛ همان `TransferEngine` با دوستون افزایشی در `transfer_jobs` کار می‌کند: `kind` (`media` پیش‌فرض، `add_episodes`، `inbox`) و `payload` (JSON ثبت نهایی). ستون‌ها با `CREATE TABLE IF NOT EXISTS` + `ALTER TABLE` تکرارپذیر در `schema::ensure` اضافه می‌شوند.
- **Manifest صریح:** تابع جدید `enqueue_manifest(EnqueueManifestRequest { entries: Vec<ManifestEntry{source_path, relative_path}> })` همان جدول‌ها، همان رزرو (`storage_reservations`)، همان کپی تأییدشده با فایل موقت + `sync_all` + اندازه + SHA-256، همان کنترل‌های Pause/Resume/Cancel/Skip/Retry و همان بازیابی را استفاده می‌کند. مسیر نسبی مقصد اعتبارسنجی می‌شود (بدون `..`، مسیر مطلق یا نام تکراری).
- **بدون بازنویسی:** موتور اگر فایل مقصد همنام با محتوای یکسان باشد آن را «تأییدشده» می‌پذیرد و نمی‌نویسد؛ اگر محتوای متفاوت باشد کار را ناموفق می‌کند و مقصد را بازنویسی نمی‌کند. حذف مبدأ فقط در حالت `move` و پس از تأیید هش + ثبت نهایی موفق انجام می‌شود.
- **ثبت نهایی نوع‌محور:** `FinalizeContext` اکنون `kind` و `payload` دارد. `mover.rs::finalize_queue_job` برای `add_episodes` فقط قسمت‌های تازه را افزایشی در جدول فصل‌ها ثبت می‌کند، برای `inbox` فایل‌های جانبی و مسیرها را ثبت و در `payload` ذخیره می‌کند، و برای `media` همان منطق قبلی را دارد.
- **رزرو اتمیک:** `transfer_queue::enqueue_manifest_job` زیر همان قفل `ENQUEUE_LOCK` هویت هارد (Volume GUID)، کار فعال تکراری، فضای واقعی قابل تخصیص و حاشیه امن را بررسی و سپس کار را ثبت می‌کند. `ensure_retry_capacity` پیش از Retry/Retry Failed فضای واقعی را دوباره بررسی می‌کند؛ `revalidate_recovered_jobs` هم برای هویت هارد و هم برای ظرفیت پس از بازیابی بررسی می‌کند.

### ب) فایل‌های تغییرکرده
| فایل | تغییر | وضعیت |
|---|---|---|
| `src-tauri/transfer_engine/src/schema.rs` | ستون‌های `kind`/`payload` + مهاجرت افزایشی `ensure_column` | TESTED (تست موتور) |
| `src-tauri/transfer_engine/src/lib.rs` | `ManifestEntry`, `EnqueueManifestRequest`, `enqueue_manifest`, `wait_terminal`, `kind`/`payload` در `JobView`/`JobRow`/`FinalizeContext` | TESTED (تست موتور) |
| `src-tauri/transfer_engine/tests/scenarios.rs` | ۵ تست جدید (۱۷ تا ۲۱) | 26 پاس / 0 شکست |
| `src-tauri/src/commands/transfer_queue.rs` | `enqueue_manifest_job`، `ensure_retry_capacity`، اتصال Retry به بررسی ظرفیت | IMPLEMENTED (فقط بررسی نحو `rustfmt`؛ crate اصلی کامپایل نشد) |
| `src-tauri/src/commands/mover.rs` | `register_added_episodes`، `finalize_add_episodes`، `finalize_inbox`، مسیر `add_new_episodes_inner` از `enqueue_manifest_job` + `run_job_now` عبور می‌کند | IMPLEMENTED (فقط بررسی نحو) |
| `src-tauri/src/commands/inbox.rs` | `transfer_one` از `enqueue_manifest_job` + `start_queue` + `wait_terminal` عبور می‌کند؛ توابع کپی مستقل قدیمی (`copy_verified`, `sha256_of`, `remove_empty_source_dirs`) حذف شدند | IMPLEMENTED (فقط بررسی نحو) |
| `DESKTOP.md`, `TAURI_RUST_BACKEND.md`, `STORAGE-1.2.0.md` | مستندسازی معماری و جدول فرمان‌ها | به‌روزرسانی شد |

### ج) وضعیت همه مسیرهای انتقال
| مسیر | وضعیت |
|---|---|
| `DrivesWorkspace` «انتقال به هارد» | Connected to Transfer Engine |
| `IncompleteOrganizer` «انتقال به هارد» (دسکتاپ) | Connected to Transfer Engine |
| `App.tsx::autoOrganizeRegisteredItem` (کپی فقط) | Connected to Transfer Engine |
| پنل «صف واقعی انتقال» | Connected to Transfer Engine |
| `mover.rs::add_new_episodes` / `add_new_episodes_inner` | Connected to Transfer Engine (Manifest `add_episodes`) — فقط هسته موتور تست شد؛ crate اصلی کامپایل نشد |
| `inbox.rs::transfer_inbox_items` / `transfer_one` | Connected to Transfer Engine (Manifest `inbox`) — فقط هسته موتور تست شد؛ crate اصلی کامپایل نشد |
| `mover.rs::move_media_to_drive` / `moveMediaToDriveNative` | **Blocked** (مسیر سازگاری قدیمی؛ هیچ فراخوان UI دسکتاپی ندارد، تا اثبات جایگزینی روی ویندوز حذف نمی‌شود) |
| پوستر/تریلر/متادیتا (`trailers.rs`, `catalog.rs`, `write_sidecars`) | Non-transfer operation (فایل جانبی/دانلود، نه انتقال آرشیو) |
| بکاپ/بازیابی دیتابیس (`db/backup.rs`)، تنظیمات (`settings.rs`)، پل افزونه، کپی‌های پایگاه‌داده کاتالوگ (`catalog.rs`) | Non-transfer operation |
| Fan-out چندمقصدی | Not Implemented / Blocked (نیازمند بنچمارک سخت‌افزار واقعی) |

### د) تست‌های الزامی و نتیجه
- اجرا: `cd src-tauri/transfer_engine && cargo test --offline -- --nocapture --test-threads=1` → **3 unit + 23 scenario = 26 passed, 0 failed**.
- نقشه تست‌های خواسته‌شده:
  - افزودن یک قسمت جدید + افزودن فصل کامل → `test17` (PASS؛ قسمت قدیمی و فایل نامرتبط با همان هش/mtime ماندند).
  - وجود فایل تکراری معتبر → `test19` قسمت اول (PASS؛ `files_copied=0`, `files_reused_verified=1`).
  - تعارض فایل همنام متفاوت → `test19` قسمت دوم (PASS؛ کار `failed`، مقصد بازنویسی نشد، مبدأ حفظ شد، رزرو آزاد شد).
  - قطع هارد هنگام انتقال → `test09` / `test10` (FAIL امن فایل و ادامه پس از بازگشت؛ PASS).
  - Retry → `test08`, `test20` (PASS؛ Retry بعد از شکست ثبت نهایی بدون کپی مجدد).
  - Cancel → `test07`, `test15` (PASS؛ مبدأ سالم، رزرو آزاد، فایل موقت پاک).
  - Crash Recovery → `test11_12`, `test21` (PASS؛ کار Manifest پس از قطع ادامه یافت و مقصد تأیید شد).
  - انتقال چند فایل Inbox → `test18` (PASS؛ سه فایل تو در تو).
  - Copy Only → `test18`, `test21` (PASS؛ مبدأ دست‌نخورده).
  - Move → `test17`, `test20` (PASS؛ حذف مبدأ فقط بعد از تأیید و ثبت نهایی).
  - جلوگیری از حذف زودهنگام مبدأ → `test20` و `final_db_failure_then_retry_move` (PASS).
  - حفظ روابط آرشیو (ثبت افزایشی فصل‌ها/فایل‌های جانبی در SQLite) → **در سطح موتور تست شد (finalizer با `kind`/`relative_files`)؛ تست واقعی `finalize_add_episodes`/`finalize_inbox` با SQLite در crate اصلی اجرا نشد** چون crate اصلی در این محیط کامپایل نمی‌شود.
- `rustfmt --emit stdout` برای فایل‌های تغییرکرده crate اصلی (`transfer_queue.rs`, `mover.rs`, `inbox.rs`) بدون خطای نحو.
- تست‌های قبلی `add_new_episodes_inner` در `mover.rs`/`storage_transfer_tests.rs` بازنویسی نشدند و باید روی ویندوز با کد جدید اجرا شوند.

### ه) تست‌نشده و دلایل (VERIFIED نیستند)
- **کامپایل و تست crate اصلی Tauri (`cargo check`, `cargo test --target x86_64-pc-windows-msvc`):** BLOCKED؛ این محیط لینوکسی GTK/WebKit و toolchain ویندوز ندارد. در نتیجه ممکن است خطای نوعی در `enqueue_manifest_job`/`finalize_inbox`/`add_new_episodes_inner` فقط روی ویندوز دیده شود. این موارد VERIFIED نیستند.
- **تست واقعی `finalize_add_episodes` و `finalize_inbox` با پایگاه‌داده و `write_sidecars`:** انجام نشد.
- **GUI و تست دو هارد/فلش واقعی، قطع فیزیکی USB، پر شدن واقعی Volume، بستن اجباری با Task Manager:** BLOCKED.
- **UI:** تغییری در UI داده نشد و صفحه‌ای مشاهده نشد.
