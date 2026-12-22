# تغییرات EXOBOX (CHANGELOG مهندسی)

تاریخچه قدیمی فازهای ۱ تا ۱۶ در `CHANGELOG.md` ریشه پروژه حفظ شده است (`REPORTED`؛ تاریخ‌های
۲۰۲۶-۱۲-۱۴ تا ۲۰۲۶-۱۲-۱۷). این سند تغییرات قابل‌بازیابی مهندسی روی رایانه اصلی و فاز ۴ را با
جزئیات فنی ثبت می‌کند. تاریخ‌ها تاریخ محلی سیستم‌اند؛ منطقه زمانی در شواهد ثبت نشده است.

قالب: `CHG-NNNN` — تاریخ — منبع/تأیید — فایل‌ها — رفتار قبلی/جدید — DB — تست/وضعیت — rollback.

## ۲۰۲۶-۱۲-۲۱ — بازیابی جریان کاتالوگ

- **CHG-4005** — درخواست عمومی تریلر بعد از ۴۲۹/۵xx به cooldown میزبان واقعی می‌رود. claim بر مبنای عنوان و اولویت نامزد تازه عمل می‌کند. رفرش و TMDB تاریخچهٔ نامزدها را نگه می‌دارند. نتیجهٔ معتبر و حل خطای متناظر در یک transaction ثبت می‌شوند.
- **CHG-4006** — SQLite و Rust وضعیت `oversize` را در تکمیل ثبت‌شده می‌پذیرند. گزارش ذخیره‌سازی وجود فایل را می‌سنجد و کارت TMDB شمارندهٔ مستقل دارد. تغییر نسخهٔ schema یا اجرای عملیات تولید انجام نشد. rollback کد در انتشار بعدی نمای نسخهٔ قبل را بازمی‌سازد. [ممیزی](../qa/CATALOG_COMPLETENESS_AUDIT.md) · [تست‌ها](../qa/CATALOG_RECOVERY_TEST_RESULTS.md)

## خلاصه تاریخچه قدیمی (REPORTED — بدون بازتولید مستقل)

- **قدیمی-۱ (وب/دسکتاپ):** ساخت رابط React/Vite، معماری بک‌اند Tauri/Rust، نصب‌کننده ویندوز.
- **قدیمی-۲ (اسکرپر F2M و پل دسکتاپ):** `scraper/film2media/` با UUIDv5/کپچا/JSON؛ جدول‌های
  `f2m_items`/`f2m_assets`/`f2m_runs`؛ رفع کپچا/UTF-8/تکرار و پشتیبان JSON.
- **قدیمی-۳ (موتور کاتالوگ کامل):** `catalog_scraper/` برای f2m/zard، صف `items_state`، جلوگیری
  از تکراری، `--metadata-only`، فایل وضعیت زنده، فرمان‌های `catalog_status`/`catalog_run`/`catalog_sync`.
- **قدیمی-۴ (۱.۱.۰ تا ۱.۱.۳):** افزونه دستی، دوبله/زیرنویس دقیق، داده متنی کامل، ارتقای موتور/ترمیم،
  حالت بی‌وقفه، اسکرپر موازی + TMDB + تریلر + لیست خطا (طبق `CHANGELOG.md` ریشه).

## فاز ۱ — بازیابی و سلامت داده (۲۰۲۶-۱۲-۲۰)

- **CHG-1001 — مستندسازی/بازیابی محیط رایانه اصلی:** شناسایی دیتابیس تولید `D:\DOWNBOX\data\catalog.sqlite3`
  (۱۶٬۲۱۵ عنوان، اسکیمای ۴) و پایگاه‌داده برنامه `cinematec.db`؛ بایگانی گزارش‌های لپ‌تاپ. شواهد:
  `docs/qa/PRIMARY_COMPUTER_RECOVERY.md`. تست: بازرسی فقط‌خواندنی. وضعیت `VERIFIED`.
  Rollback: ندارد (فقط خواندن/مستند).
- **CHG-1002 — بکاپ بومی SQLite:** ساخت بکاپ 416,813,056 B با sha256
  `b5f715230a5989c2fa417795bf50b8fec11d0e488affba98637743e6cf32cc1a`، `integrity_check=ok`، FK=0.
  فایل: `docs/qa/backups/catalog_prod_before_phase1_20261220-100003.sqlite3`. تست: PRAGMA روی بکاپ.
  وضعیت `VERIFIED`. Rollback: بکاپ خودش مدرک بازیابی است.
