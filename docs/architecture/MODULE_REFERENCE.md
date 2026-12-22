# مرجع ماژول‌های پروژه EXOBOX

این مرجع بر اساس کد فعلی و فهرست AST/فایل‌ها نوشته شده است. برای هر ماژول پایتون مسیر نسبی، هدف،
مسئولیت‌ها، کلاس‌ها/توابع مهم، ورودی/خروجی، وابستگی‌ها، دسترسی‌ها، خطا، تست‌ها و محدودیت‌ها آمده است.
شاهد اجرای Windows و محدودیت‌ها در [نتایج آزمون](../qa/TEST_RESULTS.md) آمده‌اند.

## وابستگی‌های اصلی در کد فعلی

پیکان از مصرف‌کننده به وابستگی است؛ این نمودار ترتیب اجرا نیست.

```mermaid
flowchart LR
  CLI[cli.py] --> R[runner.py]
  CLI --> Q[qa.py]
  CLI --> S[store.py]
  R --> Q
  R --> H[http.py]
  R --> A[auth.py]
  R --> P[parsers]
  R --> M[metadata.py]
  R --> N[people.py]
  R --> W[matchdoc.py]
  R --> S
  R --> D[discovery.py]
  R --> F[media.py]
  R --> B[pipeline.py]
  B --> D
  B --> S
  B --> F
  B --> T[tmdb.py]
  F --> H
  F --> I[integrity.py]
  F --> U[utils.py]
  Q --> S
  W --> S
  S --> DB[(catalog.sqlite3)]
```

## ۱. بسته `catalog_scraper/`

### `catalog_scraper/__main__.py`
- هدف: ورود اجرای ماژول با `python -m catalog_scraper` → `cli.main`.
- ورودی/خروجی: آرگومان‌های خط فرمان/خروج کنسول. وابستگی: `cli`. تست مستقل نقطه ورود: `NOT VERIFIED`.
- خطا: از `cli.main` تبعیت می‌کند.

### `catalog_scraper/cli.py`
- هدف: تفسیر آرگومان‌ها، بارگذاری تنظیمات، انتخاب فاز و اجرای Runner/Store/QA.
- مسئولیت‌ها: فازهای `preflight`, `login`, `pilot`, `run-all`, `incremental`, `report`, `matchtest`,
  `storage`, `lookup`, `plugins`, `refresh` و گزینه‌های `--metadata-only`, `--captcha-mode` و ...؛
  `build_parser`, `_matchtest`.
- ورودی/خروجی: CLI → JSON/متن خروجی + فایل‌های catalog/state. وابستگی: `config`, `runner`, `store`,
  `qa`, `plugins`, `utils`. DB: از طریق Store/Runner. FS: لاگ/خروجی. شبکه: غیرمستقیم.
- خطا: `ConfigError` → کد ۲؛ خطاهای اجرا با لاگ. تست: تست‌های CLI/e2e.

### `catalog_scraper/config.py`
- هدف: بارگذاری `.env` + `sites.yaml` + overrideهای CLI در `Settings`.
- کلاس‌ها: `ConfigError`, `SiteConfig` (`absolute`, `canonical`), `Settings` (`db_path`, `catalog`,
  `state`, `describe`, `from_env` و ...).
- ورودی: متغیرهای محیطی، `sites.yaml`، آرگومان‌ها. خروجی: شیء `Settings`. دسترسی: FS (خواندن yaml/env)،
  بدون DB/شبکه. خطا: مقادیر نامعتبر → `ConfigError` یا پیش‌فرض.
- محدودیت/امنیت: ورود F2M نیازمند تنظیم محلی است.

### `catalog_scraper/http.py`
- هدف: کلاینت HTTP مشترک با تأخیر تصادفی، تلاش مجدد، پراکسی، مدیریت سشن/کپچا و محافظ دانلود فیلم.
- توابع/کلاس‌ها: `is_movie_download`, `DownloadRefused`, `classify_error`,
  `HttpClient`، متدهای `get`, `download` با محدودیت نوع/حجم.
- ورودی: URL/هدر/کوکی؛ خروجی: متن/بایت + وضعیت. وابستگی: `requests`, `config`, `utils`, `auth`.
- خطا: `DownloadRefused` برای فیلم/قسمت؛ GeoBlock (451)/429/403/404 با کلاس خطا. تست: `test_guard.py`,
  `test_phase1_source_failures.py`.

