# راهنمای کامل اسکرپر و افزونه‌ها (سینماتک مک)

این فایل دو کار انجام می‌دهد:

1. می‌گوید موتور اسکرپر چه چیزی و کجا ذخیره می‌کند (دیتابیس، پوستر، بنر، تریلر، زیرنویس).
2. می‌گوید چطور برای هر وب‌سایت جدید یک اسکرپر بنویسید و به‌صورت افزونه وارد برنامه کنید: با تشخیص دقیق دوبله/زیرنویس، نوع اثر (سینمایی یا سریال) و کل داده‌های متنی.

---

## ۱. داده‌ها کجا ذخیره می‌شوند؟

همه‌چیز در پوشه‌ی داده‌ی برنامه است. در ویندوز:

```text
%APPDATA%\com.cinematec.organizer\
├── cinematec.db                  # پایگاه‌داده اصلی خود برنامه (آرشیو شما)
├── catalog\                      # خروجی موتور کاتالوگ
│   ├── catalog.sqlite3           # ★ دیتابیس اصلی کاتالوگ (همه متادیتا و لینک‌ها)
│   ├── catalog.jsonl             # یک خط JSON برای هر عنوان
│   ├── manifest.json             # آمار، نسخه اسکیما، وضعیت صف
│   ├── report.json               # گزارش پوشش و خطاها
│   ├── INTEGRATION.md            # راهنمای اتصال و کوئری‌های آماده
│   ├── catalog_run.log           # خروجی آخرین اجرای ایندکس از داخل برنامه
│   └── media\
│       ├── posters\{asset_id}.webp    # ★ پوسترها (WebP، حداکثر 600×900)
│       ├── banners\{asset_id}.webp    # ★ بنرها (WebP، حداکثر 1280×720)
│       ├── people\{asset_id}.webp     # عکس بازیگران
│       └── trailers\{title_id}.mp4    # ★ تریلرهای فشرده (≤ ۸ مگابایت)
├── state\                        # وضعیت موتور
│   ├── catalog_status.json       # وضعیت زنده (state, site, pid, progress, stats)
│   ├── cookies_f2m.json          # کوکی ورود فیلم‌۲مدیا
│   ├── logs\catalog.log          # لاگ کامل موتور
│   └── captcha\                  # تصویر و کد کپچا بین برنامه و موتور
└── scrapers\                     # ★ افزونه‌های اسکرپر که دستی وارد می‌کنید
    ├── my_site.yaml
    └── another_site.py
```

> مسیر فایل‌های رسانه در دیتابیس **نسبی** است (مثل `media/posters/xxx.webp`) تا پوشه‌ی `catalog` قابل جابه‌جایی باشد. برنامه هنگام همگام‌سازی، مسیر مطلق را در جدول `f2m_items` می‌گذارد (`poster_path`، `backdrop_path`، `trailer_path`).

### جدول‌های `catalog.sqlite3`

| جدول | محتوا |
|---|---|
| `titles` | یک ردیف برای هر اثر: نوع (`movie`/`series`)، عنوان فارسی/انگلیسی/نام‌های دیگر، سال، کشور، زبان، ژانر، امتیاز IMDb، شناسه IMDb/TMDB، مدت، خلاصه کوتاه/کامل، کارگردان، نویسنده، استودیو، بودجه/فروش، امتیاز کاربران، وضعیت (پخش‌شده/در حال پخش/به‌زودی)، فصل/قسمت آخر، پرچم‌های دوبله/زیرنویس/دو‌زبانه/بدون‌حذف/۱۰۸۰، `audio_langs`، `subtitle_langs` و **`meta_json`** (کل داده‌ی متنی استخراج‌شده) |
| `sources` | برای هر اثر، هر سایتی که آن را دارد یک ردیف: `site`، `url`، `slug`، `parser_version` |
| `versions` | نسخه‌های دانلود: `audio` (`dubbed_dual` = دوبله/دو‌زبانه، `hardsub` = زیرنویس چسبیده)، برچسب، فصل، تعداد قسمت، کیفیت، انکودر، میانگین حجم |
| `links` | لینک‌های دانلود ۴۸۰/۷۲۰: فصل، قسمت، کیفیت، URL، هاست، پسوند، `filename_norm`، حجم |
| `people` / `title_people` | بازیگران، کارگردانان، نویسندگان با نقش و ترتیب تیتراژ |
| `assets` | پوستر/بنر/عکس بازیگر: `kind`، `source_url`، `file_path`، ابعاد، فرمت، حجم، `status` |
| `trailers` | تریلرها: `source_url`، `kind` (`direct`/`youtube`/`aparat`/`embed`)، `file_path`، مدت، حجم، `status` |
| `subtitles` | فایل‌ها/لینک‌های زیرنویس: `lang`، `url`، `local_path` |
| `items_state` | صف هر سایت: `site`، `url`، `kind`، `status` (`discovered`/`parsed`/`failed`/`duplicate`)، `attempts`، `reason` |
| `site_counters` | شمارنده‌های اعلامی خود سایت‌ها |
| `review_queue` | موارد مشکوک ادغام |
| `titles_fts` | ایندکس جستجوی متنی FTS5 |

