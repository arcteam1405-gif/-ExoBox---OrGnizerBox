# خط لوله خودکار ساخت و انتشار ویندوز (EXOBOX)

- **نسخه برنامه:** `1.2.0` (بدون تغییر در این مرحله)
- **شاخه توسعه:** `feature/storage-completion`
- **کانال انتشار توسعه:** `windows-latest` (Prerelease غلتان)
- **ساخت ویندوز:** GitHub Actions روی `windows-latest`؛ هیچ کامپایل ویندوزی روی لینوکس یا رایانه مالک انجام نمی‌شود.

## ۱) گردش کار توسعه‌دهنده (لینوکس → GitHub)

1. تغییرات روی شاخه `feature/storage-completion` پیاده و تست می‌شوند.
2. Commit عادی ساخته و با Push معمولی (بدون Force) به GitHub فرستاده می‌شود.
3. Push به این شاخه، گردش کار `.github/workflows/windows-release.yml` را خودکار اجرا می‌کند. اجرای دستی با `workflow_dispatch` هم ممکن است.
4. اگر همه مراحل موفق باشند، نسخه توسعه در همان کانال `windows-latest` منتشر می‌شود. اگر هر مرحله اجباری شکست بخورد، هیچ Releaseای ساخته یا به‌روزرسانی نمی‌شود.

## ۲) گردش کار GitHub Actions

فایل: `.github/workflows/windows-release.yml`

### Job `build` (ویندوز، دسترسی `contents: read`)
1. Checkout دقیق همان Commit (`github.sha`).
2. نصب Node.js 22 و `npm ci --legacy-peer-deps` از `package-lock.json` (به‌دلیل تعارض Peer موجود بین `esbuild@0.25` و `vite@8`؛ وابستگی‌ها تغییر نکردند).
3. نصب Rust پایدار و هدف `x86_64-pc-windows-gnu`، همراه با MinGW-w64 از MSYS2 (همان زنجیره GNU تأییدشده پروژه؛ لینکر `gcc.exe` از `C:\msys64\mingw64\bin`).
4. اجرای اجباری این بررسی‌ها در صورت شکست متوقف می‌شود:
   - `npx tsc --noEmit`
   - `npm run build:web`
   - `cargo test --manifest-path src-tauri/transfer_engine/Cargo.toml --locked --target x86_64-pc-windows-gnu`
   - `cargo check --manifest-path src-tauri/Cargo.toml --locked --target x86_64-pc-windows-gnu`
5. ساخت NSIS با `npx tauri build --target x86_64-pc-windows-gnu --bundles nsis` از یک درایو موقت بدون فاصله (`subst X:`) چون `windres` با مسیر دارای فاصله خطا می‌دهد.
6. تلاش اختیاری برای MSI با `--bundles msi`؛ فقط اگر تولید شود ضمیمه می‌شود و شکست آن Release را متوقف نمی‌کند.
7. جمع‌آوری فایل‌ها در پوشه `release/`:
   - `EXOBOX-Setup-windows-x64.exe` (کپی از NSIS ساخته‌شده)
   - `EXOBOX-Setup-windows-x64.msi` (در صورت موفقیت)
   - `SHA256SUMS.txt`
   - `release-metadata.json`
8. بارگذاری این فایل‌ها به‌عنوان Artifact (`windows-release`).

### Job `release` (دسترسی `contents: write`، فقط پس از موفقیت `build`)
- فقط با `github.token` کار می‌کند و به Secret جداگانه نیاز ندارد.
- Release با Tag ثابت `windows-latest` و علامت Prerelease منتشر یا به‌روزرسانی می‌شود.
- اگر Release قبلی وجود داشته باشد: عنوان/Commit/توضیحات به‌روزرسانی می‌شوند، فایل‌های قدیمی که در نسخه جدید نیستند حذف می‌شوند و فایل‌های جدید با `--clobber` جایگزین می‌شوند. فقط یک Release غلتان برای این کانال نگه داشته می‌شود.
- `release-metadata.json` شامل: `schemaVersion`، `channel`، `repository`، `productName`، `identifier`، `version`، `buildNumber`، `commitSha`، `buildDate`، `prerelease`، نام/اندازه/SHA-256 نصاب NSIS، اطلاعات اختیاری MSI و نشانی Run گردش کار.
- توضیحات Release شامل Commit، نسخه، شماره ساخت، تاریخ، لینک Run، خلاصه آخرین Commitها و SHA-256 است.
- هیچ Release تولیدی (Production) از این شاخه ساخته نمی‌شود و `main` تغییری نمی‌کند.

## ۳) مدیریت نسخه

