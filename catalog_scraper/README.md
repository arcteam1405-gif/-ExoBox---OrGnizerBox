# Catalog Scraper — کاتالوگ کامل فیلم‌۲مدیا و زردفیلم

این ابزار دو سایت **فیلم‌۲مدیا** و **زردفیلم** را می‌خواند و یک **کاتالوگ آفلاین** در
SQLite می‌سازد: متادیتای کامل هر اثر، فصل/قسمت و لینک‌های ۴۸۰/۷۲۰، افراد، پوستر/بنر
و تریلر (در صورت فعال بودن رسانه)، `catalog.jsonl`، گزارش‌ها و `INTEGRATION.md`.

موتور اصلی به‌روزرسانی در برنامه دسکتاپ همین پکیج است (`commands/catalog.rs`).

## چه چیزی دانلود می‌شود و چه چیزی نه

| مورد | وضعیت |
|---|---|
| متادیتا، بازیگران، ژانر، کشور، زبان، امتیاز، خلاصه، تاریخ‌ها | ✅ همیشه |
| لینک‌های دانلود ۴۸۰/۷۲۰ و نام نرمال‌شده فایل (`filename_norm`) | ✅ همیشه |
| پوستر، بنر، عکس بازیگر (WebP) | ✅ در حالت عادی؛ در `--metadata-only` فقط URL ذخیره می‌شود |
| تریلر فشرده (≤ ۸MB) | ✅ با `media`؛ در `--skip-trailers`/`--metadata-only` رد می‌شود |
| **فیلم / قسمت سریال** | ⛔ **هرگز**. لایه HTTP هر URL شبیه `/pnot/Movie/…`، `/pnot/Series/…`، `gapfilm.ir/download/…` یا فایل `SxxExx` را رد می‌کند. |
| لینک‌های 1080p | فقط به‌صورت پرچم `has_1080` ذخیره می‌شود؛ خود لینک ذخیره نمی‌شود |
| کامنت، HTML خام، تبلیغ | ذخیره نمی‌شود (HTML فقط با `--save-html` برای دیباگ) |

## نصب

```bash
pip install -r catalog_scraper/requirements.txt
```

`ffmpeg` و `ffprobe` فقط برای تریلر لازم‌اند (در PATH یا `FFMPEG_BIN`/`FFPROBE_BIN`).
برای پایتون ۳ و `pyyaml`، `requests`، `beautifulsoup4`، `lxml`، `pillow`، `jdatetime`.

## اجرای کامل (ایندکس همه آثار دو سایت)

```bash
# ایندکس کامل و سریع فقط متادیتا + لینک (پیشنهادی برای کل سایت)
python -m catalog_scraper run-all --sites f2m,zard --metadata-only --skip-trailers

# با دانلود پوستر/بنر و تریلر (کندتر)
python -m catalog_scraper run-all --sites f2m,zard

# چند نمونه برای تست
python -m catalog_scraper run-all --sites f2m --per-site 5 --metadata-only

# فقط یک سایت
python -m catalog_scraper run-all --sites f2m --budget-hours 2
```

`run-all` این مراحل را انجام می‌دهد: `preflight` → `login_all` → `discover` →
`fetch` (خواندن کامل صف) → `media` → `export`.
اجرای دوباره همان صف را ادامه می‌دهد؛ صفحات و آثار انجام‌شده دوباره دانلود نمی‌شوند.
Ctrl+C یا رسیدن به `--budget-hours`، اجرا را تمیز جمع می‌کند و صف باقی می‌ماند.

## مراحل جدا (برای کنترل بیشتر)

```bash
python -m catalog_scraper preflight      # دسترسی، 451/جغرافیا، ffmpeg، فرم ورود
python -m catalog_scraper login          # ورود با کپچا (تصویر باز می‌شود، کد را تایپ کنید)
python -m catalog_scraper discover       # پر کردن صف از sitemap/لیست‌ها
python -m catalog_scraper fetch          # خواندن صف (تا خالی شدن یا --per-site)
python -m catalog_scraper media          # تریلرها
python -m catalog_scraper export         # jsonl + manifest + INTEGRATION.md + report
python -m catalog_scraper incremental --since 24   # فقط تغییرات ۲۴ ساعت اخیر
python -m catalog_scraper refresh --title-id <id>  # تازه‌سازی یک اثر
python -m catalog_scraper refresh --url <url>
python -m catalog_scraper report
python -m catalog_scraper matchtest      # تطبیق ۱۰ نام فایل نمونه با DB
```