### کدام ستون کدام فایل است؟

| چیزی که می‌بینید | در دیتابیس | فایل روی دیسک |
|---|---|---|
| پوستر | `assets` با `kind='poster'` | `catalog/media/posters/{asset_id}.webp` |
| بنر | `assets` با `kind='banner'` | `catalog/media/banners/{asset_id}.webp` |
| تریلر | `trailers` (`file_path`، `source_url`، `kind`، `status`) | `catalog/media/trailers/{title_id}.mp4` |
| زیرنویس | `subtitles` (`url`، `lang`) | فقط با `--fetch-srt` دانلود می‌شود |

> **نکته:** ایندکس داخل برنامه دیگر `--metadata-only` اجرا نمی‌شود؛ پوستر و بنر همان موقع ذخیره می‌شوند و تریلرها در مرحله‌ی رسانه دانلود و فشرده می‌شوند (نیاز به `ffmpeg` و `ffprobe` در PATH). اگر `ffmpeg` نصب نباشد، تریلرها با خطای `ffmpeg/ffprobe not installed` در جدول `trailers` می‌مانند ولی لینکشان ذخیره است. تریلرهای یوتیوب/آپارات فقط به‌صورت لینک (`external_only`) ذخیره می‌شوند. در حالت `--metadata-only` (اجرای دستی CLI) فقط URL پوستر/بنر در `assets` ذخیره می‌شود و فایلی دانلود نمی‌شود.

برای دیدن داده‌ها: `python -m catalog_scraper report` یا با SQLite:

```sql
SELECT title_fa, title_en, year, type, has_dub, has_hardsub, has_sub,
       audio_langs, subtitle_langs, meta_json
FROM titles WHERE title_en LIKE '%Verity%';
```

---

## ۲. موتور چطور کار می‌کند؟

مراحل `run-all`:

1. **preflight**: دسترسی سایت، بلاک جغرافیایی (HTTP 451)، وجود `ffmpeg`/`pillow`.
2. **login_all**: ورود با کپچا برای سایت‌هایی که `requires_login: true` دارند (کوکی‌ها در `state/` می‌مانند).
3. **discover**: خواندن `sitemap.xml` (یا گشتن `listing_pages`) و ریختن URLها در صف `items_state`.
4. **fetch**: خواندن نوبتی صف همه‌ی سایت‌ها؛ برای هر URL:
   - اگر اثر از سایت/افزونه‌ی دیگری موجود و کامل باشد، `duplicate` می‌شود و صفحه دانلود نمی‌شود.
   - اگر اثر موجود ولی ناقص باشد، صفحه خوانده می‌شود و **فقط فیلدهای خالی** ردیف قبلی پر می‌شوند.
   - تکراری‌ها با `imdb_id`، `tmdb_id` یا نام نرمال + سال + نوع تشخیص داده می‌شوند.
5. **media**: دانلود تریلرهای `pending` (فشرده‌سازی با `ffmpeg`، حداکثر ۳۰۰ ثانیه و ۸ مگابایت).
6. **export**: ساخت `catalog.jsonl`، `manifest.json`، `report.json` و `INTEGRATION.md`.

هر URL حداکثر `max_item_attempts` بار (پیش‌فرض ۳) تلاش می‌شود. بلاک/کپچا/ورود ناموفق فقط همان سایت را متوقف می‌کند و صف سالم می‌ماند. اجرای دوباره از همان صف ادامه می‌دهد.

---

## ۳. افزونه‌ی اسکرپر: ایده و محل قرارگیری

هر سایت جدید = یک **افزونه** در پوشه‌ی `scrapers` برنامه (یا هر پوشه‌ای که با `--plugins-dir` / `CATALOG_PLUGINS_DIR` بدهید). موتور همه‌ی فایل‌های `.py`، `.yaml`، `.yml` و `.json` را بارگذاری می‌کند و هر کدام را مثل سایت‌های داخلی (`f2m`، `zard`) ثبت می‌کند: `SiteConfig` + parser + صف مستقل `items_state` با `site = key` افزونه.

### افزودن از داخل برنامه

