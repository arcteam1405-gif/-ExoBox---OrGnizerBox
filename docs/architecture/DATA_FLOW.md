# جریان داده در EXOBOX

این سند جریان‌های اصلی را با دیاگرام‌های Mermaid و اشاره به توابع واقعی نشان می‌دهد.

## ۱. گردش کامل ورود کاتالوگ (Catalog Ingestion)

```mermaid
sequenceDiagram
    participant CLI as cli.py / Runner
    participant DISC as discovery.py
    participant HTTP as http.py + auth.py
    participant PARSE as parsers (f2m/zard)
    participant RUN as runner.py
    participant META as metadata.py/tmdb.py
    participant STORE as store.py
    participant MEDIA as media.py

    CLI->>DISC: seed(sitemap/listing) → queue_urls(items_state)
    loop هر دسته صف
        CLI->>STORE: claim/next URL (lease)
        CLI->>HTTP: get(detail URL)
        HTTP-->>CLI: HTML یا خطا (451/429/بلاک/timeout)
        CLI->>PARSE: parse_detail(html)
        PARSE-->>RUN: result (title, versions, links, assets, ...)
        RUN->>META: enrich_result(result)
        RUN->>RUN: _persist_rows داخل Store.transaction
        RUN->>STORE: find_title / upsert_title
        STORE-->>RUN: title_id پایدار
        RUN->>STORE: upsert versions/links/assets/trailers/subtitles/people
        RUN->>STORE: mark item parsed/failed/duplicate
    end
    RUN->>MEDIA: fetch_image / fetch_trailer برای pendingها
    MEDIA-->>RUN: نتیجه اعتبارسنجی
    RUN->>STORE: upsert_asset / upsert_trailer با وضعیت نهایی
    RUN->>STORE: export_jsonl / export_manifest + report/INTEGRATION
```

- نقطه شروع: `Runner.run_all` در `catalog_scraper/runner.py`؛ حالت موازی در `pipeline.run_parallel`
  (یک worker برای هر منبع + pool تصویر/تریلر + worker TMDB).
- صف در `items_state` با وضعیت‌های `discovered`/`parsed`/`failed`/`duplicate`، `attempts` و `lease_until`.
- ذخیره هر آیتم در یک تراکنش (`runner._persist` → `_persist_rows`) انجام می‌شود؛ خطا کل آیتم را rollback می‌کند.

## ۲. جریان خط لوله متادیتا

```mermaid
flowchart TD
    HTML["HTML منبع / پاسخ TMDB"] --> P1["parsers/common.py + f2m.py/zard.py"]
    P1 --> R["result dict"]
    R --> E["metadata.enrich_result: ژانر/کشور/زبان/انیمه/مستند/پرچم‌ها"]
    R --> A["age_rating.parse_age_rating + parse_warning_item"]
    R --> S["Runner._persist_rows"]
    E --> S
    A --> S
    S --> ID["title_id / find_title / _conflicting_ids"]
    ID --> T["titles upsert (فیلدهای خالی حفظ، لیست‌ها اجتماع، پرچم‌ها max)"]
    S --> AR["title_age_ratings (شاهد هر منبع)"]
    S --> CW["content_warnings (شاهد هر منبع)"]
    S --> SRC["sources/versions/links/subtitles"]
    S --> PP["people + title_people"]
    TMDB["tmdb.enrich_title"] -.->|"فقط فیلدهای خالی"| T
```

- `metadata.enrich_result` فیلدهای مشتق مثل `is_documentary`, `is_animation`, `is_anime`, `is_iranian`
  و پرچم‌های دوبله/زیرنویس را از ژانر/متن/کشور استخراج می‌کند.
- `store._clean_payload` مقادیر عددی را اعتبارسنجی می‌کند (امتیاز `0 < r <= 10`، votes، runtime، درصد).
- `tmdb.enrich_title` فقط فیلدهای خالی را پر می‌کند و امتیاز TMDB را در `meta_json.tmdb` می‌گذارد، نه `imdb_rating`.

## ۳. جریان پردازش رسانه

```mermaid
flowchart LR
    ASSET["assets pending (poster/banner/actor_photo)"] --> IMG["media.fetch_image"]
    IMG --> VAL["PIL: validate_image / WebP"]
    VAL --> ATOMIC["unique_temp_path → atomic_replace"]
    ATOMIC --> DISK["catalog/media/{posters,banners,people}"]
    TR["trailers pending (direct)"] --> DL["http.download با محافظ فیلم"]
    DL --> PROBE["media.probe(ffprobe)"]
    PROBE --> COMP["media.compress: حفظ رزولوشن + CRF/bitrate cap"]
    COMP --> VOUT["validate_video(ffprobe) → atomic_replace"]
    VOUT --> TDISK["catalog/media/trailers"]
    EXT["trailer kind=youtube/aparat/embed"] --> EXTONLY["external_only (بدون دانلود)"]
```

