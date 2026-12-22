# فهرست مادر همه فایل‌های Markdown پروژه EXOBOX / DOWNBOX

این فایل تنها مرجع مکان همه فایل‌های `.md` پروژه است. اگر می‌خواهید پروژه را به یک هوش مصنوعی بدهید، همین فایل را همراه بستهٔ پیشنهادی بخش «بسته ارسال برای هوش مصنوعی» بفرستید.

- تاریخ ساخت این فهرست: 2026-12-21
- ریشه پروژه: `G:\ExoBox\exobox apps 2\orgnizerbox`
- کاتالوگ تولید: `D:\DOWNBOX\data\catalog.sqlite3` (این فهرست فقط مستندات است؛ به دیتابیس دست نمی‌زند)
- تعداد کل فایل‌های `.md` پروژه: **93** (شامل این فهرست، سه گزارش بازیابی ۲۰۲۶-۱۲-۲۱، سند افزونهٔ یکپارچهٔ اسکرپر و گزارش بازبینی آن)
- هیچ فایلی جابه‌جا یا حذف نشده است؛ همه لینک‌های نسبی قبلی معتبر می‌مانند.

## برچسب وضعیت

| برچسب | معنی |
|---|---|
| `NEW` | جدید یا فعال. آخرین وضعیت تأییدشده پروژه (2026-12-20 شب و 2026-12-21). مرجع فعلی است. |
| `CURRENT` | مرجع فنی فعال. در PHASE 4 (2026-12-20) ساخته یا به‌روز شده و هنوز جایگزین ندارد. |
| `OLD` | قدیمی. نسخهٔ قبلی است و نسخهٔ جدیدتر در `docs/` جای آن را گرفته است. فقط برای تاریخچه نگه داشته شده. |
| `ARCHIVE` | بایگانی. گزارش یا چک‌لیست قدیمی یک رایانه/نشست دیگر. برای کار جدید استفاده نشود. |
| `SNAPSHOT` | خروجی تجمیعی خودکار در یک لحظه. با فایل‌های بعد از خودش هم‌خوان نیست. |

## خلاصه: فایل‌های جدید در مقابل قدیمی

### فایل‌های جدید / مرجع فعلی (اول این‌ها را بخوانید)

1. `docs/README.md` — نقشه اصلی مستندات پایدار
2. `docs/handover/AI_HANDOVER.md` — نقطه شروع برای هوش مصنوعی
3. `docs/handover/RESUME_INSTRUCTIONS.md` — دستور ادامه کار
4. `docs/handover/NEXT_ACTIONS.md` — کارهای بعدی
5. `docs/project/PROJECT_CURRENT_STATE.md` — وضعیت فعلی
6. `docs/qa/EXOBOX_CURRENT_STATE.md` — وضعیت فعلی از دید QA
7. `docs/qa/EXOBOX_FINAL_ENGINEERING_REPORT.md` — گزارش نهایی نسخه 1.1.7
8. `docs/qa/CATALOG_COMPLETENESS_AUDIT.md`، `docs/qa/TRAILER_ROOT_CAUSE_REPORT.md` و `docs/qa/CATALOG_RECOVERY_TEST_RESULTS.md` — ممیزی و آزمون فعلی بازیابی
9. `docs/qa/EXOBOX_LIVE_BUGFIX_20261220.md` — دیباگ زنده 2026-12-20
10. `docs/qa/BUG_REGISTER.md` — دفتر باگ‌ها (به‌روزترین: 2026-12-21 ساعت 21:14)
11. `docs/history/CHANGELOG.md` — تغییرات مهندسی (به‌روز: 2026-12-20 21:17)
12. `docs/qa/TEST_RESULTS.md` و `docs/qa/REGRESSION_TESTS.md` — نتایج تست
13. `docs/qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md` — صف وظایف
14. `docs/qa/KNOWN_ISSUES.md` — مسائل شناخته‌شده
15. بقیه `docs/architecture`, `docs/database`, `docs/scrapers`, `docs/metadata`, `docs/media`, `docs/development`, `docs/instructions`, `docs/project`, `docs/history`

