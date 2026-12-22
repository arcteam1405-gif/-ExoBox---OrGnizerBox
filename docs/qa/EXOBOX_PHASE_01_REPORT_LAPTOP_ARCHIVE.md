# گزارش فاز ۱ EXOBOX — اصلاح و راستی‌آزمایی

تاریخ: ۲۰۲۶-۱۲-۱۹
محدوده: `catalog_scraper`، `scripts`، `scraper/film2media` در پروژه `orgnizerbox`

---

## ۱. خلاصه اجرایی

فاز ۱ روی یک کپی کاری محلی اجرا شد. پایگاه‌داده تولید تغییر نکرد و بکاپ اولیه دست‌نخورده ماند. پنج باگ تأییدشده (به‌همراه گارد نسخه اسکیما و تشخیص چالش HTTP 200) با تست رگرسیون بازتولید، اصلاح و دوباره آزمایش شدند. نتیجه تست‌ها: ۱۰ تست جدید PASS، و کل مجموعه ۶۳ PASS / ۴ FAIL که همان ۴ شکست از پیش موجود خط پایه است. دو مورد تاریخی HexDL و «۶۸ لینک Dexter» در این مخزن قابل بازتولید نبودند و به‌عنوان NOT REPRODUCED ثبت شدند.

## ۲. محیط اجرا

- میزبان: `DESKTOP-FANNLUQ`
- پایتون: `C:\Users\Ehsan\AppData\Local\Programs\Python\Python312\python.exe`
- پروژه روی اشتراک SMB: `\\192.168.1.50\G\ExoBox\exobox apps 2\orgnizerbox`
- کپی کاری و پایگاه‌داده تست: `C:\Users\Ehsan\AppData\Local\Temp\exobox_phase1\work` (دیسک فیزیکی لپ‌تاپ)
- پروژه مخزن Git ندارد؛ بنابراین مقایسه با نسخه مبنا ممکن نبود.
- ابزارها: pytest 9.2.0 و کتابخانه‌های requests / bs4 / yaml / lxml موجود بودند.

## ۳. هویت پایگاه‌داده و اختلاف ۱۶٬۲۱۵ عنوان

- تنها فایل SQLite داخل پروژه `catalog/catalog.sqlite3` است (به‌همراه یک کپی بکاپ فاز ۱). هیچ پایگاه‌داده دیگری با پسوند `.db` یا `.sqlite` در پروژه پیدا نشد.
- فایل `.env` وجود ندارد. `state/pilot.log`، `state/last_run.json`، `state/logs/catalog.log`، `catalog/report.json` و `catalog/manifest.json` همگی مسیر `catalog/catalog.sqlite3` را به‌عنوان پایگاه‌داده فعال ثبت کرده‌اند.
- پایگاه‌داده اپلیکیشن دسکتاپ (`cinematec.db`، در پوشه داده Tauri با شناسه `com.cinematec.organizer`) روی این لپ‌تاپ پیدا نشد؛ بنابراین این کپی برنامه روی این دستگاه مقداردهی نشده است.
- محتوای فعلی پایگاه‌داده: ۵ عنوان (۱ فیلم، ۴ سریال)، ۴ ردیف منبع (همه `f2m`)، ۱۶ لینک، اسکیما ۳، نسخه اسکرپر ۱٫۱٫۰، integrity `ok`، بدون نقض کلید خارجی. لاگ‌ها نشان می‌دهند این داده‌ها نتیجه اجراهای آزمایشی با `per_site` برابر ۲ یا ۳ است (`phase=pilot` / `phase=export`). پس این فایل پایگاه‌داده کاتالوگِ پیکربندی‌شده و فعال است، اما محتوای آن فقط داده خلبانی (pilot) است — نه کاتالوگ کامل.
- عدد ۱۶٬۲۱۵ و اعداد تاریخی دیگر (۱۱٬۱۵۷ / ۹٬۹۲۸ / ۴٬۹۹۴ / ۱۲۴) در هیچ فایل مخزن یافت نشدند. این اعداد با داده‌های موجود پروژه قابل بازتولید نیستند و احتمالاً به یک نسخه/کامپوننت قدیمی یا نصب دیگری مربوط‌اند. وضعیت: **NOT REPRODUCED**؛ در نتیجه هیچ اصلاح تولیدی بر پایه آن‌ها انجام نشد.
- شمارنده‌های سایت `zard` در `site_counters` (۱۲ بخش، جمع ۱۷٬۰۰۰) تعداد بخش‌های سایت هستند، نه تعداد عنوان‌های ذخیره‌شده.
- `catalog/manifest.json` کهنه است (schema 1، scraper 1.0.0) و آمار آن با پایگاه‌داده تولید فعلی هم‌خوان نیست.