## پایداری و ادامه‌دهی

- **صف در SQLite:** جدول `items_state` (`site, url, kind, status, attempts, reason`).
  وضعیت‌ها: `discovered`، `parsed`، `failed`، `duplicate`.
- **تلاش مجدد:** هر آیتم ناموفق تا `max_item_attempts` (پیش‌فرض ۳) در همان اجرا یا
  اجرای بعدی دوباره امتحان می‌شود؛ بعد از آن `failed` می‌ماند و اجرا را متوقف نمی‌کند.
- **قطعی نشست:** ورود مجدد و برگرداندن همان URL به صف بدون جریمه تلاش؛ اگر کپچا/ورود
  کامل نشود، اجرای همان سایت تمیز متوقف می‌شود و صف سالم می‌ماند.
- **Geo‑Block (HTTP 451):** فقط همان سایت برای آن اجرا کنار گذاشته می‌شود و بقیه
  ادامه می‌دهند. (زردفیلم از IP غیرایرانی 451 می‌دهد.)
- **بلاک مکرر:** بعد از ۵ خطای پشت‌سرهم شبکه، اجرا pause تمیز می‌کند.
- **سلامت پارس:** اگر بخش زیادی از یک دسته `title_en` نداشت داخلی، فقط هشدار/خطا در
  گزارش ثبت می‌شود؛ رکوردهای خراب همه‌جا نمیریزند و اجرا نمی‌افتد.
- **وضعیت زنده:** `state/catalog_status.json` شامل `state`، `site`، `pid`، آمار کل
  (`stats`، `queue`) و `progress` این اجرا. برنامه دسکتاپ همین فایل را می‌خواند.
- **نوبتی بین دو سایت:** در `fetch` هر سایت به‌نوبت یک دسته از صف می‌گیرد تا زردفیلم
  پشت صف چند ساعته فیلم‌۲مدیا نماند؛ بلاک‌شدن یک سایت هم فقط همان سایت را متوقف می‌کند.
- **تشخیص اجرای دوباره:** برنامه دسکتاپ pid فایل وضعیت را زنده می‌داند و اجرای دوم
  نمی‌سازد.
- **توقف امن:** فایل‌های JSON اتمیک نوشته می‌شوند؛ SQLite در تراکنش است.

## جلوگیری از ذخیره تکراری

- یک اثر در دو سایت یک ردیف `titles` دارد و در `sources` دو ردیف (یکی برای هر سایت).
- قبل از دانلود صفحه‌ی سایت دوم: اگر اسلاگ لاتین + سال با اثری که از سایت دیگر ثبت شده
  یکی باشد، آن URL `duplicate` می‌شود و صفحه گرفته نمی‌شود — مگر اینکه رکورد قبلی
  اطلاعات ناقص داشته باشد (خلاصه، امتیاز IMDb، پوستر، ژانر/کشور/زبان، کارگردان، بازیگر،
  لینک یا مدت). در آن صورت صفحه خوانده می‌شود و فقط فیلدهای خالی همان ردیف پر می‌شوند.
- بعد از پارس: ادغام با `imdb_id`، `tmdb_id` یا `title_en_norm` + سال + نوع؛ هیچ فیلد
  پرشده‌ای با مقدار خالی بازنویسی نمی‌شود تا داده‌ی غنی‌تر از دست نرود.
- صف دو سایت در `fetch` نوبتی خوانده می‌شود؛ زردفیلم پشت صف فیلم‌۲مدیا منتظر نمی‌ماند.
- پوستر/بنر با شناسه پایدار؛ اگر فایل موجود باشد دوباره دانلود نمی‌شود.

## کپچا

