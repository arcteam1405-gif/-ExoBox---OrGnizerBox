# EXOBOX — گزارش سطل بازیافت و اصلاح Organizer

تاریخ: ۲۰۲۶-۱۲-۲۴ · شاخه: `feature/storage-completion` · مبنا: `7793b7c`

کامیت‌های این تغییر: `1cee2aa` (Organizer)، `d5d63d0` (Trash)، `a2eee06` (گزارش اولیه)، `ccbc563` (CI)، `b005c03` (رفع mp4)، `8fe2a1f` (رفع race تست Trash). کامیت نهایی مستندات بعد از این گزارش ثبت می‌شود.

برچسب‌ها: **VERIFIED** = اجرا و مشاهده شد؛ **IMPLEMENTED, NOT VERIFIED** = کد نوشته شد ولی رفتار کامل آن در ویندوز/UI تأیید نشد؛ **PARTIALLY IMPLEMENTED**؛ **BLOCKED**؛ **NOT IMPLEMENTED**.

## ۱. ممیزی GitHub و وضعیت مخزن

- شاخه کاری: `feature/storage-completion`؛ `main` دست‌نخورده (`9e490bf`).
- `git fetch origin` در ابتدا انجام شد؛ HEAD محلی با `origin/feature/storage-completion` برابر بود (`7793b7c`).
- **GitHub Actions:** اجرای run #21 روی کامیت `8fe2a1f` با نتیجه **success** کامل شد: TypeScript check، Web production build، TransferEngine tests، Main Tauri Rust check، Core Rust tests (organizer, scanner, video_role, trash, mover)، Build Windows NSIS installer، Build Windows MSI installer، Collect/Upload artifacts. خروجی release `windows-latest`:
  - `EXOBOX-Setup-windows-x64.exe` — 9,916,514 بایت — SHA-256 `f0131218851050012d901033868779493886728b974bb775a27e7f091ac016ed`
  - `EXOBOX-Setup-windows-x64.msi` — 11,386,880 بایت — SHA-256 `1b5c5208f50656c403806f97b0a72e457b6957337f580282a0ef1882674ee55d`
- working tree ابتدا تمیز بود؛ هیچ فایل یا قابلیت موجودی حذف نشد. `AGENTS.md` به مخزن خصوصی `.vibe-changes/` اشاره دارد که در این محیط در دسترس نیست؛ گزارش در ریشه پروژه مطابق گزارش‌های قبلی (`EXOBOX-*.md`) ثبت شد.

## ۲. یافته‌ها و اصلاحات Organizer

