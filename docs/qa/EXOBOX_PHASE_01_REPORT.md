# گزارش فاز ۱ EXOBOX — بازیابی، سلامت پایگاه‌داده، اصلاح اسکرپرها و تست رگرسیون

تاریخ: ۲۰۲۶-۱۲-۲۰
محیط: کامپیوتر اصلی (`Rayaneh_Komak`)، مسیر محلی `G:\ExoBox\exobox apps 2\orgnizerbox`، Python 3.13.14
گزارش‌های مرتبط: `docs/qa/PRIMARY_COMPUTER_RECOVERY.md`، `docs/qa/BASELINE_TEST_RESULTS.md`

---

## ۱. خلاصه اجرایی

- پایگاه‌داده تولیدی واقعی روی کامپیوتر اصلی پیدا شد: `D:\DOWNBOX\data\catalog.sqlite3` با **۱۶٬۲۱۵ عنوان**. گزارش‌های قبلی روی لپ‌تاپ فقط پایگاه‌داده pilot پروژه (۵ عنوان) را دیده بودند.
- اختلاف تاریخی ۱۲۴ عنوان کاملاً توضیح داده شد: اتحاد دو منبع اصلی ۱۶٬۰۹۱ عنوان است؛ ۵۲ عنوان فقط از HexDL آمده و ۷۲ عنوان هیچ منبعی ندارند (۱۶٬۰۹۱ + ۵۲ + ۷۲ = ۱۶٬۲۱۵).
- از پایگاه‌داده تولیدی بکاپ بومی SQLite گرفته و تأیید شد (integrity `ok`، صفر نقض کلید خارجی). پایگاه‌داده تولیدی در این فاز تغییر نکرد.
- تست‌های رگرسیون جدید برای مهاجرت اسکیما، جداسازی خرابی منابع، آمار، پلاگین HexDL و اسکریپت‌های تعمیر نوشته شد.
- باگ‌های تأییدشده اصلاح شدند: `is_documentary = ... else 1` در پلاگین HexDL، استخراج امتیاز سایت به‌جای IMDb در HexDL، شمارش `titles_by_site` با منابع یتیم، نبود rollback در مهاجرت ناموفق، و fallbackهای پارسر Zard برای ساختار fixture.
- نتیجه تست‌ها: خط پایه **۱۳۳ PASS / ۳ FAIL** → پس از اصلاحات **۱۷۰ PASS / ۰ FAIL**. `tsc --noEmit` بدون خطا.

---

## ۲. اعتبارسنجی محیط و بازیابی کارهای قبلی

جزئیات کامل در `PRIMARY_COMPUTER_RECOVERY.md`. خلاصه:

- مسیر محلی `G:` است (نه SMB)، دیسک ۱۵۶GB آزاد، Git وجود ندارد.
- Python 3.13.14، Node v26.13.0، ffmpeg/ffprobe موجود؛ `cargo`/`rustc` نصب نیست.
- برنامه `cinematec-organizer.exe` در حال اجرا بود؛ اسکرپر متوقف بود.
- کارهای پایتون فازهای ۱، ۲ و ۳ در پروژه موجود و با تست‌ها تأیید شدند. تغییر Rust فاز ۲ موجود است ولی بیلد نشد.
- پلاگین HexDL فقط در `%APPDATA%\com.cinematec.organizer\scrapers\hexdl_documentary (1).py` نصب شده بود؛ اصلاحیه در `scripts/plugins/hexdl_documentary.py` ثبت و روی نسخه نصب‌شده اعمال شد. نسخه اصلی بکاپ شد.

---

## ۳. خط پایه تست‌ها (قبل از تغییرات)

`python -m pytest catalog_scraper/tests -q` → **133 passed, 3 failed in 26.56s**

سه شکست (جزئیات کامل در `BASELINE_TEST_RESULTS.md`):

