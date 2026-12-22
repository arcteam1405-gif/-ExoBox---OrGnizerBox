# ثبت باگ‌های EXOBOX

قالب هر باگ همه فیلدهای خواسته‌شده را دارد. «وضعیت» فقط زمانی `VERIFIED`/`FIXED VERIFIED` است که
تست رگرسیون با نتیجه پاس در شواهد ثبت شده باشد. تاریخ گردآوری ۲۰۲۶-۱۲-۲۰ است. تاریخ کشف اولیه در نبود شاهد مستقل `UNKNOWN` است. در سطرهای ترکیبی، ورودی و مشاهده کنار بازتولید، دلیل کنار اصلاح و اثر داده کنار سازگاری آمده است. فایل شواهد اصلی هر فاز:
`EXOBOX_PHASE_01_REPORT.md` تا `03` و JSONهای همراه در `docs/qa/`.

---

## EXO-BUG-0001 — پارسر Zard برای ساختار واقعی صفحه و تکرار بازیگران ناقص بود
- **Severity / Priority / Status:** High / P1 / `FIXED VERIFIED` (تست‌های ایزوله؛ زنده `NOT VERIFIED`)
- **Discovery date:** ۲۰۲۶-۱۲-۲۰ (خط پایه فاز ۱؛ خطای `test_detail_basics`/`test_cast_dedupe` در BASELINE لپ‌تاپ نیز REPORTED بود)
- **Affected modules/files/functions:** `catalog_scraper/parsers/zard.py` (`parse_detail`, `_collect_links`, `_group_versions`, `_split_person`, `_crew`, `_dedupe_people`, `_value_after`)؛ `metadata.py` (`extract_genres_from_text`)
- **Original behavior:** ساختار واقعی `.zn-*`/خطوط برچسب‌دار(خلاصه/کارگردان/بازیگران) و تفکیک لینک‌ها/افراد در پارسر پوشش کافی نداشت؛ تست‌های پایه Zard شکست می‌خوردند.
- **Expected behavior:** استخراج درست عنوان، ژانر، عوامل، فصل/قسمت، نسخه‌ها، کیفیت gateway (۴۸۰/۷۲۰ و پرچم ۱۰۸۰) و حذف افراد تکراری.
- **Reproduction steps / fixture / observed failure:** اجرای `test_zard_parse.py::test_detail_basics` و `test_cast_dedupe` روی fixtureهای Zard؛ شکست در خط پایه (جزئیات در `BASELINE_TEST_RESULTS.md` و گزارش فاز ۱).
- **Root cause / technical explanation:** سلکتورها/الگوهای استخراج با HTML واقعی Zard هم‌خوان نبودند و لیست بازیگران/لینک‌ها بدون نرمال‌سازی/یکتاسازی پردازش می‌شد.
- **Implemented correction / reason:** اصلاح پارسر برای `.zn-*`، خطوط برچسب‌دار، گروه‌بندی نسخه/لینک، جداکردن Dexter بر اساس صدا/فصل و dedupe افراد؛ حفظ داده در برابر منو/فوتر.
- **Database impact:** فقط داده ورودی جدید/رفرش‌شده؛ تولید تغییر نکرد. **User-data impact:** هیچ داده کاربر حذف/تغییر نکرد (dry/ایزوله). **Compatibility impact:** سازگار با اسکیما ۵؛ ورودی قدیمی حفظ می‌شود.
- **Regression test ID(s):** `test_zard_parse.py::test_detail_basics`, `test_zard_parse.py::test_cast_dedupe`, `test_zard_parse.py::test_gateway_quality_mapping_and_1080_flag`, `test_phase1_regressions.py::test_zard_dexter_links_split_by_audio_and_season`
- **Test command:** `python -m pytest catalog_scraper/tests/test_zard_parse.py catalog_scraper/tests/test_phase1_regressions.py -q`
- **Before-fix result:** شکست تست‌های پایه Zard (`FAILED`, گزارش خط پایه). **After-fix result:** پاس در مجموعه ۲۱۶ تست (`VERIFIED`).
- **Remaining risks:** تست زنده روی IP ایران انجام نشد؛ تغییرات سایت ممکن است سلکتورها را بشکند. **Rollback:** بازگردانی تغییرات `parsers/zard.py`/`metadata.py` از کپی پیشین (در نبود Git، بکاپ دستی)؛ داده تولید دست‌نخورده است.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، `docs/qa/BASELINE_TEST_RESULTS.md`، `test_zard_parse.py`، `test_phase1_regressions.py`.

---

## EXO-BUG-0002 — افزونه HexDL پرچم مستند و IMDb را نادرست مدیریت و صفحات غیرعنوان را وارد می‌کرد
- **Severity / Priority / Status:** High / P1 / `FIXED VERIFIED` (ابزار/تست؛ داده تولید فقط dry-run)
- **Affected modules/files/functions:** افزونه HexDL (`scripts/plugins/hexdl_documentary.py` و نسخه AppData): `parse_detail`, `_extract_imdb_rating`, `_meta`, `_type_name`, `_get_downloads`
- **Original behavior:** `is_documentary` همیشه ۰ می‌شد؛ امتیاز IMDb از امتیاز رضایت/عناصر عمومی اشتباه خوانده می‌شد؛ صفحات غیرعنوان به عنوان تبدیل می‌شدند.
- **Expected behavior:** تشخیص مستند از ژانر/URL آرشیو/شواهد؛ پذیرش IMDb فقط با برچسب/ساختار معتبر (`tt`/بازه معتبر)؛ رد صفحات غیرعنوان.
- **Reproduction steps / fixture / observed:** تست‌های `test_phase1_hexdl_plugin.py` با fixture صفحه مستند/غیرمستند/آرشیو/امتیاز سایت/صفحه غیرعنوان؛ در تولید ۳۵ صفحه غیرعنوان شناسایی شد و بخشی از ۷٬۰۴۸ اصلاح پیشنهادی مستند بود.
- **Root cause:** منطق افزونه از پرچم/برچسب‌ها و شناسه IMDb ساختارمند استفاده نمی‌کرد و اعتبارسنجی نوع صفحه نداشت.
- **Implemented correction / reason:** اصلاح افزونه (پرچم مستند، IMDb معتبر، رد صفحه غیرعنوان)؛ نسخه اصلی در `docs/qa/backups/` بکاپ شد.
- **Database impact:** فقط ورود جدید/تعمیر آینده؛ تولید تغییر نکرد. **User-data impact:** ندارد. **Compatibility impact:** نتیجه افزونه با قرارداد Store/`_clean_payload` سازگار است.
- **Regression test IDs:** همه ۹ تست `test_phase1_hexdl_plugin.py` از جمله `test_non_documentary_page_is_not_marked_documentary`, `test_documentary_genre_marks_documentary`, `test_documentary_archive_url_marks_documentary`, `test_site_satisfaction_score_is_not_imdb_rating`, `test_explicit_imdb_label_is_accepted`, `test_out_of_range_imdb_value_is_rejected`, `test_non_title_page_is_rejected`
- **Command:** `python -m pytest catalog_scraper/tests/test_phase1_hexdl_plugin.py -q`
- **Before-fix:** تست‌ها/ممیزی رفتار نادرست را نشان می‌دادند (۳۵ صفحه غیرعنوان؛ `is_documentary=0`). **After-fix:** ۹ تست پاس؛ در مجموعه ۲۱۶ پاس (`VERIFIED`).
- **Remaining risks:** HTML واقعی HexDL در دسترس نبود؛ ۳۵ مورد تولید نیازمند بازبینی/تعمیر کنترل‌شده است. **Rollback:** بازگردانی افزونه از `docs/qa/backups/` یا کپی قبلی؛ داده تولید دست‌نخورده.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، `test_phase1_hexdl_plugin.py`، `phase1_production_audit_summary.json`.

---

## EXO-BUG-0003 — آمار `titles_by_site` و شمارش منابع/عنوان‌های یتیم نادرست بود
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/store.py` (`stats`, `pair_sites`), `catalog_scraper/qa.py` (`build_report`, `coverage`)
- **Original behavior:** شمارش منابع/عنوان‌ها با تکرار/منبع یتیم اشتباه جمع می‌شد (یا JOIN نادرست)؛ آمار با واقعیت هم‌خوان نبود.
- **Expected behavior:** `sources` ردیف‌ها، عناوین یکتا به تفکیک سایت، حذف منبع یتیم از شمارش عناوین یکتا و گزارش یتیم جداگانه.
- **Reproduction / fixture / observed:** `test_phase1_stats.py` موارد خالی/یک/چند منبع/تکرار/یتیم و `test_phase1_regressions.py::test_stats_reconcile_distinct_titles_and_sources`.
- **Root cause:** شمارش با JOIN ساده/بدون `DISTINCT`/فیلتر یتیم؛ تست‌های آماری پایه این حالت‌ها را پوشش نمی‌دادند.
- **Correction / reason:** اصلاح `stats` با شمارش درست/`DISTINCT` و کنارگذاشتن یتیم‌ها از عناوین، گزارش یتیم جداگانه.
- **DB impact:** فقط خواندن؛ **User-data impact:** ندارد؛ **Compatibility:** خروجی آمار موجود حفظ شده و اعداد اصلاح شدند.
- **Regression tests:** `test_phase1_stats.py` (۶ تابع) و `test_phase1_regressions.py::test_stats_reconcile_distinct_titles_and_sources`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase1_stats.py catalog_scraper/tests/test_phase1_regressions.py -q`
- **Before/After:** پیش از اصلاح تست‌های جدید/آمار خطا می‌دادند (`FAILED` در خط پایه/توسعه)؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** آمار معنایی وابسته به داده تاریخی است (۲۲۹ گروه منبع تکراری/یتیم). **Rollback:** بازگردانی `store.stats`/`qa.coverage` از کپی پیشین؛ داده تغییر نکرده.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، `test_phase1_stats.py`.

---

