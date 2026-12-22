# ساختار پروژه EXOBOX

مسیر ریشه در رایانه اصلی: `G:\ExoBox\exobox apps 2\orgnizerbox` (بدون Git). درخت زیر از فایل‌های
واقعی همین مسیر استخراج شده است.

```text
.
├── README.md                     # معرفی کلی و دستورهای سریع (ریشه)
├── ARCHITECTURE.md               # معماری قدیمی/کلی برنامه و کاتالوگ
├── CHANGELOG.md                  # تاریخچه قدیمی فازهای ۱ تا ۱۶ (REPORTED)
├── DESKTOP.md                    # مستندات دسکتاپ، بیلد و فرمان‌ها
├── TAURI_RUST_BACKEND.md         # معماری بک‌اند Rust/Tauri
├── package.json / package-lock.json
├── tsconfig.json / vite.config.ts / index.html
├── server.ts                     # سرور توسعه/وب Express
├── metadata.json
├── .env.example                  # نمونه متغیرهای محیطی وب (بدون مقدار واقعی)
├── src/                          # رابط React/TypeScript
├── src-tauri/                    # برنامه Tauri/Rust
│   ├── Cargo.toml / Cargo.lock / build.rs / tauri.conf.json
│   ├── capabilities/default.json
│   ├── icons/
│   └── src/
│       ├── main.rs, lib.rs       # نقطه ورود و ثبت invoke_handler
│       ├── state.rs, models.rs, fsutil.rs
│       ├── backend_tests.rs      # تست‌های Rust (اجرا نشده)
│       ├── db/mod.rs
│       └── commands/             # catalog, media, film2media, local_assets, drives, mover, ...
├── catalog_scraper/              # موتور کاتالوگ پایتون (اصلی)
│   ├── __main__.py, cli.py       # نقطه ورود CLI
│   ├── config.py, sites.yaml     # پیکربندی و تعریف منابع
│   ├── http.py, auth.py          # HTTP، کپچا/ورود، تشخیص بلاک/451
│   ├── discovery.py              # sitemap/لیست‌ها/صف
│   ├── parsers/                  # common.py, f2m.py, zard.py
│   ├── store.py                  # اسکیما ۵، upsert، هویت/ادغام، جست‌وجو، مهاجرت
│   ├── runner.py                 # چرخه کامل، ذخیره اتمیک، صف، رسانه، خروجی
│   ├── pipeline.py               # اجرای موازی workerها و workers رسانه
│   ├── metadata.py, age_rating.py, people.py, tmdb.py
│   ├── media.py, media_state.py, integrity.py
│   ├── plugins.py                # افزونه‌های اسکرپر
│   ├── qa.py, matchdoc.py, utils.py
│   ├── requirements.txt
│   ├── README.md, SELECTORS.md, SCRAPER_PLUGIN_GUIDE.md, SCRAPER_PLUGIN_LOCK.md
│   ├── .env.example              # الگوی تنظیمات (دارای مقادیر پیش‌فرض حساس؛ در مستندات تکرار نشد)
│   └── tests/                    # تست‌های pytest + fixtures
├── scripts/                      # ابزارهای مهندسی و یک‌بارمصرف
│   ├── audit_duplicates.py, bench_phase3.py, audit_media_consistency.py
│   ├── audit_ratings.py, repair_ratings.py, repair_documentary.py
│   ├── merge_catalog_dbs.py, validate_docs.py (فاز ۴)
│   ├── plugins/hexdl_documentary.py
│   └── debug/discover/inspect/probe scripts
├── scraper/                      # اسکرپر قدیمی Film2Media (دستی/قدیمی)
├── extension/                    # افزونه مرورگر
├── installer/                    # نصب‌کننده‌های ساخته‌شده
├── catalog/                      # خروجی pilot داخل پروژه (اسکیمای ۳، ۵ عنوان)
├── state/                        # وضعیت/کوکی/آخرین اجرا (حساس؛ محتوای آن در مستندات نیست)
├── dist/                         # خروجی build وب
├── public/
├── docs/                         # مستندات دائمی فاز ۴ و گزارش‌های QA
│   ├── README.md                 # فهرست مرکزی
│   ├── project/, architecture/, database/, scrapers/, metadata/, media/, development/, qa/, history/, handover/
│   └── qa/backups/               # بکاپ‌های SQLite و پلاگین اصلی
└── node_modules/
```

## نکات مهم ساختار

- **دیتابیس تولید داخل پروژه نیست:** در `D:\DOWNBOX\data\catalog.sqlite3` قرار دارد و با
  `settings.json`/`storage_dir` برنامه به آن اشاره می‌شود. `catalog/catalog.sqlite3` فقط پایگاه‌داده
  pilot قدیمی (۵ عنوان) است.
- **افزونه نصب‌شده HexDL:** نسخه اجرایی در AppData برنامه
  (`%APPDATA%\com.cinematec.organizer\scrapers\hexdl_documentary (1).py`) قرار دارد؛ کپی قابل ردیابی
  پروژه `scripts/plugins/hexdl_documentary.py` است. نسخه اصلی در `docs/qa/backups/` بکاپ شده است.
- **فایل‌های حساس:** `state/cookies_*.json`، `state/last_run.json` و `.env` احتمالی نباید وارد مستندات
  یا مخزن عمومی شوند؛ `.gitignore` الگوهای `.env*` (به‌جز `.env.example`) را نادیده می‌گیرد.
- **تست‌ها و fixtures:** `catalog_scraper/tests/fixtures/` شامل HTML واقعی/مصنوعی برای f2m، zard و
  پلاگین‌هاست. تست‌های بومی به `ffmpeg`/`ffprobe` و برخی تست‌ها به ویندوز وابسته‌اند.
