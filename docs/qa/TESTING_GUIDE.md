# راهنمای تست EXOBOX

## دستورهای اصلی

```bash
# کل تست‌های پایتون (پیش‌فرض: ۲۱۶ مورد)
python -m pytest catalog_scraper/tests -q

# فقط یک فایل/تست
python -m pytest catalog_scraper/tests/test_phase3_regressions.py -q
python -m pytest catalog_scraper/tests/test_phase3_regressions.py::test_identity_merges_sources_and_stays_stable_on_repeated_import -q

# تست‌های بومی رسانه (نیازمند ffmpeg/ffprobe)
python -m pytest catalog_scraper/tests/test_phase2_native_media.py -q

# بررسی تایپ و لینت
npx tsc --noEmit
npm run lint

# سینتکس پایتون
python -m compileall -q catalog_scraper scripts/audit_duplicates.py scripts/bench_phase3.py

# اعتبارسنجی مستندات فاز ۴
python scripts/validate_docs.py
```

- برای Rust/Tauri از [پیکربندی Windows GNU](../development/WINDOWS_ENVIRONMENT.md) استفاده کنید.
  و `npm run desktop:build`.
- هیچ تستی نباید به دیتابیس تولید اشاره کند؛ تست‌ها با `tmp_path`/tempdir و `Settings` موقت اجرا
  می‌شوند. برای اجرای دستی CLI، `CATALOG_DIR` و `STATE_DIR` را موقت ست کنید.

## محیط اجرا و وابستگی‌های تست

- Python 3.13.14؛ pytest موجود؛ ffmpeg/ffprobe 9.0.2 در PATH رایانه اصلی.
- تست‌های بومی در نبود ffmpeg/ffprobe skip می‌شوند؛ برخی تست‌ها به رفتار قفل فایل ویندوز وابسته‌اند.
- تست‌های شبکه‌ای با mock/سرور ساختگی/HTML fixture اجرا می‌شوند؛ **هیچ تست زنده‌ای به F2M/Zard/HexDL
  وصل نمی‌شود**. Zard از IP غیرایرانی 451 می‌دهد.
- تست UI/مرورگر و تست Rust اجرا نشده‌اند (`NOT VERIFIED`/`BLOCKED`).

## ساختار تست‌ها (`catalog_scraper/tests/`)

۲۶ فایل، ۱۷۳ تابع تست (با parametrize/زیرتست‌ها ۲۱۶ مورد):

| فایل | تعداد تابع | حوزه |
|---|---:|---|
| `test_auth.py` | 3 | فرم ورود/کپچا |
| `test_f2m_parse.py` | 7 | پارس F2M: لیست/جزئیات/فصل/کیفیت/متادیتا |
| `test_guard.py` | 5 | محافظ دانلود فیلم/تریلر/451 |
| `test_merge_catalog.py` | 1 | مرج کنترل‌شده کاتالوگ |
| `test_metadata_animation.py` | 6 | ژانر/انیمیشن/منو |
| `test_parallel.py` | 8 | صف/lease/خطا/TMDB/complete |
| `test_phase1_hexdl_plugin.py` | 9 | افزونه HexDL/IMDb/مستند/صفحه غیرعنوان |
| `test_phase1_migration.py` | 4 | مهاجرت/rollback/نسخه جدیدتر |
| `test_phase1_regressions.py` | 10 | رگرسیون‌های فاز ۱ |
| `test_phase1_repair_scripts.py` | 2 | dry-run/apply/backup اسکریپت‌های تعمیر |
| `test_phase1_source_failures.py` | 10 | خطاهای HTTP/چالش/451/retry |
| `test_phase1_stats.py` | 6 | آمار titles/sources/یتیم |
| `test_phase2_e2e.py` | 1 | E2E فاز ۲ |
| `test_phase2_integration_dataset.py` | 1 | مجموعه داده کنترل‌شده |
| `test_phase2_media_audit.py` | 5 | ممیزی رسانه غیرمخرب |
| `test_phase2_metadata_quality.py` | 5 | اعتبارسنجی عددی/TMDB/placeholder |
| `test_phase2_native_media.py` | 12 | رسانه بومی ffmpeg/قفل/تصویر |
| `test_phase2_regressions.py` | 35 | رده/هشدار/متن/رسانه/اتمیک |
| `test_phase3_e2e.py` | 1 | E2E ۳۰ مرحله‌ای |
| `test_phase3_extended.py` | 7 | جست‌وجو/هویت/لاگ/ایندکس |
| `test_phase3_mission_scenario.py` | 1 | سناریوی ۳۲ مرحله‌ای با ffmpeg واقعی |
| `test_phase3_regressions.py` | 11 | هویت/ادغام/ممیزی/جست‌وجو/حالت‌ها |
| `test_plugins.py` | 3 | افزونه YAML/Python/خطا |
| `test_store.py` | 9 | اسکیما/upsert/FTS/view/گپ‌ها |
| `test_utils_match.py` | 6 | نرمال‌سازی/نام فایل/تاریخ/کشور |
| `test_zard_parse.py` | 5 | پارس Zard/gateway/1080/cast |

## شناسه تست و افزودن تست جدید

- شناسه پیشنهادی در مستندات: `<file>::<function>` مثل
  `test_phase3_regressions.py::test_persist_is_atomic_and_rolls_back_on_failure`.
- برای هر باگ: تست رگرسیون در فایل فاز مربوط (`test_phaseN_regressions.py`) یا فایل حوزه‌ای اضافه
  کنید؛ در `BUG_REGISTER.md` شناسه و نتیجه قبل/بعد را ثبت کنید.
- fixtureها در `catalog_scraper/tests/fixtures/`؛ از نوشتن داده واقعی/حساس در fixture خودداری کنید.
- تست باید ایزوله، تکرارپذیر و بدون شبکه واقعی باشد؛ زمان/وابستگی سیستم را mock کنید (به‌جز تست‌های
  بومی که آگاهانه ffmpeg/ویندوز را می‌آزمایند).

## تفسیر خروجی و خطاهای رایج

- `passed`/`failed`/`skipped` را ثبت کنید؛ skip تست بومی در محیط بدون ffmpeg طبیعی است اما در
  رایانه اصلی باید اجرا شود.
- اگر تست `test_phase3_isolated_e2e_30_steps` از نظر poster شکست خورد، خطای واقعی fixture/رسانه را
  بررسی کنید (در خط پایه لپ‌تاپ همین رخ داده بود؛ روی رایانه اصلی پاس شد).
- اعتبارسنجی مستندات (`validate_docs.py`) بررسی می‌کند: وجود فایل‌های الزامی، لینک‌های نسبی، مسیرهای
  کد/فایل، `Store.transaction` و ارجاع‌های مشابه، جدول/ستون‌های اسکیمای ۵، شناسه تست‌ها، سازگاری باگ‌ها/وضعیت،
  بلوک‌های Mermaid، و نبود مقادیر حساس در مستندات.