## ۴. بکاپ اولیه

- مسیر: `docs/qa/backups/catalog_before_phase1_20261219-205403.sqlite3`
- اندازه: ۲٬۶۴۶٬۰۱۶ بایت
- sha256: `591a0509560185a66754f23caf6e6898dda7b4ab9a7336e2b1737212bc9c7efc`
- با SQLite Backup API روی اتصال `PRAGMA query_only=ON` ساخته شد؛ integrity `ok`؛ ۵ عنوان، ۴ منبع، ۳ version، ۱۶ link، اسکیما ۳.
- پس از کار، hash بکاپ و نبود تغییر در پایگاه‌داده تولید دوباره بررسی شد. پایگاه‌داده تولید: ۲٬۶۴۶٬۰۱۶ بایت، mtime ثابت `Dec 16 19:48`، sha256 `68d2ce48f1dd739eb080ed7347be848ad4d413b246ef54e16eb2d8380ced14e5`.

## ۵. نتایج خط پایه (قبل از تغییرات)

دستور روی کپی کاری محلی: `python -m pytest catalog_scraper/tests -q`

نتیجه: **۵۳ passed, ۴ failed** (۲۱ تا ۳۳ ثانیه). چهار شکست از پیش موجود:

1. `test_f2m_parse.py::test_movie_metadata` — `AssertionError: assert None == '1405/09/23'`؛ داده `release` از پارسر خالی است.
2. `test_utils_match.py::test_jalali_conversion` — `jalali_to_gregorian('1405/09/23')` مقدار `None` برمی‌گرداند (تبدیل تاریخ جلالی پیاده‌سازی نشده/کامل نیست).
3. `test_zard_parse.py::test_detail_basics` — `age_badge_site` برابر `'20'` است ولی تست انتظار شروع با `+18` دارد (تشخیص نشان سن از متن صفحه اشتباه است).
4. `test_zard_parse.py::test_cast_dedupe` — لیست بازیگران خالی است (`names.count("Tom Hanks") == 0` به‌جای ۱)؛ استخراج بازیگر از fixture مصنوعی کار نمی‌کند.

این چهار مورد جزو پنج باگ تأییدشده فاز ۱ نبودند و بدون تغییر باقی ماندند.

## ۶. مغایرت‌های آماری کشف‌شده

- ۵ عنوان، ۴ ردیف منبع: ۱ عنوان بدون منبع، ۰ منبع یتیم، ۰ ردیف منبع تکراری، ۰ عنوان مشترک بین دو سایت.
- یک جفت عنوان شبیه تکراری: `Falling Skies` (دارای منبع f2m) و `Falling Skies 2011` (بدون منبع؛ `title_en_norm = falling skies 2011`).
- `items_state` سایت f2m: ۱۱٬۲۴۰ کشف‌شده، ۳ پردازش‌شده.
- آمار قبلی `stats()` تعداد `sources` را گزارش می‌کرد بدون تفکیک عنوان‌های دارای/بدون منبع و مشترک؛ `coverage()` هم ردیف‌های منبع را می‌شمرد نه عنوان‌های متمایز متصل به `titles`.

