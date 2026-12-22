# نتایج تست‌ها EXOBOX

این سند نتایج تاریخی و اجراهای واقعی را جدا ثبت می‌کند. تاریخ‌ها تاریخ محلی سیستم‌اند؛ ساعت/منطقه
زمانی فقط در لاگ‌ها/نام فایل‌ها ثبت شده است. «خط پایه» یعنی وضعیت پیش از اصلاحات فاز مربوط.

## افزونهٔ EXOBOX Universal Scraper Studio در ۲۰۲۶-۱۲-۲۱

| بررسی | دستور | نتیجه | برچسب | شاهد |
|---|---|---|---|---|
| Node (studio + background) | `cd extension/tests && node --test studio.test.js background.test.js` | ۱۴ پاس (۱۱ + ۳) | `VERIFIED` | [گزارش بازبینی](UNIVERSAL_SCRAPER_STUDIO_REVIEW.md) |
| Python | `python -m pytest catalog_scraper/tests -q` | ۲۷۱ پاس | `VERIFIED` | شامل ۳ تست جدید `test_extension_studio_config.py` |
| Rust bridge | `cargo test --lib commands::extension_bridge` (GNU/MinGW) | ۵ پاس | `VERIFIED` | ۲ تست قبلی + ۳ تست جدید استودیو |
| اعتبارسنجی مستندات | `python scripts/validate_docs.py` | `PASS` | `VERIFIED` | — |
| بارگذاری واقعی افزونه در Chrome و سایت‌های زنده | — | اجرا نشد | `NOT TESTED` | [سند فنی افزونه](../extension/EXOBOX_UNIVERSAL_SCRAPER_STUDIO.md) |

## بازیابی کاتالوگ در ۲۰۲۶-۱۲-۲۱

خط پایهٔ مستقل ۲۵۰ تست پاس داشت. پس از اصلاح، ۲۶۷ تست Python پاس شدند و شکست یا skip باقی نماند. یکپارچگی و کلید خارجی روی کپی موقت تولید بررسی شدند. شکست نخست Rust به‌دلیل تنظیم MinGW و نتیجهٔ اجرای بعدی همراه با TypeScript، اعتبارسنجی مستندات و حدود آزمون عمومی ثبت شده‌اند. [گزارش آزمون بازیابی](CATALOG_RECOVERY_TEST_RESULTS.md)

## ۱. مقایسه خط پایه‌ها و نتایج فعلی

| مرحله/میزبان | زمان اجرا | نتیجه | برچسب | شاهد |
|---|---|---|---|---|
| خط پایه تاریخی لپ‌تاپ (`DESKTOP-FANNLUQ`) | REPORTED | ۵۳ پاس / ۴ خطا | `REPORTED` (در رایانه اصلی بازتولید نشد) | `docs/qa/BASELINE_TEST_RESULTS.md`، گزارش‌های بایگانی لپ‌تاپ |
| خط پایه رایانه اصلی — پیش از فاز ۱ | ۲۰۲۶-۱۲-۲۰ | `133 passed, 3 failed in 26.56s` | `VERIFIED` | گزارش فاز ۱ |
| پس از فاز ۱ | ۲۰۲۶-۱۲-۲۰ | `170 passed in 14.25s` | `VERIFIED` | `docs/qa/EXOBOX_PHASE_01_REPORT.md` |
| خط پایه فاز ۲ (شروع فاز) | ۲۰۲۶-۱۲-۲۰ | `205 passed in 87.28s` | `VERIFIED` | `docs/qa/EXOBOX_PHASE_02_REPORT.md` |
| پس از فاز ۲/۳ (تست هدفمند) | ۲۰۲۶-۱۲-۲۰ | `28 passed in 9.32s` | `VERIFIED` | گزارش فاز ۳ |
| پس از فاز ۳ | ۲۰۲۶-۱۲-۲۰ | `216 passed in 24.01s` | `VERIFIED` | `docs/qa/phase3_full_tests.log` |
| اجرای مجدد فاز ۴ | ۲۰۲۶-۱۲-۲۰ | `216 passed in 24.76s` (exit 0) | `VERIFIED` | `docs/qa/phase4_full_tests.log` |

