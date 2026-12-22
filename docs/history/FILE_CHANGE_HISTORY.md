# تاریخچه تغییر فایل‌ها

این سند سه دسته را جدا می‌کند: (۱) تاریخچه قدیمی ریشه (`REPORTED`)، (۲) تغییرات فازهای ۱ تا ۳
(مستند به گزارش‌های QA و تست‌ها؛ بدون git diff رسمی چون Git وجود ندارد)، و (۳) فایل‌های جدید فاز ۴.
هیچ فایل حذف‌شده‌ای با شاهد قطعی ثبت نشده است (`UNKNOWN`).

## ۱. تغییرات فازهای ۱ تا ۳ (بر اساس گزارش‌ها و کد فعلی)

### فاز ۱ (`docs/qa/EXOBOX_PHASE_01_REPORT.md`)
- **تغییر یافته:** `catalog_scraper/http.py` (چالش‌ها/451/429/بلاک)، `catalog_scraper/store.py`
  (مهاجرت/آمار/rollback)، `catalog_scraper/qa.py` (گزارش/پوشش)، `catalog_scraper/parsers/zard.py`
  (سلکتور/برچسب‌ها/لینک‌ها)، `scripts/plugins/hexdl_documentary.py` یا افزونه نصب‌شده (مستند/IMDb)،
  `catalog_scraper/runner.py`/`metadata.py` (پشتیبانی تغییرات).
- **جدید:** `catalog_scraper/tests/test_phase1_hexdl_plugin.py`, `test_phase1_migration.py`,
  `test_phase1_regressions.py`, `test_phase1_repair_scripts.py`, `test_phase1_source_failures.py`,
  `test_phase1_stats.py`؛ `scripts/repair_ratings.py`, `scripts/repair_documentary.py`,
  `scripts/audit_ratings.py`؛ شواهد `docs/qa/phase1_*`؛ بکاپ‌ها در `docs/qa/backups/`.
- **بایگانی/حذف از مسیر فعال:** گزارش‌های لپ‌تاپ به `docs/qa/EXOBOX_PHASE_01_REPORT_LAPTOP_ARCHIVE.md`
  و `..._02_...` منتقل شدند (حذف فیزیکی نشدند؛ `REPORTED`/`VERIFIED` وجود).

### فاز ۲ (`docs/qa/EXOBOX_PHASE_02_REPORT.md`)
- **تغییر یافته:** `catalog_scraper/store.py` (اسکیمای ۵/جداول شاهد/اعتبارسنجی عددی/رده و
  هشدار/حفظ `is_documentary`/تصویر)، `catalog_scraper/age_rating.py` (تکمیل قواعد)،
  `catalog_scraper/metadata.py`, `catalog_scraper/tmdb.py` (نگاشت امتیاز)،
  `catalog_scraper/media.py`, `catalog_scraper/integrity.py`, `catalog_scraper/runner.py`,
  `catalog_scraper/pipeline.py`, `catalog_scraper/media_state.py` (پایه/تکمیل)،
  `src-tauri/src/commands/local_assets.rs` (`looks_kids`؛ بیلد نشد).
- **جدید:** `catalog_scraper/tests/test_phase2_e2e.py`, `test_phase2_integration_dataset.py`,
  `test_phase2_media_audit.py`, `test_phase2_metadata_quality.py`, `test_phase2_native_media.py`,
  `test_phase2_regressions.py`؛ `scripts/audit_media_consistency.py`؛
  `docs/qa/phase2_production_media_audit.json`.
- **اصلاح سیاست در همان بازه:** تست/پیاده‌سازی فشرده‌سازی ۷۲۰p در `media.py` و تست‌های بومی
  (`test_native_compress_keeps_720p_and_lowers_bitrate` و ...).

### فاز ۳ (`docs/qa/EXOBOX_PHASE_03_REPORT.md`)
- **تغییر یافته:** `catalog_scraper/store.py` (هویت/ادغام/جست‌وجو/ایندکس‌ها/محاسبه آمار/خطا/ذخیره
  رسانه/export)، `catalog_scraper/media_state.py` (حالت‌ها/قفل/جایگزینی ناموفق)،
  `catalog_scraper/utils.py` (لاگ ساخت‌یافته/پاک‌سازی)، `catalog_scraper/runner.py` (completeness
  max/لوگ/رسیدگی)، `catalog_scraper/pipeline.py` (worker/توقف منبع/خطا)،
  `catalog_scraper/media.py` (یکپارچگی/فشرده‌سازی/خطا)، `scripts/audit_duplicates.py` (بهینه‌سازی
  و سخت‌گیری طبقه‌بندی).