1. `test_phase3_e2e.py::test_phase3_isolated_e2e_30_steps` — فیلتر `has_poster=True` برای Dexter صفر نتیجه می‌داد چون در ستاپ تست پوستر Dexter دانلود نشده بود.
2. `test_zard_parse.py::test_detail_basics` — fixture ساختگی از `.zn-info`/`.zn-cast` و خط «کارگردان: …» استفاده می‌کند؛ پارسر فقط `.zh-*` را می‌شناخت.
3. `test_zard_parse.py::test_cast_dedupe` — همان مشکل انتخابگر `.zn-cast`.

هر سه از پیش موجود بودند و ربطی به تغییرات این فاز نداشتند.

---

## ۴. هویت پایگاه‌داده و بکاپ

### کاندیدها (بررسی read-only)
- **تولیدی:** `D:\DOWNBOX\data\catalog.sqlite3` — ۴۱۶٬۷۸۰٬۲۸۸ بایت + WAL ۸۴MB، اسکیما ۴، اسکرپر ۱٫۱٫۳، ۱۶٬۲۱۵ عنوان، ۲۲٬۵۳۲ منبع، ۲۳۰٬۵۵۵ لینک، ۲۱٬۵۷۹ نسخه، ۴۳٬۷۷۳ رسانه، ۱۳٬۸۵۹ تریلر. `settings.json` (`storage_dir: D:\DOWNBOX\data`) و `report.json`/`manifest.json`/`catalog_run.log` همین مسیر را نشان می‌دهند.
- `D:\DOWNBOX\data\catalog.sqlite3.bak-20261219` — بکاپ ۴۰۲MB با اسکیمای ۴ و همان جداول کاتالوگ.
- `%APPDATA%\com.cinematec.organizer\cinematec.db` — ۷۷MB؛ جداول کتابخانه/دانلود خود برنامه (`media_items`، `f2m_items`، `actors`، `seasons`…)؛ کاتالوگ اسکرپر نیست.
- `catalog\catalog.sqlite3` — ۲٫۶MB، اسکیما ۳، ۵ عنوان؛ باقی‌مانده pilot قدیمی و پایگاه‌داده فعال برنامه نیست.

### بکاپ جدید (قبل از هرگونه تغییر احتمالی)
- مسیر: `docs/qa/backups/catalog_prod_before_phase1_20261220-100003.sqlite3`
- اندازه: ۴۱۶٬۸۱۳٬۰۵۶ بایت
- sha256: `b5f715230a5989c2fa417795bf50b8fec11d0e488affba98637743e6cf32cc1a`
- ساخت با SQLite Backup API از اتصال read-only؛ نتیجه بررسی: `integrity_check = ok`، `foreign_key_check = 0`، اسکیما ۴، titles 16215، sources 22532، links 230555، versions 21579، assets 43773، trailers 13859.
- mtime و اندازه پایگاه‌داده تولیدی و WAL پس از کار ثابت ماند (تغییر نکرد).

---

## ۵. ممیزی آمار و ریشه اختلاف ۱۲۴ عنوان

روی یک اسنپ‌شات ثابت از پایگاه‌داده تولیدی:

| شاخص | تعداد |
|---|---|
| کل عنوان‌ها | ۱۶٬۲۱۵ (۱۲٬۸۸۲ فیلم، ۳٬۳۳۳ سریال) |
| f2m (عنوان متمایز) | ۱۱٬۱۵۷ |
| zard (عنوان متمایز) | ۹٬۹۲۸ |
| اشتراک f2m و zard | ۴٬۹۹۴ |
| اتحاد f2m ∪ zard | ۱۶٬۰۹۱ |
| فقط hexdl_doc | ۵۲ |
| عنوان بدون منبع | ۷۲ |
| عنوان دارای منبع | ۱۶٬۱۴۳ |
| منابع یتیم | ۰ |
| ردیف‌های منبع تکراری (همان site+title با URL متفاوت) | ۲۲۹ گروه (۷۵ f2m + ۱۵۴ zard)؛ همان (site,url) تکراری: ۰ |
| منابع by site | f2m 11,244 / zard 10,115 / hexdl_doc 88 / tmdb 1,085 |

