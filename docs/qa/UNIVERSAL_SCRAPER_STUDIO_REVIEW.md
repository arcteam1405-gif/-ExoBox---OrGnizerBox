# بازبینی کلی و آزمون‌های EXOBOX Universal Scraper Studio

- تاریخ: 2026-12-21
- دامنه: افزونهٔ `extension/`، مسیرهای استودیو در `src-tauri/src/commands/extension_bridge.rs`، تغییرات پارسر در `catalog_scraper/plugins.py` و تست‌های مربوط
- سند فنی مرجع: [`docs/extension/EXOBOX_UNIVERSAL_SCRAPER_STUDIO.md`](../extension/EXOBOX_UNIVERSAL_SCRAPER_STUDIO.md)
- دیتابیس تولید (`D:\DOWNBOX\data\catalog.sqlite3`) و رسانه‌ها: **هیچ خواندن/نوشتنی انجام نشد** (آزمون‌ها فقط روی پوشه‌های موقت، jsdom و سرور HTTP محلی).

## ۱. خلاصهٔ اجرایی

پس از پیاده‌سازی اولیه، یک بازبینی کامل روی کد افزونه، پل Rust، پارسر پایتون و مستندات انجام شد. نُه نقص واقعی (R1 تا R8 و R11) پیدا و اصلاح شد و برای همه تست رگرسیون اضافه شد. مستندات فنی از یک خلاصه به یک مرجع کامل (معماری، قالب داده، API پل، پروتکل پیام‌ها، قواعد اعتبارسنجی/ترمیم، ماتریس تست و عیب‌یابی) گسترش یافت.

نتیجه: **VERIFIED** برای یکپارچگی پیکربندی با موتور Python و منطق پل/نسخه‌گذاری؛ **TESTED** برای منطق افزونه؛ **NOT TESTED** برای بارگذاری و تعامل واقعی در Chrome و صفحات زنده.

## ۲. یافته‌های بازبینی

| کد | یافته | شدت | برچسب | شاهد/اصلاح |
|---|---|---|---|---|
| R1 | popup و background می‌توانستند draft سایت قبلی (`activeKey`) را روی صفحهٔ سایت دیگر اعتبارسنجی کنند | بالا | FIXED AND TESTED | انتخاب draft بر اساس `siteKey` صفحهٔ فعلی؛ تست full flow در `background.test.js` نشان می‌دهد روی سایت دیگر `EXO_RUN` ارسال نمی‌شود. |
| R2 | کلید سایت در popup قابل ویرایش بود ولی در background بازنویسی می‌شد | متوسط | FIXED AND TESTED | `siteKey` فقط‌خواندنی؛ `STUDIO_SET_SITE` کلید را از patch نمی‌پذیرد؛ تست full flow. |
| R3 | ناسازگاری فیلد الزامی عنوان بین مرورگر (`title_fa`) و Rust/Shape (`title_fa` یا `title_en`) | متوسط | FIXED AND TESTED | نگاشت خودکار الزام به `title_en` هنگام نبود `title_fa`؛ تست `K2`. |
| R4 | `validateConfigShape` برای `year` و قاعده‌های خالی سخت‌گیری کمتری از پل Rust داشت | متوسط | FIXED AND TESTED | الزام سلکتور/XPath غیرخالی برای همهٔ قواعد و بررسی نوع آرایه؛ تست `K`. |
| R5 | نامزدهای پیشنهادی ترمیم `attr`/`regex`/`meta` را برنمی‌گرداندند و `fieldMeta` بعد از ترمیم قدیمی می‌ماند | متوسط | FIXED AND TESTED | افزودن این فیلدها به خروجی و ذخیره در `applyRepair`/`STUDIO_APPLY_REPAIR`؛ تست `F/G/H/I`. |
| R6 | کلیدهای رزرو `f2m`/`zard` در پل پذیرفته می‌شدند (خطای بارگذاری در Python) | متوسط | FIXED AND TESTED | رد در Rust؛ تست `studio_rejects_invalid_key_and_failed_validation`. |
| R7 | انتشار روی فایل دستی موجود با همان کلید (نسخهٔ ۰) آن را بدون بایگانی بازنویسی می‌کرد | متوسط | FIXED AND TESTED | بایگانی `v0000.json` و بازگردانی آن؛ تست `studio_approve_archives_manual_plugin_and_rollback_restores_it`. |
| R8 | containerهای `cast`/`article` می‌توانستند نامزد عنوان شوند | متوسط | FIXED AND TESTED | نویز `cast/casts`، سخت‌گیری semantic عنوان و رد container حاوی بلوک cast/related/nav؛ تست `G/I`. |
| R11 | مسیر `POST /studio/proposals` پل توسط افزونه صدا زده نمی‌شد؛ پیشنهاد ترمیم فقط در `chrome.storage.local` می‌ماند | متوسط | FIXED AND TESTED | ارسال کپی پیشنهاد به پل پس از recover/monitor (خطا مانع نیست)؛ تست full flow ارسال با توکن و دست‌نخورده ماندن فایل فعال را بررسی می‌کند. |
| R9 | بارگذاری و تعامل واقعی در Chrome | اطلاع | NOT TESTED | فقط manifest/JS در Node/VM بررسی شد. |
| R10 | ترمیم خودکار `downloads`/`listing` و تست چند fixture در UI | محدودیت | مستند | در محدودیت‌های سند فنی ثبت شد. |