### `catalog_scraper/auth.py`
- هدف: ورود F2M، مدیریت کپچا (حالت محلی/دستی/بازکردن مرورگر/اعلان ویندوز)، ذخیره/بارگذاری کوکی.
- ورودی: تنظیمات و فایل‌های state؛ خروجی: کوکی/نشست یا `LoginError`. FS: `state/cookies_*.json`
  (حساس، خارج از مستندات). شبکه: فقط دامنه منبع. تست: `test_auth.py`, `test_recovery.py`
  (بر اساس نام تست‌های موجود). محدودیت: تست زنده ورود انجام نشده؛ کپچا در محیط خودکار قابل دور زدن نیست.

### `catalog_scraper/discovery.py`
- هدف: کشف URLهای آیتم‌ها از sitemap/لیستینگ/صفحه‌بندی و افزودن به صف.
- توابع مهم: `seed`، `seed_url`، `pending`؛ استفاده از
  `SiteConfig.item_path_regex`, `skip_path_regex`, `listing_pages`, `pagination`, `sitemap_url`.
- ورودی: SiteConfig + HttpClient؛ خروجی: URLهای کاندید/تغییر `items_state`. DB: `queue_urls`, `next_urls`.
  شبکه: بله. خطا: خطای منبع لاگ/شمارش می‌شود. تست: `test_parallel.py`, `test_zard_parse.py`.

### `catalog_scraper/parsers/common.py`
- هدف: توابع مشترک پاک‌سازی متن/نرمال‌سازی فارسی/استخراج سال، IMDb، کیفیت و ... .
- توابع: `soup_of`, `valid_imdb_id`, `find_trailers`, `parse_quality`, `parse_year`, `safe_int`.
- ورودی: متن/HTML؛ خروجی: مقدار نرمال/`None`. بدون DB/FS/شبکه. تست: `test_utils_match.py`, `test_phase1_regressions.py`.

### `catalog_scraper/parsers/f2m.py`
- هدف: پارس صفحات Film2Media (لیستینگ/جزئیات/لینک/نسخه/رسانه/متادیتا/امتیاز).
- توابع مهم (طبق کد و SELECTORS): `parse_detail`, `parse_listing`/`parse_next_page`،
  استخراج `title_fa`, `title_en`, `year`, `imdb_id`, `imdb_rating`, `genres`, `countries`, `languages`,
  `versions`, `links`, `assets`, `trailers`, `subtitles`, `story`, `director`, `cast` (در صورت وجود).
- ورودی: HTML جزئیات + URL؛ خروجی: dict نتیجه. وابستگی: `common`, `bs4/lxml`. شبکه/DB: ندارد.
- خطا: صفحه نامعتبر → نتیجه ناقص/خطای پارس کنترل‌شده. تست: `test_f2m_parse.py` (و fixtureها).
- محدودیت: نام افراد/بازیگران در HTML F2M موجود نیست (طبق `SELECTORS.md`).

### `catalog_scraper/parsers/zard.py`
- هدف: پارس ZardFilm (ساختار `.zh`/`.zn`، لینک‌های دانلود با gateway، برچسب‌های فارسی/انگلیسی، فصل/قسمت).
- ورودی: HTML جزئیات/لیست؛ خروجی: dict نتیجه. خطا: سخت‌گیری برای ساختار زرد؛ صفحه نامرتبط → `None`/ناقص.
- تست: `test_zard_parse.py::test_detail_basics`, `test_cast_dedupe`, fixtures `zard_*`.
- محدودیت: سایت از IP غیرایرانی 451 می‌دهد؛ نمونه زنده در دسترس نبود؛ کیفیت 1080 در fixture دیده شده
  و به پرچم `has_1080` نگاشت می‌شود.

### `catalog_scraper/store.py`
- هدف: قلب پایگاه‌داده؛ تعریف اسکیما `SCHEMA_VERSION=5`، `Store`، مهاجرت، upsert، هویت/ادغام،
  جست‌وجو، آمار، صف، خطاها، گزارش ذخیره‌سازی، خروجی.
- کلاس‌ها/توابع مهم: `Store.__init__`, `_migrate`, `_clean_payload`, `transaction`,
  `close`, `find_title`, `_conflicting_ids`, `upsert_title`, `upsert_source`, `upsert_link`,
  `search_titles`, `title_detail`, `stats`, `record_error`, `resolve_error`,
  `queue_urls`, `claim_urls`, `claim_media`, `merge_titles`,
  `storage_report`, `export_jsonl`, `export_manifest`, `v_catalog`.
