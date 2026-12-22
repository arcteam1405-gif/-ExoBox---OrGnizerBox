# مهاجرت‌های پایگاه‌داده EXOBOX

## ۱. نگاشت نسخه‌ها

| محل | `SCHEMA_VERSION`/schema | `scraper_version` | شاهد |
|---|---|---|---|
| کد فعلی `store.py` | `SCHEMA_VERSION = 5` | `SCRAPER_VERSION = "1.1.3"` | `VERIFIED` |
| تولید `D:\DOWNBOX\data\catalog.sqlite3` | 4 | 1.1.3 | `VERIFIED` فقط‌خواندنی (snapshot فاز ۳) |
| pilot پروژه `catalog/catalog.sqlite3` | 3 | 1.1.0 | `VERIFIED` فقط‌خواندنی (فاز ۴) |
| `catalog/manifest.json` | `schema_version: 1` | `1.0.0`، تاریخ 2026-12-14 | `VERIFIED` (محتوا)؛ ناسازگار با DB/کد |
| بکاپ فاز ۱ `docs/qa/backups/...` | schema 4 (کپی تولید) | 1.1.3 | گزارش فاز ۱ |

اختلاف `manifest` (۱) با دیتابیس pilot (۳) نشان می‌دهد manifest هنگام آخرین export/کد قدیمی تولید شده
و به‌روزرسانی نشده است؛ علت دقیق `UNKNOWN`.

## ۲. رفتار مهاجرت در `store.py` (`VERIFIED` از کد و تست‌ها)

- `Store` هنگام باز کردن دیتابیس، نسخه فعلی (`PRAGMA user_version`/`meta.schema_version`) را با
  `SCHEMA_VERSION` مقایسه می‌کند.
- اگر نسخه دیتابیس **جدیدتر** از کد باشد، بدون تغییر رد می‌شود (جلوگیری از تخریب نسخه جدید).
- مهاجرت در تراکنش اجرا می‌شود؛ در صورت خطا rollback می‌شود (تست‌های فاز ۱: rollback مهاجرت).
- جداول/ستون‌ها به‌صورت افزایشی اضافه می‌شوند؛ سپس `meta.schema_version` به ۵ و
  `scraper_version` به `1.1.3` به‌روزرسانی می‌شود.
- FTS5 و تریگرها در ساخت/مهاجرت ایجاد/همگام می‌شوند؛ نماها (`v_catalog`) بازسازی می‌شوند.

## ۳. تغییرات اسکیما تا نسخه ۵ (بازسازی از اسکیما/گزارش‌ها)

- پایه (نسخه‌های ۱–۳): `meta`, `titles`, `sources`, `versions`, `links`, `assets`, `trailers`,
  `subtitles`, `people`, `title_people`, `items_state`, `errors` (در pilot نسخه ۳ جدول `errors` وجود
  ندارد؛ در تولید نسخه ۴ وجود دارد), `review_queue`, `site_counters`, `titles_fts`.
- نسخه ۴ (تولید/کد فاز ۱): ستون‌های رسانه/متادیتای جدید از جمله `media_type` (در snapshot تولید
  موجود است)؛ جداول `title_age_ratings` و `content_warnings` هنوز در تولید نیستند.
- نسخه ۵ (کد فعلی، فاز ۲/۳):
  1. جدول `title_age_ratings` و `content_warnings` با FK CASCADE.
  2. ستون‌های `titles`: `age_rating_status` و ستون‌های رده/هشدار تکمیلی.
  3. ایندکس‌های فاز ۲/۳ از جمله `idx_titles_imdb`, `idx_titles_tmdb`, `idx_titles_documentary`,
     `idx_titles_age_status`, `idx_versions_title`, `idx_sources_title`, `idx_links_title`,
     `idx_subtitles_title`, `idx_warnings_title`, `idx_age_ratings_title`.
  4. اصلاحات ساختاری در CHECKها/یکتایی (طبق اسکیمای فعلی در [DATABASE_SCHEMA.md](DATABASE_SCHEMA.md)).