- **CHG-1003 — توضیح اختلاف ۱۲۴ عنوان:** ۵۲ عنوان فقط HexDL + ۷۲ بدون منبع = ۱۲۴ نسبت به ۱۶٬۰۹۱.
  شواهد: گزارش فاز ۱/`phase1_production_audit_summary.json`. وضعیت `VERIFIED`.
- **CHG-1004 — اصلاح افزونه HexDL:** ست کردن `is_documentary` واقعی، اصلاح استخراج IMDb rating، رد
  صفحه غیرعنوان. فایل‌ها: `scripts/plugins/hexdl_documentary.py` (+ نسخه AppData). رفتار قبلی:
  مستند همیشه ۰/امتیاز ناقص؛ جدید: تشخیص از ژانر/URL آرشیو/برچسب IMDb معتبر. DB: فقط در واردات
  جدید/تعمیر؛ تولید تغییر نکرد. تست: `test_phase1_hexdl_plugin.py` (۹ تابع). وضعیت `VERIFIED`.
  Rollback: بازگرداندن افزونه از `docs/qa/backups/` و عدم اعمال تعمیر.
- **CHG-1005 — اصلاح پارسر Zard:** پشتیبانی `.zn-*`/خطوط برچسب‌دار (خلاصه/کارگردان/بازیگران)،
  جداسازی لینک‌های Dexter بر اساس صدا/فصل، نگاشت gateway و پرچم ۱۰۸۰. فایل: `catalog_scraper/parsers/zard.py`
  و `metadata.py`. تست: `test_zard_parse.py` (`test_detail_basics`, `test_cast_dedupe`,
  `test_gateway_quality_mapping_and_1080_flag`)، `test_phase1_regressions.py`. وضعیت `VERIFIED`
  در fixture؛ زنده `NOT VERIFIED`.
- **CHG-1006 — اصلاح آمار `titles_by_site` و تشخیص خرابی منبع:** `store.stats`/`qa.build_report`
  با JOIN و شمارش درست؛ `http` چالش‌های Cloudflare/Anubis/451/429 و خطاهای مرزی را دسته‌بندی کرد.
  فایل‌ها: `store.py`, `qa.py`, `http.py`. تست: `test_phase1_stats.py`, `test_phase1_source_failures.py`,
  `test_phase1_regressions.py`. وضعیت `VERIFIED` با mock؛ زنده `NOT VERIFIED`.
- **CHG-1007 — مقاوم‌سازی مهاجرت:** تست/اصلاح مهاجرت v3/v4، رد نسخه جدیدتر بدون تغییر، rollback و
  retry. فایل: `store.py`. تست: `test_phase1_migration.py`. وضعیت `VERIFIED`.
- **CHG-1008 — ابزار تعمیر کنترل‌شده:** `scripts/repair_documentary.py`, `scripts/repair_ratings.py`,
  `scripts/audit_ratings.py` با dry-run پیش‌فرض/بکاپ/بازبینی. تست: `test_phase1_repair_scripts.py`.
  وضعیت `VERIFIED` در تست؛ روی تولید فقط dry-run (۷٬۰۴۸/۷۷۰/۶/۲۲/۵٬۲۰۶/۱٬۹۱۹).
  نتیجه فاز ۱: `170 passed in 14.25s` ([گزارش فاز ۱](../qa/EXOBOX_PHASE_01_REPORT.md)).

## فاز ۲ — ایمنی محتوا، کیفیت متادیتا، رسانه (۲۰۲۶-۱۲-۲۰)

- **CHG-2001 — رده سنی و هشدار محتوا:** افزودن `age_rating.py`, ستون‌های رده/هشدار، جداول
  `title_age_ratings`/`content_warnings` (اسکیمای ۵)، شواهد هر منبع، تعارض، دستی؛ تست‌ها:
  `test_phase2_regressions.py`. DB: اسکیمای ۵؛ تولید مهاجرت نشد. وضعیت `VERIFIED` پایتون.
- **CHG-2002 — اعتبارسنجی عددی و جداسازی TMDB:** `Store._clean_payload`؛ `tmdb.enrich_title` امتیاز
  TMDB را فقط `meta_json.tmdb`؛ `is_documentary` با max حفظ؛ رد placeholder `<8x8`. تست:
  `test_phase2_metadata_quality.py`, `test_phase2_regressions.py`. وضعیت `VERIFIED`.
- **CHG-2003 — رسانه بومی و اعتبارسنجی:** `media.py`, `integrity.py`, تست‌های ffmpeg واقعی؛
  سیاست اعتبارسنجی تصویر/ویدیو، فایل موقت، جایگزینی اتمیک، حفظ فایل معتبر. تست:
  `test_phase2_native_media.py` (۱۲ تابع/۱۹ مورد). وضعیت `VERIFIED` روی رایانه اصلی.