- **جدید:** `catalog_scraper/tests/test_phase3_regressions.py`, `test_phase3_extended.py`,
  `test_phase3_mission_scenario.py`, `test_phase3_e2e.py` (تاریخ ایجاد/تکمیل در همین فاز)؛
  `scripts/bench_phase3.py`؛ شواهد `docs/qa/bench_phase3.json`, `phase3_duplicate_audit.json`,
  `phase3_production_snapshot.json`, `phase3_full_tests.log`؛ گزارش فاز ۳.
- **توجه:** برخی فایل‌ها (مثل `test_phase3_e2e.py` یا `media_state.py`) ممکن است در فازهای قبل
  ایجاد/آماده شده و در فاز ۲/۳ تکمیل شده باشند؛ تاریخ دقیق ایجاد اولیه بدون Git `UNKNOWN` است.

## ۲. فایل‌های جدید فاز ۴ (این نشست — `VERIFIED` با وجود فایل)

- مستندات: `docs/README.md` و همه فایل‌های `docs/project/`, `docs/architecture/`,
  `docs/database/`, `docs/scrapers/`, `docs/metadata/`, `docs/media/`, `docs/development/`,
  `docs/history/`, `docs/handover/`؛ `docs/qa/DOCUMENTATION_AUDIT.md`,
  `docs/qa/EXOBOX_PHASE_04_REPORT.md` (این گزارش‌ها در انتهای کار ساخته شدند).
- ابزار: `scripts/validate_docs.py`.
- شواهد اجرای فاز ۴: `docs/qa/phase4_full_tests.log`, `docs/qa/phase4_tsc.log`.
- **فایل موقت (حذف‌شده):** در پوشهٔ `scripts/` دو ابزار `_schema_dump.py` و `_inventory.py` فقط برای استخراج
  اسکیما/فهرست ماژول‌ها در همین نشست ساخته و پس از استفاده حذف می‌شوند (حذف در انتهای کار ثبت می‌شود).
- **دست‌نخورده:** کد محصول، دیتابیس تولید (`mtime` ثابت)، `catalog/catalog.sqlite3`، گزارش‌های
  فاز ۱–۳، `manifest.json`، مستندات ریشه.

## ۳. فایل‌های قدیمی ریشه (`REPORTED`)

تاریخچه تغییرات فازهای قدیمی در `CHANGELOG.md` ریشه ثبت شده است؛ مهم‌ترین فایل‌های آن دوره:
`scraper/film2media/`, `src-tauri/src/commands/film2media.rs`, `catalog_scraper/` (نسخه اولیه),
`catalog/INTEGRATION.md`, `catalog/manifest.json`, `extension/`, `installer/`. جزئیات دقیق
فایل‌به‌فایل آن دوره بدون Git قابل بازسازی نیست (`PARTIALLY VERIFIED`).

## ۴. قاعده ثبت آینده

هر تغییر جدید باید در [CHANGELOG.md](CHANGELOG.md) با شناسه `CHG-NNNN`، فایل‌های تغییر یافته/جدید/حذف‌شده
و وضعیت تأیید ثبت شود؛ در نبود Git، نام فایل‌های زمان‌دار بکاپ/شاهد را ذخیره کنید.


## بازیابی ۲۰۲۶-۱۲-۲۰ • نسخهٔ 1.1.7 • Git revision UNKNOWN

| تغییر | فایل‌ها و اثر |
|---|---|
| EXO-CHG-041 | در catalog_scraper تغییر store.py، config.py، .env.example، auth.py و matchdoc.py. آزمون تازه [test_recovery.py](../../catalog_scraper/tests/test_recovery.py) |
| EXO-CHG-042 | در src-tauri/src/commands تغییر catalog.rs، film2media.rs، settings.rs، local_assets.rs، media.rs، drives.rs و extension_bridge.rs. رگرسیون‌ها در backend_tests.rs و catalog.rs. متن Film2MediaWorkspace.tsx و انتخاب میزبان محلی در server.ts |
| نسخه | package.json، package-lock.json، Cargo.toml، Cargo.lock، tauri.conf.json و خروجی dist. نصاب جدید و SHA256 در installer |
| EXO-CHG-043 | ابزارهای جدید [check_catalog_copy.py](../../scripts/check_catalog_copy.py) و [validate_docs.py](../../scripts/validate_docs.py)، فرهنگ دسکتاپ، دستورها، گزارش‌های QA، تحویل و اصلاح ارجاع‌های مستندات. ابزار موقت استخراج AST و اسکیما و آزمون تک‌تابعی پس از استفاده حذف شدند. |

فهرست بر اساس تغییرهای قابل مشاهده در این نشست است. بازیابی دقیق در سطح commit ممکن نیست.
