# منبع Film2Media (f2m)

## هویت و پیکربندی (`VERIFIED` در `sites.yaml`)

| مورد | مقدار |
|---|---|
| کلید سایت | `f2m` |
| Base URL | `https://www.rayanvand.top` |
| Aliasها | دامنه‌های جایگزین در `sites.yaml`؛ `SiteConfig.canonical` آن‌ها را به base فعلی نگاشت می‌کند |
| ورود | لازم (`requires_login: true`)؛ `login_url: /profile/` |
| محدودیت شبکه | `requires_iran_ip: true` |
| کشف | sitemap/listing/page‌بندی (`sites.yaml`) |
| داده تولید | ۱۱٬۲۴۴ ردیف `sources` روی ۱۱٬۱۵۷ عنوان |

## احراز هویت و کپچا

- کلاس‌ها: `auth.LoginManager` (`ensure_login`, `session_is_valid`, `relogin_on_expiry`),
  `LoginForm`/`parse_login_form`, `CaptchaChallenge`, `CaptchaProvider`, `LocalProvider`,
  `FileCodeProvider` (کد امنیتی از فایل/کاربر)، `build_provider`.
- حالت‌ها: `captcha_mode` پیش‌فرض `local`؛ گزینه‌های دیگر طبق CLI/README (مرورگر/فایل/اعلان).
- کوکی‌ها در `state/cookies_*.json` ذخیره می‌شوند (حساس؛ در مستندات نقل نمی‌شود).
- اطلاعات ورود را در محیط محلی تنظیم کنید. [راهنما](../development/CONFIGURATION.md).
- تست زنده ورود/کپچا روی رایانه اصلی انجام نشد (`NOT VERIFIED`).

## پارس صفحه (`parsers/f2m.py`)

توابع (`VERIFIED` از AST): `parse_listing`, `parse_next_page`, `parse_detail`, `_field`,
`_external_id`, `_people_list`, `_parse_season_pages`, `parse_season_directory`, `_parse_download_box`.

- استخراج: عنوان فارسی/انگلیسی، سال، ژانر، کشور/زبان، IMDb، خلاصه، کارگردان/نویسنده، فصل‌ها،
  نسخه‌های دوبله/هاردساب، لینک‌ها، پوستر/بنر/تریلر/زیرنویس.
- کیفیت: `parse_quality`/`parse_qualities` در `parsers/common.py`؛ فقط ۴۸۰/۷۲۰ به `links` می‌رود و
  ۱۰۸۰ فقط `has_1080` را ست می‌کند.
- صدا: فقط `dubbed_dual`/`hardsub` طبق CHECK اسکیما.
- افراد: HTML F2M فهرست بازیگر/افراد ندارد (`SELECTORS.md`)؛ فقط فیلدهای متنی موجود ذخیره می‌شوند.
- IMDb: امتیاز/شناسه فقط با شواهد معتبر صفحه؛ مقدار نامعتبر حذف می‌شود.

## جریان داده

1. `discovery.seed` URLهای صفحه‌های f2m را در `items_state` می‌ریزد.
2. `Runner.fetch` با `HttpClient` و کوکی/ورود صفحه را می‌گیرد.
3. `f2m.parse_detail` نتیجه را می‌سازد (برای فصل‌ها `_parse_season_pages`/`parse_season_directory`).
4. `Runner._persist_rows` با `Store.find_title`/`_conflicting_ids` عنوان را تطبیق/ایجاد و منابع،
   نسخه‌ها، لینک‌ها، رسانه‌ها، زیرنویس‌ها و افراد را در یک تراکنش ذخیره می‌کند.
5. `Meta/age_rating` شواهد رده/هشدار را اضافه می‌کند؛ `pipeline.MediaWorkerContext` رسانه‌ها را
   پردازش می‌کند.

## خطاها و تست‌ها

- خطای ورود/کپچا: `LoginError`/`FatalLoginError`/`CaptchaAborted`.
- خطای HTTP: `HttpError`, `AuthExpired`, `Blocked`, `GeoBlocked`؛ 451 منبع را متوقف می‌کند.
- محافظ دانلود: `http.DownloadRefused` / `is_movie_download`.
- تست‌های موجود: تست‌های `test_guard.py`، تست‌های e2e/پارسر (فهرست کامل در
  [TEST_RESULTS.md](../qa/TEST_RESULTS.md) و [REGRESSION_TESTS.md](../qa/REGRESSION_TESTS.md)).
- `test_phase3_e2e.py` (۳۰ مرحله‌ای) و `test_phase3_mission_scenario.py` (۳۲ مرحله‌ای) مسیر کامل
  شامل ورود/کپچا/پارس/ذخیره/رسانه را با fixtureها/سرور ساختگی تأیید می‌کنند.

## محدودیت‌ها

- تست زنده روی IP غیرایرانی/بدون اعتبارنامه معتبر انجام نشد؛ سلکتورها بر اساس یافته‌های
  ۲۰۲۶-۱۲-۱۴ (`SELECTORS.md`) هستند و ممکن است سایت تغییر کرده باشد.
- تاریخچه قدیمی `scraper/film2media/` (UUIDv5، JSON) با موتور جدید یکسان نیست؛ برای ادامه کار
  فقط `catalog_scraper` مرجع است.
- در تولید، ۲۲۹ گروه منبع تکراری/موارد یتیم نیازمند بررسی/ادغام کنترل‌شده گزارش شده است.