- **CHG-2004 — ممیزی رسانه غیرمخرب:** `scripts/audit_media_consistency.py`؛ خروجی:
  `docs/qa/phase2_production_media_audit.json`. تست: `test_phase2_media_audit.py`. وضعیت `VERIFIED`.
- **CHG-2005 — فشرده‌سازی تریلر با حفظ ۷۲۰p:** به‌روزرسانی سیاست بعد از فاز ۲: حفظ رزولوشن، CRF30
  + سقف بیت‌ریت، تلاش دوم CRF32 بدون صدا؛ تست‌های بومی `test_native_compress_keeps_720p_and_lowers_bitrate`
  و `test_native_fetch_trailer_keeps_720p_and_reduces_size`. وضعیت `VERIFIED`.
- **CHG-2006 — تغییر Rust `looks_kids`:** فایل `src-tauri/src/commands/local_assets.rs` (حدود خط ۲۷۵)
  برای رده/کودک؛ بیلد نشد. وضعیت `NOT VERIFIED`.
- نتیجه فاز ۲: `205 passed in 87.28s` ([گزارش فاز ۲](../qa/EXOBOX_PHASE_02_REPORT.md)).

## فاز ۳ — هویت، تکراری‌ها، همگام‌سازی، جست‌وجو، پایداری (۲۰۲۶-۱۲-۲۰)

- **CHG-3001 — هویت کانونیکال/ادغام:** تقویت `find_title`, `_conflicting_ids`, `merge_titles`
  (dry-run/اعتبارسنجی/rollback)؛ تست‌های `test_identity_*`, `test_merge_titles_*`. وضعیت `VERIFIED`.
- **CHG-3002 — بهینه‌سازی/سخت‌گیری ممیزی تکراری:** `scripts/audit_duplicates.py` شمارش دسته‌ای
  (رفع N+1)، سقف DF توکن‌ها (≤200)، نامشابه‌ها با ID متفاوت دیگر `conflicting` نمی‌شوند،
  containment ضعیف → `ambiguous`؛ فقط‌خواندنی؛ تولید: ۱۷٬۷۶۸ کاندید/۷۷ confirmed/۱۴۸ high/۳٬۹۵۰
  ambiguous/۸۵۷ conflicting/۱۲٬۷۳۶ separate؛ ۲۹۱ گروه ID؛ `fk=0`. تست:
  `test_duplicate_audit_is_read_only_and_classifies_pairs` و ممیزی واقعی. وضعیت `VERIFIED`.
- **CHG-3003 — حفظ `completeness` در رفرش ناقص:** `runner.py` با max؛ تست
  `test_idempotent_ingestion_three_runs_with_updates_and_rollback`. وضعیت `VERIFIED`.
- **CHG-3004 — حالت‌های دسترسی/دانلود:** `media_state.py` (`STATE_*`, `classify_media`,
  `classify_availability`, `download_action`, `run_locked_download`) و جایگزینی ناموفق موقت →
  `STATE_INACCESSIBLE` (نه `STATE_MISSING`). تست: `test_media_states_version_identity_and_download_guards`,
  `test_locked_download_*`. وضعیت `VERIFIED`.
- **CHG-3005 — لاگ ساخت‌یافته/پاک‌سازی:** `utils.log_operation`, `sanitize_sensitive`؛ تست
  `test_secret_redaction_and_error_classification`. وضعیت `VERIFIED`.
- **CHG-3006 — فیلترهای جست‌وجوی مدیریتی و ایندکس‌ها:** `Store.search_titles` با فیلترهای
  ژانر/منبع/رده/هشدار/رسانه/دانلود/`missing_field`، نرمال‌سازی؛ ایندکس‌های جدید؛ بنچمارک
  ۱۶k (`docs/qa/bench_phase3.json`). تست: `test_search_titles_normalization_filters_and_pagination`,
  `test_phase3_extended.py`. وضعیت `VERIFIED` (فارسی full scan باقی است).
- **CHG-3007 — تست‌های تکمیلی/سناریوی مأموریت:** `test_phase3_extended.py` (۷ تابع)،
  `test_phase3_mission_scenario.py` (۳۲ مرحله، ffmpeg واقعی، پاس ۱۱٫۵۰s). وضعیت `VERIFIED`.
- **CHG-3008 — شواهد تولید:** snapshot/duplicate audit/benchmark در `docs/qa/`. وضعیت `VERIFIED`.
- نتیجه فاز ۳: `216 passed in 24.01s` ([گزارش فاز ۳](../qa/EXOBOX_PHASE_03_REPORT.md)).