1. بخش «کاتالوگ / ایندکس کامل» را باز کنید.
2. در کارت **«افزونه‌های اسکرپر (افزودن دستی سایت جدید)»** روی **«افزودن افزونه»** بزنید.
3. فایل `.py` یا `.yaml`/`.json` را انتخاب کنید.
4. موتور فایل را در `scrapers` کپی و بررسی می‌کند:
   - معتبر: در فهرست با برچسب «معتبر» می‌آید.
   - نامعتبر: فایل حذف می‌شود و دلیل خطا نشان داده می‌شود.
5. هر افزونه را می‌توانید با «حذف» بردارید.
6. با «ایندکس کامل» (یا «ادامه ایندکس») موتور همه‌ی سایت‌های داخلی + افزونه‌های معتبر را می‌خواند.

### افزودن از خط فرمان

```bash
python -m catalog_scraper plugins --plugins-dir <folder>          # فهرست و اعتبارسنجی
python -m catalog_scraper plugins --plugins-dir <folder> --json   # خروجی JSON
python -m catalog_scraper run-all --plugins-dir <folder> --sites example   # فقط افزونه
python -m catalog_scraper run-all --plugins-dir <folder>                    # همه
```

> فایل‌هایی که نامشان با `_` شروع شود نادیده گرفته می‌شوند. `key` نباید `f2m` یا `zard` باشد و نباید تکراری باشد. فایل نامعتبر هرگز برنامه را متوقف نمی‌کند.

### دو نوع افزونه

| نوع | فایل | مناسب برای |
|---|---|---|
| **اعلانی (بدون کدنویسی)** | `.yaml` / `.yml` / `.json` | سایت‌هایی که با CSS selector و regex ساده قابل استخراج‌اند |
| **پایتونی** | `.py` | سایت‌هایی با منطق خاص |

نمونه‌های کامل قابل‌کپی:
- `catalog_scraper/examples/plugins/example_site.yaml`
- `catalog_scraper/examples/plugins/example_plugin.py`

---

## ۴. قرارداد افزونه‌ی پایتونی

```python
PLUGIN = {
    "key": "mysite",                    # اجباری: حروف کوچک لاتین/عدد/_ ، ۲ تا ۳۱ کاراکتر
    "label": "سایت من",                  # نام نمایشی
    "base_url": "https://mysite.com",   # اجباری، بدون / آخر
    "aliases": ["www.mysite.com"],      # دامنه‌های جایگزین
    "requires_login": False,
    "requires_iran_ip": False,
    "listing_pages": ["/movies/", "/series/"],
    "pagination": "{path}page/{page}/",
    "item_path_regex": r"^/(movie|series)/[^/]+/?$",
    "skip_path_regex": r"^/(tag|genre|about)/",
    "sitemap_url": "/sitemap.xml",      # پیش‌فرض /sitemap.xml
}

def parse_detail(html: str, url: str, base_url: str) -> dict:
    ...  # اجباری: دیکشنری استاندارد زیر را برگردانید
```

توابع اختیاری: `parse_listing(html, page_url, item_regex)` (برای کشف از فهرست وقتی sitemap نیست) و `parse_next_page(html, page_url)`.

### دیکشنری خروجی `parse_detail`