**توضیح ۱۲۴:** `۱۶٬۲۱۵ − ۱۶٬۰۹۱ = ۱۲۴` = ۵۲ عنوان فقط HexDL + ۷۲ عنوان بدون منبع. این عدد حاصل جمع‌زدن اشتباه دو منبع اصلی با کل جدول عنوان‌هاست، نه از دست رفتن رکورد.

**اصلاح آمار:** `Store.stats()["titles_by_site"]` قبلاً منابع یتیم (title_id بدون ردیف در titles) را هم می‌شمرد. اکنون با `JOIN titles` شمارش می‌شود. تست‌های جدید `test_phase1_stats.py` تعریف همه شاخص‌ها را پوشش می‌دهند: دیتابیس خالی، یک عنوان/یک منبع، چند منبع، عنوان بدون منبع، منبع تکراری با URL متفاوت، چند نسخه/چند لینک، منبع یتیم، و تطابق `stats()` با SQL مستقیم و `v_catalog`.

---

## ۶. اسکیما و مهاجرت

- پایگاه‌داده تولیدی اسکیمای ۴ دارد؛ کد فعلی `SCHEMA_VERSION = 5` است (افزودن ستون‌ها/جداول رده سنی و هشدارها + ایندکس‌ها). مهاجرت افزایشی است و داده‌ها را پاک نمی‌کند.
- **اصلاح:** `Store.__init__` اکنون مهاجرت را داخل تراکنش `BEGIN IMMEDIATE` اجرا می‌کند و در صورت خطا rollback کرده و اتصال را می‌بندد. قبلاً یک مهاجرت نیمه‌کاره می‌توانست ستون‌ها را اضافه‌شده باقی بگذارد.
- تست‌های جدید `test_phase1_migration.py` روی دیتابیس‌های disposable با ساختار تاریخی ۳ و ۴:
  - ارتقای ۳→۵ و ۴→۵ با حفظ عنوان/منبع/نسخه/لینک، افزودن ستون‌ها و جداول جدید، سالم بودن `v_catalog` و integrity/FK، و idempotent بودن اجرای دوم.
  - رد اسکیمای جدیدتر (۶) بدون تغییر داده یا اسکیما.
  - مهاجرت ناموفق: rollback کامل، باقی ماندن `schema_version=4` و امکان ارتقای موفق در باز شدن بعدی.
- **نکته:** پایگاه‌داده تولیدی عمداً ارتقا داده نشد؛ اولین باز شدن با کد جدید آن را به ۵ می‌برد (بکاپ آماده است).

---

## ۷. اصلاحات ZardFilm

- طبقه‌بندی مستند مبتنی بر ژانر (بدون متن منو) و جداسازی لینک دوبله/زیرنویس بر اساس جعبه‌ها از فاز ۱ موجود بود و تست‌های آن (`test_zard_nav_keyword_does_not_mark_documentary`، `test_zard_dexter_links_split_by_audio_and_season`) پاس می‌شوند.
- **اصلاح جدید:** پشتیبانی از ساختار `.zn-info`، `.zn-cast` و خطوط برچسب‌دار ساده (`کارگردان: ...`) در `parsers/zard.py`؛ دو تست قدیمی `test_detail_basics` و `test_cast_dedupe` پاس شدند.
- عدد تاریخی «۶۸ لینک Dexter» با fixture فعلی بازتولید نشد: fixture ۶۶ لینک ۴۸۰/۷۲۰ (۳۴ زیرنویس + ۳۲ دوبله) و ۹۹ لینک با احتساب ۱۰۸۰ دارد. ثبت به‌عنوان NOT REPRODUCED. بررسی زنده Zard انجام نشد (نیاز به IP ایران؛ در لاگ قبلی HTTP 451).