### فایل‌های قدیمی / جایگزین‌شده (برای تاریخچه)

| فایل قدیمی | جایگزین جدید | دلیل |
|---|---|---|
| `ARCHITECTURE.md` | `docs/architecture/SYSTEM_ARCHITECTURE.md` و `ARCHITECTURE_DECISIONS.md` | طراحی اولیه 2026-12-15 |
| `DESKTOP.md` | `docs/database/DESKTOP_SCHEMA.md` و مستندات معماری | مستند پیاده‌سازی 2026-12-17 |
| `TAURI_RUST_BACKEND.md` | `docs/architecture/SYSTEM_ARCHITECTURE.md` و `DESKTOP.md` | طراحی اولیه بک‌اند |
| `CHANGELOG.md` (ریشه) | `docs/history/CHANGELOG.md` | تاریخچه قدیمی؛ نسخه ریشه فقط برای فازهای ۱ تا ۱۶ |
| `scraper/README.md` | `catalog_scraper/README.md` | خود فایل می‌گوید اسکرپر قدیمی است |
| `catalog/INTEGRATION.md` | `docs/database/DATABASE_OVERVIEW.md` | یادداشت اتصال 2026-12-14 |
| `docs/ALL_DOCUMENTATION.md` | خود فایل‌های `docs/` و همین فهرست | خروجی تجمیعی 2026-12-20 12:33؛ ۵۰+ فایل بعداً تغییر کرده‌اند |
| گزارش‌های `*_LAPTOP_ARCHIVE.md` و `EXOBOX_PHASE_01_CHECKLIST.md` | گزارش‌های اصلی `EXOBOX_PHASE_01_REPORT.md` تا `PHASE_04_REPORT.md` | بایگانی رایانه لپ‌تاپ |
| `catalog_scraper/SELECTORS.md` | `docs/scrapers/*.md` | عکس لحظه‌ای کشف سلکتور 2026-12-14 (هنوز به‌عنوان مرجع سلکتور معتبر است) |

> فایل‌های ریشه (`README.md`, `catalog_scraper/SCRAPER_PLUGIN_GUIDE.md`, `SCRAPER_PLUGIN_LOCK.md`, `catalog_scraper/README.md`, `extension/README.md`) هنوز مرجع فعال‌اند ولی قدیمی‌تر از `docs/` هستند. برای کارهای جدید ابتدا `docs/` را بخوانید و برای جزئیات افزونه به این فایل‌ها رجوع کنید.

---

## ۱. ریشه پروژه (۶ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 1 | `README.md` | 2026-12-15 19:42 | 8,803 B | OLD | معرفی کلی پروژه (دسکتاپ Tauri + Rust + React و موتور کاتالوگ) |
| 2 | `ARCHITECTURE.md` | 2026-12-15 18:57 | 20,684 B | OLD | معماری کامل از صفر تا 2026-12-15 |
| 3 | `CHANGELOG.md` | 2026-12-17 18:21 | 29,941 B | OLD | تاریخچه تغییرات تا 2026-12-15/17 |
| 4 | `DESKTOP.md` | 2026-12-17 18:21 | 52,313 B | OLD | مستندات پیاده‌سازی دسکتاپ Tauri v2 + Rust |
| 5 | `TAURI_RUST_BACKEND.md` | 2026-12-15 13:15 | 17,601 B | OLD | طراحی اولیه بک‌اند Tauri v2 |
| 6 | `MASTER_INDEX.md` | 2026-12-21 | — | NEW | **همین فایل**؛ فهرست مادر همه Markdownها |

