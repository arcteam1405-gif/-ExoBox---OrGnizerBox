# مستندات دائمی EXOBOX (سینماتک مک)

این پوشه مرجع دائمی و مبتنی بر شواهد پروژه EXOBOX است. هدف آن است که یک توسعه‌دهنده یا عامل هوش مصنوعی
بتواند بدون دسترسی به گفت‌وگوهای قبلی، پروژه را بفهمد، آزمایش کند و کار را ادامه دهد.

- تاریخ گردآوری اولیه: ۲۰۲۶-۱۲-۲۰؛ بازبینی نقشه: ۲۰۲۶-۱۲-۲۸ (نسخهٔ 1.2.1)
- مخزن Git: `https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox`؛ شاخهٔ مرجع فعلی: `integration` (`91825b3`)
- شاخهٔ انتشار: `feature/storage-completion` (هر push روی آن prerelease منتشر می‌کند)
- وضعیت فعلی: app DB schema 6، catalog scraper schema 5. بعضی اسناد این پوشه به نسخه‌های قبلی (مثلاً 1.1.7 یا schema 5) اشاره دارند؛ برای وضعیت فعلی به `AI/HANDOFF/` و `roadmap/` مراجعه کنید.
- خط پایه شواهد: کد فعلی، گزارش‌های `docs/qa/EXOBOX_PHASE_01_REPORT.md` تا `EXOBOX_PHASE_03_REPORT.md`،
  دیتابیس‌های فقط‌خواندنی، تست‌های اجراشده و خروجی‌های ترمینال.

## نقطه شروع فعلی (2026-12-28)

- قوانین عامل و جدول «کجا برای چه کاری»: [AGENTS.md](../AGENTS.md)
- پروتکل چندعاملی و handoff: [SKILL.md](../SKILL.md)
- جدول مسیر کارها: [ROADMAP.md](../ROADMAP.md)
- شروع سریع 1.2.1: [AI/START_HERE.md](../AI/START_HERE.md)
- handoffهای Organizer: [AI/HANDOFF/ORGANIZER.md](../AI/HANDOFF/ORGANIZER.md)، [AI/HANDOFF/OFFLINE_ENRICHMENT.md](../AI/HANDOFF/OFFLINE_ENRICHMENT.md) و [AI/HANDOFF/CATALOG_RECOVERY.md](../AI/HANDOFF/CATALOG_RECOVERY.md)
- نقشهٔ مالکیت داده‌ها: [AI/DATA_MAP.md](../AI/DATA_MAP.md)
- فهرست کل مستندات و بایگانی: [MASTER_INDEX.md](../MASTER_INDEX.md)
- بایگانی گزارش‌های قدیمی: [docs/archive/README.md](archive/README.md)
- باگ‌ها و کارهای باز: GitHub Issues مخزن

## برچسب‌های شواهد

در همه مستندات از این برچسب‌ها استفاده می‌شود:

| برچسب | معنی |
|---|---|
| `VERIFIED` | با کد فعلی و تست/اجرای واقعی در همین پروژه تأیید شده است. |
| `PARTIALLY VERIFIED` | بخشی تأیید شده و بخشی (مثلاً Rust یا تست زنده) تأیید نشده است. |
| `REPORTED` | در گزارش یا مستند قبلی آمده و شاهد مستقیم اجرای مجدد در این گردآوری ثبت نشده است. |
| `INFERRED` | از کد یا شواهد غیرمستقیم نتیجه‌گیری شده است. |
| `NOT VERIFIED` | ادعا یا امکان آن بررسی نشده است. |
| `UNKNOWN` | شاهد کافی برای تعیین وضعیت وجود ندارد. |
| `FAILED` | اجرا/آزمون واقعی شکست خورده است. |
| `BLOCKED` | به دلیل محیط یا وابستگی بیرونی قابل اجرا نیست. |

## نقشه مستندات

- [فهرست مادر همه فایل‌های Markdown](../MASTER_INDEX.md) — محل همه فایل‌های `.md`، وضعیت جدید/قدیمی و بستهٔ ارسال به هوش مصنوعی
- [بایگانی گزارش‌های قدیمی](archive/README.md) — گزارش‌ها و handoffهای منتقل‌شده از ریشه