- ورودی: `Settings`, payloadها/پارامترها؛ خروجی: ردیف‌ها/JSON/فایل. DB: SQLite WAL+FTS5.
  FS: دیتابیس و فایل خروجی/رسانه. شبکه: ندارد.
- خطا: تراکنش با rollback؛ نسخه جدیدتر دیتابیس رد می‌شود؛ `ValueError` برای ورودی نامعتبر/نوع نامعتبر.
- تست: بخش بزرگی از ۲۱۶ تست، از جمله `test_phase2_regressions.py`, `test_phase3_regressions.py`,
  `test_phase3_extended.py`, `test_phase3_mission_scenario.py`.

### `catalog_scraper/runner.py`
- هدف: هماهنگ‌کننده اجرای کامل / pilot / incremental / refresh / صف / رسانه / خروجی.
- مسئولیت‌ها: `Runner.__init__`, `preflight`, `login_all`, `run_all`, `_fetch_one`,
  `_persist_rows`, `_repair_images`, `_repair_trailers`, ذخیره نتیجه، ساخت
  `manifest.json`/`report.json`/`INTEGRATION.md`/`catalog.jsonl`.
- ورودی: Settings/queues؛ خروجی: فایل‌های کاتالوگ + DB. وابستگی: همه ماژول‌های موتور.
- خطا: هر آیتم/منبع جدا؛ `completeness` با max حفظ می‌شود. تست: e2e/phase tests.

### `catalog_scraper/pipeline.py`
- هدف: اجرای موازی امن: worker هر منبع، صف‌های رسانه/TMDB، توقف تمیز، توقف منبع مسدود (451).
- توابع/کلاس‌ها: `run_parallel` و workerهای داخلی (طبق کد). ورودی: Runner/Settings؛ خروجی: خلاصه اجرا.
- DB: از طریق Store (اتصال جداگانه هر worker/قفل). خطا: `GeoBlocked` فقط منبع را
  متوقف می‌کند. تست: `test_parallel.py`, `test_phase1_source_failures.py`.

### `catalog_scraper/metadata.py`
- هدف: غنی‌سازی و استخراج متادیتا از نتیجه پارس/HTML/TMDB؛ `enrich_result`, `derive_fields`-مانند.
- مسئولیت‌ها: ژانر/کشور/زبان، انیمیشن/انیمه/ایرانی، مستند (`is_documentary`), پرچم‌های دوبله/زیرنویس،
  ادغام ایمن. ورودی: dict خام/HTML؛ خروجی: dict اصلاح‌شده. FS/DB/شبکه: ندارد.
- خطا: مقاوم به ورودی خالی. تست: `test_metadata*.py`, `test_phase1_regressions.py`, `test_phase3_*`.

### `catalog_scraper/age_rating.py`
- هدف: استخراج/نرمال‌سازی رده سنی و هشدارهای محتوا (`parse_age_rating`, `parse_warning_item`,
  `resolve_age_rating`, `extract_content_warnings`, `normalize_severity` و ...).
- ورودی: متن/جدول منبع؛ خروجی: dict/مقدار استاندارد. بدون DB/FS/شبکه. خطا: ناشناخته → `unknown`/`missing`.
- تست: `test_phase2_regressions.py` (بخش‌های rating/warnings), `test_phase3_*`.

### `catalog_scraper/people.py`
- هدف: نرمال‌سازی و تطبیق افراد (کارگردان/بازیگر) و جلوگیری از تکرار نقش‌ها؛ `person_name_norm`, `person_row`, `merge_people`.
- ورودی: لیست افراد؛ خروجی: دادهٔ افراد برای Store. دسترسی مستقیم به DB ندارد. تست: `test_cast_dedupe` و
  تست‌های people/metadata.

### `catalog_scraper/tmdb.py`
- هدف: غنی‌سازی اختیاری TMDB از طریق API با کلید/پراکسی محلی؛ فقط فیلدهای خالی.
- خطا: خطای HTTP/کلید → نادیده/لاگ. شبکه: بله (proxy). DB از طریق `enrich_title` و Store. تست: `test_phase2_metadata_quality.py`.
- محدودیت: امتیاز TMDB هرگز `imdb_rating` را عوض نمی‌کند؛ تماس زنده تست نشده است.

### `catalog_scraper/media.py`
- هدف: دریافت/اعتبارسنجی/تبدیل پوستر، بنر، عکس افراد و تریلر؛ `fetch_image`, `validate_image`,
  `probe`, `validate_video`, `compress`, `fetch_trailer`.
