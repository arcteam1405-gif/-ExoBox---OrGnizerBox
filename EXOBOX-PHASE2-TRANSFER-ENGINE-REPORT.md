# EXOBOX 1.2.0 — گزارش فاز ۲: اصلاح TransferEngine (Move اتمیک همان Volume)

تاریخ: ۲۰۲۶-۱۲-۲۴ · شاخه: `feature/storage-completion` · پایه: `0288e39` · `main` روی ریموت: `b95e0de` (این نشست تغییری در `main` نداد و merge نکرد)

برچسب‌ها: **VERIFIED** = اجرا و مشاهده شد؛ **TESTED (خودکار)** = تست خودکار پاس شد؛ **IMPLEMENTED, NOT VERIFIED** = کد نوشته شد ولی رفتار واقعی ویندوز/CI تأیید نشد؛ **NOT VERIFIED**.

## ۱. علت ریشه‌ای (قبل از اصلاح)

| # | مشکل | ریشه |
|---|---|---|
| 1 | Move داخل یک Volume در برنامه واقعی دومین نسخه فایل را می‌ساخت (کپی کامل + سطل بازیافت) و به فضای آزاد معادل حجم فایل نیاز داشت | `TransferEngine` هیچ مسیر rename نداشت و همیشه `.part` → تأیید → Finalizer → Trash را اجرا می‌کرد. `mover.rs` هم فقط وقتی `defer_source_cleanup=false` (غیربرنامه/تست) rename می‌کرد؛ در برنامه واقعی (`state.is_some()`) همیشه کپی می‌کرد. |
| 2 | تشخیص «همان Volume» روی ویندوز فقط حرف درایو را مقایسه می‌کرد | `fsutil::same_volume` فقط `Component::Prefix` را مقایسه می‌کرد (مغایر الزام «هویت واقعی Volume / محدودیت فایل‌سیستم»). |
| 3 | بررسی ظرفیت و رزرو برای Move همان‌Volume کل حجم را می‌خواست | `transfer_queue.rs` همیشه `total_bytes + safety` را بررسی می‌کرد؛ موتور همیشه `total_bytes` را در `storage_reservations` می‌نوشت؛ `release_terminal_reservations`/`reserve_again` هم همیشه `total_bytes` را برمی‌گرداندند. |

## ۲. اصلاحات این نشست

### الف) موتور انتقال (`src-tauri/transfer_engine`)

- `EnqueueRequest` و `EnqueueManifestRequest` دو فیلد اختیاری جدید گرفتند: `source_volume_id` و `destination_volume_id` (سازگار با serde default؛ تست‌های قبلی دست‌نخورده).
- ستون افزایشی `same_volume INTEGER NOT NULL DEFAULT 0` در `transfer_jobs` (`schema.rs`: DDL + `ensure_column`)؛ برای DBهای قبلی فقط ستون اضافه می‌شود.
- `request_same_volume`: فقط برای حالت `move` وقتی هر دو هویت غیرخالی و برابر باشند (case-insensitive). هویت خالی/تأییدنشده = مسیر امن کپی+Trash.
- رزرو: برای Move همان‌Volume `reserved_bytes = 0` در enqueue، `reserve_again` و `release_terminal_reservations` (SQL `CASE WHEN same_volume=1 THEN 0 ELSE total_bytes END`). برای Copy و Move بین Volumeها بدون تغییر.
- اجرای فایل (`process_pending_file`):
  - اگر `mode == "move"` و `same_volume`: بررسی نبود مقصد، ساخت پوشه والد، `tokio::fs::rename(source, destination)` اتمیک، بررسی اندازه مقصد برابر حجم ثبتی؛ در عدم تطابق اندازه، تلاش برای بازگرداندن فایل به مبدأ و خطای صریح. در شکست rename، مبدأ دست‌نخورده می‌ماند و مسیر کپی تأییدشده ادامه می‌یابد (سپس مبدأ به Trash می‌رود).
  - در حالت وجود مقصد: اگر محتوای مقصد با مبدأ یکسان باشد (هش کامل) → `done` تأییدشده؛ برای بازیابی پس از قطع بین rename اتمیک و ثبت DB، اگر مقصد با حجم/هش ثبتی بخواند و مبدأ قدیمی وجود نداشته باشد → `done` (بدون بازنویسی و بدون Trash).
  - Copy Only و Move بین Volumeها هیچ تغییری نکرد: کپی `.part` + `sync_all` + اندازه/SHA-256 + Finalizer + Trash handler؛ شکست هر مرحله قبل از Finalizer مبدأ را دست‌نخورده می‌گذارد.
- آرگومان جدید در `tests/scenarios.rs` با مقدار خالی افزوده شد تا رفتار قبلی تست‌های ۱–۲۳ حفظ شود.

