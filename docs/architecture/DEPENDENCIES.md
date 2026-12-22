# وابستگی‌های پروژه

## ۱. محیط سیستمی (رایانه اصلی — `VERIFIED`)

| ابزار | نسخه/وضعیت | استفاده |
|---|---|---|
| Windows | `MINGW64_NT-10.0-26300` / PowerShell | میزبان اصلی |
| Python | `3.13.14` | موتور کاتالوگ و تست‌ها |
| Node.js | `v26.13.0` | Vite/tsx/tsc و اسکریپت‌ها |
| npm | همراه Node | نصب و اجرای اسکریپت‌های package |
| ffmpeg / ffprobe | `9.0.2-full_build` (winget) | اعتبارسنجی و فشرده‌سازی تریلر |
| Rust / Cargo | 1.100.1 GNU | [دستور ساخت](../development/WINDOWS_ENVIRONMENT.md) |
| Git | وجود ندارد (`fatal: not a git repository`) | بازبینی diff رسمی ممکن نیست |
| SQLite | از طریق کتابخانه استاندارد `sqlite3` پایتون و `sqlx` Rust | پایگاه‌داده کاتالوگ/برنامه |

## ۲. وابستگی‌های پایتون

فایل `catalog_scraper/requirements.txt` (مقادیر نسخه از فایل):

- `requests`
- `beautifulsoup4`
- `lxml`
- `PyYAML`
- `Pillow`
- `jdatetime`

وابستگی‌های تست/ابزار: `pytest` (محیط اجرا دارد)؛ کتابخانه استاندارد `sqlite3`, `logging`, `ast`,
`threading`, `subprocess`, `tempfile`, `hashlib` و غیره.

## ۳. وابستگی‌های Node/فرانت‌اند (`package.json`)

- **dependencies:** `react ^19.0.1`, `react-dom ^19.0.1`, `vite ^8.3.0`,
  `@vitejs/plugin-react ^6.1.1`, `@tailwindcss/vite ^4.3.3`, `tailwindcss ^4.3.3`,
  `@tauri-apps/api ^2.9.0`, `lucide-react ^0.546.0`, `motion ^12.23.24`, `express ^4.21.2`,
  `tsx ^4.21.0`, `dotenv ^17.2.3`, `@google/genai ^2.4.0`.
- **devDependencies:** `@tauri-apps/cli ^2.9.0`, `typescript ^7.0.2`, `@types/node ^22.14.0`,
  `@types/react ^19.3.0`, `@types/react-dom ^19.3.0`, `@types/express ^4.17.21`,
  `esbuild ^0.25.0`, `autoprefixer ^10.4.21`.
- قفل وابستگی‌ها: `package-lock.json` موجود است.
- اسکریپت‌های مهم: `dev`/`dev:web`/`vite:dev`, `build`/`build:web` (Vite)، `lint` (`tsc --noEmit`),
  `desktop:dev`/`desktop:build` (Tauri)، `desktop:icons`.

## ۴. وابستگی‌های Rust (`src-tauri/Cargo.toml`)

- Tauri `2` با ویژگی‌های `protocol-asset`, `tray-icon`؛ افزونه‌ها: `tauri-plugin-dialog 2`,
  `tauri-plugin-fs 2`, `tauri-plugin-global-shortcut 2`, `tauri-plugin-autostart 2`.
- `serde 1` (+derive), `serde_json 1`, `tokio 1` (rt-multi-thread, macros, fs, io-util, time, sync, process).
- `sqlx 0.8` با `runtime-tokio`, `sqlite`.
- `jwalk 0.8`, `scraper 0.21`, `reqwest 0.12` (json, rustls-tls, stream), `sysinfo 0.33`,
  `regex 1`, `sha2 0.10`, `thiserror 2`, `uuid 1` (v4), `base64 0.22`.
- build-dependency: `tauri-build 2`؛ `Cargo.lock` موجود است؛ `rust-version = "1.77.2"`.

## ۵. سرویس‌های بیرونی و دسترسی شبکه

| سرویس | آدرس/تنظیم | وضعیت |
|---|---|---|
| Film2Media | `https://www.rayanvand.top` (aliasها در `sites.yaml`) | تست زنده ورود/کپچا `NOT VERIFIED` |
| ZardFilm | `https://zardfilm.in` | از IP غیرایرانی HTTP 451؛ تست زنده `NOT VERIFIED` |
| TMDB | از طریق پراکسی/کلید محلی (`TMDB_API_KEY`، `tmdb_proxy`) | تست با mock/تست‌های واحد؛ تماس زنده در این فازها `NOT VERIFIED` |
| HexDL | افزونه نصب‌شده در AppData / `scripts/plugins/hexdl_documentary.py` | HTML واقعی در دسترس نبود؛ fixture مصنوعی |
| ffmpeg/ffprobe | باینری‌های محلی PATH/`FFMPEG_BIN`/`FFPROBE_BIN` | `VERIFIED` روی رایانه اصلی |

## ۶. محدودیت‌ها و نکات امنیتی وابستگی‌ها

- بیلد Rust در نبود `cargo`/`rustc` و زنجیره لینک ویندوز ممکن نیست؛ حتی `npx tauri build` نیازمند
  همین ابزارهاست (`desktop:build`).
- برخی کتابخانه‌ها بدون نسخه دقیق در `requirements.txt` ذکر شده‌اند؛ برای بازتولید کامل محیط بهتر است
  نسخه‌های نصب‌شده ثبت شوند (`UNKNOWN` از فایل نسخه‌ها).
- اطلاعات ورود هر حساب را فقط به‌صورت محلی تنظیم کنید. پیش‌فرض‌های F2M خالی‌اند.
- `@google/genai` و متغیرهای `.env.example` ریشه برای بخش وب/AI Studio هستند؛ در موتور کاتالوگ
  استفاده نمی‌شوند (`INFERRED` از ساختار پروژه).