خطاهای خط پایه اولیه (۳ مورد) شامل `test_phase3_isolated_e2e_30_steps` (مشکل poster در تست) و
`test_zard_parse.py::test_detail_basics` و `test_cast_dedupe` بود (`REPORTED` در
`BASELINE_TEST_RESULTS.md`)؛ با اصلاحات پارسر/تست‌ها برطرف شدند. در خط پایه فاز ۱ نیز ۳ خطا
(شامل Zard/تست E2E) وجود داشت (`REPORTED` در گزارش فاز ۱).

## ۲. اجرای واقعی فاز ۴ (۲۰۲۶-۱۲-۲۰)

| بررسی | دستور | نتیجه | جزئیات |
|---|---|---|---|
| pytest کامل | `python -m pytest catalog_scraper/tests -q` | **216 passed in 24.76s**، exit 0 | `docs/qa/phase4_full_tests.log`؛ ۰ failed، ۰ skipped |
| TypeScript | `npx tsc --noEmit` | exit 0 (بدون خطا) | `docs/qa/phase4_tsc.log` |
| compileall | `python -m compileall -q catalog_scraper scripts/audit_duplicates.py scripts/bench_phase3.py` | exit 0 | اجرا در فاز ۴ |
| Rust build/test | — | `BLOCKED` | `cargo`/`rustc: command not found` |
| تست UI/مرورگر | — | `NOT VERIFIED` | اجرا نشد |
| تست زنده منابع | — | `NOT VERIFIED` | Zard از IP غیرایرانی 451؛ F2M/ورود تست نشد |
| اعتبارسنجی مستندات | `python scripts/validate_docs.py` | نتیجه در `DOCUMENTATION_AUDIT.md` | پس از ساخت همه اسناد اجرا شد |

محیط اجرای فاز ۴: Windows (Git Bash)، Python 3.13.14، Node v26.13.0، ffmpeg/ffprobe 9.0.2؛
وابستگی‌های پروژه از قبل نصب بودند و در فاز ۴ نصب/تغییر داده نشدند.

### تست‌های هدفمند/ویژه

- `test_phase2_native_media.py`: ۱۲ تابع (۱۹ مورد با parametrize/تست‌ها) شامل ffmpeg/ffprobe واقعی
  و قفل فایل ویندوز؛ در اجرای کامل و هدفمند پاس شدند.
- `test_phase3_mission_scenario.py`: ۱ تابع، سناریوی کامل ۳۲ مرحله‌ای با ffmpeg واقعی؛ در گزارش
  فاز ۳ پاس ۱۱٫۵۰s و در اجرای کامل فاز ۴ نیز در مجموعه ۲۱۶ پاس است.
- `test_phase3_e2e.py`: ۱ تابع E2E ۳۰ مرحله‌ای؛ در اجرای کامل پاس شد.
- `test_phase3_regressions.py` (۱۱ تابع) و `test_phase3_extended.py` (۷ تابع): پاس در مجموعه.
- `scripts/validate_docs.py`: نتایج در `DOCUMENTATION_AUDIT.md`.

## ۳. نتایج تاریخی/مشاهده‌شده در گزارش‌های فازها

- **فاز ۱:** رفع خطاهای Zard (`test_detail_basics`, `test_cast_dedupe`)؛ ۱۶ تست جدید/مرتبط؛
  اجرای نهایی ۱۷۰ پاس. تست‌های زنده/rust اجرا نشدند.
- **فاز ۲:** ۱۲ تابع تست بومی ffmpeg اضافه شد؛ خط پایه فاز ۲ ۲۰۵ پاس؛ ۶ تست جدید/تکمیلی؛
  Rust `looks_kids` بیلد نشد.
