# پیکربندی EXOBOX

پیکربندی موتور در `catalog_scraper/config.py` (`Settings`, `SiteConfig`) و `sites.yaml` تعریف شده است.
هیچ مسیر/محدودیتی در ماژول‌های دیگر hard-code نمی‌شود. مقادیر حساس در این سند نقل نمی‌شوند.

## ۱. متغیرهای محیطی شناسایی‌شده (`Settings.from_env` — `VERIFIED` از کد)

| متغیر | معنا / پیش‌فرض در کد |
|---|---|
| `CATALOG_ROOT` | ریشه پروژه (پیش‌فرض `PROJECT_ROOT`) |
| `CATALOG_DIR` | پوشه کاتالوگ/دیتابیس/رسانه (پیش‌فرض `<root>/catalog`) |
| `STATE_DIR` | پوشه وضعیت/کوکی/لاگ (پیش‌فرض `<root>/state`) |
| `CATALOG_SITES` | مسیر `sites.yaml` (پیش‌فرض `catalog_scraper/sites.yaml`) |
| `FILM2MEDIA_USERNAME`, `FILM2MEDIA_PASSWORD` (نام‌های قدیمی `F2M_USERNAME`/`F2M_PASSWORD` هم پذیرفته می‌شوند) | اعتبارنامه Film2Media با پیش‌فرض خالی |
| `CATALOG_DELAY_MIN`, `CATALOG_DELAY_MAX` | تأخیر بین درخواست‌ها (پیش‌فرض 1.2 / 2.8 ثانیه) |
| `CATALOG_MAX_RETRIES` | حداکثر تلاش HTTP (پیش‌فرض 4) |
| `CATALOG_TIMEOUT` | timeout درخواست (پیش‌فرض 40 ثانیه) |
| `CATALOG_PROXY` | پراکسی HTTP عمومی (اختیاری) |
| `CATALOG_TMDB_PROXY` | پراکسی مخصوص TMDB/تریلرهای embed |
| `TMDB_API_KEY` | کلید TMDB (اختیاری؛ بدون آن غنی‌سازی TMDB انجام نمی‌شود) |
| `YTDLP_PATH` | مسیر باینری yt-dlp (اختیاری) |
| `FFMPEG_BIN`, `FFPROBE_BIN` | مسیر ffmpeg/ffprobe (پیش‌فرض `ffmpeg`/`ffprobe` در PATH) |
| `CATALOG_VERBOSE` | لاگ پرجزئیات (بولی) |
| `CATALOG_CAPTCHA_NOTIFY` | اعلان/صدا هنگام نیاز به کپچا (بولی؛ پیش‌فرض true) |

- فایل `.env` در ریشه/پکیج به‌صورت محلی بارگذاری می‌شود (`.gitignore` فایل‌های `.env*` را به‌جز
  `.env.example` نادیده می‌گیرد).
- مقادیر ورود در کد و نمونه خالی هستند. اطلاعات حساب فقط در محیط محلی نگه‌داری شود.

## ۲. فیلدهای `Settings` (پیش‌فرض‌ها — `VERIFIED` از کد)

- **مسیرها:** `root`, `catalog_dir`, `state_dir`, `sites_file`, `plugins_dir`؛ خواص `db_path`
  (`<catalog>/catalog.sqlite3`), `catalog`, `state`, `media_dir`, `media_subdir`, `log_path`,
  `cookies_path`, `captcha_path`.
- **سایت‌ها:** `sites` (دیکشنری `SiteConfig`), `only_sites`.
- **HTTP:** `delay_min=1.2`, `delay_max=2.8`, `max_retries=4`, `timeout=40.0`, `user_agent`
  (Chrome 131 روی ویندوز), `proxy`.
- **محدودیت کراول:** `max_pages=0` (همه)، `per_site=0`, `since_hours=0`, `budget_hours=0`,
  `max_items=0`, `fetch_batch=100`, `max_item_attempts=3`, `continuous=False`,
  `cycle_sleep_s=15`, `cycle_images=0`, `cycle_trailers=0`, `fetch_workers=1`,
  `image_workers=8`, `trailer_workers=4`, `lease_seconds=900`, `metadata_only=False`.