- `--captcha-mode local` (پیش‌فرض CLI): تصویر با viewer سیستم باز می‌شود و کد از ترمینال
  گرفته می‌شود.
- `--captcha-mode file`: انتظار برای فایل `state/captcha/code.txt` (برای برنامه دسکتاپ).
  تصویر در `state/captcha/last.json` و `state/captcha/captcha_N.png` نوشته می‌شود.
- کوکی‌های ورود در `state/cookies_f2m.json` نگه داشته می‌شوند؛ اجرای بعدی کپچا نمی‌خواهد.

## گزینه‌های مهم CLI

| گزینه | توضیح |
|---|---|
| `--sites f2m,zard` | سایت‌های فعال (پیش‌فرض: همه) |
| `--metadata-only` | فقط متادیتا و لینک؛ بدون دانلود پوستر/بنر/تریلر |
| `--skip-trailers` | فقط مرحله تریلر رد شود |
| `--per-site N` | سقف آیتم هر سایت در این اجرا (۰/بدون = نامحدود) |
| `--budget-hours H` | توقف تمیز بعد از H ساعت |
| `--max-pages N` | سقف صفحات لیست در کشف fallback |
| `--since H` | فیلتر `lastmod` نقشه سایت به H ساعت اخیر |
| `--captcha-mode local\|file` | روش گرفتن کد کپچا |
| `--captcha-retries N` | تعداد تلاش کپچا (پیش‌فرض ۵) |
| `--save-html` | ذخیره HTML خام برای دیباگ |
| `--dry-run` | فقط پارس بدون رسانه |
| `--proxy URL` | پروکسی HTTP برای کل اجرا |

## خروجی

```text
catalog/                        (یا --catalog-dir)
  catalog.sqlite3               # دیتابیس اصلی (WAL)
  catalog.jsonl                 # یک خط برای هر عنوان
  manifest.json                 # آمار، نسخه اسکیما، وضعیت صف، شمارنده سایت‌ها
  INTEGRATION.md                # راهنمای اتصال Rust + کوئری‌های آماده
  report.json                   # پوشش، خطاها، صف، حجم رسانه
  review_queue.json             # موارد ادغام مشکوک
  media/posters/{id}.webp  media/banners/{id}.webp
  media/people/{id}.webp   media/trailers/{id}.mp4
state/                          (یا --state-dir)
  cookies_f2m.json  cookies_zard.json
  captcha/captcha_N.png  captcha/last.json  captcha/code.txt
  catalog_status.json           # وضعیت زنده برای UI دسکتاپ
  logs/catalog.log  last_run.json
```

همه مسیرهای رسانه در دیتابیس **نسبی** هستند تا کل پوشه `catalog/` قابل جابه‌جایی باشد.

## جدول‌های اصلی

`titles` (یک ردیف برای هر عنوان) · `sources` (هر سایت یک ردیف با URL) · `versions`
(دوبله/زیرنویس، فصل) · `links` (کیفیت ۴۸۰/۷۲۰ + `filename_norm`) · `people` +
`title_people` · `assets` · `trailers` · `subtitles` · `items_state` (صف) ·
`review_queue` · `site_counters` · `meta` · `titles_fts` (جستجوی متنی) ·
`v_catalog` (گرید آماده).

## نکته مهم: IP ایران

- **زردفیلم** از IP غیرایرانی در صفحه‌های محتوا HTTP **451** می‌دهد (sitemap و
  `/home/` باز هستند). `preflight` این را تشخیص می‌دهد و فقط zard برای آن اجرا کنار
  گذاشته می‌شود؛ f2m ادامه می‌دهد.
- لینک‌های دانلود هم از IP غیرایرانی ممکن است 503 بدهند؛ در این حالت لینک `dead`
  نمی‌شود و `unverified` می‌ماند.
- دامنه‌ها در `sites.yaml` و aliasها تعریف شده‌اند؛ لینک‌ها به دامنه فعلی بازنویسی
  می‌شوند.

## اتصال به برنامه دسکتاپ