## ۷. باگ ۱ — آشتی آمار (Statistics Reconciliation) — PASS

- بازتولید: تست جدید `test_stats_reconcile_distinct_titles_and_sources` روی `Store`؛ پیش از اصلاح فیلدهای `titles_with_source` / `titles_without_source` / `titles_shared` / `orphan_sources` / `titles_by_site` وجود نداشتند و `coverage` ردیف‌های منبع را می‌شمرد.
- ریشه: `Store.stats()` فقط `COUNT(*) FROM sources` داشت و `qa.coverage()` روی `sources` بدون join به `titles` می‌شمرد.
- اصلاح: افزودن پنج شاخص جدید در `catalog_scraper/store.py` و شمردن `COUNT(DISTINCT s.title_id)` با join به `titles` در `catalog_scraper/qa.py`.
- نتیجه تست پس از اصلاح: PASS. آمار Rust (`src-tauri/src/commands/catalog.rs`) بررسی شد و شمارش‌ها (`total_titles` از `titles`، `f2m_titles`/`zard_titles` متمایز، `both_titles` اشتراک) سازگار بودند؛ تغییر Rust لازم نبود و کامپایل Rust اجرا نشد.

## ۸. باگ ۲ — گارد نسخه اسکیما — PASS

- بازتولید: تست‌های `test_store_rejects_newer_schema_version` و `test_store_upgrades_older_schema`. قبلاً `Store.__init__` بی‌قید و شرط اسکیما را اجرا و نسخه را ۴ می‌کرد و نسخه جدیدتر را نمی‌پذیرفت/رد نمی‌کرد.
- ریشه: نبود بررسی `meta.schema_version` پیش از `executescript(SCHEMA)` و `_migrate()`.
- اصلاح: کلاس `SchemaVersionError` و بررسی نسخه موجود در `Store.__init__`؛ در صورت بزرگ‌تر بودن از ۴ خطا با پیام روشن می‌دهد. مسیر ارتقای ۳ به ۴ همچنان کار می‌کند (تست مهاجرت جداگانه روی کپی بکاپ: قبل ۳ / بعد ۴؛ داده‌ها حفظ شد؛ ستون‌های `items_state.lease_until`، `assets.error_kind`، `trailers.error_kind` اضافه شد؛ اجرای دوم idempotent).
- نتیجه: هر دو تست PASS.

## ۹. باگ ۳ — طبقه‌بندی مستند — PASS

- بازتولید: `zard.parse_detail` روی `zard-movie.html` (Clayface) و `zard-series.html` (Dexter) مقدار `is_documentary=1` می‌داد، چون در متن ۶۰۰۰ کاراکتر اول صفحه منوی ژانر سایت عبارت «مستند ۳۵۶» دارد.
- ریشه: `int("مستند" in text[:6000])` در `parsers/zard.py` و جست‌وجوی کلیدواژه در کل متن صفحه در `plugins.py`.
- اصلاح: تابع `is_documentary_genres()` در `metadata.py` که فقط از لیست ژانر نرمال‌شده استفاده می‌کند؛ Zard نتیجه را از `genres` می‌گیرد؛ افزونه‌های declarative نیز فقط از ژانرهای استخراج‌شده استفاده می‌کنند؛ `f2m.py` از قبل `"مستند" in genres_fa` داشت.
- اسکریپت `scripts/repair_documentary.py`: به‌صورت پیش‌فرض dry-run است؛ `--apply` فقط ردیف‌هایی را اصلاح می‌کند که شواهد ژانر دارند، پیش از نوشتن بکاپ بومی SQLite می‌سازد و ردیف‌های بدون ژانر را فقط برای بازبینی گزارش می‌کند. روی کپی محلی بکاپ تست شد: dry-run صفر تغییر روی داده تولیدی فعلی؛ روی کپی دست‌کاری‌شده یک اصلاح `1 -> 0` اعمال شد و بکاپ ساخته شد.
- نتیجه تست‌ها: `test_zard_nav_keyword_does_not_mark_documentary` و `test_plugin_documentary_uses_genres_not_page_text` PASS.

