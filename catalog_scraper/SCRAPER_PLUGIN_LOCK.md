# قرارداد قفل‌شده‌ی افزونه و موتور (Scraper Plugin Lock)

این فایل قرارداد پایدار بین موتور `catalog_scraper` و افزونه‌های اسکرپر است.
هر تغییر در این قرارداد باید نسخه‌ی `SCRAPER_VERSION` و بخش «تغییرات» را به‌روز کند.

## ۱. مسیر داده (Portable Storage)

- همه‌ی داده‌های کاتالوگ در یک پوشه‌ی ریشه‌ی قابل تنظیم ذخیره می‌شوند (پیش‌فرض `%APPDATA%\com.cinematec.organizer\catalog`).
- ساختار داخل این پوشه ثابت است:
  - `catalog.sqlite3` — پایگاه‌داده
  - `media/posters/{asset_id}.webp`
  - `media/banners/{asset_id}.webp`
  - `media/people/{asset_id}.webp`
  - `media/trailers/{title_id}.mp4`
  - `catalog.jsonl`، `manifest.json`، `report.json`، `INTEGRATION.md`
- **هر مسیر فایل در دیتابیس نسبی است** (مثل `media/posters/xxx.webp`) و فقط نسبت به همین ریشه معنا دارد.
  جابه‌جایی کل پوشه به درایو دیگر و انتخاب ریشه‌ی جدید در تنظیمات، بدون تغییر دیتابیس کافی است.

## ۲. افزونه

- فایل‌های مجاز: `.py`، `.yaml`، `.yml`، `.json` در پوشه‌ی `scrapers` برنامه (یا `--plugins-dir`).
- کلید افزونه: `^[a-z][a-z0-9_]{1,30}$`، یکتا و غیر از `f2m` و `zard`.
- افزونه‌ی پایتونی باید `PLUGIN = {...}` و `parse_detail(html, url, base_url)` داشته باشد.
- `parse_detail` باید دیکشنری استاندارد راهنمای `SCRAPER_PLUGIN_GUIDE.md` را برگرداند.
- فیلدهای مشتق‌شده (`media_type`، `is_animation`، `animation_type`، `is_anime`، `anime_type`،
  `is_iranian`، `genres` نرمال‌شده، `countries` استاندارد، `plot_fa`) به‌صورت خودکار توسط
  `catalog_scraper/metadata.py` روی خروجی هر افزونه اعمال می‌شوند؛ افزونه لازم نیست آن‌ها را بسازد.

## ۳. اسکیمای دیتابیس

- نسخه‌ی فعلی اسکیما: **3** (به‌روزرسانی خودکار و بدون حذف داده در `Store._migrate`).
- ستون‌های کلیدی توصیه‌گر: `type`/`media_type`، `is_animation`/`animation_type`،
  `is_anime`/`anime_type`، `is_iranian`، `year`، `imdb_rating`، `genres`، `countries`،
  `directors`، `writers`، `synopsis_full`/`plot_fa`، `has_dub`، `has_sub`، `has_hardsub`،
  `audio_langs`، `subtitle_langs`.
- جدول‌های اجباری: `titles`، `people`، `title_people`، `assets`، `trailers`، `sources`،
  `versions`، `links`، `subtitles`، `items_state`، `site_counters`، `meta`، `titles_fts`.

## ۴. هویت افراد (Canonical Entity)

- هر شخص یک `people.id` یکتا دارد و نام فارسی، انگلیسی و نام‌های جایگزین در ستون `aliases` (JSON) نگه داشته می‌شوند.
- هنگام ثبت، ابتدا با `name_en_norm`، سپس با نام فارسی و سپس با `aliases` جستجو می‌شود تا رکورد تکراری ساخته نشود.
- ادغام دستی دو شخص، ردیف‌های `title_people` و `aliases` را به رکورد اصلی منتقل می‌کند.

## ۵. وضعیت رسانه

- وضعیت هر تصویر/تریلر فقط پس از بررسی سلامت فایل (حجم > ۰ و باز شدن معتبر تصویر/ویدیو) `ok` می‌شود.
- هر ردیف `pending`/`failed` با اجرای «ترمیم» دوباره دانلود می‌شود و آثار ایرانی اولویت اول هستند.
