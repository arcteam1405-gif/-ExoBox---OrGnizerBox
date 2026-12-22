# پردازش تریلر در EXOBOX

## انواع تریلر و سیاست دانلود

- `trailers.kind = 'direct'`: فایل ویدیویی مستقیم؛ دانلود، اعتبارسنجی و فشرده‌سازی می‌شود.
- `kind` در (`youtube`, `aparat`, embed): فقط `external_only` / `download_embed_trailer` (در صورت
  مجاز بودن yt-dlp/embed)؛ بدون دانلود مستقیم در حالت عادی.
- نبود تریلر: `store.mark_no_trailer` → `trailers.status = 'none'` (در `v_catalog.no_trailer`).
- محافظ: `http.is_movie_download`/`DownloadRefused` از دانلود فیلم/قسمت جلوگیری می‌کند؛
  `trailer_max_mb` (پیش‌فرض 300) و `trailer_max_duration_s` (پیش‌فرض 300) محدودیت ورودی هستند.

## فشرده‌سازی (`media.compress` — `VERIFIED` بومی)

سیاست فعلی (به‌روزرسانی ۲۰۲۶-۱۲-۲۰، حفظ رزولوشن):

| مورد | مقدار |
|---|---|
| کتابخانه | ffmpeg/ffprobe (در محیط: 9.0.2-full_build) |
| کدک/کانتینر | libx264 + AAC در MP4 |
| CRF اصلی | 30 |
| preset | medium |
| سقف بیت‌ریت | وابسته به رزولوشن (`media.trailer_bitrate_kbps`): 480p→900 kbps، 720p→1600 kbps، 1080p→2800 kbps، بالاتر→4500 kbps |
| حفظ ابعاد | رزولوشن منبع حفظ می‌شود؛ ۷۲۰p به ۷۲۰p می‌ماند |
| تلاش دوم | در صورت نیاز/خطا: CRF 32 بدون صدا، همان رزولوشن |
| بررسی خروجی | `validate_video` با ffprobe؛ رد خروجی با رزولوشن کمتر از منبع یا نامعتبر |
| هدف حجم | `trailer_target_mb` (پیش‌فرض 8) راهنمای تنظیم است؛ سقف‌ها تعیین‌کننده‌اند |

- **جایگزینی امن:** فایل خروجی ابتدا موقت ساخته و پس از اعتبارسنجی با `atomic_replace` جایگزین
  می‌شود؛ تریلر معتبر موجود در صورت شکست جدید دست‌نخورده می‌ماند.
- **اطلاعات ثبت‌شده:** `duration_s`, `width`, `height`, `bytes_raw`, `bytes_compressed`, `crf`,
  `status`, `error`, `error_kind`.

## تست‌های تأیید (بومی ffmpeg/ffprobe)

- `test_native_compress_keeps_720p_and_lowers_bitrate`
- `test_native_fetch_trailer_keeps_720p_and_reduces_size`
- تست‌های ۴۸۰p/۱۰۸۰p، تلاش دوم CRF 32 بدون صدا، حفظ تریلر معتبر، رد خروجی بی‌کیفیت/نامعتبر
  (فهرست کامل در [REGRESSION_TESTS.md](../qa/REGRESSION_TESTS.md)).
- `test_phase3_mission_scenario.py`: چرخه ۳۲ مرحله‌ای با ffmpeg واقعی (پاس ۱۱٫۵۰s در گزارش فاز ۳).
- `test_guard.py` و تست‌های رگرسیون فاز ۲ برای جلوگیری از دانلود فیلم/فایل ناخواسته.

## یافته‌های تولید (ممیزی فاز ۲)

- `trailers`: ۱۳٬۸۵۹ ردیف؛ ۲٬۱۸۸ ردیف با فایل؛ ۲٬۱۸۴ ok؛ `trailer_duplicate_titles=1`
  (یک عنوان با بیش از یک تریلر ok)؛ `trailers` همراه با assets در ۱۰٬۶۹۱ مسیر مشترک سهیم است.
- تریلرهای قدیمی قبل از سیاست جدید ساخته شده‌اند و بازفشرده نشده‌اند؛ حجم/کیفیت آن‌ها ممکن است
  با سیاست فعلی متفاوت باشد (`KNOWN_ISSUES`).

## محدودیت‌ها

- بدون `ffmpeg`/`ffprobe` در PATH، تست‌های بومی skip و پردازش تریلر ناموفق می‌شود.
- `allow_ytdlp`/`ytdlp_bin` اختیاری است؛ در محیط فعلی مسیر/نصب yt-dlp `NOT VERIFIED`.
- سیاست جدید فقط روی تریلرهای جدید/تعمیرشده اعمال می‌شود؛ بازفشرده‌سازی انبوه `DEFERRED` و نیازمند
  تصمیم/بکاپ است.
- تماس زنده منابع/تریلرهای embed در این محیط تست نشده است (`NOT VERIFIED`).