## ۱۰. باگ ۴ — استخراج امتیاز IMDb — PASS

- بازتولید:
  - پارسر قدیمی `scraper/film2media/parser.py`: صفحه با فقط `<div class="rating">9.51</div>` مقدار `9.5` می‌داد (انتخابگر عمومی `.rating/.vote/.star` و الگوی برش `(\d\.\d)`). صفحه با `.imdb 7.1` مقدار ۷٫۱ می‌داد.
  - `catalog_scraper/parsers/f2m.py`: هر الگوی `x / 10` در متن معرفی را IMDb می‌گرفت.
  - Zard: اعتبارسنجی فقط `>10` بود و اعشار/صفر را کامل بررسی نمی‌کرد.
- اصلاح: حذف انتخابگرهای عمومی `.rating/.vote/.star` از پارسر قدیمی، پذیرش فقط انتخابگرهای IMDb/`itemprop`، پشتیبانی اعشار و اعتبارسنجی `0 < value <= 10`؛ در `f2m.py` استخراج از آیکون `#icon-imdb` یا برچسب صریح `IMDb`؛ در `zard.py` الگوی اعشاری و اعتبارسنجی بازه.
- اسکریپت `scripts/audit_ratings.py`: فقط‌خواندنی؛ امتیازهای خارج از بازه، اعشار بیش از یک رقم، اختلاف با `user_rating_pct/10` (اطلاعاتی) و عنوان‌های دارای منبع بدون امتیاز را گزارش می‌کند. روی کپی محلی بکاپ: ۵ عنوان بررسی شد؛ فقط `Verity` بدون امتیاز IMDb بود؛ مورد دیگری نبود.
- نتیجه تست‌ها: `test_legacy_parser_ignores_generic_rating_classes` و `test_f2m_parser_rating_requires_imdb_context` PASS.

## ۱۱. باگ ۵ — استخراج لینک Zard و موضوع Dexter 68 لینک — PASS (با ثبت عدم تطابق تاریخی)

- بازتولید: `zard.parse_detail` روی `zard-series.html` (Dexter) یک نسخه `hardsub` با ۶۶ لینک برمی‌گرداند و همه برچسب اشتباه داشتند؛ جعبه‌های `.zdl-box.zdl-v-sub` و `.zdl-box.zdl-v-dub` و بلوک‌های `.zdl-season` نادیده گرفته می‌شدند.
- ساختار واقعی fixture: ۲ جعبه، هر جعبه ۲ فصل = ۴ بلوک `.zdl-season`؛ ۹۹ لینک `a[data-zdl-q]` شامل ۳۳ لینک ۱۰۸۰p (فقط برای پرچم `has_1080`) و ۶۶ لینک ۴۸۰/۷۲۰p:
  - زیرنویس فارسی چسبیده: ۳۴ لینک (فصل ۱: ۱۰ قسمت، فصل ۲: ۷ قسمت؛ ۴۸۰/۷۲۰)
  - دوبله فارسی: ۳۲ لینک (فصل ۱: ۱۰ قسمت، فصل ۲: ۶ قسمت؛ ۴۸۰/۷۲۰)
