# اعتبارسنجی رسانه و یکپارچگی فایل

## ابزارها و قواعد (`VERIFIED` در تست‌های بومی)

### تصویر (`media.validate_image`, `media.fetch_image`)
- باز کردن واقعی با Pillow؛ تشخیص HTML/فایل خراب/خالی.
- حداقل ابعاد معتبر؛ رد placeholder کمتر از ۸×۸ (اصلاح فاز ۲).
- تبدیل/ذخیره WebP با ابعاد هدف؛ خطا → عدم بازنویسی فایل معتبر موجود.

### ویدیو (`media.probe`, `media.validate_video`, `media.compress`)
- `probe` با ffprobe: مدت، ابعاد، کدک/جریان‌ها؛ خروجی `{ok: ...}`.
- اعتبارسنجی خروجی: وجود جریان ویدیویی/مدت معتبر/ابعاد قابل قبول؛ خروجی با رزولوشن کمتر از منبع رد
  می‌شود.
- محدودیت‌های ورودی: `trailer_max_mb` (پیش‌فرض 300)، `trailer_max_duration_s` (پیش‌فرض 300).

### نوشتن امن فایل (`integrity.py`)
- `unique_temp_path`: نام موقت یکتا در همان پوشه مقصد.
- `destination_lock`: قفل مقصد برای جلوگیری از نوشتن هم‌زمان.
- `atomic_replace`: جایگزینی اتمیک با مدیریت خطا؛ خطا → `FileReplacementError`.
- `safe_unlink`: حذف فایل موقت/نامعتبر فقط در محدوده مجاز.
- `is_runtime_temp`: تشخیص فایل‌های موقت/در حال دانلود برای صرف‌نظر در ممیزی.

## وضعیت فایل (`media_state.py` — `VERIFIED`)

`classify_media` خروجی `{state, reason, keep_reference, auto_redownload}` می‌دهد:

| حالت | معنی | اقدام پیش‌فرض |
|---|---|---|
| `verified_available` | فایل موجود و در صورت ارائه checksum/اندازه/probe تأییدشده | استفاده؛ بدون دانلود مجدد |
| `missing` | فایل قطعاً وجود ندارد | حفظ ارجاع؛ دانلود مجدد فقط با اقدام صریح |
| `corrupt` | checksum/اندازه/probe ناموفق | حفظ ارجاع؛ تعمیر فقط صریح |
| `disconnected_drive` | ریشه ذخیره‌سازی قطع است | حفظ ارجاع؛ نه حذف، نه دانلود مجدد |
| `temporarily_inaccessible` | خطای دسترسی/قفل (Permission/OSError/WinError 5,32,33) | حفظ ارجاع؛ نه حذف، نه دانلود مجدد |
| `unverified` | فایل هست اما تأیید کامل/پروب انجام نشده | قابل بررسی/تأیید |

- `classify_availability`/`download_action` ترکیب وضعیت فایل و متادیتا/لینک/دانلود را برمی‌گرداند؛
  `classify_download_state` و ثابت‌های `DOWNLOAD_*` (`not_started`, `in_progress`, `interrupted`,
  `failed`, `completed`) حالت‌های دانلود را جدا نگه می‌دارند.
- `run_locked_download` از اجرای هم‌زمان دانلود یک مقصد جلوگیری می‌کند (تست‌شده در `media_state`).

## ممیزی غیرمخرب (`scripts/audit_media_consistency.py` — `VERIFIED`)

- اتصال `mode=ro`؛ بررسی مسیرهای نسبی/نامعتبر/موقت/خالی، یتیم‌ها و فایل‌های مشترک.
- خروجی فاز ۲ روی تولید: `missing_files=1`, `orphans=78`, `shared_file_paths=10,691`,
  `empty=0`, `invalid_paths=0`, `temp=0`, `trailer_duplicate_titles=1`.
- هیچ فایلی حذف/تغییر داده نشد؛ این ابزار فقط گزارش می‌دهد.

## تست‌ها

`test_phase2_native_media.py`, `test_phase2_regressions.py`, `test_phase2_media_audit.py`,
`test_phase2_e2e.py`, `test_phase3_mission_scenario.py` (ffmpeg واقعی)، `test_guard.py`.
در محیط بدون ffmpeg، تست‌های بومی skip می‌شوند. جزئیات در [TEST_RESULTS.md](../qa/TEST_RESULTS.md).

## محدودیت‌ها

- `probe`/`validate_video` وابسته به ffprobe/ffmpeg نصب‌شده هستند؛ نسخه/مسیر از تنظیمات
  `FFMPEG_BIN`/`FFPROBE_BIN` خوانده می‌شود.
- checksum در همه ردیف‌ها موجود نیست؛ تشخیص `corrupt` بدون checksum فقط با probe/اندازه ممکن است.
- یکپارچگی فایل‌های قدیمی پس از انتقال/تغییر دیسک باید دوباره با `classify_media`/ممیزی بررسی شود.
