# نتایج آزمون بازیابی EXOBOX / DOWNBOX

**PARTIALLY VERIFIED** — اصلاحات روی checkout و کپی موقت SQLite آزمون شدند. آزمون ساخت و دستیابی واقعی به رسانه در بخش‌های جدا ثبت شده‌اند.

## خط پایه و محیط

- مسیر سورس `G:\ExoBox\exobox apps 2\orgnizerbox` و فایل SQLite تولید `D:\DOWNBOX\data\catalog.sqlite3` تأیید شدند. `PRAGMA journal_mode` مقدار `wal` داد و `titles_fts` از FTS5 استفاده می‌کند. checkout فاقد فرادادهٔ Git بود و مقایسهٔ تغییرات نسبت به Git در این مسیر در دسترس نبود. دستور محلی `AGENTS.md` در ریشه و اجداد مربوط پیدا نشد.
- نسخهٔ تنظیمات Tauri برابر 1.1.7 است. Rust از `find_catalog_root` و `find_python` استفاده می‌کند و دستور `python -m catalog_scraper` را با `PYTHONPATH` ریشهٔ انتخاب‌شده و پوشهٔ افزونه‌های AppData اجرا می‌کند. مسیر ورود Python، `catalog_scraper/__main__.py` و سپس `cli.py` است. در این نشست فرایند دسکتاپ فعال نبود و مسیر یا interpreter فرایند نصب‌شده مستقیماً مشاهده نشد. در shell حاضر override یافت نشد و در پوشهٔ `bin` برنامه Python وجود نداشت. fallback قابل مشاهده Python 3.13.14 از Python Software Foundation بود.
- Python 3.13.14، SQLite 3.50.4، requests 2.34.2، BeautifulSoup 4.15.0، lxml 6.2.1، PyYAML 6.0.3، python-dotenv 1.2.4، Pillow 13.0.0، jdatetime 6.1.1، pytest 9.2.0، FFmpeg/FFprobe 9.0.2 و Node v26.13.0 مشاهده شدند. افزونهٔ AppData با نسخهٔ 2026-12-19.2 با checkout نسخهٔ 2026-12-21.1 تفاوت دارد.

## نتایج

| آزمون | نتیجه | برچسب |
|---|---|---|
| خط پایهٔ Python، پیش از ویرایش سورس | 250 پاس، 0 شکست، 0 skip در 28.96 ثانیه | VERIFIED |
| اولین اجرای پنج رگرسیون روی خط پایه | 4 شکست و 1 پاس. تست اولیهٔ خطا بعداً برای آشکار کردن برخورد کلید تقویت شد | REPRODUCED |
| اولین اجرای گروه HTTP پس از تغییرات | 3 شکست و 20 پاس. شاخهٔ توقف retry در handler اشتباه قرار گرفته بود و اصلاح شد | FAILED / FIXED AND TESTED |
| گروه متمرکز HTTP و صف | 23 پاس | FIXED AND TESTED |
| کل آزمون‌های Python پس از اصلاح | 267 پاس، 0 شکست و 0 skip در 59.14 ثانیه در اجرای نهایی | FIXED AND TESTED |
| compile پایتون، شامل اسکریپت ممیزی | پاس با `compile` روی فایل‌های Python و بدون تولید pyc | VERIFIED |
| کپی یکپارچهٔ تولید در پوشهٔ موقت | `integrity_check=ok`، `foreign_key_check=0`، 16,225 عنوان، 2,029 کامل به تعریف ثبت‌شده و claim ایزولهٔ 10 ردیف | VERIFIED |
| TypeScript | `npm run lint` پاس | VERIFIED |
| Rust، تلاش نخست | وابستگی `getrandom` به علت نبود `dlltool.exe` در PATH کامپایل نشد. مسیر MinGW مستند اضافه شد | FAILED |
| Rust، اجرای دوبارهٔ GNU با فیلتر `catalog` | 4 پاس، 0 شکست، 0 ignored، 75 خارج از فیلتر. هشدار linker دربارهٔ چند manifest در `.rsrc` مانع آزمون نشد | VERIFIED |
| اعتبارسنجی مستندات | `python scripts/validate_docs.py` پاس | VERIFIED |
| رفتار مدیای عمومی | 0 تریلر جدید اعتبارسنجی‌شده. مسیرهای 503/403/451 و نمونهٔ HexDL در گزارش ریشه‌یابی ثبت شدند | PARTIALLY VERIFIED |
| اجرای رابط دسکتاپ و HLS عمومی | مشاهده نشد | NOT VERIFIED |

