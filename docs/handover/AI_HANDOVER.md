# AI_HANDOVER — EXOBOX (بهینه برای مصرف زمینه عامل هوش مصنوعی)

**آخرین تحویل 1.1.7** • [گزارش تجمیعی](../qa/EXOBOX_FINAL_ENGINEERING_REPORT.md)،
[۷۹ پاس Rust](../qa/rust_after.log)، [۲۲۲ پاس Python](../qa/final_python.log)، [نصاب](../../installer/Cinematec-Mac_1.1.7_x64-setup.exe).
مبدأ در تغییر مسیر حفظ می‌شود. برای ورود تازه F2M تنظیم محلی لازم است.
باز کردن Store در حالت نویسنده روی تولید می‌تواند مهاجرت خودکار ایجاد کند. فقط روی نسخهٔ جدا کار کنید.

> تاریخ: ۲۰۲۶-۱۲-۲۰ | مسیر پروژه: `G:\ExoBox\exobox apps 2\orgnizerbox` | Git: ندارد |
> **این فایل را اول بخوانید؛ سپس فقط اسناد مرتبط با تسک را باز کنید.**

## ۱. هویت و هدف

- **EXOBOX / سینماتک مک (Cinematec Organizer)**؛ برنامه دسکتاپ Tauri v2 (Rust + React/TS) برای
  آرشیو/مرتب‌سازی فایل‌های ویدئویی روی چند هارد + موتور کاتالوگ پایتون (`catalog_scraper`) برای
  ساخت کاتالوگ فیلم/سریال از f2m و zard و افزونه‌ها در SQLite.
- نسخه‌ها: `package.json` و `src-tauri/Cargo.toml` = `1.1.7`؛ موتور: `SCRAPER_VERSION="1.1.3"`،
  `SCHEMA_VERSION=5` (در `catalog_scraper/store.py`).
- زبان مستندات: توضیح فارسی؛ شناسه/فایل/تابع/دستور/وضعیت انگلیسی. برچسب‌های شواهد:
  `VERIFIED`, `PARTIALLY VERIFIED`, `REPORTED`, `INFERRED`, `NOT VERIFIED`, `UNKNOWN`, `FAILED`, `BLOCKED`.

## ۲. نیازمندی‌های کسب‌وکار (خلاصه)

1. کاتالوگ کامل و قابل‌جست‌وجو از f2m/zard/HexDL، بدون دانلود فیلم/قسمت (فقط متادیتا/لینک/رسانه کوتاه).
2. لینک‌ها فقط ۴۸۰/۷۲۰؛ ۱۰۸۰ فقط `has_1080`؛ صدا فقط `dubbed_dual`/`hardsub`؛ نسخه یکتا
   `(title_id,audio,season)`.
3. یک اثر = یک عنوان کانونیکال؛ ادغام شواهد‌محور؛ جلوگیری از ادغام remake/نوع/ID متعارض.
4. متادیتای ایمن: رده سنی/هشدار شواهد‌محور با اولویت دستی/تعارض؛ اعتبارسنجی عددی؛ TMDB ≠ IMDb؛
   رفرش ناقص داده معتبر را پاک نکند؛ `completeness`/پرچم‌ها max.
5. رسانه معتبر (WebP/MP4)، تریلر با حفظ رزولوشن و سقف بیت‌ریت، جایگزینی اتمیک/قفل، حالت‌های صریح
   دسترسی/دانلود (قطع درایو/قفل → حفظ ارجاع، بدون حذف/دانلود خودکار).
6. **ایمنی داده:** دیتابیس تولید `D:\DOWNBOX\data\catalog.sqlite3` فقط‌خواندنی؛ هیچ نوشتن/مهاجرت/
   تعمیر/ادغام بدون بکاپ + آزمون کپی + تأیید صریح کاربر. اسرار در مستند/لاگ نیاید.
7. مستندسازی فاز ۴ بخشی دائمی از هر تغییر آینده است.

