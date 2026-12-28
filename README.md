# سینماتک مک — آرشیو، مرتب‌سازی و کاتالوگ فیلم و سریال

پروژه از دو بخش به‌هم‌پیوسته تشکیل شده است:

1. **برنامه دسکتاپ** (Tauri v2 + Rust + React/Vite): اسکن پوشه‌ها، استخراج متادیتا،
   تکمیل از TMDB، مرتب‌سازی دلخواه، **انتقال اتمیک فایل‌های حجیم بین هاردها** و
   **ایندکس کامل کاتالوگ فیلم‌۲مدیا و زردفیلم** در SQLite.
2. **موتورهای اسکرپر پایتونی**:
   - `catalog_scraper/` — موتور اصلی کاتالوگ کامل دو سایت (متادیتا + لینک‌ها + افراد +
     رسانه) با صف قابل‌ادامه، رفع تکراری بین دو سایت و ذخیره در SQLite.
   - `scraper/film2media/` — اسکرپر قدیمی‌تر و دستی فقط برای فیلم‌۲مدیا با دانلود پوستر و
     تریلر فشرده‌شده (خروجی JSON). برنامه دسکتاپ دیگر از این موتور برای به‌روزرسانی استفاده
     نمی‌کند؛ برای کار دستی/تست باقی مانده است.
   - `extension/` — افزونه مرورگر Chrome/Edge برای استخراج از سایت‌ها و ارسال به برنامه.

داده‌ها کاملاً محلی‌اند: در دسکتاپ داخل **SQLite با حالت WAL** در `app_data_dir`
و در موتور کاتالوگ داخل `catalog/catalog.sqlite3`.

> **شروع برای عامل‌ها و توسعه‌دهندگان:** ابتدا `AGENTS.md`، `SKILL.md`، `ROADMAP.md` و
> `AI/DATA_MAP.md` را بخوانید. نقشهٔ کامل مستندات در `MASTER_INDEX.md` و `docs/README.md` است.
> گزارش‌های قدیمی به `docs/archive/` منتقل شده‌اند. وضعیت فعلی: نسخهٔ 1.2.1 در شاخهٔ `integration`.

---

## اجرای سریع برنامه دسکتاپ

```bash
npm install --legacy-peer-deps   # رفع تضاد peer از پیش موجود vite/tsx
npm run desktop:dev              # اجرای دسکتاپ (Vite روی 127.0.0.1:1420 + پنجره Tauri)
npm run desktop:build            # ساخت بسته (NSIS/MSI)
npm run build:web                # فقط ساخت رابط کاربری در dist/
npm run lint                     # بررسی نوع‌های TypeScript
```

پیش‌نیازهای کامل، مسیر داده‌ها، مرجع IPC و بیلد GNU ویندوز در
**[DESKTOP.md](./DESKTOP.md)** و نقشه فنی کامل اجزا در
**[ARCHITECTURE.md](./ARCHITECTURE.md)** آمده است.

### نصب‌کننده آماده

```text
installer/Cinematec-Mac_1.0.0_x64-setup-no-orphan-index.exe
```

- نسخه: ۱.۰.۰ — NSIS per-user — x64
- اندازه: ۹٬۲۷۳٬۶۴۳ بایت
- SHA-256: `6ce1ff6085f9d54dd5a6ebe89de659018455fb4e6b18caaf8b9105077f8010b2`
- شامل: ایندکس کامل کاتالوگ فیلم‌۲مدیا + زردفیلم، رفع کپچا/UTF-8، فهرست با فیلتر و
  مرتب‌سازی، رفع کرش راه‌اندازی روی پایگاه‌داده‌های قدیمی، دریافت خودکار عکس
  بازیگران از TMDB، جستجوی آرشیو روی کاتالوگ و توقف خودکار موتور باقی‌مانده از
  اجرای قبلی (دیگر بدون شروع کاربر ایندکس اجرا نمی‌شود)

نصب‌کننده‌های قبلی (`setup.exe`، `setup-new.exe`، `full-catalog.exe`،
`full-catalog-fixed.exe` و `catalog-search.exe`) دست‌نخورده در همان پوشه‌اند.

---

## موتور کاتالوگ کامل (`catalog_scraper/`)

نیازمند **Python 3.10+** و بسته‌های `catalog_scraper/requirements.txt` (و `ffmpeg` فقط
برای فاز تریلر).

```bash
pip install -r catalog_scraper/requirements.txt

# ایندکس کامل هر دو سایت (متادیتا و لینک‌ها؛ بدون دانلود پوستر/تریلر)
python -m catalog_scraper run-all --sites f2m,zard --metadata-only --skip-trailers

# فقط یک سایت، چند نمونه برای تست
python -m catalog_scraper run-all --sites f2m --per-site 5 --metadata-only

# ورود دستی با کپچا (تصویر باز می‌شود، کد در ترمینال)
python -m catalog_scraper login

# خروجی و گزارش
python -m catalog_scraper export
python -m catalog_scraper report
```