تست‌ها سرور localhost، بدنه‌های کنترل‌شده و ویدئوهای تولیدشده با FFmpeg را پوشش دادند. موارد موجود شامل redirect، حفظ query امضاشده، MP4، HLS شفاف، فایل ناقص، reuse فایل معتبر، توقف هنگام قطع رسانه و انتشار اتمی‌اند. پوشش جدید شامل پاسخ‌های 403/404/410/429/503، cooldown پس از redirect، میزبان سالم، `Retry-After`، claim همزمان، fallback، lease منقضی، حل خطا، اثر TMDB، منبع نامنتسب، فقدان فایل، volume قطع‌شدهٔ شبیه‌سازی‌شده و تفکیک غیبت صریح است. [آزمون‌های جدید](../../catalog_scraper/tests/test_catalog_recovery.py) · [آزمون‌های MP4 و HLS](../../catalog_scraper/tests/test_trailer_repair.py)

آزمون‌های Rust کپی بدون overwrite رسانه، کپی snapshot با WAL، اولویت فایل محلی هنگام نبود فراداده و همگام‌سازی عنوان‌های دو منبع را پوشش دادند. این اجرا با toolchain مستند Windows GNU و MinGW نسخهٔ 16.2.0 انجام شد.

## فایل‌های تغییرکرده

| مسیر | توابع و رفتار |
|---|---|
| [http.py](../../catalog_scraper/http.py) | `HttpClient.download`، `_public_trailer_response` و `public_trailer_page`، توقف میزبان و درخواست HTTP عمومی |
| [media.py](../../catalog_scraper/media.py) | `fetch_trailer`، ثبت نتیجه، retry، دلیل HTTP و embed خارجی |
| [store.py](../../catalog_scraper/store.py) | `claim_media`، `finish_trailer_claim`، UPSERTها، سازگاری شناسه‌ها، `reconcile_missing_trailers`، خطاها، view و گزارش ذخیره‌سازی |
| [pipeline.py](../../catalog_scraper/pipeline.py) | `run_parallel`، `_trailer_worker`، `_refresh_stale_trailer` |
| [tmdb.py](../../catalog_scraper/tmdb.py) | `enrich_title`، حفظ تاریخچهٔ نامزدها و پرهیز از تبدیل اطلاعات نامعلوم به غیبت قطعی |
| [catalog.rs](../../src-tauri/src/commands/catalog.rs) | `catalog_status_of`، `catalog_errors_retry`، `storage_report_impl` و `sync_catalog` |
| [Film2MediaWorkspace.tsx](../../src/components/Film2MediaWorkspace.tsx) · [types.ts](../../src/lib/desktop/types.ts) | اتصال فیلدهای کارت TMDB و نمایش واحد شمارش رسانه |
| [test_parallel.py](../../catalog_scraper/tests/test_parallel.py) · [test_catalog_recovery.py](../../catalog_scraper/tests/test_catalog_recovery.py) | انتظارِ صحیح برای TMDB ناموفق و رگرسیون‌های صف و رسانه |
| [audit_catalog_recovery.py](../../scripts/audit_catalog_recovery.py) | ممیزی SQL و فایل‌های ثبت‌شده با خروجی JSON و CSV |

## پیش‌نیاز استقرار

پیش از استقرار، مسیرهای واقعی `CATALOG_ROOT` و Python در اجرا و نسخهٔ افزونهٔ HexDL در AppData کنترل شوند. یک نمونهٔ محدود با همین binary و مسیر ذخیره‌سازی ایزوله در دسکتاپ اجرا شود و شمارنده‌ها و پخش فایل بررسی شوند. برای کار روی دادهٔ تولید، پشتیبان تازهٔ SQLite با بررسی یکپارچگی و بازبینی موارد هویت لازم است. کد به مهاجرت نسخهٔ schema نیاز ندارد. نمای `v_catalog` از مسیر موجود Store در راه‌اندازی schema بازسازی می‌شود.

تولید با `mode=ro` و `query_only=ON` خوانده شد. `Store` روی تولید باز نشد. داده، schema، رسانه‌ها، SANDBOX، صف تولید و نسخهٔ نصب‌شده تغییر نکردند. [ممیزی](CATALOG_COMPLETENESS_AUDIT.md) · [گزارش ریشه‌یابی](TRAILER_ROOT_CAUSE_REPORT.md)