## ۲. کاتالوگ، اسکرپر و افزونه (۵ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 7 | `catalog/INTEGRATION.md` | 2026-12-14 14:14 | 6,144 B | OLD | اتصال کاتالوگ به دسکتاپ؛ اسکیمای ۱، مسیرهای نسبی |
| 8 | `catalog_scraper/README.md` | 2026-12-17 18:01 | 18,506 B | CURRENT | ابزار کاتالوگ آفلاین برای Film2Media و ZardFilm |
| 9 | `catalog_scraper/SCRAPER_PLUGIN_GUIDE.md` | 2026-12-17 18:01 | 35,284 B | CURRENT | راهنمای کامل موتور اسکرپر و افزونه‌ها |
| 10 | `catalog_scraper/SCRAPER_PLUGIN_LOCK.md` | 2026-12-16 19:06 | 3,780 B | CURRENT | قرارداد پایدار موتور و افزونه |
| 11 | `catalog_scraper/SELECTORS.md` | 2026-12-14 13:50 | 7,055 B | OLD | سلکتورهای واقعی کشف‌شده 2026-12-14 |
| 12 | `extension/README.md` | 2026-12-08 21:29 | 3,076 B | CURRENT | افزونه Chrome/Edge برای استخراج اطلاعات سایت |
| 13 | `scraper/README.md` | 2026-12-15 13:12 | 12,214 B | OLD | اسکرپر قدیمی دستی Film2Media؛ دیگر موتور اصلی نیست |

## ۳. مستندات پایدار `docs/` — نمای کلی (۲ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 14 | `docs/README.md` | 2026-12-20 17:27 | 7,144 B | NEW | نقشه مستندات و برچسب‌های شواهد |
| 15 | `docs/ALL_DOCUMENTATION.md` | 2026-12-20 12:33 | 529,894 B | SNAPSHOT | همه مستندات در یک فایل؛ **قدیمی‌تر از تغییرات 17:xx و 21:xx و 12-21** |

## ۴. معماری (۶ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 16 | `docs/architecture/ARCHITECTURE_DECISIONS.md` | 2026-12-20 17:27 | 12,506 B | CURRENT | تصمیم‌های معماری با زمینه و پیامد |
| 17 | `docs/architecture/DATA_FLOW.md` | 2026-12-20 17:10 | 8,060 B | CURRENT | جریان داده با نمودار Mermaid |
| 18 | `docs/architecture/DEPENDENCIES.md` | 2026-12-20 17:20 | 4,618 B | CURRENT | وابستگی‌های پایتون/دسکتاپ |
| 19 | `docs/architecture/MODULE_REFERENCE.md` | 2026-12-20 17:19 | 19,228 B | CURRENT | مرجع ماژول‌ها و توابع مهم |
| 20 | `docs/architecture/PROJECT_STRUCTURE.md` | 2026-12-20 11:59 | 5,783 B | CURRENT | درخت واقعی پروژه |
| 21 | `docs/architecture/SYSTEM_ARCHITECTURE.md` | 2026-12-20 17:20 | 6,657 B | CURRENT | معماری پیاده‌شده در مقابل برنامه‌ریزی‌شده |

## ۵. پایگاه‌داده (۸ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 22 | `docs/database/DATABASE_BACKUP_AND_RESTORE.md` | 2026-12-20 12:58 | 5,240 B | CURRENT | پشتیبان‌گیری و بازیابی با SQLite Backup API |
| 23 | `docs/database/DATABASE_INTEGRITY.md` | 2026-12-20 12:58 | 5,591 B | CURRENT | بررسی یکپارچگی و کلید خارجی |
| 24 | `docs/database/DATABASE_MIGRATIONS.md` | 2026-12-20 17:19 | 7,300 B | CURRENT | مهاجرت‌های اسکیما |
| 25 | `docs/database/DATABASE_OVERVIEW.md` | 2026-12-20 17:27 | 5,021 B | CURRENT | نمای کلی پایگاه کاتالوگ |
| 26 | `docs/database/DATABASE_RELATIONSHIPS.md` | 2026-12-20 12:03 | 5,747 B | CURRENT | روابط جدول‌ها |
| 27 | `docs/database/DATABASE_SCHEMA.md` | 2026-12-20 12:17 | 23,472 B | CURRENT | فرهنگ کامل اسکیما (نسخه ۵) |
| 28 | `docs/database/DATABASE_STATISTICS.md` | 2026-12-20 12:58 | 6,294 B | CURRENT | آمار و شمارش‌ها |
| 29 | `docs/database/DESKTOP_SCHEMA.md` | 2026-12-20 17:11 | 10,858 B | CURRENT | فرهنگ پایگاه محلی دسکتاپ `cinematec.db` |

