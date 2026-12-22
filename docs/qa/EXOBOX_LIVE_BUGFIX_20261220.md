# نشست دیباگ زنده روی کامپیوتر دوم — ۲۰۲۶-۱۲-۲۰

میزبان: `RAYANEH_KOMAK` (`192.168.1.50`)، Windows x64، پروژه روی
`G:\ExoBox\exobox apps 2\orgnizerbox` و کاتالوگ روی `D:\DOWNBOX\data\catalog.sqlite3`.
دسترسی از طریق Remote Desktop و SMB انجام شد. اطلاعات ورود در این سند یا شواهد ثبت نشده است.
دادهٔ تاریخی مهاجرت/حذف/تعمیر نشد؛ فقط موتور و برنامه با کد اصلاح‌شده اجرا و پایش شدند.

## باگ‌های شناسایی و اصلاح‌شده

| شناسه | مشکل | اصلاح | شاهد |
|---|---|---|---|
| EXO-BUG-0030 | تصاویر Zard با `s01e07` در نام به‌عنوان فیلم رد می‌شدند | گارد تصویر و `allow_movie_file=True` در `fetch_image` | [لاگ](live_20261220_catalog_excerpt.log)، [۲۴۱ آزمون](live_20261220_python.log) |
| EXO-BUG-0031 | تریلرهای `Fragman`/`trailar`/`tt`/`ttt`/`t` رد می‌شدند | گسترش `_TRAILER_HINT` با حفظ گارد فیلم واقعی | [تست‌ها](live_20261220_python.log) |
| EXO-BUG-0032 | 404/ffmpeg/تصویر HTML/URL نامعتبر بی‌پایان temporary می‌ماندند | ترتیب transient/permanent و الگوهای قطعی | لاگ زنده: `error_category=permanent` برای Prathichaya، Ideh و Fences |
| EXO-BUG-0033 | پیام ffmpeg پر از نویز پیشرفت بود | `_ffmpeg_error_detail` | لاگ زنده: `Decode error rate ... exceeds maximum` |
| EXO-BUG-0034 | وضعیت در prepare/رسانه کهنه می‌ماند و خطای نوشتن آن را متوقف می‌کرد | writer از ابتدای prepare تا پایان workerها، cache آمار و ۵ تلاش برای WinError 5/32 | [لاگ](live_20261220_catalog_excerpt.log)؛ `updated_at` در prepare و fetch تازه بود |
| EXO-BUG-0035 | دو موتور هم‌زمان و `database is locked`؛ وابستگی تشخیص PID به ۶۰۰ ثانیه | قفل `state/engine.lock` در `cli.py`/`integrity.py` و حذف شرط ۶۰۰ ثانیه در `catalog.rs` | `engine.lock` در اجرای زنده ساخته شد؛ [۷۹ آزمون Rust](live_20261220_rust_test.log) |
| EXO-BUG-0036 | URL ناقص `%20ftp://` و `data:image/svg+xml` خطای موقت شبکه می‌داد | رد قطعی بدون درخواست شبکه | [تست‌ها](live_20261220_python.log) |

جزئیات کامل هر باگ در [دفتر باگ‌ها](BUG_REGISTER.md) ثبت شد.

## آزمون‌ها و ساخت

- مجموعهٔ Python روی کامپیوتر دوم با Python 3.13.14، ffmpeg/ffprobe 9.0.2 و `jdatetime`:
  - اجرای اول با کد اصلاح‌شده: **۲۴۱ پاس، ۰ شکست، ۰ skip** در ۴۹٫۴۷ ثانیه
    ([لاگ](live_20261220_python.log)).
  - فایل تست جدید `test_live_bugfixes.py`: **۲۰ پاس** در ۹٫۱۱ ثانیه؛ شامل تست تلاش مجدد
    نوشتن وضعیت هم شد.
  - اجرای کامل نهایی پس از افزودن تست تلاش مجدد، هم‌زمان با موتور فعال: **۲۴۲ پاس، ۰ شکست،
    ۰ skip** در ۷۳۸٫۴۸ ثانیه ([لاگ نهایی](live_20261220_python_final.log)).
