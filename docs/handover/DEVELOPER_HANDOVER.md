# تحویل به توسعه‌دهنده EXOBOX

## ۱. از کجا شروع کنیم

1. [AI_HANDOVER.md](AI_HANDOVER.md) (خلاصه کامل و سریع).
2. [PROJECT_OVERVIEW.md](../project/PROJECT_OVERVIEW.md) و [SYSTEM_ARCHITECTURE.md](../architecture/SYSTEM_ARCHITECTURE.md).
3. [DATABASE_OVERVIEW.md](../database/DATABASE_OVERVIEW.md) و [DATABASE_SCHEMA.md](../database/DATABASE_SCHEMA.md).
4. [BUG_REGISTER.md](../qa/BUG_REGISTER.md) و [KNOWN_ISSUES.md](../qa/KNOWN_ISSUES.md).
5. [NEXT_ACTIONS.md](NEXT_ACTIONS.md).

## ۲. وضعیت واقعی پروژه

- **موتور پایتون:** بالغ و تست‌شده؛ ۲۱۶ تست پاس در ۲۴٫۷۶s (اجرای فاز ۴). اسکیما ۵ در کد.
- **تولید:** `D:\DOWNBOX\data\catalog.sqlite3` (schema 4، ۱۶٬۲۱۵ عنوان) دست‌نخورده؛ هر تغییر
  ساختاری/داده‌ای نیازمند بکاپ + آزمون روی کپی + تأیید صریح کاربر است.
- [آزمون‌ها و نسخهٔ دسکتاپ](../qa/EXOBOX_FINAL_ENGINEERING_REPORT.md) با GNU. تأیید کامل رابط باز است.
- **منابع زنده:** Zard از IP غیرایرانی 451 می‌دهد؛ F2M/HexDL/TMDB زنده تست نشده‌اند.

## ۳. محیط و ابزار

- Windows + Git Bash (`MINGW64_NT...`)؛ مسیر پروژه فضای خالی دارد → نقل‌قول مسیرها.
- Python 3.13.14، Node v26.13.0، ffmpeg/ffprobe 9.0.2؛ تنظیمات [Rust GNU](../development/WINDOWS_ENVIRONMENT.md).
- برای PowerShell از فایل `.ps1` با `-File` استفاده کنید؛ سوییچ‌های `/` در Git Bash را با
  `MSYS2_ARG_CONV_EXCL='*'` یا فایل اجرا کنید.
- هیچ Git repository وجود ندارد؛ تغییرات را با بکاپ/نسخه زمان‌دار مدیریت کنید.
- راهنمای کامل: [WINDOWS_ENVIRONMENT.md](../development/WINDOWS_ENVIRONMENT.md) و
  [DEVELOPMENT_SETUP.md](../development/DEVELOPMENT_SETUP.md).

## ۴. قواعد غیرقابل‌مذاکره

1. **هرگز روی تولید یا `catalog/catalog.sqlite3` تست/مهاجرت/تعمیر/ادغام اجرا نکنید.**
2. **بکاپ بومی SQLite** قبل از هر نوشتن؛ `integrity_check`/`foreign_key_check` روی بکاپ.
3. **تفکیک شواهد:** هر ادعا/عدد در مستندات باید منبع/برچسب `VERIFIED`/`REPORTED`/... داشته باشد؛
   نتیجه تست skip/اجرا‌نشده را پاس گزارش نکنید.
4. **اسرار:** `state/cookies_*.json`, `.env`, کلیدها را در کد/لاگ/مستند/تست قرار ندهید. مقادیر
   پیش‌فرض `config.py`/`.env.example` را افشا نکنید (EXO-BUG-0020).
5. **مستندسازی بخشی از تغییر است:** پس از هر تغییر: `BUG_REGISTER`, `CHANGELOG`, `TEST_RESULTS`,
   `CURRENT_STATE`, `TASK_QUEUE`, `NEXT_ACTIONS` و اسناد فنی مرتبط؛ `python scripts/validate_docs.py`.
6. خارج از محدوده فعلی: بازطراحی UI/فریم‌ورک، موتور دانلود جدید، توزیع چند-هاردی کاتالوگ،
   بازفشرده‌سازی انبوه تریلرهای قدیمی بدون تصمیم کاربر.

## ۵. نقشه کد و مسئولیت‌ها

- **ورود CLI:** `catalog_scraper/cli.py` → `runner.py` (چرخه/ذخیره/خروجی) و `pipeline.py`
  (workerهای موازی/TMDB/رسانه).
- **پیکربندی:** `config.py`, `sites.yaml`, `.env.example`.
- **کشف/ورود/HTTP:** `discovery.py`, `auth.py`, `http.py`.
- **پارس:** `parsers/f2m.py`, `parsers/zard.py`, `parsers/common.py`, افزونه‌ها در `plugins.py`.
- **متادیتا:** `metadata.py`, `age_rating.py`, `people.py`, `tmdb.py`.
- **دیتابیس:** `store.py` (اسکیما ۵، upsert، هویت/ادغام، جست‌وجو، آمار، صف، خطا، export) + `media_state.py`.
- **رسانه:** `media.py`, `integrity.py`, `media_state.py`.
- **گزارش/ابزار:** `qa.py`, `matchdoc.py`, `utils.py`, `scripts/*`.
- **دسکتاپ:** `src-tauri/src/lib.rs` + `commands/*`؛ `db/mod.rs`؛ تست‌های `backend_tests.rs`.
- جزئیات هر ماژول: [MODULE_REFERENCE.md](../architecture/MODULE_REFERENCE.md).

## ۶. چرخه کار پیشنهادی

```bash
# 1) بررسی محیط و تست خط پایه
python --version; node --version; ffmpeg -version | head -1; cargo --version
python -m pytest catalog_scraper/tests -q

# 2) توسعه با DB/مسیر موقت (هرگز تولید)
export CATALOG_DIR=/tmp/exo-test-catalog STATE_DIR=/tmp/exo-test-state

# 3) بررسی‌ها
npx tsc --noEmit
python -m compileall -q catalog_scraper scripts/audit_duplicates.py scripts/bench_phase3.py
python scripts/validate_docs.py
```

- تست رگرسیون هر باگ را در `test_phaseN_regressions.py` یا فایل حوزه‌ای اضافه کنید؛ شناسه
  `<file>::<function>` را در `BUG_REGISTER.md`/`REGRESSION_TESTS.md` ثبت کنید.
- برای تغییر اسکیما: `SCHEMA_VERSION` را افزایش دهید، مهاجرت افزایشی/تراکنشی در `Store._migrate`
  بنویسید و تست v قدیمی→جدید + رد نسخه جدیدتر + rollback اضافه کنید.
- برای منبع جدید: [SOURCE_INTEGRATION_GUIDE.md](../scrapers/SOURCE_INTEGRATION_GUIDE.md).

## ۷. کارهای فوری بعدی

1. هماهنگی با کاربر برای بکاپ/مهاجرت schema 4→5 و تعمیر داده تاریخی (TASK-001..006).
2. بررسی UI در پروفایل ایزوله (TASK-008).
3. تست زنده منابع روی IP ایران (TASK-009).
4. رفع امنیتی اعتبارنامه‌ها (TASK-010).
5. بازبینی تکراری‌ها/رسانه؛ بهینه‌سازی جست‌وجوی فارسی و پرووننس (TASK-011..017).

جزئیات/معیار پذیرش: [EXOBOX_AUTONOMOUS_TASK_QUEUE.md](../qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md) و
[NEXT_ACTIONS.md](NEXT_ACTIONS.md).
