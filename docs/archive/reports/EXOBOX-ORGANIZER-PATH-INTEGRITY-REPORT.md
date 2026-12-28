# EXOBOX 1.2.0 — گزارش اصلاح یکپارچگی مسیرهای Organizer

تاریخ: ۲۰۲۶-۱۲-۲۴ · شاخه: `feature/storage-completion` · مبنا: `ec6f7e7` · کامیت: `749af04`

برچسب‌ها: **VERIFIED** = اجرا و مشاهده شد؛ **TESTED (خودکار)** = تست خودکار پاس شد؛ **IMPLEMENTED, NOT VERIFIED** = کد نوشته شد ولی رفتار واقعی ویندوز/UI تأیید نشد؛ **NOT VERIFIED** = تست نشد.

## ۱. وضعیت اولیه GitHub و HEAD

- `git fetch origin feature/storage-completion`: ریموت از `7793b7c` به `ec6f7e7` رسیده بود (۷ کامیت Trash/Organizer). Working Tree تمیز بود.
- Fast-forward امن به `ec6f7e7` (بدون Reset/Merge/Force). `main` روی `9e490bf` دست‌نخورده ماند.
- فایل‌های `.vibe-changes/`، `STORAGE-1.2.0.md` و `EXOBOX-TRASH-AND-ORGANIZER-REPORT.md` خوانده شدند. فایل `EXOBOX_Project_Handoff_2026-12-23.md` در ریشه نبود؛ نسخه آن در `.vibe-changes/reference/` قرار دارد.

## ۲. علت ریشه‌ای باگ‌ها

| # | باگ | علت ریشه‌ای |
|---|---|---|
| 1 | نمایش فیلم‌های شناسایی‌شده با مسیر قدیمی/ناموجود | `loadOrganizerState` رکوردهای ذخیره‌شده را بدون بررسی واقعی فایل بازیابی می‌کرد و `resolveEntry` فقط تصمیم/نتیجه شناسایی را می‌دید؛ وضعیت فایل هیچ‌جا محاسبه نمی‌شد. |
| 2 | باز نشدن پوشه در Explorer | `CatalogDetailPanel` مسیر والد (`dirNameOf`) را می‌فرستاد؛ `reveal_path` بدون تشخیص آفلاین/مفقود فقط `exists()` را چک می‌کرد؛ مسیر فایل با فاصله در `/select,{}` بدون نقل‌قول بود؛ خطای `revealPath` در `OrganizerWorkspace` با `catch(() => undefined)` مخفی می‌شد و در `App.tsx` فقط console.error می‌رفت. |
| 3 | انتقال فایل‌های ناموجود | `handleExecute` بدون بررسی مجدد وجود/حجم فایل مبدأ، مستقیم `upsertLibraryItem` و `enqueueTransferJob` را برای هر ردیف صدا می‌زد. |
| 4 | نبود تفکیک آفلاین از مفقود | `inspect_one` هر خطا را `missing` برمی‌گرداند؛ ریشه درایو بررسی نمی‌شد و اندازه/زمان تغییر برنمی‌گشت. |

## ۳. فایل‌های تغییرکرده

| فایل | تغییر |
|---|---|
| `src-tauri/src/commands/files.rs` | `PathStatus` با `sizeBytes`/`modifiedMs` و حالت‌های `available/missing/offline/permission_denied/unknown`؛ تشخیص ریشه Volume؛ `classify_failure`؛ `validate_reveal_target`؛ نقل‌قول `/select`؛ خطاهای دقیق فارسی؛ ۱۰ تست. |
| `src/components/organizer/model.ts` | `PathFileState`، برچسب/رنگ/راهنمای حالت‌ها، `fileStateFromStatus`، `evaluateTransferGate` (بررسی گروهی وجود فایل، نوع فایل و تطابق حجم)؛ فیلدهای `fileState/fileMessage/pathStatus` در `Entry`. |
| `src/components/OrganizerWorkspace.tsx` | اعتبارسنجی خودکار مسیرها پس از بازیابی/ری‌استارت و اسکن (دسته‌های ۴۰۰تایی)؛ دکمه «بررسی مجدد مسیرها»؛ شمارنده/کارت/فیلتر/برچسب مسیر نامعتبر؛ غیرفعال‌سازی انتقال و نمایش علت؛ بررسی مجدد و دروازه گروهی در `handleExecute`؛ نمایش خطای Explorer در بنر قابل مشاهده؛ عبور مسیر کامل فایل به پنل جزئیات. |
| `src/components/organizer/CatalogDetailPanel.tsx` | نمایش وضعیت واقعی فایل و پیام آن؛ ارسال مسیر کامل فایل به «باز کردن پوشه» (فایل انتخاب یا پوشه باز می‌شود). |
| `src/lib/desktop/types.ts` | نوع `PathAvailability` و فیلدهای اندازه/زمان در `PathStatus`. |
| `src/App.tsx` | خطای باز کردن پوشه در کتابخانه به‌جای console فقط به کاربر نشان داده می‌شود. |
| `scripts/organizer-path-integrity-test.ts` | ۱۴ تست منطق فرانت‌اند با داده ساختگی (بدون Tauri/هارد/دیتابیس واقعی). |
| `.github/workflows/windows-release.yml` | اجرای `scripts/organizer-path-integrity-test.ts` و افزودن فیلتر `files::` به تست‌های Rust. |