- ریشه: حلقه ۲۰۲۶ همه `a[href]` داخل هر episode را بدون توجه به جعبه صدا و بدون محدودیت به `data-zdl-q` جمع می‌کرد؛ سپس `_group_versions` صدا را فقط از نام فایل حدس می‌زد. حلقه قدیمی هم لنگرهای داخل جعبه ۲۰۲۶ را دوباره می‌خواند.
- اصلاح: در `parsers/zard.py` هر بلوک `.zdl-season` صدا را از جعبه والد (`zdl-v-dub` → `dubbed_dual`، `zdl-v-sub` → `hardsub`) می‌گیرد؛ فقط `a[data-zdl-q][href]` داخل `.zdl-ep` خوانده می‌شود؛ حلقه قدیمی لنگرهای داخل `.zdl` را رد می‌کند؛ `audio` صریح در هر لینک ذخیره و در `_group_versions` ترجیح داده می‌شود.
- نتیجه تست: `test_zard_dexter_links_split_by_audio_and_season` PASS (۳۴ + ۳۲ = ۶۶ لینک، فصل/قسمت/کیفیت/هاست‌های دانلود معتبر، بدون m3u8).
- HexDL: هیچ منبع یا کد HexDL در پروژه وجود ندارد؛ منابع واقعی `f2m` (Film2Media) و `zard` (ZardFilm) هستند. یافته‌های HexDL **NOT REPRODUCED** و اصلاحات به معادل‌های واقعی نگاشت شد.
- عدد تاریخی «۶۸ لینک Dexter» با fixture فعلی قابل بازتولید نیست: در حالت ۴۸۰/۷۲۰ عدد ۶۶ است و با احتساب ۱۰۸۰ برابر ۹۹؛ عدد ۶۸ در هیچ فایل مخزن یافت نشد. وضعیت: **NOT REPRODUCED** (احتمالاً صفحه/نسخه منبع تغییر کرده است).

## ۱۲. باگ ۶ — تشخیص صفحه چالش با HTTP 200 — PASS

- بازتولید: تست‌های `test_http_200_cloudflare_challenge_raises_blocked` و `test_http_200_anubis_challenge_raises_blocked`. قبلاً پاسخ ۲۰۰ حاوی صفحه چالش/Anubis محتوای معتبر تلقی می‌شد.
- اصلاح: در `catalog_scraper/http.py` نشانگر Anubis در هر دو نقل‌قول تشخیص داده می‌شود؛ وضعیت ۲۰۰ همراه با نشانگرهای WAF/Cloudflare یا Anubis مانند ۴۰۳/۵۰۳ با تلاش محدود مجدداً امتحان می‌شود و پس از پایان تلاش‌ها `Blocked` بالا می‌آید؛ `_classify` هم برای ۲۰۰ چالشی `Blocked` می‌دهد.
- نتیجه: هر دو تست PASS.

## ۱۳. جداسازی خرابی منابع (Source Failure Isolation)

- کد `Runner.fetch` و `HttpClient` بازبینی شد: خطای هر آیتم در حلقه همان آیتم گرفته می‌شود؛ `GeoBlocked` فقط همان سایت را متوقف و آیتم را دوباره صف می‌کند؛ کدهای ۴۰۴/۴۲۹/۴۵۱/۵xx در `HttpClient` با retry محدود مدیریت می‌شوند.
- تست رگرسیون جداگانه‌ای برای این مورد اضافه نشد و تست‌های موجود فقط پوشش غیرمستقیم دارند. وضعیت صادقانه: **NOT TESTED** (فقط بازبینی کد و اجرای موفق مجموعه موجود). این مورد از باگ‌های تأییدشده پنج‌گانه نبود.

## ۱۴. اجرای تست‌ها (دستورها و نتایج)

روی کپی کاری محلی `C:\Users\Ehsan\AppData\Local\Temp\exobox_phase1\work`:

- پیش از اصلاح: `python -m pytest catalog_scraper/tests -q` → **53 passed, 4 failed**
- تست‌های رگرسیون جدید: `python -m pytest catalog_scraper/tests/test_phase1_regressions.py -q` → **10 passed**
- پس از اصلاح: `python -m pytest catalog_scraper/tests -q` → **63 passed, 4 failed** (همان ۴ شکست از پیش موجود؛ بدون شکست جدید)
- تست اسکریپت‌ها روی کپی محلی بکاپ (نه پایگاه‌داده تولید):
  - `python scripts/repair_documentary.py --db <copy> --json` → dry-run، صفر اصلاح روی داده فعلی
  - `python scripts/repair_documentary.py --db <copy> --apply --backup-dir <dir>` → روی کپی دست‌کاری‌شده یک اصلاح و ساخت بکاپ بومی موفق
  - `python scripts/audit_ratings.py --db <copy>` → ۵ عنوان، فقط ۱ مورد missing (`Verity`)