## ۳. پشته فناوری

Python 3.13.14 + SQLite FTS5/WAL + requests/bs4/lxml/PyYAML/Pillow/jdatetime؛ Node v26.13.0 +
React 19/Vite 8/TS 7/Tailwind 4/Express؛ Rust (Tauri v2، sqlx/sqlite، tokio، reqwest، scraper،
jwalk) با `rust-version 1.77.2` با ابزار GNU 1.100.1؛ ffmpeg/ffprobe 9.0.2 نصب است.

## ۴. معماری و پوشه‌های مهم

- `catalog_scraper/` — موتور: `cli.py` → `runner.py`/`pipeline.py` → `discovery.py`, `auth.py`,
  `http.py`, `parsers/{f2m,zard,common}.py`, `metadata.py`, `age_rating.py`, `people.py`,
  `tmdb.py`, `store.py`, `media.py`, `media_state.py`, `integrity.py`, `plugins.py`, `qa.py`,
  `utils.py`, `sites.yaml`, `tests/`.
- `src-tauri/src/` — `main.rs`/`lib.rs` (ثبت فرمان‌ها)، `commands/*` (~۲۴ ماژول: catalog, media,
  film2media, local_assets, drives, mover, settings, ...)، `db/mod.rs` (`cinematec.db`)،
  `backend_tests.rs`.
- `src/` + `server.ts` — UI React/Express؛ `scripts/` — ممیزی/تعمیر/بنچمارک/مرج/`validate_docs.py`.
- `docs/` — مرجع کامل (از `docs/README.md`). `catalog/` — pilot DB ۵ عنوانی (schema 3).
- `D:\DOWNBOX\data\catalog.sqlite3` — تولید اسکیمای ۴، ۱۶٬۲۱۵ عنوان (+WAL ~84MB).
- `%APPDATA%\com.cinematec.organizer\` — `cinematec.db` (کتابخانه برنامه، جدا) و افزونه HexDL.

## ۵. نقاط ورود

- برنامه: `src-tauri/src/main.rs`/`lib.rs` (`invoke_handler`)؛ UI `src/`.
- موتور: `python -m catalog_scraper ...` (`__main__.py`/`cli.main`).
- ابزارها: `python scripts/audit_duplicates.py`, `audit_media_consistency.py`, `audit_ratings.py`,
  `repair_documentary.py`, `repair_ratings.py`, `merge_catalog_dbs.py`, `bench_phase3.py`,
  `validate_docs.py`.

## ۶. منابع و قواعد استخراج

- **f2m**: `https://www.rayanvand.top`، نیازمند ورود/کپچا + IP ایران؛ پارسر `parsers/f2m.py`.
- **zard**: `https://zardfilm.in`، بدون ورود، نیازمند IP ایران (از IP غیرایرانی 451)؛
  `gateway_quality`: 4=720/3=480/5=1080؛ `parsers/zard.py`.
- **hexdl**: افزونه واردات دستی `scripts/plugins/hexdl_documentary.py` (نسخه AppData)؛
  پرچم مستند و IMDb را اصلاح کرده؛ ۸۸ منبع/۳۵ صفحه غیرعنوان در تولید.
- **TMDB**: `tmdb.enrich_title` فقط فیلد خالی؛ امتیاز در `meta_json.tmdb` نه `imdb_rating`.
- منبع جدید: [SOURCE_INTEGRATION_GUIDE.md](../scrapers/SOURCE_INTEGRATION_GUIDE.md).

## ۷. کارهای تمام‌شده و اصلاحات تأییدشده

- **فاز ۱:** بکاپ سالم تولید (sha256 `b5f71523...`، 416,813,056 B)؛ توضیح اختلاف ۱۲۴ = ۵۲ HexDL-only
  + ۷۲ بدون منبع؛ اصلاح HexDL/Zard/http/stats/migration؛ اسکریپت‌های dry-run؛ ۱۷۰ پاس.