- فرمان‌ها: `catalog_status`، `catalog_run`، `catalog_sync` (در `src-tauri/src/commands/catalog.rs`).
- مسیرها در دسکتاپ: `app_data_dir/catalog` و `app_data_dir/state`؛ ریشه پکیج از
  `CATALOG_ROOT`، `F2M_SCRAPER_DIR` یا کنار `scraper/` پیدا می‌شود.
- پایتون از `F2M_PYTHON`، `app_data_dir/bin/python.exe` یا PATH.
- پس از هر اجرا `sync_catalog` عنوان‌ها را در جدول `f2m_items` پایگاه‌داده برنامه
  می‌نویسد (`site=f2m|zard|both`، `poster_url`، `links_count` و ایندکس‌های مرتب‌سازی).

## افزونه‌های اسکرپر (سایت‌های جدید)

هر سایت جدید را می‌توان به‌صورت افزونه‌ی `.py` یا `.yaml`/`.json` وارد کرد:

- از برنامه: بخش کاتالوگ → کارت «افزونه‌های اسکرپر» → «افزودن افزونه» (فایل در
  `app_data_dir/scrapers` کپی و اعتبارسنجی می‌شود؛ افزونه‌ی نامعتبر حذف می‌شود).
- از CLI: `python -m catalog_scraper plugins --plugins-dir <folder>` و
  `run-all --plugins-dir <folder>`.

هر افزونه یک `SiteConfig`، یک parser در `PARSERS` و صف مستقل `items_state` با
`site = key` می‌گیرد و در ایندکس کامل کنار `f2m` و `zard` خوانده می‌شود.

**راهنمای کامل ساختار افزونه، همه‌ی فیلدها، تشخیص دوبله/زیرنویس/سریال و محل ذخیره‌ی
داده‌ها (پوستر، بنر، تریلر): [`SCRAPER_PLUGIN_GUIDE.md`](SCRAPER_PLUGIN_GUIDE.md)**

نمونه‌ها: `examples/plugins/example_site.yaml` و `examples/plugins/example_plugin.py`.

## دوبله، زیرنویس و داده‌های متنی (نسخه اسکیما ۲)

- ستون‌های جدید `titles`: `has_sub` (زیرنویس جدا)، `audio_langs`، `subtitle_langs`،
  `meta_json` (کل داده‌ی متنی استخراج‌شده: `page_text`، `info_text`، `fields`).
- `versions.audio`: `dubbed_dual` (دوبله/دو‌زبانه) یا `hardsub` (زیرنویس چسبیده)؛
  فایل‌های زیرنویس جدا در جدول `subtitles`.
- تشخیص نوع اثر (سینمایی/سریال) فقط با URL نیست؛ سیگنال‌های صفحه (فصل/قسمت/SxxExx)
  هم بررسی می‌شوند.
- مهاجرت خودکار: دیتابیس قدیمی (schema 1) در اولین باز شدن به schema 2 ارتقا می‌یابد و
  محدودیت `sources.site` برداشته می‌شود تا سایت‌های افزونه هم ثبت شوند.

## تست‌ها

```bash
python -m pytest catalog_scraper/tests -q
```

۳۹ تست آفلاین روی صفحه‌های واقعی ذخیره‌شده F2M و fixtureهای ساختگی زردفیلم.
در بازبینی ۲۰۲۶‑۱۲‑۱۵: ۳۷ پاس و ۲ تست پارسر زردفیلم (`test_zard_parse`) خطا دارند که
پیش از تغییرات موتور کاتالوگ هم خطا داشتند (به fixture ساختگی مربوط است).

## عیب‌یابی

| مشکل | راه‌حل |
|---|---|
| `GEO_BLOCKED` | فیلترشکن خاموش؛ اجرا از IP ایران (بقیه سایت‌ها ادامه می‌دهند) |
| `login failed` / کپچا | کد ۵ رقمی تازه؛ حداکثر ۵ تلاش. کاربر و رمز از `FILM2MEDIA_USERNAME` و `FILM2MEDIA_PASSWORD` خوانده می‌شوند (پیش‌فرضی در کد نیست) |
| صف خالی ماند | `sitemap.xml` باز نبود؛ `discover` از لیست‌ها استفاده می‌کند (`--max-pages`) |
| UI دسکتاپ پیشرفت را نمی‌بیند | `state/catalog_status.json` و `catalog_run.log` را ببینید؛ `CATALOG_ROOT` را بررسی کنید |
| تریلر دانلود نشد | ffmpeg/ffprobe نصب نیست یا فایل بزرگ‌تر از ۳۰۰MB بود (رد شده) |