- **فاز ۳:** ۲۸ تست هدفمند (فاز ۲ بومی/رسانه + فاز ۳) در ۹٫۳۲s؛ کل ۲۱۶ پاس در ۲۴٫۰۱s.
- **شواهد ممیزی واقعی (نه pytest):**
  - ممیزی تکراری تولید: ۱۶٬۲۱۵ عنوان، ۱۷٬۷۶۸ کاندید، ۷۷ confirmed، ۱۴۸ high، ۳٬۹۵۰ ambiguous،
    ۸۵۷ conflicting، ۱۲٬۷۳۶ separate، ۲۹۱ گروه ID یکسان، FK=0، زمان ۵۸۷٫۰۸۶s
    (`phase3_duplicate_audit.json`).
  - snapshot تولید: ۷۲٫۴۹۵s (`phase3_production_snapshot.json`).
  - ممیزی رسانه: `phase2_production_media_audit.json`.
  - ممیزی امتیاز/مستند: `phase1_production_audit_summary.json`.
  - بنچمارک ۱۶k: `bench_phase3.json`.

## ۴. وضعیت در اجرای اولیهٔ فاز ۴، پیش از بازیابی ابزارهای Windows

- **Rust/Tauri (`backend_tests.rs` و تست‌های فرمان‌ها):** کد وجود دارد؛ به‌دلیل نبود `cargo`/`rustc`
  اجرا نشده (`BLOCKED`). هیچ نتیجه‌ای برای آن‌ها ادعا نمی‌شود.
- **UI/مرورگر/E2E واقعی رابط:** اجرا نشده (`NOT VERIFIED`).
- **تست زنده F2M/Zard/HexDL/TMDB:** اجرا نشده (`NOT VERIFIED`/`BLOCKED`).
- **تست‌های بومی روی محیط بدون ffmpeg/غیرویندوز:** skip/ناسازگار؛ روی رایانه اصلی پاس شده‌اند.
- **تست تاریخی لپ‌تاپ:** قابل بازتولید نبود (`REPORTED`).

## ۵. قواعد گزارش آینده

هر اجرا باید دستور، نتیجه (پاس/خطا/اسکیپ)، زمان و لاگ/شاهد را ثبت کند. تست‌های skip شده نباید
به‌عنوان پاس گزارش شوند. برای تغییرات جدید، خط پایه قبل و نتیجه بعد را در همین فایل و
`BUG_REGISTER.md` به‌روزرسانی کنید.


## بازیابی روی Windows در ۲۰۲۶-۱۲-۲۰ با منطقهٔ زمانی +03:30

| اجرا | پیش از اصلاح | پس از اصلاح |
|---|---|---|
| تراکنش، مهاجرت و اطلاعات ورود | [۵ شکست](recovery_before.log) | [۹ پاس شامل چهار آزمون مهاجرت قبلی](recovery_after.log) |
| مجموعهٔ اولیه پس از اصلاح | ۲۱۶ در فاز ۴ | [۲۲۱ پاس در ۵۱٫۷۷ ثانیه](recovery_python.log) |
| خروجی Runner | [TypeError](export_before.log) | [آزمون خروجی و ۲۲۱ مورد دیگر در ۳۳٫۶۴ ثانیه](final_python.log) |
| پایگاه ۳ و ۴ | [pilot](migration_pilot.json) و [پشتیبان فاز ۱](migration_snapshot.json) | کنترل صحت، FK، نما، FTS و بازگشایی موفق روی کپی |
| TypeScript | [npm run lint](recovery_tsc.log) | exit 0 پیش از تغییر متن راهنمای جابه‌جایی |
| Rust | [کمبود حافظه](windows_rust.log)، اجرای تک‌کارگر [۷۳ پاس و ۴ شکست](rust_before.log) | نتیجه در بخش تحویل |
| کپی مقصد موجود | [شکست آزمون استخراج‌شده از تابع کپی](copy_before.log) | آزمون در مجموعهٔ Rust ادغام شد |

دستور اصلی `python -m pytest catalog_scraper/tests -v --tb=short` با Python 3.13.14 و pytest 9.2.0 اجرا شد.
لاگ نهایی برای هر مورد شناسه، تابع، پارامتر و نتیجه را دارد. زمان شروع هر تابع ثبت نشده است.
مجموعهٔ Python شامل fixtureهای مصنوعی و ثبت‌شده، فراخوانی‌های mock، سناریوهای همگام‌سازی و اجرای واقعی ابزار رسانه است.
آزمون‌های زندهٔ سایت‌ها جدا از این مجموعه‌اند.