- **فاز ۲:** رده/هشدار (اسکیمای ۵)، اعتبارسنجی عددی، TMDB/IMDb، حفظ `is_documentary`، رد placeholder،
  تست‌های بومی ffmpeg (۱۲ تابع/۱۹ مورد)، ممیزی رسانه؛ ۲۰۵ پاس.
- **فاز ۳:** هویت/ادغام، `completeness` max، لاگ ساخت‌یافته/redaction، حالت‌های `media_state`، قفل
  دانلود، جست‌وجو/ایندکس‌ها، ممیزی تکراری بهینه/سخت‌گیر (تولید: ۱۶٬۲۱۵ عنوان، ۱۷٬۷۶۸ کاندید،
  ۷۷ confirmed/۱۴۸ high/۳٬۹۵۰ ambiguous/۸۵۷ conflicting/۱۲٬۷۳۶ separate، ۲۹۱ گروه ID، FK=0، ۵۸۷s)،
  بنچمارک ۱۶k (ترکیبی ۲۸۷ms vs 26,661ms؛ آمار ۴۴٫۹ms vs 19,036ms؛ فارسی ۱٬۲۰۶ms vs ۱٬۱۵۹ms)؛ ۲۱۶ پاس.
- **فاز ۴:** مستندات کامل `docs/`، باگ‌ها (`EXO-BUG-0001..0021`)، CHANGELOG (`CHG-1001..4004`)،
  `scripts/validate_docs.py`، ممیزی/گزارش فاز ۴.

## ۸. آخرین نتایج واقعی (۲۰۲۶-۱۲-۲۰)

- `python -m pytest catalog_scraper/tests -v --tb=short` → [222 passed in 33.64s](../qa/final_python.log).
- `npx tsc --noEmit` → exit 0 (`docs/qa/phase4_tsc.log`)؛ `compileall` → exit 0.
- `python scripts/validate_docs.py` → نتیجه در [DOCUMENTATION_AUDIT.md](../qa/DOCUMENTATION_AUDIT.md).
- [ساخت و آزمون Windows](../qa/EXOBOX_FINAL_ENGINEERING_REPORT.md). تولید همچنان schema 4 است.

## ۹. نواقص/محدودیت‌های باز

- تولید schema 4 در برابر کد schema 5 (جداول `title_age_ratings`/`content_warnings`/ستون
  `age_rating_status`/ایندکس‌ها نیست) → EXO-BUG-0016.
- داده تاریخی آلوده: ۷٬۰۴۸/۷۷۰ مستند، ۶ خارج بازه، ۲۲ مشکوک، ۳۵ غیرعنوان، ۲۲۹ منبع تکراری؛
  رسانه: ۱ ناموجود، ۷۸ یتیم، ۱۰٬۶۹۱ مشترک (۷۵۶ بین عنوان‌ها)، ۱ عنوان با دو تریلر ok.
- pilot schema 3 و manifest schema 1/نسخه 1.0.0 ناسازگار (EXO-BUG-0017).
- `PRAGMA integrity_check` کامل تولید روی فایل زنده تمام نشد (>۲۲ دقیقه)؛ روی بکاپ/کپی آفلاین
  اجرا شود (EXO-BUG-0021).
- پیش‌فرض‌های F2M حذف شد. چرخش اطلاعات قبلی بر عهدهٔ مالک است.
- تریلرهای قدیمی بازفشرده نشده؛ موتور دانلود جدید/چند-هاردی کاتالوگ به تعویق افتاده؛ جست‌وجوی
  فارسی full scan است.

## ۱۰. تصمیم‌های کلیدی (خلاصه)