- **رسانه/TMDB:** `skip_trailers=False`, `trailers_movies_only=False`, `fetch_srt=False`,
  `allow_ytdlp=False`, `ytdlp_bin=""`, `tmdb_api_key=""`, `tmdb_proxy=""`, `tmdb_enabled=True`,
  `trailer_max_mb=300`, `trailer_max_duration_s=300`, `trailer_target_mb=8`,
  `ffmpeg_bin="ffmpeg"`, `ffprobe_bin="ffprobe"`.
- **متفرقه:** `save_html=False`, `verbose=False`, `captcha_retries=5`, `captcha_mode="local"`,
  `captcha_timeout=300.0`, `captcha_open=True`, `captcha_notify=True`, `dry_run=False`,
  `refresh_title_id=""`, `refresh_url=""`.

## ۳. `sites.yaml` (`VERIFIED`)

کلیدهای `f2m` و `zard` با فیلدهای `SiteConfig`: `label`, `base_url`, `aliases`,
`requires_login`, `requires_iran_ip`, `login_url`, `profile_url`, `listing_pages`, `pagination`,
`persons_listing`, `item_path_regex`, `skip_path_regex`, `gateway_quality`, `trailer_search`,
`sitemap_url`, `counters`.
- `SiteConfig.canonical(url)` دامنه‌های alias را به base فعلی نگاشت می‌کند.
- `gateway_quality` زرد: `4=720`, `3=480`, `5=1080` (۱۰۸۰ به لینک تبدیل نمی‌شود).
- `counters` فقط آمار است؛ مقدار `anime: 124` ارتباطی با اختلاف ۱۲۴ عنوانی ندارد.

## ۴. پیکربندی برنامه دسکتاپ

- تنظیمات برنامه در `settings.json`/پایگاه‌داده `cinematec.db` (AppData) و در `src-tauri` مدیریت
  می‌شود؛ `storage_dir` تولید به `D:\DOWNBOX\data` اشاره می‌کند (`REPORTED`).
- کلید `desktop` در `package.json` (`tauri.conf.json`) شناسه برنامه را `com.cinematec.organizer`
  تعیین می‌کند (`REPORTED` از مسیر AppData و فایل config؛ جزئیات دقیق برای بیلد `NOT VERIFIED`).
- متغیرهای `.env.example` ریشه (مثل `GEMINI_API_KEY`/`APP_URL`) مربوط به بخش وب/AI Studio هستند و
  در موتور کاتالوگ استفاده نمی‌شوند.

## ۵. اولویت و اعتبارسنجی

- مقدار پیش‌فرض → `.env`/محیط → `sites.yaml` → آرگومان‌های CLI (`Settings.apply_cli`).
- مقادیر نامعتبر بولی/عدد به پیش‌فرض برمی‌گردند (`_bool`, `_int`, `_float`)؛ خطای پیکربندی جدی
  `ConfigError` می‌دهد.
- برای تست‌ها، `CATALOG_DIR`/`STATE_DIR` موقت تنظیم کنید تا هرگز به مسیر تولید اشاره نکند.


## ورود پس از بازبینی امنیتی

مقادیر پیش‌فرض حذف شدند. برای ورود تازه، `FILM2MEDIA_USERNAME` و `FILM2MEDIA_PASSWORD` را در محیط فرایند یا فایل محلی
`catalog_scraper/.env` قرار دهید. اولویت بارگذاری با محیط، سپس فایل ریشه و سپس فایل بسته است.
برای فایل‌ها `python-dotenv` لازم است. نشست معتبر همچنان قابل استفاده است. بدون اطلاعات لازم،
`FatalLoginError` پیش از درخواست کپچا صادر می‌شود. در صورت استفاده از مقادیر قدیمی، مالک حساب باید آن‌ها را تغییر دهد.