| کلید | نوع | توضیح |
|---|---|---|
| `site` | str | همان `key` افزونه |
| `url`، `slug` | str | آدرس صفحه و اسلاگ آن |
| `type` | `"movie"` یا `"series"` | نوع اثر (بخش ۵) |
| `title_fa`، `title_en` | str | عنوان فارسی و انگلیسی (حداقل یکی، برای تطبیق بهتر هر دو) |
| `aka` | list[str] | نام‌های دیگر |
| `year` | int / None | سال انتشار میلادی |
| `is_animation` | 0/1 | انیمیشن/انیمه |
| `animation_kind` | `"anime"` / `"cartoon"` / None | نوع انیمیشن |
| `is_documentary` | 0/1 | مستند |
| `countries` | list[{fa, iso}] | کشور سازنده با کد ISO دوحرفی |
| `languages` | list[str] | زبان‌های اصلی اثر (مثلاً `["انگلیسی"]`) |
| `genres_fa` | list[str] | ژانرها به فارسی |
| `genres_slug` | list[str] | اسلاگ ژانرها (اختیاری) |
| `imdb_rating` | float / None | امتیاز IMDb (۰ تا ۱۰) |
| `imdb_id`، `tmdb_id` | str / None | `tt1234567` / شناسه عددی TMDB |
| `runtime_min` | int / None | مدت به دقیقه |
| `age_badge_site`، `mpaa_rating` | str | رده سنی سایت و MPAA (`PG-13` …) |
| `synopsis_short`، `synopsis_full` | str | خلاصه (کوتاه ≤۵۰۰ و کامل) |
| `directors`، `writers`، `studios` | list[str] | نام‌ها |
| `status` | str | `completed` / `airing` / `upcoming` |
| `latest_season`، `latest_episode` | int / None | آخرین فصل/قسمت سریال |
| `budget_usd`، `box_office_usd` | int / None | بودجه/فروش به دلار (اختیاری) |
| `like_pct`، `likes`، `dislikes`، `user_rating_pct`، `votes` | عدد / None | امتیازها (اختیاری) |
| `has_dub` | 0/1 | دوبله دارد (نسخه `dubbed_dual` یا «دوبله فارسی» در صفحه) |
| `has_hardsub` | 0/1 | زیرنویس چسبیده دارد (نسخه `hardsub` یا «زیرنویس چسبیده») |
| `has_sub` | 0/1 | زیرنویس جدا دارد (فایل/لینک `.srt`/`.ass` یا «زیرنویس فارسی») |
| `dual_audio` | 0/1 | دو زبانه |
| `uncut` | 0/1 | بدون حذفیات |
| `has_1080` | 0/1 | نسخه ۱۰۸۰ دارد (فقط پرچم؛ لینک ۱۰۸۰ ذخیره نمی‌شود) |
| `audio_langs` | list[str] | `fa-dub` (دوبله فارسی)، `fa-sub` (زیرنویس فارسی) |
| `subtitle_langs` | list[str] | زبان زیرنویس‌ها: `["fa"]` |
| `release_dates` | dict | مثلاً `{"release": "2025-05-01"}` |
| `site_published_at`، `site_updated_note` | str | تاریخ انتشار مطلب و یادداشت آپدیت |
| `poster_url`، `banner_url` | str | لینک کامل پوستر و بنر |
| `trailers` | list[{url, kind}] | `kind`: `direct`، `youtube`، `aparat`، `embed` |
| `subtitles` | list[{url, lang}] | لینک فایل‌های زیرنویس |
| `cast` | list[{name_en, name_fa?, character_name?, billing_order?}] | بازیگران به ترتیب تیتراژ |
| `versions` | list[dict] | نسخه‌های دانلود (جدول بعدی) |
| `meta_json` | dict | **کل داده متنی**: `{"page_text": "...", "info_text": "...", "fields": {...}}` |
| `warnings` | list[str] | پیام‌های اختیاری درباره فیلدهای ناموجود |
| `parser_version` | str | مثلاً `"1"` یا `"2026-12-16"` |

### ساختار `versions`

```python
{
  "audio": "dubbed_dual" | "hardsub",   # dubbed_dual = دوبله/دو‌زبانه، hardsub = زیرنویس چسبیده
  "label": "دوبله فارسی فصل 1",
  "season": 1,                           # برای فیلم None
  "episodes_count": 8,                  # یا None
  "quality": "720p/480p",
  "encoder": "", "avg_size": "", "airing": False,
  "links": [
    {
      "quality": 720,                    # فقط 720 یا 480 (۱۰۸۰ فقط پرچم has_1080)
      "url": "https://host/path/file.mkv",
      "season": 1, "episode": 2,         # برای فیلم None
      "filename_norm": "...",            # با utils.filename_norm
      "host": "host", "ext": "mkv"
    }
  ]
}
```

- نسخه‌ها با کلید `(title_id, audio, season)` یکتا می‌شوند.
- پرچم‌ها هنگام ادغام با سایت دیگر با `max` ترکیب می‌شوند (هیچ‌وقت پاک نمی‌شوند).
- `meta_json` رکورد قبلی حفظ می‌شود و فقط کلیدهای خالی با مقدار جدید پر می‌شوند.

---

## ۵. تشخیص دقیق سریال/سینمایی، دوبله و زیرنویس

### سریال یا سینمایی
فقط به URL تکیه نکنید. این سیگنال‌ها را چک کنید:
1. آدرس: `/series/`، `/serial/`، `/tv/`.
2. بلوک فصل/قسمت در HTML: کلاس‌هایی مثل `season`، `episode`، `zdl-season`، یا عبارت «فصل ۱»، «قسمت ۲»، «تعداد قسمت‌ها: ۸»، «S01E02».
3. نام فایل لینک‌ها: `S01E01` یا «فصل» در عنوان گروه دانلود.
4. اگر هر کدام بود `type = "series"`، وگرنه `"movie"`.

### دوبله و زیرنویس (سه وضعیت جدا)