---

## ۸. اصلاحات Film2Media و HexDL

### Film2Media
- تست‌های موجود جداسازی امتیاز IMDb از امتیاز سایت (`test_legacy_parser_ignores_generic_rating_classes`، `test_f2m_parser_rating_requires_imdb_context`) پاس هستند؛ مقدار ۹٫۵۱ برای امتیاز سایت دیگر IMDb ذخیره نمی‌شود.

### HexDL (پلاگین نصب‌شده در AppData)
- **باگ تأییدشده ۱:** `is_documentary = ... else 1` باعث می‌شد همه صفحه‌ها (حتی صفحات «درباره ما» و «تبلیغات») مستند ثبت شوند. اصلاح: `else 0` و تشخیص از ژانر/مسیر آرشیو مستند؛ همچنین صفحه‌های غیرعنوان (بدون عنوان/سال/ژانر/لینک) با خطای روشن رد می‌شوند.
- **باگ تأییدشده ۲:** هر `aggregateRating` سایت (از جمله امتیاز رضایت ۹٫۵۱) به‌عنوان IMDb ذخیره می‌شد. اصلاح: `_extract_imdb_rating` فقط از شواهد صریح IMDb (برچسب متنی IMDb، عنصر DOM با نام imdb، یا aggregateRating متعلق به شیء با ارجاع imdb.com) استفاده می‌کند؛ مقدار خارج از بازه ۰<r≤10 رد می‌شود و هیچ گرد کردن/تقسیم حدسی انجام نمی‌شود.
- تست‌های جدید `test_phase1_hexdl_plugin.py` با fixture ساختگی و برچسب‌دار synthetic (HTML اصلی HexDL در پروژه نبود): عدم مستندسازی صفحه عادی، تشخیص مستند با ژانر/URL، رد امتیاز رضایت سایت، پذیرش IMDb صریح و ارقام فارسی، رد مقدار خارج بازه، رد صفحه غیرعنوان.
- نسخه پروژه `scripts/plugins/hexdl_documentary.py` و نسخه نصب‌شده AppData یکسان‌اند (sha256 `b2e9b4be...`). نسخه اصلی قبل از اصلاح: `docs/qa/backups/hexdl_documentary_plugin_original_20261220.py`.

---

## ۹. جداسازی خرابی منابع (Source Failure Isolation)

تست‌های جدید `test_phase1_source_failures.py` با پاسخ‌های mocked و retry محدود:

- HTTP 200 محتوای معتبر → برگشت محتوا.
- HTTP 200 خالی و HTML خراب → بدون کرش در کلاینت/پارسر.
- 403/404 غیر چالشی → `HttpError` بدون تلاش بی‌پایان (۱ درخواست).
- 403 چالشی، 429، 500، 503 → تلاش محدود به `max_retries` سپس `Blocked`.
- 451 → `GeoBlocked` فوری و توقف فقط همان منبع (تست E2E مرحله ۱۷-۱۸ هم منبع دیگر را ادامه می‌دهد).
- timeout اتصال → تلاش محدود سپس `HttpError`.
- 200 چالشی Cloudflare/Anubis → هرگز محتوای معتبر تلقی نمی‌شود (`Blocked`).

---

## ۱۰. داده‌های تاریخی: dry-run فقط (بدون تغییر تولید)

اسکریپت‌ها روی `D:\DOWNBOX\data\catalog.sqlite3` به‌صورت read-only/dry-run اجرا شدند:

