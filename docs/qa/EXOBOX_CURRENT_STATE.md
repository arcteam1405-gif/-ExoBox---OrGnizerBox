# EXOBOX — وضعیت فعلی (۲۰۲۶-۱۲-۲۰)

## ممیزی و بازیابی ۲۰۲۶-۱۲-۲۱

snapshot جدید تولید ۱۶٬۲۲۵ عنوان و schema 5 دارد. ممیزی فقط‌خواندنی ۲٬۰۲۸ عنوان کامل با فایل روی دیسک نشان داد. کد بازیابی صف و شمارنده‌ها در checkout به‌روز شد. دسترسی عمومی به CDN و پخش در برنامهٔ نصب‌شده هنوز محدودیت آزمون دارند. افزونهٔ نصب‌شدهٔ HexDL نسخهٔ 2026-12-19.2 و checkout نسخهٔ 2026-12-21.1 است. داده و نصب تولید تغییر نکردند. [ممیزی](CATALOG_COMPLETENESS_AUDIT.md) · [آزمون‌ها](CATALOG_RECOVERY_TEST_RESULTS.md)

## نشست دیباگ زنده روی کامپیوتر دوم (۲۰۲۶-۱۲-۲۰)

- باگ‌های ۰۰۳۰ تا ۰۰۳۶ در [دفتر باگ‌ها](BUG_REGISTER.md) ثبت و اصلاح شدند:
  گارد تصویر/تریلر، طبقه‌بندی خطای دائمی، پیام ffmpeg، وضعیت زنده، قفل موتور و URL نامعتبر.
- کامپیوتر دوم (`RAYANEH_KOMAK`): [۲۴۱ آزمون Python](live_20261220_python.log) و [۷۹ آزمون Rust](live_20261220_rust_test.log)
  پاس شدند؛ ساخت Tauri در ۳ دقیقه و ۲۹ ثانیه موفق بود ([لاگ](live_20261220_tauri_build.log)).
  اپ ۱٫۱٫۷ جایگزین و موتور با `engine.lock` و وضعیت زنده اجرا شد. F2M بدون ورود و
  TMDB بدون پروکسی لوکال باز است. [گزارش کامل](EXOBOX_LIVE_BUGFIX_20261220.md).
- دادهٔ تاریخی `D:\DOWNBOX\data` مهاجرت یا پاک‌سازی نشد. TASK-033 در [صف](EXOBOX_AUTONOMOUS_TASK_QUEUE.md).

## تحویل نسخهٔ 1.1.7 • فاز ۴

- آخرین کار ثبت‌شده TASK-033 است. [گزارش تحویل](EXOBOX_FINAL_ENGINEERING_REPORT.md) وضعیت مرجع است.
  [صف](EXOBOX_AUTONOMOUS_TASK_QUEUE.md) کارهای باز را با محدودیت هر کدام نشان می‌دهد.
- [۲۲۲ آزمون Python](final_python.log)، [۷۹ آزمون Rust](rust_after.log)، [TypeScript](final_tsc.log)
  و [ساخت NSIS](build_windows.log) موفق بودند. هیچ شکست باقی‌مانده در این اجراها ثبت نشد.
  [شکست اجرای موازی](windows_rust.log) با CARGO_BUILD_JOBS=1 برطرف شد.
- کاتالوگ اصلی D:/DOWNBOX/data/catalog.sqlite3 نسخه ۴ است. آخرین بکاپ بررسی‌شده
  [مشخصات فاز ۱](phase1_production_audit_summary.json) دارد. تمرین مهاجرت
  [پشتیبان](migration_snapshot.json) و [pilot](migration_pilot.json) موفق بود.
  هیچ تغییر یا ترمیمی روی اصل انجام نشده است.
- Git در این پوشه وجود ندارد. [فهرست تغییر](../history/FILE_CHANGE_HISTORY.md) و
  [تاریخچه](../history/CHANGELOG.md) جایگزین شواهد commit هستند.
- کار فعال اجرایی باقی نمانده است. ابتدا TASK-008 روی پروفایل ایزوله، سپس TASK-009 با دسترسی معتبر
  و TASK-010 توسط مالک حساب. برای داده‌های اصلی ابتدا TASK-001. [روش ادامه](../handover/RESUME_INSTRUCTIONS.md).

وضعیت پیش از بازیابی ابزارها و اعداد اولیه در [خط پایه‌ها](TEST_RESULTS.md) و [تاریخچه](../history/SESSION_HISTORY.md) ثبت شده‌اند.

## آنچه اکنون کار می‌کند (تأییدشده)

- ساخت/مهاجرت اسکیما ۵ در DB موقت، FTS5/نمای `v_catalog`.
- کشف/پارسرهای f2m/zard/افزونه با fixture؛ محافظ دانلود فیلم؛ دسته‌بندی خطا/451/چالش‌ها.
- هویت کانونیکال پایدار، ادغام کنترل‌شده (dry-run/rollback)، جلوگیری از ادغام سال/نوع/ID متعارض.
- رده سنی/هشدار شواهد‌محور، اعتبارسنجی عددی، جداسازی TMDB/IMDb، حفظ داده در رفرش ناقص.
- رسانه: تصویر WebP معتبر، تریلر با ffmpeg/ffprobe و حفظ ۷۲۰p/سقف بیت‌ریت، جایگزینی اتمیک/قفل.
- حالت‌های `media_state` و `run_locked_download`؛ لاگ ساخت‌یافته/redaction.
- جست‌وجوی مدیریتی با فیلترهای جدید و ایندکس‌های فاز ۳؛ ممیزی تکراری/رسانه/رده؛ بنچمارک ایزوله.
- MEMORY: گزارش‌های خطا/وضعیت `report`/`storage`/`errors`.

برای موارد باز به [مسائل شناخته‌شده](KNOWN_ISSUES.md) مراجعه کنید.

## قواعد به‌روزرسانی این سند

پس از هر تغییر معنادار: [BUG_REGISTER](BUG_REGISTER.md)، [CHANGELOG](../history/CHANGELOG.md)،
[TEST_RESULTS](TEST_RESULTS.md)، [AUTONOMOUS_TASK_QUEUE](EXOBOX_AUTONOMOUS_TASK_QUEUE.md)،
[NEXT_ACTIONS](../handover/NEXT_ACTIONS.md) و این سند را به‌روز کنید. برای تغییرات داده، بکاپ و
شواهد را در `docs/qa/` نگه دارید.

## مسیر شروع مجدد

[AI_HANDOVER](../handover/AI_HANDOVER.md) → [RESUME_INSTRUCTIONS](../handover/RESUME_INSTRUCTIONS.md)
→ [NEXT_ACTIONS](../handover/NEXT_ACTIONS.md).