> توجه: فهرست بالا «آنچه در کد/نمونه اسکیمای ۵ هست» را توصیف می‌کند؛ متن دقیق هر مرحله مهاجرت
> تاریخی در کد `store._migrate` قابل ردیابی است و نسخه‌بندی میانی ۱→۲→۳→۴ به‌طور کامل در شواهد
> جداگانه ثبت نشده است (`PARTIALLY VERIFIED`).

## ۴. وضعیت تولید و pilot

- **تولید:** هنوز اسکیمای ۴ است؛ `title_age_ratings`، `content_warnings` و ستون
  `age_rating_status` در snapshot فاز ۳ وجود نداشتند. مهاجرت **انجام نشده** و برای حفظ داده
  فقط‌خواندنی مانده است.
- **pilot پروژه:** اسکیمای ۳؛ حتی جدول `errors` را ندارد. برای اجرای کد فعلی باید مهاجرت شود
  (روی کپی، نه فایل اصلی بدون تصمیم).
- **manifest:** `schema_version` و `scraper_version` قدیمی دارد؛ پس از هر export با کد فعلی باید
  بازتولید شود.

## ۵. روش امن مهاجرت (دستورالعمل عملیاتی — `PLANNED`، نیازمند تأیید کاربر)

1. توقف هر پردازنده/اسکرپر فعال و اطمینان از پایان نوشتن WAL.
2. بکاپ با SQLite Backup API (نه کپی خام در حین نوشتن) و ثبت sha256؛ اجرای `PRAGMA integrity_check` و
   `PRAGMA foreign_key_check` روی بکاپ.
3. آزمون مهاجرت روی **کپی** بکاپ: باز کردن با کد فعلی (`Store`) و بررسی:
   `schema_version=5`، وجود جداول/ستون/ایندکس‌ها، تعداد ردیف‌ها، `v_catalog`، FTS.
4. فقط با تأیید صریح کاربر، اجرای مهاجرت روی تولید پس از توقف سرویس‌های نویسنده؛ ثبت نتیجه و
   بکاپ جدید.
5. در صورت خطا: rollback تراکنش یا بازگردانی بکاپ با روش [BACKUP_AND_RESTORE](DATABASE_BACKUP_AND_RESTORE.md).

هیچ اسکریپت این سند خودکار اجرا نمی‌شود.

## ۶. تست‌های مرتبط

- مهاجرت/rollback/نسخه جدیدتر در تست‌های فاز ۱ و `test_phase2_regressions.py`/`test_phase3_*`
  پوشش داده شده‌اند (`VERIFIED`).
- تست‌های `test_phase3_isolated_e2e_30_steps` و `test_phase3_complete_32_step_scenario` روی دیتابیس تازه
  اسکیمای ۵ را می‌سازند و کل چرخه را تأیید می‌کنند.
- مهاجرت واقعی تولید `NOT VERIFIED` (عمداً اجرا نشده).


## نتیجهٔ تمرین نسخهٔ 1.1.7

`Store` پس از PRAGMAها، پیش از DDL تراکنش `BEGIN IMMEDIATE` باز می‌کند. نوشتن نسخه‌ها و
مهاجرت در همان تراکنش‌اند. تغییر ساختار قدیمی sources بدون executescript میانی انجام می‌شود.
`Store.transaction` فقط در خروج موفق سطح بیرونی commit می‌کند. `Store.tx` خطای lock
را پس از rollback به فراخواننده برمی‌گرداند. تکرار بدنهٔ کار فقط بر عهدهٔ فراخواننده است.

```powershell
python scripts/check_catalog_copy.py docs/qa/backups/catalog_prod_before_phase1_20261220-100003.sqlite3
python scripts/check_catalog_copy.py catalog/catalog.sqlite3
```

ابزار مبدأ را با mode=ro می‌خواند، با SQLite backup در پوشهٔ موقت کپی می‌سازد و
فقط آن کپی را باز می‌کند. [۱۶۲۱۵ عنوان](../qa/migration_snapshot.json) و [۵ عنوان](../qa/migration_pilot.json)
بدون افت شمارش ردیف‌های داده به نسخهٔ ۵ رسیدند. بررسی تولید INTEGRATION بعداً به ابزار اضافه شد
و روی pilot اجرا شد. جدول meta به دلیل تغییر نسخه از مقایسهٔ تعداد مستثنا است.