| وضعیت | ستون | `versions.audio` | نشانه‌ها در صفحه |
|---|---|---|---|
| دوبله / دو‌زبانه | `has_dub` | `dubbed_dual` | گروه دانلود با کلاس `dubbed`/`dubbled`، عنوان «دوبله فارسی»، لینک با `Dubbed`/`Farsi.dub`/`dual` |
| زیرنویس چسبیده | `has_hardsub` | `hardsub` | گروه معمولی، عنوان «زیرنویس»، لینک با `Sub`/`Subbed`/`hardsub`، «زیرنویس چسبیده» |
| زیرنویس جدا | `has_sub` | — (در `subtitles`) | لینک `.srt`/`.ass`/`.sub`/`.vtt`، دکمه «دانلود زیرنویس»، «زیرنویس فارسی» |

- نوع صدا را از **برچسب گروه + متن لینک + نام فایل** تشخیص دهید، نه فقط از یک‌جا.
- اگر صفحه هم «دوبله فارسی» دارد و هم «زیرنویس چسبیده»، هر دو پرچم ۱ باشند.
- عبارت‌های منفی مثل «بدون دوبله» یا «زیرنویس ندارد» را با regex دقیق جدا کنید (مثلاً `دوبله\s*فارسی`).
- `audio_langs` را از نسخه‌های واقعی بسازید: `dubbed_dual` ← `"fa-dub"`؛ `hardsub` ← `"fa-sub"`.

### کل داده متنی (`meta_json`)
```python
"meta_json": {
    "page_text": متن_کامل_ناحیه_اصلی_صفحه[:8000],
    "info_text": متن_جدول_اطلاعات[:4000],
    "fields": {
        "title_fa": ..., "title_en": ..., "year": ...,
        "countries": [...], "languages": [...], "genres": [...],
        "directors": [...], "writers": [...], "studios": [...],
        "cast": [...], "aka": [...], "synopsis": ...,
        "release_dates": {...}, "update_note": ...,
        "imdb_rating": ..., "runtime_min": ...,
    },
}
```
اول `<script>`، `<style>` و `<noscript>` را حذف کنید و متن را با `unify_persian(normalize_digits(clean_text(...)))` تمیز کنید. هر کلید دیگری (مثل `tagline`، `awards`، `country_raw`، `age`، `box_office`) هم می‌توانید اضافه کنید؛ برنامه نگه می‌دارد.

---

## ۶. افزونه‌ی اعلانی (YAML / JSON)

نمونه‌ی کامل: `examples/plugins/example_site.yaml`.

```yaml
key: mysite
label: "سایت من"
base_url: "https://example.test"
listing_pages: ["/movies/"]
pagination: "{path}page/{page}/"
item_path_regex: "^/movie/[^/]+/?$"
sitemap_url: "/sitemap.xml"

listing:                # اختیاری
  card: "article.card"
  link: "a[href]"
  title: "h2"
  poster: "img"
  year_regex: "(19|20)\\d{2}"

detail:
  title_fa: {selectors: ["h1.fa", "h1"]}
  title_en: {selectors: ["h1.en"]}
  year: {selectors: [".year"], regex: "((?:19|20)\\d{2})"}
  aka: {selectors: [".aka a"], multiple: true}
  synopsis: {selectors: [".story"]}
  genres: {selectors: [".genres a"], multiple: true}
  countries: {selectors: [".country a"], multiple: true}
  languages: {selectors: [".language a"], multiple: true}
  directors: {selectors: [".director a"], multiple: true}
  writers: {selectors: [".writer a"], multiple: true}
  studios: {selectors: [".studio"], multiple: true}
  cast: {selectors: [".cast .actor"], multiple: true}
  imdb_rating: {selectors: [".imdb"], regex: "([\\d.]+)"}
  runtime_min: {selectors: [".runtime"], regex: "(\\d+)"}
  poster: {selectors: ["img.poster"], attr: "src"}
  banner: {selectors: ["meta[property='og:image']"], attr: "content"}
  trailers: {selectors: ["video source", "iframe"], attr: "src"}
  subtitle_links: {selectors: ["a[href$='.srt']"], attr: "href"}
  info_text: {selectors: [".info"]}
  type:
    series_url_regex: "/series/"
    series_keywords: ["سریال", "قسمت\\s*\\d+", "فصل\\s*\\d+"]
    movie_keywords: ["فیلم"]
  flags:
    dub_keywords: ["دوبله فارسی", "دوبله"]
    hardsub_keywords: ["زیرنویس چسبیده"]
    subtitle_keywords: ["زیرنویس فارسی", "زیرنویس چسبیده"]
    dual_audio_keywords: ["دو زبانه", "dual audio"]
    uncut_keywords: ["بدون حذف"]
    animation_keywords: ["انیمیشن", "انیمه", "anime"]
    documentary_keywords: ["مستند"]
  downloads:
    groups: ".download-list"
    group_title: ".title"
    links: "a[href]"
    quality_regex: "(\\d{3,4})\\s*[pP]"
    dub_patterns: ["دوبله", "dubbed", "farsi.dub", "dual"]
    hardsub_patterns: ["زیرنویس", "subbed", "hardsub", "farsi.sub"]
    season_regex: "فصل\\s*(\\d+)"
    episode_regex: "(?:قسمت\\s*(\\d+)|S(\\d{1,2})[.\\s_-]?E(\\d{1,3}))"
```