### پروژه
- [نمای کلی پروژه](project/PROJECT_OVERVIEW.md)
- [تاریخچه پروژه](project/PROJECT_HISTORY.md)
- [نیازمندی‌های پروژه](project/PROJECT_REQUIREMENTS.md)
- [وضعیت فعلی پروژه](project/PROJECT_CURRENT_STATE.md)
- [نقشه راه](project/PROJECT_ROADMAP.md)

### معماری
- [معماری سیستم](architecture/SYSTEM_ARCHITECTURE.md)
- [ساختار پروژه](architecture/PROJECT_STRUCTURE.md)
- [مرجع ماژول‌ها](architecture/MODULE_REFERENCE.md)
- [جریان داده](architecture/DATA_FLOW.md)
- [وابستگی‌ها](architecture/DEPENDENCIES.md)
- [تصمیم‌های معماری](architecture/ARCHITECTURE_DECISIONS.md)

### پایگاه‌داده
- [فرهنگ پایگاه محلی دسکتاپ](database/DESKTOP_SCHEMA.md)
- [نمای کلی پایگاه‌داده](database/DATABASE_OVERVIEW.md)
- [فرهنگ کامل اسکیما](database/DATABASE_SCHEMA.md)
- [روابط پایگاه‌داده](database/DATABASE_RELATIONSHIPS.md)
- [مهاجرت‌ها](database/DATABASE_MIGRATIONS.md)
- [آمار پایگاه‌داده](database/DATABASE_STATISTICS.md)
- [یکپارچگی پایگاه‌داده](database/DATABASE_INTEGRITY.md)
- [پشتیبان‌گیری و بازیابی](database/DATABASE_BACKUP_AND_RESTORE.md)

### اسکرپرها
- [معماری اسکرپر](scrapers/SCRAPER_ARCHITECTURE.md)
- [EXOBOX Universal Scraper Studio](extension/EXOBOX_UNIVERSAL_SCRAPER_STUDIO.md) — سند فنی افزونهٔ یکپارچهٔ انتخابگر/ترمیم/نسخه‌گذاری تنظیمات اسکرپر
- [بازبینی کلی افزونهٔ اسکرپر](qa/UNIVERSAL_SCRAPER_STUDIO_REVIEW.md) — یافته‌های بازبینی، اصلاحات و آزمون‌ها
- [HexDL](scrapers/HEXDL.md)
- [Film2Media](scrapers/FILM2MEDIA.md)
- [ZardFilm](scrapers/ZARDFILM.md)
- [راهنمای افزودن منبع](scrapers/SOURCE_INTEGRATION_GUIDE.md)

### متادیتا
- [خط لوله متادیتا](metadata/METADATA_PIPELINE.md)
- [استخراج IMDb](metadata/IMDB_EXTRACTION.md)
- [رده‌بندی سنی](metadata/AGE_RATINGS.md)
- [هشدارهای محتوا](metadata/CONTENT_WARNINGS.md)
- [تشخیص مستند](metadata/DOCUMENTARY_CLASSIFICATION.md)

### رسانه
- [خط لوله رسانه](media/MEDIA_PIPELINE.md)
- [پوستر و بنر](media/POSTERS_AND_BANNERS.md)
- [پردازش تریلر](media/TRAILER_PROCESSING.md)
- [اعتبارسنجی رسانه](media/MEDIA_VALIDATION.md)
- [مدیریت دانلود](media/DOWNLOAD_MANAGEMENT.md)
- [مدیریت ذخیره‌سازی](media/STORAGE_MANAGEMENT.md)

### توسعه
- [راه‌اندازی توسعه](development/DEVELOPMENT_SETUP.md)
- [محیط ویندوز](development/WINDOWS_ENVIRONMENT.md)
- [پیکربندی](development/CONFIGURATION.md)
- [عیب‌یابی](development/TROUBLESHOOTING.md)
- [خط لولهٔ انتشار](development/RELEASE_PIPELINE.md)

