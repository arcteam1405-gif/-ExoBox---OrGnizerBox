# یکپارچگی پایگاه‌داده EXOBOX

## ۱. یافته‌های تأییدشده

| بررسی | میزبان/هدف | نتیجه | برچسب |
|---|---|---|---|
| بکاپ بومی SQLite | بکاپ `docs/qa/backups/catalog_prod_before_phase1_20261220-100003.sqlite3` | `integrity_check=ok`، `foreign_key_check` بدون خطا | `VERIFIED` (فاز ۱) |
| `foreign_key_check` تولید | snapshot ممیزی فاز ۳ | `0` تخلف | `VERIFIED` |
| یکپارچگی بکاپ | فایل 416,813,056 B، sha256 `b5f715230a5989c2fa417795bf50b8fec11d0e488affba98637743e6cf32cc1a` | سالم | `VERIFIED` (فاز ۱) |
| آزمون‌های ایزوله | DBهای موقت تست‌ها | integrity/FK/rollback پاس | `VERIFIED` (تست‌ها) |
| `PRAGMA integrity_check` زنده تولید | `catalog.sqlite3` دارای WAL فعال | بیش از ۲۲ دقیقه طول کشید و متوقف/ناتمام ماند | `BLOCKED`/`NOT VERIFIED` |

بنابراین سلامت بکاپ و نبود تخلف FK در snapshot فاز ۳ تأیید شده است؛ ولی اجرای کامل
`integrity_check` روی دیتابیس زنده تولید (به‌دلیل WAL/حجم/رقابت) تکمیل نشده و باید روی **بکاپ
تازه/کپی آفلاین** انجام شود.

## ۲. تخلف‌های ساختاری و منطقی

- **فقط ۳ رابطه FK دارد** (`title_people`، `title_age_ratings`، `content_warnings`)؛
  `sources`, `versions`, `links`, `assets`, `trailers`, `subtitles`, `items_state`, `errors`،
  `review_queue` FK ندارند. پس `foreign_key_check=0` یعنی روابط دارای FK سالم‌اند، نه این‌که همه
  ارجاع‌های منطقی سالم‌اند.
- **منابع تکراری/یتیم:** فاز ۱ حدود ۲۲۹ گروه منبع تکراری (بر اساس URL/عنوان) را گزارش کرد که در
  صورت اجرای ادغام، باید `sources.title_id` به‌روزرسانی/ادغام شود.
- **فایل‌های رسانه (فاز ۲):**
  - `missing_files=1` (ارجاع DB بدون فایل روی دیسک)
  - `orphans=78` (فایل روی دیسک بدون ارجاع)
  - `shared_file_paths=10,691` (فایل مشترک؛ شامل ۷۵۶ مسیر مشترک بین عنوان‌ها)
  - `empty=0`، `invalid_paths=0`، `temp=0`
  - `trailer_duplicate_titles=1` (عنوان با بیش از یک تریلر `ok`)
  - `assets`: 43,754 ok از 43,773؛ `trailers`: 2,184 ok از 2,188 دارای فایل (کل 13,859 شامل
    `external_only`/`none`/...)؛ ارجاع یکتا 34,535 در برابر 34,612 فایل روی دیسک.
- **اسکیما:** تولید (schema 4) در برابر کد (schema 5)؛ pilot (schema 3) در برابر manifest (schema 1).
  این ناسازگاری‌ها یکپارچگی «نسخه‌ای» را تهدید می‌کنند تا زمانی که مهاجرت کنترل‌شده انجام شود.
- **داده‌های تاریخی:** ۶ امتیاز خارج از بازه، ۲۲ امتیاز با دقت مشکوک، ۵٬۲۰۶ ناسازگاری سایت
  (اطلاعاتی)، ۱٬۹۱۹ فیلد مفقود، ۷٬۰۴۸ اصلاح پیشنهادی مستند و ۷۷۰ مورد بازبینی.

## ۳. الزامات و روش بررسی امن

1. روی **بکاپ تازه** یا **کپی آفلاین** (بدون WAL فعال) اجرا کنید:
   ```bash
   sqlite3 <path-to-backup-or-copy> "PRAGMA integrity_check; PRAGMA foreign_key_check;"
   ```
   (یا از طریق پایتون `sqlite3` و اتصال فقط‌خواندنی؛ هرگز روی فایل زنده در حال نوشتن اجرا نکنید.)
2. بررسی سریع منطقی روی کپی/تولید فقط‌خواندنی:
   - یتیم‌ها: `SELECT COUNT(*) FROM sources WHERE title_id IS NOT NULL AND title_id NOT IN (SELECT id FROM titles);`
     و به همین ترتیب برای `versions`, `links`, `assets`, `trailers`, `subtitles`, `title_people`.
   - تکراری‌ها: `SELECT site,url,COUNT(*) c FROM sources GROUP BY site,url HAVING c>1;` (طبق UNIQUE
     نباید رخ دهد) و بررسی `versions` بر اساس `(title_id,audio,season)`.
   - رسانه: `scripts/audit_media_consistency.py` (فقط‌خواندنی).
3. هر یافته باید در گزارش/باگ ثبت شود؛ هیچ حذف/تعمیر خودکاری انجام نشود.

## ۴. اقدام‌های اصلاحی پیشنهادی (`PLANNED`، نیازمند تأیید)

- بکاپ تازه + مهاجرت اسکیمای ۴→۵ در پنجره توقف سرویس.
- اجرای `repair_documentary.py`/`repair_ratings.py` با dry-run و سپس اعمال کنترل‌شده.
- بررسی دستی فایل ناموجود/یتیم‌ها و ۷۵۶ مسیر مشترک بین عنوان‌ها؛ تصمیم درباره پاک‌سازی/نگهداری.
- بازبینی ۲۲۹ گروه منبع تکراری پیش از هر ادغام عنوان.
- اجرای `audit_duplicates.py` مجدد پس از اصلاحات برای پایش روند.

## ۵. محدودیت‌ها

- `integrity_check` کامل تولید در این فازها انجام نشده است؛ نمی‌توان گفت دیتابیس زنده کاملاً سالم
  است، فقط بکاپ/کپی‌ها سالم و FK صفر بوده‌اند.
- یکپارچگی معنایی (صحت عنوان/سال/منبع) فقط از طریق ممیزی‌های heuristic قابل برآورد است؛
  صحت ۱۰۰٪ ادعا نمی‌شود.