- `scripts/repair_documentary.py` → **۷٬۰۴۸ اصلاح پیشنهادی** (۷٬۰۴۶ مورد ۱→۰ و ۲ مورد ۰→۱) و **۷۷۰ مورد بازبینی** (ژانر خالی). توزیع آلودگی: zard 7014 دارای ژانر + 713 بدون ژانر، f2m 2986 + 4، hexdl 60 + 28 (برای عنوان‌های مشترک ممکن است جمع منابع از تعداد عنوان بیشتر باشد).
- `scripts/audit_ratings.py` → ۱۶٬۲۱۵ عنوان بررسی شد: `out_of_range=6` (همه ۰٫۰)، `excessive_precision=22`، `site_score_mismatch=5206` (اطلاعاتی)، `missing=1919`. اجرای اسکریپت بهینه شد (LEFT JOIN به‌جای زیرکوئری همبسته) تا روی پایگاه‌داده تولیدی قابل اجرا باشد.
- `scripts/repair_ratings.py` (جدید) → dry-run: ۶ مورد خارج از بازه (۰٫۰) قابل پاک‌سازی، ۲۲ مورد اعشار بیش از یک رقم فقط برای بازبینی. `--apply` فقط مقدارهای تأییدشده خارج بازه را پاک می‌کند، اول بکاپ بومی می‌سازد و تکرار آن بی‌خطر است.
- HexDL در تولید: ۸۸ منبع، همه ۸۸ عنوان `is_documentary=1`؛ ۳۵ عنوان عنوان_en/سال ندارند (صفحات غیرعنوان) و ۲۸ مورد ژانر خالی دارند. این‌ها نیاز به بازبینی/پاک‌سازی دستی دارند و خودکار تغییر نکردند.
- `scripts/repair_ratings.py` و `repair_documentary.py` روی دیتابیس موقت در تست‌ها آزمایش شدند (`test_phase1_repair_scripts.py`): dry-run بدون تغییر، apply با بکاپ، تکرار بی‌اثر و عدم تغییر موارد بدون شواهد.
- هیچ اصلاح انبوهی روی پایگاه‌داده تولیدی اعمال نشد (طبق دستور).

---

## ۱۱. فایل‌های تغییرکرده و جدید

تغییرکرده:
- `catalog_scraper/store.py` — `titles_by_site` با JOIN به titles؛ شروع صریح تراکنش مهاجرت و rollback/close در خطا.
- `catalog_scraper/parsers/zard.py` — `.zn-cast`/`.zn-info` و fallback کارگردان/نویسنده برای خطوط برچسب‌دار.
- `catalog_scraper/tests/test_phase3_e2e.py` — ستاپ تست: ثبت پوستر تأییدشده برای Dexter.
- `scripts/audit_ratings.py` — بهینه‌سازی کوئری برای دیتابیس بزرگ.
- پلاگین نصب‌شده AppData: `scrapers\hexdl_documentary (1).py` — هم‌سان با اصلاحیه.

جدید:
- `scripts/plugins/hexdl_documentary.py` (نسخه اصلاح‌شده و قابل ردیابی)
- `scripts/repair_ratings.py`
- `catalog_scraper/tests/test_phase1_migration.py`
- `catalog_scraper/tests/test_phase1_source_failures.py`
- `catalog_scraper/tests/test_phase1_stats.py`
- `catalog_scraper/tests/test_phase1_hexdl_plugin.py`
- `catalog_scraper/tests/test_phase1_repair_scripts.py`
- `docs/qa/PRIMARY_COMPUTER_RECOVERY.md`
- `docs/qa/BASELINE_TEST_RESULTS.md`
- `docs/qa/EXOBOX_PHASE_01_REPORT.md` (این فایل؛ گزارش قدیمی به `EXOBOX_PHASE_01_REPORT_LAPTOP_ARCHIVE.md` منتقل شد)
- `docs/qa/phase1_production_audit_summary.json`
- `docs/qa/phase1_audit_commands.log`
- `docs/qa/backups/catalog_prod_before_phase1_20261220-100003.sqlite3`
- `docs/qa/backups/hexdl_documentary_plugin_original_20261220.py`

---

## ۱۲. دستورها و نتایج واقعی