- ورودی: URL/مسیر/تنظیمات؛ خروجی: فایل WebP/MP4 + وضعیت. FS: `catalog/media/...`؛ شبکه: بله؛
  وابستگی: Pillow، ffmpeg/ffprobe، `http`, `integrity`, `media_state`.
- خطا: تصویر نامعتبر/HTML/placeholder → رد؛ تریلر نامعتبر → حفظ قبلی. تست: `test_phase2_native_media.py`,
  `test_phase2_media_audit.py`.

### `catalog_scraper/media_state.py`
- هدف: قواعد صریح دسترسی فایل و دانلود (بدون حذف/بازنویسی خودکار).
- ثابت‌ها/توابع: `STATE_*`, `ALL_STATES`, `STATE_METADATA_*`, `DOWNLOAD_*`, `version_identity`,
  `root_connected`, `classify_media`, `classify_availability`, `download_action`, `run_locked_download`,
  `classify_download_state`.
- ورودی: مسیر/ریشه/پروب/هش؛ خروجی: dict وضعیت/اقدام. FS: آمار/هش فایل. DB/شبکه: ندارد.
- تست: `test_media_states_version_identity_and_download_guards`, تست‌های phase3.

### `catalog_scraper/integrity.py`
- هدف: نوشتن امن فایل: `FileReplacementError`, `destination_lock`, `unique_temp_path`, `atomic_replace`,
  اعتبارسنجی مسیر مقصد/منبع.
- خطا: `FileReplacementError` هنگام قفل/خطای جایگزینی. FS: بله. تست: `test_phase2_regressions.py`
  (locked destination), تست‌های native.

### `catalog_scraper/plugins.py`
- هدف: بارگذاری امن افزونه‌های اسکرپر (`.py`, `.yaml`, `.yml`, `.json`), اعتبارسنجی، تبدیل به `LoadedPlugin`.
- ورودی: `plugins_dir`/تنظیمات؛ خروجی: فهرست/پارسر. FS: خواندن افزونه‌ها. خطا: افزونه نامعتبر با
  وضعیت خطا در گزارش. تست: `test_plugins.py`.

### `catalog_scraper/qa.py`
- هدف: گزارش کیفیت (`build_report`): آمار، پوشش، خطاها، سالم بودن، خروجی JSON/متن.
- ورودی: Store/Settings؛ خروجی: dict/فایل. DB: خواندن. FS: خروجی گزارش. خطا: مقاوم به جدول‌های خالی.
- تست: تست‌های `test_phase3_e2e.py`.

### `catalog_scraper/matchdoc.py`
- هدف تولید راهنمای اتصال دسکتاپ با `build_markdown` و `write_integration_md` است.
- از Store آمار و نمونهٔ لینک می‌خواند و در پوشهٔ کاتالوگ `INTEGRATION.md` می‌نویسد.
  شبکه ندارد. خطای فایل به فراخواننده برمی‌گردد. آزمون `test_export_handles_empty_and_populated_site_counts` مسیر خروجی Runner را پوشش می‌دهد.

### `catalog_scraper/utils.py`
- هدف: ابزارهای مشترک: `stable_id`, `log_operation`, `sanitize_sensitive`, لاگ‌گیری، زمان/متن.
- ورودی: مقادیر؛ خروجی: UUIDv5 پایدار/خط لاگ JSONL/متن پاک. FS: فقط از طریق logger. تست: تست‌های
  utils/log (در `test_phase3_extended.py` و ...).

### `catalog_scraper/sites.yaml` / `.env.example` / مستندات همراه
- `sites.yaml`: تعریف f2m و zard (base, aliases, login/profile, listing, pagination, regexها,
  `gateway_quality`, `requires_iran_ip`, sitemap, counters).
- `.env.example`: الگوی تنظیمات محیطی؛ فیلدهای ورود خالی‌اند.
- `SELECTORS.md`, `SCRAPER_PLUGIN_GUIDE.md`, `README.md`: حقایق سلکتورها و راهنمای افزونه/CLI.

## ۲. اسکریپت‌های `scripts/`