جزئیات کامل هر مورد و اصلاح در بخش ۱۳ سند فنی آمده است.

## ۳. آزمون‌های اجراشده

| آزمون | دستور | نتیجه | برچسب |
|---|---|---|---|
| Node (studio + background) | `cd extension/tests && node --test studio.test.js background.test.js` | ۱۴ تست (۱۱ + ۳)، همه پاس | TESTED |
| Python (کامل) | `python -m pytest catalog_scraper/tests -q --basetemp .pytest_tmp` | ۲۷۱ پاس، صفر خطا/skip | TESTED |
| Python compile | `python -m compileall -q catalog_scraper scripts/plugins` | خروجی ۰ | TESTED |
| Rust (پل) | `cargo test --lib commands::extension_bridge` با toolchain `stable-x86_64-pc-windows-gnu` و MinGW | ۵ پاس (۲ تست موجود + ۳ تست جدید) | TESTED |
| اعتبارسنجی مستندات | `python scripts/validate_docs.py` | PASS | TESTED |
| بارگذاری افزونه در Chrome | — | اجرا نشد | NOT TESTED |
| اعتبارسنجی روی سایت‌های زنده | — | اجرا نشد | NOT TESTED |

## ۴. خلاصهٔ پوشش الزامات

| الزام | وضعیت | شاهد |
|---|---|---|
| یک افزونهٔ واحد MV3 | VERIFIED | `extension/manifest.json` + تست `A` |
| حداقل مجوزها و بدون پردازش سنگین پس‌زمینه | VERIFIED | مجوزها `storage, activeTab, scripting`؛ تست `A`؛ تزریق on-demand؛ بدون ONNX/MutationObserver/polling |
| انتخابگر بصری و تولید CSS/XPath | TESTED | تست‌های `B/C/D/E`؛ مشاهدهٔ واقعی در Chrome: NOT TESTED |
| فیلدهای معنایی + سفارشی | TESTED | `studio-schema.js`، تست‌های `B/C/D`, `J/K`, پایتون |
| تشخیص خرابی و ترمیم با تأیید انسانی | TESTED | `F/G/H/I`, `G/I` |
| قالب نسخه‌دار سازگار با اسکرپر موجود | VERIFIED | تست‌های Python + Rust + Node |
| اتصال واقعی به اسکرپر (نه فقط خروجی JSON) | VERIFIED | `load_plugins` + `parse_detail` روی پیکربندی ساخته‌شده با همین قالب |
| Staging/Approval/Rollback | VERIFIED (Rust + Node) | تست‌های Rust و full flow در background |
| جداسازی پیشنهادها از تنظیمات فعال | VERIFIED | `_studio/proposals`؛ تست‌ها |
| عدم تغییر دیتابیس/رسانهٔ تولید | VERIFIED (بدون دسترسی نوشتن) | هیچ دستوری روی `D:\DOWNBOX\data` اجرا نشد |
| امنیت پل | VERIFIED | توکن، `127.0.0.1`، بررسی Origin، regex کلید، سقف حجم، نوشتن اتمی؛ تست‌های Node/Rust |
| حفظ مجوز منبع کپی‌شده | VERIFIED | MIT selector-picker در `extension/tests/third_party/`؛ VectorTrace فقط مطالعهٔ طراحی |

## ۵. کارهای باقی‌مانده

1. بارگذاری دستی افزونه در Chrome و بررسی پنل انتخابگر/اعتبارسنجی/مانیتور روی یک صفحهٔ آزمایشی و سپس یک صفحهٔ واقعی هر سایت.
2. ساخت و انتشار پیکربندی‌های واقعی برای HexDL/ZardFilm/Film2Media از طریق خود افزونه و تست در Staging.
3. تصمیم دربارهٔ افزودن UI برای اعتبارسنجی چند fixture ذخیره‌شده و زمان‌بندی سبک مانیتور (در حال حاضر عمداً دستی است).
4. در صورت نیاز، افزودن ترمیم فیلدهای `downloads`/`listing`.

## ۶. وضعیت

**PARTIALLY VERIFIED** — هستهٔ افزونه، پل، نسخه‌گذاری و مصرف پیکربندی در اسکرپر پایتون تست و تأیید شده‌اند؛ بارگذاری و استفادهٔ واقعی در مرورگر Chrome و روی سایت‌های زنده هنوز تست نشده است.