## ۶. اسکرپرها (۵ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 30 | `docs/scrapers/SCRAPER_ARCHITECTURE.md` | 2026-12-20 17:07 | 5,728 B | CURRENT | معماری موتور اسکرپر |
| 31 | `docs/scrapers/FILM2MEDIA.md` | 2026-12-20 17:20 | 4,683 B | CURRENT | منبع Film2Media (f2m) |
| 32 | `docs/scrapers/HEXDL.md` | 2026-12-20 12:06 | 3,918 B | CURRENT | منبع HexDL (افزونه دستی) |
| 33 | `docs/scrapers/ZARDFILM.md` | 2026-12-20 12:06 | 3,862 B | CURRENT | منبع ZardFilm (zard) |
| 34 | `docs/scrapers/SOURCE_INTEGRATION_GUIDE.md` | 2026-12-20 12:06 | 4,566 B | CURRENT | راهنمای افزودن منبع جدید |
| — | `docs/extension/EXOBOX_UNIVERSAL_SCRAPER_STUDIO.md` | 2026-12-21 | جدید | **NEW** | معماری، قالب و تست‌های افزونهٔ یکپارچهٔ EXOBOX Universal Scraper Studio |

## ۷. متادیتا (۵ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 35 | `docs/metadata/METADATA_PIPELINE.md` | 2026-12-20 17:07 | 4,006 B | CURRENT | خط لوله متادیتا |
| 36 | `docs/metadata/IMDB_EXTRACTION.md` | 2026-12-20 12:06 | 3,247 B | CURRENT | قواعد استخراج و اعتبار IMDb |
| 37 | `docs/metadata/DOCUMENTARY_CLASSIFICATION.md` | 2026-12-20 12:06 | 3,447 B | CURRENT | تشخیص مستند |
| 38 | `docs/metadata/AGE_RATINGS.md` | 2026-12-20 17:27 | 4,226 B | CURRENT | رده‌بندی سنی |
| 39 | `docs/metadata/CONTENT_WARNINGS.md` | 2026-12-20 17:27 | 3,576 B | CURRENT | هشدارهای محتوا |

## ۸. رسانه (۶ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 40 | `docs/media/MEDIA_PIPELINE.md` | 2026-12-20 12:08 | 5,116 B | CURRENT | خط لوله رسانه |
| 41 | `docs/media/TRAILER_PROCESSING.md` | 2026-12-20 12:08 | 4,098 B | CURRENT | پردازش تریلر (مستند؛ تغییرات 12-21 در گزارش تعمیر آمده) |
| 42 | `docs/media/MEDIA_VALIDATION.md` | 2026-12-20 12:08 | 4,482 B | CURRENT | اعتبارسنجی فایل رسانه |
| 43 | `docs/media/POSTERS_AND_BANNERS.md` | 2026-12-20 17:27 | 3,793 B | CURRENT | پوستر، بنر و عکس افراد |
| 44 | `docs/media/DOWNLOAD_MANAGEMENT.md` | 2026-12-20 12:08 | 3,911 B | CURRENT | مدیریت دانلود و حالت‌های دسترسی |
| 45 | `docs/media/STORAGE_MANAGEMENT.md` | 2026-12-20 17:27 | 5,603 B | CURRENT | مدیریت ذخیره‌سازی |

## ۹. توسعه (۴ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 46 | `docs/development/DEVELOPMENT_SETUP.md` | 2026-12-20 12:11 | 3,949 B | CURRENT | راه‌اندازی محیط توسعه |
| 47 | `docs/development/WINDOWS_ENVIRONMENT.md` | 2026-12-20 17:20 | 5,672 B | CURRENT | محیط ویندوز و مسیر دارای فاصله |
| 48 | `docs/development/CONFIGURATION.md` | 2026-12-20 17:20 | 6,272 B | CURRENT | پیکربندی `Settings` و `sites.yaml` |
| 49 | `docs/development/TROUBLESHOOTING.md` | 2026-12-20 17:27 | 6,325 B | CURRENT | عیب‌یابی |

