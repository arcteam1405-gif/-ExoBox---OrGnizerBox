# راه‌اندازی محیط توسعه EXOBOX

## پیش‌نیازها

- Windows 10/11 (محیط اولیه؛ Git Bash/PowerShell).
- Python 3.13.x (در رایانه اصلی: 3.13.14) + کتابخانه‌های `catalog_scraper/requirements.txt`.
- Node.js/npm (در رایانه اصلی: Node v26.13.0؛ `package-lock.json` موجود).
- ffmpeg و ffprobe در PATH یا از طریق `FFMPEG_BIN`/`FFPROBE_BIN` (در رایانه اصلی: 9.0.2-full_build).
- برای بخش دسکتاپ: Rust/Cargo سازگار با `rust-version = "1.77.2"` و زنجیره Tauri v2 (در رایانه اصلی
  نصب نیست؛ بیلد `BLOCKED`).
- مخزن Git وجود ندارد؛ برای تغییرات، بکاپ/کپی زمان‌دار بگیرید.

## نصب وابستگی‌ها

```bash
python -m pip install -r catalog_scraper/requirements.txt
npm ci
```

> اگر `pip`/`npm` در دسترس نیست، ابتدا محیط Python/Node را بررسی کنید. هیچ‌کدام از دستورهای بالا
> در فاز ۴ برای تغییر محیط اجرا نشدند؛ وابستگی‌ها از قبل موجود بودند (`VERIFIED` با اجرای تست‌ها و tsc).

## دستورهای کاری متداول

```bash
# تست کامل پایتون (باید همه پاس شوند؛ تست‌های بومی نیازمند ffmpeg/ffprobe هستند)
python -m pytest catalog_scraper/tests -q

# بررسی تایپ و لینت فرانت‌اند
npx tsc --noEmit
npm run lint

# بررسی سینتکس پایتون
python -m compileall -q catalog_scraper scripts/audit_duplicates.py scripts/bench_phase3.py

# اعتبارسنجی مستندات (فاز ۴)
python scripts/validate_docs.py

# CLI موتور کاتالوگ
python -m catalog_scraper --help
python -m catalog_scraper report
python -m catalog_scraper storage --json
python -m catalog_scraper plugins
python -m catalog_scraper preflight
python -m catalog_scraper pilot --metadata-only
python -m catalog_scraper run-all --metadata-only
```

- اجرای برنامه وب/توسعه: `npm run dev` یا `npm run vite:dev`.
- بیلد وب: `npm run build`.
- دسکتاپ (نیازمند Rust): `npm run desktop:dev` / `npm run desktop:build` (`BLOCKED` در این محیط).
- CLI فازها/گزینه‌ها را با `python -m catalog_scraper --help` ببینید؛ تنظیمات از `.env` و
  `catalog_scraper/sites.yaml` و آرگومان‌ها می‌آیند ([CONFIGURATION.md](CONFIGURATION.md)).

## ساختار تست‌ها

- ۲۶ فایل تست در `catalog_scraper/tests/` با ۱۷۳ تابع تست (در اجرای فعلی ۲۱۶ مورد به‌دلیل
  parametrize/زیرتست‌ها). تست‌های ایزوله از دیتابیس/پوشه موقت استفاده می‌کنند.
- تست‌های بومی فاز ۲ به ffmpeg/ffprobe و برخی رفتارهای ویندوز (قفل فایل) وابسته‌اند؛ در نبود
  ابزار skip می‌شوند اما در رایانه اصلی اجرا و پاس شدند.
- تست‌های Rust در `src-tauri/src/backend_tests.rs` وجود دارند ولی اجرا نشده‌اند (`NOT VERIFIED`).

## قواعد کاری

- **هرگز** روی `D:\DOWNBOX\data\catalog.sqlite3` یا `catalog/catalog.sqlite3` تست/مهاجرت/تعمیر اجرا
  نکنید؛ برای تست از مسیر موقت (`CATALOG_DIR`/`STATE_DIR` یا fixtureهای تست) استفاده کنید.
- هر تغیير کد: تست مرتبط + بررسی کامل در صورت امکان + به‌روزرسانی مستندات/باگ‌ها/CHANGELOG طبق
  `docs/README.md`.
- داده حساس (`state/cookies_*.json`, `.env`, کلیدها) را در تست/لاگ/مستندات قرار ندهید.
- برای گزارش‌های موقت، فایل‌های شاهد را در `docs/qa/` نگه دارید نه پوشه‌های سیستمی.