قواعد:
- `selectors`: فهرست CSS selector؛ اولین مقدار غیرخالی استفاده می‌شود. برای چندمقداری `multiple: true`.
- `attr`: `text` (پیش‌فرض)، `href`، `src`، `data-src`، `content`، `html`. لینک نسبی خودکار کامل می‌شود.
- `regex`: روی مقدار اجرا می‌شود؛ گروه اول یا کل تطبیق.
- `downloads`: کیفیت از متن لینک/آدرس با `quality_regex` (یا نام فایل)؛ فقط ۴۸۰/۷۲۰ ذخیره می‌شود. نوع صدا از `dub_patterns` روی «عنوان گروه + متن لینک + آدرس»؛ وگرنه `hardsub`. فصل/قسمت با `season_regex` و `episode_regex`. اگر لینک‌ها فصل/قسمت داشته باشند نوع اثر خودکار `series` می‌شود.
- کل متن صفحه (۸۰۰۰ کاراکتر اول) خودکار در `meta_json.page_text` ذخیره می‌شود.

---

## ۷. چک‌لیست نوشتن افزونه‌ی جدید

1. چند صفحه‌ی واقعی سایت را ذخیره کنید (`Ctrl+S`) و selectorها را با DevTools پیدا کنید.
2. `key` کوتاه و یکتا انتخاب کنید (مثلاً `filmnet`).
3. اول با YAML شروع کنید؛ اگر منطق خاصی لازم بود به `.py` بروید.
4. `parse_detail` را روی HTML ذخیره‌شده تست کنید:
   ```bash
   python -c "from pathlib import Path; from catalog_scraper.plugins import load_plugins; from catalog_scraper.config import Settings; from catalog_scraper.parsers import PARSERS; s=Settings(); s.plugins_dir=Path('catalog_scraper/examples/plugins'); load_plugins(s); html=Path('sample.html').read_text(encoding='utf-8'); print(PARSERS['example'].parse_detail(html, 'https://example.test/movie/x/', 'https://example.test'))"
   ```
   یا فایل را در `scrapers` بگذارید و `python -m catalog_scraper plugins --plugins-dir ...` را اجرا کنید.
5. بررسی کنید: `type`، `title_fa`/`title_en`، `year`، `poster_url`/`banner_url`، `versions` با هر دو نوع صدا، `has_dub`/`has_hardsub`/`has_sub`، `subtitles`، `cast`، `meta_json`.
6. فایل را در برنامه وارد کنید و با «ایندکس کامل» چند آیتم اول را در گزارش ببینید.
7. تست محدود از CLI: `python -m catalog_scraper run-all --plugins-dir <folder> --sites <key> --per-site 5 --metadata-only`.

### دام‌های رایج
- **صفحه بدون عنوان انگلیسی**: `title_en` خالی تطبیق با سایت‌های دیگر را ضعیف می‌کند؛ آن را از `og:title`، `h1`، نام پوستر یا لینک IMDb/TMDB دربیاورید.
- **لینک نسبی**: همه‌ی لینک‌ها را با `urljoin(url, href)` کامل کنید.
- **پوستر کوچک در HTML**: اگر `srcset`/`data-src` دارد، بزرگ‌ترین را بردارید.
- **لینک ۱۰۸۰**: ذخیره نمی‌شود؛ فقط `has_1080=1`.
- **سرعت و ادب**: درخواست اضافه خارج از متدهای موتور نزنید.
- **تغییر قالب سایت**: فقط selectorها را به‌روز کنید و دوباره import کنید؛ داده‌های قبلی می‌مانند و فیلدهای خالی پر می‌شوند.

---

## ۸. داخل برنامه چه می‌بینید؟

- **افزونه‌های اسکرپر**: فهرست افزونه‌ها، وضعیت معتبر/نامعتبر و خطا، مسیر `scrapers`، دکمه‌های افزودن و حذف.
- **ایندکس کامل**: سایت‌های داخلی + افزونه‌های معتبر، نوبتی خوانده می‌شوند؛ پیشرفت زنده در گزارش اجرا.
- **آثار ثبت‌شده**: جستجو و فیلتر (همه/فیلم‌۲مدیا/زردفیلم/سایت افزونه)؛ آثار افزونه‌ها هم می‌آیند.
- **همگام‌سازی پایگاه‌داده**: در `payload_json` هر اثر `hasDub`، `hasHardsub`، `hasSub`، `audioLangs`، `subtitleLangs` و `synopsisFull` هم ذخیره می‌شود.

