# محیط ویندوز (رایانه اصلی)

## مشخصات ثبت‌شده (`docs/qa/PRIMARY_COMPUTER_RECOVERY.md` — `VERIFIED`/`REPORTED`)

| مورد | مقدار |
|---|---|
| میزبان | Windows، `MINGW64_NT-10.0-26300` (Git Bash) |
| نام میزبان | `Rayaneh_Komak` (در گزارش بازیابی؛ نام لپ‌تاپ قبلی `DESKTOP-FANNLUQ`) |
| پوشه پروژه | `G:\ExoBox\exobox apps 2\orgnizerbox` روی `G:` محلی |
| Python | 3.13.14 |
| Node | v26.13.0 |
| ffmpeg/ffprobe | 9.0.2-full_build-www.gyan.dev |
| Rust/Cargo | rustc 1.100.1، stable-x86_64-pc-windows-gnu، MinGW |
| Git | مخزن Git نیست (`fatal: not a git repository`) |
| ذخیره‌سازی کاتالوگ | `D:\DOWNBOX\data\catalog.sqlite3` (+WAL ~84MB) |
| وضعیت برنامه | در زمان بازیابی، برنامه در حال اجرا بود (`REPORTED`؛ در فاز ۴ بررسی نشد) |

## نکات محیطی

- **فاصله در مسیر:** مسیر پروژه شامل فاصله (`exobox apps 2`) است؛ در دستورهای bash مسیرها را
  نقل‌قول کنید (`"G:/ExoBox/exobox apps 2/orgnizerbox"`).
- **تبدیل مسیر Git Bash:** آرگومان‌های شروع‌شونده با `/` ممکن است به مسیر ویندوزی تبدیل شوند؛ برای
  سوییچ‌های بومی از `MSYS2_ARG_CONV_EXCL='*'` یا فایل `.ps1`/`.cmd` استفاده کنید.
- **PowerShell:** دستورهای چندخطی/دارای نقل‌قول را در فایل `.ps1` بنویسید و با
  `powershell.exe -NoProfile -ExecutionPolicy Bypass -File script.ps1` اجرا کنید؛ از قرار دادن
  PowerShell در نقل‌قول دوتایی bash خودداری کنید.
- **قفل فایل ویندوز (WinError 32/5):** هنگام جایگزینی فایل باز/قفل، `integrity.atomic_replace` و
  تست‌های بومی رفتار تلاش مجدد/خطا را پوشش می‌دهند؛ `FileReplacementError` را نادیده نگیرید.
- **کنسول/UTF-8:** برای متن فارسی در ترمینال، کدگذاری UTF-8 را رعایت کنید (تاریخچه فاز ۳ قدیمی
  مشکلات UTF-8 کنسول را اصلاح کرده بود؛ `REPORTED`).
- **دیتابیس زنده + WAL:** کپی خام `catalog.sqlite3` بدون WAL ناقص است؛ همیشه `sqlite3.backup` یا
  توقف نویسنده‌ها. اجرای `PRAGMA integrity_check` روی فایل زنده با WAL فعال در این محیط بیش از ۲۲
  دقیقه طول کشید و ناتمام ماند؛ آن را روی بکاپ آفلاین اجرا کنید.
- **مسیرهای AppData:** `%APPDATA%\com.cinematec.organizer\` شامل `cinematec.db` و
  `scrapers\hexdl_documentary (1).py` و کوکی‌های حالت موتور در `state/` پروژه است. محتوای حساس
  نباید در مستندات/کامیت بیاید.
- **پوشه موقت:** تست‌ها/ممیزی‌ها از پوشه‌های موقت سیستم استفاده می‌کنند؛ فایل‌های موقت را پس از کار
  پاک کنید. ابزارهای گزارش موقت در `/tmp` (Git Bash) قابل استفاده‌اند اما شواهد ماندگار باید در
  `docs/qa/` ذخیره شوند.

## تفاوت با محیط لپ‌تاپ قبلی

- در لپ‌تاپ (`DESKTOP-FANNLUQ`) یک کپی کاری در `Temp` و فقط دیتابیس ۵ عنوانی وجود داشت؛ اعداد
  تاریخی ۱۶٬۲۱۵ بازتولید نشد و گزارش لپ‌تاپ به‌عنوان شاهد بایگانی شد
  (`docs/qa/EXOBOX_PHASE_01_REPORT_LAPTOP_ARCHIVE.md` و `..._02_...`).
- روی رایانه اصلی، دیتابیس تولید ۴۰۰MB+ و پایگاه‌داده برنامه `cinematec.db` (۷۷MB) شناسایی شدند.

## محدودیت‌ها

- پیکربندی GNU این رایانه در بخش بعد آمده است. آزمون MSVC انجام نشده است.
- IP شبکه از ایران نبود (Zard 451)؛ برای تست زنده منابع باید روی شبکه ایران اجرا شود.


## ساخت Windows x64 روی رایانهٔ اصلی

در PowerShell از ریشهٔ پروژه اجرا کنید. مسیرهای محلی MinGW و حافظهٔ نهان Cargo را روی رایانهٔ دیگر تطبیق دهید.
پس از کمبود حافظه در ساخت موازی، ساخت با یک کارگر انجام گرفت. حالت offline فقط با وابستگی‌های موجود کاربرد دارد.

```powershell
$env:Path="D:/tools/mingw64/bin;$HOME/.cargo/bin;$env:Path"
$env:RUSTUP_TOOLCHAIN="stable-x86_64-pc-windows-gnu"
$env:CARGO_TARGET_DIR="D:/tauri-target-gnu"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="D:/tools/mingw64/bin/gcc.exe"
$env:CC_x86_64_pc_windows_gnu="D:/tools/mingw64/bin/gcc.exe"
$env:CXX_x86_64_pc_windows_gnu="D:/tools/mingw64/bin/g++.exe"
$env:AR_x86_64_pc_windows_gnu="D:/tools/mingw64/bin/ar.exe"
$env:CARGO_BUILD_JOBS="1"
$env:CARGO_NET_OFFLINE="true"
cargo test --manifest-path src-tauri/Cargo.toml --locked --target x86_64-pc-windows-gnu
npm run desktop:build -- --target x86_64-pc-windows-gnu --bundles nsis
```

برای اجرای اسکرپر روی سیستم دیگر، Python و وابستگی‌های [موتور](../../catalog_scraper/requirements.txt)
را جداگانه فراهم کنید. `CATALOG_ROOT` پوشهٔ والد catalog_scraper و `F2M_PYTHON` مسیر Python است.
خروجی NSIS شامل کاتالوگ کاربر، کتابخانهٔ پایتون یا رسانه‌ها نیست.