### ب) میزبان (crate اصلی)

- `src-tauri/src/fsutil.rs`: `same_volume` روی ویندوز با هویت واقعی Volume (`disk_identity::probe_root` روی ریشه Volume، مقایسه `stable_id` وقتی هر دو `identity_confirmed`). اگر هویت تأیید نشود `false` (fail-closed → مسیر کپی ایمن). روی Linux/تست همان مقایسه دستگاه فایل‌سیستم حفظ شد.
- `src-tauri/src/commands/transfer_queue.rs`:
  - `volume_identity_token(path)`: نزدیک‌ترین والد موجود → ریشه Volume → `probe_root` → `stable_id` تأییدشده (وگرنه خالی).
  - `enqueue_transfer_job` و `enqueue_manifest_job`: محاسبه هویت مبدأ/مقصد، عبور فیلدها به موتور، و **رد کردن بررسی فضای اضافه** فقط برای Move همان‌Volume.
  - `ensure_retry_capacity` و `revalidate_recovered_jobs`: برای کار Move با `same_volume=1` بررسی ظرفیت/رزرو رد می‌شود (نیازی به فضای اضافه نیست).
- `src-tauri/src/commands/mover.rs`:
  - `transfer_entries` به دو بخش تقسیم شد (`transfer_entries` + `transfer_entries_with_volume(..., force_cross_volume, ...)`). شرط rename دیگر به `!defer_source_cleanup` وابسته نیست: Move همان‌Volume در مسیر واقعی برنامه هم rename اتمیک می‌کند؛ در شکست rename، مسیر کپی با بررسی مجدد ظرفیت ادامه می‌یابد. `trash_outcomes_after_move` فایل‌های جابه‌جاشده با rename را (که مبدأشان دیگر وجود ندارد) رد می‌کند؛ Copy Only دست‌نخورده است.
  - تست قدیمی «تعویق پاک‌سازی» با شبیه‌سازی بین‌Volume (`force_cross_volume=true`) حفظ شد؛ تست جدید `deferred_move_on_same_volume_uses_atomic_rename` اضافه شد.

## ۳. فایل‌های تغییرکرده

| فایل | تغییر |
|---|---|
| `src-tauri/transfer_engine/src/lib.rs` | فیلدهای هویت Volume، `same_volume` در JobRow، منطق رزرو ۰، rename اتمیک + بازیابی پس از قطع + حفظ رفتار کپی/Trash |
| `src-tauri/transfer_engine/src/schema.rs` | ستون افزایشی `same_volume` (DDL + ensure_column) |
| `src-tauri/transfer_engine/tests/scenarios.rs` | فیلدهای جدید در helperها + تست‌های ۲۴، ۲۵، ۲۶، ۲۷ |
| `src-tauri/src/fsutil.rs` | `same_volume` ویندوز بر پایه هویت واقعی Volume |
| `src-tauri/src/commands/transfer_queue.rs` | `volume_identity_token`، فیلدهای درخواست، حذف بررسی فضای اضافه برای Move همان‌Volume در enqueue/retry/recovery |
| `src-tauri/src/commands/mover.rs` | rename اتمیک Move همان‌Volume در مسیر واقعی، جداسازی تست بین‌Volume، تست جدید |

## ۴. تست‌ها

### اجرا و مشاهده شد (VERIFIED در محیط Linux)

- `cargo test` در `src-tauri/transfer_engine`: **۳ unit + ۲۹ سناریو passed, 0 failed** (exit 0)، شامل:
  - `test24_same_volume_move_renames_without_copy_or_trash`: مقصد با همان هش/حجم؛ مسیر قدیمی Gone؛ رزرو ۰؛ Trash handler صدا زده نشد؛ روی Unix inode یکسان (اثبات rename)؛ هیچ فایل `.part` ساخته نشد.
  - `test25_same_volume_move_conflict_never_overwrites`: مقصد قبلی دست‌نخورده، مبدأ سالم، کار failed.
  - `test26_different_volumes_still_copy_and_trash_source`: هویت متفاوت → کپی+تأیید، رزرو کامل، Trash فراخوانی و فایل سالم در سطل.
  - `test27_same_volume_move_recovers_when_destination_already_moved`: قطع بین rename و ثبت DB → تکمیل بدون بازنویسی/Trash.
- `npx tsc --noEmit` و `npm run build:web` و `git diff --check`: exit 0.
- `npx tsx scripts/organizer-path-integrity-test.ts`: ۱۷ پاس (افزونه فاز ۱).
- `rustfmt --check` فقط تفاوت‌های قالب‌بندی موجود/جدید را گزارش کرد؛ همه فایل‌ها بدون خطای نگارشی تحلیل شدند.