## EXO-BUG-0004 — صفحات چالش HTTP 200 (Cloudflare/Anubis) به‌عنوان محتوای معتبر پذیرفته می‌شدند
- **Severity / Priority / Status:** High / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/http.py` (`HttpClient._request`, `_blocked`, `_classify`, `_solve_anubis`, `get`), `runner.py`/`pipeline.py` (ادامه منبع)
- **Original behavior:** پاسخ 200 حاوی چالش ممکن بود به پارسر برود و صفحه/biography خالی/خطا تولید کند یا retry بی‌پایان ایجاد شود؛ 451/403/429 به‌درستی محدود نمی‌شد.
- **Expected behavior:** تشخیص چالش و پرتاب `Blocked`/`GeoBlocked`؛ ۴۵۱ فوری فقط منبع مربوط را متوقف کند؛ retry برای خطاهای موقت محدود بماند.
- **Reproduction / fixture / observed:** `test_phase1_source_failures.py` و `test_phase1_regressions.py` با HTML چالش Cloudflare/Anubis، پاسخ خالی/خراب، 403/451/timeout.
- **Root cause:** تشخیص چالش صرفاً بر اساس کد وضعیت بود و بدنه 200 بررسی نمی‌شد؛ دسته‌بندی خطا و سقف retry ناقص بود.
- **Correction / reason:** تشخیص چالش از محتوای پاسخ، دسته‌بندی خطا، توقف 451/بلوک فقط برای همان منبع و محدودسازی retry/timeout.
- **DB impact:** خطاها در `errors` ثبت می‌شوند؛ **User-data impact:** ندارد؛ **Compatibility:** خطاهای جدید `HttpError`/`Blocked`/`GeoBlocked` برای فراخوان‌ها قابل مدیریت است.
- **Regression tests:** `test_phase1_source_failures.py` (۱۰ تابع) از جمله `test_http_200_cloudflare_challenge_is_not_accepted_as_content`, `test_http_200_anubis_challenge_is_not_accepted_as_content`, `test_http_451_is_geo_blocked_immediately`, `test_http_retryable_status_is_bounded_and_blocked`; `test_phase3_regressions.py::test_451_pauses_only_affected_source_and_other_source_continues`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase1_source_failures.py catalog_scraper/tests/test_phase1_regressions.py catalog_scraper/tests/test_phase3_regressions.py -q`
- **Before/After:** تست‌های چالش/451 در خط پایه/توسعه شکست می‌خوردند؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** سایت‌ها ممکن است الگوهای چالش جدید اضافه کنند؛ تست زنده `NOT VERIFIED`. **Rollback:** بازگردانی `http.py`؛ خطاها فقط لاگ/DB ایزوله را تغییر می‌دهند.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، [گزارش فاز ۳](EXOBOX_PHASE_03_REPORT.md)، تست‌ها.

---

## EXO-BUG-0005 — مهاجرت بدون rollback/محافظت از اسکیمای جدیدتر می‌توانست داده را خراب کند
- **Severity / Priority / Status:** High / P0 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/store.py` (`Store._migrate`, `SchemaVersionError`, `transaction`, `rollback`)
- **Original behavior:** مهاجرت/خطای میانی یا باز کردن دیتابیس با نسخه جدیدتر از کد، محافظت تراکنشی/رد کامل نداشت؛ خطر تغییر ناخواسته/نیمه‌کاره دیتابیس.
- **Expected behavior:** مهاجرت افزایشی v3/v4 با حفظ داده، رد نسخه جدیدتر بدون هیچ تغییر، rollback کامل در خطا و امکان retry.
- **Reproduction / fixture / observed:** `test_phase1_migration.py` با DB v3/v4، DB جدیدتر و خطای تزریق‌شده.
- **Root cause:** نبود تراکنش/rollback کامل و بررسی نسخه جدیدتر پیش از تغییر.
- **Correction / reason:** اجرای مهاجرت در تراکنش، rollback در خطا، رد نسخه جدیدتر و تست‌های مهاجرت.
- **DB impact:** تولید دست‌نخورده (اسکیمای ۴)؛ **User-data impact:** محافظت از داده موجود؛ **Compatibility:** v3/v4 به ۵ ارتقا می‌یابد.
- **Regression tests:** `test_phase1_migration.py` (۴ تابع) و `test_phase1_regressions.py::test_store_rejects_newer_schema_version`, `test_store_upgrades_older_schema`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase1_migration.py catalog_scraper/tests/test_phase1_regressions.py -q`
- **Before/After:** تست‌های مهاجرت/rollback قبل از اصلاح شکست می‌خوردند؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** مهاجرت واقعی تولید ۴→۵ هنوز اجرا نشده و باید با بکاپ/آزمون کپی انجام شود. **Rollback:** rollback خودکار تراکنش؛ در سطح داده، بازگردانی از بکاپ بومی.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، `test_phase1_migration.py`، [DATABASE_MIGRATIONS.md](../database/DATABASE_MIGRATIONS.md).

---

## EXO-BUG-0006 — کلاس‌های عمومی امتیاز به‌اشتباه به‌عنوان امتیاز IMDb ثبت می‌شدند
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/parsers/f2m.py` (استخراج امتیاز)، `scraper/film2media/` (پارسر قدیمی)، `parsers/common.py`/`store._clean_payload`
- **Original behavior:** عناصر دارای کلاس عمومی rating (مثل امتیاز رضایت/سایت) بدون شواهد IMDb به `imdb_rating` نگاشت می‌شدند.
- **Expected behavior:** فقط مقدار دارای بافت/برچسب معتبر IMDb پذیرفته شود؛ امتیاز عمومی/سایت در فیلد خودش یا رد شود.
- **Reproduction / fixture / observed:** `test_phase1_regressions.py::test_f2m_parser_rating_requires_imdb_context` و `test_legacy_parser_ignores_generic_rating_classes`.
- **Root cause:** سلکتور کلاس عمومی بدون بررسی متن/شناسه IMDb.
- **Correction / reason:** محدودکردن استخراج به بافت معتبر IMDb و اعتبارسنجی مقدار؛ تست‌های رگرسیون.
- **DB impact:** فقط ورود آینده/اصلاح داده با اسکریپت؛ **User-data impact:** ندارد؛ **Compatibility:** داده موجود حذف نمی‌شود.
- **Regression tests:** `test_phase1_regressions.py::test_f2m_parser_rating_requires_imdb_context`, `::test_legacy_parser_ignores_generic_rating_classes`; همچنین `test_phase2_metadata_quality.py` برای مرزها.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase1_regressions.py catalog_scraper/tests/test_phase2_metadata_quality.py -q`
- **Before/After:** تست‌های رگرسیون قبل از اصلاح خطا می‌دادند؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** ۵٬۲۰۶ ناسازگاری سایت/۲۲ مورد دقت مشکوک در داده تاریخی باقی است. **Rollback:** بازگردانی پارسر؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، `test_phase1_regressions.py`، [IMDB_EXTRACTION.md](../metadata/IMDB_EXTRACTION.md).

---

## EXO-BUG-0007 — واژه‌های منو/متن صفحه باعث تشخیص اشتباه مستند/انیمیشن می‌شدند
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/metadata.py` (`is_documentary_genres`, `extract_genres_from_text`, `derive_fields`), `parsers/zard.py`, افزونه HexDL
- **Original behavior:** واژه‌های ناوبری/متن کامل صفحه می‌توانستند `is_documentary`/انیمیشن را فعال کنند؛ در HexDL پرچم از متن صفحه گرفته می‌شد.
- **Expected behavior:** تشخیص فقط از ژانر/برچسب ساخت‌یافته/شواهد معتبر؛ منو/فوتر بی‌اثر.
- **Reproduction / fixture / observed:** `test_phase1_regressions.py::test_zard_nav_keyword_does_not_mark_documentary`, `::test_plugin_documentary_uses_genres_not_page_text`, `test_metadata_animation.py::test_site_menu_words_do_not_mark_title_as_animation`.
- **Root cause:** جست‌وجوی واژه در کل متن بدون محدودسازی به ژانر/برچسب.
- **Correction / reason:** استخراج فقط از ابتدای برچسب/ژانرهای شناخته‌شده و شواهد ساخت‌یافته.
- **DB impact:** تولید دست‌نخورده؛ **User-data impact:** ندارد؛ **Compatibility:** خروجی پرچم‌ها ممکن است برای ورودی جدید دقیق‌تر باشد.
- **Regression tests:** تست‌های نام‌برده + تست‌های `test_metadata_animation.py`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase1_regressions.py catalog_scraper/tests/test_metadata_animation.py -q`
- **Before/After:** تست‌ها پیش از اصلاح شکست می‌خوردند؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** ۷٬۰۴۸ اصلاح پیشنهادی/۷۷۰ بازبینی مستند در تولید باقی است. **Rollback:** بازگردانی `metadata.py`؛ داده تغییر نکرده.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، [DOCUMENTARY_CLASSIFICATION.md](../metadata/DOCUMENTARY_CLASSIFICATION.md).

---

## EXO-BUG-0008 — اعتبارسنجی عددی نبود و ورودی نامعتبر می‌توانست مقدار معتبر را بازنویسی کند
- **Severity / Priority / Status:** High / P0 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/store.py` (`_clean_payload`, `upsert_title`) و `runner.py` (`_persist_rows`)
- **Original behavior:** امتیاز خارج بازه/منفی، runtime/votes غیرعددی/منفی، درصد نامعتبر ذخیره یا جایگزین مقدار معتبر می‌شد.
- **Expected behavior:** رد/حذف مقادیر نامعتبر؛ نگه‌داشتن مقدار معتبر موجود در رفرش نامعتبر؛ مرزهای معتبر (مثلاً 10) حفظ شوند.
- **Reproduction / fixture / observed:** `test_phase2_metadata_quality.py::test_invalid_numeric_fields_are_rejected_on_insert`, `::test_invalid_refresh_never_replaces_valid_rating`, `::test_valid_rating_boundaries_are_kept`.
- **Root cause:** تبدیل مستقیم ورودی بدون بازه/نوع‌سنجی در لایه ذخیره.
- **Correction / reason:** `_clean_payload` با اعتبارسنجی نوع/بازه و ادغام محافظه‌کارانه.
- **DB impact:** فقط ورودی جدید/رفرش؛ **User-data impact:** محافظت از داده موجود؛ **Compatibility:** داده قبلی حذف نمی‌شود.
- **Regression tests:** `test_phase2_metadata_quality.py` و بخش‌هایی از `test_phase2_regressions.py`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase2_metadata_quality.py -q`
- **Before/After:** تست‌های کیفیت داده قبل از اصلاح خطا می‌دادند؛ پس از اصلاح پاس (`VERIFIED` در مجموعه ۲۱۶).
- **Remaining risks:** ۶ امتیاز خارج بازه/۲۲ مورد دقت مشکوک در داده تاریخی نیازمند تعمیر کنترل‌شده است. **Rollback:** بازگردانی `_clean_payload`؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۲](EXOBOX_PHASE_02_REPORT.md)، `test_phase2_metadata_quality.py`.

---

## EXO-BUG-0009 — امتیاز TMDB به‌عنوان `imdb_rating` ذخیره می‌شد
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/tmdb.py` (`enrich_title`, `_map`), `store.py` (ادغام `meta_json`)
- **Original behavior:** امتیاز/داده TMDB می‌توانست فیلد امتیاز IMDb را بازنویسی/پر کند.
- **Expected behavior:** TMDB فقط فیلدهای خالی را پر کند و امتیازش در `meta_json.tmdb` بماند؛ `imdb_rating` هرگز از TMDB نیاید.
- **Reproduction / fixture / observed:** `test_phase2_metadata_quality.py::test_tmdb_score_is_not_mapped_to_imdb_rating` و `test_parallel.py::test_enrich_title_fills_only_empty_fields`.
- **Root cause:** نگاشت مستقیم فیلد امتیاز در `_map`/enrich.
- **Correction / reason:** جداسازی فضای نام TMDB و فقط پرکردن خالی.
- **DB impact:** `titles.meta_json`؛ **User-data impact:** ندارد؛ **Compatibility:** ساختار `meta_json` حفظ می‌شود.
- **Regression tests:** `test_phase2_metadata_quality.py::test_tmdb_score_is_not_mapped_to_imdb_rating`, `test_parallel.py::test_enrich_title_fills_only_empty_fields`, `test_parallel.py::test_enrich_title_not_found_marks_error_and_leaves_trailer_unknown`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase2_metadata_quality.py catalog_scraper/tests/test_parallel.py -q`
- **Before/After:** تست نگاشت قبل از اصلاح شکست می‌خورد؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** فراخوانی زنده TMDB در این محیط تست نشد (`NOT VERIFIED`). **Rollback:** بازگردانی `tmdb.py`؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۲](EXOBOX_PHASE_02_REPORT.md)، `test_phase2_metadata_quality.py`.

