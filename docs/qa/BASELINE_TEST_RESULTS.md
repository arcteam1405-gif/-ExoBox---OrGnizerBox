# نتیجه خط پایه تست‌ها — EXOBOX (کامپیوتر اصلی)

تاریخ: ۲۰۲۶-۱۲-۲۰
دستور: `python -m pytest catalog_scraper/tests -q`
محیط: `G:\ExoBox\exobox apps 2\orgnizerbox`، Python 3.13.14، بدون مخزن Git

## ۱. نتیجه خط پایه (پیش از هر اصلاح)

**133 passed, 3 failed in 26.56s**

نتیجه تاریخی «53 passed, 4 failed» از لپ‌تاپ با وضعیت فعلی این کامپیوتر یکسان نبود و بازتولید نشد. سه شکست واقعی خط پایه در ادامه ثبت شده است.

## ۲. جزئیات شکست‌های خط پایه

### شکست ۱
- شناسه: `catalog_scraper/tests/test_phase3_e2e.py::test_phase3_isolated_e2e_30_steps`
- فایل: `catalog_scraper/tests/test_phase3_e2e.py` خط ۴۳۹
- پیام: `AssertionError: assert (0 == 1)` برای `combo["total"]`
- رفتار مورد انتظار: فیلتر ترکیبی `type=series, source=zard, age_status=rated, warning_category=violence, warning_status=present, has_download=True, has_poster=True` یک عنوان (Dexter) برگرداند.
- رفتار مشاهده‌شده: صفر عنوان.
- علت احتمالی/تأییدشده: فیلتر `has_poster=True` در `Store.search_titles` فقط پوستر با `status='ok'` و `file_path` غیرخالی را می‌پذیرد. در تست فقط برای فیلم Verity پوستر دانلود شده بود و پوستر Dexter در وضعیت `pending` بود. با اجرای مرحله‌به‌مرحله فیلترها تأیید شد که تنها `has_poster=True` نتیجه را صفر می‌کند.
- پیش از تغییرات: بله (در اجرای اول قبل از هر ویرایش مشاهده شد).
- اصلاح: در ستاپ تست، دانلود و ثبت پوستر معتبر برای Dexter اضافه شد؛ منطق تولیدی فیلتر ضعیف نشد.

### شکست ۲
- شناسه: `catalog_scraper/tests/test_zard_parse.py::test_detail_basics`
- فایل: `catalog_scraper/tests/test_zard_parse.py` خط ۳۳ (و پس از اصلاح اول، خط ۳۷)
- پیام اول: `AssertionError: assert [] == ['Chris Columbus']` برای `directors`
- پس از اصلاح directors، پیام دوم: `assert None == 6.9` برای `imdb_rating`
- رفتار مورد انتظار: استخراج کارگردان و امتیاز IMDb از fixture ساختگی `zard-detail-synthetic.html`.
- رفتار مشاهده‌شده: کارگردان خالی و سپس IMDb خالی.
- علت تأییدشده: fixture ساختگی از کلاس‌های `.zn-*` و خط متنی `کارگردان: Chris Columbus` و `IMDb: 6.9` استفاده می‌کند، ولی پارسر فقط `.zh-cast`، `.zh-info` و ساختار `.zh-crew` را می‌شناخت.
- پیش از تغییرات: بله.
- اصلاح: در `catalog_scraper/parsers/zard.py` انتخابگر `.zn-cast`، `.zn-info` و fallback خط برچسب‌دار برای کارگردان/نویسنده اضافه شد.

### شکست ۳
- شناسه: `catalog_scraper/tests/test_zard_parse.py::test_cast_dedupe`
- فایل: `catalog_scraper/tests/test_zard_parse.py` خط ۶۱
- پیام: `AssertionError: assert 0 == 1` برای `names.count("Tom Hanks")`
- رفتار مورد انتظار: بازیگران از بلوک `.zn-cast` استخراج و تکراری‌ها حذف شوند.
- رفتار مشاهده‌شده: لیست بازیگران خالی.
- علت تأییدشده: همان علت شکست ۲؛ انتخابگر `.zn-cast` پوشش داده نمی‌شد.
- پیش از تغییرات: بله.
- اصلاح: انتخابگر `.zn-cast a[href*='/person/']` اضافه شد و تست پاس شد.

## ۳. وضعیت پس از اصلاحات

- `python -m pytest catalog_scraper/tests -q` → **170 passed in 14.25s** (۱۶۹ تست قبلی + تست‌های جدید؛ هیچ شکستی باقی نماند)
- تست‌های جدید این فاز: ۳۴ مورد در ۵ فایل:
  - `test_phase1_migration.py` (۴)
  - `test_phase1_source_failures.py` (۱۳)
  - `test_phase1_stats.py` (۶)
  - `test_phase1_hexdl_plugin.py` (۹)
  - `test_phase1_repair_scripts.py` (۲)
- `npx tsc --noEmit` → exit 0 (بدون خطا)
- `python -m compileall -q catalog_scraper scripts/plugins scripts/repair_ratings.py scripts/audit_ratings.py` → موفق
- بیلد/تست Rust: اجرا نشد (`cargo`/`rustc` نصب نیست)
- تست زنده لاگین/کپچا و اسکرپ زنده زردفیلم/HexDL: اجرا نشد