### CI ویندوز (VERIFIED — اجرا و مشاهده شد)

- **run #25 روی کامیت `588756d`: completed / success** (https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/runs/51680995685).
- مراحل موفق: TypeScript check، Organizer path integrity checks، Web production build، **TransferEngine tests** (شامل ۲۴–۲۷)، **Main Tauri Rust check** (crate اصلی ویندوز GNU)، **Core Rust tests** (organizer, scanner, video_role, trash, mover — شامل تست جدید `mover::deferred_move_on_same_volume_uses_atomic_rename`)، Build Windows NSIS installer، Build Windows MSI installer، Collect/Upload artifacts، Publish rolling prerelease (build 25).
- خروجی نصاب build 25 (commit `588756d`):
  - `EXOBOX-Setup-windows-x64.exe` — 9,922,272 بایت — SHA-256 `8f0592e71e568a8fffee3ba38e3e71295785baaef78670f302ce38fcc69fc06f`
  - `EXOBOX-Setup-windows-x64.msi` — 11,395,072 بایت — SHA-256 `f95034dd321ac739240799ba0a49cc9552c46ea3fa9d6ea30ac7690205cc0e9b`
- `cargo test --lib commands::mover::` و `cargo check` crate اصلی روی VM لینوکسی ممکن نبود (GTK/WebKit نصب نیست)؛ CI ویندوز جایگزین شد و موفق بود.

### اجرا نشد (NOT VERIFIED)

- تست `same_volume` ویندوزی روی Volume واقعی (تغییر حرف هارد، USB، دو Volume فیزیكی) انجام نشد؛ منطق با تست‌های موتور (ورودی هویت) و تحلیل کد پوشش داده شده است.
- GUI ویندوز، نصب نصاب و تست دستی Move/Restore انجام نشد.

## ۵. محدودیت‌ها و ریسک‌ها

- اگر ویندوز هویت پایدار Volume را تأیید نکند (مثلاً سریال صفر/دسترسی محدود)، `volume_identity_token` خالی می‌ماند و مسیر کپی+تأیید+Trash اجرا می‌شود (ساختار ایمن اما بدون بهینه‌سازی rename).
- اگر rename بعد از enqueue به هر دلیل (از جمله تشخیص اشتباه Volume) شکست بخورد، موتور به کپی تأییدشده برمی‌گردد؛ رزرو این کار ۰ ثبت شده بود (کم‌رزرو در این حالت نادر). فایل و داده از دست نمی‌رود.
- در مسیر قدیمی Manual Move (`move_media_to_drive_inner`) اگر rename اتمیک موفق شود و سپس تراکنش DB شکست بخورد، فایل در مقصد است (داده از دست نمی‌رود) ولی رکورد کتابخانه مسیر قدیمی را دارد؛ این رفتار مثل قبل از این تغییر (در کپی، مقصد ساخته می‌شد) نیاز به بازیابی/تکرار عملیات دارد. تا امروز در تست‌ها رخ نداده و تغییر ساختار آن خارج از محدوده این فاز بود.
- Trash برای Move همان‌Volume استفاده نمی‌شود چون فایلی حذف/تکراری نمی‌شود؛ جابجایی اتمیک همان فایل است.

## ۶. Commit، Push و CI

- کامیت کد: `c8b53b1` — `fix(transfer): rename same-volume moves atomically using real volume identity` (کد فاز ۲ + تست‌ها).
- کامیت‌های مرتبط: `48ca091` (فاز ۱ افزونه/EXO-002)، `588756d` (مستندات فاز ۰/۱/۲).
- Push: `0288e39..588756d` (و سپس مستندات `9c362c0` و به‌روزرسانی Backlog) فقط به شاخه `feature/storage-completion`؛ بدون Force/Reset/Merge. `main` روی ریموت `b95e0de` است (`Create agent bug list` روی `9e490bf` از اکانت دیگری) و توسط این نشست تغییر یا merge نشد.
- **CI ویندوز: run #25 completed / success** برای `588756d` (جزئیات و SHA-256 نصاب‌ها در بخش ۴).

## ۷. گام بعدی دقیق

1. بررسی سبز بودن CI؛ اگر خطای بیلد/تست بود، همان خطا رفع و فقط همان check تکرار شود.
2. تست دستی ویندوز: Move همان Volume (باید سریع و بدون فضای اضافه باشد)، Move بین دو Volume (کپی+تأیید+Trash)، Restore/تعارض/آفلاین در Trash، دکمه «تطبیق فایل‌های باقی‌مانده».
3. شروع P1 بعدی (EXO-003/EXO-004b/EXO-006) طبق Roadmap.