## ۱۵. فایل‌های تغییرکرده و انتقال به پروژه مشترک

- `catalog_scraper/store.py` (گارد نسخه اسکیما و فیلدهای آمار)
- `catalog_scraper/qa.py` (شمارش متمایز عنوان‌ها)
- `catalog_scraper/metadata.py` (`is_documentary_genres`)
- `catalog_scraper/parsers/zard.py` (امتیاز، مستند، لینک‌ها و صدا)
- `catalog_scraper/parsers/f2m.py` (استخراج امتیاز IMDb)
- `catalog_scraper/plugins.py` (مستند از ژانر)
- `catalog_scraper/http.py` (چالش ۲۰۰/Anubis)
- `scraper/film2media/parser.py` (امتیاز IMDb)
- فایل جدید `catalog_scraper/tests/test_phase1_regressions.py`
- فایل‌های جدید `scripts/repair_documentary.py` و `scripts/audit_ratings.py`
- فایل‌های مستند `docs/qa/EXOBOX_PHASE_01_CHECKLIST.md` و همین گزارش

همه تغییرات ابتدا روی کپی محلی آزمایش و سپس روی پروژه SMB نوشته و با کپی محلی همگام شد؛ پایگاه‌داده تولید و بکاپ اولیه تغییر نکردند. هیچ مسیر ماشین در کد هاردکد نشد و هیچ اعتبارنامه‌ای در گزارش نیامد.

## ۱۶. جدول وضعیت

| مورد | وضعیت |
|---|---|
| اعتبارسنجی محیط و کپی محلی | PASS |
| بکاپ بومی و صحت آن | PASS |
| حفظ خط پایه ۵۳ PASS / ۴ FAIL | PASS |
| هویت پایگاه‌داده فعال (پایگاه کاتالوگ با داده pilot) | PASS |
| بازتولید عدد تاریخی ۱۶٬۲۱۵ عنوان | NOT REPRODUCED |
| باگ ۱: آشتی آمار | PASS |
| باگ ۲: گارد نسخه اسکیما | PASS |
| باگ ۳: طبقه‌بندی مستند | PASS |
| باگ ۴: استخراج امتیاز IMDb | PASS |
| باگ ۵: لینک‌های Zard | PASS |
| موضوع HexDL | NOT REPRODUCED |
| موضوع Dexter 68 لینک | NOT REPRODUCED (fixture: ۶۶ لینک ۴۸۰/۷۲۰، ۹۹ با ۱۰۸۰) |
| باگ ۶: صفحه چالش HTTP 200 | PASS |
| جداسازی خرابی منابع (تست جدید) | NOT TESTED (فقط بازبینی کد) |
| چهار شکست از پیش موجود | FAIL (خارج از محدوده، بدون تغییر) |
| تغییر پایگاه‌داده تولید | NOT TESTED/BLOCKED طبق دستور (عمداً انجام نشد؛ فقط dry-run) |
| نوشتن گزارش فارسی | PASS |

## ۱۷. تصمیم نهایی

پنج باگ تأییدشده و باگ چالش HTTP 200 با تست رگرسیون اصلاح و راستی‌آزمایی شدند. خط پایه تست حفظ شد و هیچ رگرسیون جدیدی وجود ندارد. موارد HexDL، عدد ۶۸ لینک، عدد ۱۶٬۲۱۵ و جداسازی خرابی منابع به‌عنوان بازتولیدنشده/آزمایش‌نشده ثبت شده‌اند و پایگاه‌داده تولید عمداً تغییر نکرده است.

PHASE 1 VERIFIED — READY FOR PHASE 2