---

## EXO-BUG-0010 — رفرش خالی/ناقص می‌توانست داده معتبر (از جمله `is_documentary`) را پاک کند
- **Severity / Priority / Status:** High / P0 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/store.py` (`upsert_title`) و `runner.py` (`_persist_rows`)
- **Original behavior:** پاسخ ناقص/HTML نامعتبر/رفرش خالی می‌توانست مقدارهای موجود را خالی/صفر کند و پرچم‌ها/وضعیت تریلر را تغییر دهد.
- **Expected behavior:** خالی/نامعتبر داده معتبر را بازنویسی نکند؛ تکرار پایدار (idempotent) باشد؛ پرچم‌ها max؛ تریلر ناموجود وضعیت ok قبلی را خراب نکند.
- **Reproduction / fixture / observed:** `test_phase2_regressions.py::test_empty_refresh_does_not_overwrite_and_repeat_is_stable`, `::test_html_fragments_invalid_imdb_year_and_duplicates`, `::test_find_title_does_not_attach_source_to_other_year`, `::test_title_refresh_queues_trailer_without_marking_ok`, `::test_asset_and_trailer_refresh_do_not_reset_ok_state`.
- **Root cause:** ادغام مقادیر ورودی بدون سیاست «فقط غیرخالی/معتبر» و بدون max برای پرچم‌ها.
- **Correction / reason:** سیاست ادغام محافظه‌کارانه + تست‌های رگرسیون فاز ۲.
- **DB impact:** فقط ورودی جدید؛ **User-data impact:** محافظت از داده؛ **Compatibility:** داده قدیم حفظ می‌شود.
- **Regression tests:** تست‌های نام‌برده و `test_phase2_metadata_quality.py`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase2_regressions.py -q`
- **Before/After:** تست‌های رگرسیون قبل از اصلاح شکست می‌خوردند؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** داده تاریخی آلوده با اسکریپت‌های تعمیر جدا بررسی می‌شود. **Rollback:** بازگردانی منطق upsert/runner؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۲](EXOBOX_PHASE_02_REPORT.md)، `test_phase2_regressions.py`.

---

## EXO-BUG-0011 — تصاویر placeholder بسیار کوچک به‌عنوان پوستر/بنر معتبر ذخیره می‌شدند
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/media.py` (`validate_image`, `fetch_image`)
- **Original behavior:** تصویر بسیار کوچک (کمتر از ۸×۸) با وجود فرمت تصویری معتبر پذیرفته و جایگزین رسانه می‌شد.
- **Expected behavior:** رد placeholderهای کوچک/خراب/HTML و حفظ تصویر معتبر موجود.
- **Reproduction / fixture / observed:** `test_phase2_metadata_quality.py::test_tiny_placeholder_image_is_rejected`؛ `test_phase2_regressions.py::test_invalid_artwork_is_rejected`.
- **Root cause:** بررسی فقط باز شدن با PIL/فرمت، بدون حداقل ابعاد.
- **Correction / reason:** حداقل ابعاد ۸×۸ در `validate_image` و اعتبارسنجی سخت‌گیرانه.
- **DB impact:** فقط وضعیت asset جدید؛ **User-data impact:** ندارد؛ **Compatibility:** مسیر/فرمت خروجی تغییر نکرد.
- **Regression tests:** تست‌های نام‌برده + `test_phase2_regressions.py::test_valid_artwork_formats_and_cached_reuse`, `::test_valid_artwork_preserved_when_refresh_fails`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase2_metadata_quality.py catalog_scraper/tests/test_phase2_regressions.py -q`
- **Before/After:** تست placeholder قبل از اصلاح شکست می‌خورد؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** تصاویر کوچک اما بزرگ‌تر از ۸×۸ ممکن است هنوز نامناسب باشند؛ معیار ابعاد هدف/کیفیت در future. **Rollback:** بازگردانی `media.validate_image`؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۲](EXOBOX_PHASE_02_REPORT.md)، `test_phase2_metadata_quality.py`.

---

## EXO-BUG-0012 — سیاست فشرده‌سازی تریلر رزولوشن ۷۲۰p را کاهش می‌داد/با نیاز کاربر هم‌خوان نبود
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED` (بومی)
- **Affected modules/files/functions:** `catalog_scraper/media.py` (`compress`, `trailer_bitrate_kbps`, `fetch_trailer`)
- **Original behavior:** سیاست قبلی (crf/resolution) 720p را کوچک می‌کرد و سقف بیت‌ریت وابسته به رزولوشن نداشت؛ خروجی کم‌کیفیت‌تر از منبع ممکن بود.
- **Expected behavior:** حفظ ابعاد منبع؛ CRF 30 + سقف بیت‌ریت 480p:900/720p:1600/1080p:2800/بالاتر:4500 kbps؛ تلاش دوم CRF 32 بدون صدا؛ رد خروجی کم‌رزولوشن‌تر.
- **Reproduction / fixture / observed:** تست‌های بومی `test_phase2_native_media.py::test_native_compress_keeps_720p_and_lowers_bitrate`, `::test_native_fetch_trailer_keeps_720p_and_reduces_size`, `::test_fetch_trailer_retry_keeps_resolution`.
- **Root cause:** سیاست قدیمی فشرده‌سازی/نگاشت بیت‌ریت با نیاز «حفظ ۷۲۰p و کاهش حجم» هم‌خوان نبود.
- **Correction / reason:** بازنویسی `compress`/`trailer_bitrate_kbps` و تست‌های واقعی ffmpeg.
- **DB impact:** فیلدهای `crf`/ابعاد/حجم تریلر جدید؛ تریلرهای قدیمی دست‌نخورده. **User-data impact:** ندارد. **Compatibility:** تریلرهای ok قبلی بازنویسی نمی‌شوند.
- **Regression tests:** سه تست نام‌برده + تست‌های ۴۸۰p/۱۰۸۰p و تلاش دوم در همان فایل.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase2_native_media.py -q`
- **Before/After:** تست‌های قدیمی/رگرسیون شکست می‌خوردند؛ پس از اصلاح ۱۹ مورد بومی پاس (`VERIFIED`).
- **Remaining risks:** تریلرهای قدیمی تولید بازفشرده نشده‌اند؛ سیاست روی تریلرهای جدید/تعمیرشده اعمال می‌شود. **Rollback:** بازگردانی `media.py`؛ فایل‌های موجود دست‌نخورده‌اند.
- **Evidence:** [گزارش فاز ۲](EXOBOX_PHASE_02_REPORT.md)، [TRAILER_PROCESSING.md](../media/TRAILER_PROCESSING.md).

---

## EXO-BUG-0013 — رفرش ناقص `completeness` عنوان را کاهش می‌داد
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/runner.py` (ادغام/ذخیره نتیجه)، `store.py` (`upsert_title`)
- **Original behavior:** ورود مجدد/پاسخ ناقص می‌توانست `completeness` را کمتر از مقدار قبلی ذخیره کند.
- **Expected behavior:** `completeness` با `max` حفظ شود؛ ورود مکرر پایدار بماند.
- **Reproduction / fixture / observed:** `test_phase3_extended.py::test_idempotent_ingestion_three_runs_with_updates_and_rollback`.
- **Root cause:** محاسبه/جایگزینی مقدار جدید بدون مقایسه با مقدار موجود.
- **Correction / reason:** حفظ حداکثر در runner/store؛ تست idempotency فاز ۳.
- **DB impact:** `titles.completeness`؛ **User-data impact:** محافظت از داده؛ **Compatibility:** بدون تغییر اسکیما.
- **Regression tests:** `test_phase3_extended.py::test_idempotent_ingestion_three_runs_with_updates_and_rollback`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase3_extended.py -q`
- **Before/After:** تست قبل از اصلاح شکست می‌خورد؛ پس از اصلاح پاس در ۲۱۶ (`VERIFIED`).
- **Remaining risks:** رفرش کامل‌تر در صورت نبود داده کافی نمی‌تواند ناقص‌بودن را پایین بیاورد؛ منطق «کاهش فقط با شواهد کامل» آینده. **Rollback:** بازگردانی تغییر runner/store؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۳](EXOBOX_PHASE_03_REPORT.md)، `test_phase3_extended.py`.

---

## EXO-BUG-0014 — ممیزی تکراری کند (N+1/درجه دوم) و طبقه‌بندی آن بیش‌ازحد تهاجمی/اشتباه بود
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED` (الگوریتم/تست؛ ممیزی تولید فقط‌خواندنی)
- **Affected modules/files/functions:** `scripts/audit_duplicates.py` (`audit_database`, `classify_pair`, `_tokens`, `_name_match`, `_suggest_keep`, `relative_conflict`)
- **Original behavior:** شمارش‌های N+1 و سطل‌های توکن درجه دوم زمان‌بر بودند؛ نام‌های مشابه بدون ID یکسان `conflicting_identity` می‌ساختند؛ containment ضعیف `high_confidence`/conflict می‌داد.
- **Expected behavior:** ممیزی فقط‌خواندنی سریع؛ طبقه‌بندی محافظه‌کار: ناهم‌نام/ID متفاوت conflict نباشد؛ containment ضعیف → `ambiguous`؛ `confirmed/high` فقط با شواهد قوی.
- **Reproduction / fixture / observed:** `test_phase3_regressions.py::test_duplicate_audit_is_read_only_and_classifies_pairs` و ممیزی تولید (۱۶٬۲۱۵ عنوان، ۱۷٬۷۶۸ کاندید، ۷۷ confirmed، ۱۴۸ high، ۳٬۹۵۰ ambiguous، ۸۵۷ conflicting، ۱۲٬۷۳۶ separate، ۲۹۱ گروه ID؛ ۵۸۷٫۰۸۶s).
- **Root cause:** پیاده‌سازی اولیه N+1، سطل‌بندی بدون سقف DF و قواعد شباهت بدون شرط نام/ID.
- **Correction / reason:** شمارش دسته‌ای، سقف DF≤200، شرط نام/ID یکسان برای conflic، انتقال containment ضعیف به ambiguous.
- **DB impact:** فقط خواندن (`mode=ro`)؛ **User-data impact:** هیچ ادغامی انجام نشد؛ **Compatibility:** خروجی JSON با فیلدهای طبقه‌بندی.
- **Regression tests:** `test_phase3_regressions.py::test_duplicate_audit_is_read_only_and_classifies_pairs`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase3_regressions.py -q`
- **Before/After:** تست/ممیزی اولیه خطاهای الگوریتم را نشان می‌داد؛ پس از اصلاح تست پاس و ممیزی تولید کامل شد (`VERIFIED` الگوریتم؛ ادغام `OPEN`).
- **Remaining risks:** الگوریتم heuristic است؛ ۳٬۹۵۰ ambiguous و ۲۹۱ گروه ID نیازمند بازبینی انسانی‌اند. **Rollback:** بازگردانی اسکریپت؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۳](EXOBOX_PHASE_03_REPORT.md)، `phase3_duplicate_audit.json`.