## ۴. شرح اصلاحات

- **اعتبارسنجی مستقل مسیر**: `inspect_paths` موجود توسعه داده شد (API جدید ساخته نشد). هر رکورد فایل در Organizer وضعیت مستقل `fileState` دارد؛ نتیجه شناسایی و تصمیم دستی هرگز با وضعیت مسیر بازنویسی یا حذف نمی‌شود.
- **قواعد وضعیت**: `available` (موجود)، `missing` (فایل یا پوشه والد نیست)، `offline` (ریشه درایو/Volume در دسترس نیست)، `permission_denied`، `unknown` (خطای دیگر/بررسی‌نشده).
- **باز کردن پوشه**: مسیر پیش از اجرا اعتبارسنجی می‌شود. فایل موجود → `explorer /select,"path"` (با نقل‌قول برای فاصله/فارسی)؛ پوشه موجود → باز شدن همان پوشه؛ آفلاین → پیام آفلاین؛ مفقود → پیام «وجود ندارد»؛ بدون هدایت به Documents یا مسیر دیگر. خطای spawn و خطای Tauri به کاربر نشان داده می‌شود.
- **حفاظت انتقال**: پیش از هر نوشتن در صف، همه فایل‌های مبدأ دوباره با `inspectPaths` بررسی می‌شوند و `evaluateTransferGate` وجود، فایل‌بودن و تطابق حجم با زمان اسکن را کنترل می‌کند. اگر حتی یک فایل نامعتبر باشد، هیچ `upsertLibraryItem`/`enqueueTransferJob`/`startTransferQueue` اجرا نمی‌شود و علت روی همان ردیف‌ها و در بنر نمایش داده می‌شود. مسیرها حدس زده یا اصلاح نمی‌شوند.
- **رابط کاربری**: کارت «مسیرهای نامعتبر» در داشبورد، فیلتر «مسیر نامعتبر»، برچسب هشدار روی ردیف‌ها و پنل جزئیات، بنر «انتقال غیرفعال است: N فایل نامعتبر» با علت و مسیر، دکمه غیرفعال انتقال با tooltip علت، دکمه «بررسی مجدد مسیرها» در صفحات شناسایی و پیش‌نمایش، نمایش خطای Explorer در بنر بالای صفحه.
- **حفظ داده**: رکوردهای ناموجود حذف نمی‌شوند؛ تصمیم‌های دستی و اطلاعات کاتالوگ حفظ می‌شوند؛ پس از اتصال مجدد هارد با «بررسی مجدد مسیرها» دوباره `available` می‌شوند. هیچ Move/Delete/Purge/Rename روی آرشیو واقعی انجام نشد.

## ۵. تست‌ها

### تست‌های رگرسیون قبل از اصلاح (VERIFIED — شکست ثبت شد)
`cargo test --lib commands::files::` روی کد قبلی: **۱ پاس / ۴ ناموفق** — `detects_existing_temp_file` (`ok` به‌جای `available`)، `missing_drive_is_reported_offline` (`missing` به‌جای `offline`)، `reveal_reports_offline_drive_before_explorer`، `reveal_reports_missing_path_without_spawning_explorer`.

### تست‌های Rust بعد از اصلاح (VERIFIED)
`cargo test --manifest-path src-tauri/Cargo.toml --lib commands::files::` → **10 passed, 0 failed** (exit 0):
- فایل موجود با مسیر معتبر + اندازه/زمان تغییر
- فایل حذف‌شده → `missing`
- پوشه والد ناموجود → `missing`
- درایو جدا/آفلاین → `offline`
- اتصال مجدد مسیر (بازسازی مسیر آزمایشی) → `available`
- نگاشت خطاها: `missing` / `offline` / `permission_denied` / `unknown`
- مسیر دارای فاصله و حروف فارسی → اعتبارسنجی موفق
- رد مسیر خالی و پوشه مفقود در `reveal_path` بدون اجرای Explorer
- تست قدیمی مسیر مفقود با حالت جدید هم‌راستا شد