### کنترل کیفیت (QA)
- [بازبینی نامزدهای ادغام](qa/DUPLICATE_REVIEW.md)
- [گزارش تجمیعی مهندسی و دریافت نسخهٔ ویندوز](qa/EXOBOX_FINAL_ENGINEERING_REPORT.md)
- [راهنمای تست](qa/TESTING_GUIDE.md)
- [نتایج تست‌ها](qa/TEST_RESULTS.md)
- [ثبت باگ‌ها](qa/BUG_REGISTER.md)
- [تست‌های رگرسیون](qa/REGRESSION_TESTS.md)
- [مسائل شناخته‌شده](qa/KNOWN_ISSUES.md)
- [وضعیت فعلی EXOBOX](qa/EXOBOX_CURRENT_STATE.md)
- [صف وظایف خودکار](qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md)
- [ممیزی کامل‌بودن کاتالوگ](qa/CATALOG_COMPLETENESS_AUDIT.md)
- [ریشه‌یابی تریلر و بازیابی](qa/TRAILER_ROOT_CAUSE_REPORT.md)
- [آزمون‌های بازیابی و پیش‌نیاز استقرار](qa/CATALOG_RECOVERY_TEST_RESULTS.md)
- [گزارش پیشین تعمیر تریلر و متادیتا](qa/TRAILER_AND_METADATA_REPAIR.md)
- [نشست دیباگ زنده ۲۰۲۶-۱۲-۲۰](qa/EXOBOX_LIVE_BUGFIX_20261220.md)
- [گزارش ممیزی مستندات](qa/DOCUMENTATION_AUDIT.md)
- [گزارش فاز ۴](qa/EXOBOX_PHASE_04_REPORT.md)
- گزارش‌های تاریخی: [فاز ۱](qa/EXOBOX_PHASE_01_REPORT.md)، [فاز ۲](qa/EXOBOX_PHASE_02_REPORT.md)،
  [فاز ۳](qa/EXOBOX_PHASE_03_REPORT.md)
- شواهد تکمیلی: [خط پایه تست‌ها](qa/BASELINE_TEST_RESULTS.md)، [بازیابی رایانه اصلی](qa/PRIMARY_COMPUTER_RECOVERY.md)،
  [ماتریس متادیتا](qa/METADATA_FIELD_MATRIX.md)

### تاریخچه
- [تغییرات](history/CHANGELOG.md)
- [تاریخچه فایل‌ها](history/FILE_CHANGE_HISTORY.md)
- [تصمیم‌های مهندسی](history/ENGINEERING_DECISIONS.md)
- تاریخچه نشست‌ها (فقط محلی؛ در Git نیست و با `.gitignore` حذف می‌شود)

### تحویل
- [تحویل به عامل هوش مصنوعی](handover/AI_HANDOVER.md) — **از این فایل شروع کنید**
- [تحویل به توسعه‌دهنده](handover/DEVELOPER_HANDOVER.md)
- [اقدام‌های بعدی](handover/NEXT_ACTIONS.md)
- [دستورالعمل ادامه کار](handover/RESUME_INSTRUCTIONS.md)

## دستورهای مبنا

فهرست کسری متن اولیه برای [فاز ۱](instructions/PHASE_01.md)، [فاز ۲](instructions/PHASE_02.md)،
[فاز ۳](instructions/PHASE_03.md) و [متن کامل فاز ۴](instructions/PHASE_04.md).

## قواعد دائمی مستندسازی

هر تغییر مهندسی آینده باید در همان کار این موارد را به‌روز کند:
`qa/BUG_REGISTER.md`، `history/CHANGELOG.md`، مستندات فنی مرتبط، `qa/TEST_RESULTS.md`،
`qa/EXOBOX_CURRENT_STATE.md`، `qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md` و `handover/NEXT_ACTIONS.md`.
اعتبارسنجی مستندات با `python scripts/validate_docs.py` انجام می‌شود؛ جزئیات در
[راهنمای تست](qa/TESTING_GUIDE.md) و [ممیزی مستندات](qa/DOCUMENTATION_AUDIT.md) است.
