# راهنمای افزودن منبع جدید (Source Integration Guide)

مرجع اصلی: `catalog_scraper/SCRAPER_PLUGIN_GUIDE.md` (موجود در پروژه) و `catalog_scraper/plugins.py`.
افزونه‌ها از پوشه پلاگین‌های `Settings` (و `scripts/plugins/` در پروژه) بارگذاری می‌شوند.

## انواع افزونه

`plugins.load_plugins` فرمت‌های `.py`، `.yaml`، `.yml` و `.json` را می‌پذیرد:

1. **اعلانی (Declarative)**: YAML/JSON با متادیتای سایت و قواعد استخراج (با `_build_declarative_parser`،
   `_site_config_from_meta`, `_extract`, `_apply_regex`).
2. **Python**: فایل `.py` با توابع `parse_detail`, در صورت نیاز `parse_listing` و `parse_next_page`
   که یک `LoadedPlugin` می‌سازد (`_load_python`, `_validate_meta`).

## گام‌های افزودن منبع

1. **تعریف سایت**: در `sites.yaml` (یا متادیتای افزونه) کلید یکتا، `base_url`، دامنه‌های alias،
   `requires_login`/`requires_iran_ip`، `login_url`/`profile_url`، `listing_pages`/`sitemap_url`،
   الگوهای `item_path_regex`/`skip_path_regex`، صفحه‌بندی و `gateway_quality` را مشخص کنید.
2. **پارسر**: در `catalog_scraper/parsers/<site>.py` یا افزونه Python، تابع `parse_detail(html, url, ...)`
   را پیاده کنید و خروجی سازگار با `Runner._persist_rows` برگردانید: `title_fa`, `title_en`, `year`,
   `type`, `genres`, `countries`, `languages`, `imdb_id`, `imdb_rating`, `story`, `versions`,
   `links`, `assets`, `trailers`, `subtitles`, `cast`/`crew` (کلیدهای واقعی را از
   `parsers/f2m.py`/`zard.py` و تست‌ها تأیید کنید).
3. **قواعد محصول**: کیفیت فقط ۴۸۰/۷۲۰ به `links`؛ ۱۰۸۰ فقط `has_1080`؛ صدا فقط `dubbed_dual`/
   `hardsub`؛ هیچ دانلود فیلم/قسمت؛ مسیر رسانه نسبی؛ متادیتای خالی داده معتبر را پاک نکند.
4. **ثبت/اعتبارسنجی**: `python -m catalog_scraper plugins` (خروجی `OK`/`ERROR`)؛ افزونه نامعتبر
   باید پیام روشن بدهد و بارگذاری منابع دیگر را متوقف نکند.
5. **تست**: fixture HTML و تست‌های `test_plugins.py` و تست E2E؛ حداقل تست‌های:
   - پارس صفحه معتبر/ناقص/غیرعنوان؛
   - کیفیت/نسخه/لینک؛
   - عدم ذخیره لینک ۱۰۸۰؛
   - خطای 451 منبع فقط خودش را متوقف کند؛
   - idempotent بودن ورود مجدد.
6. **اعتبارنامه‌ها**: هرگز مقدار واقعی را در کد/مستند/تست ننویسید؛ از متغیر محیطی/فایل `state/`
   استفاده کنید و مقادیر نمونه را در `.env.example` به‌صورت placeholder بگذارید.
7. **مستندسازی**: یک فایل `docs/scrapers/<NAME>.md` با ساختار `HEXDL.md`/`FILM2MEDIA.md` بسازید و
   در `docs/README.md` و `docs/qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md` ثبت کنید.

## قرارداد خطا و صف

- خطاهای موقت (`http.classify_error`: timeout/429/5xx) → `requeue` تا `max_item_attempts`.
- `Blocked`/`GeoBlocked` → توقف همان منبع تا رفع؛ `AuthExpired` → `ensure_login` مجدد.
- هر خطا در `errors` با `stage`/`site`/`url`/`message`/`kind`/`status` ثبت شود؛ پیام نباید کوکی/
  گذرواژه داشته باشد.
- `Runner._duplicate_of_other_site` و `Store.find_title` از ورود دوباره عنوان در منبع دوم جلوگیری
  می‌کنند؛ شواهد متعارض به `review_queue` می‌رود.

## ضدالگوها

- استفاده از انتخابگرهای شکننده بدون `parse_health`؛ ذخیره مقدار صفر برای امتیاز ناموجود؛ نسبت دادن
  امتیاز سایت به `imdb_rating`؛ نوشتن مستقیم SQL بدون `Store`؛ حذف خودکار داده در صورت خطا؛
  ذخیره URL با alias غیرکانونیکال (از `SiteConfig.canonical`/`normalize_url` استفاده کنید).

## تست‌های مرتبط

`test_plugins.py` (بارگذاری/اعتبارسنجی/پارس اعلانی)، `test_guard.py`، `test_phase3_e2e.py`،
`test_phase3_mission_scenario.py` و تست‌های `test_451*`. فهرست کامل در
[TESTING_GUIDE.md](../qa/TESTING_GUIDE.md).
