# Film2Media Scraper (Python) — اسکرپر قدیمی دستی

> **وضعیت:** این اسکرپر دیگر موتور به‌روزرسانی برنامه دسکتاپ نیست. برنامه برای ایندکس
> کامل **فیلم‌۲مدیا + زردفیلم** از `catalog_scraper/` استفاده می‌کند (به `README.md` و
> `catalog_scraper/README.md` مراجعه کنید). این پکیج برای کار دستی و دانلود پوستر +
> تریلر فشرده‌شده باقی مانده است.
>
> **چرا حالت `--update` فقط ۲۴ آیتم می‌گرفت؟** چون در اولین صفحه‌ای که آیتم جدید نداشت
> متوقف می‌شد. کتابخانه همان ۲۴ اثر صفحه اول را داشت، پس صفحات ۲ تا آخر هرگز خوانده
> نمی‌شدند. برای ایندکس کل سایت از `catalog_scraper` استفاده کنید.

اسکرپر ماژولار و قابل ادامه برای فیلم‌۲مدیا (`behnegar.top` و ورود از `rayanvand.top`):

- ورود با یوزر/پس و **کپچای تصویری** (فایل تصویر برای کاربر باز/ارسال می‌شود و کد ۴–۶ رقمی گرفته می‌شود)
- استخراج متادیتای فیلم/سریال
- دانلود پوستر و تصاویر گالری، هر عکس با `id` یکتا
- دانلود تریلر و **فشرده‌سازی لحظه‌ای با ffmpeg** (MP4 / h264 / CRF بالا / حداکثر 720p / AAC 64k / +faststart)
- خروجی JSON ساختاریافته، UTF-8، با ارجاع `id` فیلم ↔ عکس ↔ تریلر
- مقاوم در برابر خطا: کپچای غلط، انقضای سشن، ریدایرکت، 429/5xx، محدودیت اشتراک، نبود تریلر، خطای ffmpeg
- اجرای مجدد بی‌خطر (resumable) با شناسه‌های پایدار و ذخیره‌ی اتمیک

## ۱) نصب

```bash
cd "scraper"

# (اختیاری ولی پیشنهادی) محیط مجازی
python -m venv .venv
# Windows (Git Bash):
source .venv/Scripts/activate
# Linux/macOS:
# source .venv/bin/activate

pip install -r requirements.txt
```

اگر `lxml` روی سیستم شما نصب نشود، کد به‌طور خودکار از `html.parser` استفاده می‌کند.

### نصب ffmpeg

