# مدیریت دانلود و حالت‌های دسترسی

## اصل طراحی (`media_state.py` — `VERIFIED` در تست‌ها)

هیچ تابع در `media_state.py` فایل را حذف نمی‌کند، ردیف کاتالوگ را بازنویسی نمی‌کند یا دانلود
خودکار انجام نمی‌دهد. این ماژول فقط **طبقه‌بندی** و **تصمیم** می‌دهد.

### وضعیت فایل (`STATE_*`)
`verified_available`, `missing`, `corrupt`, `disconnected_drive`, `temporarily_inaccessible`,
`unverified`. قواعد کلیدی:
- ریشه درایو قطع/غیرقابل‌دسترس (`root_connected=False`) → `disconnected_drive`؛
  `keep_reference=True`, `auto_redownload=False`.
- فایل نیست → `missing`؛ حفظ ارجاع، بدون دانلود خودکار.
- خطای دسترسی/قفل (WinError 5, 32, 33 یا errno 13/16/26) → `temporarily_inaccessible`.
- checksum/اندازه ناهمخوان یا probe ناموفق → `corrupt`؛ تعمیر فقط با اقدام صریح.
- حالت‌های دانلود جدا: `not_started`, `in_progress`, `interrupted`, `failed`, `completed`
  (`classify_download_state`).
- `classify_availability` ترکیب وضعیت فایل + متادیتا (`metadata_available`/`metadata_missing`) +
  لینک (`link_available`) را برمی‌گرداند. `download_action` تصمیم صریح (مثلاً عدم دانلود در قطع
  درایو/فایل موجود معتبر) می‌دهد.

### هم‌زمانی و قفل (`run_locked_download`, `integrity.py`)
- `run_locked_download` با قفل/کلید مقصد از دانلود هم‌زمان یک فایل جلوگیری می‌کند؛ اگر دانلود در
  جریان باشد، فراخوانی دوم بدون کار تکراری برمی‌گردد.
- `destination_lock` + `atomic_replace` نوشتن امن را تضمین می‌کنند؛ خطای قفل ویندوز →
  `FileReplacementError` و در جریان رسانه به‌صورت وضعیت/خطا مدیریت می‌شود
  (اصلاح فاز ۳: جایگزینی ناموفق موقت دیگر `STATE_MISSING` برنمی‌گرداند بلکه
  `STATE_INACCESSIBLE`/`temporarily_inaccessible`).
- تست‌ها: `test_media_states_version_identity_and_download_guards`,
  `test_locked_download_*` طبق گزارش فاز ۳.

## کاربرد در رسانه

- پیش از هر دانلود تریلر/تصویر، مسیر و وضعیت فایل بررسی می‌شود؛ فایل معتبر موجود دوباره دانلود
  نمی‌شود.
- دانلود ناقص/موقت با `is_runtime_temp`/نام موقت مدیریت و پس از شکست پاک می‌شود.
- محافظ فیلم/قسمت (`http.is_movie_download`, `DownloadRefused`) جدا از این ماژول است و در لایه
  HTTP اعمال می‌شود.

## وضعیت تولید و شکاف‌ها

- ممیزی فاز ۲ به‌صورت غیرمخرب اجرا شد؛ `missing_files=1` و `orphans=78` گزارش شد ولی هیچ
  اقدام خودکاری انجام نشد.
- موتور دانلود جدید (aria2 یا مشابه) جزو محدوده فاز ۳ نبود و به تعویق افتاده است (`DEFERRED`).
- کد Rust مربوط به دانلود/جابه‌جایی کتابخانه بیلد و تست نشده است (`NOT VERIFIED`).

## تست‌ها و دستورها

- تست‌های واحد: `python -m pytest catalog_scraper/tests -q`.
- تست‌های هدفمند حالت‌ها: `test_media_states_version_identity_and_download_guards` و تست‌های
  قفل/جایگزینی در `test_phase2_regressions.py`/`test_phase3_regressions.py`.
- برای بررسی فقط‌خواندنی وضعیت رسانه تولید: `python scripts/audit_media_consistency.py`
  (بدون تغییر داده).