جزئیات بیشتر: [خط لوله رسانه](../media/MEDIA_PIPELINE.md) و [پردازش تریلر](../media/TRAILER_PROCESSING.md).

## ۴. جریان هویت و ادغام

```mermaid
flowchart TD
    IN["آیتم ورودی"] --> NORM["title_norm + year + type"]
    NORM --> FIND["Store.find_title"]
    FIND -->|"IMDb/TMDB یکسان + نوع/سال سازگار"| EXIST["عنوان موجود"]
    FIND -->|"نام نرمال + سال + نوع"| EXIST
    FIND -->|"سال نامشخص + فقط یک کاندید"| EXIST
    FIND -->|"ID متعارض / نوع متفاوت / remake"| NEW["عنوان جدید یا صف بازبینی"]
    EXIST --> MERGE["ادغام: حفظ مقدار موجود، aka، max پرچم‌ها، منابع جدا"]
    NEW --> STORE["ذخیره"]
    MERGE --> STORE
```

## ۵. جریان جست‌وجو و مدیریت (Python Store)

```mermaid
flowchart LR
    Q["پارامترهای search_titles"] --> N["normalize_search_text/compact (ی/ک/ارقام/ZWNJ)"]
    N --> SQL["WHERE پویا + JOIN/EXISTS برای ژانر/منبع/هشدار/رسانه"]
    SQL --> CNT["COUNT برای total/pages"]
    SQL --> ROWS["SELECT با sort پایدار + LIMIT/OFFSET"]
    CNT --> OUT["{items,total,page,pages}"]
    ROWS --> OUT
```

- ایندکس‌ها در `store.py` (خطوط حدود ۴۹۵–۵۰۲) برای IMDb/TMDB/مستند/رده/نسخه/منبع/لینک/زیرنویس.
- `missing_field` و وضعیت هشدار `unknown/missing` به‌صورت زیرپرس‌وجوی `NOT EXISTS` پیاده شده‌اند.
- `q` فارسی/انگلیسی از `exo_norm(...) LIKE` استفاده می‌کند؛ این بخش هنوز full scan است (بنچمارک).

## ۶. جریان خطا و گزارش

```mermaid
flowchart TD
    OP["عملیات (fetch/parse/persist/media)"] --> OK{"موفق؟"}
    OK -->|"بله"| LOGOK["log_operation(status=ok) + به‌روزرسانی جدول/فایل"]
    OK -->|"خیر"| CLASS["classify_error(message,status)"]
    CLASS --> TEMP["temporary: requeue تا max_item_attempts"]
    CLASS --> PERM["permanent: failed"]
    CLASS --> GEO["451 GeoBlocked: توقف فقط همان منبع"]
    TEMP --> ERR["errors table + log_operation(failed)"]
    PERM --> ERR
    GEO --> ERR
    ERR --> QA["qa.build_report / errors_list"]
```

- `utils.log_operation` خط ساخت‌یافته با فیلدهای `ts, op, source, title_id, version_id, asset,
  status, retry, error_category, outcome, details` می‌سازد و `sanitize_sensitive` را اعمال می‌کند.
- `errors` جدول خطاهای باز/حل‌شده با `kind`/`stage`/`status` است؛ `catalog_errors`/`catalog_errors_retry`
  در Rust و `record_error`/`resolve_error` در Store آن را مدیریت می‌کنند.

## ۷. جریان دسترسی و ذخیره‌سازی

```mermaid
stateDiagram-v2
    [*] --> unverified: فایل وجود دارد
    [*] --> missing: فایل نیست
    [*] --> disconnected_drive: ریشه درایو قطع است
    unverified --> verified_available: checksum/probe موفق
    unverified --> corrupt: checksum/probe ناموفق
    missing --> disconnected_drive: درایو قطع شد
    missing --> temporarily_inaccessible: PermissionError/OSError/قفل
    timeout --> temporarily_inaccessible
    temporarily_inaccessible --> verified_available: اتصال مجدد/رفع قفل + تأیید
    corrupt --> corrupt: فقط تعمیر صریح
    disconnected_drive --> verified_available: اتصال مجدد + تأیید
    temporarily_inaccessible --> missing: تأیید نبود فایل پس از رفع دسترسی
```

جزئیات حالت‌ها و تصمیم دانلود در [مدیریت دانلود](../media/DOWNLOAD_MANAGEMENT.md) و
[مدیریت ذخیره‌سازی](../media/STORAGE_MANAGEMENT.md).