| شناسه | منبع | نمونه |
|---|---|---|
| نسخه برنامه | `src-tauri/tauri.conf.json` و `Cargo.toml` | `1.2.0` (برای هر Commit توسعه تغییر نمی‌کند) |
| شماره ساخت توسعه | `github.run_number` → متغیر `EXOBOX_BUILD_NUMBER` | `42` |
| Commit | `github.sha` → متغیر `EXOBOX_BUILD_SHA` | SHA کامل ۴۰ رقمی |
| کانال | `EXOBOX_RELEASE_CHANNEL` | `windows-latest` (ساخت محلی: `local`) |

`src-tauri/build.rs` این مقادیر را در زمان کامپایل داخل برنامه قرار می‌دهد. فرمان Tauri `app_build_info` (و تابع `getAppBuildInfo` در `src/lib/desktop/api.ts`) نسخه، شماره ساخت، Commit، کانال، هدف و نوع ساخت را برمی‌گرداند. در ساخت محلی مقدارها `dev` / `0` / `local` هستند.

پس از نصب موفق، به‌روزرسان نسخه نصب‌شده را در `%APPDATA%\com.cinematec.organizer\installed-build.json` ثبت می‌کند (بدون دست‌زدن به `cinematec.db`، تنظیمات، کاتالوگ یا آرشیو).

### نسخه تولیدی
نسخه عمومی فقط با فرایند جداگانه و تأییدشده تغییر می‌کند: ویرایش هم‌زمان `version` در `tauri.conf.json`، `package.json` و `src-tauri/Cargo.toml`، سپس Commit و انتشار Production جداگانه. گردش کار توسعه هیچ‌گاه نسخه عمومی را افزایش نمی‌دهد.

### ارتقای NSIS
- `identifier` پایدار: `com.cinematec.organizer`
- `productName`: `Cinematec Mac`
- `installMode`: `currentUser` (نصب per-user، بدون Admin)
- Tauri NSIS همان پوشه نصب قبلی را ارتقا می‌دهد؛ نام و شناسه محصول تغییر نکرده‌اند.

## ۴) به‌روزرسان یک‌دستوری ویندوز

فایل‌ها:
- `UPDATE-EXOBOX.cmd` — نقطه ورود ساده. آخرین `scripts/update-exobox.ps1` را از مخزن رسمی روی HTTPS می‌گیرد (اگر دانلود نشد از کپی محلی کنار خودش استفاده می‌کند) و اجرا می‌کند.
- `scripts/update-exobox.ps1` — منطق به‌روزرسانی.

### دستور یک‌خطی (بدون نیاز به Git، Rust، Node یا Cargo)
از ریشه پروژه یا هر جای دیگر (CMD):
```cmd
UPDATE-EXOBOX.cmd
```
یا اگر فایل CMD را ندارید، این دستور CMD اسکریپت رسمی را می‌گیرد و اجرا می‌کند:
```cmd
powershell -NoProfile -ExecutionPolicy Bypass -Command "Invoke-WebRequest -UseBasicParsing 'https://raw.githubusercontent.com/arcteam1405-gif/-ExoBox---OrGnizerBox/feature/storage-completion/scripts/update-exobox.ps1' -OutFile \"$env:TEMP\update-exobox.ps1\"; & \"$env:TEMP\update-exobox.ps1\""
```
برای نمایش نسخه کانال بدون نصب: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\update-exobox.ps1 -InfoOnly`

### مراحل به‌روزرسان
1. اتصال HTTPS به `https://api.github.com/repos/arcteam1405-gif/-ExoBox---OrGnizerBox/releases/tags/windows-latest`.
2. دریافت `release-metadata.json` از Releaseرسمی و بررسی: کانال `windows-latest`، مخزن رسمی، Prerelease بودن، `productName` برابر `Cinematec Mac`، `identifier` برابر `com.cinematec.organizer`، Commit معتبر ۴۰ رقمی، SHA-256 معتبر.
3. یافتن نصاب با نام دقیق `EXOBOX-Setup-windows-x64.exe` و بررسی اندازه و نشانی دانلود (فقط مسیر Release رسمی GitHub).
4. دانلود روی HTTPS به پوشه موقت یکتا (`%TEMP%\exobox-update-<guid>`).
5. بررسی اندازه و SHA-256 فایل دانلودشده؛ در صورت عدم تطابق فایل اجرا نمی‌شود و پاک می‌شود.
6. بررسی مالکیت بسته: امضای `NullsoftInst` (بسته NSIS) و متادیتای محصول (`ProductName`/`CompanyName`) باید با EXOBOX/Cinematec بخواند.
7. بررسی اجرا بودن EXOBOX (`cinematec-organizer`، `Cinematec Mac`، `EXOBOX`). اگر باز باشد، **از کاربر اجازه می‌پرسد**؛ ابتدا پنجره را محترمانه می‌بندد و فقط با اجازه دومین بار به‌صورت اجباری می‌بندد. بدون اجازه هیچ فرایندی بسته نمی‌شود.
8. پشتیبان موقت از پوشه نصب فعلی (در صورت وجود) و اجرای نصب سایلنت NSIS با `/S` روی همان نصب per-user.
9. اگر کد خروج نصاب غیرصفر باشد، پشتیبان به پوشه نصب بازگردانده می‌شود و نسخه قبلی حفظ می‌شود.
10. بررسی وجود فایل اجرایی، ثبت `installed-build.json`، نمایش نسخه/شماره ساخت/Commit/کانال و مسیر نصب، و اجرای برنامه.
11. پاک‌سازی فقط پوشه موقت یکتای همان اجرا (بررسی مسیر و الگوی نام)؛ هیچ پوشه داده کاربر حذف نمی‌شود.