## نسخه ۱.۱.۳ — موازی‌سازی، TMDB، تریلر و خطاها

### معماری موازی
- هر منبع (`f2m`، `zard`) و TMDB یک thread جدا دارد؛ استخر دانلود تصویر (پیش‌فرض ۸) و
  تریلر (پیش‌فرض ۴) هم‌زمان کار می‌کنند. هر worker اتصال SQLite و HttpClient جدا دارد.
- کارها با `lease` در جدول `items_state` برداشته می‌شوند؛ آیتم `in_progress` تا پایان
  کار دوباره برداشته نمی‌شود و lease کهنه بعد از کرش آزاد می‌شود.
- توقف با فایل `state/stop.flag` انجام می‌شود و workerها کار جاری را تمام می‌کنند.

### تریلر، تصویر و شرط تکمیل
- پوستر و بنر پوستر/بنر در صف `assets` و تریلرها در صف `trailers` هستند. اولویت با
  تریلرهای عنوان‌های بدون تریلر و آثار ایرانی است.
- تریلر embed (youtube/aparat/embed) با `yt-dlp` دانلود می‌شود؛ یوتیوب از پراکسی لوکال
  `tmdb_proxy` می‌رود. تریلر مستقیم مثل قبل با `requests` و ffmpeg فشرده می‌شود.
- نمای `v_catalog` ستون `is_complete` دارد: فیلدهای اصلی + پوستر ok + بنر ok + (تریلر ok
  یا ردیف `kind='none'` که یعنی تریلر واقعاً وجود ندارد).

### TMDB و پراکسی
- کلید با `--tmdb-key` (یا `TMDB_API_KEY`) و پراکسی با `--tmdb-proxy` داده می‌شود؛ TMDB
  فقط از همان پراکسی HTTP لوکال می‌رود و `f2m`/`zard` مستقیم می‌روند.
- فقط فیلدهای خالی پر می‌شوند؛ داده‌ی سایت پاک نمی‌شود. منبع با `site='tmdb'` ثبت می‌شود.
- با `--no-tmdb` می‌توان غنی‌سازی را خاموش کرد.

### خطاها و تلاش دوباره
- جدول `errors` خطاهای `fetch`، `parse`، `tmdb`، `trailer` و `image` را با دسته‌ی
  `temporary` یا `permanent` نگه می‌دارد. خطای موقت بعد از ۳۰۰ ثانیه دوباره برداشته
  می‌شود؛ خطای دائمی خودکار تکرار نمی‌شود.
- CLI تازه: `--trailer-workers N`، `--image-workers N`، `--cycle-trailers N`،
  `--cycle-images N`، `--tmdb-key`، `--tmdb-proxy`، `--ytdlp`، `--no-tmdb`.
- در UI تب «خطاها» شمارش و فیلتر و دکمه «تلاش دوباره» دارد.

### ادغام یک‌باره‌ی دو پوشه کاتالوگ
```bash
python scripts/merge_catalog_dbs.py --target "D:\DOWNBOX\data" \
  --source "%APPDATA%\com.cinematec.organizer\catalog" --dry-run
python scripts/merge_catalog_dbs.py --target "D:\DOWNBOX\data" \
  --source "%APPDATA%\com.cinematec.organizer\catalog"
```
اسکریپت قبل از تغییر از هر دو دیتابیس بکاپ می‌گیرد، عنوان تکراری را با `find_title`
ادغام می‌کند (فیلدهای خالی پر و داده‌ی مقصد حفظ می‌شود) و فایل‌های رسانه را فقط اگر در
مقصد نباشند کپی می‌کند.