## ۱۰. پروژه (۵ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 50 | `docs/project/PROJECT_OVERVIEW.md` | 2026-12-20 17:20 | 4,849 B | CURRENT | نمای کلی پروژه |
| 51 | `docs/project/PROJECT_CURRENT_STATE.md` | 2026-12-20 17:26 | 3,917 B | CURRENT | وضعیت فعلی تا 2026-12-20 |
| 52 | `docs/project/PROJECT_HISTORY.md` | 2026-12-20 11:59 | 6,984 B | CURRENT | تاریخچه پروژه |
| 53 | `docs/project/PROJECT_REQUIREMENTS.md` | 2026-12-20 17:27 | 8,024 B | CURRENT | نیازمندی‌ها |
| 54 | `docs/project/PROJECT_ROADMAP.md` | 2026-12-20 17:27 | 4,607 B | CURRENT | نقشه راه |

## ۱۱. تاریخچه (۴ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 55 | `docs/history/CHANGELOG.md` | 2026-12-20 21:17 | 14,036 B | NEW | تغییرات مهندسی فازها و اصلاحات |
| 56 | `docs/history/ENGINEERING_DECISIONS.md` | 2026-12-20 12:11 | 7,322 B | CURRENT | تصمیم‌های مهندسی |
| 57 | `docs/history/FILE_CHANGE_HISTORY.md` | 2026-12-20 17:29 | 7,703 B | CURRENT | تاریخچه تغییر فایل‌ها |
| 58 | `docs/history/SESSION_HISTORY.md` | 2026-12-20 17:26 | 5,952 B | CURRENT | تاریخچه نشست‌ها |

## ۱۲. دستورالعمل فازها (۴ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 59 | `docs/instructions/PHASE_01.md` | 2026-12-20 17:10 | 737 B | ARCHIVE | کسری از متن فاز ۱ |
| 60 | `docs/instructions/PHASE_02.md` | 2026-12-20 17:10 | 721 B | ARCHIVE | کسری از متن فاز ۲ |
| 61 | `docs/instructions/PHASE_03.md` | 2026-12-20 17:10 | 738 B | ARCHIVE | کسری از متن فاز ۳ |
| 62 | `docs/instructions/PHASE_04.md` | 2026-12-20 17:08 | 9,986 B | CURRENT | متن کامل فاز ۴ |

## ۱۳. تحویل (۴ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 63 | `docs/handover/AI_HANDOVER.md` | 2026-12-20 17:29 | 12,426 B | NEW | **از این فایل برای هوش مصنوعی شروع کنید** |
| 64 | `docs/handover/DEVELOPER_HANDOVER.md` | 2026-12-20 17:20 | 6,053 B | CURRENT | تحویل به توسعه‌دهنده |
| 65 | `docs/handover/NEXT_ACTIONS.md` | 2026-12-20 17:26 | 4,092 B | CURRENT | اقدام‌های بعدی |
| 66 | `docs/handover/RESUME_INSTRUCTIONS.md` | 2026-12-20 17:26 | 5,482 B | CURRENT | دستورالعمل ادامه کار |

## ۱۴. کنترل کیفیت (QA) (۲۶ فایل)