### داده‌هایی که هرگز حذف نمی‌شوند
- `%APPDATA%\com.cinematec.organizer\cinematec.db` و همه پایگاه‌داده‌های SQLite
- `settings.json`، کوکی‌ها و وضعیت اسکرپر
- پوشه کاتالوگ (پیش‌فرض در AppData یا مسیر `storage_dir` مثل `D:\DOWNBOX\data`)
- کتابخانه رسانه، صف انتقال و فایل‌های کاربر
- به‌روزرسان فقط نصاب را در پوشه نصب per-user جایگزین می‌کند.

## ۵) امنیت و SmartScreen

- همه درخواست‌ها HTTPS و فقط به مخزن رسمی `arcteam1405-gif/-ExoBox---OrGnizerBox` هستند؛ URLهای غیرمنتظره رد می‌شوند.
- نصاب فقط پس از تطابق SHA-256 با متادیتای Release اجرا می‌شود.
- نام نصاب ثابت و محدود است؛ نام‌های دیگر رد می‌شوند.
- توکن GitHub در سورس نیست؛ Job انتشار فقط از `github.token` با دسترسی `contents: write` استفاده می‌کند و Job ساخت فقط `contents: read` دارد.
- نصاب‌ها امضای دیجیتال کد (Code Signing) ندارند. بنابراین ویندوز SmartScreen ممکن است هنگام اجرای نصاب یا اسکریپت هشدار «Windows protected your PC» نشان دهد؛ باید «More info → Run anyway» انتخاب شود. این محدودیت با SHA-256 و منبع رسمی کاهش می‌یابد ولی جایگزین امضای کد نیست.
- هیچ تنظیم امنیتی ویندوز غیرفعال نمی‌شود.

## ۶) بازیابی و خطا

| وضعیت | رفتار |
|---|---|
| شکست تست/کامپایل در Actions | Job انتشار اجرا نمی‌شود؛ Release قبلی دست‌نخورده می‌ماند |
| قطع اینترنت هنگام دانلود | دانلود ناتمام است؛ SHA-256/اندازه رد می‌شود؛ نصب انجام نمی‌شود |
| عدم تطابق SHA-256 | نصاب اجرا نمی‌شود و پوشه موقت پاک می‌شود |
| کاربر بستن برنامه را رد کند | به‌روزرسانی لغو می‌شود؛ برنامه باز می‌ماند |
| خطای نصاب | پشتیبان پوشه نصب بازگردانده می‌شود؛ کد خروج غیرصفر |
| نبود Release یا فایل‌ها | پیام روشن و خروج غیرصفر؛ هیچ تغییری در نصب |
| فایل اجرایی پس از نصب پیدا نشود | خطای روشن گزارش می‌شود |

## ۷) وضعیت پذیرش (صادقانه)

| مورد پذیرش | وضعیت در این محیط |
|---|---|
| Push آزمایشی از لینوکس و شروع خودکار Actions | **انجام نشد** — این Worktree اعتبارنامه Push به GitHub ندارد (`origin` تنظیم نیست، `~/.git-credentials` و `gh` نیستند) |
| ساخت ویندوز روی GitHub Runner | **تأیید نشد** — هنوز گردش کار روی GitHub اجرا نشده است |
| تولید NSIS و انتشار SHA-256 و Release غلتان | **تأیید نشد** — وابسته به اجرای موفق Actions |
| اجرای واقعی `UPDATE-EXOBOX.cmd` روی ویندوز | **تأیید نشد** — این محیط Linux است و PowerShell/Windows ندارد |
| تست ارتقا روی VM ویندوزی | **انجام نشد** |
| بررسی محلی | YAML با تجزیه‌گر معتبر شد؛ `npx tsc --noEmit` برای `src` بدون خطا؛ `vite build` با Node 22 پس از نصب بسته‌های Native اختیاری موفق شد؛ SQLهای Organizer با اسکیمای واقعی تست شدند؛ اما Rust/PowerShell/CMD در این محیط اجرا نشدند |

قدم بعدی مالک: Commit و Push این تغییرات (از محیطی با دسترسی Push)، سپس مشاهده صفحه Actions و دریافت نشانی Release و SHA-256؛ و در نهایت تست عملی روی ویندوز/VM با داده آزمایشی.