SQLite/WAL تک‌دیتابیس؛ شناسه کانونیکال پایدار + ادغام محافظه‌کار؛ سلسله‌مراتب
titles→sources/versions→links؛ شواهد رده/هشدار جدا بدون اولویت جهانی منبع؛ رسانه نسبی/اتمیک؛
سیاست تریلر حفظ رزولوشن (CRF30/CRF32 + سقف 900/1600/2800/4500 kbps)؛ Python engine + پل Rust؛
ممیزی تکراری فقط‌خواندنی؛ حالت‌های صریح دسترسی؛ لاگ ساخت‌یافته؛ ایندکس هدفمند با پذیرش موقت
full scan فارسی؛ مستندسازی اجباری. جزئیات: [ARCHITECTURE_DECISIONS.md](../architecture/ARCHITECTURE_DECISIONS.md).

## ۱۱. ویژگی‌های به تعویق افتاده/خارج از محدوده

موتور دانلود جدید، توزیع چند-هاردی کاتالوگ، UI تبلت، Telegram، بازطراحی/تغییر فریم‌ورک،
بازفشرده‌سازی انبوه تریلرهای قدیمی، بهینه‌سازی FTS فارسی (PLANNED)، پرووننس کامل IMDb/فصل.

## ۱۲. دستورهای تست/عملیاتی

```bash
python -m pytest catalog_scraper/tests -q
npx tsc --noEmit && npm run lint
python -m compileall -q catalog_scraper scripts/audit_duplicates.py scripts/bench_phase3.py
python scripts/validate_docs.py
python -m catalog_scraper --help
python scripts/audit_media_consistency.py   # فقط‌خواندنی
# Windows GNU مطابق WINDOWS_ENVIRONMENT.md
```

## ۱۳. پشتیبان‌گیری

بکاپ بومی SQLite (`sqlite3.Connection.backup`) از تولید (نه کپی خام در حین WAL)؛ اجرای
`PRAGMA integrity_check; PRAGMA foreign_key_check;` روی بکاپ؛ ثبت sha256/اندازه؛ بکاپ موجود فاز ۱:
`docs/qa/backups/catalog_prod_before_phase1_20261220-100003.sqlite3` (416,813,056 B، سالم). روش و بازیابی:
[DATABASE_BACKUP_AND_RESTORE.md](../database/DATABASE_BACKUP_AND_RESTORE.md).

## ۱۴. کارهای بعدی اولویت‌دار

1. تأیید کاربر → بکاپ تازه → آزمون مهاجرت روی کپی → مهاجرت تولید ۴→۵ → تعمیر/بازبینی خشک و
   کنترل‌شده داده (TASK-001..006).
2. بررسی تعاملی UI و مسیرهای واقعی با پروفایل ایزوله (TASK-008).
3. تست زنده منابع روی IP ایران (TASK-009).
4. تغییر اطلاعات قدیمی حساب توسط مالک (TASK-010).
5. بازبینی تکراری‌ها/رسانه/بهینه‌سازی فارسی/پرووننس (TASK-011..017).
فهرست کامل: [EXOBOX_AUTONOMOUS_TASK_QUEUE.md](../qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md) و
[NEXT_ACTIONS.md](NEXT_ACTIONS.md).

## ۱۵. دستورالعمل ادامه/بازیابی

1. این فایل را بخوان؛ سپس [EXOBOX_CURRENT_STATE.md](../qa/EXOBOX_CURRENT_STATE.md) و
   [RESUME_INSTRUCTIONS.md](RESUME_INSTRUCTIONS.md).
2. هرگز روی دیتابیس تولید/پایلوت نباید بنویسد مگر با بکاپ + آزمون کپی + تأیید صریح کاربر.
3. قبل از تغییر: تست فعلی (`pytest`) و بررسی `cargo`/ffmpeg؛ بعد از تغییر: تست/تایپ‌چک/کامپایل و
   `validate_docs.py`؛ به‌روزرسانی `BUG_REGISTER`, `CHANGELOG`, `TEST_RESULTS`, `CURRENT_STATE`,
   `TASK_QUEUE`, `NEXT_ACTIONS`.
4. اسرار (کوکی/گذرواژه/کلید) را نخوان/چاپ/مستند نکن؛ `.env*` و `state/` حساس‌اند.