- **Windows:** `winget install Gyan.FFmpeg` (یا دانلود از <https://www.gyan.dev/ffmpeg/builds/> و افزودن `bin` به PATH)
- **macOS:** `brew install ffmpeg`
- **Debian/Ubuntu:** `sudo apt install ffmpeg`

بررسی نصب:

```bash
ffmpeg -version
ffprobe -version
python -m film2media --check-env
```

### مرورگر (اختیاری)

اگر سایت چالش جاوااسکریپت/کلاودفلر نشان داد:

```bash
pip install playwright
playwright install chromium
python -m film2media --engine playwright --no-headless
```

## ۲) اجرا

```bash
# اجرای معمولی (نام کاربری و رمز را در FILM2MEDIA_USERNAME / FILM2MEDIA_PASSWORD بگذارید)
python -m film2media --max-pages 2

# یا
python run_scraper.py --max-pages 2 --verbose

# فقط تست پارس، بدون دانلود
python -m film2media --max-pages 1 --max-items 3 --dry-run

# حل خودکار کپچا (اسکریپت/ربات)
python -m film2media --captcha-code 12345

# اجرای مجدد برای آیتم‌های ناموفق
python -m film2media --retry-failed

# به‌روزرسانی افزایشی (کار برنامه دسکتاپ)
python -m film2media --update --max-pages 5
```

### دامنه و کوکی ورود

* دامنه‌ی اصلی محتوا: `https://www.behnegar.top` (لینک‌های آیتم به شکل `/<id>/<slug>/`).
* صفحه‌ی ورود: `https://www.behnegar.top/login` که به `/profile/` می‌رود؛ ورود از
  `rayanvand.top` هم همان حساب را باز می‌کند.
* پس از یک ورود موفق، کوکی‌ها در `output/cache/cookies.json` ذخیره می‌شوند و اجراهای
  بعدی بدون کپچا کار می‌کنند. اگر این فایل حذف شود، اسکرپر دوباره کپچا می‌خواهد.
* کپچا در محیط گرافیکی از برنامه پرسیده می‌شود (تصویر در برنامه، کد در
  `captcha/code.txt`)؛ برای اجرای دستی از `--captcha-file` استفاده کنید.

### حالت `--update` (به‌روزرسانی خودکار)

* صفحه‌های لیست را می‌خواند و فقط آیتم‌های تازه یا ناقص را پردازش می‌کند.
* در اولین صفحه‌ای که هیچ آیتم جدیدی نداشته باشد متوقف می‌شود؛
  پس اجرای روزانه روی کتابخانه‌ی بزرگ هم ارزان است.
* همیشه همین مسیر را برای خروجی می‌نویسد:
  * `library.json` + `library.json.bak`
  * `metadata/<id>.json` (یک فایل کوچک برای هر فیلم)
  * `run_status.json` (وضعیت زنده‌ی اجرا: صفحه، آیتم، آمار)
  * `captcha/last_captcha.json` + `captcha/code.txt` (تبادل کپچا با برنامه)

### اتصال به برنامه دسکتاپ (قدیمی)

برنامه سینماتک مک در بخش «کاتالوگ فیلم‌۲مدیا و زردفیلم» از نسخه جدید، موتور
`catalog_scraper/` را اجرا می‌کند. فرمان‌های قدیمی `f2m_run_update` (ورود از JSON این
اسکرپر به جدول‌های `f2m_items`/`f2m_assets`/`f2m_runs`) هنوز در بک‌اند هستند ولی UI دیگر
از آن‌ها استفاده نمی‌کند. جدول `f2m_items` حالا سکوی نمایش کاتالوگ هر دو سایت است.

نکته‌های اتصال قدیمی:

* مسیر اسکرپر: `F2M_SCRAPER_DIR` (پیش‌فرض: `scraper/` کنار برنامه).
* مسیر پایتون: `F2M_PYTHON` (پیش‌فرض: `python` از PATH).
* خروجی در `<app_data>/f2m/` ذخیره می‌شود.
* کد کپچا از برنامه به `captcha/code.txt` نوشته می‌شود؛ اسکرپر آن را می‌خواند
  و فایل را پاک می‌کند تا کد تکراری ارسال نشود.
* فایل تصویر کپچا در `captcha/last_captcha.json` ثبت می‌شود و برنامه آن را با
  data URL نشان می‌دهد.

در اجرای تعاملی، تصویر کپچا با نمایشگر پیش‌فرض سیستم باز می‌شود و مسیر آن هم چاپ می‌شود؛ کد را در ترمینال وارد کنید. برای رابط گرافیکی/ربات از `CallbackCaptchaSolver` در `film2media/captcha.py` استفاده کنید.

### گزینه‌های مهم

| گزینه | توضیح |
|---|---|
| `--max-pages N` | حداکثر صفحات لیست |
| `--max-items N` | حداکثر آیتم (۰ = بی‌نهایت) |
| `--output-dir DIR` | پوشه‌ی خروجی (پیش‌فرض `scraper/output`) |
| `--json PATH` | مسیر فایل JSON |
| `--start-url URL` | اولین صفحه‌ی لیست |
| `--engine requests\|playwright` | موتور دریافت |
| `--headless / --no-headless` | نمایش یا عدم نمایش مرورگر |
| `--force` | دانلود و پردازش مجدد همه چیز |
| `--retry-failed` | تلاش مجدد آیتم‌های ناموفق |
| `--dry-run` | بدون دانلود رسانه |
| `--update` | به‌روزرسانی افزایشی؛ توقف در صفحه‌ای بدون آیتم جدید |
| `--captcha-wait N` | ثانیه انتظار برای فایل کد کپچا |
| `--max-height`, `--preset`, `--audio-bitrate` | تنظیمات فشرده‌سازی |

همه‌ی این‌ها در `.env` هم قابل تنظیم‌اند؛ نمونه در `.env.example`:

```bash
cp .env.example .env
```

## ۳) خروجی

```
scraper/output/
├── library.json          # خروجی نهایی
├── library.json.bak      # نسخه‌ی پشتیبان
├── run_status.json       # وضعیت زنده‌ی اجرا
├── metadata/<id>.json    # متادیتای هر فیلم جداگانه
├── scraper.log
├── captcha/              # تصاویر کپچا برای حل دستی
├── cache/                # فایل خام موقت تریلر + کوکی‌ها
└── media/
    ├── images/<id>.jpg
    └── trailers/<id>.mp4
```

نمونه‌ی ساختار هر آیتم در `library.json`:

```json
{
  "movies": {
    "<movie_id>": {
      "id": "<movie_id>",
      "source_url": "https://film2media.com/movie/...",
      "status": "ok",
      "metadata": {"title": "...", "year": 2024, "kind": "movie", "genres": ["..."]},
      "poster_id": "<image_id>",
      "image_ids": ["<image_id>", "<image_id2>"],
      "images": [
        {
          "id": "<image_id>",
          "movie_id": "<movie_id>",
          "kind": "poster",
          "source_url": "...",
          "file_path": "media/images/<image_id>.jpg",
          "status": "ok",
          "bytes": 123456
        }
      ],
      "trailer_ids": ["<trailer_id>"],
      "trailers": [
        {
          "id": "<trailer_id>",
          "movie_id": "<movie_id>",
          "source_url": "...",
          "file_path": "media/trailers/<trailer_id>.mp4",
          "compressed_size_bytes": 1234567,
          "original_size_bytes": 23456789,
          "status": "ok",
          "error": null
        }
      ],
      "errors": []
    }
  },
  "assets": {
    "images": {"<image_id>": {"movie_id": "...", "file_path": "..."}},
    "trailers": {"<trailer_id>": {"movie_id": "...", "file_path": "..."}}
  }
}
```

`id`ها UUIDv5 پایدار هستند: از URL ساخته می‌شوند، پس در اجراهای بعدی همان مقدار می‌مانند.

وضعیت‌ها: `ok`, `partial`, `failed`, `restricted` (نیاز به اشتراک/ورود). تریلر امبدی (یوتیوب/آپارات) با `status: "external"` و بدون خطای کشنده ثبت می‌شود.

## ۴) رفتار در خطاها

| سناریو | رفتار |
|---|---|
| کپچای غلط/منقضی | تصویر جدید گرفته می‌شود، تا `--captcha-retries` تکرار |
| انقضای سشن | لاگین مجدد خودکار و ادامه‌ی همان آیتم |
| ریدایرکت/دامنه متفاوت | `urljoin` + نرمال‌سازی + کنترل حلقه |
| 429/5xx | backoff نمایی + احترام به `Retry-After` |
| Cloudflare/WAF | توقف تمیز، ذخیره‌ی JSON فعلی، کد خروج ۲ |
| بدون تریلر | `trailers: []` بدون خطا |
| دانلود نیمه‌کاره | حذف فایل ناقص + retry |
| ffmpeg نبود/خطا | خطای همان تریلر ثبت می‌شود، بقیه ادامه می‌یابد |
| اجرای مجدد | آیتم‌های کامل رد می‌شوند؛ فایل‌های موجود دوباره دانلود نمی‌شوند |

## ۵) ماژول‌ها

| فایل | کار |
|---|---|
| `film2media/config.py` | تنظیمات و.env |
| `film2media/http_client.py` | سشن، retry، rate-limit، تشخیص لاگین/WAF، دانلود |
| `film2media/captcha.py` | تحویل تصویر کپچا و دریافت کد (ترمینال/کالبک/فایل) |
| `film2media/auth.py` | پارس `#authform` و جریان لاگین |
| `film2media/parser.py` | پارس لیست و صفحه‌ی جزئیات |
| `film2media/media.py` | دانلود عکس و تریلر + `id`ها |
| `film2media/compressor.py` | فشرده‌سازی/بررسی با ffmpeg و ffprobe |
| `film2media/store.py` | JSON اتمیک و وضعیت resumable |
| `film2media/scraper.py` | خط لوله‌ی اصلی |
| `film2media/playwright_client.py` | موتور مرورگر اختیاری |

> نکته: فیلم2مدیا ممکن است قالب HTML را تغییر دهد یا از کلاودفلر استفاده کند. انتخابگرهای پارسر «حدسی + عمومی» هستند و در صورت تغییر سایت، بخش‌های مشخص‌شده در `parser.py` را تنظیم کنید.