| فایل | هدف | DB/FS/شبکه | وضعیت/تست |
|---|---|---|---|
| `audit_duplicates.py` | ممیزی فقط‌خواندنی تکراری‌ها؛ خروجی JSON/گزارش | DB `ro`, FS | `VERIFIED`؛ تست phase3 |
| `audit_media_consistency.py` | ممیزی فایل‌های رسانه در برابر DB | DB/FS | `VERIFIED` روی تولید (گزارش فاز ۲) |
| `audit_ratings.py` | ممیزی خارج از بازه/دقت/ناسازگاری امتیاز IMDb | DB `ro`/FS | `VERIFIED` (گزارش فاز ۱) |
| `repair_ratings.py` | تعمیر کنترل‌شده رده/امتیاز با dry-run پیش‌فرض | DB (فقط با اعمال صریح)/FS | `VERIFIED` dry-run؛ اعمال روی تولید نشده |
| `repair_documentary.py` | تعمیر `is_documentary` با شواهد و صف بازبینی | DB/FS | `VERIFIED` dry-run؛ اعمال نشده |
| `merge_catalog_dbs.py` | مرج کنترل‌شده پایگاه‌داده‌های کاتالوگ | DB/FS | `VERIFIED` در تست‌ها؛ روی تولید نه |
| `bench_phase3.py` | بنچمارک ایزوله ۱۶k با/بدون ایندکس | DB موقت/FS | `VERIFIED` (`bench_phase3.json`) |
| `plugins/hexdl_documentary.py` | افزونه واردات دستی HexDL | DB/FS | `VERIFIED` با fixture مصنوعی |
| `validate_docs.py` | اعتبارسنجی مستندات (فاز ۴) | FS/AST/DB موقت | `VERIFIED` پس از اجرا |
| اسکریپت‌های debug/discover/probe | ابزارهای یک‌بارمصرف کشف/عیب‌یابی | متغیر (شبکه/FS) | `NOT VERIFIED` در این فازها |

## ۳. ماژول‌های Rust (`src-tauri/src/`)

| مسیر | هدف/مسئولیت | وضعیت |
|---|---|---|
| `main.rs`, `lib.rs` | ورود، ساخت وضعیت، ثبت `invoke_handler` و فرمان‌ها | آزمون Windows |
| `state.rs`, `models.rs` | وضعیت برنامه/مدل‌های داده و ترجمه خطا | بررسی کد |
| `db/mod.rs` | اتصال SQLx به `cinematec.db`، اسکیمای کتابخانه/جدول‌ها | بررسی کد |
| `commands/catalog.rs` | وضعیت/اجرا/همگام‌سازی کاتالوگ با موتور پایتون، خواندن گزارش/خطا، retry خطا | بررسی کد |
| `commands/media.rs` | مدیریت آیتم‌های کتابخانه، اسکن/جست‌وجو/پخش/جزئیات | بررسی کد |
| `commands/film2media.rs` | پل قدیمی F2M دسکتاپ (`f2m_*`) و اجرای اسکرپر | بررسی کد |
| `commands/local_assets.rs` | پوستر/بنر محلی، دریافت TMDB، فیلتر `looks_kids` (خط ۲۷۵) | آزمون رده سنی |
| `commands/drives.rs`, `mover.rs` | شناسایی درایو، اسکن/جابجایی امن فایل‌ها با checksum | بررسی کد |
| `commands/settings.rs` | خواندن/نوشتن تنظیمات برنامه | بررسی کد |
| `commands/extension_bridge.rs`, `commands/site_profiles.rs`, `commands/tmdb.rs` | افزونه مرورگر، پلاگین‌ها، TMDB | بررسی کد |
| `commands/*` دیگر | طبق فهرست پوشه `src-tauri/src/commands/` (~۲۴ ماژول) | بررسی کد |
| `backend_tests.rs` | تست‌های واحد Rust | [نتایج](../qa/TEST_RESULTS.md) |

جزئیات معماری Rust در `TAURI_RUST_BACKEND.md` ریشه پروژه و [معماری سیستم](SYSTEM_ARCHITECTURE.md) است.

## ۴. فرانت‌اند و ابزارها

- `src/`: اجزای React/TS؛ نقطه شروع `index.html` → `src/main.tsx`/`src/App.tsx` (طبق پروژه Vite)؛
  فقط `npx tsc --noEmit` پاس شده و رفتار تعاملی تست نشده است.
- `server.ts`: سرور Express برای اجرای وب/توسعه با Vite middleware و APIهای کمکی.
- `scraper/film2media/`: پیاده‌سازی قدیمی پایتون F2M (UUIDv5، کپچا، خروجی JSON)؛ موتور جدید جایگزین
  عملکردی آن است (`REPORTED`).
- `extension/`: افزونه مرورگر برای گرفتن/واردات؛ در این فازها تست نشده است (`NOT VERIFIED`).