- Rust/cargo 1.100.1 با زنجیرهٔ GNU و `CARGO_BUILD_JOBS=1`:
  - `cargo test --locked --target x86_64-pc-windows-gnu`: **۷۹ پاس، ۰ شکست، ۰ ignored**
    ([لاگ](live_20261220_rust_test.log)).
  - ساخت Tauri release و NSIS: **۳ دقیقه و ۲۹ ثانیه**، خروجی
    `D:\tauri-target-gnu\x86_64-pc-windows-gnu\release\cinematec-organizer.exe`
    ([لاگ ساخت](live_20261220_tauri_build.log)).
  - exe نصب‌شده در `C:\Users\HDDID\AppData\Local\Cinematec Mac\cinematec-organizer.exe`
    با نسخهٔ ۱٫۱٫۷ جایگزین شد؛ نسخهٔ قبلی با نام `.bak-20261220` در همان مسیر نگه داشته شد.
    یک تلاش اولیه با `cargo build` ساده رابط dev را باز کرد و استفاده نشد؛ نسخهٔ نهایی با
    `tauri build` ساخته شد و رابط گرافیکی آن در RDP باز شد.

## مشاهدهٔ زنده پس از راه‌اندازی

- اپ جدید (PID 18376) از طریق RDP باز و دکمهٔ «ایندکس کامل» زده شد؛ موتور با
  `run-all --continuous` و PID 11896/14744 اجرا شد.
- `engine.lock` در `state` ساخته شد و تا پایان اجرا موجود بود.
- وضعیت در فاز `prepare` با `state=starting` و سپس در فاز `fetch` با `state=fetching`
  و `updated_at` تازه (نمونه: `2026-12-20T17:44:21+00:00`) نوشته شد.
- نمونه‌های خطای لاگ قدیمی حالا `error_category=permanent` ثبت شدند:
  - Prathichaya 404؛
  - `Ideh_Asli_Poster.jpg` با محتوای HTML؛
  - Fences با ffmpeg `Decode error rate`؛
  - `data:image/svg+xml` و URL چسبیدهٔ `%20ftp://`.
- `F2M` بدون ورود در فهرست `blocked` ماند و بقیهٔ منابع ادامه دادند.
- TMDB به‌دلیل فعال نبودن پروکسی لوکال اپ (`--tmdb-proxy` در دستور اجرای جدید نبود) خطای
  شبکهٔ موقت می‌دهد؛ این خطا مربوط به تنظیمات پروکسی است و در آزمون‌ها پوشش داده نشد.
- در یک لحظه جایگزینی `catalog_status.json` هنگام خواندن هم‌زمان `WinError 5` داد؛ اصلاح
  تلاش مجدد اضافه و با تست واحد تأیید شد و با شروع بعدی موتور بارگذاری می‌شود.

## محدودیت‌ها و کارهای باز

- دادهٔ تاریخی (`D:\DOWNBOX\data`) مهاجرت یا پاک‌سازی نشد؛ تاریخچهٔ ۲۵۰ خطای باز و
  موارد تکراری/مستند همچنان طبق TASK-001 تا TASK-006 نیازمند تصمیم مالک است.
- ورود F2M (کپچا) و TMDB زنده آزموده نشد؛ پروکسی لوکال برای TMDB باید در اپ فعال شود.
- تست کامل نهایی Python با موتور فعال ۱۲ دقیقه و ۱۸ ثانیه طول کشید (به‌دلیل رقابت CPU با
  workerهای ffmpeg) و ۲۴۲ آزمون پاس شد؛ پس از پایان تست‌ها موتور همچنان فعال بود و وضعیت
  `state=fetching` تا ۲۱:۲۲ به‌روز می‌شد.
- بازگشت: بکاپ exe قبلی در کنار فایل نصب (`.bak-20261220`)؛ تغییرات پایتون در فایل‌های
  `catalog_scraper/http.py`، `media.py`، `pipeline.py`، `runner.py`، `integrity.py`، `cli.py`
  و تست `catalog_scraper/tests/test_live_bugfixes.py` است. هیچ داده‌ای حذف/بازنویسی نشد.