| مورد | وضعیت | توضیح |
|---|---|---|
| Batch parent-folder context | VERIFIED | در کد فعلی `OrganizerBatchFile` دارای `root`/`relative_path` بود؛ تست‌های رگرسیون جدید batch افزوده و در CI ویندوز (run #21) پاس شدند. |
| `strip_extension` روی نام پوشه | VERIFIED | `Dark.S01` و `Movie.2024` به‌عنوان پسوند ۲–۴ کاراکتری بریده می‌شدند؛ اکنون فقط پسوند حروفی یا ظرف‌های شناخته‌شده (`mp4`, `m4v`, `m2ts`, `3gp`, `3g2`, `m4a`, `mp3`) حذف می‌شوند. |
| رگرسیون `01.mp4` | VERIFIED | قاعده اولیه فقط حروفی، `mp4` را پسوند نمی‌شناخت و عنوان «01 mp4» می‌ساخت؛ CI run #19 این را گرفت و در `b005c03` رفع شد. |
| فصل داخل نام پوشه سریال | VERIFIED (تست واحد) | `Dark.S01` / `Dark Season 1` در `build_folder_context` هم عنوان و هم فصل را می‌دهد (فقط اگر پوشه نشانه قسمت نداشته باشد). |
| Episode ریشه‌ای `Dark/S01E01.mkv` و پوشه فارسی | VERIFIED (تست واحد) | تست batch برای `Dark/S01E01.mkv`، `حشاشین/s1/01.mkv`، `Dark.S01/01.mkv` و ورودی قدیمی بدون `relativePath` در CI ویندوز پاس شد. |

## ۳. سطل بازیافت داخلی

- **پایگاه‌داده (D/E):** نسخه اسکیما از ۳ به ۴ رفت؛ فقط جدول افزایشی `trash_items` و ایندکس‌ها با `CREATE TABLE/INDEX IF NOT EXISTS` ساخته می‌شود. جدول/ستون موجودی تغییر یا حذف نمی‌شود. `db::init` پیش از مهاجرت، بکاپ `app_data_dir/backups` را می‌گیرد (تست `existing_database_gets_additive_trash_table_with_backup` در CI ویندوز پاس شد).
- **بک‌اند (E):** `src-tauri/src/commands/trash.rs`
  - انتقال به `app_data_dir/trash/items/<uuid>/<filename>`؛ همان والیوم `rename`، بین والیوم‌ها کپی موقت + sync + بررسی اندازه/SHA-256 + rename + حذف مبدأ با rollback.
  - رکورد فقط پس از موفقیت فیزیکی جابه‌جایی درج می‌شود؛ در شکست درج، فایل به مسیر اصلی برمی‌گردد.
  - ثبت: مسیر اصلی، Volume/درایو اصلی، حجم، SHA-256، زمان، دلیل، Job/Media/Operation و وضعیت بازیابی.
  - بازیابی: بررسی SHA/اندازه، وجود و هویت درایو اصلی (fail-closed)، تعارض و عدم بازنویسی، حفظ مورد در هر خطا.
  - حذف دائمی: فقط با `confirm=true`؛ حذف فردی و گروهی با تأیید جداگانه؛ رکورد با `state='purged'` برای تاریخچه می‌ماند. هیچ پاک‌سازی یا انقضای خودکار وجود ندارد.
  - تست‌های واحد `trash::` (۸ تست) در CI ویندوز run #21 پاس شدند. registry شبیه‌سازی Volume در `8fe2a1f` بدون پاک‌کردن سراسری شد تا تست‌های موازی روی هم اثر نگذارند.
- **یکپارچگی با TransferEngine (G):**
  - `TransferEngine` یک callback سطل بازیافت گرفت؛ در Move فقط پس از تأیید مقصد/هش و موفقیت Finalizer صدا زده می‌شود. در Copy Only مبدأ دست‌نخورده می‌ماند. در نبود handler (تست‌های قدیمی) رفتار قبلی حفظ شد.
  - `lib.rs` handler اصلی و handler موتور محلی «افزودن قسمت جدید» را ثبت می‌کند.
  - `mover.rs` مسیر قدیمی Move: در برنامه واقعی (`state` موجود) پاک‌سازی مبدأ تا پس از commit پایگاه‌داده به تعویق می‌افتد و سپس فایل‌ها با همان `trash_transfer_source` به سطل می‌روند؛ Copy Only هرگز سطل را صدا نمی‌زند. در تست‌هایی که `state=None` است رفتار قبلی حفظ شده است.
  - تست‌های ۲۲ و ۲۳ سناریوهای TransferEngine (موفقیت handler و شکست handler با حفظ مبدأ) در CI ویندوز و محلی پاس شدند؛ تست‌های `mover::` هم در CI ویندوز پاس شدند.
- **رابط کاربری (F):** `src/components/TrashWorkspace.tsx` با فیلترها، آمار، جدول (نام، مسیر اصلی، هارد/Volume، حجم، تاریخ حذف، عملیات/Job، وضعیت)، جزئیات کامل، بازیابی، حذف دائمی فردی و گروهی با چک‌باکس تأیید. آیتم‌های «قابل بازیابی» از «بازیابی‌شده»، «حذف دائمی‌شده» و «گمشده» جدا هستند. ورودی «سطل بازیافت» در نوار کناری اضافه شد. TypeScript و build وب در CI پاس شدند، اما صفحه روی ویندوز به‌صورت بصری بازبینی نشده است (IMPLEMENTED, NOT VERIFIED برای ظاهر/تعامل).

## ۴. فایل‌های تغییرکرده

| فایل | تغییر |
|---|---|
| `src-tauri/src/commands/trash.rs` (جدید) | بک‌اند، فرمان‌های Tauri، ۸ تست واحد |
| `src-tauri/src/commands/organizer.rs` | استخراج فصل از پوشه عنوان‌دار + تست batch |
| `src-tauri/src/commands/organizer/normalize.rs` | اصلاح `strip_extension` + تست‌های پوشه و `mp4` |
| `src-tauri/src/commands/mover.rs` | تعویق پاک‌سازی Move تا سطل، handler محلی add-episodes، تست defer |
| `src-tauri/src/lib.rs` | ثبت handler سطل و ۴ فرمان `trash_*` |
| `src-tauri/src/commands/mod.rs` | افزودن `pub mod trash` |
| `src-tauri/src/db/mod.rs` | `SCHEMA_VERSION = 4` و `trash::ensure_schema` |
| `src-tauri/transfer_engine/src/lib.rs` | `TrashContext`/`TrashResult`/`set_trash_handler` و مرحله پاک‌سازی Move |
| `src-tauri/transfer_engine/tests/scenarios.rs` | تست‌های ۲۲ (موفق) و ۲۳ (شکست handler و حفظ مبدأ) |
| `src/components/TrashWorkspace.tsx` (جدید) | صفحه سطل بازیافت |
| `src/App.tsx`، `AppSidebar.tsx`، `navigation.ts`، `src/types/media.ts` | مسیر و ناوبری Trash |
| `src/lib/desktop/api.ts`، `types.ts` | نوع‌ها و wrapperهای `trash_list_items`/`trash_restore_item`/`trash_purge_item`/`trash_purge_items` |
| `.github/workflows/windows-release.yml` | نمایش tail خطای تست در annotation و اجرای فیلترهای `trash::` و `mover::` |

## ۵. نتایج تست و بیلد

| بررسی | نتیجه | جزئیات |
|---|---|---|
| `cd src-tauri/transfer_engine && cargo test` (محلی) | **VERIFIED** | ۳ تست واحد + ۲۵ سناریو (از جمله test22/test23) passed؛ exit 0. |
| TransferEngine tests در CI ویندوز | **VERIFIED** | run #21 successful. |
| `Main Tauri Rust check` در CI ویندوز | **VERIFIED** | run #21 successful (cargo check target `x86_64-pc-windows-gnu`). |
| Core Rust tests (organizer, scanner, video_role, trash, mover) در CI ویندوز | **VERIFIED** | run #21 successful؛ شامل ۴۰ تست organizer (۳۹+۱ جدید)، ۸ تست trash، تست‌های mover از جمله defer. |
| `npx tsc --noEmit` و `npm run build:web` | **VERIFIED** | محلی و CI ویندوز successful. |
| Build Windows NSIS installer | **VERIFIED** | run #21 successful؛ `EXOBOX-Setup-windows-x64.exe` (9,916,514 بایت، SHA-256 `f013...16ed`). |
| Build Windows MSI installer | **VERIFIED** | run #21 successful؛ `EXOBOX-Setup-windows-x64.msi` (11,386,880 بایت، SHA-256 `1b5c...55d`). |
| `cargo check` محلی در Linux VM | **BLOCKED** | `glib-2.0`/GTK/WebKit نصب نیست؛ با CI ویندوز جایگزین شد. |
| بازبینی بصری UI ویندوز | **NOT VERIFIED** | برنامه اجرا/کلیک نشد؛ فقط type-check/build. |
| نصب/اجرای واقعی نصاب | **NOT VERIFIED** | نصاب ساخته و آپلود شد اما در این محیط نصب نشد. |

## ۶. محدودیت‌ها و ریسک‌ها

- بررسی هویت درایو در Restore به `data_manager::volume_root_of` و `disk_identity::probe_root` وابسته است؛ اگر شناسه پایدار قابل تأیید نباشد بازیابی fail-closed می‌شود. روی هارد قابل حمل با تغییر حرف باید دستی بررسی شود.
- Trash در `app_data_dir` است؛ اگر فضای دیسک برنامه کافی نباشد انتقال به سطل شکست می‌خورد و مبدأ دست‌نخورده می‌ماند (مطابق قاعده داده).
- جست‌وجوی `remove_file` نشان داد حذف‌های مستقیم باقی‌مانده مربوط به فایل موقت، کپچا/کش کاتالوگ و fallback مسیر قدیمی در تست‌ها (`state=None`) است؛ مسیرهای واقعی انتقال Move به Trash هدایت شده‌اند.
- تست‌های ادغام UI با Tauri commandها روی برنامه واقعی اجرا نشده است؛ فقط build/type-check و تست‌های Rust.

## ۷. گام بعدی پیشنهادی

اجرای برنامه ویندوزی ساخته‌شده (`EXOBOX-Setup-windows-x64.exe` از release `windows-latest`)، بازبینی بصری صفحه «سطل بازیافت»، آزمایش دستی Move → Restore → Permanent delete روی یک فایل ساختگی، و آزمایش Restore با هارد آفلاین/تعارض نام؛ سپس بررسی نشدن اجرای مجدد خودکار Trash (که عمداً NOT IMPLEMENTED است).
