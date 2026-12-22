# پوستر، بنر و عکس افراد

## اندازه‌ها و تبدیل (`media.py` — `VERIFIED` در تست‌های بومی)

| نوع (`assets.kind`) | ابعاد هدف | نسبت/کاربرد | خروجی |
|---|---|---|---|
| `poster` | 600×900 | پوستر عمودی | WebP کیفیت 80، method 4 |
| `banner` | 1280×720 | تصویر افقی/پس‌زمینه | WebP کیفیت 80، method 4 |
| `actor_photo` | 300×450 | عکس بازیگر/عوامل | WebP کیفیت 80، method 4 |

- ورودی می‌تواند JPEG/PNG/WebP/... باشد؛ با Pillow باز، اعتبارسنجی و به RGB/WebP تبدیل می‌شود.
- ابعاد ورودی حفظ نسبت/برش/تغییر اندازه طبق `validate_image`/`fetch_image`؛ جزئیات دقیق الگوریتم در
  `media.py` است.
- خروجی در `<catalog>/media/posters/`, `media/banners/`, `media/people/` با مسیر نسبی در
  `assets.file_path` ذخیره می‌شود.

## اعتبارسنجی و رد فایل نامعتبر

`validate_image` این موارد را رد می‌کند (`VERIFIED` تست‌ها):
- محتوای HTML/صفحه خطا با پسوند تصویر (تشخیص با باز کردن واقعی توسط PIL)
- فایل خالی/خراب/ناقص
- placeholderهای خیلی کوچک (کمتر از ۸×۸؛ اصلاح فاز ۲)
- فایل‌های غیرتصویری و پاسخ‌های ناقص

رفتار در شکست: `upsert_asset` با `status` ناموفق/`error_kind` ثبت می‌شود؛ تصویر معتبر قبلی
بازنویسی/حذف نمی‌شود؛ فایل موقت پاک می‌شود.

## جایگزینی امن

از `integrity.unique_temp_path` + `destination_lock` + `atomic_replace` استفاده می‌شود؛ در ویندوز
قفل هم‌زمان فایل می‌تواند WinError 32/5 بدهد که به `FileReplacementError` تبدیل و مدیریت می‌شود.
مسیر مقصد فقط داخل پوشه مجاز است (`_invalid_ref_reason` در ممیزی و بررسی‌های مسیر).

## متادیتای ثبت‌شده

`assets`: `id, kind, title_id, person_id, source_url, file_path, width, height, format, bytes,
sha256, status, error, error_kind, updated_at`. `sha256` برای تأیید/اعتبارسنجی فایل و
`bytes`/`width`/`height` برای گزارش‌گیری رسانه‌ای.

## یافته‌های ممیزی تولید (فاز ۲)

- `assets`: 43,773 ردیف؛ 43,754 با وضعیت ok؛ ارجاع یکتا 34,535؛
  `missing_files=1` (ارجاع بدون فایل)، `orphans=78` (فایل بدون ارجاع)، `empty=0`،
  `invalid_paths=0`، `shared_file_paths=10,691` (فایل مشترک؛ ۷۵۶ مسیر بین عنوان‌ها).
- هیچ فایل یتیم/ناموجود در این فازها حذف یا تعمیر نشد.

## تست‌ها

- `test_phase2_regressions.py`، `test_invalid_artwork_is_rejected`, تست‌های رد placeholder/HTML/خراب،
  ذخیره/بازخوانی WebP (نام دقیق توابع در `REGRESSION_TESTS.md`/فایل تست).
- `test_phase2_regressions.py`: رفتار جایگزینی/رسانه نامعتبر/قفل مقصد.
- `test_phase2_media_audit.py`: ممیزی یتیم/ناموجود/مشترک.

## محدودیت‌ها

- استخراج تصویر از منابع به تغییر ساختار سایت وابسته است؛ تست زنده `NOT VERIFIED`.
- فایل‌های مشترک بین عنوان‌ها ممکن است ناشی از یک پوستر/عکس مشترک باشند؛ حذف/تفکیک نیازمند تصمیم
  کاربر است.
- بیلد و آزمون Rust انجام شد. نمایش و تعامل در WebView2 همچنان `NOT VERIFIED` است.