---

## ۹. عیب‌یابی سریع

| نشانه | علت | راه حل |
|---|---|---|
| `key must be ...` | کلید غیرمجاز | حروف کوچک لاتین، عدد، `_`، ۲ تا ۳۱ کاراکتر |
| `duplicate site key` | کلید تکراری یا `f2m`/`zard` | `key` را عوض کنید |
| افزونه در فهرست است ولی خوانده نمی‌شود | sitemap/listing خالی یا `item_path_regex` اشتباه | `listing_pages`/`item_path_regex`/`sitemap_url` را چک کنید |
| پوستر/بنر فایلی ندارد | `metadata_only` یا خطای دانلود | `assets.error` و `status` را ببینید |
| تریلر فایلی ندارد | نبود `ffmpeg` یا تریلر یوتیوب/آپارات | `trailers.error`؛ `ffmpeg`/`ffprobe` نصب کنید |
| اثر تکراری ساخته شده | `title_en`/سال/نوع اشتباه | `imdb_id`/`tmdb_id` را پر و `type` را درست تشخیص دهید |
| دوبله تشخیص داده نشده | برچسب گروه یا نام فایل نشانه ندارد | `dub_patterns`/`dub_keywords` را کامل کنید |

---

## ۱۰. ذخیره‌سازی قابل جابه‌جایی، ترمیم و بازیابی (نسخه ۱.۱)

### ریشه‌ی مشکل قبلی «ذخیره نشدن عکس‌ها و تریلرها»
اجرای قبلی ایندکس در حالت «فقط متادیتا» انجام شده بود و برای هر اثر فقط ردیف‌های
`assets` (پوستر/بنر) با وضعیت `pending` و `trailers` با وضعیت `pending` ساخته می‌شد.
در آن حالت هیچ فایلی دانلود نمی‌شد و هیچ مرحله‌ی ترمیمی هم برای پر کردن آن‌ها وجود نداشت.
در نتیجه از حدود ۱۲٬۷۰۰ اثر، فقط چند فایل آزمایشی روی دیسک بود.

### مسیر ذخیره‌سازی (Portable)
- همه‌چیز در یک پوشه‌ی ریشه است: `catalog.sqlite3`، `media/posters`، `media/banners`،
  `media/people`، `media/trailers` و فایل‌های گزارش.
- در برنامه: کارت «مسیر ذخیره‌سازی و سلامت آرشیو» → دکمه **«تغییر مسیر ذخیره‌سازی»**.
  مسیر انتخاب‌شده در `settings.json` (کلید `storage_dir`) ذخیره می‌شود و موتور با
  `--catalog-dir` همان مسیر را می‌گیرد.
- همه‌ی مسیرهای داخل دیتابیس **نسبی** هستند (`media/posters/{id}.webp`). اگر کل پوشه را
  به درایو یا کامپیوتر دیگری منتقل کردید، فقط مسیر جدید را به برنامه بدهید؛ هیچ لینکی
  نمی‌شکند و نیازی به اسکرپ دوباره نیست.
- از خط فرمان:
  ```bash
  python -m catalog_scraper storage --catalog-dir <root> --json
  python -m catalog_scraper run-all --catalog-dir <root> ...
  ```

### گزارش سلامت و دکمه ترمیم
- دکمه **«ترمیم و دانلود موارد جاافتاده»** (یا دستور `python -m catalog_scraper repair`)
  سه کار انجام می‌دهد:
  1. **متادیتا:** فیلدهای مشتق‌شده (`media_type`، `animation_type`، `is_anime`/`anime_type`،
     `is_iranian`، ژانر/کشور نرمال‌شده، `plot_fa`) را برای همه‌ی رکوردهای قدیمی بدون
     کرال دوباره دوباره محاسبه می‌کند.
  2. **رسانه:** هر پوستر/بنر/تریلر `pending`/`failed` یا فایل گم‌شده روی دیسک را دانلود
     می‌کند؛ **آثار ایرانی اولویت اول** هستند و بعد فیلم‌ها قبل از سریال‌ها.
  3. **افراد:** رکوردهای تکراری هم‌نام را ادغام می‌کند.
- گزارش: تعداد کل آثار، آثار ایرانی، پوستر روی دیسک، تریلر روی دیسک، تعداد در انتظار/خطا و
  تعداد فایل‌های ثبت‌شده که روی دیسک نیستند.
- گزینه‌های CLI ترمیم: `--metadata-only` (فقط فیلدها و افراد)، `--skip-trailers` (فقط تصاویر)،
  `--max-items N` (سقف هر اجرا).