## فاز ۴ — مستندسازی دائمی و ممیزی (۲۰۲۶-۱۲-۲۰)

- **CHG-4001 — ساخت ساختار کامل مستندات:** همه فایل‌های خواسته‌شده در `docs/` (project,
  architecture, database, scrapers, metadata, media, development, qa, history, handover)؛ گزارش‌های
  فاز ۱–۳ و شواهد حفظ شدند. وضعیت `VERIFIED` پس از اعتبارسنجی.
- **CHG-4002 — اسکریپت اعتبارسنجی:** `scripts/validate_docs.py` (لینک‌ها، فایل‌ها، نمادها، جدول/ستون،
  تست‌ها، وضعیت باگ‌ها، دیاگرام‌ها، اسرار). اجرا و نتیجه در `docs/qa/DOCUMENTATION_AUDIT.md`.
  وضعیت `VERIFIED` پس از پاس.
- **CHG-4003 — بازاجرای تست‌ها/بررسی‌ها:** `pytest` → ۲۱۶ پاس در ۲۴٫۷۶ ثانیه
  (`docs/qa/phase4_full_tests.log`)، `npx tsc --noEmit` خروج ۰، `compileall` خروج ۰، نبود
  Rust/تست زنده ثبت شد.
- **CHG-4004 — یافته‌های ممیزی:** ناسازگاری manifest/pilot/تولید، اعتبارنامه‌های پیش‌فرض در
  سورس، `missing_files=1`/`orphans=78` و README/Old docs بدون تغییر. هیچ تغییری روی داده تولید یا
  کد محصول انجام نشد.
- گزارش: [EXOBOX_PHASE_04_REPORT.md](../qa/EXOBOX_PHASE_04_REPORT.md).

## تغییرات Working Tree (خارج از فازها)

- فایل‌های موجود `README.md`, `ARCHITECTURE.md`, `CHANGELOG.md`, `DESKTOP.md`,
  `TAURI_RUST_BACKEND.md` بدون تغییر حفظ شدند (`VERIFIED` از محتوای فعلی).
- فایل‌های حساس/وضعیت (`state/`, `.env` احتمالی) وارد مستندات نشدند.


## بازیابی ۲۰۲۶-۱۲-۲۰ • نسخهٔ 1.1.7 • Git revision UNKNOWN

### EXO-CHG-041 • TASK-010، 027 و 031

EXO-BUG-0020، 0022 تا 0024 و 0029. مرز commit، انتقال خطای lock، rollback مهاجرت،
حذف مقدار ورود و خروجی آمار سایت اصلاح شدند. [نتایج آزمون](../qa/TEST_RESULTS.md).
ساختار نسخه ۵ و وابستگی‌ها ثابت‌اند. چرخش اطلاعات حساب باز است.

### EXO-CHG-042 • TASK-007 و 028 تا 030

EXO-BUG-0025 تا 0028. ردهٔ صریح، مسیریابی کودک، کنترل شناسهٔ موتور و کپی محافظت‌شده.
نسخهٔ مبدأ حفظ می‌شود. کلید TMDB از محیط به فرایند فرزند می‌رسد. [۷۹ آزمون](../qa/rust_after.log).
برای برگشت از نصاب 1.1.6 و پشتیبان هماهنگ استفاده شود. خطرهای قبلی در نسخهٔ قدیمی وجود دارند.

### EXO-CHG-043 • TASK-020، 026 و 032

تطبیق مرجع ماژول‌ها و اسکیما، شواهد آزمون، دستورهای بازیابی، اعتبارسنجی و [گزارش](../qa/EXOBOX_FINAL_ENGINEERING_REPORT.md).
تاریخچهٔ سه فاز و گزارش‌های لپ‌تاپ حفظ شد.

### EXO-CHG-044 • TASK-033

EXO-BUG-0030 تا 0036: گارد تصویر/تریلر، طبقه‌بندی خطای قطعی، پیام ffmpeg، وضعیت زنده و
تلاش مجدد WinError 5، قفل موتور `engine.lock` و حذف شرط ۶۰۰ ثانیه در Rust. اپ ۱٫۱٫۷ روی
کامپیوتر دوم با `tauri build` بازسازی و جایگزین شد (بکاپ `.bak-20261220`). ۲۴۱ آزمون Python و
۷۹ آزمون Rust پاس شدند؛ موتور با قفل و وضعیت زنده اجرا شد. [گزارش نشست](../qa/EXOBOX_LIVE_BUGFIX_20261220.md)
و [نتایج آزمون](../qa/TEST_RESULTS.md). دادهٔ تاریخی مهاجرت/پاک نشد؛ F2M/TMDB بدون ورود/پروکسی باز است.
