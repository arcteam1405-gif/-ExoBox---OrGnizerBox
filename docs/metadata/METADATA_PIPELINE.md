# خط لوله متادیتا EXOBOX

## نمودار جریان

```mermaid
flowchart LR
    H["HTML منبع / API TMDB"] --> P["پارسر (f2m/zard/plugin)"]
    P --> R["result dict"]
    R --> D["metadata.derive_fields / enrich_result"]
    R --> A["age_rating.parse_age_rating"]
    R --> W["age_rating.parse_warning_item / extract_content_warnings"]
    D --> C["Store._clean_payload (اعتبارسنجی عددی)"]
    A --> C
    W --> C
    C --> U["Store.upsert_title + add_age_rating + add_warnings"]
    U --> T["titles (ادغام محافظه‌کارانه)"]
    U --> AR["title_age_ratings"]
    U --> CW["content_warnings"]
    U --> CH["sources/versions/links/assets/trailers/people"]
    TM["tmdb.enrich_title"] -. "فقط فیلد خالی" .-> U
```

## قواعد ادغام (`METADATA_FIELD_MATRIX.md` و `store.py` — `VERIFIED`)

- **مقدار موجود معتبر حفظ می‌شود:** پاسخ ناقص/خالی مقدار قبلی را پاک نمی‌کند؛ برای جایگزینی فقط
  مقدار غیرخالی/مجاز استفاده می‌شود.
- **لیست‌ها اجتماع:** ژانر/کشور/زبان/aka/افراد جدید به موجود اضافه می‌شوند (با نرمال‌سازی/یکتایی).
- **پرچم‌ها max:** `has_dub`, `has_hardsub`, `has_sub`, `dual_audio`, `has_1080`, `uncut`,
  `is_animation`, `is_anime`, `is_iranian`, `is_documentary` با `max` ادغام می‌شوند؛ رفرش ناقص
  آن‌ها را صفر نمی‌کند (اصلاح فاز ۲).
- **`completeness` max:** رفرش ناقص درصد کامل بودن را کاهش نمی‌دهد (اصلاح فاز ۳؛ تست
  `test_idempotent_ingestion_three_runs_with_updates_and_rollback`).
- **اعتبارسنجی عددی (`_clean_payload`):** امتیاز IMDb خارج از بازه `(0,10]`، تعداد رأی منفی، مدت
  نامعتبر، درصد خارج بازه و مقادیر غیرعددی حذف/رد می‌شوند؛ `imdb_rating` از آرای سایت/TMDB جدا
  می‌ماند (اصلاح فاز ۲).
- **ژانر/کشور/زبان:** `metadata.normalize_genre`, `normalize_genres`, `normalize_countries`,
  `is_iranian_countries`, `extract_genres_from_text`، `derive_fields`؛ ژانر/کشور فقط از شواهد
  صفحه/برچسب ابتدایی، نه کل متن منو/فوتر.
- **افراد:** `people.from_cast`, `person_row`, `merge_people`; یکتایی `people.name_en_norm`؛
  نقش‌ها `actor/director/writer` و ترتیب `billing_order`.
- **TMDB:** `tmdb.enrich_title` فقط فیلدهای خالی را پر می‌کند و امتیاز آن در `meta_json.tmdb` می‌ماند،
  نه در `imdb_rating`.

## امتیازدهی و اعتبار

- منبع هر فیلد در `sources`/`meta_json`/جدول‌های شاهد تا حد ممکن حفظ می‌شود؛ برای رده/هشدار،
  جدول شاهد جدا با `source_site`, `source_url`, `evidence`, `manual` وجود دارد.
- **محدودیت شناخته‌شده:** برای آرای IMDb و منبع شمارش فصل/قسمت ستون مستقل وجود ندارد؛ این موضوع
  در `METADATA_FIELD_MATRIX.md` و `KNOWN_ISSUES.md` ثبت شده و بهبود آن در نقشه راه (`PLANNED`) است.

## تست‌ها و شواهد

- تست‌های فاز ۲ (`test_phase2_regressions.py`): اعتبارسنجی عددی، نگاشت TMDB، نگه‌داشت پرچم مستند،
  رده/هشدار، IMDB.
- تست‌های فاز ۳ (`test_phase3_regressions.py`, `test_phase3_extended.py`,
  `test_phase3_mission_scenario.py`): idempotency، completeness، رده/هشدار مؤثر، هویت.
- ممیزی تولید فاز ۱ (dry-run): ۶ امتیاز خارج بازه، ۲۲ مورد دقت مشکوک، ۵٬۲۰۶ ناسازگاری سایت
  (اطلاعاتی)، ۱٬۹۱۹ فیلد مفقود.
- جزئیات فیلدها: `docs/qa/METADATA_FIELD_MATRIX.md`.
