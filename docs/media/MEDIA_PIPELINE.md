# خط لوله رسانه EXOBOX

## نمودار پردازش رسانه

```mermaid
flowchart TD
    S["Runner / pipeline.MediaWorkerContext"] --> Q{"نوع رسانه"}
    Q -->|"پوستر/بنر/عکس فرد"| I1["media.fetch_image"]
    I1 --> I2["اعتبارسنجی با Pillow (validate_image)"]
    I2 --> I3["تبدیل/ذخیره WebP (کیفیت ۸۰، method 4)"]
    I3 --> I4["integrity.unique_temp_path → atomic_replace"]
    I4 --> I5[("catalog/media/posters|banners|people")]
    I5 --> I6["Store.upsert_asset(status=ok/failed)"]
    Q -->|"تریلر kind=direct"| T1["http download با محافظ فیلم/حجم"]
    T1 --> T2["media.probe(ffprobe)"]
    T2 --> T3{"معتبر و مجاز؟"}
    T3 -->|"بله"| T4["media.compress: حفظ رزولوشن، CRF30/سقف بیت‌ریت، تلاش دوم CRF32 بی‌صدا"]
    T4 --> T5["media.validate_video(ffprobe) + atomic_replace"]
    T5 --> T6[("catalog/media/trailers") + upsert_trailer]
    T3 -->|"خیر"| T7["حفظ تریلر معتبر قبلی؛ ثبت خطا/وضعیت"]
    Q -->|"تریلر youtube/aparat/embed"| E1["external_only: فقط لینک، بدون دانلود"]
    Q -->|"نبود تریلر"| N1["mark_no_trailer: status=none"]
```

## ماژول‌ها و مسئولیت‌ها (`VERIFIED` از AST)

| ماژول | توابع مهم | نقش |
|---|---|---|
| `media.py` | `preflight`, `validate_image`, `fetch_image`, `probe`, `validate_video`, `compress`, `download_embed_trailer`, `ytdlp_path`, `fetch_trailer`, `trailer_bitrate_kbps`, `MediaError` | دریافت/اعتبارسنجی/تبدیل تصویر و تریلر |
| `integrity.py` | `destination_lock`, `unique_temp_path`, `safe_unlink`, `atomic_replace`, `is_runtime_temp`, `FileReplacementError` | نوشتن امن/قفل/جایگزینی اتمیک |
| `media_state.py` | `classify_media`, `classify_availability`, `download_action`, `run_locked_download`, `root_connected`, `version_identity` | وضعیت دسترسی و تصمیم دانلود |
| `http.py` | `HttpClient.download`, `is_movie_download`, `DownloadRefused` | محافظت در برابر دانلود فیلم/قسمت |
| `store.py` | `claim_media`, `upsert_asset`, `upsert_trailer`, `set_person_photo`, `mark_no_trailer` | ثبت وضعیت/مسیر رسانه |
| `runner.py` / `pipeline.py` | `Runner._repair_images`, `_repair_trailers`, `pipeline._image_worker`, `_trailer_worker`, `_media_client` | صف/workerهای رسانه |

## سیاست‌های کلیدی

- **مسیر نسبی:** `file_path` در DB نسبی (مثل `media/posters/<id>.webp`)؛ جابه‌جایی پوشه `catalog`
  مسیرها را نمی‌شکند.
- **اعتبارسنجی واقعی:** تصویر با PIL (فرمت/ابعاد/placeholder)؛ ویدیو با ffprobe/ffmpeg؛ پسوند یا
  Content-Type به‌تنهایی کافی نیست.
- **جایگزینی اتمیک:** ابتدا فایل موقت یکتا در همان پوشه، سپس `atomic_replace` با قفل مقصد؛ فایل
  نیمه‌کاره پاک می‌شود؛ تریلر/تصویر معتبر موجود با شکست جدید خراب نمی‌شود.
- **قفل ویندوز:** `FileReplacementError`/WinError 32/5 مدیریت و با `media_state.run_locked_download`
  از دانلود هم‌زمان/تکراری جلوگیری می‌شود.
- **محدودیت‌ها:** فقط تریلرهای `direct` دانلود/فشرده می‌شوند؛ embedها `external_only` هستند؛
  تریلرهای قدیمی بازفشرده نمی‌شوند؛ موتور دانلود جدید به تعویق افتاده است.

## وضعیت داده تولید (ممیزی فاز ۲ — `VERIFIED`)

- `assets`: ۴۳٬۷۷۳ ردیف (۴۳٬۷۵۴ ok)؛ `trailers`: ۱۳٬۸۵۹ ردیف، ۲٬۱۸۸ با فایل، ۲٬۱۸۴ ok.
- ارجاع یکتا ۳۴٬۵۳۵ در برابر ۳۴٬۶۱۲ فایل روی دیسک؛ `missing_files=1`؛ `orphans=78`؛
  `empty=0`؛ `invalid_paths=0`؛ `shared_file_paths=10,691`؛ `trailer_duplicate_titles=1`.
- این یافته‌ها فقط گزارش شده‌اند و هیچ فایلی حذف/تعمیر نشد.

## تست‌ها و شواهد

- `test_phase2_native_media.py`: ۱۲ تابع تست (۱۹ مورد) شامل اعتبارسنجی تصویر/ویدیو، فشرده‌سازی
  ۷۲۰p/۴۸۰p/۱۰۸۰p، تلاش دوم بدون صدا، رد placeholder، قفل مقصد.
- `test_phase2_media_audit.py`, `test_phase2_regressions.py`, `test_phase2_e2e.py`,
  `test_phase3_mission_scenario.py` (ffmpeg واقعی)، `test_guard.py`.
- اجرای بومی روی رایانه اصلی با ffmpeg/ffprobe 9.0.2 پاس شده است؛ در محیط بدون ffmpeg تست‌های
  بومی skip می‌شوند (طبق `conftest.py`/گزارش فاز ۲).

جزئیات: [POSTERS_AND_BANNERS.md](POSTERS_AND_BANNERS.md)، [TRAILER_PROCESSING.md](TRAILER_PROCESSING.md)،
[MEDIA_VALIDATION.md](MEDIA_VALIDATION.md)، [DOWNLOAD_MANAGEMENT.md](DOWNLOAD_MANAGEMENT.md)،
[STORAGE_MANAGEMENT.md](STORAGE_MANAGEMENT.md).