### سلامت فایل‌ها
- تصویر فقط وقتی `ok` می‌شود که فایل وجود داشته باشد، حجمش بیشتر از صفر باشد و با Pillow
  کامل باز و اعتبارسنجی شود.
- تریلر فقط وقتی `ok` می‌شود که `ffprobe` مدت و ابعاد معتبر برگرداند، فایل خالی نباشد و
  مدت نسخه‌ی فشرده با نسخه‌ی اصلی هم‌خوان باشد. فایل خراب حذف و دوباره دانلود می‌شود.

### متادیتای استاندارد برای موتور پیشنهاد فیلم
| ستون | توضیح |
|---|---|
| `type` / `media_type` | `movie` یا `series` |
| `is_animation` / `animation_type` | `animation_movie` یا `animation_series` |
| `is_anime` / `anime_type` | `anime_movie` یا `anime_series` |
| `is_iranian` | اثر ایرانی (کشور ایران/IR) |
| `genres` | آرایه‌ی ژانرهای نرمال‌شده فارسی |
| `countries` | آرایه‌ی `{fa, iso}` استاندارد |
| `directors` / `writers` | آرایه‌ی جداگانه و ساختاریافته |
| `plot_fa` / `synopsis_full` | خلاصه داستان کامل فارسی |
| `has_dub` / `has_hardsub` / `has_sub` | دوبله فارسی / زیرنویس چسبیده / زیرنویس جدا |
| `audio_langs` / `subtitle_langs` | زبان‌های صدا و زیرنویس |

### تطبیق و ادغام بازیگران و عوامل
- هر شخص یک `people.id` واحد دارد؛ نام فارسی، انگلیسی و نام‌های جایگزین در `aliases` نگه
  داشته می‌شوند.
- هنگام ثبت خودکار: اول با نام انگلیسی نرمال، بعد نام فارسی و سپس `aliases` جستجو می‌شود
  تا رکورد تکراری ساخته نشود.
- در برنامه بخش **«ادغام دستی بازیگران و عوامل تکرارشده»**: جستجو کنید، رکورد اصلی و
  رکورد تکراری را انتخاب و «ادغام» را بزنید. همه‌ی نقش‌ها و فیلم‌ها به رکورد اصلی منتقل
  می‌شوند و همگام‌سازی دوباره انجام می‌شود.

### جستجوی فوق‌سریع و تطبیق لینک دستی
- ایندکس‌های ترکیبی روی ژانر/سال/نوع/انیمیشن/انیمه/ایرانی/دوبله/امتیاز + FTS5 + WAL.
- `python -m catalog_scraper lookup --url "<link or filename>" --json` یا فرمان
  `catalog_match_url` در برنامه: دامنه، پروتکل و query حذف می‌شوند و اسلاگ صفحه، شناسه‌ی
  مطلب یا `filename_norm` لینک دانلود با `sources`/`links` تطبیق داده می‌شود و متادیتا،
  پوستر و تریلر اثر برمی‌گردد. در کارت **«پیدا کردن آنی اثر از روی لینک یا نام فایل»** قابل
  استفاده است.

### نسخه ۱.۱.۳ — اسکیمای ۴، خطاها و شرط تکمیل
- جدول `errors` با ستون‌های `id`، `title_id`، `title_name`، `stage` (fetch/parse/tmdb/
  trailer/image)، `site`، `url`، `message`، `attempts`، `kind` (temporary/permanent)،
  `status` (open/resolved)، `created_at`، `updated_at`، `last_attempt_at`.
- ستون `error_kind` در جدول‌های `assets` و `trailers` و ستون `lease_until` در
  `items_state` اضافه شدند. مهاجرت خودکار است و دیتابیس قدیمی حفظ می‌شود.
- نمای `v_catalog` حالا `has_poster`، `has_banner`، `has_trailer`، `no_trailer` و
  `is_complete` دارد. اثر کامل: فیلدهای اصلی + پوستر ok + بنر ok + تریلر ok یا ردیف
  `kind='none'` (تیزر واقعاً وجود ندارد).
- فایل‌های رسانه با مسیر نسبی ذخیره می‌شوند تا انتقال پوشه و مصرف‌کننده‌هایی مثل ربات
  تلگرام بدون تغییر مسیر کار کنند؛ خروجی `export --jsonl` هم فیلدهای وضعیت تکمیل/خطا را
  دارد.
- در افزونه‌ها هم می‌توانید تریلر embed برگردانید (`youtube`/`aparat`/`embed`)؛ موتور آن را
  با `yt-dlp` دانلود می‌کند.
- خطاهای برگشتی افزونه: پیام‌هایی مثل «Video unavailable» یا «Unsupported URL» دائمی و
  خطای شبکه/451/429 موقت دسته‌بندی می‌شوند.
