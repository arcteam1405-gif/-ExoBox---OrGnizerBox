# EXOBOX — گزارش سطل بازیافت و اصلاح Organizer

تاریخ: ۲۰۲۶-۱۲-۲۴ · شاخه: `feature/storage-completion` · مبنا: `7793b7c` · کامیت‌ها: `1cee2aa` (Organizer)، `d5d63d0` (Trash)

برچسب‌ها: **VERIFIED** = اجرا و مشاهده شد؛ **IMPLEMENTED, NOT VERIFIED** = کد نوشته شد ولی در محیط ویندوز اجرا نشد؛ **PARTIALLY IMPLEMENTED**؛ **BLOCKED**؛ **NOT IMPLEMENTED**.

## ۱. ممیزی GitHub و وضعیت مخزن

- شاخه کاری: `feature/storage-completion`؛ `main` دست‌نخورده (`9e490bf`).
- `git fetch origin` انجام شد؛ HEAD محلی با `origin/feature/storage-completion` برابر بود (`7793b7c`).
- آخرین اجرای GitHub Actions موجود: run #17 («Windows Development Release») روی `7793b7c` با نتیجه **success**؛ برای کامیت‌های جدید `1cee2aa` و `d5d63d0` هنوز اجرایی ثبت نشده است.
- working tree ابتدا تمیز بود؛ هیچ فایل یا قابلیت موجودی حذف نشد. `AGENTS.md` به مخزن خصوصی `.vibe-changes/` اشاره دارد که در این محیط در دسترس نیست؛ گزارش در ریشه پروژه مطابق گزارش‌های قبلی (`EXOBOX-*.md`) ثبت شد.

## ۲. یافته‌های Organizer

| مورد | وضعیت | توضیح |
|---|---|---|
| Batch parent-folder context | VERIFIED (در کد فعلی) | `OrganizerBatchFile` در کد موجود `root`/`relative_path` داشت و `identify_batch_with_pool` آن را منتقل می‌کرد؛ تست‌های رگرسیون جدید افزوده شد. |
| `strip_extension` روی نام پوشه | VERIFIED (تست مستقل) | `Dark.S01` و `Movie.2024` به‌عنوان پسوند ۲–۴ کاراکتری بریده می‌شدند؛ اکنون فقط پسوند حروفی (`mkv`, `mp4`, ...) حذف می‌شود. |
| فصل داخل نام پوشه سریال | IMPLEMENTED, NOT VERIFIED | `Dark.S01` یا `Dark Season 1` اکنون در `build_folder_context` هم عنوان و هم فصل را می‌دهد (فقط وقتی نام پوشه نشانه قسمت ندارد). |
| Episode ریشه‌ای `Dark/S01E01.mkv` و پوشه فارسی | IMPLEMENTED, NOT VERIFIED | تست‌های batch برای `Dark/S01E01.mkv`، `حشاشین/s1/01.mkv`، `Dark.S01/01.mkv` و ورودی قدیمی بدون `relativePath` اضافه شد. |

## ۳. سطل بازیافت داخلی

- **پایگاه‌داده (D/E):** نسخه اسکیما از ۳ به ۴ رفت؛ فقط جدول افزایشی `trash_items` و ایندکس‌ها با `CREATE TABLE/INDEX IF NOT EXISTS` ساخته می‌شود. جدول/ستون موجودی تغییر یا حذف نمی‌شود. `db::init` پیش از مهاجرت، بکاپ `app_data_dir/backups` را می‌گیرد (تست مهاجرت در `trash.rs` هست ولی به‌دلیل بلاک بودن کامپایل کرین اصلی اجرا نشد).
- **بک‌اند (E):** `src-tauri/src/commands/trash.rs`
  - انتقال به `app_data_dir/trash/items/<uuid>/<filename>`؛ همان والیوم `rename`، بین والیوم‌ها کپی موقت + sync + بررسی اندازه/SHA-256 + rename + حذف مبدأ با rollback.
  - رکورد فقط پس از موفقیت فیزیکی جابه‌جایی درج می‌شود؛ در شکست درج، فایل به مسیر اصلی برمی‌گردد.
  - ثبت: مسیر اصلی، Volume/درایو اصلی، حجم، SHA-256، زمان، دلیل، Job/Media/Operation و وضعیت بازیابی.
  - بازیابی: بررسی SHA/اندازه، وجود و هویت درایو اصلی (fail-closed)، تعارض و عدم بازنویسی، حفظ مورد در هر خطا.
  - حذف دائمی: فقط با `confirm=true`؛ حذف فردی و گروهی با تأیید جداگانه؛ رکورد با `state='purged'` برای تاریخچه می‌ماند. هیچ پاک‌سازی یا انقضای خودکار وجود ندارد.
- **یکپارچگی با TransferEngine (G):**
  - `TransferEngine` یک callback سطل بازیافت گرفت؛ در Move فقط پس از تأیید مقصد/هش و موفقیت Finalizer صدا زده می‌شود. در Copy Only مبدأ دست‌نخورده می‌ماند. در نبود handler (تست‌های قدیمی) رفتار قبلی حفظ شد.
  - `lib.rs` handler اصلی و handler موتور محلی «افزودن قسمت جدید» را ثبت می‌کند.
  - `mover.rs` مسیر قدیمی Move: در برنامه واقعی (`state` موجود) پاک‌سازی مبدأ تا پس از commit پایگاه‌داده به تعویق می‌افتد و سپس فایل‌ها با همان `trash_transfer_source` به سطل می‌روند؛ Copy Only هرگز سطل را صدا نمی‌زند. در تست‌هایی که `state=None` است رفتار قبلی حفظ شده است.