| دستور | نتیجه |
|---|---|
| `python -m pytest catalog_scraper/tests -q` (خط پایه) | 133 passed, 3 failed in 26.56s |
| `python -m pytest catalog_scraper/tests -q` (نهایی) | **170 passed in 14.25s** |
| `python -m pytest catalog_scraper/tests/test_phase1_migration.py` (درون مجموعه) | 4 passed |
| `python -m pytest catalog_scraper/tests/test_phase1_source_failures.py` | 13 passed |
| `python -m pytest catalog_scraper/tests/test_phase1_stats.py` | 6 passed |
| `python -m pytest catalog_scraper/tests/test_phase1_hexdl_plugin.py` | 9 passed |
| `python -m pytest catalog_scraper/tests/test_phase1_repair_scripts.py` | 2 passed |
| `python -m pytest catalog_scraper/tests/test_phase3_e2e.py` | 1 passed (قبلاً fail) |
| `python -m pytest catalog_scraper/tests/test_zard_parse.py` | 5 passed (قبلاً 2 fail) |
| `npx tsc --noEmit` | exit 0 |
| `python -m compileall -q catalog_scraper scripts/plugins ...` | موفق |
| `python scripts/repair_documentary.py --db D:/DOWNBOX/data/catalog.sqlite3 --json` | dry-run، fixes=7048، review=770 |
| `python scripts/audit_ratings.py --db D:/DOWNBOX/data/catalog.sqlite3 --json` | 16215 بررسی؛ out_of_range=6، excessive_precision=22، site_score_mismatch=5206، missing=1919 |
| `python scripts/repair_ratings.py --db D:/DOWNBOX/data/catalog.sqlite3 --json` | dry-run، fixes=6، review=22 |
| بکاپ بومی + `PRAGMA integrity_check`/`foreign_key_check` | ok / 0 violation |
| `cargo`/`rustc` | موجود نیست؛ بیلد Rust اجرا نشد |

---

## ۱۳. موارد باز و ریسک‌ها

- آلودگی تاریخی `is_documentary` (۷٬۰۴۸ قابل‌اصلاح + ۷۷۰ نیازمند بازبینی)، ۶ امتیاز خارج بازه، ۲۲ امتیاز با اعشار مشکوک و ۳۵ صفحه غیرعنوان HexDL در پایگاه‌داده تولیدی باقی مانده‌اند؛ اعمال repair نیاز به تصمیم/اجرای جداگانه دارد (بکاپ موجود است).
- اسکیمای پایگاه‌داده تولیدی ۴ است؛ با اولین اجرای کد جدید به ۵ ارتقا می‌یابد. روی کپی/دیتابیس موقت تست شده ولی روی خود تولید اجرا نشده تا مالکیت کاربر حفظ شود.
- ۲۲۹ گروه منبع تکراری (یک عنوان با چند URL از یک سایت، عمدتاً مجموعه‌ها/صفحات تکراری f2m و zard) فقط شناسایی شد؛ ادغام خودکار انجام نشد.
- HexDL HTML واقعی برای تست در دسترس نبود؛ fixtureها synthetic هستند و اسکرپ زنده HexDL/Zard/F2M در این فاز اجرا نشد.
- لاگین/کپچای زنده F2M و نوتیف صدا در این فاز تست نشد.
- بیلد Rust و UI دسکتاپ تأیید نشد (`cargo` نیست)؛ تغییر `local_assets.rs` فاز ۲ بدون بیلد مانده است.
- عدد تاریخی ۶۸ لینک Dexter با fixture فعلی (۶۶ لینک ۴۸۰/۷۲۰، ۹۹ با ۱۰۸۰) بازتولید نشد.
- هیچ مخزنی برای Git وجود ندارد؛ تغییرات قابل commit/بازبینی در تاریخچه نیستند.

---

PHASE 1 PARTIALLY VERIFIED