دستور `run-all` صف را تا خالی‌شدن می‌خواند و با Ctrl+C یا سقف زمانی تمیز متوقف می‌شود؛
اجرای بعدی از همان‌جا ادامه می‌دهد. جزئیات در
**[catalog_scraper/README.md](./catalog_scraper/README.md)** و انتخابگرها در
**[catalog_scraper/SELECTORS.md](./catalog_scraper/SELECTORS.md)**.

---

## نقشه پوشه‌ها

```text
src/                         رابط کاربری React (Workspaceهای آرشیو، بازیگران، هاردها، کاتالوگ و ...)
  components/                Film2MediaWorkspace، MediaGrid، ActorsWorkspace، DrivesWorkspace، ...
  lib/desktop/               پل Tauri: api.ts، types.ts، persistence.ts، media.ts، playback.ts
  types/                     تایپ‌های MediaItem، ActorProfile، SiteProfile، ...
src-tauri/                   بک‌اند Rust/Tauri
  src/commands/              media, scanner, drives, mover, actors, html_parser, tmdb, settings,
                             site_profiles, snapshot, files, inbox, playback, proxy, trailers,
                             enrichment, local_assets, background, extension_bridge,
                             film2media (پل اسکرپر قدیمی) و catalog (موتور کاتالوگ کامل)
  src/db/                    SQLite، WAL و Migrationها (001_init.sql، 002_film2media.sql)
  src/state.rs، lib.rs، ...  AppState و ثبت Commandها
  tauri.conf.json            پنجره، asset protocol، bundle
catalog_scraper/             موتور ایندکس کامل فیلم‌۲مدیا و زردفیلم (Python + SQLite)
  parsers/f2m.py، zard.py    پارسر صفحه‌های واقعی دو سایت
  store.py، runner.py، discovery.py، auth.py، http.py، media.py، people.py، qa.py
  sites.yaml                 تعریف دامنه‌ها، مسیرها و الگوهای سایت
  tests/                     ۳۹ تست آفلاین روی fixtureهای HTML واقعی
scraper/film2media/          اسکرپر قدیمی دستی فیلم‌۲مدیا (JSON + پوستر + تریلر فشرده)
extension/                   افزونه Chrome/Edge (Manifest V3) + پل محلی
scripts/                     اسکریپت‌های کشف/دیباگ پارسر و تولید آیکون
installer/                   خروجی‌های نصاب NSIS (قدیمی و جدید)
catalog/                     نمونه خروجی موتور کاتالوگ (DB، JSONL، گزارش‌ها)
state/                       کوکی‌ها، کپچا و لاگ موتور کاتالوگ
DESKTOP.md                   مستندات کامل نسخه دسکتاپ (IPC، DB، بیلد، عیب‌یابی)
TAURI_RUST_BACKEND.md        سند طراحی معماری بک‌اند Rust
ARCHITECTURE.md              نقشه فنی کل پروژه از صفر تا امروز
CHANGELOG.md                 تاریخچه تغییرات و تصمیم‌ها
```

---

## مستندات

| فایل | محتوا |
|---|---|
| [ARCHITECTURE.md](./ARCHITECTURE.md) | معماری کامل، جریان داده، دیتابیس‌ها، مدل اطمینان و رفع تکراری |
| [DESKTOP.md](./DESKTOP.md) | دسکتاپ: ساختار، اسکیما، IPC، کپچا، بیلد GNU، نصاب‌ها، تست‌ها و رفع باگ |
| [TAURI_RUST_BACKEND.md](./TAURI_RUST_BACKEND.md) | سند طراحی اولیه بک‌اند Tauri/Rust |
| [catalog_scraper/README.md](./catalog_scraper/README.md) | راهنمای موتور کاتالوگ کامل دو سایت |
| [catalog_scraper/SELECTORS.md](./catalog_scraper/SELECTORS.md) | انتخابگرها و یافته‌های زنده دو سایت |
| [scraper/README.md](./scraper/README.md) | راهنمای اسکرپر قدیمی دستی فیلم‌۲مدیا |
| [extension/README.md](./extension/README.md) | راهنمای افزونه مرورگر |
| [CHANGELOG.md](./CHANGELOG.md) | تاریخچه تغییرات از ابتدا تا حالا |

## مجوز و داده‌ها

تمام اطلاعات روی همان کامپیوتر می‌ماند. کلید TMDB فقط در `app_data_dir/settings.json`
یا متغیر محیطی `TMDB_API_KEY` قرار می‌گیرد و هرگز به فرانت‌اند ارسال نمی‌شود.
برنامه هیچ فایل فیلم/سریال کاملی را دانلود نمی‌کند؛ موتور کاتالوگ فقط متادیتا، پوستر/بنر،
تریلر و لینک‌ها را ذخیره می‌کند و دانلود فایل ویدیویی اصلی در لایه HTTP مسدود است.