## تحویل 1.1.7

- [cargo test](rust_after.log) با زنجیرهٔ [GNU](../development/WINDOWS_ENVIRONMENT.md) روی Windows، ۷۹ پاس، صفر خطا و صفر ignored.
  رگرسیون‌های شناسهٔ فرایند، ردهٔ کودک، مقصد موجود و خواندن ردیف WAL پس از کپی پاس شدند.
- [npm run lint](final_tsc.log) پس از آخرین تغییر exit 0 داشت. [ساخت NSIS](build_windows.log) نیز exit 0 داشت.
- پیش‌نمایش تک‌فایل برای JS و CSS خطای 404 داشت. با سرو کل dist، صفحه باز شد ولی مسیر
  /api/tmdb/status روی سرور ایستا 404 بود. سرور پروژه با NODE_ENV=production، EXOBOX_HOST=127.0.0.1
  و PORT=45832 از طریق `node --import tsx server.ts` اجرا شد. مسیر وضعیت HTTP 200 داد،
  درخت دسترس‌پذیری صفحهٔ آغازین و نوار کناری بارگذاری شد و لاگ کنسول خالی بود.
  این آزمون، تعامل داخل WebView، نصب یا ورود واقعی TMDB را پوشش نمی‌دهد.

## دیباگ زنده روی کامپیوتر دوم (۲۰۲۶-۱۲-۲۰)

محیط: `RAYANEH_KOMAK` (`192.168.1.50`)، Python 3.13.14، ffmpeg/ffprobe 9.0.2، Rust/cargo 1.100.1
با زنجیرهٔ GNU و `CARGO_BUILD_JOBS=1`. [گزارش نشست](EXOBOX_LIVE_BUGFIX_20261220.md).

| بررسی | دستور | نتیجه | شاهد |
|---|---|---|---|
| Python کامل (قبل از آخرین اصلاح تلاش وضعیت) | `python -m pytest catalog_scraper/tests -q` | **۲۴۱ پاس، ۰ شکست، ۰ skip** در ۴۹٫۴۷s | [لاگ](live_20261220_python.log) |
| تست فایل جدید | `python -m pytest catalog_scraper/tests/test_live_bugfixes.py -q` | **۲۰ پاس** در ۹٫۱۱s | اجرا روی کامپیوتر دوم |
| Rust | `cargo test --manifest-path src-tauri/Cargo.toml --locked --target x86_64-pc-windows-gnu` | **۷۹ پاس، ۰ شکست، ۰ ignored** | [لاگ](live_20261220_rust_test.log) |
| ساخت Tauri | `npm run desktop:build -- --target x86_64-pc-windows-gnu --bundles nsis` | خروجی موفق release/NSIS در ۳m۲۹s | [لاگ](live_20261220_tauri_build.log) |
| پایش زنده | اپ ۱٫۱٫۷ + «ایندکس کامل» | `engine.lock` ساخته شد؛ وضعیت prepare/fetch با `updated_at` تازه؛ خطاهای 404/ffmpeg/HTML `permanent` | [لاگ زنده](live_20261220_catalog_excerpt.log) |

- تست کامل Python پس از افزودن تست تلاش مجدد نوشتن وضعیت روی همان میزبان در حال اجرا بود؛
  نتیجهٔ نهایی آن باید در ادامهٔ همین بخش ثبت شود. موتور هم‌زمان فعال بود و اجرای تست‌ها را کند کرد.
- اجرای زنده نشان داد F2M بدون ورود `blocked` می‌شود و TMDB به‌دلیل نبود `--tmdb-proxy` (پروکسی لوکال
  اپ فعال نبود) خطای شبکهٔ موقت می‌دهد؛ این موارد در آزمون‌های ایزوله پوشش داده نشده‌اند.
- ساخت اولیه با `cargo build --release` ساده رابط dev را باز کرد و استفاده نشد؛ `tauri build`
  نسخهٔ قابل‌استفاده را ساخت و رابط در Remote Desktop باز شد.