### تست‌های فرانت‌اند (VERIFIED)
`npx tsx scripts/organizer-path-integrity-test.ts` → **14 passed, 0 failed** (exit 0): فایل معتبر، فایل حذف‌شده با حفظ تصمیم دستی، پوشه والد ناموجود، درایو جدا، اتصال مجدد، تغییر حرف درایو (بدون حدس مسیر جدید)، مسیر با فاصله/فارسی، بدون دسترسی، وضعیت نامشخص/بررسی‌نشده، تغییر حجم فایل، توقف کل گروه با یک فایل نامعتبر، بازیابی پس از Restart با حفظ تصمیم دستی، سازگاری حالت قدیمی `ok`.

### بررسی‌های دیگر (VERIFIED)
- `npx tsc --noEmit` → exit 0
- `npm run build:web` → exit 0 (فقط هشدار اندازه chunk)
- `git diff --check` → exit 0

### تست‌های واقعی ویندوز (NOT VERIFIED)
- GUI واقعی باز نشد؛ مشاهده بصری کارت/بنر/برچسب‌ها و کلیک دکمه‌ها انجام نشد.
- باز شدن واقعی Explorer با مسیر دارای فاصله/فارسی پس از اصلاح `raw_arg` اجرا نشد (فقط اعتبارسنجی مسیر تست شد).
- تغییر حرف درایو فیزیکی، قطع/وصل USB و مجوز واقعی فایل آزمایشی انجام نشد (با داده ساختگی/تست واحد پوشش داده شد).
- بیلد محلی نصب‌کننده انجام نشد؛ CI ویندوز این کار را انجام می‌دهد.

## ۶. نتایج Windows CI

- workflow: `.github/workflows/windows-release.yml` · آرتیفکت: `windows-release` · انتشار: prerelease `windows-latest`.
- **نتیجه CI برای کامیت `749af04` (run `51673613802`): completed / success — VERIFIED.** مرحله‌های موفق: TypeScript check، Organizer path integrity checks، Web production build، TransferEngine tests، Main Tauri Rust check، Core Rust tests شامل `files::`، Build Windows NSIS installer، Build Windows MSI installer، Collect/Upload artifacts.
- آرتیفکت: `windows-release` — ۲۱٬۰۸۶٬۹۰۹ بایت — ID `17805385307` — انقضا: false.
  - صفحه اجرا: https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/runs/51673613802
  - دانلود آرتیفکت: https://api.github.com/repos/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/artifacts/17805385307/zip
  - prerelease: https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/releases/tag/windows-latest — build 23، commit `749af04`:
    - `EXOBOX-Setup-windows-x64.exe` (NSIS): ۹٬۹۱۸٬۶۸۶ بایت
    - `EXOBOX-Setup-windows-x64.msi`: ۱۱٬۳۸۶٬۸۸۰ بایت
    - نصب واقعی نصاب تست نشد.

## ۷. Commit و Push

- کامیت کد: `749af0402dbe4350c878678847ee5093c7fbab67` — `fix(organizer): validate real file paths and block transfers of missing files`
- Push: `ec6f7e7..749af04 feature/storage-completion` (فقط شاخه کاری). `main` = `9e490bf` بدون تغییر. بدون Force/Reset/Merge.
- گزارش‌ها در کامیت مستندات بعدی ثبت می‌شوند.

## ۸. موارد تأییدنشده

- مشاهده و تعامل واقعی UI ویندوز (GUI در این محیط اجرا نشد).
- باز شدن واقعی Windows Explorer و انتخاب فایل در مسیرهای با فاصله/فارسی.
- قطع/وصل فیزیکی هارد و تغییر حرف واقعی درایو.
- مجوز واقعی NTFS (فقط نگاشت خطا تست شد).
- نصب و اجرای نصاب ساخته‌شده.

## ۹. تسک دقیق بعدی

اجرای نسخه ساخته‌شده توسط CI ویندوز روی یک پوشه آزمایشی: انتخاب پوشه، اسکن، بستن و اجرای مجدد برنامه، حذف فایل آزمایشی (باید «فایل پیدا نشد» و انتقال غیرفعال شود)، اتصال مجدد و «بررسی مجدد مسیرها»، کلیک «باز کردن پوشه» روی فایل موجود/حذف‌شده/درایو آفلاین و بررسی پیام‌های دقیق فارسی در Explorer و بنر. سپس ادامه فازهای باز پرامپت مستر (فاز ۸ Recycle Bin تکمیل/تأیید، فاز ۹، ۱۰، ۱۱ و اتصال اسکنر فاز ۲ به UI).