---

## EXO-BUG-0015 — جایگزینی ناموفق فایل قفل‌شده/موقت به‌اشتباه `STATE_MISSING` برمی‌گرداند
- **Severity / Priority / Status:** High / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/media_state.py` (`classify_media`, `download_action`), `integrity.py` (`atomic_replace`, `FileReplacementError`)
- **Original behavior:** خطای جایگزینی هنگام قفل موقت فایل (WinError 32/5) می‌توانست وضعیت `missing` و در نتیجه ریسک دانلود مجدد/حذف ارجاع شود.
- **Expected behavior:** خطای دسترسی/قفل → `temporarily_inaccessible`؛ حفظ ارجاع؛ `auto_redownload=False`؛ دانلود هم‌زمان یک مقصد یک بار.
- **Reproduction / fixture / observed:** `test_phase3_regressions.py::test_media_states_version_identity_and_download_guards`, `::test_locked_download_skips_valid_and_is_safe_on_failure`؛ `test_phase2_native_media.py::test_native_persistent_lock_blocks_replacement_until_release`.
- **Root cause:** نگاشت خطای جایگزینی به حالت نبود فایل و نبود تفکیک حالت دسترسی/قطع درایو.
- **Correction / reason:** افزودن/تثبیت حالت‌های شش‌گانه و `download_action`/`run_locked_download`؛ نگاشت خطای قفل به `temporarily_inaccessible`.
- **DB impact:** فقط خواندن/گزارش وضعیت؛ **User-data impact:** جلوگیری از حذف/دانلود مجدد؛ **Compatibility:** وضعیت‌ها/ثابت‌های جدید API.
- **Regression tests:** تست‌های نام‌برده + `test_phase3_extended.py` (حالت‌ها/لاگ).
- **Command:** `python -m pytest catalog_scraper/tests/test_phase3_regressions.py catalog_scraper/tests/test_phase2_native_media.py -q`
- **Before/After:** تست‌های حالت/قفل قبل از اصلاح شکست می‌خوردند؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** رفتار قفل در ویندوزهای/آنتی‌ویروس‌های دیگر ممکن است متفاوت باشد؛ موتور دانلود جدید باید همین قرارداد را رعایت کند. **Rollback:** بازگردانی `media_state.py`/`integrity.py`؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۳](EXOBOX_PHASE_03_REPORT.md)، [DOWNLOAD_MANAGEMENT.md](../media/DOWNLOAD_MANAGEMENT.md).

---

## EXO-BUG-0016 — اختلاف تاریخی اسکیمای ۴ تولید با اسکیمای ۵ کد
- **Severity / Priority / Status:** High / P0 / `OPEN` در snapshot تاریخی فاز ۳
- **وضعیت ممیزی ۲۰۲۶-۱۲-۲۱:** `VERIFIED` — تولید اکنون schema 5 دارد و این اختلاف بازتولید نشد. در ممیزی فعلی هیچ مهاجرتی روی تولید اجرا نشد. [ممیزی فعلی](CATALOG_COMPLETENESS_AUDIT.md)
- **Affected modules/files/functions:** `catalog_scraper/store.py` (`SCHEMA_VERSION`, `_migrate`)؛ دیتابیس `D:\DOWNBOX\data\catalog.sqlite3`
- **Original behavior:** تولید اسکیمای ۴ است؛ جداول `title_age_ratings`/`content_warnings` و ستون `age_rating_status` و برخی ایندکس‌ها/قابلیت‌های فاز ۲/۳ را ندارد.
- **Expected behavior:** نسخه هم‌خوان اسکیمای ۵ پس از مهاجرت کنترل‌شده و آزمون کپی.
- **Reproduction / observed:** snapshot فاز ۳: schema_version=4؛ نبود جداول/ستون/ایندکس‌ها (فقط‌خواندنی).
- **Root cause:** کد فاز ۲/۳ تکامل یافت اما مهاجرت تولید عمداً انجام نشد تا داده دست‌نخورده بماند.
- **Implemented correction:** هیچ (عمدی)؛ `docs/qa/PRIMARY_COMPUTER_RECOVERY.md` و گزارش‌ها فقط وضعیت را ثبت کرده‌اند.
- **DB/User-data impact:** فعلاً صفر؛ هر مهاجرت اشتباه می‌تواند داده را خراب کند. **Compatibility:** اجرای کد جدید روی تولید بدون مهاجرت/با کد قدیمی ناسازگاری قابلیت ایجاد می‌کند.
- **Regression tests:** `test_phase1_migration.py` و `test_phase2/3` روی DB موقت صحت مهاجرت را تأیید کرده‌اند؛ مسیر تولید تست نشده.
- **Command (پیشنهادی، فقط پس از تأیید):** ابتدا بکاپ بومی، سپس آزمون مهاجرت روی کپی؛ `python -m pytest catalog_scraper/tests/test_phase1_migration.py -q`.
- **Before/After:** پیش از اصلاح: تولید schema 4؛ پس از اصلاح (انجام‌نشده): انتظار schema 5. **وضعیت فعلی:** باز.
- **Remaining risks:** مهاجرت بدون بکاپ/توقف نویسنده، ناسازگاری manifest/UI. **Rollback:** rollback تراکنش یا بازگردانی از بکاپ بومی.
- **Evidence:** [DATABASE_MIGRATIONS.md](../database/DATABASE_MIGRATIONS.md)، `phase3_production_snapshot.json`، [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md).

---

## EXO-BUG-0017 — پایگاه‌داده pilot و manifest اسکیمای قدیمی/ناسازگار دارند — OPEN
- **Severity / Priority / Status:** Medium / P2 / `OPEN`
- **Affected modules/files/functions:** `catalog/catalog.sqlite3`، `catalog/manifest.json`، `catalog/INTEGRATION.md`؛ `store.py` (`export_manifest`)
- **Original behavior:** pilot اسکیمای ۳/scraper 1.1.0 است؛ manifest اسکیمای ۱/scraper 1.0.0 (2026-12-14) و INTEGRATION قدیمی؛ manifest با DB هم‌خوان نیست.
- **Expected behavior:** manifest و مستندات خروجی بازتولیدشده با نسخه فعلی (اسکیما ۵/scraper 1.1.3).
- **Reproduction / observed:** بازرسی مستقیم فایل‌ها در فاز ۴ (`VERIFIED`).
- **Root cause:** خروجی‌های pilot قبل از ارتقای موتور تولید شده‌اند و بازتولید نشده‌اند.
- **Implemented correction:** هیچ؛ فقط ثبت/مستند شد. **DB impact:** فقط فایل pilot (نه تولید)؛ **User-data impact:** ندارد.
- **Compatibility:** مصرف‌کننده manifest/INTEGRATION باید بداند قدیمی/ناسازگار است. **Regression tests:** `test_phase1_migration.py` مهاجرت v3 را پوشش می‌دهد؛ خود فایل pilot تغییر نکرده.
- **Command:** پس از تصمیم روی کپی: `python -m catalog_scraper report` (با `CATALOG_DIR` کپی).
- **Before/After:** فعلی ناسازگار؛ اصلاح `PLANNED`. **Remaining risks:** گمراهی مصرف‌کننده خروجی pilot. **Rollback:** فایل‌های اصلی pilot/manifest حفظ شده‌اند.
- **Evidence:** [DATABASE_STATISTICS.md](../database/DATABASE_STATISTICS.md)، `catalog/manifest.json`، `PRIMARY_COMPUTER_RECOVERY.md`.

---

## EXO-BUG-0018 — آلودگی داده تاریخی (`is_documentary`، امتیاز و صفحات غیرعنوان) اصلاح انبوه نشده — OPEN
- **Severity / Priority / Status:** High / P1 / `OPEN` / `PLANNED`
- **Affected modules/files/functions:** `scripts/repair_documentary.py`, `scripts/repair_ratings.py`, `scripts/audit_ratings.py`؛ داده تولید
- **Original behavior:** ۷٬۰۴۸ اصلاح پیشنهادی مستند، ۷۷۰ مورد بازبینی، ۳۵ صفحه غیرعنوان HexDL، ۶ امتیاز خارج بازه، ۲۲ مورد دقت مشکوک، ۵٬۲۰۶ ناسازگاری سایت، ۱٬۹۱۹ فیلد مفقود در تولید؛ ۲۲۹ گروه منبع تکراری/یتیم.
- **Expected behavior:** داده پاک‌سازی‌شده پس از بازبینی انسانی/تصمیم کاربر، با بکاپ و گزارش قبل/بعد.
- **Reproduction / observed:** `phase1_production_audit_summary.json` و dry-run ابزارها؛ ابزار تعمیر با dry-run/بکاپ/بازبینی تست شده است.
- **Root cause:** داده قدیمی از پارسرها/منتخب‌های قبل از اصلاحات فاز ۱/۲ و نبود قواعد محافظه‌کارانه؛ برخی موارد (۵٬۲۰۶ ناسازگاری) ممکن است طبیعی/اطلاعاتی باشند.
- **Implemented correction:** اسکریپت‌های تعمیر کنترل‌شده و تست‌های `test_phase1_repair_scripts.py`؛ داده تولید عمداً تغییر نکرده.
- **DB/User-data impact:** فعلاً صفر؛ اصلاح نیازمند بکاپ/بازبینی. **Compatibility:** پس از اصلاح، آمار/جست‌وجو تغییر می‌کند.
- **Regression tests:** `test_phase1_repair_scripts.py::test_documentary_repair_dry_run_apply_backup_and_repeat`, `::test_rating_repair_dry_run_apply_backup_and_repeat`؛ `test_phase1_hexdl_plugin.py`؛ `test_phase2_regressions.py`.
- **Command:** روی کپی/تست: `python -m pytest catalog_scraper/tests/test_phase1_repair_scripts.py -q`؛ اجرای واقعی فقط با تأیید کاربر و بکاپ.
- **Before/After:** ابزار در تست ایزوله پاس (`VERIFIED`)؛ داده تولید بدون تغییر (باز). **Remaining risks:** اصلاح بر اساس heuristic؛ نیاز به بازبینی ۷۷۰ مورد و ۳۵ صفحه. **Rollback:** بکاپ بومی قبل از اعمال؛ عدم اعمال = بدون ریسک.
- **Evidence:** `phase1_production_audit_summary.json`، [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، [DATABASE_INTEGRITY.md](../database/DATABASE_INTEGRITY.md).

---

## EXO-BUG-0019 — ناسازگاری‌های رسانه تاریخی در تولید (فایل ناموجود/یتیم/مشترک/تریلر تکراری) — OPEN
- **Severity / Priority / Status:** Medium / P2 / `OPEN` / `PLANNED`
- **Affected modules/files/functions:** `scripts/audit_media_consistency.py`، `media_state.py`؛ داده/فایل‌های تولید
- **Original behavior:** ممیزی فاز ۲: `missing_files=1`, `orphans=78`, `shared_file_paths=10,691` (شامل ۷۵۶ بین عنوان‌ها)، `trailer_duplicate_titles=1`؛ ارجاع یکتا ۳۴٬۵۳۵ در برابر ۳۴٬۶۱۲ فایل.
- **Expected behavior:** ارجاع‌های رسانه سالم/یکتا یا مستند با تصمیم مالک داده؛ بدون حذف خودکار.
- **Reproduction / observed:** `phase2_production_media_audit.json`؛ ابزار فقط‌خواندنی.
- **Root cause:** داده/فایل‌های قدیمی، ادغام‌ها یا جابه‌جایی‌های قبلی؛ انتقال/کپی بدون پاک‌سازی.
- **Implemented correction:** ابزار ممیزی غیرمخرب و تست‌های آن؛ هیچ فایلی حذف/تعمیر نشد.
- **DB/User-data impact:** صفر در این فاز؛ حذف/تعمیر آینده نیازمند بکاپ. **Compatibility:** گزارش‌ها فقط خواندنی‌اند.
- **Regression tests:** `test_phase2_media_audit.py` (۵ تابع) و `test_phase2_native_media.py`.
- **Command:** `python scripts/audit_media_consistency.py` (فقط‌خواندنی؛ مسیر را بررسی کنید).
- **Before/After:** ابزار پاس/گزارش کامل؛ یافته‌ها باز. **Remaining risks:** حذف اشتباه فایل مشترک/یتیم. **Rollback:** فایل‌ها دست‌نخورده‌اند.
- **Evidence:** [MEDIA_VALIDATION.md](../media/MEDIA_VALIDATION.md)، `phase2_production_media_audit.json`، [گزارش فاز ۲](EXOBOX_PHASE_02_REPORT.md).

---

## EXO-BUG-0020 — پیش‌فرض‌های اعتبارنامه شبیه واقعی در سورس و `.env.example` — OPEN (امنیتی)
- **Severity / Priority / Status:** High / P0 / `OPEN` (امنیت/بهداشت اعتبارنامه)
- **Affected modules/files/functions:** `catalog_scraper/config.py` (`Settings.f2m_username`, `Settings.f2m_password`)، `catalog_scraper/.env.example`
- **Original behavior:** مقادیر پیش‌فرض شبیه نام کاربری/گذرواژه واقعی F2M در کد و الگوی محیطی وجود دارد (مقادیر در این مستندات تکرار نشد).
- **Expected behavior:** حذف مقادیر واقعی از سورس/الگو، استفاده از متغیر محیطی/placeholder، چرخش گذرواژه در صورت افشا.
- **Reproduction / observed:** بازرسی فقط‌خواندنی فایل‌ها در فاز ۴؛ مستندات با `validate_docs.py` از نظر وجود این مقادیر بررسی می‌شوند.
- **Root cause:** مقدار پیش‌فرض توسعه/تست به‌جای placeholder در کد مانده است.
- **Implemented correction:** مقادیر در کد و الگو خالی شدند. `LoginManager._login` تنظیمات را پیش از کپچا کنترل می‌کند.
- **DB/User-data impact:** ریسک افشای اعتبارنامه/سوءاستفاده. **Compatibility:** تغییر پیش‌فرض نیازمند مستندسازی/تنظیم محیط.
- **Regression tests:** `test_no_bundled_login_defaults` و `test_missing_credentials_stop_before_captcha`.
- **Command:** `python -m pytest catalog_scraper/tests/test_recovery.py -q`.
- **Before/After:** [شکست](recovery_before.log) ← [پاس](recovery_after.log). **Remaining risks:** چرخش اعتبارنامه و پاک‌سازی کپی‌های قبلی با مالک حساب است.
- **Rollback:** ندارد/فقط تنظیم مقدار محیطی جدید. **Evidence:** `catalog_scraper/config.py`، `catalog_scraper/.env.example`، [CONFIGURATION.md](../development/CONFIGURATION.md).

---

## EXO-BUG-0021 — اجرای کامل `PRAGMA integrity_check` روی تولید زنده تکمیل نشد — OPEN/BLOCKED
- **Severity / Priority / Status:** Medium / P1 / `OPEN` / `BLOCKED`
- **Affected modules/files/functions:** `scripts/audit_duplicates.py`/بررسی‌های DB؛ دیتابیس تولید با WAL فعال
- **Original behavior:** اجرای `integrity_check` روی فایل زنده تولید بیش از ۲۲ دقیقه طول کشید و متوقف/ناتمام ماند؛ بکاپ فاز ۱ سالم بود و FK snapshot صفر بود.
- **Expected behavior:** نتیجه کامل `integrity_check=ok` روی کپی/بکاپ آفلاین تازه.
- **Reproduction / observed:** `phase3_production_snapshot.json`/گزارش فاز ۳ (integrity skipped/timeout).
- **Root cause:** `UNKNOWN`، رقابت I/O فقط یک فرضیه است.
- **Implemented correction:** هیچ روی تولید؛ توصیه اجرای روی بکاپ/کپی آفلاین ثبت شد.
- **DB/User-data impact:** ندارد (بررسی فقط‌خواندنی ناتمام). **Compatibility:** —
- **Regression tests:** تست‌های ایزوله سالم‌بودن DB را تأیید می‌کنند؛ تولید نه.
- **Command:** روی بکاپ آفلاین: `sqlite3 <backup> "PRAGMA integrity_check; PRAGMA foreign_key_check;"`
- **Before/After:** ناتمام روی فایل زنده، [موفق روی کپی پشتیبان](migration_snapshot.json). **Remaining risks:** وجود خطای پنهان دیسک/صفحه تا زمان بررسی آفلاین. **Rollback:** بررسی فقط‌خواندنی است.
- **Evidence:** [DATABASE_INTEGRITY.md](../database/DATABASE_INTEGRITY.md)، `phase3_production_snapshot.json`.

## EXO-BUG-0022 — ثبت تغییر برای اتصال دوم تا زمان بستن Store معطل بود
- **Severity / Priority / Status** High / P0 / `FIXED VERIFIED` در آزمون مشخص‌شده، ۲۰۲۶-۱۲-۲۰
- **Affected modules/files/functions** Store.transaction در catalog_scraper/store.py
- **Original behavior** خواننده مقدار را نمی‌دید
- **Expected behavior** تغییر پس از خروج موفق قابل مشاهده باشد
- **Reproduction / fixture / observed failure** نوشتن meta در یک اتصال و خواندن از اتصال دوم. نتیجهٔ اولیه در لاگ پیش از اصلاح ثبت شده است.
- **Root cause / technical explanation** _commit هنگام مثبت بودن عمق کاری انجام نمی‌داد
- **Implemented correction / reason** commit مستقیم در مرز بیرونی و rollback استثناها
- **DB / User-data / Compatibility** بدون افزایش شماره اسکیما، آزمون روی کاتالوگ موقت. دادهٔ تولید تغییر نکرد.
- **Regression test** `test_transaction_visible_to_other_workers_on_exit`
- **Command** `python -m pytest catalog_scraper/tests/test_recovery.py::test_transaction_visible_to_other_workers_on_exit -q`
- **Before / After** [FAILED](recovery_before.log) ← [PASSED](final_python.log)
- **Remaining risks** قطع برق فیزیکی شبیه‌سازی نشد
- **Rollback** بازگرداندن فایل ماژول از نسخهٔ سالم هم‌نسخهٔ اسکیما روی کپی و تکرار آزمون قبل از استفاده
- **Evidence** [نتیجهٔ اجرا](final_python.log) و [گزارش](EXOBOX_FINAL_ENGINEERING_REPORT.md)

## EXO-BUG-0023 — خطای قفل به خطای generator تبدیل می‌شد
- **Severity / Priority / Status** High / P0 / `FIXED VERIFIED` در آزمون مشخص‌شده، ۲۰۲۶-۱۲-۲۰
- **Affected modules/files/functions** Store.tx در catalog_scraper/store.py
- **Original behavior** RuntimeError: generator didn't stop after throw()
- **Expected behavior** خطای اصلی حفظ و نوشتن ناقص لغو شود
- **Reproduction / fixture / observed failure** تزریق OperationalError پس از INSERT آزمایشی. نتیجهٔ اولیه در لاگ پیش از اصلاح ثبت شده است.
- **Root cause / technical explanation** contextmanager پس از خطا دوباره yield می‌کرد
- **Implemented correction / reason** حذف yield تکراری و سپردن انتظار به busy_timeout و بازگشت خطا به مالک تراکنش
- **DB / User-data / Compatibility** بدون افزایش شماره اسکیما، آزمون روی کاتالوگ موقت. دادهٔ تولید تغییر نکرد.
- **Regression test** `test_locked_write_preserves_original_exception`
- **Command** `python -m pytest catalog_scraper/tests/test_recovery.py::test_locked_write_preserves_original_exception -q`
- **Before / After** [FAILED](recovery_before.log) ← [PASSED](final_python.log)
- **Remaining risks** تکرار کار پس از پایان timeout به فراخواننده وابسته است
- **Rollback** بازگرداندن فایل ماژول از نسخهٔ سالم هم‌نسخهٔ اسکیما روی کپی و تکرار آزمون قبل از استفاده
- **Evidence** [نتیجهٔ اجرا](final_python.log) و [گزارش](EXOBOX_FINAL_ENGINEERING_REPORT.md)

## EXO-BUG-0024 — قطع مهاجرت جدول نیمه‌کاره باقی می‌گذاشت
- **Severity / Priority / Status** High / P0 / `FIXED VERIFIED` در آزمون مشخص‌شده، ۲۰۲۶-۱۲-۲۰
- **Affected modules/files/functions** Store.__init__ و Store._migrate در catalog_scraper/store.py
- **Original behavior** جدول titles پس از خطا مانده بود
- **Expected behavior** DDL و مقادیر نسخه یکجا ثبت شوند
- **Reproduction / fixture / observed failure** قطع مصنوعی هنگام نخستین ثبت meta. نتیجهٔ اولیه در لاگ پیش از اصلاح ثبت شده است.
- **Root cause / technical explanation** executescript و commit میانی مرز تراکنش را می‌شکستند
- **Implemented correction / reason** آغاز تراکنش پیش از DDL و ثبت نسخه در انتها، بازسازی sources بدون executescript میانی
- **DB / User-data / Compatibility** بدون افزایش شماره اسکیما، آزمون روی کاتالوگ موقت. دادهٔ تولید تغییر نکرد.
- **Regression test** `test_interrupted_migration_is_atomic`
- **Command** `python -m pytest catalog_scraper/tests/test_recovery.py::test_interrupted_migration_is_atomic -q`
- **Before / After** [FAILED](recovery_before.log) ← [PASSED](final_python.log)
- **Remaining risks** بازسازی دیتابیس بسیار قدیمی نسخهٔ ۱ روی دادهٔ واقعی آزموده نشد
- **Rollback** بازگرداندن فایل ماژول از نسخهٔ سالم هم‌نسخهٔ اسکیما روی کپی و تکرار آزمون قبل از استفاده
- **Evidence** [نتیجهٔ اجرا](final_python.log) و [گزارش](EXOBOX_FINAL_ENGINEERING_REPORT.md)

## EXO-BUG-0025 — پرچم قبلی کودک بر ردهٔ محدودکننده غلبه می‌کرد
- **Severity / Priority / Status** High / P0 / `FIXED VERIFIED` در آزمون مشخص‌شده، ۲۰۲۶-۱۲-۲۰
- **Affected modules/files/functions** src-tauri/src/commands/ و توابع resolve_kids، persist_library، build_relative_path در local_assets.rs، media.rs، drives.rs و extension_bridge.rs
- **Original behavior** ردهٔ محدود همچنان در مسیر کودکان قرار می‌گرفت
- **Expected behavior** ردهٔ صریح جای پرچم پیشین را بگیرد
- **Reproduction / fixture / observed failure** TV-Y سپس TV-MA یا پرچم کهنه با R. نتیجهٔ اولیه در لاگ پیش از اصلاح ثبت شده است.
- **Root cause / technical explanation** ترکیب OR و MAX و پذیرش پیشوند PG
- **Implemented correction / reason** تطابق کامل رده و پذیرش پرچم قدیمی فقط در نبود رده
- **DB / User-data / Compatibility** بدون تغییر ساختار کتابخانه، اثر محدود به ذخیره یا اجرای بعدی برنامه. دادهٔ تولید تغییر نکرد.
- **Regression test** `restrictive_rating_clears_previous_kids_flag`
- **Command** `cargo test --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu --lib restrictive_rating_clears_previous_kids_flag`
- **Before / After** [FAILED](rust_before.log) ← [PASSED](rust_after.log)
- **Remaining risks** مقدار دستی بدون رده برای سازگاری حفظ می‌شود
- **Rollback** بازگشت به نصاب پیشین پس از پشتیبان‌گیری و حفظ پوشهٔ مبدأ
- **Evidence** [نتیجهٔ اجرا](rust_after.log) و [گزارش](EXOBOX_FINAL_ENGINEERING_REPORT.md)

## EXO-BUG-0026 — پیشنهاد خودکار هارد کودک برای اثر بدون رده یا بزرگسال
- **Severity / Priority / Status** High / P0 / `FIXED VERIFIED` در آزمون مشخص‌شده، ۲۰۲۶-۱۲-۲۰
- **Affected modules/files/functions** src-tauri/src/commands/drives.rs و compute_plan_for
- **Original behavior** با وجود امتیاز منفی مقصد پیشنهاد می‌شد
- **Expected behavior** بدون مقصد مناسب، پیشنهادی داده نشود
- **Reproduction / fixture / observed failure** یک مقصد Kids با اثر بدون رده یا R. نتیجهٔ اولیه در لاگ پیش از اصلاح ثبت شده است.
- **Root cause / technical explanation** جریمهٔ امتیاز معادل حذف از فهرست نبود
- **Implemented correction / reason** کنار گذاشتن مقصد کودک در مسیریابی خودکار برای اثر فاقد تشخیص کودک
- **DB / User-data / Compatibility** بدون تغییر ساختار کتابخانه، اثر محدود به ذخیره یا اجرای بعدی برنامه. دادهٔ تولید تغییر نکرد.
- **Regression test** `automatic_routing_excludes_kids_drive_for_unrated_or_adult_titles`
- **Command** `cargo test --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu --lib automatic_routing_excludes_kids_drive_for_unrated_or_adult_titles`
- **Before / After** [FAILED](rust_before.log) ← [PASSED](rust_after.log)
- **Remaining risks** انتخاب دستی و نام‌گذاری هارد به کاربر وابسته است
- **Rollback** بازگشت به نصاب پیشین پس از پشتیبان‌گیری و حفظ پوشهٔ مبدأ
- **Evidence** [نتیجهٔ اجرا](rust_after.log) و [گزارش](EXOBOX_FINAL_ENGINEERING_REPORT.md)

## EXO-BUG-0027 — بازشناسی اشتباه PID ذخیره‌شده
- **Severity / Priority / Status** High / P0 / `FIXED VERIFIED` در آزمون مشخص‌شده، ۲۰۲۶-۱۲-۲۰
- **Affected modules/files/functions** src-tauri/src/commands/catalog.rs و film2media.rs در status_pid، active_catalog_pid و kill_pid
- **Original behavior** شناسهٔ نامرتبط به‌عنوان موتور شناخته شد
- **Expected behavior** تنها موتور با مسیر کار متناظر پذیرفته شود
- **Reproduction / fixture / observed failure** فایل وضعیت موقت با شناسهٔ خود آزمون. نتیجهٔ اولیه در لاگ پیش از اصلاح ثبت شده است.
- **Root cause / technical explanation** بررسی حیات PID برای شناسایی برنامه کافی نبود
- **Implemented correction / reason** کنترل آرگومان ماژول و مسیر با sysinfo و بررسی دوباره پیش از توقف، پرهیز از ارسال کلید TMDB در آرگومان
- **DB / User-data / Compatibility** بدون تغییر ساختار کتابخانه، اثر محدود به ذخیره یا اجرای بعدی برنامه. دادهٔ تولید تغییر نکرد.
- **Regression test** `stale_status_does_not_claim_unrelated_process`
- **Command** `cargo test --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu --lib stale_status_does_not_claim_unrelated_process`
- **Before / After** [FAILED](rust_before.log) ← [PASSED](rust_after.log)
- **Remaining risks** آزمون فرایند نامرتبط را متوقف نمی‌کند. محدودیت دسترسی ممکن است تشخیص موتور را ناممکن کند
- **Rollback** بازگشت به نصاب پیشین پس از پشتیبان‌گیری و حفظ پوشهٔ مبدأ
- **Evidence** [نتیجهٔ اجرا](rust_after.log) و [گزارش](EXOBOX_FINAL_ENGINEERING_REPORT.md)

## EXO-BUG-0028 — بازنویسی مقصد و خطر از دست رفتن مبدأ هنگام تغییر مسیر
- **Severity / Priority / Status** High / P0 / `FIXED VERIFIED` در آزمون مشخص‌شده، ۲۰۲۶-۱۲-۲۰
- **Affected modules/files/functions** src-tauri/src/commands/catalog.rs در copy_catalog_tree و set_storage_dir_impl، settings.rs و Film2MediaWorkspace.tsx
- **Original behavior** کپی موفق گزارش شد و محتوای مقصد عوض شد
- **Expected behavior** رد تداخل و نگهداری نسخهٔ قابل بازیابی
- **Reproduction / fixture / observed failure** دو فایل آزمایشی هم‌نام با بایت متفاوت و کپی جداگانهٔ دیتابیس WAL. نتیجهٔ اولیه در لاگ پیش از اصلاح ثبت شده است.
- **Root cause / technical explanation** استفاده از copy با قابلیت بازنویسی، نادیده‌گرفتن خطای checkpoint و حذف مبدأ پیش از ثبت مسیر
- **Implemented correction / reason** مقصد خالی، create_new، کنترل WAL و قفل نویسنده، نگهداری مبدأ و جایگزینی تنظیمات با rename
- **DB / User-data / Compatibility** بدون تغییر ساختار کتابخانه، اثر محدود به ذخیره یا اجرای بعدی برنامه. دادهٔ تولید تغییر نکرد.
- **Regression test** `catalog_copy_never_overwrites_existing_media`
- **Command** `cargo test --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu --lib catalog_copy_never_overwrites_existing_media`
- **Before / After** [FAILED](copy_before.log) ← [PASSED](rust_after.log)
- **Remaining risks** مسیر جدید به فضای کپی نیاز دارد. قطع برق و انتقال تعاملی روی هارد واقعی آزموده نشده است
- **Rollback** بازگشت به نصاب پیشین پس از پشتیبان‌گیری و حفظ پوشهٔ مبدأ
- **Evidence** [نتیجهٔ اجرا](rust_after.log) و [گزارش](EXOBOX_FINAL_ENGINEERING_REPORT.md)

## EXO-BUG-0029 — تولید راهنمای اتصال و خروجی کامل متوقف می‌شد
- **Severity / Priority / Status** High / P1 / `FIXED VERIFIED` در آزمون مشخص‌شده، ۲۰۲۶-۱۲-۲۰
- **Affected modules/files/functions** catalog_scraper/matchdoc.py و build_markdown در مسیر Runner.export
- **Original behavior** TypeError: unsupported format string passed to dict.__format__
- **Expected behavior** خروجی Markdown و manifest با شمارش تفکیکی ساخته شوند
- **Reproduction / fixture / observed failure** اجرای خروجی کاتالوگ خالی سپس ورود یک عنوان و منبع. نتیجهٔ اولیه در لاگ پیش از اصلاح ثبت شده است.
- **Root cause / technical explanation** titles_by_site دیکشنری بود و به‌صورت عدد قالب‌بندی می‌شد
- **Implemented correction / reason** درج یک سطر برای هر سایت بدون تغییر ساختار JSON
- **DB / User-data / Compatibility** بدون افزایش شماره اسکیما، آزمون روی کاتالوگ موقت. دادهٔ تولید تغییر نکرد.
- **Regression test** `test_export_handles_empty_and_populated_site_counts`
- **Command** `python -m pytest catalog_scraper/tests/test_recovery.py::test_export_handles_empty_and_populated_site_counts -q`
- **Before / After** [FAILED](export_before.log) ← [PASSED](final_python.log)
- **Remaining risks** منبع زنده آزموده نشده است
- **Rollback** بازگرداندن فایل ماژول از نسخهٔ سالم هم‌نسخهٔ اسکیما روی کپی و تکرار آزمون قبل از استفاده
- **Evidence** [نتیجهٔ اجرا](final_python.log) و [گزارش](EXOBOX_FINAL_ENGINEERING_REPORT.md)

## EXO-BUG-0030 — گارد ضد فیلم تصاویر Zard با نشانهٔ قسمت را رد می‌کرد
- **Severity / Priority / Status** High / P1 / `FIXED VERIFIED` در آزمون و در لاگ زندهٔ کامپیوتر دوم، ۲۰۲۶-۱۲-20
- **Affected modules/files/functions** catalog_scraper/http.py در is_movie_download؛ catalog_scraper/media.py در fetch_image
- **Original behavior** گارد ضد فیلم، تصاویر webp با نامی مانند s01e07 را به‌عنوان فایل قسمت رد می‌کرد؛ fetch_image هم بدون allow_movie_file درخواست دانلود می‌داد و تصاویر Zard ناموفق می‌شدند.
- **Expected behavior** تصویر هرگز فایل فیلم تشخیص داده نشود و دانلود تصویر از گارد عبور کند؛ فیلم واقعی همچنان رد شود.
- **Reproduction / fixture / observed failure** لاگ زنده: `image failed (poster): ...s01e07...webp - refusing to download a film/episode file`. آزمون `test_image_urls_with_episode_markers_are_not_film_files` و `test_fetch_image_allows_guarded_download_for_episode_named_image`.
- **Root cause / technical explanation** الگوی \.(mkv|mp4|...) در is_movie_download روی پسوندهای تصویری کنترل نمی‌شد و fetch_image پرچم مجوز را نداشت.
- **Implemented correction / reason** افزودن _IMAGE_FILE و رد نکردن تصاویر در گارد؛ فراخوانی client.download با allow_movie_file=True در fetch_image.
- **DB / User-data / Compatibility** فقط وضعیت دارایی‌های تصویری؛ دادهٔ کاربر حذف نشد؛ ساختار DB ثابت است.
- **Regression test** `test_image_urls_with_episode_markers_are_not_film_files`، `test_fetch_image_allows_guarded_download_for_episode_named_image`
- **Command** `python -m pytest catalog_scraper/tests/test_live_bugfixes.py -q`
- **Before / After** پیش از اصلاح تصاویر Zard در لاگ رد می‌شدند؛ پس از اصلاح ۲۰ آزمون فایل رگرسیون و ۲۴۱ آزمون مجموعهٔ Python روی کامپیوتر دوم پاس شدند.
- **Remaining risks** آزمون زنده روی همهٔ سایت‌ها انجام نشد؛ گارد فیلم واقعی با آزمون‌های `test_real_film_files_are_still_refused` پوشش دارد.
- **Rollback** بازگردانی دو تابع از فایل‌های کپی پیشین؛ دادهٔ تولید تغییر نکرد.
- **Evidence** [خروجی لاگ زنده](live_20261220_catalog_excerpt.log)، [۲۴۱ آزمون](live_20261220_python.log)، [گزارش نشست](EXOBOX_LIVE_BUGFIX_20261220.md)

## EXO-BUG-0031 — تریلرهای Fragman/trailar/tt/ttt به‌عنوان فیلم رد می‌شدند
- **Severity / Priority / Status** Medium / P1 / `FIXED VERIFIED` در آزمون، ۲۰۲۶-۱۲-20
- **Affected modules/files/functions** catalog_scraper/http.py در _TRAILER_HINT و is_movie_download
- **Original behavior** URLهایی مانند Fences.2016.Fragman.mp4، Prathichaya.2026.trailar.mp4 و فایل‌های .t.mp4 در مرحلهٔ تریلر با پیام refusing a non-trailer URL رد می‌شدند.
- **Expected behavior** نام‌های رایج تریلر (trailer/trailar/trailer/teaser/fragman/t/tt/ttt) مجاز باشند؛ فایل فیلم غیرتریلر همچنان رد شود.
- **Reproduction / fixture / observed failure** URLهای واقعی لاگ زنده و آزمون پارامتری `test_trailer_name_variants_are_allowed` و `test_real_film_files_are_still_refused`.
- **Root cause / technical explanation** _TRAILER_HINT الگوهای trailar/trailer/fragman/teaser/t/tt/ttt را کامل پوشش نمی‌داد.
- **Implemented correction / reason** گسترش regex با مرز نام و حفظ refusal برای فایل‌های غیرتریلر و URLهای نامعتبر.
- **DB / User-data / Compatibility** فقط وضعیت تریلر؛ داده‌های قبلی حفظ می‌شود.
- **Regression test** `test_trailer_name_variants_are_allowed`, `test_real_film_files_are_still_refused`
- **Command** `python -m pytest catalog_scraper/tests/test_live_bugfixes.py -q`
- **Before / After** URLهای واقعی در لاگ قدیمی رد می‌شدند؛ پس از اصلاح هر سه دسته آزمون و ۲۴۱ آزمون Python پاس شدند.
- **Remaining risks** الگوها ممکن است نام تازه‌ای در سایت‌ها نداشته باشند؛ گارد ضد فیلم برای موارد ناشناس محافظه‌کار می‌ماند.
- **Rollback** بازگردانی _TRAILER_HINT از کپی پیشین؛ دادهٔ تولید تغییر نکرد.
- **Evidence** [لاگ زنده](live_20261220_catalog_excerpt.log)، [۲۴۱ آزمون](live_20261220_python.log)، [گزارش نشست](EXOBOX_LIVE_BUGFIX_20261220.md)

## EXO-BUG-0037 — فشار retry و اجرای همزمان نامزدهای یک عنوان

- **Severity / Priority / Status** High / P1 / `FIXED VERIFIED` در محیط ایزوله
- **Affected** `HttpClient.download`، `Store.claim_media` و `_trailer_worker`.
- **Original behavior** ۵۰۳ در همان ردیف دوباره درخواست می‌شد. دو نامزد یک عنوان همزمان claim می‌شدند.
- **Expected behavior** توقف میزبان واقعی بعد از ۴۲۹/۵xx، یک claim فعال برای عنوان و ادامهٔ میزبان سالم.
- **Reproduction** پاسخ ۵۰۳ در localhost پس از redirect و claim همزمان دو اتصال SQLite.
- **Root cause** retry درخواستی از سیاست میزبان جدا بود و lease فقط روی ردیف اعمال می‌شد.
- **Implemented correction** cooldown مشترک، `Retry-After`، فیلتر lease، اولویت نامزد تازه و ثبت نتیجه روی claim معتبر.
- **Compatibility** schema تولید ثابت ماند. دانلودهای تولید اجرا نشدند.
- **Regression** `test_catalog_recovery.py::test_503_cooldown_shared_after_redirect_and_healthy_host_recovers` و `test_catalog_recovery.py::test_concurrent_claim_and_fallback_resolve_errors_and_reject_stale_write`.
- **Command** `python -m pytest catalog_scraper/tests/test_catalog_recovery.py -q`.
- **Before / After** در خط پایه هر دو نامزد یک عنوان قابل claim بودند. پس از اصلاح، نامزد دوم بعد از ثبت نتیجهٔ اول قابل اجرا است.
- **Remaining risks** cooldown فرایندی است و سرویس عمومی هنوز ۵۰۳ می‌دهد.
- **Rollback** بازگردانی کد موتور و نما. تغییر دادهٔ تولید برای بازگشت لازم نیست.
- **Evidence** [ریشه‌یابی](TRAILER_ROOT_CAUSE_REPORT.md) · [نتایج](CATALOG_RECOVERY_TEST_RESULTS.md)

## EXO-BUG-0038 — تریلر معتبرِ بزرگ، غیبت نامعلوم و خطای باز

- **Severity / Priority / Status** High / P1 / `FIXED VERIFIED` در آزمون Python
- **Affected** `v_catalog`، `Store.finish_trailer_claim`، `tmdb.enrich_title` و نمایش آماری دسکتاپ.
- **Original behavior** ردیف معتبر `oversize` نادیده گرفته می‌شد. TMDB ناموفق شواهد را حذف می‌کرد یا وضعیت `none` می‌ساخت. حل خطا با کلید ایجاد خطا هم‌خوان نبود.
- **Expected behavior** وضعیت معتبر بزرگ در تکمیل حساب شود. غیبت، نامعلوم و خطای نامزد حالت‌های جدا دارند.
- **Reproduction** ۳۸ ردیف `oversize` حاضر در ممیزی، و عنوان آزمایشی دارای تریلر بزرگ و نامزد TMDB.
- **Root cause** شرط ناقص view و استفاده از کلید متفاوت برای UPDATE خطا.
- **Implemented correction** بررسی فایل و وضعیت در گزارش، ثبت اتمی نتیجه و بستن خطاهای همان عنوان، افزودن نامزد TMDB بدون حذف شواهد.
- **Compatibility** schema 5 حفظ شد. هشدارهای تاریخی و ردیف‌های مشکوک ممیزی شدند.
- **Regression** `test_catalog_recovery.py::test_oversize_and_full_synopsis_count_for_completeness` و `test_catalog_recovery.py::test_tmdb_preserves_failure_evidence_and_explicit_absence_is_distinct`.
- **Command** `python -m pytest catalog_scraper/tests/test_catalog_recovery.py -q`.
- **Before / After** شمارش ثبت‌شده و حضور فایل اکنون در مسیرهای مربوط اعمال می‌شوند. خطای نامزد با موفقیت رسانهٔ همان عنوان بسته می‌شود.
- **Remaining risks** پخش دسکتاپ نصب‌شده و خطاهای باز تاریخی نیازمند بازبینی عملی‌اند.
- **Rollback** بازگردانی کد و نمای قبلی روی کپی آزمون.
- **Evidence** [ممیزی](CATALOG_COMPLETENESS_AUDIT.md) · [آزمون‌ها](CATALOG_RECOVERY_TEST_RESULTS.md)

## EXO-BUG-0032 — خطاهای دائمی تریلر و تصویر بی‌پایان تکرار می‌شدند
- **Severity / Priority / Status** High / P1 / `FIXED VERIFIED` در آزمون و لاگ زنده، ۲۰۲۶-۱۲-20
- **Affected modules/files/functions** catalog_scraper/http.py در classify_error؛ catalog_scraper/media.py در fetch_image و fetch_trailer
- **Original behavior** HTTP 404/410، خطای ffmpeg/Conversion failed، تصویر HTML/خراب و URL نامعتبر به‌صورت temporary 저장 و در دورهای بعدی repair بی‌پایان تکرار می‌شدند.
- **Expected behavior** خطاهای قطعی permanent شوند و دیگر تلاش نشوند؛ خطای دیسک/دیتابیس/شبکهٔ موقت temporary بماند.
- **Reproduction / fixture / observed failure** لاگ زنده: Prathichaya 404، Ideh_Asli_Poster.jpg با محتوای HTML و Fences با ffmpeg Conversion failed؛ آزمون `test_live_error_messages_are_classified_correctly` و `test_invalid_html_image_failure_is_permanent` و `test_ffmpeg_conversion_failure_in_fetch_trailer_is_permanent`.
- **Root cause / technical explanation** classify_error همهٔ خطاهای ناشناخته را temporary برمی‌گرداند و media خطای ffmpeg را از classify_error با الگوی درست جدا نمی‌کرد.
- **Implemented correction / reason** ترتیب transient سپس permanent در classify_error، افزودن الگوهای قطعی 404/410/ffmpeg/image/URL و دستهٔ permanent در fetch_trailer/fetch_image.
- **DB / User-data / Compatibility** فقط وضعیت خطا در ردیف‌های رسانه/تریلر؛ داده حذف نشد.
- **Regression test** `test_live_error_messages_are_classified_correctly`, `test_invalid_html_image_failure_is_permanent`, `test_ffmpeg_conversion_failure_in_fetch_trailer_is_permanent`
- **Command** `python -m pytest catalog_scraper/tests/test_live_bugfixes.py -q`
- **Before / After** در لاگ قدیمی error_category=temporary بود؛ در اجرای زندهٔ جدید همان موارد error_category=permanent ثبت شدند.
- **Remaining risks** خطاهای جدید سایت ممکن است الگوی تازه داشته باشند؛ خطاهای موقت شبکه همچنان تلاش مجدد دارند.
- **Rollback** بازگردانی classify_error و شرط‌های media؛ دادهٔ تولید تغییر نکرد.
- **Evidence** [لاگ زنده](live_20261220_catalog_excerpt.log)، [۲۴۱ آزمون](live_20261220_python.log)، [گزارش نشست](EXOBOX_LIVE_BUGFIX_20261220.md)

## EXO-BUG-0033 — پیام خطای ffmpeg فقط نویز پیشرفت بود
- **Severity / Priority / Status** Medium / P2 / `FIXED VERIFIED` در آزمون، ۲۰۲۶-۱۲-20
- **Affected modules/files/functions** catalog_scraper/media.py در _ffmpeg_error_detail و compress
- **Original behavior** خطای ffmpeg به شکل `ffmpeg error: h,dc,p: 73%...` ثبت می‌شد و علت واقعی (مثل Decode error rate یا Conversion failed) دیده نمی‌شد.
- **Expected behavior** خطاهای مفید آخرین خطوط stderr نگه داشته شود و نویز frame=/size=/u: حذف شود.
- **Reproduction / fixture / observed failure** آزمون `test_ffmpeg_error_keeps_real_reason_not_progress_noise` و آزمون زندهٔ Fences که پیام Decode error rate را نشان داد.
- **Root cause / technical explanation** MediaError از آخرین ۴۰۰ نویسهٔ خروجی ffmpeg استفاده می‌کرد که معمولاً انتهای نوار پیشرفت بود.
- **Implemented correction / reason** استخراج خطوط دارای نشانهٔ خطا و حذف خطوط پیشرفت در _ffmpeg_error_detail و استفاده در compress؛ در fetch_trailer پیام کامل‌تر ثبت می‌شود.
- **DB / User-data / Compatibility** فقط متن خطا در گزارش/DB؛ داده تغییر نکرد.
- **Regression test** `test_ffmpeg_error_keeps_real_reason_not_progress_noise`
- **Command** `python -m pytest catalog_scraper/tests/test_live_bugfixes.py -q`
- **Before / After** پیش از اصلاح پیام نویز بود؛ پس از اصلاح آزمون و لاگ زنده خطای واقعی را نشان دادند.
- **Remaining risks** بعضی ffmpegها پیام خطای غیرمعمول می‌دهند؛ در آن حالت آخرین خط غیرپیشرفت نگه داشته می‌شود.
- **Rollback** بازگردانی media.compress به کپی پیشین؛ داده تغییر نکرد.
- **Evidence** [لاگ زنده](live_20261220_catalog_excerpt.log)، [۲۴۱ آزمون](live_20261220_python.log)، [گزارش نشست](EXOBOX_LIVE_BUGFIX_20261220.md)

## EXO-BUG-0034 — وضعیت catalog_status.json در آماده‌سازی و رسانه کهنه می‌ماند
- **Severity / Priority / Status** High / P1 / `FIXED VERIFIED` در آزمون و اجرای زنده، ۲۰۲۶-۱۲-20
- **Affected modules/files/functions** catalog_scraper/pipeline.py در run_parallel و status_writer؛ catalog_scraper/runner.py در _write_status
- **Original behavior** نویسندهٔ وضعیت فقط پس از آماده‌سازی/با source_threads شروع می‌شد، در فاز prepare و رسانه updated_at ثابت می‌ماند و خطای آمار DB کل نوشتن وضعیت را متوقف می‌کرد؛ گاهی جایگزینی فایل هنگام خواندن هم‌زمان WinError 5 می‌داد.
- **Expected behavior** وضعیت از ابتدای prepare تا پایان همهٔ workerها پیوسته نوشته شود؛ خطای DB یا خواندن هم‌زمان وضعیت را نمیراند و مقدار قبلی حفظ شود.
- **Reproduction / fixture / observed failure** لاگ زندهٔ قبلی با updated_at ثابت و آزمون `test_status_write_survives_busy_database` و `test_status_write_retries_transient_replace_error`.
- **Root cause / technical explanation** دامنهٔ عمر thread وضعیت کوتاه بود و _write_status آمار/نوشتن را در یک try بدون cache/retry انجام می‌داد.
- **Implemented correction / reason** status_done/status_phase در run_parallel، writer از ابتدای prepare، cache آخرین stats/queue، و ۵ تلاش برای PermissionError/WinError 5/32.
- **DB / User-data / Compatibility** فقط فایل وضعیت؛ دادهٔ کاتالوگ تغییر ساختار نیافت.
- **Regression test** `test_status_write_survives_busy_database`, `test_status_write_retries_transient_replace_error`
- **Command** `python -m pytest catalog_scraper/tests/test_live_bugfixes.py -q`
- **Before / After** پیش از اصلاح updated_at ثابت بود؛ در اجرای زندهٔ جدید وضعیت در prepare و fetch با updated_at تازه دیده شد.
- **Remaining risks** خواندن بسیار سنگین فایل وضعیت توسط برنامه هنوز ممکن است چند تلاش لازم داشته باشد؛ پنج تلاش کوتاه پوشش می‌دهد.
- **Rollback** بازگردانی pipeline.py/runner.py از کپی پیشین؛ داده تغییر نکرد.
- **Evidence** [لاگ زنده](live_20261220_catalog_excerpt.log)، [۲۴۱ آزمون](live_20261220_python.log)، [گزارش نشست](EXOBOX_LIVE_BUGFIX_20261220.md)

## EXO-BUG-0035 — دو موتور هم‌زمان و خطای database is locked
- **Severity / Priority / Status** High / P0 / `FIXED VERIFIED` در آزمون و اجرای زنده، ۲۰۲۶-۱۲-20
- **Affected modules/files/functions** catalog_scraper/integrity.py در EngineLock؛ catalog_scraper/cli.py در main؛ src-tauri/src/commands/catalog.rs در active_catalog_pid
- **Original behavior** وضعیت کهنه باعث می‌شد اپ موتور زنده را مرده بداند و اجرای دوم را آغاز کند؛ دو موتور روی یک دیتابیس database is locked می‌دادند. شناسهٔ کهنهٔ PID هم فقط با تازگی ۶۰۰ ثانیه پذیرفته می‌شد.
- **Expected behavior** فقط یک موتور برای هر state folder اجرا شود؛ موتور دوم با پیام روشن خارج شود؛ تشخیص موتور زنده به تازگی فایل وضعیت وابسته نباشد و PID با command line/state تأیید شود.
- **Reproduction / fixture / observed failure** لاگ‌های 11:43، 18:21 و 19:46 با database is locked؛ آزمون `test_engine_lock_is_exclusive_and_reusable` و آزمون Rust stale_status_does_not_claim_unrelated_process.
- **Root cause / technical explanation** نبود قفل OS-level در پایتون و شرط age>600s در active_catalog_pid.
- **Implemented correction / reason** قفل انحصاری msvcrt/fcntl روی state/engine.lock در main پیش از _run با خروج کد ۴؛ حذف شرط ۶۰۰ ثانیه و اتکا به تأیید engine_process.
- **DB / User-data / Compatibility** فقط جلوگیری از اجرای هم‌زمان؛ ساختار DB ثابت است؛ دادهٔ موجود حفظ شد.
- **Regression test** `test_engine_lock_is_exclusive_and_reusable` و آزمون Rust stale_status_does_not_claim_unrelated_process (بدون بک‌تیک)
- **Command** `python -m pytest catalog_scraper/tests/test_live_bugfixes.py -q` و `cargo test --manifest-path src-tauri/Cargo.toml --target x86_64-pc-windows-gnu`
- **Before / After** پیش از اصلاح دو موتور هم‌زمان خطای قفل می‌دادند؛ پس از اصلاح engine.lock در اجرای زنده ساخته شد و ۲۰ آزمون Python و ۷۹ آزمون Rust پاس شدند.
- **Remaining risks** پیام خطای موتور دوم باید در UI تست شود؛ اجرای هم‌زمان دستی هنوز روی تولید آزموده نشد.
- **Rollback** حذف قفل/بازگردانی catalog.rs؛ بکاپ exe قبلی در کنار فایل نصب نگه داشته شد.
- **Evidence** [لاگ زنده](live_20261220_catalog_excerpt.log)، [۲۴۱ آزمون Python](live_20261220_python.log)، [۷۹ آزمون Rust](live_20261220_rust_test.log)، [گزارش نشست](EXOBOX_LIVE_BUGFIX_20261220.md)

## EXO-BUG-0036 — invalid trailer URL و data URI تصویر خطای موقت می‌ساختند
- **Severity / Priority / Status** Medium / P2 / `FIXED VERIFIED` در آزمون، ۲۰۲۶-۱۲-20
- **Affected modules/files/functions** catalog_scraper/media.py در fetch_trailer و fetch_image
- **Original behavior** URLهای چسبیده/دارای %20ftp:// یا دادهٔ data:image/svg+xml به شبکه فرستاده می‌شدند و خطای InvalidSchema/InvalidURL موقت تولید می‌کردند.
- **Expected behavior** URL نامعتبر تریلر و data URI تصویر بدون درخواست شبکه و با error_kind=permanent رد شوند.
- **Reproduction / fixture / observed failure** لاگ زنده: `network error InvalidSchema on data:image/svg+xml...` و `No connection adapters were found for 'ftp://film2media...`؛ آزمون `test_live_error_messages_are_classified_correctly` و `test_invalid_html_image_failure_is_permanent`.
- **Root cause / technical explanation** اعتبارسنجی URL پیش از client.download وجود نداشت و data URI به requests می‌رسید.
- **Implemented correction / reason** بررسی http(s) و نبود چند :// یا %20ftp در fetch_trailer؛ رد data:/خالی در fetch_image با permanent.
- **DB / User-data / Compatibility** فقط وضعیت خطای رسانه/تریلر؛ داده حذف نشد.
- **Regression test** `test_live_error_messages_are_classified_correctly`, `test_invalid_html_image_failure_is_permanent`
- **Command** `python -m pytest catalog_scraper/tests/test_live_bugfixes.py -q`
- **Before / After** پیش از اصلاح درخواست شبکه و خطای موقت بود؛ پس از اصلاح بدون درخواست شبکه permanent شد.
- **Remaining risks** URLهای غیرمعمول اما معتبر ممکن است به‌درستی رد نشوند؛ دامنهٔ آزمون فقط نمونه‌های لاگ است.
- **Rollback** بازگردانی شرط‌های media؛ دادهٔ تولید تغییر نکرد.
- **Evidence** [لاگ زنده](live_20261220_catalog_excerpt.log)، [۲۴۱ آزمون](live_20261220_python.log)، [گزارش نشست](EXOBOX_LIVE_BUGFIX_20261220.md)