- **رابط کاربری (F):** `src/components/TrashWorkspace.tsx` با فیلترها، آمار، جدول (نام، مسیر اصلی، هارد/Volume، حجم، تاریخ حذف، عملیات/Job، وضعیت)، جزئیات کامل، بازیابی، حذف دائمی فردی و گروهی با چک‌باکس تأیید. آیتم‌های «قابل بازیابی» از «بازیابی‌شده» و «حذف دائمی‌شده» و «گمشده» جدا هستند. ورودی «سطل بازیافت» در نوار کناری اضافه شد.

## ۴. فایل‌های تغییرکرده

| فایل | تغییر |
|---|---|
| `src-tauri/src/commands/trash.rs` (جدید) | بک‌اند، فرمان‌های Tauri، ۸ تست واحد |
| `src-tauri/src/commands/organizer.rs` | استخراج فصل از پوشه عنوان‌دار + تست batch |
| `src-tauri/src/commands/organizer/normalize.rs` | اصلاح `strip_extension` + تست |
| `src-tauri/src/commands/mover.rs` | تعویق پاک‌سازی Move تا سطل، handler محلی add-episodes، تست defer |
| `src-tauri/src/lib.rs` | ثبت handler سطل و ۴ فرمان `trash_*` |
| `src-tauri/src/commands/mod.rs` | افزودن `pub mod trash` |
| `src-tauri/src/db/mod.rs` | `SCHEMA_VERSION = 4` و `trash::ensure_schema` |
| `src-tauri/transfer_engine/src/lib.rs` | `TrashContext`/`TrashResult`/`set_trash_handler` و مرحله پاک‌سازی Move |
| `src-tauri/transfer_engine/tests/scenarios.rs` | تست‌های ۲۲ (موفق) و ۲۳ (شکست handler و حفظ مبدأ) |
| `src/components/TrashWorkspace.tsx` (جدید) | صفحه سطل بازیافت |
| `src/App.tsx`، `AppSidebar.tsx`، `navigation.ts`، `src/types/media.ts` | مسیر و ناوبری Trash |
| `src/lib/desktop/api.ts`، `types.ts` | نوع‌ها و wrapperهای `trash_list_items`/`trash_restore_item`/`trash_purge_item`/`trash_purge_items` |

## ۵. نتایج تست و بیلد

| بررسی | نتیجه | جزئیات |
|---|---|---|
| `cd src-tauri/transfer_engine && cargo test` | **VERIFIED** | ۳ تست واحد + ۲۵ سناریو (از جمله test22 و test23 جدید) همگی passed؛ exit 0. |
| تست‌های `normalize.rs` (اجرای مستقل با rustc) | **VERIFIED** | ۹ تست passed از جمله تست جدید نام پوشه‌های `Dark.S01`/`Movie.2024`؛ exit 0. |
| `npx tsc --noEmit` | **VERIFIED** | exit 0. |
| `npm run build:web` | **VERIFIED** | Vite build موفق؛ exit 0. |
| Parse Rust با `rustfmt --emit stdout` روی فایل‌های تغییرکرده | **VERIFIED** | خطای سینتکس نداشت؛ type-check نیست. |
| `cargo check --manifest-path src-tauri/Cargo.toml` | **BLOCKED** | در VM لینوکس `glib-2.0`/GTK/WebKit نصب نیست؛ `sudo` و مخزن apt در دسترس نیستند. در نتیجه تست‌های `trash.rs`، Organizer و mover کرین اصلی **اجرا نشدند**. |
| بیلد ویندوز/نصاب | **BLOCKED / NOT VERIFIED** | محیط لینوکس است و زنجیره ویندوزی/WebView2 وجود ندارد؛ هیچ بیلد ویندوزی در این نشست ساخته نشد. |
| GitHub Actions برای کامیت‌های جدید | **NOT VERIFIED** | آخرین run موفق مربوط به `7793b7c` است؛ پس از push باید نتیجه بررسی شود. |

## ۶. محدودیت‌ها و ریسک‌ها

- کد Rust کرین اصلی (به‌ویژه `trash.rs` و تغییرات `mover.rs`) فقط parse شده و type-check/تست نشده است؛ اولین کار روی ویندوز اجرای `cargo test` و رفع خطاهای احتمالی کامپایل است.
- بررسی هویت درایو در Restore به `data_manager::volume_root_of` و `disk_identity::probe_root` وابسته است؛ اگر شناسه پایدار قابل تأیید نباشد بازیابی fail-closed می‌شود. روی هارد قابل حمل با تغییر حرف باید دستی بررسی شود.
- Trash در `app_data_dir` است؛ اگر فضای دیسک برنامه کافی نباشد انتقال به سطل شکست می‌خورد و مبدأ دست‌نخورده می‌ماند (مطابق قاعده داده).
- جست‌وجوی `remove_file` در کد نشان داد حذف‌های مستقیم باقی‌مانده مربوط به فایل موقت، کپچا/کش کاتالوگ و fallback مسیر قدیمی در تست‌ها (`state=None`) است؛ مسیرهای واقعی انتقال Move به Trash هدایت شده‌اند.
- رابط کاربری Trash فقط type-check/build شده و روی ویندوز به‌صورت بصری بازبینی نشده است.

## ۷. گام بعدی پیشنهادی

روی ویندوز ۱۱: `cargo test --manifest-path src-tauri/Cargo.toml` (ابتدا تست‌های `trash`, `organizer`, `mover`)، سپس `npm run build`/اسکریپت انتشار موجود برای ساخت نصاب NSIS، بازبینی بصری صفحه «سطل بازیافت» و بررسی نتیجه GitHub Actions پس از push.