| # | مسیر | تاریخ | حجم | وضعیت | توضیح |
|---|---|---|---:|---|---|
| 67 | `docs/qa/TRAILER_AND_METADATA_REPAIR.md` | 2026-12-21 02:10 | 10,709 B | CURRENT | گزارش پیشین تعمیر تریلر و متادیتا |
| 68 | `docs/qa/EXOBOX_LIVE_BUGFIX_20261220.md` | 2026-12-20 21:23 | 6,902 B | NEW | دیباگ زنده روی رایانه دوم؛ باگ‌های 0030 تا 0036 |
| 69 | `docs/qa/BUG_REGISTER.md` | 2026-12-20 21:14 | 81,960 B | NEW | دفتر کامل باگ‌ها |
| 70 | `docs/qa/EXOBOX_CURRENT_STATE.md` | 2026-12-20 21:17 | 4,712 B | NEW | وضعیت فعلی از دید QA |
| 71 | `docs/qa/EXOBOX_FINAL_ENGINEERING_REPORT.md` | 2026-12-20 21:17 | 8,775 B | NEW | گزارش تجمیعی نسخه 1.1.7 |
| 72 | `docs/qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md` | 2026-12-20 21:17 | 9,463 B | NEW | صف وظایف خودکار |
| 73 | `docs/qa/TEST_RESULTS.md` | 2026-12-20 21:17 | 11,786 B | NEW | نتایج تست‌ها و خط پایه‌ها |
| 74 | `docs/qa/REGRESSION_TESTS.md` | 2026-12-20 17:27 | 9,092 B | CURRENT | تست‌های رگرسیون و نگاشت به باگ |
| 75 | `docs/qa/KNOWN_ISSUES.md` | 2026-12-20 17:19 | 6,297 B | CURRENT | مسائل شناخته‌شده |
| 76 | `docs/qa/DUPLICATE_REVIEW.md` | 2026-12-20 17:19 | 2,220 B | CURRENT | بررسی نامزدهای ادغام/تکراری |
| 77 | `docs/qa/TESTING_GUIDE.md` | 2026-12-20 17:20 | 5,952 B | CURRENT | راهنمای اجرای تست |
| 78 | `docs/qa/DOCUMENTATION_AUDIT.md` | 2026-12-20 17:29 | 3,996 B | CURRENT | ممیزی مستندات |
| 79 | `docs/qa/EXOBOX_PHASE_04_REPORT.md` | 2026-12-20 17:28 | 2,892 B | CURRENT | گزارش فاز ۴ (مستندسازی و تحویل) |
| 80 | `docs/qa/EXOBOX_PHASE_03_REPORT.md` | 2026-12-20 11:49 | 31,942 B | CURRENT | گزارش فاز ۳ (هویت، تکراری، جست‌وجو) |
| 81 | `docs/qa/EXOBOX_PHASE_02_REPORT.md` | 2026-12-20 10:47 | 25,920 B | CURRENT | گزارش فاز ۲ (رده، متادیتا، رسانه) |
| 82 | `docs/qa/EXOBOX_PHASE_01_REPORT.md` | 2026-12-20 10:22 | 19,693 B | CURRENT | گزارش فاز ۱ (بازیابی، سلامت، اسکرپر) |
| 83 | `docs/qa/METADATA_FIELD_MATRIX.md` | 2026-12-20 10:37 | 15,906 B | CURRENT | ماتریس کیفیت متادیتا و قواعد ادغام |
| 84 | `docs/qa/PRIMARY_COMPUTER_RECOVERY.md` | 2026-12-20 10:21 | 6,814 B | CURRENT | بازیابی روی رایانه اصلی |
| 85 | `docs/qa/BASELINE_TEST_RESULTS.md` | 2026-12-20 10:21 | 4,590 B | CURRENT | نتیجه خط پایه تست‌ها |
| 86 | `docs/qa/EXOBOX_PHASE_01_CHECKLIST.md` | 2026-12-19 21:34 | 2,244 B | ARCHIVE | چک‌لیست قدیمی فاز ۱ (لپ‌تاپ) |
| 87 | `docs/qa/EXOBOX_PHASE_01_REPORT_LAPTOP_ARCHIVE.md` | 2026-12-19 21:34 | 20,302 B | ARCHIVE | بایگانی گزارش فاز ۱ لپ‌تاپ |
| 88 | `docs/qa/EXOBOX_PHASE_02_REPORT_LAPTOP_ARCHIVE.md` | 2026-12-20 10:40 | 12,920 B | ARCHIVE | بایگانی گزارش فاز ۲ لپ‌تاپ |
| 89 | `docs/qa/CATALOG_COMPLETENESS_AUDIT.md` | 2026-12-21 | — | NEW | شمارش فیلدهای ناقص و تطبیق شمارنده‌ها |
| 90 | `docs/qa/TRAILER_ROOT_CAUSE_REPORT.md` | 2026-12-21 | — | NEW | ریشهٔ شکست تریلر و شواهد عمومی |
| 91 | `docs/qa/CATALOG_RECOVERY_TEST_RESULTS.md` | 2026-12-21 | — | NEW | خط پایه، آزمون‌ها و پیش‌نیاز استقرار |
| 92 | `docs/qa/UNIVERSAL_SCRAPER_STUDIO_REVIEW.md` | 2026-12-21 | — | NEW | بازبینی کلی افزونهٔ اسکرپر، ۸ اصلاح و نتایج آزمون‌ها |

