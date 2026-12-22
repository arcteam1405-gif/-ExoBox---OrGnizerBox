# روابط پایگاه‌داده EXOBOX

## نمودار ER (اسکیمای ۵)

```mermaid
erDiagram
    titles ||--o{ sources : "title_id (منطقی، بدون FK)"
    titles ||--o{ versions : "title_id (منطقی)"
    versions ||--o{ links : "version_id (منطقی)"
    titles ||--o{ links : "title_id (منطقی)"
    titles ||--o{ assets : "title_id (منطقی)"
    titles ||--o{ trailers : "title_id (منطقی)"
    titles ||--o{ subtitles : "title_id (منطقی)"
    sources ||--o{ versions : "source_id (منطقی)"
    sources ||--o{ subtitles : "source_id (منطقی)"
    people ||--o{ title_people : "person_id CASCADE"
    titles ||--o{ title_people : "title_id CASCADE"
    people ||--o{ assets : "person_id / photo_asset_id (منطقی)"
    titles ||--o{ title_age_ratings : "title_id CASCADE"
    titles ||--o{ content_warnings : "title_id CASCADE"
    items_state }o--|| sites : "site (منطقی)"
    titles ||--o{ review_queue : "title_a/title_b (منطقی)"
    titles ||--o{ errors : "title_id (منطقی)"
```

> فقط سه رابطه دارای FK واقعی و CASCADE هستند: `title_people → titles/people`،
> `title_age_ratings → titles`، `content_warnings → titles`. بقیه روابط در کد (`store.py`) مدیریت
> می‌شوند و SQLite آن‌ها را تضمین نمی‌کند.

## جدول روابط و قواعد یکپارچگی

| والد | فرزند | کلید رابطه | نوع DB | قاعده |
|---|---|---|---|---|
| `titles` | `sources` | `sources.title_id → titles.id` | منطقی | `UNIQUE(site,url)`؛ منبع یتیم ممکن است در داده قدیمی وجود داشته باشد (گزارش فاز ۱: ۲۲۹ گروه منبع تکراری/موارد یتیم با merge). |
| `titles` | `versions` | `versions.title_id` | منطقی | `UNIQUE(title_id,audio,season)`؛ نسخه بدون والد در داده قدیمی ممکن است. |
| `versions` | `links` | `links.version_id` | منطقی | لینک بدون نسخه یا با `version_id` قدیمی پس از ادغام ممکن است؛ `links.title_id` هم برای فیلتر سریع نگه داشته می‌شود. |
| `titles` | `assets` | `assets.title_id` یا `person_id` | منطقی | پوستر/بنر متعلق به عنوان؛ عکس فرد با `person_id`. |
| `titles` | `trailers` | `trailers.title_id` | منطقی | هر عنوان می‌تواند چند تریلر داشته باشد؛ `status='none'` نشان‌دهنده نبود تریلر. |
| `titles` | `subtitles` | `subtitles.title_id` | منطقی | ارجاع به سرویس زیرنویس/فایل محلی. |
| `sources` | `versions`/`subtitles` | `source_id` | منطقی | منشأ نسخه/زیرنویس. |
| `titles`,`people` | `title_people` | هر دو | **FK CASCADE** | حذف عنوان/فرد ردیف‌های نقش را پاک می‌کند. |
| `titles` | `title_age_ratings` | `title_id` | **FK CASCADE** | حذف عنوان شواهد رده را پاک می‌کند. |
| `titles` | `content_warnings` | `title_id` | **FK CASCADE** | حذف عنوان شواهد هشدار را پاک می‌کند. |
| `people` | `assets` | `photo_asset_id` / `person_id` | منطقی | عکس فرد در `assets` با `kind='actor_photo'`. |
| `titles` | `review_queue` | `title_a`,`title_b` | منطقی | صف بازبینی دستی؛ بدون FK. |
| `titles` | `errors` | `errors.title_id` | منطقی | خطای مرتبط با عنوان؛ `title_id` ممکن است خالی باشد. |

## قواعد ادغام (`merge_titles`)

- عنوان مقصد/مبدأ بر اساس `dry_run` بررسی می‌شود؛ روی تولید هرگز خودکار اجرا نشده است.
- منابع/نسخه‌ها/لینک‌ها/رسانه‌ها/افراد/شواهد رده و هشدار به مقصد منتقل و تکراری‌ها طبق کلید
  منطقی/یکتا حذف می‌شوند؛ `titles` مبدأ حذف می‌شود.
- تریلر تکراری در یک عنوان/تبدیل به `status='none'` طبق سیاست `store.py`؛ تست `test_merge_titles_*`
  و `test_merge_titles_dedupe_*` این رفتار را پوشش می‌دهد.
- ادغام ممکن است `links.title_id`/`assets`/`sources` را جابه‌جا کند؛ به همین دلیل قبل از هر ادغام
  باید `foreign_key_check` و ممیزی تکراری‌ها اجرا شود.

## یافته‌های یکپارچگی رابطه‌ای (تولید)

- `PRAGMA foreign_key_check` روی بکاپ فاز ۱: `0` (`VERIFIED`).
- ممیزی فاز ۳ روی تولید: `fk_violations = 0` و تنها هشدارهای منطقی (منبع یتیم/تکراری، فایل یتیم)
  در گزارش‌های جدا ثبت شده‌اند.
- ۱۰٬۶۹۱ مسیر فایل مشترک در `assets`/`trailers` و ۷۸ فایل یتیم رسانه از یافته‌های فاز ۲ هستند؛
  این‌ها تخلف FK نیستند اما نیازمند بررسی هستند ([MEDIA_VALIDATION](../media/MEDIA_VALIDATION.md)).
- `review_queue` در تولید خالی است؛ فیلد `title_a`/`title_b` برای آینده است.

## قواعد حذف

- حذف مستقیم `titles`: فقط با FK CASCADE روی `title_people`، `title_age_ratings` و `content_warnings`؛
  سایر فرزندان یتیم می‌شوند. بنابراین حذف/ادغام مستقیم با SQL مجاز نیست و باید از مسیر کنترل‌شده
  `merge_titles`/اسکریپت با بکاپ استفاده شود.
- حذف فایل‌های رسانه هرگز خودکار نیست؛ `media_state` فقط وضعیت را گزارش می‌کند.
