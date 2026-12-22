# استخراج IMDb در EXOBOX

## منابع و قواعد

| منبع | نحوه استخراج | وضعیت |
|---|---|---|
| Film2Media | از صفحه جزئیات/فیلد IMDb معتبر (شناسه `tt...`/امتیاز موجود در صفحه) | `VERIFIED` در تست‌های پارس/رگرسیون؛ زنده `NOT VERIFIED` |
| ZardFilm | از برچسب/لینک IMDb صفحه در صورت وجود | `VERIFIED` در fixture؛ زنده `NOT VERIFIED` |
| HexDL | `_extract_imdb_rating` در افزونه (اصلاح فاز ۱) | `VERIFIED` با fixture مصنوعی |
| TMDB | امتیاز TMDB در `meta_json.tmdb`، نه `imdb_rating`؛ شناسه IMDb در صورت برگشت API | `VERIFIED` در تست نگاشت فاز ۲ |

## قواعد اعتبارسنجی (`VERIFIED`)

- شناسه IMDb باید قالب معتبر `tt` + رقم داشته باشد (`parsers/common.valid_imdb_id`).
- امتیاز IMDb باید عدد و در بازه `(0, 10]` باشد؛ صفر/منفی/خارج بازه/متن غیرعددی در
  `Store._clean_payload` حذف/رد می‌شود (اصلاح فاز ۲).
- `votes` فقط با مقدار غیرمنفی صحیح معتبر است.
- امتیاز کاربران سایت (`user_rating_pct`, `like_pct`) هرگز به عنوان `imdb_rating` ذخیره نمی‌شود.
- مقایسه/تطبیق امتیاز نمایش‌داده‌شده سایت با مقدار ذخیره‌شده فقط اطلاع‌رسانی است؛ منبع رسمی
  IMDb در دسترس این موتور نیست.

## یافته‌های ممیزی تولید (dry-run فاز ۱)

در `docs/qa/phase1_production_audit_summary.json`:
- `out_of_range = 6` (امتیاز خارج از بازه معتبر)
- `precision_suspects = 22` (دقت/گرد کردن مشکوک)
- `site_mismatch = 5,206` (ناسازگاری مقدار سایت با ذخیره — اطلاعی/قابل بررسی)
- `missing = 1,919` (امتیاز مفقود)
- این یافته‌ها با `scripts/audit_ratings.py` و `scripts/repair_ratings.py` (dry-run پیش‌فرض)
  بررسی/پیشنهاد اصلاح شده‌اند؛ هیچ اصلاحی روی تولید اعمال نشده است.
- جزئیات در [گزارش فاز ۱](../qa/EXOBOX_PHASE_01_REPORT.md).

## تست‌ها

- `test_phase2_regressions.py`: نگاشت امتیاز TMDB به `meta_json.tmdb` (نه `imdb_rating`) و رد
  مقادیر نامعتبر.
- تست‌های `test_phase1_*`/پارسر (طبق گزارش فاز ۱): استخراج IMDb در f2m/zard/HexDL.
- جزئیات نگاشت در `docs/qa/METADATA_FIELD_MATRIX.md`.

## محدودیت‌ها

- ستون جدا برای آرای IMDb و منبع آن وجود ندارد؛ در `titles.votes`/`meta_json` ادغام می‌شود.
  این محدودیت در [KNOWN_ISSUES.md](../qa/KNOWN_ISSUES.md) ثبت شده است.
- داده زنده منابع در این محیط قابل تست نبود؛ صحت سلکتور IMDb پس از تغییرات سایت باید روی IP ایران
  بازبینی شود.
- ۵٬۲۰۶ ناسازگاری سایت ممکن است شامل داده تاریخی باشد؛ اصلاح خودکار انجام نمی‌شود.