## ۱۵. فایل‌های خارج از مستندات پروژه (نباید فرستاده شوند)

| مسیر | تاریخ | توضیح |
|---|---|---|
| `.aistudio/artifacts/brain/827db25e-cca5-46c7-bbfc-e565a9dfbd67/implementation_plan.md` | 2026-12-06 | خروجی ابزار قدیمی؛ مربوط به مستندات پروژه نیست |
| `.pytest_cache/README.md` | 2026-12-14 | فایل خودکار pytest؛ بی‌ارزش |

---

## بسته ارسال برای هوش مصنوعی

اگر می‌خواهید همه چیز را یک‌جا بفرستید، این ترتیب را رعایت کنید:

**بسته حداقلی (بهتر و کوتاه‌تر):**
1. `MASTER_INDEX.md` (همین فایل)
2. `docs/README.md`
3. `docs/handover/AI_HANDOVER.md`
4. `docs/handover/RESUME_INSTRUCTIONS.md`
5. `docs/project/PROJECT_CURRENT_STATE.md`
6. `docs/qa/EXOBOX_CURRENT_STATE.md`
7. گزارش‌های [ممیزی](docs/qa/CATALOG_COMPLETENESS_AUDIT.md)، [ریشه‌یابی](docs/qa/TRAILER_ROOT_CAUSE_REPORT.md)، [آزمون‌ها](docs/qa/CATALOG_RECOVERY_TEST_RESULTS.md)، [JSON](docs/qa/CATALOG_RECOVERY_DRY_RUN.json) و [CSV هویت](docs/qa/CATALOG_IDENTITY_CONFLICTS.csv)
8. `docs/qa/KNOWN_ISSUES.md`
9. `docs/handover/NEXT_ACTIONS.md`

**بسته کامل:**
- همه فایل‌های با وضعیت `NEW` و `CURRENT` در `docs/` (۶۲ فایل)
- به‌علاوه فایل‌های فعال ریشه: `README.md`, `catalog_scraper/README.md`, `catalog_scraper/SCRAPER_PLUGIN_GUIDE.md`, `catalog_scraper/SCRAPER_PLUGIN_LOCK.md`
- فایل‌های `OLD` و `ARCHIVE` را لازم نیست بفرستید؛ فقط اگر تاریخچه خواسته شد.
- `docs/ALL_DOCUMENTATION.md` را به‌جای فایل‌های `docs/` نفرستید. این فایل در 2026-12-20 ساعت 12:33 ساخته شده و تغییرات 17:xx، 21:xx و گزارش 2026-12-21 را ندارد. برای تجمیع تازه، از خود فایل‌های `docs/` استفاده کنید.

## فایل‌هایی که به‌روزرسانی مستندات لازم دارند (یادداشت)

- `docs/README.md` در بخش QA، گزارش `TRAILER_AND_METADATA_REPAIR.md` و `EXOBOX_LIVE_BUGFIX_20261220.md` را نداشت؛ این دو به آن اضافه شد.
- `docs/ALL_DOCUMENTATION.md` یک عکس لحظه‌ای قدیمی است و بازسازی نشده است.
