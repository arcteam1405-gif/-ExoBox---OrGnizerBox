
========== BEGIN FILE: architecture\ARCHITECTURE_DECISIONS.md ==========

# تصمیم‌های معماری EXOBOX

قالب هر تصمیم: شناسه، تاریخ (بر اساس شواهد)، زمینه، تصمیم، دلیل، جایگزین‌های ردشده، وضعیت و پیامدها.
تصمیم‌های تاریخی لپ‌تاپ/ریشه با برچسب `REPORTED` و تصمیم‌های فازهای اخیر با شواهد تست/گزارش آمده‌اند.

## ADR-001 — یک پایگاه‌داده SQLite برای کاتالوگ با WAL
- **تاریخ:** پیاده‌سازی اولیه (قبل از ۲۰۲۶-۱۲-۲۰، `REPORTED` در `ARCHITECTURE.md`/`README.md` ریشه).
- **زمینه:** کاتالوگ آفلاین باید قابل حمل، سریع و تک‌فایلی باشد و با چند worker هم‌زمان کار کند.
- **تصمیم:** `catalog/catalog.sqlite3` (یا `storage_dir` تنظیم‌شده) با `journal_mode=WAL`،
  `busy_timeout=30000`، `synchronous=NORMAL` و `foreign_keys=ON`؛ پایگاه‌داده کتابخانه برنامه
  `cinematec.db` جداست.
- **دلیل:** سادگی پشتیبان‌گیری/انتقال، پشتیبانی FTS5، تراکنش‌های ACID.
- **جایگزین‌ها:** چند دیتابیس جدا برای هر منبع یا سرور مرکزی — رد شد (پیچیدگی و خارج از محدوده).
- **وضعیت:** `VERIFIED` در اسکیما و تست‌ها.
- **پیامدها:** همه استعلام‌ها و ایندکس‌ها باید برای حجم ~۱۶k+ عنوان بهینه شوند؛ مهاجرت اسکیما باید
  تراکنشی باشد.

## ADR-002 — شناسه کانونیکال پایدار و ادغام شواهد‌محور
- **تاریخ:** فاز ۳ (۲۰۲۶-۱۲-۲۰)، `VERIFIED`.
- **زمینه:** یک اثر ممکن است از چند سایت، با عنوان فارسی/انگلیسی متفاوت، دوبله/زیرنویس، فصل‌ها و
  کیفیت‌های مختلف بیاید.
- **تصمیم:** `Store.title_id` = `stable_id("title", title_en_norm or "unknown", year or 0, type)`;
  `find_title` با IMDb/TMDB معتبر، نام نرمال + سال + نوع، سال نامشخص فقط با کاندید یکتا؛ تعارض
  شناسه/نوع/remake → جدا یا صف بازبینی. حقوق فرزندان (منابع/نسخه/لینک/رسانه) جدا نگه داشته می‌شوند.
- **دلیل:** جلوگیری از ادغام اشتباه و حفظ روابط قانونی؛ ثبات در ورود مکرر.
- **جایگزین‌ها:** ادغام بر اساس شباهت نام (رد؛ خطر ادغام remake/فیلم-سریال)، شناسه خارجی به‌عنوان
  کلید اصلی (رد؛ بین سایت‌ها ناقص/متعارض است).
- **وضعیت:** `VERIFIED` با `test_phase3_regressions.py::test_identity_*` و `test_merge_titles_*`.
- **پیامدها:** ممیزی dry-run و ادغام دستی کنترل‌شده لازم است؛ `review_queue` برای موارد مشکوک.

## ADR-003 — جداسازی منابع/نسخه‌ها/لینک‌ها
- **تاریخ:** معماری اولیه کاتالوگ (`REPORTED` + `VERIFIED` در اسکیما/تست).
- **تصمیم:** سلسله‌مراتب `titles → sources/versions → links`؛ نسخه با `(title_id, audio, season)`
  یکتا (UNIQUE) و کیفیت‌ها روی لینک‌ها؛ صدا فقط `hardsub` و `dubbed_dual`؛ کیفیت لینک فقط ۴۸۰/۷۲۰؛
  ۱۰۸۰ فقط پرچم `has_1080`.
- **دلیل:** جلوگیری از تکرار نسخه/عنوان و حفظ تنوع‌های واقعی؛ محافظت از پهنای باند/فضا.
- **وضعیت:** `VERIFIED` در اسکیما و تست‌های ورود/نسخه.
- **پیامدها:** تغییر سیاست کیفیت نیازمند مهاجرت CHECK/داده است.

## ADR-004 — متادیتای شواهد‌محور و بدون اولویت جهانی منبع
- **تاریخ:** فاز ۲ (۲۰۲۶-۱۲-۲۰)، `VERIFIED` (پایتون).
- **تصمیم:** هر منبع شاهد جدا برای رده سنی/هشدار دارد؛ رکورد دستی اولویت دارد؛ مقدار خالی/نامعتبر
  داده معتبر را پاک نمی‌کند؛ لیست‌ها اجتماع؛ پرچم‌ها `max`؛ TMDB فقط فیلدهای خالی و امتیازش در
  `meta_json.tmdb` (نه `imdb_rating`).
- **دلیل:** منابع متفاوت متناقض/ناقص‌اند؛ اختصاص یک منبع به‌عنوان «درست» باعث حذف داده معتبر می‌شود.
- **وضعیت:** `VERIFIED` (`METADATA_FIELD_MATRIX.md`, تست‌های phase2).
- **پیامدها:** مصالحه‌ها (ادغام هشدار/رده) در `effective_*` و مستندات ثبت شده‌اند؛ پرووننس آرای IMDb
  و منبع شمارش فصل/قسمت همچنان محدودیت است.

## ADR-005 — رسانه نسبی، اعتبارسنجی واقعی و جایگزینی اتمیک
- **تاریخ:** فاز ۲ و ۳ (۲۰۲۶-۱۲-۲۰)، `VERIFIED`.
- **تصمیم:** مسیر نسبی در DB؛ تصویر با PIL و WebP؛ ویدیو با ffprobe/ffmpeg؛ فایل موقت یکتا +
  `destination_lock` + `atomic_replace`؛ فایل معتبر موجود بازنویسی/دانلود مجدد نشود؛ رسانه نامعتبر
  جایگزین معتبر را خراب نکند.
- **دلیل:** قابل حمل بودن پوشه `catalog`، مقاومت در برابر HTML/فایل خراب و قفل WinError 32.
- **وضعیت:** `VERIFIED` با تست‌های بومی/رگرسیون.
- **پیامدها:** وابستگی به ffmpeg/ffprobe و رفتار درست با قفل‌ها؛ فایل‌های یتیم/مشترک تولیدی نیازمند
  بررسی دستی است.

## ADR-006 — فشرده‌سازی تریلر با حفظ رزولوشن
- **تاریخ:** ۲۰۲۶-۱۲-۲۰ (به‌روزرسانی پس از فاز ۲)، `VERIFIED`.
- **زمینه:** سیاست قبلی رزولوشن ۷۲۰p را کوچک می‌کرد؛ کاربر خواست ۷۲۰p حفظ شود و حجم با بیت‌ریت کم شود.
- **تصمیم:** حفظ ابعاد منبع؛ CRF 30 + `preset medium` + سقف بیت‌ریت وابسته به رزولوشن (۴۸۰p: 900،
  ۷۲۰p: 1600، ۱۰۸۰p: 2800، بالاتر: 4500 kbps)؛ تلاش دوم CRF 32 بدون صدا با همان رزولوشن؛ رد خروجی
  با رزولوشن کمتر از منبع؛ تریلرهای قدیمی بازفشرده نمی‌شوند.
- **دلیل:** تعادل کیفیت/حجم و تحقق نیاز کاربر.
- **وضعیت:** `VERIFIED` با تست‌های بومی `test_native_compress_keeps_720p_and_lowers_bitrate` و
  `test_native_fetch_trailer_keeps_720p_and_reduces_size`.
- **پیامدها:** تریلرهای قدیمی تولید حجم قدیمی خود را دارند تا تصمیم بعدی.

## ADR-007 — اسکرپر پایتون + پل Tauri/Rust به‌جای بازنویسی کامل
- **تاریخ:** فاز ۳/۴ قدیمی (`REPORTED` در `ARCHITECTURE.md`/`CHANGELOG.md`).
- **تصمیم:** موتور کاتالوگ در `catalog_scraper/` پایتون می‌ماند و برنامه Rust فرمان‌های کاتالوگ را با
  اجرای CLI/خواندن فایل وضعیت و همگام‌سازی با `cinematec.db` انجام می‌دهد؛ UI React جدا از موتور است.
- **دلیل:** سرعت توسعه پارسرها/کپچا در پایتون و استفاده از اکوسیستم موجود؛ جلوگیری از دوباره‌نویسی.
- **وضعیت:** `PARTIALLY VERIFIED` (پایتون کامل تست‌شده؛ Rust بیلد نشده).
- **پیامدها:** هم‌سانی قراردادها/فایل‌های خروجی مهم است؛ فرمان‌های Rust باید جدا تست شوند.

## ADR-008 — ممیزی تکراری غیرمخرب و ادغام فقط دستی/کپی
- **تاریخ:** فاز ۳ (۲۰۲۶-۱۲-20)، `VERIFIED` در تست‌ها؛ روی تولید فقط dry-run.
- **تصمیم:** `scripts/audit_duplicates.py` فقط `mode=ro`؛ طبقه‌بندی شواهد‌محور؛ ادغام با
  `Store.merge_titles(..., dry_run=...)` روی کپی/بکاپ و بازبینی انسانی.
- **دلیل:** ریسک بالای ادغام اشتباه در داده تاریخی ۱۶k؛ نیاز به شفافیت شواهد.
- **وضعیت:** `VERIFIED`؛ ۱۷٬۷۶۸ کاندید روی تولید گزارش شد، هیچ ادغامی اعمال نشد.
- **پیامدها:** نیاز به صف بازبینی انسانی؛ الگوریتم ممیزی heuristic است و باید با بازخورد بهتر شود.

## ADR-009 — حالت‌های صریح دسترسی/دانلود بدون حذف خودکار
- **تاریخ:** فاز ۳ (۲۰۲۶-۱۲-۲۰)، `VERIFIED`.
- **تصمیم:** `media_state.py` حالت‌های `verified_available/missing/corrupt/disconnected_drive/
  temporarily_inaccessible/unverified` و حالت‌های دانلود جدا؛ در قطع درایو/قفل، ارجاع حفظ و
  `auto_redownload=False`؛ خرابی فقط تعمیر صریح؛ دانلود هم‌زمان با قفل مقصد یک بار.
- **دلیل:** جلوگیری از حذف داده کاربر به‌خاطر نوسان درایو/قفل ویندوز و دانلود تکراری.
- **وضعیت:** `VERIFIED` با تست‌های `test_media_states_version_identity_and_download_guards` و
  `test_locked_download_*`.
- **پیامدها:** موتور دانلود آینده باید از همین قرارداد `classify_availability`/`download_action` تبعیت کند.

## ADR-010 — لاگ ساخت‌یافته و پاک‌سازی داده حساس
- **تاریخ:** فاز ۳ (۲۰۲۶-۱۲-۲۰)، `VERIFIED`.
- **تصمیم:** `utils.log_operation` برای رخدادهای کلیدی (fetch_item, persist_title, image_fetch,
  trailer_fetch) با فیلدهای استاندارد و `sanitize_sensitive`.
- **دلیل:** عیب‌یابی عملیاتی و جلوگیری از افشای توکن/گذرواژه.
- **وضعیت:** `VERIFIED` تست‌های `test_structured_operation_log_fields_and_secret_redaction` و
  `test_persist_and_media_failures_emit_structured_logs`.
- **پیامدها:** هر عملیات جدید باید از همین قالب استفاده کند.

## ADR-011 — ایندکس‌های هدفمند فاز ۳ و پذیرش محدودیت جست‌وجوی فارسی
- **تاریخ:** فاز ۳ (۲۰۲۶-۱۲-۲۰)، `VERIFIED` با بنچمارک.
- **تصمیم:** افزودن ایندکس‌های `idx_titles_imdb`, `idx_titles_tmdb`, `idx_titles_documentary`,
  `idx_titles_age_status`, `idx_versions_title`, `idx_sources_title`, `idx_links_title`,
  `idx_subtitles_title` (و ایندکس‌های phase2/3 در `store._migrate`)؛ جست‌وجوی متنی نرمال‌شده فعلاً
  full scan باقی می‌ماند.
- **دلیل:** اندازه‌گیری واقعی بهبود بزرگ فیلتر ترکیبی/آمار/جست‌وجوی انگلیسی را نشان داد؛ تغییر
  نرمال‌سازی فارسی برای سرعت، ریسک صحت Unicode داشت.
- **وضعیت:** `VERIFIED` (`bench_phase3.json`)؛ بهینه‌سازی بیشتر `PLANNED`.
- **پیامدها:** macOS/Windows query plan برای جست‌وجوی متنی بهبود نمی‌یابد تا FTS/ستون نرمال‌شده اضافه شود.

## ADR-012 — مستندسازی و اعتبارسنجی خودکار به‌عنوان بخش اجباری تغییرات
- **تاریخ:** فاز ۴ (۲۰۲۶-۱۲-۲۰)، `VERIFIED` پس از اجرای اعتبارسنجی.
- **تصمیم:** ساختار ثابت `docs/`، برچسب‌های شواهد، `BUG_REGISTER` با شناسه `EXO-BUG-NNNN`،
  `scripts/validate_docs.py` و به‌روزرسانی اجباری پس از هر تغییر معنادار.
- **دلیل:** جلوگیری از دانش شفاهی و امکان ادامه کار توسط عامل/توسعه‌دهنده جدید.
- **وضعیت:** اعتبارسنجی در `docs/qa/DOCUMENTATION_AUDIT.md`.
- **پیامدها:** هر تغییر آینده باید مستندات مرتبط و صف وظایف را هم به‌روز کند.

========== END FILE: ARCHITECTURE_DECISIONS.md ==========

========== BEGIN FILE: architecture\DATA_FLOW.md ==========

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
        RUN->>STORE: find_title + _persist_rows (transaction)
        STORE-->>RUN: title_id پایدار
        RUN->>STORE: upsert versions/links/assets/trailers/subtitles/people
        RUN->>STORE: mark item parsed/failed/duplicate
    end
    RUN->>MEDIA: fetch_image / fetch_trailer برای pendingها
    MEDIA->>STORE: upsert_asset / upsert_trailer با وضعیت نهایی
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
    R --> S["store._persist_rows"]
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

========== END FILE: DATA_FLOW.md ==========

========== BEGIN FILE: architecture\DEPENDENCIES.md ==========

# وابستگی‌های پروژه

## ۱. محیط سیستمی (رایانه اصلی — `VERIFIED`)

| ابزار | نسخه/وضعیت | استفاده |
|---|---|---|
| Windows | `MINGW64_NT-10.0-26300` / PowerShell | میزبان اصلی |
| Python | `3.13.14` | موتور کاتالوگ و تست‌ها |
| Node.js | `v26.13.0` | Vite/tsx/tsc و اسکریپت‌ها |
| npm | همراه Node | نصب و اجرای اسکریپت‌های package |
| ffmpeg / ffprobe | `9.0.2-full_build` (winget) | اعتبارسنجی و فشرده‌سازی تریلر |
| Rust / Cargo | **نصب نیست** (`cargo: command not found`، `rustc: command not found`) | بیلد/TEST دسکتاپ `BLOCKED` |
| Git | وجود ندارد (`fatal: not a git repository`) | بازبینی diff رسمی ممکن نیست |
| SQLite | از طریق کتابخانه استاندارد `sqlite3` پایتون و `sqlx` Rust | پایگاه‌داده کاتالوگ/برنامه |

## ۲. وابستگی‌های پایتون

فایل `catalog_scraper/requirements.txt` (مقادیر نسخه از فایل):

- `requests`
- `beautifulsoup4`
- `lxml`
- `PyYAML`
- `Pillow`
- `jdatetime`

وابستگی‌های تست/ابزار: `pytest` (محیط اجرا دارد)؛ کتابخانه استاندارد `sqlite3`, `logging`, `ast`,
`threading`, `subprocess`, `tempfile`, `hashlib` و غیره.

## ۳. وابستگی‌های Node/فرانت‌اند (`package.json`)

- **dependencies:** `react ^19.0.1`, `react-dom ^19.0.1`, `vite ^8.3.0`,
  `@vitejs/plugin-react ^6.1.1`, `@tailwindcss/vite ^4.3.3`, `tailwindcss ^4.3.3`,
  `@tauri-apps/api ^2.9.0`, `lucide-react ^0.546.0`, `motion ^12.23.24`, `express ^4.21.2`,
  `tsx ^4.21.0`, `dotenv ^17.2.3`, `@google/genai ^2.4.0`.
- **devDependencies:** `@tauri-apps/cli ^2.9.0`, `typescript ^7.0.2`, `@types/node ^22.14.0`,
  `@types/react ^19.3.0`, `@types/react-dom ^19.3.0`, `@types/express ^4.17.21`,
  `esbuild ^0.25.0`, `autoprefixer ^10.4.21`.
- قفل وابستگی‌ها: `package-lock.json` موجود است.
- اسکریپت‌های مهم: `dev`/`dev:web`/`vite:dev`, `build`/`build:web` (Vite)، `lint` (`tsc --noEmit`),
  `desktop:dev`/`desktop:build` (Tauri)، `desktop:icons`.

## ۴. وابستگی‌های Rust (`src-tauri/Cargo.toml`)

- Tauri `2` با ویژگی‌های `protocol-asset`, `tray-icon`؛ افزونه‌ها: `tauri-plugin-dialog 2`,
  `tauri-plugin-fs 2`, `tauri-plugin-global-shortcut 2`, `tauri-plugin-autostart 2`.
- `serde 1` (+derive), `serde_json 1`, `tokio 1` (rt-multi-thread, macros, fs, io-util, time, sync, process).
- `sqlx 0.8` با `runtime-tokio`, `sqlite`.
- `jwalk 0.8`, `scraper 0.21`, `reqwest 0.12` (json, rustls-tls, stream), `sysinfo 0.33`,
  `regex 1`, `sha2 0.10`, `thiserror 2`, `uuid 1` (v4), `base64 0.22`.
- build-dependency: `tauri-build 2`؛ `Cargo.lock` موجود است؛ `rust-version = "1.77.2"`.

## ۵. سرویس‌های بیرونی و دسترسی شبکه

| سرویس | آدرس/تنظیم | وضعیت |
|---|---|---|
| Film2Media | `https://www.rayanvand.top` (aliasها در `sites.yaml`) | تست زنده ورود/کپچا `NOT VERIFIED` |
| ZardFilm | `https://zardfilm.in` | از IP غیرایرانی HTTP 451؛ تست زنده `NOT VERIFIED` |
| TMDB | از طریق پراکسی/کلید محلی (`TMDB_API_KEY`، `tmdb_proxy`) | تست با mock/تست‌های واحد؛ تماس زنده در این فازها `NOT VERIFIED` |
| HexDL | افزونه نصب‌شده در AppData / `scripts/plugins/hexdl_documentary.py` | HTML واقعی در دسترس نبود؛ fixture مصنوعی |
| ffmpeg/ffprobe | باینری‌های محلی PATH/`FFMPEG_BIN`/`FFPROBE_BIN` | `VERIFIED` روی رایانه اصلی |

## ۶. محدودیت‌ها و نکات امنیتی وابستگی‌ها

- بیلد Rust در نبود `cargo`/`rustc` و زنجیره لینک ویندوز ممکن نیست؛ حتی `npx tauri build` نیازمند
  همین ابزارهاست (`desktop:build`).
- برخی کتابخانه‌ها بدون نسخه دقیق در `requirements.txt` ذکر شده‌اند؛ برای بازتولید کامل محیط بهتر است
  نسخه‌های نصب‌شده ثبت شوند (`UNKNOWN` از فایل نسخه‌ها).
- `catalog_scraper/.env.example` و `config.py` مقادیر پیش‌فرض شبیه اعتبارنامه F2M دارند؛ مقادیر واقعی
  نباید در مستندات/مخزن عمومی قرار گیرند. `.gitignore` فایل‌های `.env*` (به‌جز `.env.example`) را
  مستثنا می‌کند؛ چرخش اعتبارنامه و حذف پیش‌فرض‌ها توصیه می‌شود.
- `@google/genai` و متغیرهای `.env.example` ریشه برای بخش وب/AI Studio هستند؛ در موتور کاتالوگ
  استفاده نمی‌شوند (`INFERRED` از ساختار پروژه).

========== END FILE: DEPENDENCIES.md ==========

========== BEGIN FILE: architecture\MODULE_REFERENCE.md ==========

# مرجع ماژول‌های پروژه EXOBOX

این مرجع بر اساس کد فعلی و فهرست AST/فایل‌ها نوشته شده است. برای هر ماژول پایتون مسیر نسبی، هدف،
مسئولیت‌ها، کلاس‌ها/توابع مهم، ورودی/خروجی، وابستگی‌ها، دسترسی‌ها، خطا، تست‌ها و محدودیت‌ها آمده است.
بیلد Rust ممکن نبوده؛ بنابراین ماژول‌های Rust «بازبینی کد» هستند (`NOT VERIFIED` در اجرا).

## ۱. بسته `catalog_scraper/`

### `catalog_scraper/__main__.py`
- هدف: ورود اجرای ماژول با `python -m catalog_scraper` → `cli.main`.
- ورودی/خروجی: آرگومان‌های خط فرمان/خروج کنسول. وابستگی: `cli`. تست: `test_cli.py` (اگر موجود).
- خطا: از `cli.main` تبعیت می‌کند.

### `catalog_scraper/cli.py`
- هدف: تفسیر آرگومان‌ها، بارگذاری تنظیمات، انتخاب فاز و اجرای Runner/Store/QA.
- مسئولیت‌ها: فازهای `preflight`, `login`, `pilot`, `run-all`, `incremental`, `report`, `matchtest`,
  `storage`, `lookup`, `plugins`, `refresh` و گزینه‌های `--metadata-only`, `--captcha-mode` و ...؛
  `setup_logging`, `_matchtest`.
- ورودی/خروجی: CLI → JSON/متن خروجی + فایل‌های catalog/state. وابستگی: `config`, `runner`, `store`,
  `qa`, `plugins`, `utils`. DB: از طریق Store/Runner. FS: لاگ/خروجی. شبکه: غیرمستقیم.
- خطا: `ConfigError` → کد ۲؛ خطاهای اجرا با لاگ. تست: تست‌های CLI/e2e.

### `catalog_scraper/config.py`
- هدف: بارگذاری `.env` + `sites.yaml` + overrideهای CLI در `Settings`.
- کلاس‌ها: `ConfigError`, `SiteConfig` (`absolute`, `canonical`), `Settings` (`db_path`, `catalog`,
  `state`, `describe`, `from_env` و ...).
- ورودی: متغیرهای محیطی، `sites.yaml`، آرگومان‌ها. خروجی: شیء `Settings`. دسترسی: FS (خواندن yaml/env)،
  بدون DB/شبکه. خطا: مقادیر نامعتبر → `ConfigError` یا پیش‌فرض.
- محدودیت/امنیت: مقادیر پیش‌فرض شبیه اعتبارنامه F2M در سورس؛ از افشا در مستندات خودداری شد.

### `catalog_scraper/http.py`
- هدف: کلاینت HTTP مشترک با تأخیر تصادفی، تلاش مجدد، پراکسی، مدیریت سشن/کپچا و محافظ دانلود فیلم.
- توابع/کلاس‌ها: `is_movie_download`, `DownloadRefused`, `classify_http_error`, `classify_error`,
  `Fetcher`/`HttpClient` (طبق کد؛ نام دقیق در ماژول)، متدهای `get`, `download` با محدودیت نوع/حجم.
- ورودی: URL/هدر/کوکی؛ خروجی: متن/بایت + وضعیت. وابستگی: `requests`, `config`, `utils`, `auth`.
- خطا: `DownloadRefused` برای فیلم/قسمت؛ GeoBlock (451)/429/403/404 با کلاس خطا. تست: `test_guard.py`,
  `test_http.py`/`test_http_retry.py`, `test_451*`.

### `catalog_scraper/auth.py`
- هدف: ورود F2M، مدیریت کپچا (حالت محلی/دستی/بازکردن مرورگر/اعلان ویندوز)، ذخیره/بارگذاری کوکی.
- ورودی: تنظیمات و فایل‌های state؛ خروجی: کوکی/نشست یا `LoginError`. FS: `state/cookies_*.json`
  (حساس، خارج از مستندات). شبکه: فقط دامنه منبع. تست: `test_auth_captcha.py`, `test_auth_login.py`
  (بر اساس نام تست‌های موجود). محدودیت: تست زنده ورود انجام نشده؛ کپچا در محیط خودکار قابل دور زدن نیست.

### `catalog_scraper/discovery.py`
- هدف: کشف URLهای آیتم‌ها از sitemap/لیستینگ/صفحه‌بندی و افزودن به صف.
- توابع مهم: `discover_site`/`seed_site`/`enqueue_urls` (نام دقیق توابع در ماژول)؛ استفاده از
  `SiteConfig.item_path_regex`, `skip_path_regex`, `listing_pages`, `pagination`, `sitemap_url`.
- ورودی: SiteConfig + Fetcher؛ خروجی: URLهای کاندید/تغییر `items_state`. DB: `enqueue_url`, `next_url`.
  شبکه: بله. خطا: خطای منبع لاگ/شمارش می‌شود. تست: `test_discovery*.py`, `test_zard_*`.

### `catalog_scraper/parsers/common.py`
- هدف: توابع مشترک پاک‌سازی متن/نرمال‌سازی فارسی/استخراج سال، IMDb، کیفیت و ... .
- توابع: `clean_text`, `unify_persian`, `normalize_search_text`, `title_norm`, `year_norm`, `to_int`,
  `extract_imdb`, `extract_quality` و کمکی‌های دیگر (طبق کد و تست‌ها).
- ورودی: متن/HTML؛ خروجی: مقدار نرمال/`None`. بدون DB/FS/شبکه. تست: `test_normalize*.py`, `test_regressions.py`.

### `catalog_scraper/parsers/f2m.py`
- هدف: پارس صفحات Film2Media (لیستینگ/جزئیات/لینک/نسخه/رسانه/متادیتا/امتیاز).
- توابع مهم (طبق کد و SELECTORS): `parse_detail`, `parse_listing`/`parse_search` (نام‌ها در کد)،
  استخراج `title_fa`, `title_en`, `year`, `imdb_id`, `imdb_rating`, `genres`, `countries`, `languages`,
  `versions`, `links`, `assets`, `trailers`, `subtitles`, `story`, `director`, `cast` (در صورت وجود).
- ورودی: HTML جزئیات + URL؛ خروجی: dict نتیجه. وابستگی: `common`, `bs4/lxml`. شبکه/DB: ندارد.
- خطا: صفحه نامعتبر → نتیجه ناقص/خطای پارس کنترل‌شده. تست: `test_f2m_parse.py` (و fixtureها).
- محدودیت: نام افراد/بازیگران در HTML F2M موجود نیست (طبق `SELECTORS.md`).

### `catalog_scraper/parsers/zard.py`
- هدف: پارس ZardFilm (ساختار `.zh`/`.zn`، لینک‌های دانلود با gateway، برچسب‌های فارسی/انگلیسی، فصل/قسمت).
- ورودی: HTML جزئیات/لیست؛ خروجی: dict نتیجه. خطا: سخت‌گیری برای ساختار زرد؛ صفحه نامرتبط → `None`/ناقص.
- تست: `test_zard_parse.py::test_detail_basics`, `test_cast_dedupe`, fixtures `zard_*`.
- محدودیت: سایت از IP غیرایرانی 451 می‌دهد؛ نمونه زنده در دسترس نبود؛ کیفیت 1080 در fixture دیده شده
  و به پرچم `has_1080` نگاشت می‌شود.

### `catalog_scraper/store.py`
- هدف: قلب پایگاه‌داده؛ تعریف اسکیما `SCHEMA_VERSION=5`، `Store`، مهاجرت، upsert، هویت/ادغام،
  جست‌وجو، آمار، صف، خطاها، گزارش ذخیره‌سازی، خروجی.
- کلاس‌ها/توابع مهم: `Store.__init__`, `_migrate`, `_schema_*`, `_clean_payload`, `connect`,
  `close`, `find_title`, `_conflicting_ids`, `upsert_title`, `_persist_rows`, `insert_*`/`upsert_*`,
  `search_titles`, `title_detail`, `stats`, `rebuild_counts`, `record_error`, `resolve_error`,
  `enqueue_url`, `claim_next`, `log_operation`-companions, `merge_titles`, `list_titles`,
  `storage_report`, `export_jsonl`, `export_manifest`, `v_catalog`.
- ورودی: `Settings`, payloadها/پارامترها؛ خروجی: ردیف‌ها/JSON/فایل. DB: SQLite WAL+FTS5.
  FS: دیتابیس و فایل خروجی/رسانه. شبکه: ندارد.
- خطا: تراکنش با rollback؛ نسخه جدیدتر دیتابیس رد می‌شود؛ `ValueError` برای ورودی نامعتبر/نوع نامعتبر.
- تست: بخش بزرگی از ۲۱۶ تست، از جمله `test_phase2_regressions.py`, `test_phase3_regressions.py`,
  `test_phase3_extended.py`, `test_phase3_mission_scenario.py`.

### `catalog_scraper/runner.py`
- هدف: هماهنگ‌کننده اجرای کامل / pilot / incremental / refresh / صف / رسانه / خروجی.
- مسئولیت‌ها: `Runner.__init__`, `preflight`, `login_all`, `run_all`, `process_item`,
  `refresh_title`, `process_pending_images`, `process_pending_trailers`, ذخیره نتیجه، ساخت
  `manifest.json`/`report.json`/`INTEGRATION.md`/`catalog.jsonl`.
- ورودی: Settings/queues؛ خروجی: فایل‌های کاتالوگ + DB. وابستگی: همه ماژول‌های موتور.
- خطا: هر آیتم/منبع جدا؛ `completeness` با max حفظ می‌شود. تست: e2e/phase tests.

### `catalog_scraper/pipeline.py`
- هدف: اجرای موازی امن: worker هر منبع، صف‌های رسانه/TMDB، توقف تمیز، توقف منبع مسدود (451).
- توابع/کلاس‌ها: `run_parallel` و workerهای داخلی (طبق کد). ورودی: Runner/Settings؛ خروجی: خلاصه اجرا.
- DB: از طریق Store (اتصال جداگانه هر worker/قفل). خطا: `GeoBlocked`/`SourceBlocked` فقط منبع را
  متوقف می‌کند. تست: `test_parallel_pipeline.py`, `test_451*`.

### `catalog_scraper/metadata.py`
- هدف: غنی‌سازی و استخراج متادیتا از نتیجه پارس/HTML/TMDB؛ `enrich_result`, `derive_fields`-مانند.
- مسئولیت‌ها: ژانر/کشور/زبان، انیمیشن/انیمه/ایرانی، مستند (`is_documentary`), پرچم‌های دوبله/زیرنویس،
  ادغام ایمن. ورودی: dict خام/HTML؛ خروجی: dict اصلاح‌شده. FS/DB/شبکه: ندارد.
- خطا: مقاوم به ورودی خالی. تست: `test_metadata*.py`, `test_documentary.py`, `test_phase3_*`.

### `catalog_scraper/age_rating.py`
- هدف: استخراج/نرمال‌سازی رده سنی و هشدارهای محتوا (`parse_age_rating`, `parse_warning_item`,
  `effective_age_rating`, `effective_warnings`, `normalize_warning_status/severity` و ...).
- ورودی: متن/جدول منبع؛ خروجی: dict/مقدار استاندارد. بدون DB/FS/شبکه. خطا: ناشناخته → `unknown`/`missing`.
- تست: `test_phase2_regressions.py` (بخش‌های rating/warnings), `test_phase3_*`.

### `catalog_scraper/people.py`
- هدف: نرمال‌سازی و تطبیق افراد (کارگردان/بازیگر) و جلوگیری از تکرار نقش‌ها؛ `name_en_norm`, upsert.
- ورودی: لیست افراد؛ خروجی: رکوردهای `people`/`title_people`. DB: بله. تست: `test_cast_dedupe` و
  تست‌های people/metadata.

### `catalog_scraper/tmdb.py`
- هدف: غنی‌سازی اختیاری TMDB از طریق API با کلید/پراکسی محلی؛ فقط فیلدهای خالی.
- خطا: خطای HTTP/کلید → نادیده/لاگ. شبکه: بله (proxy). DB: ندارد. تست: `test_tmdb*.py`.
- محدودیت: امتیاز TMDB هرگز `imdb_rating` را عوض نمی‌کند؛ تماس زنده تست نشده است.

### `catalog_scraper/media.py`
- هدف: دریافت/اعتبارسنجی/تبدیل پوستر، بنر، عکس افراد و تریلر؛ `fetch_image`, `validate_image`,
  `probe`, `validate_video`, `compress_video`/`compress_trailer`, `fetch_trailer`.
- ورودی: URL/مسیر/تنظیمات؛ خروجی: فایل WebP/MP4 + وضعیت. FS: `catalog/media/...`؛ شبکه: بله؛
  وابستگی: Pillow، ffmpeg/ffprobe، `http`, `integrity`, `media_state`.
- خطا: تصویر نامعتبر/HTML/placeholder → رد؛ تریلر نامعتبر → حفظ قبلی. تست: `test_phase2_native_media.py`,
  `test_media*.py`.

### `catalog_scraper/media_state.py`
- هدف: قواعد صریح دسترسی فایل و دانلود (بدون حذف/بازنویسی خودکار).
- ثابت‌ها/توابع: `STATE_*`, `ALL_STATES`, `STATE_METADATA_*`, `DOWNLOAD_*`, `version_identity`,
  `root_connected`, `classify_media`, `classify_availability`, `download_action`, `run_locked_download`,
  `availability_report` (طبق کد).
- ورودی: مسیر/ریشه/پروب/هش؛ خروجی: dict وضعیت/اقدام. FS: آمار/هش فایل. DB/شبکه: ندارد.
- تست: `test_media_states_version_identity_and_download_guards`, تست‌های phase3.

### `catalog_scraper/integrity.py`
- هدف: نوشتن امن فایل: `FileReplacementError`, `destination_lock`, `unique_temp_path`, `atomic_replace`,
  اعتبارسنجی مسیر مقصد/منبع.
- خطا: `FileReplacementError` هنگام قفل/خطای جایگزینی. FS: بله. تست: `test_phase2_regressions.py`
  (locked destination), تست‌های native.

### `catalog_scraper/plugins.py`
- هدف: بارگذاری امن افزونه‌های اسکرپر (`.py`, `.yaml`, `.yml`, `.json`), اعتبارسنجی، تبدیل به `LoadedPlugin`.
- ورودی: `plugins_dir`/تنظیمات؛ خروجی: فهرست/پارسر. FS: خواندن افزونه‌ها. خطا: افزونه نامعتبر با
  وضعیت خطا در گزارش. تست: `test_plugins.py`.

### `catalog_scraper/qa.py`
- هدف: گزارش کیفیت (`build_report`): آمار، پوشش، خطاها، سالم بودن، خروجی JSON/متن.
- ورودی: Store/Settings؛ خروجی: dict/فایل. DB: خواندن. FS: خروجی گزارش. خطا: مقاوم به جدول‌های خالی.
- تست: تست‌های `test_qa*.py`/e2e.

### `catalog_scraper/matchdoc.py`
- هدف: تطبیق/جست‌وجو در متن‌های مستند/توضیحات (`match_doc`/کمکی‌های جست‌وجو طبق کد) و کمک به
  طبقه‌بندی/بازیابی.
- ورودی: متن/پرس‌وجو؛ خروجی: امتیاز/تطبیق. بدون DB/FS/شبکه. تست: `test_matchdoc*.py`.

### `catalog_scraper/utils.py`
- هدف: ابزارهای مشترک: `stable_id`, `log_operation`, `sanitize_sensitive`, لاگ‌گیری، زمان/متن.
- ورودی: مقادیر؛ خروجی: UUIDv5 پایدار/خط لاگ JSONL/متن پاک. FS: فقط از طریق logger. تست: تست‌های
  utils/log (در `test_phase3_extended.py` و ...).

### `catalog_scraper/sites.yaml` / `.env.example` / مستندات همراه
- `sites.yaml`: تعریف f2m و zard (base, aliases, login/profile, listing, pagination, regexها,
  `gateway_quality`, `requires_iran_ip`, sitemap, counters).
- `.env.example`: الگوی تنظیمات محیطی؛ دارای مقادیر پیش‌فرض حساس (در مستندات تکرار نشد).
- `SELECTORS.md`, `SCRAPER_PLUGIN_GUIDE.md`, `README.md`: حقایق سلکتورها و راهنمای افزونه/CLI.

## ۲. اسکریپت‌های `scripts/`

| فایل | هدف | DB/FS/شبکه | وضعیت/تست |
|---|---|---|---|
| `audit_duplicates.py` | ممیزی فقط‌خواندنی تکراری‌ها؛ خروجی JSON/گزارش | DB `ro`, FS | `VERIFIED`؛ تست phase3 |
| `audit_media_consistency.py` | ممیزی فایل‌های رسانه در برابر DB | DB/FS | `VERIFIED` روی تولید (گزارش فاز ۲) |
| `audit_ratings.py` | ممیزی خارج از بازه/دقت/ناسازگاری امتیاز IMDb | DB `ro`/FS | `VERIFIED` (گزارش فاز ۱) |
| `repair_ratings.py` | تعمیر کنترل‌شده رده/امتیاز با dry-run پیش‌فرض | DB (فقط با اعمال صریح)/FS | `VERIFIED` dry-run؛ اعمال روی تولید نشده |
| `repair_documentary.py` | تعمیر `is_documentary` با شواهد و صف بازبینی | DB/FS | `VERIFIED` dry-run؛ اعمال نشده |
| `merge_catalog_dbs.py` | مرج کنترل‌شده پایگاه‌داده‌های کاتالوگ | DB/FS | `VERIFIED` در تست‌ها؛ روی تولید نه |
| `bench_phase3.py` | بنچمارک ایزوله ۱۶k با/بدون ایندکس | DB موقت/FS | `VERIFIED` (`bench_phase3.json`) |
| `plugins/hexdl_documentary.py` | افزونه واردات دستی HexDL | DB/FS | `VERIFIED` با fixture مصنوعی |
| `validate_docs.py` | اعتبارسنجی مستندات (فاز ۴) | FS/AST/DB موقت | `VERIFIED` پس از اجرا |
| اسکریپت‌های debug/discover/probe | ابزارهای یک‌بارمصرف کشف/عیب‌یابی | متغیر (شبکه/FS) | `NOT VERIFIED` در این فازها |

## ۳. ماژول‌های Rust (`src-tauri/src/`)

| مسیر | هدف/مسئولیت | وضعیت |
|---|---|---|
| `main.rs`, `lib.rs` | ورود، ساخت وضعیت، ثبت `invoke_handler` و فرمان‌ها | بیلد `BLOCKED` |
| `state.rs`, `models.rs` | وضعیت برنامه/مدل‌های داده و ترجمه خطا | بررسی کد |
| `db/mod.rs` | اتصال SQLx به `cinematec.db`، اسکیمای کتابخانه/جدول‌ها | بررسی کد |
| `commands/catalog.rs` | وضعیت/اجرا/همگام‌سازی کاتالوگ با موتور پایتون، خواندن گزارش/خطا، retry خطا | بررسی کد |
| `commands/media.rs` | مدیریت آیتم‌های کتابخانه، اسکن/جست‌وجو/پخش/جزئیات | بررسی کد |
| `commands/film2media.rs` | پل قدیمی F2M دسکتاپ (`f2m_*`) و اجرای اسکرپر | بررسی کد |
| `commands/local_assets.rs` | پوستر/بنر محلی، دریافت TMDB، فیلتر `looks_kids` (خط ۲۷۵) | کد فاز ۲؛ بیلد نشده |
| `commands/drives.rs`, `mover.rs` | شناسایی درایو، اسکن/جابجایی امن فایل‌ها با checksum | بررسی کد |
| `commands/settings.rs` | خواندن/نوشتن تنظیمات برنامه | بررسی کد |
| `commands/extension.rs`, `plugins.rs`, `tmdb.rs` | افزونه مرورگر، پلاگین‌ها، TMDB | بررسی کد |
| `commands/*` دیگر | طبق فهرست پوشه `src-tauri/src/commands/` (~۲۴ ماژول) | بررسی کد |
| `backend_tests.rs` | تست‌های واحد Rust (اجرا نشده) | `NOT VERIFIED` |

جزئیات معماری Rust در `TAURI_RUST_BACKEND.md` ریشه پروژه و [معماری سیستم](SYSTEM_ARCHITECTURE.md) است.

## ۴. فرانت‌اند و ابزارها

- `src/`: اجزای React/TS؛ نقطه شروع `index.html` → `src/main.tsx`/`src/App.tsx` (طبق پروژه Vite)؛
  فقط `npx tsc --noEmit` پاس شده و رفتار تعاملی تست نشده است.
- `server.ts`: سرور Express برای اجرای وب/توسعه با Vite middleware و APIهای کمکی.
- `scraper/film2media/`: پیاده‌سازی قدیمی پایتون F2M (UUIDv5، کپچا، خروجی JSON)؛ موتور جدید جایگزین
  عملکردی آن است (`REPORTED`).
- `extension/`: افزونه مرورگر برای گرفتن/واردات؛ در این فازها تست نشده است (`NOT VERIFIED`).

========== END FILE: MODULE_REFERENCE.md ==========

========== BEGIN FILE: architecture\PROJECT_STRUCTURE.md ==========

# ساختار پروژه EXOBOX

مسیر ریشه در رایانه اصلی: `G:\ExoBox\exobox apps 2\orgnizerbox` (بدون Git). درخت زیر از فایل‌های
واقعی همین مسیر استخراج شده است.

```text
.
├── README.md                     # معرفی کلی و دستورهای سریع (ریشه)
├── ARCHITECTURE.md               # معماری قدیمی/کلی برنامه و کاتالوگ
├── CHANGELOG.md                  # تاریخچه قدیمی فازهای ۱ تا ۱۶ (REPORTED)
├── DESKTOP.md                    # مستندات دسکتاپ، بیلد و فرمان‌ها
├── TAURI_RUST_BACKEND.md         # معماری بک‌اند Rust/Tauri
├── package.json / package-lock.json
├── tsconfig.json / vite.config.ts / index.html
├── server.ts                     # سرور توسعه/وب Express
├── metadata.json
├── .env.example                  # نمونه متغیرهای محیطی وب (بدون مقدار واقعی)
├── src/                          # رابط React/TypeScript
├── src-tauri/                    # برنامه Tauri/Rust
│   ├── Cargo.toml / Cargo.lock / build.rs / tauri.conf.json
│   ├── capabilities/default.json
│   ├── icons/
│   └── src/
│       ├── main.rs, lib.rs       # نقطه ورود و ثبت invoke_handler
│       ├── state.rs, models.rs, fsutil.rs
│       ├── backend_tests.rs      # تست‌های Rust (اجرا نشده)
│       ├── db/mod.rs
│       └── commands/             # catalog, media, film2media, local_assets, drives, mover, ...
├── catalog_scraper/              # موتور کاتالوگ پایتون (اصلی)
│   ├── __main__.py, cli.py       # نقطه ورود CLI
│   ├── config.py, sites.yaml     # پیکربندی و تعریف منابع
│   ├── http.py, auth.py          # HTTP، کپچا/ورود، تشخیص بلاک/451
│   ├── discovery.py              # sitemap/لیست‌ها/صف
│   ├── parsers/                  # common.py, f2m.py, zard.py
│   ├── store.py                  # اسکیما ۵، upsert، هویت/ادغام، جست‌وجو، مهاجرت
│   ├── runner.py                 # چرخه کامل، ذخیره اتمیک، صف، رسانه، خروجی
│   ├── pipeline.py               # اجرای موازی workerها و workers رسانه
│   ├── metadata.py, age_rating.py, people.py, tmdb.py
│   ├── media.py, media_state.py, integrity.py
│   ├── plugins.py                # افزونه‌های اسکرپر
│   ├── qa.py, matchdoc.py, utils.py
│   ├── requirements.txt
│   ├── README.md, SELECTORS.md, SCRAPER_PLUGIN_GUIDE.md, SCRAPER_PLUGIN_LOCK.md
│   ├── .env.example              # الگوی تنظیمات (دارای مقادیر پیش‌فرض حساس؛ در مستندات تکرار نشد)
│   └── tests/                    # تست‌های pytest + fixtures
├── scripts/                      # ابزارهای مهندسی و یک‌بارمصرف
│   ├── audit_duplicates.py, bench_phase3.py, audit_media_consistency.py
│   ├── audit_ratings.py, repair_ratings.py, repair_documentary.py
│   ├── merge_catalog_dbs.py, validate_docs.py (فاز ۴)
│   ├── plugins/hexdl_documentary.py
│   └── debug/discover/inspect/probe scripts
├── scraper/                      # اسکرپر قدیمی Film2Media (دستی/قدیمی)
├── extension/                    # افزونه مرورگر
├── installer/                    # نصب‌کننده‌های ساخته‌شده
├── catalog/                      # خروجی pilot داخل پروژه (اسکیمای ۳، ۵ عنوان)
├── state/                        # وضعیت/کوکی/آخرین اجرا (حساس؛ محتوای آن در مستندات نیست)
├── dist/                         # خروجی build وب
├── public/
├── docs/                         # مستندات دائمی فاز ۴ و گزارش‌های QA
│   ├── README.md                 # فهرست مرکزی
│   ├── project/, architecture/, database/, scrapers/, metadata/, media/, development/, qa/, history/, handover/
│   └── qa/backups/               # بکاپ‌های SQLite و پلاگین اصلی
└── node_modules/
```

## نکات مهم ساختار

- **دیتابیس تولید داخل پروژه نیست:** در `D:\DOWNBOX\data\catalog.sqlite3` قرار دارد و با
  `settings.json`/`storage_dir` برنامه به آن اشاره می‌شود. `catalog/catalog.sqlite3` فقط پایگاه‌داده
  pilot قدیمی (۵ عنوان) است.
- **افزونه نصب‌شده HexDL:** نسخه اجرایی در AppData برنامه
  (`%APPDATA%\com.cinematec.organizer\scrapers\hexdl_documentary (1).py`) قرار دارد؛ کپی قابل ردیابی
  پروژه `scripts/plugins/hexdl_documentary.py` است. نسخه اصلی در `docs/qa/backups/` بکاپ شده است.
- **فایل‌های حساس:** `state/cookies_*.json`، `state/last_run.json` و `.env` احتمالی نباید وارد مستندات
  یا مخزن عمومی شوند؛ `.gitignore` الگوهای `.env*` (به‌جز `.env.example`) را نادیده می‌گیرد.
- **تست‌ها و fixtures:** `catalog_scraper/tests/fixtures/` شامل HTML واقعی/مصنوعی برای f2m، zard و
  پلاگین‌هاست. تست‌های بومی به `ffmpeg`/`ffprobe` و برخی تست‌ها به ویندوز وابسته‌اند.

========== END FILE: PROJECT_STRUCTURE.md ==========

========== BEGIN FILE: architecture\SYSTEM_ARCHITECTURE.md ==========

# معماری سیستم EXOBOX

این سند معماری **پیاده‌سازی‌شده** را از **معماری برنامه‌ریزی‌شده/تأییدنشده** جدا می‌کند.
منبع: سورس فعلی، `ARCHITECTURE.md`/`DESKTOP.md`/`TAURI_RUST_BACKEND.md` ریشه، و گزارش‌های QA.

## نمای کلی (پیاده‌سازی‌شده)

```mermaid
flowchart LR
    subgraph Sources["منابع خارجی"]
        F2M["Film2Media / rayanvand.top"]
        ZARD["ZardFilm / zardfilm.in"]
        PLUG["افزونه‌های اسکرپر (Python/YAML/JSON)"]
        TMDB["TMDB (از طریق پراکسی محلی)"]
    end

    subgraph Desktop["برنامه دسکتاپ Tauri v2 (Rust + React)"]
        UI["رابط React/Vite"]
        TAURI["src-tauri فرمان‌های Rust"]
        APPDB["cinematec.db (کتابخانه/دانلود/اسکن)"]
        UI --> TAURI
        TAURI --> APPDB
    end

    subgraph Engine["موتور کاتالوگ پایتون (catalog_scraper)"]
        CLI["cli.py / Runner"]
        PIPE["pipeline.py (worker هر منبع + رسانه)"]
        DISC["discovery.py"]
        AUTH["auth.py + http.py"]
        PARSE["parsers/f2m.py, zard.py, common.py"]
        STORE["store.py (SQLite schema 5, WAL, FTS5)"]
        META["metadata.py, age_rating.py, people.py, tmdb.py"]
        MEDIA["media.py, media_state.py, integrity.py"]
        QA["qa.py, matchdoc.py"]
        CLI --> PIPE
        PIPE --> DISC
        PIPE --> AUTH
        PIPE --> PARSE
        PIPE --> STORE
        PIPE --> META
        PIPE --> MEDIA
        CLI --> QA
    end

    F2M --> AUTH
    ZARD --> AUTH
    PLUG --> PARSE
    AUTH --> PARSE
    PARSE --> META
    META --> STORE
    MEDIA --> STORE
    STORE --> CATDB[("catalog.sqlite3 (SQLite WAL)")]
    STORE --> MEDIAFILES["catalog/media/{posters,banners,people,trailers}"]
    TMDB --> META
    TAURI <-->|"فراخوانی CLI / وضعیت فایل / خواندن کاتالوگ"| Engine
    TAURI --> CATDB
    STORE --> EXPORT["catalog.jsonl, manifest.json, report.json, INTEGRATION.md"]
```

> نکته: جهت پیکان `TAURI <--> Engine` رابطه منطقی است؛ طبق `src-tauri/src/commands/catalog.rs` برنامه
> وضعیت را از فایل‌ها می‌خواند و موتور پایتون را اجرا/همگام می‌کند و کاتالوگ را در `cinematec.db` آینه می‌کند.
> جزئیات پیاده‌سازی Rust به‌دلیل نبود `cargo` فقط از کد خوانده شده است (`NOT VERIFIED` برای بیلد).

## اجزای اجرایی

| جزء | مسیر | ورودی/خروجی | وضعیت |
|---|---|---|---|
| رابط کاربری | `src/` (React/Vite) | تعامل کاربر با فرمان‌های Tauri | `PARTIALLY VERIFIED` (`tsc` پاس؛ تست UI نشده) |
| بک‌اند دسکتاپ | `src-tauri/src/` | `#[tauri::command]`ها، SQLite/SQLx، فایل/درایو | `PARTIALLY VERIFIED` (کد موجود؛ بیلد `BLOCKED`) |
| موتور کاتالوگ | `catalog_scraper/` | CLI/کتابخانه؛ SQLite + فایل‌های رسانه + JSON/گزارش | `VERIFIED` در تست‌های ایزوله |
| اسکریپت‌های عملیاتی | `scripts/` | ممیزی/تعمیر/بنچمارک/مرج/کشف | `VERIFIED` در تست‌های مرتبط؛ dry-run روی تولید |
| اسکرپر قدیمی | `scraper/film2media/` | فقط دستی/قدیمی (طبق `ARCHITECTURE.md`) | `REPORTED`؛ موتور اصلی `catalog_scraper` است |
| افزونه مرورگر | `extension/` | پل مرورگر/فرمان‌های extension | `NOT VERIFIED` در این فازها |
| نصب‌کننده | `installer/`, `src-tauri/tauri.conf.json` | نصب ویندوز | `REPORTED` (بیلد فعلی `BLOCKED`) |

## نقطه‌های ورود (Entry Points)

- **برنامه دسکتاپ:** `src-tauri/src/main.rs` → `src-tauri/src/lib.rs::run` (ثبت فرمان‌ها در `invoke_handler`)،
  رابط در `src/` و `server.ts`/`vite.config.ts` برای توسعه وب.
- **موتور پایتون:** `python -m catalog_scraper ...` → `catalog_scraper/__main__.py` → `cli.py::main`.
- **اسکریپت‌ها:** `python scripts/<name>.py --help`؛ نمونه‌های کلیدی: `audit_duplicates.py`,
  `audit_media_consistency.py`, `bench_phase3.py`, `repair_ratings.py`, `repair_documentary.py`, `merge_catalog_dbs.py`.
- **اعتبارسنجی مستندات:** `python scripts/validate_docs.py`.

## مرزهای معماری و قواعد

1. **یک پایگاه‌داده کاتالوگ:** `catalog.sqlite3` در `settings.db_path`؛ مسیر پیش‌فرض `catalog/` پروژه یا
   `storage_dir` تنظیم‌شده در برنامه (تولید: `D:\DOWNBOX\data`). `ARCHITECTURE.md` ریشه نیز توضیح می‌دهد
   که پایگاه‌داده کتابخانه برنامه `cinematec.db` جداست.
2. **دیتابیس کتابخانه برنامه:** `cinematec.db` در AppData شامل `media_items`، `f2m_items`، `actors`،
   `seasons`، `storage_drives` و ... است و کاتالوگ اسکرپر نیست (`PRIMARY_COMPUTER_RECOVERY.md`).
3. **جداسازی منابع:** هر منبع یک worker/صف دارد؛ خرابی یک منبع (از جمله 451) منبع دیگر را متوقف نمی‌کند
   (`pipeline.py`, `test_451_pauses_only_affected_source_and_other_source_continues`).
4. **ایمنی دانلود:** `http.is_movie_download`/`DownloadRefused` از دانلود فیلم/قسمت جلوگیری می‌کند؛
   `media.py` فقط تصویر و تریلر کوتاه می‌گیرد.
5. **ذخیره‌سازی قابل جابه‌جایی:** مسیرهای رسانه نسبی‌اند؛ فایل‌ها با قفل مقصد و جایگزینی اتمیک نوشته می‌شوند.
6. **تولید فقط‌خواندنی:** ابزارهای مهندسی روی دیتابیس تولید `mode=ro` می‌گیرند؛ هیچ اصلاح خودکاری اعمال نمی‌شود.

## معماری برنامه‌ریزی‌شده / تأییدنشده

- بیلد و تست کامل Rust/Tauri و نصب‌کننده روی کامپیوتر اصلی (`BLOCKED`).
- تست تعاملی UI مدیریتی و اتصال کامل `search_titles` پیشرفته به UI (`NOT VERIFIED`).
- موتور دانلود جدید و توزیع چند-هاردی کاتالوگ (`DEFERRED`).
- مهاجرت تولید به اسکیمای ۵ و تعمیر داده تاریخی (`PLANNED`، نیازمند تأیید).

========== END FILE: SYSTEM_ARCHITECTURE.md ==========

========== BEGIN FILE: database\DATABASE_BACKUP_AND_RESTORE.md ==========

# پشتیبان‌گیری و بازیابی پایگاه‌داده EXOBOX

## ۱. بکاپ‌های موجود (شواهد)

| بکاپ | مسیر | اندازه | بررسی | برچسب |
|---|---|---|---|---|
| بکاپ پیش از فاز ۱ (تولید) | `docs/qa/backups/catalog-pre-phase1-20261220-100003.sqlite3` | 416,813,056 B | `integrity_check=ok`، FK=0، sha256 `b5f715230a5989c2fa417795bf50b8fec11d0e488affba98637743e6cf32cc1a` | `VERIFIED` |
| بکاپ سیستمی تولید | `D:\DOWNBOX\data\catalog.sqlite3.bak-20261219` | ~402 MB | موجود؛ بررسی مستقل در این فاز انجام نشد | `REPORTED`/`UNKNOWN` |
| بکاپ افزونه اصلی HexDL | `docs/qa/backups/` | — | بکاپ نسخه اصلی افزونه قبل از اصلاح | `VERIFIED` (گزارش فاز ۱) |
| بکاپ‌های ۵ عنوانی pilot | `catalog/backups/` (طبق `PRIMARY_COMPUTER_RECOVERY.md`) | کوچک | مربوط به pilot | `VERIFIED` وجود |

## ۲. روش صحیح بکاپ (SQLite بومی — `VERIFIED` در فاز ۱)

در حین نوشتن WAL، کپی خام فایل اصلی کافی نیست. از API بومی SQLite استفاده کنید:

```python
import sqlite3
src = sqlite3.connect(r"D:\DOWNBOX\data\catalog.sqlite3")
dst = sqlite3.connect(r"<backup-path>")
with dst:
    src.backup(dst)
dst.close()
src.close()
```

یا خط فرمان SQLite: `.backup <backup-path>`.

سپس بررسی کنید:
```bash
sha256sum <backup-path>
sqlite3 <backup-path> "PRAGMA integrity_check; PRAGMA foreign_key_check;"
```

- بکاپ فاز ۱ با همین روش ساخته و بررسی شد (`VERIFIED`).
- بکاپ باید در مسیر امن و خارج از پوشه‌های همگام‌سازی عمومی نگهداری شود؛ داده‌های کاتالوگ و
  مسیرهای فایل ممکن است حساس باشند.
- قبل از هر مهاجرت/تعمیر/ادغام، بکاپ تازه اجباری است؛ بکاپ فاز ۱ جای بکاپ جدید را نمی‌گیرد.

## ۳. روش بازیابی (فقط با تأیید کاربر)

1. همه پردازش‌ها/برنامه‌هایی را که دیتابیس را باز دارند متوقف کنید (برنامه دسکتاپ، اسکرپر، سرور).
2. بکاپ فعلی/آسیب‌دیده را کنار بگذارید (حذف نکنید): فایل‌های `catalog.sqlite3`،
   `catalog.sqlite3-wal` و `catalog.sqlite3-shm` را با نام زمان‌دار نگه دارید.
3. بکاپ سالم بررسی‌شده را به مسیر هدف کپی کنید و مطمئن شوید فایل‌های `-wal`/`-shm` قدیمی در کنار آن
   نیستند (وگرنه SQLite آن‌ها را اعمال می‌کند).
4. با اتصال فقط‌خواندنی بررسی کنید: `PRAGMA integrity_check; PRAGMA foreign_key_check;` و نسخه اسکیما
   (`SELECT * FROM meta;`).
5. اگر نسخه اسکیما قدیمی‌تر از کد است، مهاجرت کنترل‌شده را طبق [DATABASE_MIGRATIONS.md](DATABASE_MIGRATIONS.md)
   انجام دهید.
6. برنامه/اسکرپر را اجرا و گزارش `report`/`stats` را بررسی کنید.

> بازیابی خودکار/اسکریپتی در این پروژه وجود ندارد؛ این مراحل دستی و نیازمند تصمیم کاربر است.
> هیچ‌کدام از این کارها در فاز ۴ اجرا نشده و دیتابیس تولید دست‌نخورده است.

## ۴. بکاپ فایل‌های رسانه و تنظیمات

- پوشه رسانه کاتالوگ (`<storage_dir>/media/` یا `catalog/media/`) باید جدا از دیتابیس بکاپ شود.
  مسیرهای DB نسبی‌اند؛ با حفظ ساختار پوشه، بازیابی قابل حمل است.
- فایل‌های تنظیمات/وضعیت (`state/`، `settings.json`، `.env`) حاوی داده حساس/کوکی هستند؛ در بکاپ
  رمزگذاری‌شده یا محدود نگهداری شوند و هرگز در مستندات/گزارش‌ها نقل نشوند.
- پایگاه‌داده `cinematec.db` برنامه (کتابخانه/درایوها) جداست و باید بکاپ مستقل داشته باشد.

## ۵. سیاست بازگردانی خطا در مهاجرت

- مهاجرت‌های `Store` در تراکنش‌اند و در خطا rollback می‌شوند.
- اگر خطای نوشتن/قطع برق رخ داد، فایل‌های WAL را حذف نکنید تا بررسی شود؛ ابتدا از فایل‌ها کپی
  بگیرید و سپس با بکاپ سالم بازیابی کنید.
- هر عملیات مهاجرت/تعمیر باید در `CHANGELOG`/گزارش با بکاپ مرجع و نتیجه ثبت شود.

## ۶. ریسک‌ها

- تنها بکاپ تأییدشده فعلی مربوط به پیش از فاز ۱ است؛ تغییرات تولید پس از آن (اگر وجود داشته) در
  بکاپ تازه‌تری ثبت نشده است. قبل از ادامه باید بکاپ جدید گرفته شود.
- `catalog.sqlite3.bak-20261219` بررسی یکپارچگی مستقل نشده است.

========== END FILE: DATABASE_BACKUP_AND_RESTORE.md ==========

========== BEGIN FILE: database\DATABASE_INTEGRITY.md ==========

# یکپارچگی پایگاه‌داده EXOBOX

## ۱. یافته‌های تأییدشده

| بررسی | میزبان/هدف | نتیجه | برچسب |
|---|---|---|---|
| بکاپ بومی SQLite | بکاپ `docs/qa/backups/catalog-pre-phase1-20261220-100003.sqlite3` | `integrity_check=ok`، `foreign_key_check` بدون خطا | `VERIFIED` (فاز ۱) |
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

========== END FILE: DATABASE_INTEGRITY.md ==========

========== BEGIN FILE: database\DATABASE_MIGRATIONS.md ==========

# مهاجرت‌های پایگاه‌داده EXOBOX

## ۱. نگاشت نسخه‌ها

| محل | `SCHEMA_VERSION`/schema | `scraper_version` | شاهد |
|---|---|---|---|
| کد فعلی `store.py` | `SCHEMA_VERSION = 5` | `SCRAPER_VERSION = "1.1.3"` | `VERIFIED` |
| تولید `D:\DOWNBOX\data\catalog.sqlite3` | 4 | 1.1.3 | `VERIFIED` فقط‌خواندنی (snapshot فاز ۳) |
| pilot پروژه `catalog/catalog.sqlite3` | 3 | 1.1.0 | `VERIFIED` فقط‌خواندنی (فاز ۴) |
| `catalog/manifest.json` | `schema_version: 1` | `1.0.0`، تاریخ 2026-12-14 | `VERIFIED` (محتوا)؛ ناسازگار با DB/کد |
| بکاپ فاز ۱ `docs/qa/backups/...` | schema 4 (کپی تولید) | 1.1.3 | گزارش فاز ۱ |

اختلاف `manifest` (۱) با دیتابیس pilot (۳) نشان می‌دهد manifest هنگام آخرین export/کد قدیمی تولید شده
و به‌روزرسانی نشده است؛ علت دقیق `UNKNOWN`.

## ۲. رفتار مهاجرت در `store.py` (`VERIFIED` از کد و تست‌ها)

- `Store` هنگام باز کردن دیتابیس، نسخه فعلی (`PRAGMA user_version`/`meta.schema_version`) را با
  `SCHEMA_VERSION` مقایسه می‌کند.
- اگر نسخه دیتابیس **جدیدتر** از کد باشد، بدون تغییر رد می‌شود (جلوگیری از تخریب نسخه جدید).
- مهاجرت در تراکنش اجرا می‌شود؛ در صورت خطا rollback می‌شود (تست‌های فاز ۱: rollback مهاجرت).
- جداول/ستون‌ها به‌صورت افزایشی اضافه می‌شوند؛ سپس `meta.schema_version` به ۵ و
  `scraper_version` به `1.1.3` به‌روزرسانی می‌شود.
- FTS5 و تریگرها در ساخت/مهاجرت ایجاد/همگام می‌شوند؛ نماها (`v_catalog`) بازسازی می‌شوند.

## ۳. تغییرات اسکیما تا نسخه ۵ (بازسازی از اسکیما/گزارش‌ها)

- پایه (نسخه‌های ۱–۳): `meta`, `titles`, `sources`, `versions`, `links`, `assets`, `trailers`,
  `subtitles`, `people`, `title_people`, `items_state`, `errors` (در pilot نسخه ۳ جدول `errors` وجود
  ندارد؛ در تولید نسخه ۴ وجود دارد), `review_queue`, `site_counters`, `titles_fts`.
- نسخه ۴ (تولید/کد فاز ۱): ستون‌های رسانه/متادیتای جدید از جمله `media_type` (در snapshot تولید
  موجود است)؛ جداول `title_age_ratings` و `content_warnings` هنوز در تولید نیستند.
- نسخه ۵ (کد فعلی، فاز ۲/۳):
  1. جدول `title_age_ratings` و `content_warnings` با FK CASCADE.
  2. ستون‌های `titles`: `age_rating_status` و ستون‌های رده/هشدار تکمیلی.
  3. ایندکس‌های فاز ۲/۳ از جمله `idx_titles_imdb`, `idx_titles_tmdb`, `idx_titles_documentary`,
     `idx_titles_age_status`, `idx_versions_title`, `idx_sources_title`, `idx_links_title`,
     `idx_subtitles_title`, `idx_warnings_title`, `idx_age_ratings_title`.
  4. اصلاحات ساختاری در CHECKها/یکتایی (طبق اسکیمای فعلی در [DATABASE_SCHEMA.md](DATABASE_SCHEMA.md)).

> توجه: فهرست بالا «آنچه در کد/نمونه اسکیمای ۵ هست» را توصیف می‌کند؛ متن دقیق هر مرحله مهاجرت
> تاریخی در کد `store._migrate` قابل ردیابی است و نسخه‌بندی میانی ۱→۲→۳→۴ به‌طور کامل در شواهد
> جداگانه ثبت نشده است (`PARTIALLY VERIFIED`).

## ۴. وضعیت تولید و pilot

- **تولید:** هنوز اسکیمای ۴ است؛ `title_age_ratings`، `content_warnings` و ستون
  `age_rating_status` در snapshot فاز ۳ وجود نداشتند. مهاجرت **انجام نشده** و برای حفظ داده
  فقط‌خواندنی مانده است.
- **pilot پروژه:** اسکیمای ۳؛ حتی جدول `errors` را ندارد. برای اجرای کد فعلی باید مهاجرت شود
  (روی کپی، نه فایل اصلی بدون تصمیم).
- **manifest:** `schema_version` و `scraper_version` قدیمی دارد؛ پس از هر export با کد فعلی باید
  بازتولید شود.

## ۵. روش امن مهاجرت (دستورالعمل عملیاتی — `PLANNED`، نیازمند تأیید کاربر)

1. توقف هر پردازنده/اسکرپر فعال و اطمینان از پایان نوشتن WAL.
2. بکاپ با SQLite Backup API (نه کپی خام در حین نوشتن) و ثبت sha256؛ اجرای `PRAGMA integrity_check` و
   `PRAGMA foreign_key_check` روی بکاپ.
3. آزمون مهاجرت روی **کپی** بکاپ: باز کردن با کد فعلی (`Store`) و بررسی:
   `schema_version=5`، وجود جداول/ستون/ایندکس‌ها، تعداد ردیف‌ها، `v_catalog`، FTS.
4. فقط با تأیید صریح کاربر، اجرای مهاجرت روی تولید پس از توقف سرویس‌های نویسنده؛ ثبت نتیجه و
   بکاپ جدید.
5. در صورت خطا: rollback تراکنش یا بازگردانی بکاپ با روش [BACKUP_AND_RESTORE](DATABASE_BACKUP_AND_RESTORE.md).

هیچ اسکریپت این سند خودکار اجرا نمی‌شود.

## ۶. تست‌های مرتبط

- مهاجرت/rollback/نسخه جدیدتر در تست‌های فاز ۱ و `test_phase2_regressions.py`/`test_phase3_*`
  پوشش داده شده‌اند (`VERIFIED`).
- تست‌های `test_phase3_isolated_e2e_30_steps` و `test_phase3_mission_scenario` روی دیتابیس تازه
  اسکیمای ۵ را می‌سازند و کل چرخه را تأیید می‌کنند.
- مهاجرت واقعی تولید `NOT VERIFIED` (عمداً اجرا نشده).

========== END FILE: DATABASE_MIGRATIONS.md ==========

========== BEGIN FILE: database\DATABASE_OVERVIEW.md ==========

# نمای کلی پایگاه‌داده EXOBOX

## ۱. هویت پایگاه‌داده‌های شناسایی‌شده

| پایگاه‌داده | مسیر | نقش | اسکیما / نسخه | وضعیت |
|---|---|---|---|---|
| کاتالوگ تولید | `D:\DOWNBOX\data\catalog.sqlite3` (+ `-wal`، `-shm`) | کاتالوگ واقعی ۱۶٬۲۱۵ عنوان | schema 4، scraper 1.1.3 | `VERIFIED` فقط‌خواندنی؛ تغییر نکرده |
| بکاپ کاتالوگ | `D:\DOWNBOX\data\catalog.sqlite3.bak-20261219` | بکاپ پیش از فاز ۱ | — | `REPORTED`/موجود (۴۰۲MB) |
| کاتالوگ pilot پروژه | `catalog/catalog.sqlite3` | پایگاه‌داده کوچک ۵ عنوانی داخل پروژه | schema 3، scraper 1.1.0 | `VERIFIED` فقط‌خواندنی |
| پایگاه‌داده برنامه | `%APPDATA%\com.cinematec.organizer\cinematec.db` | کتابخانه/اسکن/درایو/دانلود برنامه دسکتاپ، نه کاتالوگ اسکرپر | — | `REPORTED` (۷۷MB) |
| بکاپ‌های فاز ۱ | `docs/qa/backups/catalog-pre-phase1-20261220-100003.sqlite3` | بکاپ بومی SQLite | یکپارچگی ok، FK=0 | `VERIFIED` (sha256 در گزارش فاز ۱) |

## ۲. قواعد اتصال و نگهداری

- موتور: SQLite با `PRAGMA journal_mode=WAL`, `foreign_keys=ON`, `busy_timeout=30000`,
  `synchronous=NORMAL` (`store.py`).
- جست‌وجوی متن: جدول مجازی FTS5 `titles_fts` روی `title_fa, title_en, aka` با تریگرهای
  `titles_ai`/`titles_au`/`titles_ad`؛ جست‌وجوی مدیریتی `Store.search_titles` از نرمال‌سازی
  `exo_norm` استفاده می‌کند.
- نمای `v_catalog`: مسیر پوستر/بنر/تریلر، کیفیت‌های موجود، پرچم‌های `has_*` و `is_complete` را محاسبه می‌کند.
- مسیرهای رسانه‌ای نسبی و نسبت به پوشه `catalog` هستند (`media/posters/...`, `media/banners/...`,
  `media/trailers/...`, `media/people/...`).
- `Store` نسخه اسکیمای جدیدتر از کد را بدون تغییر رد می‌کند (`store.py` تابع مهاجرت) و مهاجرت‌ها
  در تراکنش با rollback اجرا می‌شوند.

## ۳. تفاوت اسکیمای ۵ کد با تولید (اسکیمای ۴)

کد فعلی `SCHEMA_VERSION = 5` است؛ دیتابیس تولید در فاز ۱/۳ هنوز اسکیمای ۴ بود:
- جداول جدید: `title_age_ratings`، `content_warnings`
- ستون جدید `titles`: `age_rating_status` و ستون‌های `media_type` (در snapshot اسکیمای ۴ موجود بود؛
  `age_rating_status`/جداول جدید نبودند)
- ایندکس‌های جدید فاز ۳: `idx_titles_imdb`, `idx_titles_tmdb`, `idx_titles_documentary`,
  `idx_titles_age_status`, `idx_versions_title`, `idx_sources_title`, `idx_links_title`, `idx_subtitles_title`
- پایگاه‌داده pilot پروژه حتی قدیمی‌تر (schema 3) است و `errors` و `title_age_ratings`/`content_warnings`
  و ستون‌های جدید را ندارد.

> جمع‌بندی: اسکیمای کامل و معتبر برای مستندسازی، اسکیمای ۵ در `store.py` است. هیچ مهاجرتی روی
> تولید/pilot اجرا نشد. جزئیات در [DATABASE_MIGRATIONS.md](DATABASE_MIGRATIONS.md).

## ۴. خلاصه آماری (تولید — snapshot 2026-12-20)

| جدول | ردیف |
|---|---:|
| `titles` | 16,215 |
| `sources` | 22,532 |
| `links` | 230,555 |
| `versions` | 21,579 |
| `assets` | 43,773 |
| `trailers` | 13,859 |
| `subtitles` | 13,635 |
| `items_state` | 37,554 |
| `people` | 25,052 |
| `title_people` | 30,815 |
| `errors` | 256 |
| `review_queue` | 0 |

جزئیات کامل، تفکیک منابع/نوع/مستند و اختلاف تاریخی ۱۲۴ در [DATABASE_STATISTICS.md](DATABASE_STATISTICS.md).

## ۵. ماژول‌های مرتبط

- نوشتن/خواندن اصلی: `catalog_scraper/store.py`؛ هماهنگ‌سازی: `runner.py`, `pipeline.py`؛
  رسانه/وضعیت: `media.py`, `media_state.py`؛ متادیتا: `metadata.py`, `age_rating.py`, `people.py`.
- ابزارهای فقط‌خواندنی: `scripts/audit_duplicates.py`, `audit_media_consistency.py`,
  `audit_ratings.py`, `bench_phase3.py`.
- سمت دسکتاپ: `src-tauri/src/db/mod.rs` و `commands/catalog.rs` (اتصال/کاتالوگ؛ بیلد نشده).

## ۶. سیاست دسترسی

- در ابزارهای ممیزی، اتصال با `mode=ro`/`immutable` انجام می‌شود؛ هیچ UPDATE/DELETE/INSERT روی
  تولید انجام نشده است.
- تغییر داده فقط با بکاپ تازه، dry-run، تأیید صریح کاربر و تراکنش/rollback مجاز است.
- فایل‌های WAL/lock و `state/cookies_*.json` داده حساس/عملیاتی‌اند و در مستندات نقل نمی‌شوند.

========== END FILE: DATABASE_OVERVIEW.md ==========

========== BEGIN FILE: database\DATABASE_RELATIONSHIPS.md ==========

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

========== END FILE: DATABASE_RELATIONSHIPS.md ==========

========== BEGIN FILE: database\DATABASE_SCHEMA.md ==========

# فرهنگ کامل اسکیمای پایگاه‌داده (SCHEMA_VERSION = 5)

این سند از `sqlite_master`/`PRAGMA table_info` و `foreign_key_list` روی نمونه واقعی `Store`
(موقت و تازه، کد فعلی) استخراج شده است. `NULL` یعنی ستون nullable است؛ `pk1`/`pk2`/`pk3` ترتیب
ستون‌های کلید اصلی مرکب است. SQLite نوع‌ها را به‌صورت affinity اعمال می‌کند.

## نمای کلی جدول‌ها

- `meta` (کلید/مقدار نسخه اسکیما و تنظیمات)
- `titles` (عنوان کانونیکال)
- `sources` (صفحه منبع هر سایت)
- `versions` (نسخه دوبله/هاردساب/فصل)
- `links` (لینک دانلود ۴۸۰/۷۲۰)
- `assets` (پوستر/بنر/عکس بازیگر)
- `trailers` (تریلر داخلی/خارجی)
- `subtitles` (زیرنویس)
- `people` / `title_people` (افراد و نقش‌ها)
- `title_age_ratings` / `content_warnings` (شواهد ایمنی محتوا — اسکیمای ۵)
- `items_state` (صف کشف/کراول)
- `errors` (خطاهای عملیاتی)
- `review_queue` (موارد نیازمند بازبینی)
- `site_counters` (شمارنده بخش‌های سایت)
- `titles_fts` (FTS5 مجازی) + تریگرهای `titles_ai`/`titles_au`/`titles_ad`
- نمای `v_catalog`

---

## 1. `meta`

هدف: نگه‌داری متادیتای دیتابیس مانند `schema_version` و `scraper_version`.

| ستون | نوع | Nullable | Default | PK |
|---|---|---|---|---|
| `key` | TEXT | NULL (PK) | None | pk1 |
| `value` | TEXT | NULL | None | — |

قید/ایندکس: فقط PK. FK ندارد. ماژول: `store.py`. قواعد: فقط کد مهاجرت/راه‌اندازی می‌نویسد؛
ممیزی‌ها می‌خوانند. تغییر دستی مجاز نیست.

## 2. `titles`

هدف: یک ردیف برای هر عنوان کانونیکال (فیلم/سریال) با ادغام شواهد منابع.

قیدها: `type TEXT NOT NULL CHECK (type IN ('movie','series'))`. FK ندارد (والد سلسله‌مراتب).

| ستون | نوع | Null | Default | توضیح |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | شناسه پایدار `stable_id("title", ...)` |
| `type` | TEXT | NOTNULL | None | `movie` یا `series` (CHECK) |
| `is_animation` | INTEGER | NULL | 0 | پرچم انیمیشن |
| `animation_kind` | TEXT | NULL | None | نوع/زیرنوع انیمیشن |
| `animation_type` | TEXT | NULL | None | نوع انیمیشن (سازگاری) |
| `is_anime` | INTEGER | NULL | 0 | پرچم انیمه |
| `anime_type` | TEXT | NULL | None | نوع انیمه |
| `is_iranian` | INTEGER | NULL | 0 | پرچم ایرانی |
| `plot_fa` | TEXT | NULL | None | خلاصه فارسی |
| `is_documentary` | INTEGER | NULL | 0 | پرچم مستند |
| `title_fa` | TEXT | NULL | None | عنوان فارسی |
| `title_en` | TEXT | NULL | None | عنوان انگلیسی |
| `title_en_norm` | TEXT | NOTNULL | None | عنوان نرمال‌شده انگلیسی |
| `aka` | TEXT | NULL | None | عنوان‌های دیگر (متن/JSON) |
| `year` | INTEGER | NULL | None | سال |
| `countries` | TEXT | NULL | None | کشورها (JSON/لیست) |
| `country_inferred` | INTEGER | NULL | 0 | کشور استنباطی |
| `languages` | TEXT | NULL | None | زبان‌ها |
| `genres` | TEXT | NULL | None | ژانرها |
| `genres_slug` | TEXT | NULL | None | ژانرهای اسلاگ |
| `imdb_rating` | REAL | NULL | None | امتیاز IMDb (اعتبارسنجی‌شده) |
| `imdb_id` | TEXT | NULL | None | شناسه IMDb |
| `tmdb_id` | TEXT | NULL | None | شناسه TMDB |
| `runtime_min` | INTEGER | NULL | None | مدت (دقیقه) |
| `age_rating_raw` | TEXT | NULL | `''` | مقدار خام رده سنی |
| `age_rating_norm` | TEXT | NULL | None | رده نرمال‌شده |
| `age_rating_system` | TEXT | NULL | `''` | نظام رده‌بندی |
| `age_rating_country` | TEXT | NULL | `''` | کشور رده |
| `age_rating_min_age` | INTEGER | NULL | None | حداقل سن |
| `age_rating_source` | TEXT | NULL | `''` | منبع رده |
| `age_rating_status` | TEXT | NULL | `''` | وضعیت رده (اسکیمای ۵) |
| `age_rating_conflict` | INTEGER | NULL | 0 | تعارض رده |
| `age_rating_manual` | INTEGER | NULL | 0 | رده دستی |
| `age_badge_site` | TEXT | NULL | None | برچسب سنی سایت |
| `mpaa_rating` | TEXT | NULL | None | رده MPAA |
| `synopsis_short` | TEXT | NULL | None | خلاصه کوتاه |
| `synopsis_full` | TEXT | NULL | None | خلاصه کامل |
| `directors` | TEXT | NULL | None | کارگردان‌ها |
| `writers` | TEXT | NULL | None | نویسندگان |
| `studios` | TEXT | NULL | None | استودیوها |
| `budget_usd` | INTEGER | NULL | None | بودجه |
| `box_office_usd` | INTEGER | NULL | None | فروش |
| `like_pct` | REAL | NULL | None | درصد پسند |
| `likes` | INTEGER | NULL | None | تعداد پسند |
| `dislikes` | INTEGER | NULL | None | تعداد نپسند |
| `user_rating_pct` | REAL | NULL | None | امتیاز کاربران سایت |
| `votes` | INTEGER | NULL | None | تعداد رأی |
| `status` | TEXT | NULL | `'completed'` | وضعیت سریال/عنوان |
| `latest_season` | INTEGER | NULL | None | آخرین فصل |
| `latest_episode` | INTEGER | NULL | None | آخرین قسمت |
| `has_dub` | INTEGER | NULL | 0 | دوبله دارد |
| `has_hardsub` | INTEGER | NULL | 0 | هاردساب دارد |
| `has_sub` | INTEGER | NULL | 0 | زیرنویس دارد |
| `dual_audio` | INTEGER | NULL | 0 | دوصدایی |
| `uncut` | INTEGER | NULL | 0 | نسخه کامل/کات‌نشده |
| `has_1080` | INTEGER | NULL | 0 | ۱۰۸۰ موجود (فقط پرچم) |
| `audio_langs` | TEXT | NULL | None | زبان‌های صدا |
| `subtitle_langs` | TEXT | NULL | None | زبان‌های زیرنویس |
| `meta_json` | TEXT | NULL | None | متادیتای اضافی (از جمله `tmdb`) |
| `release_dates` | TEXT | NULL | None | تاریخ‌های انتشار |
| `site_published_at` | TEXT | NULL | None | زمان انتشار در منبع |
| `site_updated_note` | TEXT | NULL | None | یادداشت به‌روزرسانی سایت |
| `merge_confidence` | REAL | NULL | 1.0 | اطمینان ادغام |
| `completeness` | REAL | NULL | 0 | درصد کامل بودن (حداکثر حفظ می‌شود) |
| `first_seen` | TEXT | NULL | None | زمان اولین مشاهده |
| `updated_at` | TEXT | NULL | None | زمان آخرین به‌روزرسانی |
| `media_type` | TEXT | NULL | None | نوع رسانه/طبقه‌بندی |

ایندکس‌ها (۱۱): `idx_titles_imdb`, `idx_titles_tmdb`, `idx_titles_documentary`,
`idx_titles_age_status`, `idx_titles_norm_year`, `idx_titles_rating`, `idx_titles_type`,
`idx_titles_type_year`, `idx_titles_year`, `idx_titles_animation`, `idx_titles_anime`,
`idx_titles_iranian`, `idx_titles_dub` (۱۳ ایندکس؛ فهرست کامل در بخش پایانی).
ماژول: `store.py` (upsert/جست‌وجو/آمار)، `metadata.py` (پرچم‌ها). قواعد: هیچ‌گاه مقدار معتبر با
خالی بازنویسی نمی‌شود؛ `completeness` با max؛ رده دستی اولویت دارد؛ حذف والد فرزندان CASCADE را
فقط روی جدول‌های دارای FK دارد.

## 3. `sources`

هدف: یک ردیف برای هر صفحه منبع در هر سایت.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `site` | TEXT | NOTNULL | None | — |
| `title_id` | TEXT | NULL | None | — |
| `url` | TEXT | NOTNULL | None | — |
| `slug` | TEXT | NULL | None | — |
| `last_crawled` | TEXT | NULL | None | — |
| `etag` | TEXT | NULL | None | — |
| `last_modified` | TEXT | NULL | None | — |
| `parser_version` | TEXT | NULL | None | — |
| `item_status` | TEXT | NULL | None | — |

قید: `UNIQUE (site, url)`. FK: ندارد (رابطه منطقی با `titles.id`). ایندکس‌ها:
`idx_sources_slug`, `idx_sources_title (title_id, site)`, `idx_sources_url`. ماژول: `store.py`،
`runner.py`. قواعد: upsert بر اساس `(site, url)`؛ تغییر `title_id` با ادغام به‌روزرسانی می‌شود.

## 4. `versions`

هدف: نسخه‌های یک عنوان (صدا/فصل).

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_id` | TEXT | NOTNULL | None | — |
| `source_id` | TEXT | NULL | None | — |
| `audio` | TEXT | NOTNULL | None | — |
| `label_fa` | TEXT | NULL | None | — |
| `season` | INTEGER | NULL | None | — |
| `episodes_count` | INTEGER | NULL | None | — |
| `quality` | TEXT | NULL | None | — |
| `encoder` | TEXT | NULL | None | — |
| `avg_size` | TEXT | NULL | None | — |
| `airing` | INTEGER | NULL | 0 | — |
| `note` | TEXT | NULL | None | — |

قیدها: `CHECK (audio IN ('dubbed_dual','hardsub'))`، `UNIQUE (title_id, audio, season)`.
FK ندارد. ایندکس: `idx_versions_title (title_id, audio, season)`. ماژول: `store.py`، `media_state.version_identity`.
قواعد: یکتایی نسخه در ادغام حفظ می‌شود؛ کیفیت‌ها روی `links`اند.

## 5. `links`

هدف: لینک‌های دانلود هر نسخه/قسمت با کیفیت ۴۸۰/۷۲۰.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `version_id` | TEXT | NULL | None | — |
| `title_id` | TEXT | NOTNULL | None | — |
| `season` | INTEGER | NULL | None | — |
| `episode` | INTEGER | NULL | None | — |
| `quality` | INTEGER | NOTNULL | None | — |
| `url_raw` | TEXT | NOTNULL | None | — |
| `url_canonical` | TEXT | NULL | None | — |
| `resolved_url` | TEXT | NULL | None | — |
| `host` | TEXT | NULL | None | — |
| `host_scope` | TEXT | NULL | `'user_domain'` | — |
| `ext` | TEXT | NULL | None | — |
| `filename_norm` | TEXT | NULL | None | — |
| `size_bytes` | INTEGER | NULL | None | — |
| `status` | TEXT | NULL | `'unverified'` | — |
| `checked_at` | TEXT | NULL | None | — |

قید: `CHECK (quality IN (480,720))`. FK ندارد. ایندکس‌ها: `idx_links_title (title_id,status)`,
`idx_links_title_quality (title_id,quality)`, `idx_links_filename (filename_norm)`. ماژول: `store.py`,
`parsers`, `runner.py`. قواعد: ۱۰۸۰ در لینک ذخیره نمی‌شود (فقط `titles.has_1080`)؛ لینک‌های ناشناخته
با `status` مدیریت می‌شوند.

## 6. `assets`

هدف: پوستر، بنر و عکس افراد.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `kind` | TEXT | NOTNULL | None | — |
| `title_id` | TEXT | NULL | None | — |
| `person_id` | TEXT | NULL | None | — |
| `source_url` | TEXT | NULL | None | — |
| `file_path` | TEXT | NULL | None | — |
| `width` | INTEGER | NULL | None | — |
| `height` | INTEGER | NULL | None | — |
| `format` | TEXT | NULL | None | — |
| `bytes` | INTEGER | NULL | None | — |
| `sha256` | TEXT | NULL | None | — |
| `status` | TEXT | NULL | `'ok'` | — |
| `error` | TEXT | NULL | None | — |
| `error_kind` | TEXT | NULL | `''` | — |
| `updated_at` | TEXT | NULL | None | — |

قید: `CHECK (kind IN ('poster','banner','actor_photo'))`. FK ندارد. ایندکس: `idx_assets_title (title_id,kind)`.
ماژول: `media.py`, `store.py`, `runner.py`. قواعد: مسیر نسبی؛ فقط `status='ok'` با `file_path`
غیرخالی در `v_catalog`؛ شکست رسانه جایگزین ok را خراب نمی‌کند.

## 7. `trailers`

هدف: تریلر فشرده داخلی یا لینک خارجی.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_id` | TEXT | NULL | None | — |
| `source_page` | TEXT | NULL | None | — |
| `source_url` | TEXT | NULL | None | — |
| `kind` | TEXT | NULL | `'direct'` | — |
| `file_path` | TEXT | NULL | None | — |
| `duration_s` | REAL | NULL | None | — |
| `width` | INTEGER | NULL | None | — |
| `height` | INTEGER | NULL | None | — |
| `bytes_raw` | INTEGER | NULL | None | — |
| `bytes_compressed` | INTEGER | NULL | None | — |
| `crf` | INTEGER | NULL | None | — |
| `status` | TEXT | NULL | `'ok'` | — |
| `error` | TEXT | NULL | None | — |
| `error_kind` | TEXT | NULL | `''` | — |
| `updated_at` | TEXT | NULL | None | — |

FK ندارد. ایندکس: `idx_trailers_title_status (title_id,status)`. ماژول: `media.py`, `store.py`.
قواعد: `kind='direct'` پردازش/فشرده می‌شود؛ `youtube`/`aparat`/embed فقط `external_only` (بدون دانلود)؛
`status='none'` یعنی تریلری نیست؛ `file_path` نسبی.

## 8. `subtitles`

هدف: ارجاع زیرنویس‌ها.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_id` | TEXT | NULL | None | — |
| `source_id` | TEXT | NULL | None | — |
| `lang` | TEXT | NULL | `'fa'` | — |
| `url` | TEXT | NOTNULL | None | — |
| `local_path` | TEXT | NULL | None | — |

FK ندارد. ایندکس: `idx_subtitles_title (title_id)`. ماژول: `store.py`, `runner.py`. قواعد: دانلود SRT
فقط با `fetch_srt`؛ `local_path` اختیاری.

## 9. `people`

هدف: افراد (بازیگر/کارگردان/نویسنده) با یکتایی نام نرمال انگلیسی.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `name_en` | TEXT | NULL | None | — |
| `name_en_norm` | TEXT | NULL | None | — |
| `name_fa` | TEXT | NULL | None | — |
| `aliases` | TEXT | NULL | None | — |
| `photo_asset_id` | TEXT | NULL | None | — |
| `imdb_id` | TEXT | NULL | None | — |
| `tmdb_id` | TEXT | NULL | None | — |
| `updated_at` | TEXT | NULL | None | — |

قید: `UNIQUE (name_en_norm)`. FK ندارد. ماژول: `people.py`, `store.py`. قواعد: upsert بر اساس
`name_en_norm`؛ `photo_asset_id` به `assets.id` منطقی است.

## 10. `title_people`

هدف: رابطه چندبه‌چند عنوان و فرد با نقش.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `title_id` | TEXT | NOTNULL | None | pk1 |
| `person_id` | TEXT | NOTNULL | None | pk2 |
| `role_type` | TEXT | NOTNULL | None | pk3 |
| `character_name` | TEXT | NULL | None | — |
| `billing_order` | INTEGER | NULL | None | — |

قیدها: PK مرکب `(title_id, person_id, role_type)`؛ `CHECK (role_type IN ('actor','director','writer'))`.
FKها: `title_id → titles.id ON DELETE CASCADE`؛ `person_id → people.id ON DELETE CASCADE`.
ایندکس: `idx_title_people_person (person_id)`. ماژول: `people.py`, `store.py`.

## 11. `title_age_ratings` (اسکیمای ۵)

هدف: شواهد رده‌بندی سنی به‌ازای هر منبع/کشور (بدون حذف رکورد دستی).

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_id` | TEXT | NOTNULL | None | — |
| `raw_value` | TEXT | NOTNULL | `''` | — |
| `normalized` | TEXT | NOTNULL | `''` | — |
| `system` | TEXT | NOTNULL | `''` | — |
| `country` | TEXT | NOTNULL | `''` | — |
| `min_age` | INTEGER | NULL | None | — |
| `status` | TEXT | NOTNULL | `'unknown'` | — |
| `source_site` | TEXT | NOTNULL | `''` | — |
| `source_url` | TEXT | NOTNULL | `''` | — |
| `evidence` | TEXT | NOTNULL | `''` | — |
| `manual` | INTEGER | NOTNULL | 0 | — |
| `updated_at` | TEXT | NULL | None | — |

FK: `title_id → titles.id ON DELETE CASCADE`. ایندکس: `idx_age_ratings_title (title_id)`.
ماژول: `age_rating.py`, `store.py`. قواعد: رديابی منبع؛ رکورد دستی (`manual=1`) اولویت دارد؛
مقدار `unknown` داده معتبر را پاک نمی‌کند.

## 12. `content_warnings` (اسکیمای ۵)

هدف: شواهد هشدار محتوا به‌ازای دسته/منبع.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_id` | TEXT | NOTNULL | None | — |
| `category` | TEXT | NOTNULL | None | — |
| `status` | TEXT | NOTNULL | None | — |
| `severity` | TEXT | NOTNULL | `'unknown'` | — |
| `source_site` | TEXT | NOTNULL | `''` | — |
| `source_url` | TEXT | NOTNULL | `''` | — |
| `evidence` | TEXT | NOTNULL | `''` | — |
| `manual` | INTEGER | NOTNULL | 0 | — |
| `updated_at` | TEXT | NULL | None | — |

قیدها: `CHECK (status IN ('present','absent','unknown'))`؛
`CHECK (severity IN ('none','mild','moderate','severe','unknown'))`.
FK: `title_id → titles.id ON DELETE CASCADE`. ایندکس: `idx_warnings_title (title_id, category)`.
ماژول: `age_rating.py`, `store.py`. قواعد: `unknown` شاهد موجود را باطل نمی‌کند؛ تعارض حفظ و در
محاسبه مؤثر گزارش می‌شود.

## 13. `items_state`

هدف: صف پایدار کشف/کراول هر URL با lease و تلاش.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `site` | TEXT | NOTNULL | None | pk1 |
| `url` | TEXT | NOTNULL | None | pk2 |
| `kind` | TEXT | NULL | `'detail'` | — |
| `status` | TEXT | NULL | `'discovered'` | — |
| `reason` | TEXT | NULL | None | — |
| `attempts` | INTEGER | NULL | 0 | — |
| `lease_until` | TEXT | NULL | None | — |
| `updated_at` | TEXT | NULL | None | — |

قید: PK مرکب `(site, url)`. FK ندارد. ایندکس: `idx_items_state_status (site,status)`. ماژول:
`discovery.py`, `store.py`, `runner.py`, `pipeline.py`. قواعد: claim با lease؛ `parsed`/`failed`/
`duplicate` پس از پردازش؛ URL تکراری بی‌اثر است.

## 14. `errors`

هدف: ثبت خطاهای عملیاتی قابل بازبینی/تلاش مجدد.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_id` | TEXT | NULL | None | — |
| `title_name` | TEXT | NULL | None | — |
| `stage` | TEXT | NOTNULL | None | — |
| `site` | TEXT | NULL | `''` | — |
| `url` | TEXT | NULL | `''` | — |
| `message` | TEXT | NULL | None | — |
| `attempts` | INTEGER | NULL | 1 | — |
| `kind` | TEXT | NULL | `'temporary'` | — |
| `status` | TEXT | NULL | `'open'` | — |
| `created_at` | TEXT | NULL | None | — |
| `updated_at` | TEXT | NULL | None | — |
| `last_attempt_at` | TEXT | NULL | None | — |

FK ندارد. ایندکس‌ها: `idx_errors_stage (stage)`, `idx_errors_status (status, kind, stage)`.
ماژول: `store.py` (`record_error`, `resolve_error`, `errors_list`), `runner.py`, `qa.py`.
قواعد: خطا با تلاش مجدد/حل، `status` را تغییر می‌دهد؛ `message` نباید داده حساس داشته باشد.

## 15. `review_queue`

هدف: صف بازبینی انسانی موارد مشکوک (تعارض هویت/ادغام/داده).

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_a` | TEXT | NULL | None | — |
| `title_b` | TEXT | NULL | None | — |
| `reason` | TEXT | NULL | None | — |
| `created_at` | TEXT | NULL | None | — |

FK ندارد. ماژول: `store.py` (`add_review`/خواندن). قواعد: فقط برنامه‌ریزی/بازبینی؛ در تولید فعلی ۰ ردیف.

## 16. `site_counters`

هدف: شمارنده تعداد آیتم هر بخش سایت (مثل `anime: 124` در manifest).

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `site` | TEXT | NOTNULL | None | pk1 |
| `section` | TEXT | NOTNULL | None | pk2 |
| `count` | INTEGER | NULL | None | — |
| `checked_at` | TEXT | NULL | None | — |

قید: PK مرکب `(site, section)`. FK ندارد. ماژول: `store.py`, `discovery.py`. قواعد: فقط آمار؛
عدد `zard.anime=124` با اختلاف ۱۲۴ عنوانی ارتباطی ندارد.

## 17. جدول مجازی `titles_fts` و تریگرها

- `titles_fts` جدول مجازی FTS5 روی `title_fa`, `title_en`, `aka` (جزئیات SQL در `store.py`).
- تریگرها: `titles_ai` (AFTER INSERT)، `titles_au` (AFTER UPDATE با delete+insert)، `titles_ad`
  (AFTER DELETE). ماژول: `store.py`؛ قواعد: هر تغییر مستقیم `titles` باید از طریق SQLite انجام شود تا
  تریگرها اجرا شوند؛ rebuild در مهاجرت/آسیب دیدن FTS ممکن است.

## 18. نمای `v_catalog`

ستون‌های محاسبه‌شده: `id, type, is_animation, animation_kind, title_fa, title_en, year, status,
has_dub, has_hardsub, dual_audio, has_1080, imdb_rating, countries, genres, poster_path, banner_path,
trailer_path, qualities, has_poster, has_banner, has_trailer, no_trailer, is_complete`.
- `poster_path`/`banner_path`/`trailer_path`: اولین مسیر غیرخالی با `status='ok'` (پوستر/بنر/تریلر).
- `qualities`: `group_concat(DISTINCT l.quality)` از `links`.
- `is_complete`: نیازمند `title_en_norm` غیرخالی، `year`، خلاصه، امتیاز IMDb>0، ژانر و کشور غیرخالی،
  پوستر ok، بنر ok و (تریلر ok یا `status='none'`).
- ماژول: خواندن در گزارش/خروجی؛ `Rust catalog`/UI ممکن است از آن استفاده کند (`NOT VERIFIED` در بیلد).

## 19. فهرست کامل ایندکس‌ها (۲۹ ایندکس)

`idx_age_ratings_title`, `idx_assets_title`, `idx_errors_stage`, `idx_errors_status`,
`idx_items_state_status`, `idx_links_filename`, `idx_links_title`, `idx_links_title_quality`,
`idx_sources_slug`, `idx_sources_title`, `idx_sources_url`, `idx_subtitles_title`,
`idx_title_people_person`, `idx_titles_age_status`, `idx_titles_animation`, `idx_titles_anime`,
`idx_titles_documentary`, `idx_titles_dub`, `idx_titles_imdb`, `idx_titles_iranian`,
`idx_titles_norm_year`, `idx_titles_rating`, `idx_titles_tmdb`, `idx_titles_type`,
`idx_titles_type_year`, `idx_titles_year`, `idx_trailers_title_status`, `idx_versions_title`,
`idx_warnings_title` (۲۹ مورد؛ شمارش دقیق از `sqlite_master`).

## 20. قواعد عمومی خواندن/به‌روزرسانی

- فقط `store.py` و ماژول‌های runner/media/metadata از طریق Store می‌نویسند؛ ممیزی‌ها فقط می‌خوانند.
- `titles`: upsert با حفظ مقدار معتبر موجود، اجتماع لیست‌ها، max پرچم‌ها/`completeness`.
- `sources/versions/links/assets/trailers/subtitles`: upsert کلید منطقی/یکتا؛ حذف خودکار در ادغام
  با `merge_titles` کنترل می‌شود.
- `title_age_ratings`/`content_warnings`: شاهد هر منبع؛ ردیف دستی هرگز با داده خودکار بازنویسی نمی‌شود.
- `links.quality` فقط ۴۸۰/۷۲۰؛ `versions.audio` فقط `dubbed_dual`/`hardsub`.
- مقادیر عددی نامعتبر در `Store._clean_payload` حذف/رد می‌شوند و امتیاز TMDB هرگز جای `imdb_rating` نمی‌نشیند.

========== END FILE: DATABASE_SCHEMA.md ==========

========== BEGIN FILE: database\DATABASE_STATISTICS.md ==========

# آمار پایگاه‌داده EXOBOX

همه اعداد از شواهد ثبت‌شده در `docs/qa/` و بررسی‌های فقط‌خواندنی همین گردآوری هستند. آمار تولید
در snapshotmorخ `docs/qa/phase3_production_snapshot.json` (زمان اجرا 72.495s) ثبت شده و دیتابیس در
همین وضعیت دست‌نخورده است (`mtime = 2026-12-19 18:44:42`).

## ۱. شناسنامه تولید

| مورد | مقدار | برچسب |
|---|---|---|
| مسیر | `D:\DOWNBOX\data\catalog.sqlite3` | `VERIFIED` |
| اندازه DB | 416,780,288 بایت (~397.5 MiB) | `VERIFIED` |
| WAL | 84,258,152 بایت | `VERIFIED` |
| `schema_version` | 4 | `VERIFIED` |
| `scraper_version` | 1.1.3 | `VERIFIED` |
| `PRAGMA journal_mode` | WAL (طبق کد/مشاهده) | `VERIFIED` |
| آخرین تغییر فایل DB | `2026-12-19 18:44:42` | `VERIFIED` |
| آخرین تغییر WAL | `2026-12-19 18:45:11` | `VERIFIED` |

## ۲. آمار جدول‌های تولید

| جدول | تعداد |
|---|---:|
| `titles` | 16,215 |
| `sources` | 22,532 |
| `links` | 230,555 |
| `versions` | 21,579 |
| `assets` | 43,773 |
| `trailers` | 13,859 |
| `subtitles` | 13,635 |
| `items_state` | 37,554 |
| `people` | 25,052 |
| `title_people` | 30,815 |
| `errors` | 256 |
| `review_queue` | 0 |
| `title_age_ratings` | وجود ندارد (اسکیمای ۴) |
| `content_warnings` | وجود ندارد (اسکیمای ۴) |

### تفکیک `titles`

- نوع: فیلم **12,882** / سریال **3,333**.
- مستند: **8,219** / غیرمستند **7,996**.
- منابع: `sources` ۲۲٬۵۳۲ ردیف شامل:
  - Film2Media (f2m): **11,244** ردیف روی **11,157** عنوان
  - ZardFilm (zard): **10,115** ردیف روی **9,928** عنوان
  - TMDB: **1,085** ردیف
  - HexDL: **88** ردیف
- تفاوت `sources` و `titles` طبیعی است: یک عنوان می‌تواند چند منبع داشته باشد و برخی عناوین منبع
  ندارند (۷۲ عنوان بدون منبع، ۵۲ عنوان فقط HexDL در توضیح اختلاف ۱۲۴).

## ۳. اختلاف تاریخی ۱۲۴ عنوان

`REPORTED` در تاریخچه لپ‌تاپ و `VERIFIED` در فاز ۱ روی رایانه اصلی:

- کاتالوگ تاریخی **16,215** عنوان داشت؛ خروجی/گزارش قدیمی **16,091** نشان می‌داد.
- اختلاف: `16,215 − 16,091 = 124`.
- توضیح کامل: **52** عنوان فقط در HexDL + **72** عنوان بدون هیچ منبع = **124**.
- اعداد `zard.site_counters` (از جمله `anime: 124`) با این ۱۲۴ ارتباطی ندارند و نباید با هم اشتباه شوند.
- در محیط لپ‌تاپ این اختلاف بازتولید نشد چون فقط دیتابیس ۵ عنوانی در دسترس بود
  (`EXOBOX_PHASE_01_REPORT_LAPTOP_ARCHIVE.md`).

## ۴. پایگاه‌داده pilot پروژه (`catalog/catalog.sqlite3`)

| جدول/شاخص | مقدار | شاهد |
|---|---|---|
| `titles` | 5 | `VERIFIED` (فاز ۴) |
| `sources` | 4 | `VERIFIED` |
| `links` | 16 | `VERIFIED` |
| `versions` | 3 | `VERIFIED` |
| `assets` | 10 | `VERIFIED` |
| `trailers` | 5 | `VERIFIED` |
| `schema_version` | 3 | `VERIFIED` |
| `scraper_version` | 1.1.0 | `VERIFIED` |
| `manifest.json` | schema 1، scraper 1.0.0، 2026-12-14، 5 titles | محتوای فایل؛ ناسازگار |

## ۵. آمار ممیزی‌ها و رسانه (تولید، ثبت‌شده در گزارش‌ها)

- **ممیزی تکراری فاز ۳:** ۱۷٬۷۶۸ کاندید جفت: `confirmed_duplicate=77`، `high_confidence=148`،
  `ambiguous=3,950`، `conflicting_identity=857`، `legitimate_separate=12,736`؛ ۲۹۱ گروه ID خارجی
  یکسان؛ `fk_violations=0`؛ `integrity_check` رد شد (بیش از ۲۲ دقیقه)؛ زمان 587.086s.
- **ممیزی رسانه فاز ۲:** `assets` 43,773 (43,754 ok)، `trailers` 13,859 / 2,188 با فایل / 2,184 ok؛
  ارجاع یکتا 34,535 / فایل روی دیسک 34,612؛ `missing_files=1`، `empty=0`، `invalid_paths=0`،
  `orphans=78`، `temp=0`، `shared_file_paths=10,691`، `trailer_duplicate_titles=1`.
- **ممیزی رده/امتیاز فاز ۱ (dry-run):** `out_of_range=6`، `precision_suspects=22`،
  `site_mismatch=5,206` (اطلاعاتی)، `missing=1,919`؛ مستند: 7,048 اصلاح پیشنهادی، 770 بازبینی،
  35 صفحه غیرعنوان HexDL.

## ۶. بنچمارک فاز ۳ (ایزوله، ۱۶٬۰۰۰ عنوان مصنوعی، `bench_phase3.json`)

- ساخت داده: 5.27s؛ حجم DB: 14.5 MiB.
- میانه زمان با ایندکس‌های فاز ۳ در برابر بدون آن‌ها:
  - جست‌وجوی فارسی: 1206 در برابر 1159 ms (تفاوت معنادار ندارد)
  - جست‌وجوی انگلیسی: 318 در برابر 690 ms
  - فیلتر ترکیبی (سال/ژانر/منبع/رده/هشدار/رسانه/دانلود): 287 در برابر 26,661 ms (~۹۳ برابر)
  - صفحه‌بندی: 323 در برابر 858 ms
  - `search_titles` قدیمی: 453 در برابر 689 ms
  - `title_detail`: 0.112 در برابر 0.791 ms
  - `stats`: 44.9 در برابر 19,036 ms (~۴۲۴ برابر)
  - `duplicate_audit`: 1541 در برابر 2999 ms
  - `find_title`: 7.04 در برابر 9.55 ms
  - ورود مکرر: 4.835 در برابر 19.553 s
- این اعداد روی داده مصنوعی ایزوله است، نه تولید واقعی؛ مبنای تصمیم ایندکس‌ها بوده‌اند.

## ۷. نکات تفسیر آمار

- `sources` یک ردیف به‌ازای هر صفحه منبع است؛ تعداد عناوین یکتا کمتر است.
- `items_state` صف کشف/کراول است (شامل URLهای discovered/parsed/failed/duplicate) و برابر تعداد
  عناوین نیست.
- `title_people` می‌تواند چند نقش برای یک فرد/عنوان داشته باشد.
- آمار `v_catalog.is_complete` در snapshot تولید جداگانه ثبت نشده است؛ برای محاسبه باید فقط‌خواندنی
  روی کپی/تولید اجرا شود (`NOT VERIFIED` عدد دقیق).

========== END FILE: DATABASE_STATISTICS.md ==========

========== BEGIN FILE: development\CONFIGURATION.md ==========

# پیکربندی EXOBOX

پیکربندی موتور در `catalog_scraper/config.py` (`Settings`, `SiteConfig`) و `sites.yaml` تعریف شده است.
هیچ مسیر/محدودیتی در ماژول‌های دیگر hard-code نمی‌شود. مقادیر حساس در این سند نقل نمی‌شوند.

## ۱. متغیرهای محیطی شناسایی‌شده (`Settings.from_env` — `VERIFIED` از کد)

| متغیر | معنا / پیش‌فرض در کد |
|---|---|
| `CATALOG_ROOT` | ریشه پروژه (پیش‌فرض `PROJECT_ROOT`) |
| `CATALOG_DIR` | پوشه کاتالوگ/دیتابیس/رسانه (پیش‌فرض `<root>/catalog`) |
| `STATE_DIR` | پوشه وضعیت/کوکی/لاگ (پیش‌فرض `<root>/state`) |
| `CATALOG_SITES` | مسیر `sites.yaml` (پیش‌فرض `catalog_scraper/sites.yaml`) |
| `FILM2MEDIA_USERNAME`, `FILM2MEDIA_PASSWORD` (نام‌های قدیمی `F2M_USERNAME`/`F2M_PASSWORD` هم پذیرفته می‌شوند) | اعتبارنامه Film2Media؛ در کد هیچ مقدار پیش‌فرضی ندارد |
| `CATALOG_DELAY_MIN`, `CATALOG_DELAY_MAX` | تأخیر بین درخواست‌ها (پیش‌فرض 1.2 / 2.8 ثانیه) |
| `CATALOG_MAX_RETRIES` | حداکثر تلاش HTTP (پیش‌فرض 4) |
| `CATALOG_TIMEOUT` | timeout درخواست (پیش‌فرض 40 ثانیه) |
| `CATALOG_PROXY` | پراکسی HTTP عمومی (اختیاری) |
| `CATALOG_TMDB_PROXY` | پراکسی مخصوص TMDB/تریلرهای embed |
| `TMDB_API_KEY` | کلید TMDB (اختیاری؛ بدون آن غنی‌سازی TMDB انجام نمی‌شود) |
| `YTDLP_PATH` | مسیر باینری yt-dlp (اختیاری) |
| `FFMPEG_BIN`, `FFPROBE_BIN` | مسیر ffmpeg/ffprobe (پیش‌فرض `ffmpeg`/`ffprobe` در PATH) |
| `CATALOG_VERBOSE` | لاگ پرجزئیات (بولی) |
| `CATALOG_CAPTCHA_NOTIFY` | اعلان/صدا هنگام نیاز به کپچا (بولی؛ پیش‌فرض true) |

- فایل `.env` در ریشه/پکیج به‌صورت محلی بارگذاری می‌شود (`.gitignore` فایل‌های `.env*` را به‌جز
  `.env.example` نادیده می‌گیرد).
- **هشدار امنیتی:** `catalog_scraper/.env.example` و `config.py` مقادیر پیش‌فرض شبیه اعتبارنامه
  واقعی دارند. آن‌ها را در مستندات/گزارش/تست تکرار نکنید؛ چرخش گذرواژه و حذف مقادیر از سورس و
  الگو توصیه می‌شود (`KNOWN_ISSUES`).

## ۲. فیلدهای `Settings` (پیش‌فرض‌ها — `VERIFIED` از کد)

- **مسیرها:** `root`, `catalog_dir`, `state_dir`, `sites_file`, `plugins_dir`؛ خواص `db_path`
  (`<catalog>/catalog.sqlite3`), `catalog`, `state`, `media_dir`, `media_subdir`, `log_path`,
  `cookies_path`, `captcha_path`.
- **سایت‌ها:** `sites` (دیکشنری `SiteConfig`), `only_sites`.
- **HTTP:** `delay_min=1.2`, `delay_max=2.8`, `max_retries=4`, `timeout=40.0`, `user_agent`
  (Chrome 131 روی ویندوز), `proxy`.
- **محدودیت کراول:** `max_pages=0` (همه)، `per_site=0`, `since_hours=0`, `budget_hours=0`,
  `max_items=0`, `fetch_batch=100`, `max_item_attempts=3`, `continuous=False`,
  `cycle_sleep_s=15`, `cycle_images=0`, `cycle_trailers=0`, `fetch_workers=1`,
  `image_workers=8`, `trailer_workers=4`, `lease_seconds=900`, `metadata_only=False`.
- **رسانه/TMDB:** `skip_trailers=False`, `trailers_movies_only=False`, `fetch_srt=False`,
  `allow_ytdlp=False`, `ytdlp_bin=""`, `tmdb_api_key=""`, `tmdb_proxy=""`, `tmdb_enabled=True`,
  `trailer_max_mb=300`, `trailer_max_duration_s=300`, `trailer_target_mb=8`,
  `ffmpeg_bin="ffmpeg"`, `ffprobe_bin="ffprobe"`.
- **متفرقه:** `save_html=False`, `verbose=False`, `captcha_retries=5`, `captcha_mode="local"`,
  `captcha_timeout=300.0`, `captcha_open=True`, `captcha_notify=True`, `dry_run=False`,
  `refresh_title_id=""`, `refresh_url=""`.

## ۳. `sites.yaml` (`VERIFIED`)

کلیدهای `f2m` و `zard` با فیلدهای `SiteConfig`: `label`, `base_url`, `aliases`,
`requires_login`, `requires_iran_ip`, `login_url`, `profile_url`, `listing_pages`, `pagination`,
`persons_listing`, `item_path_regex`, `skip_path_regex`, `gateway_quality`, `trailer_search`,
`sitemap_url`, `counters`.
- `SiteConfig.canonical(url)` دامنه‌های alias را به base فعلی نگاشت می‌کند.
- `gateway_quality` زرد: `4=720`, `3=480`, `5=1080` (۱۰۸۰ به لینک تبدیل نمی‌شود).
- `counters` فقط آمار است؛ مقدار `anime: 124` ارتباطی با اختلاف ۱۲۴ عنوانی ندارد.

## ۴. پیکربندی برنامه دسکتاپ

- تنظیمات برنامه در `settings.json`/پایگاه‌داده `cinematec.db` (AppData) و در `src-tauri` مدیریت
  می‌شود؛ `storage_dir` تولید به `D:\DOWNBOX\data` اشاره می‌کند (`REPORTED`).
- کلید `desktop` در `package.json` (`tauri.conf.json`) شناسه برنامه را `com.cinematec.organizer`
  تعیین می‌کند (`REPORTED` از مسیر AppData و فایل config؛ جزئیات دقیق برای بیلد `NOT VERIFIED`).
- متغیرهای `.env.example` ریشه (مثل `GEMINI_API_KEY`/`APP_URL`) مربوط به بخش وب/AI Studio هستند و
  در موتور کاتالوگ استفاده نمی‌شوند.

## ۵. اولویت و اعتبارسنجی

- مقدار پیش‌فرض → `.env`/محیط → `sites.yaml` → آرگومان‌های CLI (`Settings.apply_cli`).
- مقادیر نامعتبر بولی/عدد به پیش‌فرض برمی‌گردند (`_bool`, `_int`, `_float`)؛ خطای پیکربندی جدی
  `ConfigError` می‌دهد.
- برای تست‌ها، `CATALOG_DIR`/`STATE_DIR` موقت تنظیم کنید تا هرگز به مسیر تولید اشاره نکند.

========== END FILE: CONFIGURATION.md ==========

========== BEGIN FILE: development\DEVELOPMENT_SETUP.md ==========

# راه‌اندازی محیط توسعه EXOBOX

## پیش‌نیازها

- Windows 10/11 (محیط اولیه؛ Git Bash/PowerShell).
- Python 3.13.x (در رایانه اصلی: 3.13.14) + کتابخانه‌های `catalog_scraper/requirements.txt`.
- Node.js/npm (در رایانه اصلی: Node v26.13.0؛ `package-lock.json` موجود).
- ffmpeg و ffprobe در PATH یا از طریق `FFMPEG_BIN`/`FFPROBE_BIN` (در رایانه اصلی: 9.0.2-full_build).
- برای بخش دسکتاپ: Rust/Cargo سازگار با `rust-version = "1.77.2"` و زنجیره Tauri v2 (در رایانه اصلی
  نصب نیست؛ بیلد `BLOCKED`).
- مخزن Git وجود ندارد؛ برای تغییرات، بکاپ/کپی زمان‌دار بگیرید.

## نصب وابستگی‌ها

```bash
python -m pip install -r catalog_scraper/requirements.txt
npm ci
```

> اگر `pip`/`npm` در دسترس نیست، ابتدا محیط Python/Node را بررسی کنید. هیچ‌کدام از دستورهای بالا
> در فاز ۴ برای تغییر محیط اجرا نشدند؛ وابستگی‌ها از قبل موجود بودند (`VERIFIED` با اجرای تست‌ها و tsc).

## دستورهای کاری متداول

```bash
# تست کامل پایتون (باید همه پاس شوند؛ تست‌های بومی نیازمند ffmpeg/ffprobe هستند)
python -m pytest catalog_scraper/tests -q

# بررسی تایپ و لینت فرانت‌اند
npx tsc --noEmit
npm run lint

# بررسی سینتکس پایتون
python -m compileall -q catalog_scraper scripts/audit_duplicates.py scripts/bench_phase3.py

# اعتبارسنجی مستندات (فاز ۴)
python scripts/validate_docs.py

# CLI موتور کاتالوگ
python -m catalog_scraper --help
python -m catalog_scraper report
python -m catalog_scraper storage --json
python -m catalog_scraper plugins
python -m catalog_scraper preflight
python -m catalog_scraper pilot --metadata-only
python -m catalog_scraper run-all --metadata-only
```

- اجرای برنامه وب/توسعه: `npm run dev` یا `npm run vite:dev`.
- بیلد وب: `npm run build`.
- دسکتاپ (نیازمند Rust): `npm run desktop:dev` / `npm run desktop:build` (`BLOCKED` در این محیط).
- CLI فازها/گزینه‌ها را با `python -m catalog_scraper --help` ببینید؛ تنظیمات از `.env` و
  `catalog_scraper/sites.yaml` و آرگومان‌ها می‌آیند ([CONFIGURATION.md](CONFIGURATION.md)).

## ساختار تست‌ها

- ۲۶ فایل تست در `catalog_scraper/tests/` با ۱۷۳ تابع تست (در اجرای فعلی ۲۱۶ مورد به‌دلیل
  parametrize/زیرتست‌ها). تست‌های ایزوله از دیتابیس/پوشه موقت استفاده می‌کنند.
- تست‌های بومی فاز ۲ به ffmpeg/ffprobe و برخی رفتارهای ویندوز (قفل فایل) وابسته‌اند؛ در نبود
  ابزار skip می‌شوند اما در رایانه اصلی اجرا و پاس شدند.
- تست‌های Rust در `src-tauri/src/backend_tests.rs` وجود دارند ولی اجرا نشده‌اند (`NOT VERIFIED`).

## قواعد کاری

- **هرگز** روی `D:\DOWNBOX\data\catalog.sqlite3` یا `catalog/catalog.sqlite3` تست/مهاجرت/تعمیر اجرا
  نکنید؛ برای تست از مسیر موقت (`CATALOG_DIR`/`STATE_DIR` یا fixtureهای تست) استفاده کنید.
- هر تغیير کد: تست مرتبط + بررسی کامل در صورت امکان + به‌روزرسانی مستندات/باگ‌ها/CHANGELOG طبق
  `docs/README.md`.
- داده حساس (`state/cookies_*.json`, `.env`, کلیدها) را در تست/لاگ/مستندات قرار ندهید.
- برای گزارش‌های موقت، فایل‌های شاهد را در `docs/qa/` نگه دارید نه پوشه‌های سیستمی.

========== END FILE: DEVELOPMENT_SETUP.md ==========

========== BEGIN FILE: development\TROUBLESHOOTING.md ==========

# عیب‌یابی EXOBOX

## ۱. خطاهای محیط/بیلد

| نشانه | علت | راه‌حل ایمن |
|---|---|---|
| `cargo: command not found` / `rustc: command not found` | Rust نصب نیست | نصب Rust/Cargo (سازگار با `rust-version 1.77.2`) و زنجیره بیلد Tauri؛ تا آن زمان تست/بیلد دسکتاپ را `NOT VERIFIED` ثبت کنید |
| `fatal: not a git repository` | پروژه مخزن Git ندارد | تغییرات را دستی/بکاپ‌محور مدیریت کنید؛ برای diff از کپی زمان‌دار استفاده کنید |
| تست‌های بومی skip می‌شوند | ffmpeg/ffprobe در PATH نیست | `ffmpeg -version` را بررسی و در PATH قرار دهید یا `FFMPEG_BIN`/`FFPROBE_BIN` را ست کنید |
| `npx tsc --noEmit` خطا می‌دهد | ناسازگاری تایپ/وابستگی | `npm ci` و بررسی خطاهای TS؛ تایپ‌چک قبلی خروج ۰ داشته |
| خطای `ConfigError` | yaml/env نامعتبر | `sites.yaml` و متغیرهای `CATALOG_*` را بررسی کنید؛ مقادیر بولی/عدد را درست وارد کنید |

## ۲. خطاهای شبکه/منابع

| نشانه | علت | راه‌حل |
|---|---|---|
| Zard HTTP 451 / `GeoBlocked` | IP غیرایرانی | روی شبکه ایران اجرا کنید؛ این خطا فقط worker همان منبع را متوقف می‌کند (تست‌شده) |
| چالش Cloudflare/Anubis یا `Blocked` | محافظ سایت | درخواست را متوقف کنید، تأخیر را افزایش دهید، از IP/مرورگر معتبر/کپچا استفاده کنید؛ تست‌ها `Blocked` را پوشش می‌دهند |
| `AuthExpired`/`LoginError`/`CaptchaAborted` | ورود/کپچای F2M | `state/cookies_*.json` را بررسی/تازه‌سازی کنید؛ `captcha_mode` را روی فایل/مرورگر محلی قرار دهید؛ اعتبارنامه‌ها را در لاگ چاپ نکنید |
| 429 یا timeout مکرر | محدودیت نرخ/شبکه | `CATALOG_DELAY_*`/`CATALOG_TIMEOUT` را تنظیم کنید؛ `errors` را با `resolve_error`/retry بررسی کنید |
| `DownloadRefused` | تلاش برای دانلود فیلم/قسمت | این رفتار عمدی است؛ فقط تریلر کوتاه/تصویر مجاز است |

## ۳. خطاهای دیتابیس/ذخیره‌سازی

| نشانه | علت | راه‌حل |
|---|---|---|
| `SchemaVersionError` | دیتابیس جدیدتر از کد | کد را به‌روزرسانی کنید؛ هرگز نسخه جدیدتر را با کد قدیمی باز/مهاجرت نکنید |
| `malformed`/`database is locked`/کندی شدید | WAL/نوشتن هم‌زمان/دیسک کند | نویسنده‌ها را متوقف کنید؛ کپی/بکاپ بگیرید؛ `busy_timeout=30000` و `tx`/rollback را بررسی کنید |
| `PRAGMA integrity_check` روی تولید hangs | WAL فعال/حجم ۴۰۰MB/رقابت | روی بکاپ آفلاین اجرا کنید؛ روی فایل زنده اجرا نکنید |
| `missing`/`orphans` رسانه | جابه‌جایی/حذف دستی/ادغام قدیمی | گزارش `audit_media_consistency.py` بگیرید؛ چیزی را خودکار حذف/دانلود نکنید |
| خطای WinError 32/5 هنگام جایگزینی | فایل باز/قفل ویندوز | `FileReplacementError` را بررسی؛ برنامه بازدارنده را ببندید؛ `media_state` نباید قفل را `missing` فرض کند |
| `DatabaseError: attempt to write a readonly database` | باز کردن تولید با `mode=ro` | عمدی است؛ برای تست از DB موقت استفاده کنید و هرگز تولید را برای تست قابل‌نوشتن نکنید |

## ۴. خطاهای داده/پارسر

| نشانه | علت | راه‌حل |
|---|---|---|
| `ParseHealthError`/صفر شدن آیتم‌ها | تغییر ساختار HTML منبع | fixture واقعی جدید بگیرید، پارسر را اصلاح و تست اضافه کنید؛ منبع را غیرفعال/محدود کنید |
| عنوان/سال اشتباه ادغام شده | شباهت نام/سال/شناسه متناقض | `find_title`/`_conflicting_ids` و تست‌های هویت را بررسی کنید؛ موارد مشکوک به `review_queue`؛ ادغام فقط با dry-run و بکاپ |
| `completeness` یا پرچم مستند صفر شد | پاسخ ناقص/رفرش قدیمی | کد فعلی با max حفظ می‌کند؛ تست `test_idempotent_ingestion_keeps_completeness` و `test_phase2_metadata_quality` را ببینید؛ رگرسیون را با تست ثبت کنید |
| امتیاز IMDb اشتباه | نگاشت امتیاز سایت/TMDB به IMDb | `_clean_payload` و `tmdb.enrich_title`؛ داده تاریخی با `audit_ratings.py`/`repair_ratings.py` (dry-run) |

## ۵. خطاهای مستندات/اعتبارسنجی

- `python scripts/validate_docs.py` را اجرا کنید؛ پیام‌ها لینک شکسته، فایل/تابع/جدول/ستون ناموجود،
  تست ناموجود، یا اسرار را نشان می‌دهند. اصلاح را در سورس/مستند انجام دهید، نه با حذف بررسی.
- اگر خطای «جدول/ستون در DATABASE_SCHEMA نیست» آمد، اسکیما را از `Store` تازه بازتولید/مقایسه کنید.
- برای مسیرهای دارای فاصله در Git Bash از نقل‌قول و `/` استفاده کنید؛ برای PowerShell فایل `.ps1`
  بسازید.

## ۶. بازیابی سریع

1. تولید را دست نزنید؛ از کاتالوگ/state کپی بگیرید.
2. تست‌های ایزوله (`pytest -q`) و `compileall` را اجرا کنید تا خرابی کد/محیط مشخص شود.
3. اگر داده خراب است، از بکاپ سالم طبق [BACKUP_AND_RESTORE](../database/DATABASE_BACKUP_AND_RESTORE.md)
   بازیابی کنید.
4. یافته را در [BUG_REGISTER](../qa/BUG_REGISTER.md) و [KNOWN_ISSUES](../qa/KNOWN_ISSUES.md) ثبت کنید.

========== END FILE: TROUBLESHOOTING.md ==========

========== BEGIN FILE: development\WINDOWS_ENVIRONMENT.md ==========

# محیط ویندوز (رایانه اصلی)

## مشخصات ثبت‌شده (`docs/qa/PRIMARY_COMPUTER_RECOVERY.md` — `VERIFIED`/`REPORTED`)

| مورد | مقدار |
|---|---|
| میزبان | Windows، `MINGW64_NT-10.0-26300` (Git Bash) |
| نام میزبان | `Rayaneh_Komak` (در گزارش بازیابی؛ نام لپ‌تاپ قبلی `DESKTOP-FANNLUQ`) |
| پوشه پروژه | `G:\ExoBox\exobox apps 2\orgnizerbox` روی `G:` محلی |
| Python | 3.13.14 |
| Node | v26.13.0 |
| ffmpeg/ffprobe | 9.0.2-full_build-www.gyan.dev |
| Rust/Cargo | نصب نیست (`cargo`/`rustc: command not found`) |
| Git | مخزن Git نیست (`fatal: not a git repository`) |
| ذخیره‌سازی کاتالوگ | `D:\DOWNBOX\data\catalog.sqlite3` (+WAL ~84MB) |
| وضعیت برنامه | در زمان بازیابی، برنامه در حال اجرا بود (`REPORTED`؛ در فاز ۴ بررسی نشد) |

## نکات محیطی

- **فاصله در مسیر:** مسیر پروژه شامل فاصله (`exobox apps 2`) است؛ در دستورهای bash مسیرها را
  نقل‌قول کنید (`"G:/ExoBox/exobox apps 2/orgnizerbox"`).
- **تبدیل مسیر Git Bash:** آرگومان‌های شروع‌شونده با `/` ممکن است به مسیر ویندوزی تبدیل شوند؛ برای
  سوییچ‌های بومی از `MSYS2_ARG_CONV_EXCL='*'` یا فایل `.ps1`/`.cmd` استفاده کنید.
- **PowerShell:** دستورهای چندخطی/دارای نقل‌قول را در فایل `.ps1` بنویسید و با
  `powershell.exe -NoProfile -ExecutionPolicy Bypass -File script.ps1` اجرا کنید؛ از قرار دادن
  PowerShell در نقل‌قول دوتایی bash خودداری کنید.
- **قفل فایل ویندوز (WinError 32/5):** هنگام جایگزینی فایل باز/قفل، `integrity.atomic_replace` و
  تست‌های بومی رفتار تلاش مجدد/خطا را پوشش می‌دهند؛ `FileReplacementError` را نادیده نگیرید.
- **کنسول/UTF-8:** برای متن فارسی در ترمینال، کدگذاری UTF-8 را رعایت کنید (تاریخچه فاز ۳ قدیمی
  مشکلات UTF-8 کنسول را اصلاح کرده بود؛ `REPORTED`).
- **دیتابیس زنده + WAL:** کپی خام `catalog.sqlite3` بدون WAL ناقص است؛ همیشه `sqlite3.backup` یا
  توقف نویسنده‌ها. اجرای `PRAGMA integrity_check` روی فایل زنده با WAL فعال در این محیط بیش از ۲۲
  دقیقه طول کشید و ناتمام ماند؛ آن را روی بکاپ آفلاین اجرا کنید.
- **مسیرهای AppData:** `%APPDATA%\com.cinematec.organizer\` شامل `cinematec.db` و
  `scrapers\hexdl_documentary (1).py` و کوکی‌های حالت موتور در `state/` پروژه است. محتوای حساس
  نباید در مستندات/کامیت بیاید.
- **پوشه موقت:** تست‌ها/ممیزی‌ها از پوشه‌های موقت سیستم استفاده می‌کنند؛ فایل‌های موقت را پس از کار
  پاک کنید. ابزارهای گزارش موقت در `/tmp` (Git Bash) قابل استفاده‌اند اما شواهد ماندگار باید در
  `docs/qa/` ذخیره شوند.

## تفاوت با محیط لپ‌تاپ قبلی

- در لپ‌تاپ (`DESKTOP-FANNLUQ`) یک کپی کاری در `Temp` و فقط دیتابیس ۵ عنوانی وجود داشت؛ اعداد
  تاریخی ۱۶٬۲۱۵ بازتولید نشد و گزارش لپ‌تاپ به‌عنوان شاهد بایگانی شد
  (`docs/qa/EXOBOX_PHASE_01_REPORT_LAPTOP_ARCHIVE.md` و `..._02_...`).
- روی رایانه اصلی، دیتابیس تولید ۴۰۰MB+ و پایگاه‌داده برنامه `cinematec.db` (۷۷MB) شناسایی شدند.

## محدودیت‌ها

- `cargo`/`rustc` و ابزارهای بیلد Visual Studio/WebView2 برای Tauri بررسی/تأیید نشدند؛ هرگونه بیلد
  دسکتاپ نیازمند نصب آن‌ها و تست جداگانه است.
- IP شبکه از ایران نبود (Zard 451)؛ برای تست زنده منابع باید روی شبکه ایران اجرا شود.

========== END FILE: WINDOWS_ENVIRONMENT.md ==========

========== BEGIN FILE: handover\AI_HANDOVER.md ==========

# AI_HANDOVER — EXOBOX (بهینه برای مصرف زمینه عامل هوش مصنوعی)

> تاریخ: ۲۰۲۶-۱۲-۲۰ | مسیر پروژه: `G:\ExoBox\exobox apps 2\orgnizerbox` | Git: ندارد |
> **این فایل را اول بخوانید؛ سپس فقط اسناد مرتبط با تسک را باز کنید.**

## ۱. هویت و هدف

- **EXOBOX / سینماتک مک (Cinematec Organizer)**؛ برنامه دسکتاپ Tauri v2 (Rust + React/TS) برای
  آرشیو/مرتب‌سازی فایل‌های ویدئویی روی چند هارد + موتور کاتالوگ پایتون (`catalog_scraper`) برای
  ساخت کاتالوگ فیلم/سریال از f2m و zard و افزونه‌ها در SQLite.
- نسخه‌ها: `package.json` و `src-tauri/Cargo.toml` = `1.1.6`؛ موتور: `SCRAPER_VERSION="1.1.3"`،
  `SCHEMA_VERSION=5` (در `catalog_scraper/store.py`).
- زبان مستندات: توضیح فارسی؛ شناسه/فایل/تابع/دستور/وضعیت انگلیسی. برچسب‌های شواهد:
  `VERIFIED`, `PARTIALLY VERIFIED`, `REPORTED`, `INFERRED`, `NOT VERIFIED`, `UNKNOWN`, `FAILED`, `BLOCKED`.

## ۲. نیازمندی‌های کسب‌وکار (خلاصه)

1. کاتالوگ کامل و قابل‌جست‌وجو از f2m/zard/HexDL، بدون دانلود فیلم/قسمت (فقط متادیتا/لینک/رسانه کوتاه).
2. لینک‌ها فقط ۴۸۰/۷۲۰؛ ۱۰۸۰ فقط `has_1080`؛ صدا فقط `dubbed_dual`/`hardsub`؛ نسخه یکتا
   `(title_id,audio,season)`.
3. یک اثر = یک عنوان کانونیکال؛ ادغام شواهد‌محور؛ جلوگیری از ادغام remake/نوع/ID متعارض.
4. متادیتای ایمن: رده سنی/هشدار شواهد‌محور با اولویت دستی/تعارض؛ اعتبارسنجی عددی؛ TMDB ≠ IMDb؛
   رفرش ناقص داده معتبر را پاک نکند؛ `completeness`/پرچم‌ها max.
5. رسانه معتبر (WebP/MP4)، تریلر با حفظ رزولوشن و سقف بیت‌ریت، جایگزینی اتمیک/قفل، حالت‌های صریح
   دسترسی/دانلود (قطع درایو/قفل → حفظ ارجاع، بدون حذف/دانلود خودکار).
6. **ایمنی داده:** دیتابیس تولید `D:\DOWNBOX\data\catalog.sqlite3` فقط‌خواندنی؛ هیچ نوشتن/مهاجرت/
   تعمیر/ادغام بدون بکاپ + آزمون کپی + تأیید صریح کاربر. اسرار در مستند/لاگ نیاید.
7. مستندسازی فاز ۴ بخشی دائمی از هر تغییر آینده است.

## ۳. پشته فناوری

Python 3.13.14 + SQLite FTS5/WAL + requests/bs4/lxml/PyYAML/Pillow/jdatetime؛ Node v26.13.0 +
React 19/Vite 8/TS 7/Tailwind 4/Express؛ Rust (Tauri v2، sqlx/sqlite، tokio، reqwest، scraper،
jwalk) با `rust-version 1.77.2` **اما cargo/rustc نصب نیست**؛ ffmpeg/ffprobe 9.0.2 نصب است.

## ۴. معماری و پوشه‌های مهم

- `catalog_scraper/` — موتور: `cli.py` → `runner.py`/`pipeline.py` → `discovery.py`, `auth.py`,
  `http.py`, `parsers/{f2m,zard,common}.py`, `metadata.py`, `age_rating.py`, `people.py`,
  `tmdb.py`, `store.py`, `media.py`, `media_state.py`, `integrity.py`, `plugins.py`, `qa.py`,
  `utils.py`, `sites.yaml`, `tests/`.
- `src-tauri/src/` — `main.rs`/`lib.rs` (ثبت فرمان‌ها)، `commands/*` (~۲۴ ماژول: catalog, media,
  film2media, local_assets, drives, mover, settings, ...)، `db/mod.rs` (`cinematec.db`)،
  `backend_tests.rs`.
- `src/` + `server.ts` — UI React/Express؛ `scripts/` — ممیزی/تعمیر/بنچمارک/مرج/`validate_docs.py`.
- `docs/` — مرجع کامل (از `docs/README.md`). `catalog/` — pilot DB ۵ عنوانی (schema 3).
- `D:\DOWNBOX\data\catalog.sqlite3` — تولید اسکیمای ۴، ۱۶٬۲۱۵ عنوان (+WAL ~84MB).
- `%APPDATA%\com.cinematec.organizer\` — `cinematec.db` (کتابخانه برنامه، جدا) و افزونه HexDL.

## ۵. نقاط ورود

- برنامه: `src-tauri/src/main.rs`/`lib.rs` (`invoke_handler`)؛ UI `src/`.
- موتور: `python -m catalog_scraper ...` (`__main__.py`/`cli.main`).
- ابزارها: `python scripts/audit_duplicates.py`, `audit_media_consistency.py`, `audit_ratings.py`,
  `repair_documentary.py`, `repair_ratings.py`, `merge_catalog_dbs.py`, `bench_phase3.py`,
  `validate_docs.py`.

## ۶. منابع و قواعد استخراج

- **f2m**: `https://www.rayanvand.top`، نیازمند ورود/کپچا + IP ایران؛ پارسر `parsers/f2m.py`.
- **zard**: `https://zardfilm.in`، بدون ورود، نیازمند IP ایران (از IP غیرایرانی 451)؛
  `gateway_quality`: 4=720/3=480/5=1080؛ `parsers/zard.py`.
- **hexdl**: افزونه واردات دستی `scripts/plugins/hexdl_documentary.py` (نسخه AppData)؛
  پرچم مستند و IMDb را اصلاح کرده؛ ۸۸ منبع/۳۵ صفحه غیرعنوان در تولید.
- **TMDB**: `tmdb.enrich_title` فقط فیلد خالی؛ امتیاز در `meta_json.tmdb` نه `imdb_rating`.
- منبع جدید: [SOURCE_INTEGRATION_GUIDE.md](../scrapers/SOURCE_INTEGRATION_GUIDE.md).

## ۷. کارهای تمام‌شده و اصلاحات تأییدشده

- **فاز ۱:** بکاپ سالم تولید (sha256 `b5f71523...`، 416,813,056 B)؛ توضیح اختلاف ۱۲۴ = ۵۲ HexDL-only
  + ۷۲ بدون منبع؛ اصلاح HexDL/Zard/http/stats/migration؛ اسکریپت‌های dry-run؛ ۱۷۰ پاس.
- **فاز ۲:** رده/هشدار (اسکیمای ۵)، اعتبارسنجی عددی، TMDB/IMDb، حفظ `is_documentary`، رد placeholder،
  تست‌های بومی ffmpeg (۱۲ تابع/۱۹ مورد)، ممیزی رسانه؛ ۲۰۵ پاس.
- **فاز ۳:** هویت/ادغام، `completeness` max، لاگ ساخت‌یافته/redaction، حالت‌های `media_state`، قفل
  دانلود، جست‌وجو/ایندکس‌ها، ممیزی تکراری بهینه/سخت‌گیر (تولید: ۱۶٬۲۱۵ عنوان، ۱۷٬۷۶۸ کاندید،
  ۷۷ confirmed/۱۴۸ high/۳٬۹۵۰ ambiguous/۸۵۷ conflicting/۱۲٬۷۳۶ separate، ۲۹۱ گروه ID، FK=0، ۵۸۷s)،
  بنچمارک ۱۶k (ترکیبی ۲۸۷ms vs 26,661ms؛ آمار ۴۴٫۹ms vs 19,036ms؛ فارسی ۱٬۲۰۶ms vs ۱٬۱۵۹ms)؛ ۲۱۶ پاس.
- **فاز ۴:** مستندات کامل `docs/`، باگ‌ها (`EXO-BUG-0001..0021`)، CHANGELOG (`CHG-1001..4004`)،
  `scripts/validate_docs.py`، ممیزی/گزارش فاز ۴.

## ۸. آخرین نتایج واقعی (۲۰۲۶-۱۲-۲۰)

- `python -m pytest catalog_scraper/tests -q` → **216 passed in 24.76s** (`docs/qa/phase4_full_tests.log`).
- `npx tsc --noEmit` → exit 0 (`docs/qa/phase4_tsc.log`)؛ `compileall` → exit 0.
- `python scripts/validate_docs.py` → نتیجه در [DOCUMENTATION_AUDIT.md](../qa/DOCUMENTATION_AUDIT.md).
- Rust/Tauri: `BLOCKED` (cargo/rustc نیست). UI/زنده منابع: `NOT VERIFIED`. تولید: دست‌نخورده (schema 4).

## ۹. نواقص/محدودیت‌های باز

- تولید schema 4 در برابر کد schema 5 (جداول `title_age_ratings`/`content_warnings`/ستون
  `age_rating_status`/ایندکس‌ها نیست) → EXO-BUG-0016.
- داده تاریخی آلوده: ۷٬۰۴۸/۷۷۰ مستند، ۶ خارج بازه، ۲۲ مشکوک، ۳۵ غیرعنوان، ۲۲۹ منبع تکراری؛
  رسانه: ۱ ناموجود، ۷۸ یتیم، ۱۰٬۶۹۱ مشترک (۷۵۶ بین عنوان‌ها)، ۱ عنوان با دو تریلر ok.
- pilot schema 3 و manifest schema 1/نسخه 1.0.0 ناسازگار (EXO-BUG-0017).
- `PRAGMA integrity_check` کامل تولید روی فایل زنده تمام نشد (>۲۲ دقیقه)؛ روی بکاپ/کپی آفلاین
  اجرا شود (EXO-BUG-0021).
- اعتبارنامه‌های پیش‌فرض شبیه واقعی در `catalog_scraper/config.py` و `.env.example`
  (EXO-BUG-0020)؛ مقادیر در مستندات تکرار نشد؛ چرخش/حذف لازم است.
- تریلرهای قدیمی بازفشرده نشده؛ موتور دانلود جدید/چند-هاردی کاتالوگ به تعویق افتاده؛ جست‌وجوی
  فارسی full scan است.

## ۱۰. تصمیم‌های کلیدی (خلاصه)

SQLite/WAL تک‌دیتابیس؛ شناسه کانونیکال پایدار + ادغام محافظه‌کار؛ سلسله‌مراتب
titles→sources/versions→links؛ شواهد رده/هشدار جدا بدون اولویت جهانی منبع؛ رسانه نسبی/اتمیک؛
سیاست تریلر حفظ رزولوشن (CRF30/CRF32 + سقف 900/1600/2800/4500 kbps)؛ Python engine + پل Rust؛
ممیزی تکراری فقط‌خواندنی؛ حالت‌های صریح دسترسی؛ لاگ ساخت‌یافته؛ ایندکس هدفمند با پذیرش موقت
full scan فارسی؛ عدم تغییر Rust در نبود بیلد؛ مستندسازی اجباری. جزئیات: [ARCHITECTURE_DECISIONS.md](../architecture/ARCHITECTURE_DECISIONS.md).

## ۱۱. ویژگی‌های به تعویق افتاده/خارج از محدوده

موتور دانلود جدید، توزیع چند-هاردی کاتالوگ، UI تبلت، Telegram، بازطراحی/تغییر فریم‌ورک،
بازفشرده‌سازی انبوه تریلرهای قدیمی، بهینه‌سازی FTS فارسی (PLANNED)، پرووننس کامل IMDb/فصل.

## ۱۲. دستورهای تست/عملیاتی

```bash
python -m pytest catalog_scraper/tests -q
npx tsc --noEmit && npm run lint
python -m compileall -q catalog_scraper scripts/audit_duplicates.py scripts/bench_phase3.py
python scripts/validate_docs.py
python -m catalog_scraper --help
python scripts/audit_media_consistency.py   # فقط‌خواندنی
# Rust (پس از نصب ابزار): cargo test --manifest-path src-tauri/Cargo.toml
```

## ۱۳. پشتیبان‌گیری

بکاپ بومی SQLite (`sqlite3.Connection.backup`) از تولید (نه کپی خام در حین WAL)؛ اجرای
`PRAGMA integrity_check; PRAGMA foreign_key_check;` روی بکاپ؛ ثبت sha256/اندازه؛ بکاپ موجود فاز ۱:
`docs/qa/backups/catalog-pre-phase1-20261220-100003.sqlite3` (416,813,056 B، سالم). روش و بازیابی:
[DATABASE_BACKUP_AND_RESTORE.md](../database/DATABASE_BACKUP_AND_RESTORE.md).

## ۱۴. کارهای بعدی اولویت‌دار

1. تأیید کاربر → بکاپ تازه → آزمون مهاجرت روی کپی → مهاجرت تولید ۴→۵ → تعمیر/بازبینی خشک و
   کنترل‌شده داده (TASK-001..006).
2. نصب Rust/بیلد/تست دسکتاپ و UI (TASK-007/008).
3. تست زنده منابع روی IP ایران (TASK-009).
4. رفع امنیتی اعتبارنامه‌ها (TASK-010).
5. بازبینی تکراری‌ها/رسانه/بهینه‌سازی فارسی/پرووننس (TASK-011..017).
فهرست کامل: [EXOBOX_AUTONOMOUS_TASK_QUEUE.md](../qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md) و
[NEXT_ACTIONS.md](NEXT_ACTIONS.md).

## ۱۵. دستورالعمل ادامه/بازیابی

1. این فایل را بخوان؛ سپس [EXOBOX_CURRENT_STATE.md](../qa/EXOBOX_CURRENT_STATE.md) و
   [RESUME_INSTRUCTIONS.md](RESUME_INSTRUCTIONS.md).
2. هرگز روی دیتابیس تولید/پایلوت نباید بنویسد مگر با بکاپ + آزمون کپی + تأیید صریح کاربر.
3. قبل از تغییر: تست فعلی (`pytest`) و بررسی `cargo`/ffmpeg؛ بعد از تغییر: تست/تایپ‌چک/کامپایل و
   `validate_docs.py`؛ به‌روزرسانی `BUG_REGISTER`, `CHANGELOG`, `TEST_RESULTS`, `CURRENT_STATE`,
   `TASK_QUEUE`, `NEXT_ACTIONS`.
4. اسرار (کوکی/گذرواژه/کلید) را نخوان/چاپ/مستند نکن؛ `.env*` و `state/` حساس‌اند.

========== END FILE: AI_HANDOVER.md ==========

========== BEGIN FILE: handover\DEVELOPER_HANDOVER.md ==========

# تحویل به توسعه‌دهنده EXOBOX

## ۱. از کجا شروع کنیم

1. [AI_HANDOVER.md](AI_HANDOVER.md) (خلاصه کامل و سریع).
2. [PROJECT_OVERVIEW.md](../project/PROJECT_OVERVIEW.md) و [SYSTEM_ARCHITECTURE.md](../architecture/SYSTEM_ARCHITECTURE.md).
3. [DATABASE_OVERVIEW.md](../database/DATABASE_OVERVIEW.md) و [DATABASE_SCHEMA.md](../database/DATABASE_SCHEMA.md).
4. [BUG_REGISTER.md](../qa/BUG_REGISTER.md) و [KNOWN_ISSUES.md](../qa/KNOWN_ISSUES.md).
5. [NEXT_ACTIONS.md](NEXT_ACTIONS.md).

## ۲. وضعیت واقعی پروژه

- **موتور پایتون:** بالغ و تست‌شده؛ ۲۱۶ تست پاس در ۲۴٫۷۶s (اجرای فاز ۴). اسکیما ۵ در کد.
- **تولید:** `D:\DOWNBOX\data\catalog.sqlite3` (schema 4، ۱۶٬۲۱۵ عنوان) دست‌نخورده؛ هر تغییر
  ساختاری/داده‌ای نیازمند بکاپ + آزمون روی کپی + تأیید صریح کاربر است.
- **دسکتاپ/UI:** کد Rust/Tauri و React موجود است، اما بیلد Rust اجرا نشده (`cargo`/`rustc` نیست) و UI
  تست نشده؛ `tsc --noEmit` تنها بررسی پاس‌شده است.
- **منابع زنده:** Zard از IP غیرایرانی 451 می‌دهد؛ F2M/HexDL/TMDB زنده تست نشده‌اند.

## ۳. محیط و ابزار

- Windows + Git Bash (`MINGW64_NT...`)؛ مسیر پروژه فضای خالی دارد → نقل‌قول مسیرها.
- Python 3.13.14، Node v26.13.0، ffmpeg/ffprobe 9.0.2؛ Rust را باید نصب کنید (`rust-version 1.77.2`).
- برای PowerShell از فایل `.ps1` با `-File` استفاده کنید؛ سوییچ‌های `/` در Git Bash را با
  `MSYS2_ARG_CONV_EXCL='*'` یا فایل اجرا کنید.
- هیچ Git repository وجود ندارد؛ تغییرات را با بکاپ/نسخه زمان‌دار مدیریت کنید.
- راهنمای کامل: [WINDOWS_ENVIRONMENT.md](../development/WINDOWS_ENVIRONMENT.md) و
  [DEVELOPMENT_SETUP.md](../development/DEVELOPMENT_SETUP.md).

## ۴. قواعد غیرقابل‌مذاکره

1. **هرگز روی تولید یا `catalog/catalog.sqlite3` تست/مهاجرت/تعمیر/ادغام اجرا نکنید.**
2. **بکاپ بومی SQLite** قبل از هر نوشتن؛ `integrity_check`/`foreign_key_check` روی بکاپ.
3. **تفکیک شواهد:** هر ادعا/عدد در مستندات باید منبع/برچسب `VERIFIED`/`REPORTED`/... داشته باشد؛
   نتیجه تست skip/اجرا‌نشده را پاس گزارش نکنید.
4. **اسرار:** `state/cookies_*.json`, `.env`, کلیدها را در کد/لاگ/مستند/تست قرار ندهید. مقادیر
   پیش‌فرض `config.py`/`.env.example` را افشا نکنید (EXO-BUG-0020).
5. **مستندسازی بخشی از تغییر است:** پس از هر تغییر: `BUG_REGISTER`, `CHANGELOG`, `TEST_RESULTS`,
   `CURRENT_STATE`, `TASK_QUEUE`, `NEXT_ACTIONS` و اسناد فنی مرتبط؛ `python scripts/validate_docs.py`.
6. خارج از محدوده فعلی: بازطراحی UI/فریم‌ورک، موتور دانلود جدید، توزیع چند-هاردی کاتالوگ،
   بازفشرده‌سازی انبوه تریلرهای قدیمی بدون تصمیم کاربر.

## ۵. نقشه کد و مسئولیت‌ها

- **ورود CLI:** `catalog_scraper/cli.py` → `runner.py` (چرخه/ذخیره/خروجی) و `pipeline.py`
  (workerهای موازی/TMDB/رسانه).
- **پیکربندی:** `config.py`, `sites.yaml`, `.env.example`.
- **کشف/ورود/HTTP:** `discovery.py`, `auth.py`, `http.py`.
- **پارس:** `parsers/f2m.py`, `parsers/zard.py`, `parsers/common.py`, افزونه‌ها در `plugins.py`.
- **متادیتا:** `metadata.py`, `age_rating.py`, `people.py`, `tmdb.py`.
- **دیتابیس:** `store.py` (اسکیما ۵، upsert، هویت/ادغام، جست‌وجو، آمار، صف، خطا، export) + `media_state.py`.
- **رسانه:** `media.py`, `integrity.py`, `media_state.py`.
- **گزارش/ابزار:** `qa.py`, `matchdoc.py`, `utils.py`, `scripts/*`.
- **دسکتاپ:** `src-tauri/src/lib.rs` + `commands/*`؛ `db/mod.rs`؛ تست‌های `backend_tests.rs` (بیلد نشده).
- جزئیات هر ماژول: [MODULE_REFERENCE.md](../architecture/MODULE_REFERENCE.md).

## ۶. چرخه کار پیشنهادی

```bash
# 1) بررسی محیط و تست خط پایه
python --version; node --version; ffmpeg -version | head -1; cargo --version
python -m pytest catalog_scraper/tests -q

# 2) توسعه با DB/مسیر موقت (هرگز تولید)
export CATALOG_DIR=/tmp/exo-test-catalog STATE_DIR=/tmp/exo-test-state

# 3) بررسی‌ها
npx tsc --noEmit
python -m compileall -q catalog_scraper scripts/audit_duplicates.py scripts/bench_phase3.py
python scripts/validate_docs.py
```

- تست رگرسیون هر باگ را در `test_phaseN_regressions.py` یا فایل حوزه‌ای اضافه کنید؛ شناسه
  `<file>::<function>` را در `BUG_REGISTER.md`/`REGRESSION_TESTS.md` ثبت کنید.
- برای تغییر اسکیما: `SCHEMA_VERSION` را افزایش دهید، مهاجرت افزایشی/تراکنشی در `Store._migrate`
  بنویسید و تست v قدیمی→جدید + رد نسخه جدیدتر + rollback اضافه کنید.
- برای منبع جدید: [SOURCE_INTEGRATION_GUIDE.md](../scrapers/SOURCE_INTEGRATION_GUIDE.md).

## ۷. کارهای فوری بعدی

1. هماهنگی با کاربر برای بکاپ/مهاجرت schema 4→5 و تعمیر داده تاریخی (TASK-001..006).
2. نصب Rust و بیلد/تست دسکتاپ/UI (TASK-007/008)؛ رفع ابهام `looks_kids`.
3. تست زنده منابع روی IP ایران (TASK-009).
4. رفع امنیتی اعتبارنامه‌ها (TASK-010).
5. بازبینی تکراری‌ها/رسانه؛ بهینه‌سازی جست‌وجوی فارسی و پرووننس (TASK-011..017).

جزئیات/معیار پذیرش: [EXOBOX_AUTONOMOUS_TASK_QUEUE.md](../qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md) و
[NEXT_ACTIONS.md](NEXT_ACTIONS.md).

========== END FILE: DEVELOPER_HANDOVER.md ==========

========== BEGIN FILE: handover\NEXT_ACTIONS.md ==========

# اقدام‌های بعدی EXOBOX

اولویت‌بندی بر اساس ریسک داده و ارزش تحویل. هر اقدام به شناسه صف وظایف
(`docs/qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md`) ارجاع دارد.

## فوری (نیازمند تصمیم/تأیید کاربر — هیچ‌کدام خودکار اجرا نشود)

1. **تأیید مسیر کار روی تولید (TASK-001):** از کاربر بپرسید آیا اجازه بکاپ/مهاجرت/تعمیر تولید داده
   می‌شود و در چه پنجره‌ای.
2. **بکاپ تازه + بررسی (TASK-002):** بکاپ بومی SQLite از `D:\DOWNBOX\data\catalog.sqlite3`؛
   `integrity_check`/`foreign_key_check` روی بکاپ؛ ثبت sha256/اندازه در `docs/qa/`.
3. **آزمون مهاجرت ۴→۵ روی کپی (TASK-003):** باز کردن کپی با کد فعلی؛ مقایسه شمارش‌ها/نما/FTS؛
   گزارش قبل/بعد.
4. **مهاجرت تولید در پنجره توقف نویسنده‌ها (TASK-004):** فقط پس از موفقیت مرحله ۳ و تأیید صریح.
5. **تعمیر داده با dry-run/بازبینی (TASK-005):** مستند (۷٬۰۴۸/۷۷۰/۳۵)، امتیاز (۶/۲۲)، منابع
   تکراری/یتیم (۲۲۹)؛ داده مشکوک حذف نشود؛ همه با بکاپ/گزارش.
6. **`integrity_check` کامل روی بکاپ آفلاین (TASK-006):** رفع ابهام EXO-BUG-0021.

## کوتاه‌مدت (محیط/امنیت)

7. **رفع امنیتی اعتبارنامه‌ها (TASK-010):** حذف پیش‌فرض‌های حساس از `catalog_scraper/config.py` و
   `.env.example`، جایگزینی با placeholder/محیط، چرخش گذرواژه F2M، ثبت تغییر و تست.
8. **نصب Rust/Tauri و بیلد (TASK-007):** `cargo check/test`، ساخت نصب‌کننده، تست `looks_kids` و
   فرمان‌های کاتالوگ/کتابخانه.
9. **تست UI/دسکتاپ (TASK-008):** سناریوی واقعی مدیریت آرشیو، جست‌وجوی مدیریتی، کاتالوگ، درایو/جابجایی.
10. **تست زنده منابع (TASK-009):** روی IP ایران: Zard (451 فعلی)، ورود/کپچا F2M، HTML واقعی
    HexDL، TMDB؛ به‌روزرسانی fixtureها/پارسرها در صورت تغییر.

## میان‌مدت (کیفیت داده/عملکرد)

11. **بازبینی تکراری‌ها (TASK-011/012/013):** ۷۷ confirmed، ۱۴۸ high، ۲۹۱ گروه ID، ۸۵۷ conflicting،
    ۳٬۹۵۰ ambiguous؛ تصمیم/ادغام فقط با dry-run/بکاپ/تست روی کپی.
12. **پاک‌سازی/تصمیم رسانه (TASK-014):** ۱ ناموجود، ۷۸ یتیم، ۷۵۶ مسیر مشترک بین عنوان‌ها، تریلر
    تکراری؛ بدون حذف خودکار.
13. **به‌روزرسانی pilot/manifest (TASK-015):** بازتولید manifest/INTEGRATION سازگار با کد (روی کپی).
14. **بهینه‌سازی جست‌وجوی فارسی (TASK-016):** FTS/ستون نرمال‌شده با حفظ Unicode؛ بنچمارک قبل/بعد.
15. **پرووننس کامل متادیتا (TASK-017):** ستون آرای IMDb/منبع فصل‌ها با مهاجرت افزایشی و تست.

## به تعویق افتاده/خارج از محدوده

- بازفشرده‌سازی اختیاری تریلرهای قدیمی (TASK-018) — فقط با تصمیم/بکاپ.
- موتور دانلود جدید، توزیع چند-هاردی کاتالوگ، UI تبلت/Telegram/بازطراحی (TASK-019).

## اقدام دائمی پس از هر تغییر

- به‌روزرسانی `docs/qa/BUG_REGISTER.md`، `docs/history/CHANGELOG.md`، `docs/qa/TEST_RESULTS.md`،
  `docs/qa/EXOBOX_CURRENT_STATE.md`، `docs/qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md`، همین فایل و اسناد
  فنی مرتبط؛ اجرای `python scripts/validate_docs.py` و ثبت نتیجه.

========== END FILE: NEXT_ACTIONS.md ==========

========== BEGIN FILE: handover\RESUME_INSTRUCTIONS.md ==========

# دستورالعمل ادامه کار (RESUME INSTRUCTIONS)

برای هر توسعه‌دهنده یا عامل هوش مصنوعی که کار را از سر می‌گیرد. این مراحل را به ترتیب انجام دهید.

## گام ۰ — مطالعه حداقلی

1. [AI_HANDOVER.md](AI_HANDOVER.md) را کامل بخوانید (بهینه برای زمینه).
2. [EXOBOX_CURRENT_STATE.md](../qa/EXOBOX_CURRENT_STATE.md)، [KNOWN_ISSUES.md](../qa/KNOWN_ISSUES.md)
   و [NEXT_ACTIONS.md](NEXT_ACTIONS.md) را ببینید.
3. فقط برای تسک خود: مستند فنی مرتبط در `docs/` (نقشه: `docs/README.md`) و کد ماژول مربوط.

## گام ۱ — بررسی محیط (فقط‌خواندنی)

```bash
pwd
python --version
node --version
ffmpeg -version | head -1
cargo --version || echo "Rust not installed"
git status 2>&1 | head -1   # انتظار: not a git repository
python -m pytest catalog_scraper/tests -q
```

- نتیجه مورد انتظار خط پایه: ۲۱۶ پاس (با ffmpeg/ffprobe). اگر خطا/تعداد متفاوت بود، ابتدا علت را
  بررسی و در `TEST_RESULTS.md` ثبت کنید.
- نبود Rust را با `BLOCKED` ثبت کنید؛ نتیجه‌ای برای Rust ادعا نکنید.

## گام ۲ — قواعد ایمنی را یادآوری کنید

- **تولید فقط‌خواندنی:** `D:\DOWNBOX\data\catalog.sqlite3` و `catalog/catalog.sqlite3`.
  برای هر تست/آزمایش، `CATALOG_DIR`/`STATE_DIR` را به پوشه موقت ست کنید.
- هر نوشتن/مهاجرت/تعمیر/ادغام روی داده واقعی: بکاپ بومی + آزمون کپی + تأیید صریح کاربر.
- اسرار را نخوانید/چاپ نکنید: `state/cookies_*.json`، `.env`، مقادیر `config.py`/`.env.example`،
  کوکی‌ها. در مستندات/لاگ فقط نام متغیر را بنویسید.

## گام ۳ — انتخاب کار از صف

- `docs/qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md` را باز کنید.
- وظایف `BLOCKED`/`NEEDS USER APPROVAL` را بدون رفع وابستگی/تأیید شروع نکنید.
- برای وظایف `READY` (مثل بهینه‌سازی/تحلیل فقط‌خواندنی/مستندسازی) می‌توانید مستقیم شروع کنید.
- تسک را در ذهن به کوچک‌ترین تغییر قابل‌آزمون بشکنید و قبل از تغییر، تست/شاهد خط پایه را ثبت کنید.

## گام ۴ — چرخه تغییر

1. تست رگرسیون/تست جدید بنویسید که رفتار مورد انتظار را نشان دهد (قبل از اصلاح شکست بخورد).
2. تغییر حداقلی در ماژول مربوط اعمال کنید (رهنمود ماژول‌ها: `MODULE_REFERENCE.md`).
3. بررسی‌ها را اجرا کنید:
   ```bash
   python -m pytest catalog_scraper/tests -q
   npx tsc --noEmit          # اگر تغییر فرانت‌اند/تایپ داشتید
   python -m compileall -q catalog_scraper scripts/audit_duplicates.py scripts/bench_phase3.py
   python scripts/validate_docs.py
   ```
4. اگر تغییر داده/اسکیما بود: فقط روی کپی/موقت با بکاپ؛ نتیجه و rollback را ثبت کنید.
5. مستندات را به‌روز کنید (BUG_REGISTER در صورت باگ، CHANGELOG، TEST_RESULTS، CURRENT_STATE،
   TASK_QUEUE، NEXT_ACTIONS، اسناد فنی مرتبط) و `validate_docs.py` را دوباره اجرا کنید.
6. هیچ فایل مستند بدون تغییر را بازنویسی نکنید؛ شواهد تاریخی را حفظ کنید.

## گام ۵ — اگر کار روی داده تولید لازم است

- ابتدا از کاربر تأیید صریح بگیرید و پنجره توقف نویسنده‌ها را مشخص کنید.
- ترتیب: بکاپ بومی (`docs/qa/backups/...` با نام زمان‌دار) → `integrity_check`/`foreign_key_check`
  روی بکاپ → آزمون روی کپی با کد فعلی → گزارش قبل/بعد → اعمال با تأیید → بررسی و ثبت شواهد.
- در صورت خطا/نتیجه نامطلوب: rollback تراکنش یا بازیابی از بکاپ طبق
  [DATABASE_BACKUP_AND_RESTORE.md](../database/DATABASE_BACKUP_AND_RESTORE.md). بکاپ/فایل‌های
  شکست‌خورده را حذف نکنید.

## گام ۶ — گزارش پایان کار

پاسخ پایانی کوتاه و دقیق: چه چیزی تغییر کرد، چه بررسی‌هایی واقعاً اجرا شد و نتیجه چه بود، چه چیزی
اجرا/تأیید نشد و چه اقدام بعدی لازم است. برای تغییرات UI که مشاهده نشده‌اند صریح بگویید «مشاهده
نشده/تأیید نشده». وضعیت نهایی مستندات باید با `DOCUMENTATION_AUDIT.md`/گزارش فاز ۴ هم‌خوان باشد.

## مسیرهای مرجع سریع

- نقشه مستندات: `docs/README.md`
- باگ‌ها: `docs/qa/BUG_REGISTER.md` | صف: `docs/qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md`
- معماری: `docs/architecture/SYSTEM_ARCHITECTURE.md` | اسکیما: `docs/database/DATABASE_SCHEMA.md`
- تست: `docs/qa/TESTING_GUIDE.md` | نتایج: `docs/qa/TEST_RESULTS.md`
- تحویل کامل: `docs/handover/AI_HANDOVER.md` و `DEVELOPER_HANDOVER.md`

========== END FILE: RESUME_INSTRUCTIONS.md ==========

========== BEGIN FILE: history\CHANGELOG.md ==========

# تغییرات EXOBOX (CHANGELOG مهندسی)

تاریخچه قدیمی فازهای ۱ تا ۱۶ در `CHANGELOG.md` ریشه پروژه حفظ شده است (`REPORTED`؛ تاریخ‌های
۲۰۲۶-۱۲-۱۴ تا ۲۰۲۶-۱۲-۱۷). این سند تغییرات قابل‌بازیابی مهندسی روی رایانه اصلی و فاز ۴ را با
جزئیات فنی ثبت می‌کند. تاریخ‌ها تاریخ محلی سیستم‌اند؛ منطقه زمانی در شواهد ثبت نشده است.

قالب: `CHG-NNNN` — تاریخ — منبع/تأیید — فایل‌ها — رفتار قبلی/جدید — DB — تست/وضعیت — rollback.

## خلاصه تاریخچه قدیمی (REPORTED — بدون بازتولید مستقل)

- **قدیمی-۱ (وب/دسکتاپ):** ساخت رابط React/Vite، معماری بک‌اند Tauri/Rust، نصب‌کننده ویندوز.
- **قدیمی-۲ (اسکرپر F2M و پل دسکتاپ):** `scraper/film2media/` با UUIDv5/کپچا/JSON؛ جدول‌های
  `f2m_items`/`f2m_assets`/`f2m_runs`؛ رفع کپچا/UTF-8/تکرار و پشتیبان JSON.
- **قدیمی-۳ (موتور کاتالوگ کامل):** `catalog_scraper/` برای f2m/zard، صف `items_state`، جلوگیری
  از تکراری، `--metadata-only`، فایل وضعیت زنده، فرمان‌های `catalog_status`/`catalog_run`/`catalog_sync`.
- **قدیمی-۴ (۱.۱.۰ تا ۱.۱.۳):** افزونه دستی، دوبله/زیرنویس دقیق، داده متنی کامل، ارتقای موتور/ترمیم،
  حالت بی‌وقفه، اسکرپر موازی + TMDB + تریلر + لیست خطا (طبق `CHANGELOG.md` ریشه).

## فاز ۱ — بازیابی و سلامت داده (۲۰۲۶-۱۲-۲۰)

- **CHG-1001 — مستندسازی/بازیابی محیط رایانه اصلی:** شناسایی دیتابیس تولید `D:\DOWNBOX\data\catalog.sqlite3`
  (۱۶٬۲۱۵ عنوان، اسکیمای ۴) و پایگاه‌داده برنامه `cinematec.db`؛ بایگانی گزارش‌های لپ‌تاپ. شواهد:
  `docs/qa/PRIMARY_COMPUTER_RECOVERY.md`. تست: بازرسی فقط‌خواندنی. وضعیت `VERIFIED`.
  Rollback: ندارد (فقط خواندن/مستند).
- **CHG-1002 — بکاپ بومی SQLite:** ساخت بکاپ 416,813,056 B با sha256
  `b5f715230a5989c2fa417795bf50b8fec11d0e488affba98637743e6cf32cc1a`، `integrity_check=ok`، FK=0.
  فایل: `docs/qa/backups/catalog-pre-phase1-20261220-100003.sqlite3`. تست: PRAGMA روی بکاپ.
  وضعیت `VERIFIED`. Rollback: بکاپ خودش مدرک بازیابی است.
- **CHG-1003 — توضیح اختلاف ۱۲۴ عنوان:** ۵۲ عنوان فقط HexDL + ۷۲ بدون منبع = ۱۲۴ نسبت به ۱۶٬۰۹۱.
  شواهد: گزارش فاز ۱/`phase1_production_audit_summary.json`. وضعیت `VERIFIED`.
- **CHG-1004 — اصلاح افزونه HexDL:** ست کردن `is_documentary` واقعی، اصلاح استخراج IMDb rating، رد
  صفحه غیرعنوان. فایل‌ها: `scripts/plugins/hexdl_documentary.py` (+ نسخه AppData). رفتار قبلی:
  مستند همیشه ۰/امتیاز ناقص؛ جدید: تشخیص از ژانر/URL آرشیو/برچسب IMDb معتبر. DB: فقط در واردات
  جدید/تعمیر؛ تولید تغییر نکرد. تست: `test_phase1_hexdl_plugin.py` (۹ تابع). وضعیت `VERIFIED`.
  Rollback: بازگرداندن افزونه از `docs/qa/backups/` و عدم اعمال تعمیر.
- **CHG-1005 — اصلاح پارسر Zard:** پشتیبانی `.zn-*`/خطوط برچسب‌دار (خلاصه/کارگردان/بازیگران)،
  جداسازی لینک‌های Dexter بر اساس صدا/فصل، نگاشت gateway و پرچم ۱۰۸۰. فایل: `catalog_scraper/parsers/zard.py`
  و `metadata.py`. تست: `test_zard_parse.py` (`test_detail_basics`, `test_cast_dedupe`,
  `test_gateway_quality_mapping_and_1080_flag`)، `test_phase1_regressions.py`. وضعیت `VERIFIED`
  در fixture؛ زنده `NOT VERIFIED`.
- **CHG-1006 — اصلاح آمار `titles_by_site` و تشخیص خرابی منبع:** `store.stats`/`qa.build_report`
  با JOIN و شمارش درست؛ `http` چالش‌های Cloudflare/Anubis/451/429 و خطاهای مرزی را دسته‌بندی کرد.
  فایل‌ها: `store.py`, `qa.py`, `http.py`. تست: `test_phase1_stats.py`, `test_phase1_source_failures.py`,
  `test_phase1_regressions.py`. وضعیت `VERIFIED` با mock؛ زنده `NOT VERIFIED`.
- **CHG-1007 — مقاوم‌سازی مهاجرت:** تست/اصلاح مهاجرت v3/v4، رد نسخه جدیدتر بدون تغییر، rollback و
  retry. فایل: `store.py`. تست: `test_phase1_migration.py`. وضعیت `VERIFIED`.
- **CHG-1008 — ابزار تعمیر کنترل‌شده:** `scripts/repair_documentary.py`, `scripts/repair_ratings.py`,
  `scripts/audit_ratings.py` با dry-run پیش‌فرض/بکاپ/بازبینی. تست: `test_phase1_repair_scripts.py`.
  وضعیت `VERIFIED` در تست؛ روی تولید فقط dry-run (۷٬۰۴۸/۷۷۰/۶/۲۲/۵٬۲۰۶/۱٬۹۱۹).
  نتیجه فاز ۱: `170 passed in 14.25s` ([گزارش فاز ۱](../qa/EXOBOX_PHASE_01_REPORT.md)).

## فاز ۲ — ایمنی محتوا، کیفیت متادیتا، رسانه (۲۰۲۶-۱۲-۲۰)

- **CHG-2001 — رده سنی و هشدار محتوا:** افزودن `age_rating.py`, ستون‌های رده/هشدار، جداول
  `title_age_ratings`/`content_warnings` (اسکیمای ۵)، شواهد هر منبع، تعارض، دستی؛ تست‌ها:
  `test_phase2_regressions.py`. DB: اسکیمای ۵؛ تولید مهاجرت نشد. وضعیت `VERIFIED` پایتون.
- **CHG-2002 — اعتبارسنجی عددی و جداسازی TMDB:** `Store._clean_payload`؛ `tmdb.enrich_title` امتیاز
  TMDB را فقط `meta_json.tmdb`؛ `is_documentary` با max حفظ؛ رد placeholder `<8x8`. تست:
  `test_phase2_metadata_quality.py`, `test_phase2_regressions.py`. وضعیت `VERIFIED`.
- **CHG-2003 — رسانه بومی و اعتبارسنجی:** `media.py`, `integrity.py`, تست‌های ffmpeg واقعی؛
  سیاست اعتبارسنجی تصویر/ویدیو، فایل موقت، جایگزینی اتمیک، حفظ فایل معتبر. تست:
  `test_phase2_native_media.py` (۱۲ تابع/۱۹ مورد). وضعیت `VERIFIED` روی رایانه اصلی.
- **CHG-2004 — ممیزی رسانه غیرمخرب:** `scripts/audit_media_consistency.py`؛ خروجی:
  `docs/qa/phase2_production_media_audit.json`. تست: `test_phase2_media_audit.py`. وضعیت `VERIFIED`.
- **CHG-2005 — فشرده‌سازی تریلر با حفظ ۷۲۰p:** به‌روزرسانی سیاست بعد از فاز ۲: حفظ رزولوشن، CRF30
  + سقف بیت‌ریت، تلاش دوم CRF32 بدون صدا؛ تست‌های بومی `test_native_compress_keeps_720p_and_lowers_bitrate`
  و `test_native_fetch_trailer_keeps_720p_and_reduces_size`. وضعیت `VERIFIED`.
- **CHG-2006 — تغییر Rust `looks_kids`:** فایل `src-tauri/src/commands/local_assets.rs` (حدود خط ۲۷۵)
  برای رده/کودک؛ بیلد نشد. وضعیت `NOT VERIFIED`.
- نتیجه فاز ۲: `205 passed in 87.28s` ([گزارش فاز ۲](../qa/EXOBOX_PHASE_02_REPORT.md)).

## فاز ۳ — هویت، تکراری‌ها، همگام‌سازی، جست‌وجو، پایداری (۲۰۲۶-۱۲-۲۰)

- **CHG-3001 — هویت کانونیکال/ادغام:** تقویت `find_title`, `_conflicting_ids`, `merge_titles`
  (dry-run/اعتبارسنجی/rollback)؛ تست‌های `test_identity_*`, `test_merge_titles_*`. وضعیت `VERIFIED`.
- **CHG-3002 — بهینه‌سازی/سخت‌گیری ممیزی تکراری:** `scripts/audit_duplicates.py` شمارش دسته‌ای
  (رفع N+1)، سقف DF توکن‌ها (≤200)، نامشابه‌ها با ID متفاوت دیگر `conflicting` نمی‌شوند،
  containment ضعیف → `ambiguous`؛ فقط‌خواندنی؛ تولید: ۱۷٬۷۶۸ کاندید/۷۷ confirmed/۱۴۸ high/۳٬۹۵۰
  ambiguous/۸۵۷ conflicting/۱۲٬۷۳۶ separate؛ ۲۹۱ گروه ID؛ `fk=0`. تست:
  `test_duplicate_audit_is_read_only_and_classifies_pairs` و ممیزی واقعی. وضعیت `VERIFIED`.
- **CHG-3003 — حفظ `completeness` در رفرش ناقص:** `runner.py` با max؛ تست
  `test_idempotent_ingestion_keeps_completeness`. وضعیت `VERIFIED`.
- **CHG-3004 — حالت‌های دسترسی/دانلود:** `media_state.py` (`STATE_*`, `classify_media`,
  `classify_availability`, `download_action`, `run_locked_download`) و جایگزینی ناموفق موقت →
  `STATE_INACCESSIBLE` (نه `STATE_MISSING`). تست: `test_media_states_version_identity_and_download_guards`,
  `test_locked_download_*`. وضعیت `VERIFIED`.
- **CHG-3005 — لاگ ساخت‌یافته/پاک‌سازی:** `utils.log_operation`, `sanitize_sensitive`؛ تست
  `test_secret_redaction_and_error_classification`. وضعیت `VERIFIED`.
- **CHG-3006 — فیلترهای جست‌وجوی مدیریتی و ایندکس‌ها:** `Store.search_titles` با فیلترهای
  ژانر/منبع/رده/هشدار/رسانه/دانلود/`missing_field`، نرمال‌سازی؛ ایندکس‌های جدید؛ بنچمارک
  ۱۶k (`docs/qa/bench_phase3.json`). تست: `test_search_titles_normalization_filters_and_pagination`,
  `test_phase3_extended.py`. وضعیت `VERIFIED` (فارسی full scan باقی است).
- **CHG-3007 — تست‌های تکمیلی/سناریوی مأموریت:** `test_phase3_extended.py` (۷ تابع)،
  `test_phase3_mission_scenario.py` (۳۲ مرحله، ffmpeg واقعی، پاس ۱۱٫۵۰s). وضعیت `VERIFIED`.
- **CHG-3008 — شواهد تولید:** snapshot/duplicate audit/benchmark در `docs/qa/`. وضعیت `VERIFIED`.
- نتیجه فاز ۳: `216 passed in 24.01s` ([گزارش فاز ۳](../qa/EXOBOX_PHASE_03_REPORT.md)).

## فاز ۴ — مستندسازی دائمی و ممیزی (۲۰۲۶-۱۲-۲۰)

- **CHG-4001 — ساخت ساختار کامل مستندات:** همه فایل‌های خواسته‌شده در `docs/` (project,
  architecture, database, scrapers, metadata, media, development, qa, history, handover)؛ گزارش‌های
  فاز ۱–۳ و شواهد حفظ شدند. وضعیت `VERIFIED` پس از اعتبارسنجی.
- **CHG-4002 — اسکریپت اعتبارسنجی:** `scripts/validate_docs.py` (لینک‌ها، فایل‌ها، نمادها، جدول/ستون،
  تست‌ها، وضعیت باگ‌ها، دیاگرام‌ها، اسرار). اجرا و نتیجه در `docs/qa/DOCUMENTATION_AUDIT.md`.
  وضعیت `VERIFIED` پس از پاس.
- **CHG-4003 — بازاجرای تست‌ها/بررسی‌ها:** `pytest` → ۲۱۶ پاس در ۲۴٫۷۶ ثانیه
  (`docs/qa/phase4_full_tests.log`)، `npx tsc --noEmit` خروج ۰، `compileall` خروج ۰، نبود
  Rust/تست زنده ثبت شد.
- **CHG-4004 — یافته‌های ممیزی:** ناسازگاری manifest/pilot/تولید، اعتبارنامه‌های پیش‌فرض در
  سورس، `missing_files=1`/`orphans=78` و README/Old docs بدون تغییر. هیچ تغییری روی داده تولید یا
  کد محصول انجام نشد.
- گزارش: [EXOBOX_PHASE_04_REPORT.md](../qa/EXOBOX_PHASE_04_REPORT.md).

## تغییرات Working Tree (خارج از فازها)

- فایل‌های موجود `README.md`, `ARCHITECTURE.md`, `CHANGELOG.md`, `DESKTOP.md`,
  `TAURI_RUST_BACKEND.md` بدون تغییر حفظ شدند (`VERIFIED` از محتوای فعلی).
- فایل‌های حساس/وضعیت (`state/`, `.env` احتمالی) وارد مستندات نشدند.

========== END FILE: CHANGELOG.md ==========

========== BEGIN FILE: history\ENGINEERING_DECISIONS.md ==========

# تصمیم‌های مهندسی (ثبت تصمیم)

این سند تصمیم‌های مهندسی قابل‌بازیابی را با شواهد ثبت می‌کند. تصمیم‌های معماری تفصیلی در
[ARCHITECTURE_DECISIONS.md](../architecture/ARCHITECTURE_DECISIONS.md) آمده‌اند؛ این سند بر تصمیم‌های
عملیاتی/کیفیت داده و تاریخ آن‌ها تمرکز دارد.

## DEC-001 — فقط‌خواندنی ماندن دیتابیس تولید
- **تاریخ/منبع:** فاز ۱ تا ۴ (۲۰۲۶-۱۲-۲۰)، `VERIFIED` (mtime تولید ثابت ماند).
- **زمینه:** دیتابیس ۴۰۰MB+ تنها نسخه کاتالوگ واقعی است و Git/بکاپ خودکار وجود ندارد.
- **تصمیم:** همه ممیزی‌ها با اتصال `mode=ro`/`immutable`؛ هیچ UPDATE/DELETE/INSERT/مهاجرت خودکار؛
  تعمیر/ادغام فقط با dry-run، بکاپ و تأیید صریح کاربر.
- **جایگزین ردشده:** تعمیر خودکار هنگام ممیزی (ریسک از دست رفتن داده/ادغام اشتباه).
- **پیامد:** فازهای ۱–۳ خروجی‌های dry-run و پیشنهادها را ثبت کردند؛ مهاجرت هنوز انجام نشده است.

## DEC-002 — شواهد به‌جای حدس در ادغام متادیتا
- **تاریخ/منبع:** فاز ۲ (۲۰۲۶-۱۲-۲۰)، `VERIFIED`.
- **تصمیم:** مقدار معتبر موجود حفظ می‌شود؛ خالی/نامعتبر بازنویسی نمی‌کند؛ `completeness` و پرچم‌ها
  max؛ رده/هشدار شاهد هر منبع + اولویت دستی؛ امتیاز سایت/TMDB ≠ IMDb.
- **دلیل:** پاسخ ناقص/منابع متناقض نباید داده معتبر کاربر را از بین ببرد.
- **پیامد:** اجازه رفرش ایمن و تکرارپذیر؛ نیاز به جدول‌های شاهد در اسکیمای ۵.

## DEC-003 — سیاست تریلر: حفظ رزولوشن و کنترل بیت‌ریت
- **تاریخ/منبع:** پس از فاز ۲ (۲۰۲۶-۱۲-۲۰)، `VERIFIED` با تست‌های بومی.
- **تصمیم:** ۷۲۰p به ۷۲۰p می‌ماند؛ CRF30 + سقف بیت‌ریت وابسته به رزولوشن؛ تلاش دوم CRF32 بدون
  صدا؛ رد خروجی کم‌رزولوشن‌تر؛ تریلرهای قدیمی دست‌نخورده.
- **دلیل:** درخواست کاربر برای حفظ کیفیت ۷۲۰p و کاهش حجم؛ پرهیز از بازکاری پرهزینه داده قدیمی.

## DEC-004 — ممیزی تکراری heuristic و محافظه‌کار
- **تاریخ/منبع:** فاز ۳ (۲۰۲۶-۱۲-۲۰)، `VERIFIED`.
- **تصمیم:** طبقه‌بندی به `confirmed_duplicate`/`high_confidence`/`ambiguous`/`conflicting_identity`/
  `legitimate_separate`؛ نام‌های متفاوت با ID متفاوت conflict نیستند؛ containment ضعیف → ambiguous؛
  بدون ادغام خودکار.
- **دلیل:** در ۱۶k عنوان، ادغام اشتباه جبران‌ناپذیر است؛ صف بازبینی انسانی لازم است.
- **پیامد:** ۳٬۹۵۰ مورد ambiguous و ۲۹۱ گروه ID یکسان نیازمند بازبینی هستند.

## DEC-005 — حالت‌های صریح دسترسی/دانلود
- **تاریخ/منبع:** فاز ۳ (۲۰۲۶-۱۲-۲۰)، `VERIFIED`.
- **تصمیم:** تفکیک `disconnected_drive` از `missing`/`corrupt`/`temporarily_inaccessible`؛
  `keep_reference=True` و `auto_redownload=False` در حالت‌های غیرقطعی؛ قفل مقصد برای جلوگیری از
  دانلود هم‌زمان؛ خطای جایگزینی موقت → `temporarily_inaccessible`.
- **دلیل:** جلوگیری از حذف/دانلود مجدد ناشی از نوسان درایو یا قفل ویندوز.
- **پیامد:** موتور دانلود آینده باید از همین قرارداد استفاده کند.

## DEC-006 — ایندکس‌گذاری هدفمند و پذیرش موقت full scan فارسی
- **تاریخ/منبع:** فاز ۳ (۲۰۲۶-۱۲-۲۰)، `VERIFIED` با بنچمارک ایزوله.
- **تصمیم:** افزودن ایندکس‌های ستون‌های پرکاربرد/فیلترها؛ به تعویق انداختن تغییر نرمال‌سازی فارسی
  برای سرعت تا حفظ صحت Unicode/رفتار موجود.
- **دلیل:** بهبود ۹۳ برابر فیلتر ترکیبی و ۴۲۴ برابر آمار؛ جست‌وجوی فارسی ~۱٫۲s همچنان قابل قبول
  برای مدیریت است.
- **پیامد:** بهینه‌سازی بیشتر (FTS/ستون نرمال‌شده) در نقشه راه `PLANNED` است.

## DEC-007 — لاگ ساخت‌یافته و پاک‌سازی حساس
- **تاریخ/منبع:** فاز ۳ (۲۰۲۶-۱۲-۲۰)، `VERIFIED`.
- **تصمیم:** `log_operation` با فیلدهای ثابت و `sanitize_sensitive`؛ هرگز کوکی/گذرواژه در لاگ.
- **دلیل:** قابلیت عیب‌یابی/ممیزی و رعایت امنیت داده.
- **پیامد:** هر عملیات جدید باید از همین قالب استفاده کند.

## DEC-008 — عدم تغییر Rust/UI در نبود محیط بیلد
- **تاریخ/منبع:** فاز ۲ تا ۴ (۲۰۲۶-۱۲-۲۰)، `REPORTED`/`VERIFIED` (نبود cargo).
- **تصمیم:** تغییرات Rust (مثل `looks_kids`) بدون بیلد/test به عنوان `NOT VERIFIED` علامت‌گذاری شوند؛
  بازنویسی/بازطراحی UI یا تغییر فریم‌ورک خارج از محدوده است.
- **دلیل:** جلوگیری از ادعای تأیید نادرست و دور ماندن از هدف فازها.
- **پیامد:** بیلد/TEST Rust در صف وظایف `BLOCKED` است تا محیط فراهم شود.

## DEC-009 — مستندسازی دائمی و اعتبارسنجی خودکار
- **تاریخ/منبع:** فاز ۴ (۲۰۲۶-۱۲-۲۰).
- **تصمیم:** مستندات با برچسب شواهد، باگ‌های `EXO-BUG-NNNN`، تاریخچه `CHG-NNNN`، تحویل AI و
  اسکریپت `scripts/validate_docs.py`؛ به‌روزرسانی مستندات بخشی از هر تغییر آینده.
- **دلیل:** نبود Git/گفت‌گوی قبلی و نیاز به تحویل قابل اتکا.
- **پیامد:** `docs/qa/DOCUMENTATION_AUDIT.md` نتیجه واقعی اعتبارسنجی را ثبت می‌کند؛ وضعیت نهایی در
  گزارش فاز ۴ می‌آید.

## DEC-010 — تفکیک ارقام و برچسب‌گذاری عدم قطعیت
- **تاریخ/منبع:** در سراسر فازها (۲۰۲۶-۱۲-۲۰).
- **تصمیم:** هر عدد/ادعا با منبع شاهد (گزارش/فایل/تست) و برچسب (`VERIFIED`/`REPORTED`/...)
  ثبت شود؛ آمار لپ‌تاپ و رایانه اصلی با هم اشتباه نشوند؛ زمان/تاریخ ساختگی ثبت نشود.
- **دلیل:** جلوگیری از انتشار اطلاعات نادرست در تحویل.
- **پیامد:** برخی موارد به‌درستی `UNKNOWN`/`NOT VERIFIED` مانده‌اند.

========== END FILE: ENGINEERING_DECISIONS.md ==========

========== BEGIN FILE: history\FILE_CHANGE_HISTORY.md ==========

# تاریخچه تغییر فایل‌ها

این سند سه دسته را جدا می‌کند: (۱) تاریخچه قدیمی ریشه (`REPORTED`)، (۲) تغییرات فازهای ۱ تا ۳
(مستند به گزارش‌های QA و تست‌ها؛ بدون git diff رسمی چون Git وجود ندارد)، و (۳) فایل‌های جدید فاز ۴.
هیچ فایل حذف‌شده‌ای با شاهد قطعی ثبت نشده است (`UNKNOWN`).

## ۱. تغییرات فازهای ۱ تا ۳ (بر اساس گزارش‌ها و کد فعلی)

### فاز ۱ (`docs/qa/EXOBOX_PHASE_01_REPORT.md`)
- **تغییر یافته:** `catalog_scraper/http.py` (چالش‌ها/451/429/بلاک)، `catalog_scraper/store.py`
  (مهاجرت/آمار/rollback)، `catalog_scraper/qa.py` (گزارش/پوشش)، `catalog_scraper/parsers/zard.py`
  (سلکتور/برچسب‌ها/لینک‌ها)، `scripts/plugins/hexdl_documentary.py` یا افزونه نصب‌شده (مستند/IMDb)،
  `catalog_scraper/runner.py`/`metadata.py` (پشتیبانی تغییرات).
- **جدید:** `catalog_scraper/tests/test_phase1_hexdl_plugin.py`, `test_phase1_migration.py`,
  `test_phase1_regressions.py`, `test_phase1_repair_scripts.py`, `test_phase1_source_failures.py`,
  `test_phase1_stats.py`؛ `scripts/repair_ratings.py`, `scripts/repair_documentary.py`,
  `scripts/audit_ratings.py`؛ شواهد `docs/qa/phase1_*`؛ بکاپ‌ها در `docs/qa/backups/`.
- **بایگانی/حذف از مسیر فعال:** گزارش‌های لپ‌تاپ به `docs/qa/EXOBOX_PHASE_01_REPORT_LAPTOP_ARCHIVE.md`
  و `..._02_...` منتقل شدند (حذف فیزیکی نشدند؛ `REPORTED`/`VERIFIED` وجود).

### فاز ۲ (`docs/qa/EXOBOX_PHASE_02_REPORT.md`)
- **تغییر یافته:** `catalog_scraper/store.py` (اسکیمای ۵/جداول شاهد/اعتبارسنجی عددی/رده و
  هشدار/حفظ `is_documentary`/تصویر)، `catalog_scraper/age_rating.py` (تکمیل قواعد)،
  `catalog_scraper/metadata.py`, `catalog_scraper/tmdb.py` (نگاشت امتیاز)،
  `catalog_scraper/media.py`, `catalog_scraper/integrity.py`, `catalog_scraper/runner.py`,
  `catalog_scraper/pipeline.py`, `catalog_scraper/media_state.py` (پایه/تکمیل)،
  `src-tauri/src/commands/local_assets.rs` (`looks_kids`؛ بیلد نشد).
- **جدید:** `catalog_scraper/tests/test_phase2_e2e.py`, `test_phase2_integration_dataset.py`,
  `test_phase2_media_audit.py`, `test_phase2_metadata_quality.py`, `test_phase2_native_media.py`,
  `test_phase2_regressions.py`؛ `scripts/audit_media_consistency.py`؛
  `docs/qa/phase2_production_media_audit.json`.
- **اصلاح سیاست در همان بازه:** تست/پیاده‌سازی فشرده‌سازی ۷۲۰p در `media.py` و تست‌های بومی
  (`test_native_compress_keeps_720p_and_lowers_bitrate` و ...).

### فاز ۳ (`docs/qa/EXOBOX_PHASE_03_REPORT.md`)
- **تغییر یافته:** `catalog_scraper/store.py` (هویت/ادغام/جست‌وجو/ایندکس‌ها/محاسبه آمار/خطا/ذخیره
  رسانه/export)، `catalog_scraper/media_state.py` (حالت‌ها/قفل/جایگزینی ناموفق)،
  `catalog_scraper/utils.py` (لاگ ساخت‌یافته/پاک‌سازی)، `catalog_scraper/runner.py` (completeness
  max/لوگ/رسیدگی)، `catalog_scraper/pipeline.py` (worker/توقف منبع/خطا)،
  `catalog_scraper/media.py` (یکپارچگی/فشرده‌سازی/خطا)، `scripts/audit_duplicates.py` (بهینه‌سازی
  و سخت‌گیری طبقه‌بندی).
- **جدید:** `catalog_scraper/tests/test_phase3_regressions.py`, `test_phase3_extended.py`,
  `test_phase3_mission_scenario.py`, `test_phase3_e2e.py` (تاریخ ایجاد/تکمیل در همین فاز)؛
  `scripts/bench_phase3.py`؛ شواهد `docs/qa/bench_phase3.json`, `phase3_duplicate_audit.json`,
  `phase3_production_snapshot.json`, `phase3_full_tests.log`؛ گزارش فاز ۳.
- **توجه:** برخی فایل‌ها (مثل `test_phase3_e2e.py` یا `media_state.py`) ممکن است در فازهای قبل
  ایجاد/آماده شده و در فاز ۲/۳ تکمیل شده باشند؛ تاریخ دقیق ایجاد اولیه بدون Git `UNKNOWN` است.

## ۲. فایل‌های جدید فاز ۴ (این نشست — `VERIFIED` با وجود فایل)

- مستندات: `docs/README.md` و همه فایل‌های `docs/project/`, `docs/architecture/`,
  `docs/database/`, `docs/scrapers/`, `docs/metadata/`, `docs/media/`, `docs/development/`,
  `docs/history/`, `docs/handover/`؛ `docs/qa/DOCUMENTATION_AUDIT.md`,
  `docs/qa/EXOBOX_PHASE_04_REPORT.md` (این گزارش‌ها در انتهای کار ساخته شدند).
- ابزار: `scripts/validate_docs.py`.
- شواهد اجرای فاز ۴: `docs/qa/phase4_full_tests.log`, `docs/qa/phase4_tsc.log`.
- **فایل موقت (حذف‌شده):** `scripts/_schema_dump.py` و `scripts/_inventory.py` فقط برای استخراج
  اسکیما/فهرست ماژول‌ها در همین نشست ساخته و پس از استفاده حذف می‌شوند (حذف در انتهای کار ثبت می‌شود).
- **دست‌نخورده:** کد محصول، دیتابیس تولید (`mtime` ثابت)، `catalog/catalog.sqlite3`، گزارش‌های
  فاز ۱–۳، `manifest.json`، مستندات ریشه.

## ۳. فایل‌های قدیمی ریشه (`REPORTED`)

تاریخچه تغییرات فازهای قدیمی در `CHANGELOG.md` ریشه ثبت شده است؛ مهم‌ترین فایل‌های آن دوره:
`scraper/film2media/`, `src-tauri/src/commands/film2media.rs`, `catalog_scraper/` (نسخه اولیه),
`catalog/INTEGRATION.md`, `catalog/manifest.json`, `extension/`, `installer/`. جزئیات دقیق
فایل‌به‌فایل آن دوره بدون Git قابل بازسازی نیست (`PARTIALLY VERIFIED`).

## ۴. قاعده ثبت آینده

هر تغییر جدید باید در [CHANGELOG.md](CHANGELOG.md) با شناسه `CHG-NNNN`، فایل‌های تغییر یافته/جدید/حذف‌شده
و وضعیت تأیید ثبت شود؛ در نبود Git، نام فایل‌های زمان‌دار بکاپ/شاهد را ذخیره کنید.

========== END FILE: FILE_CHANGE_HISTORY.md ==========

========== BEGIN FILE: history\SESSION_HISTORY.md ==========

# تاریخچه نشست‌ها

برای هر نشست/فاز، هدف، ورودی‌ها، کارهای انجام‌شده، خروجی‌ها و شواهد ثبت می‌شود. تاریخ‌های دقیق
ساعت/منطقه زمانی فقط جایی آمده که در شواهد ثبت شده است.

## نشست ۰ — کارهای تاریخی پروژه (قبل از ۲۰۲۶-۱۲-۲۰) — `REPORTED`
- **میزبان:** لپ‌تاپ `DESKTOP-FANNLUQ` / کپی کاری در `Temp` (طبق گزارش‌های بایگانی‌شده).
- **کارها:** فازهای قدیمی وب/دسکتاپ/اسکرپر/کاتالوگ مطابق `CHANGELOG.md` ریشه (تا نسخه ۱.۱.۳).
- **وضعیت داده:** فقط دیتابیس ۵ عنوانی `catalog/catalog.sqlite3` (اسکیمای ۳) در آن محیط دیده شد.
- **خروجی‌ها:** گزارش‌های فاز ۱ و ۲ لپ‌تاپ (بعداً بایگانی شدند)، `catalog/manifest.json` قدیمی.
- **شکاف:** اعداد ۱۶٬۲۱۵-title در آن محیط بازتولید نشد؛ Git history موجود نیست.

## نشست ۱ — فاز ۱ روی رایانه اصلی (۲۰۲۶-۱۲-۲۰) — `PARTIALLY VERIFIED`
- **میزبان:** `Rayaneh_Komak`، مسیر `G:\ExoBox\exobox apps 2\orgnizerbox`.
- **یافته بازیابی:** دیتابیس واقعی `D:\DOWNBOX\data\catalog.sqlite3` (۱۶٬۲۱۵ عنوان، اسکیمای ۴)،
  دیتابیس برنامه `cinematec.db`، نبود cargo/rustc، ffmpeg 9.0.2.
- **کارها:** خط پایه `133 passed, 3 failed in 26.56s`؛ بکاپ بومی و بررسی سلامت؛ توضیح اختلاف ۱۲۴؛
  اصلاح HexDL/Zard/http/stats/migration؛ اسکریپت‌های تعمیر/ممیزی dry-run؛ ۶ فایل تست جدید.
- **خروجی:** `170 passed in 14.25s`؛ `docs/qa/EXOBOX_PHASE_01_REPORT.md`،
  `phase1_production_audit_summary.json`، بکاپ `docs/qa/backups/...`.
- **باقی‌مانده:** Rust/UI/تست زنده `NOT VERIFIED`؛ داده تولید تغییر نکرد.

## نشست ۲ — فاز ۲ (۲۰۲۶-۱۲-۲۰) — `PARTIALLY VERIFIED`
- **هدف:** ایمنی محتوا (رده/هشدار)، کیفیت متادیتا و رسانه.
- **کارها:** اعتبارسنجی عددی، جداسازی TMDB/IMDb، حفظ `is_documentary`، رد placeholder؛
  زیرساخت رده/هشدار؛ تست‌های بومی ffmpeg/ffprobe؛ ممیزی رسانه غیرمخرب؛ تغییر `looks_kids` در Rust
  (بیلد نشد).
- **خروجی:** `205 passed in 87.28s`؛ `docs/qa/EXOBOX_PHASE_02_REPORT.md`،
  `phase2_production_media_audit.json`.
- **باقی‌مانده:** مهاجرت تولید نشد؛ Rust بیلد نشد؛ تست زنده نه.

## نشست ۳ — فاز ۳ (۲۰۲۶-۱۲-۲۰) — `PARTIALLY VERIFIED`
- **هدف:** هویت/ادغام، ممیزی تکراری، همگام‌سازی، جست‌وجو، پایداری رسانه/دسترسی.
- **کارها:** تقویت هویت/ادغام، اصلاح `completeness` max، لاگ ساخت‌یافته، حالت‌های `media_state`،
  فیلتر/ایندکس جست‌وجو، بهینه‌سازی/سخت‌گیری ممیزی تکراری؛ ممیزی کامل تولید (۵۸۷ ثانیه)،
  بنچمارک ۱۶k، تست‌های گسترده/سناریوی ۳۲ مرحله‌ای.
- **خروجی:** `216 passed in 24.01s`؛ `phase3_production_snapshot.json`،
  `phase3_duplicate_audit.json`، `bench_phase3.json`، `phase3_full_tests.log`؛
  `docs/qa/EXOBOX_PHASE_03_REPORT.md`.
- **باقی‌مانده:** دیتابیس تولید دست‌نخورده اسکیمای ۴؛ ادغام/تعمیر انجام نشد؛ Rust/زنده نه.

## نشست ۴ — فاز ۴ (۲۰۲۶-۱۲-۲۰) — این نشست
- **هدف:** مستندسازی دائمی، ممیزی مستندات، تحویل AI/توسعه‌دهنده، گزارش فاز ۴.
- **ورودی‌ها:** کد فعلی، گزارش‌های فاز ۱–۳، شواهد JSON/LOG، شمای دیتابیس موقت، فهرست ماژول/تست،
  بررسی فقط‌خواندنی دیتابیس تولید/pilot (بدون تغییر).
- **کارها:**
  1. ساخت ~۵۶ سند در `docs/` با دیاگرام‌های Mermaid، برچسب شواهد، مرجع ماژول/اسکیما، باگ‌ها،
     تاریخچه و تحویل.
  2. نوشتن `scripts/validate_docs.py` و اجرای آن؛ ثبت `docs/qa/DOCUMENTATION_AUDIT.md`.
  3. اجرای مجدد بررسی‌ها: `pytest` ۲۱۶ پاس در ۲۴٫۷۶s، `npx tsc --noEmit` خروج ۰، `compileall`
     خروج ۰؛ ثبت لاگ‌های `phase4_full_tests.log`/`phase4_tsc.log`.
  4. ثبت هشدار امنیتی اعتبارنامه‌های پیش‌فرض در سورس (بدون تکرار مقدار) و ناسازگاری‌های شناخته‌شده.
  5. گزارش نهایی فارسی `docs/qa/EXOBOX_PHASE_04_REPORT.md`.
- **تغییرات داده:** هیچ تغییری روی دیتابیس تولید، pilot یا فایل‌های رسانه انجام نشد. فایل‌های موقت
  استخراج اسکیما/فهرست پس از استفاده حذف شدند.
- **خروجی نهایی/وضعیت:** در گزارش فاز ۴ و `DOCUMENTATION_AUDIT.md` ثبت شده است.

========== END FILE: SESSION_HISTORY.md ==========

========== BEGIN FILE: media\DOWNLOAD_MANAGEMENT.md ==========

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

========== END FILE: DOWNLOAD_MANAGEMENT.md ==========

========== BEGIN FILE: media\MEDIA_PIPELINE.md ==========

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

========== END FILE: MEDIA_PIPELINE.md ==========

========== BEGIN FILE: media\MEDIA_VALIDATION.md ==========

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

========== END FILE: MEDIA_VALIDATION.md ==========

========== BEGIN FILE: media\POSTERS_AND_BANNERS.md ==========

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

- `test_phase2_native_media.py`: `test_native_validate_image`, تست‌های رد placeholder/HTML/خراب،
  ذخیره/بازخوانی WebP (نام دقیق توابع در `REGRESSION_TESTS.md`/فایل تست).
- `test_phase2_regressions.py`: رفتار جایگزینی/رسانه نامعتبر/قفل مقصد.
- `test_phase2_media_audit.py`: ممیزی یتیم/ناموجود/مشترک.

## محدودیت‌ها

- استخراج تصویر از منابع به تغییر ساختار سایت وابسته است؛ تست زنده `NOT VERIFIED`.
- فایل‌های مشترک بین عنوان‌ها ممکن است ناشی از یک پوستر/عکس مشترک باشند؛ حذف/تفکیک نیازمند تصمیم
  کاربر است.
- UI/کد Rust نمایش پوستر/`looks_kids` بیلد نشده است (`NOT VERIFIED`).

========== END FILE: POSTERS_AND_BANNERS.md ==========

========== BEGIN FILE: media\STORAGE_MANAGEMENT.md ==========

# مدیریت ذخیره‌سازی EXOBOX

## مکان‌های ذخیره‌سازی (رایانه اصلی)

| مورد | مسیر/تنظیم | شواهد |
|---|---|---|
| دیتابیس و رسانه تولید | `D:\DOWNBOX\data` (`storage_dir` برنامه؛ DB: `D:\DOWNBOX\data\catalog.sqlite3`) | `VERIFIED` |
| DB و رسانه pilot | `catalog/` پروژه (`catalog/catalog.sqlite3`, `catalog/media/`) | `VERIFIED` |
| وضعیت/کوکی/لاگ موتور | `state/` پروژه یا تنظیم‌شده؛ حساس | `VERIFIED` (فایل‌ها؛ محتوا نقل نشد) |
| پایگاه‌داده کتابخانه برنامه | `%APPDATA%\com.cinematec.organizer\cinematec.db` | `REPORTED` |
| افزونه نصب‌شده | `%APPDATA%\com.cinematec.organizer\scrapers\` | `REPORTED` |

- مسیرهای رسانه‌ای در DB نسبی‌اند؛ پوشه `catalog`/`storage_dir` قابل جابه‌جایی است.
- دیتابیس‌های `catalog.sqlite3` و `cinematec.db` جدا هستند؛ `cinematec.db` شامل کتابخانه/درایوها/
  دانلودهای برنامه است، نه کاتالوگ اسکرپر.

## نمودار دسترسی به ذخیره‌سازی

```mermaid
flowchart TD
    R["storage_root / media_dir"] --> C{"درایو/ریشه متصل است؟ (root_connected)"}
    C -->|"خیر"| D["disconnected_drive: حفظ ارجاع، بدون حذف/دانلود"]
    C -->|"بله"| F{"فایل وجود دارد؟"}
    F -->|"خیر"| M["missing: حفظ ارجاع، دانلود فقط صریح"]
    F -->|"بله"| A{"قابل خواندن/قفل نیست؟"}
    A -->|"قفل/دسترسی"| T["temporarily_inaccessible: حفظ ارجاع"]
    A -->|"بله"| V{"اندازه/هش/probe معتبر؟"}
    V -->|"خیر"| K["corrupt: تعمیر فقط صریح"]
    V -->|"بله"| OK["verified_available"]
```

## گزارش ذخیره‌سازی (`Store.storage_report`)

- آمار پوشه/دیتابیس/رسانه و وضعیت‌ها را برمی‌گرداند؛ از CLI با
  `python -m catalog_scraper storage` (JSON با `--json`) قابل دریافت است.
- ابزار ممیزی `scripts/audit_media_consistency.py` فایل‌های یتیم/ناموجود/مشترک/نامعتبر را
  به‌صورت فقط‌خواندنی گزارش می‌کند.
- یافته‌های تولید فاز ۲: ۳۴٬۵۳۵ ارجاع یکتا در برابر ۳۴٬۶۱۲ فایل روی دیسک؛ ۱ فایل ناموجود؛
  ۷۸ فایل یتیم؛ ۱۰٬۶۹۱ مسیر مشترک؛ ۰ فایل خالی/نامعتبر/موقت.

## جابه‌جایی و چند-هارد

- طبق `DESKTOP.md`/`TAURI_RUST_BACKEND.md` و فرمان‌های Rust (`drives.rs`, `mover.rs`)، برنامه
  کتابخانه را روی چند درایو با checksum/شناسایی درایو مدیریت می‌کند؛ این بخش بیلد/تست نشده است
  (`NOT VERIFIED`).
- **توجه:** جابه‌جایی فایل‌ها وقتی برنامه/کاتالوگ باز است باید متوقف یا هماهنگ شود؛ `media_state`
  در قطع درایو فقط گزارش می‌دهد و حذف/دانلود خودکار نمی‌کند.
- توزیع چند-هاردی برای موتور کاتالوگ در محدوده فعلی نیست (`DEFERRED`).

## سیاست‌های ایمنی

- هرگز فایل‌های رسانه را بر اساس گزارش یتیم/ناموجود خودکار حذف نکنید.
- برای تعمیر/جابه‌جایی: ابتدا گزارش، سپس بکاپ DB و پوشه رسانه، سپس اقدام با تأیید کاربر.
- فایل‌های موقت/نیمه‌کاره (`is_runtime_temp`) نباید با رسانه معتبر اشتباه شوند.
- فضای دیسک/ظرفیت درایو: پیش از دانلود انبوه تریلر/تصویر بررسی شود؛ `storage_report` و `sysinfo`
  در Rust ابزارهای مرتبط هستند (Rust `NOT VERIFIED`).

## محدودیت‌ها

- وضعیت `missing`/`orphans` روی تولید بررسی و گزارش شده اما تصمیم‌گیری درباره آن‌ها باز است.
- `catalog/media` در پروژه متعلق به pilot ۵ عنوانی است و نباید با پوشه تولید `D:\DOWNBOX\data\media`
  اشتباه شود.
- یکپارچگی فیزیکی دیسک (SMART/bad sectors) خارج از محدوده این ابزارهاست.

========== END FILE: STORAGE_MANAGEMENT.md ==========

========== BEGIN FILE: media\TRAILER_PROCESSING.md ==========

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

========== END FILE: TRAILER_PROCESSING.md ==========

========== BEGIN FILE: metadata\AGE_RATINGS.md ==========

# رده‌بندی سنی (Age Ratings)

## مدل داده (اسکیمای ۵)

- خلاصه روی `titles`: `age_rating_raw`, `age_rating_norm`, `age_rating_system`, `age_rating_country`,
  `age_rating_min_age`, `age_rating_source`, `age_rating_status`, `age_rating_conflict`,
  `age_rating_manual`, `age_badge_site`, `mpaa_rating`.
- شواهد هر منبع: جدول `title_age_ratings` با `raw_value`, `normalized`, `system`, `country`,
  `min_age`, `status`, `source_site`, `source_url`, `evidence`, `manual`, `updated_at`
  (FK CASCADE به `titles`).
- **تولید فعلی اسکیمای ۴ است** و جدول `title_age_ratings`/ستون `age_rating_status` را ندارد؛
  این قابلیت در کد و تست‌ها هست اما روی تولید مهاجرت نشده است.

## توابع و قواعد (`age_rating.py`, `store.py` — `VERIFIED`)

- `parse_age_rating`: تبدیل متن رده (G/PG/PG-13/R/NC-17، TV-*، U/12/12A/15/16+/18+، برچسب‌های
  فارسی مثل «همه سنین»/«+۱۶») به نرمال/`min_age`/`system`/`country`.
- `resolve_age_rating`: انتخاب رده مؤثر با اولویت ردیف دستی (`manual=1`)، سپس شواهد معتبر؛
  تعارض بین منابع در `age_rating_conflict` و در خروجی مؤثر گزارش می‌شود.
- وضعیت‌ها: `rated`/`unrated`/`missing`/`unknown` (طبق `age_rating_status` و توابع مؤثر)؛
  `Not Rated`/`Unrated` → `unrated`؛ خالی → `missing`/`unknown`؛ ورودی دستی همیشه اولویت دارد.
- `Store.add_age_rating`: upsert شاهد منبع؛ داده `unknown` شاهد معتبر را پاک نمی‌کند؛
  `_refresh_age_rating` خلاصه `titles` را بازمحاسبه می‌کند.
- `Store.set_manual_age_rating`: ثبت رده دستی که با داده خودکار بازنویسی نمی‌شود.
- API خواندن: `get_age_ratings`، `effective_age_rating`/خلاصه `titles`، فیلتر `search_titles`
  و `missing_field`.

## تست‌ها

- `test_phase2_regressions.py`: نگاشت رده‌های مختلف، `unrated`/`missing`/`unknown`، اولویت دستی،
  تعارض، عدم پاک‌سازی شاهد معتبر.
- `test_phase3_*`: فیلتر جست‌وجو بر اساس رده/خلاصه و مهاجرت اسکیما.
- تست‌های Rust `looks_kids` در `src-tauri/src/commands/local_assets.rs` خط ~۲۷۵ نوشته شده اما
  بیلد/تست نشده است (`NOT VERIFIED`).

## رفتار در داده تاریخی

- ممیزی فاز ۱ روی تولید داده قدیمی (بدون جدول شاهد) را از ستون‌های `titles`/سایت بررسی کرد.
- ۷۷۰ مورد نیازمند بازبینی مستند (شامل بخش رده) و ۷٬۰۴۸ اصلاح پیشنهادی در گزارش dry-run ثبت شد؛
  هیچ تغییری روی تولید اعمال نشد.
- پس از مهاجرت به اسکیمای ۵، داده موجود `titles` حفظ می‌شود و شواهد جدید در جدول شاهد اضافه می‌شوند؛
  `repair_ratings.py` برای بازبینی/اصلاح کنترل‌شده است.

## محدودیت‌ها

- قوانین سنی کشورها ناهمگون‌اند؛ `system`/`country` برای تفسیر صحیح لازم است.
- `age_badge_site`/`mpaa_rating` فیلدهای قدیمی سازگاری‌اند و ممکن است با خلاصه جدید هم‌خوان نباشند.
- UI/کد Rust مربوط به نمایش/فیلتر رده بیلد نشده است؛ رفتار واقعی آن `NOT VERIFIED`.

========== END FILE: AGE_RATINGS.md ==========

========== BEGIN FILE: metadata\CONTENT_WARNINGS.md ==========

# هشدارهای محتوایی (Content Warnings)

## مدل داده (اسکیمای ۵)

جدول `content_warnings`:
- `id` (PK)، `title_id` (FK CASCADE به `titles`)، `category` (دسته مانند violence/blood/gore/
  nudity/sex/language/drugs/alcohol/smoking/fear/flashing/suicide/self_harm/discrimination/
  animal_harm)، `status` (`present`/`absent`/`unknown` — CHECK)، `severity`
  (`none`/`mild`/`moderate`/`severe`/`unknown` — CHECK)، `source_site`, `source_url`, `evidence`,
  `manual` (0/1)، `updated_at`.
- ایندکس: `idx_warnings_title (title_id, category)`.
- تولید فعلی (اسکیمای ۴) این جدول را ندارد؛ مهاجرت انجام نشده است.

## قواعد (`age_rating.py`, `store.py` — `VERIFIED`)

- `parse_warning_item` / `extract_content_warnings`: استخراج شواهد از صفحه/ویژگی‌ها؛ ورودی نامعتبر
  　→ `unknown`، نه حدس از ژانر.
- `normalize_category` / `normalize_severity`: یکسان‌سازی دسته/شدت.
- `Store.add_content_warning` / `add_warnings`: upsert شاهد هر منبع؛ `manual=1` اولویت دارد.
- `Store.effective_warnings`: انتخاب شاهد مؤثر هر دسته با اولویت شاهد دستی/معتبر؛
  - `unknown` شاهد `present`/`absent` موجود را پاک نمی‌کند؛
  - شواهد متعارض (`present` در برابر `absent`) حفظ و به‌صورت تعارض/نیازمند بازبینی گزارش می‌شوند؛
  - شدت `unknown` به معنی «نامشخص» است، نه «بی‌خطر».
- هیچ استنتاج خودکار از ژانر/خلاصه برای هشدار انجام نمی‌شود؛ هشدار فقط از شواهد صفحه/ورودی
  دستی می‌آید.
- `get_content_warnings` برای نمایش/بازبینی؛ جست‌وجوی مدیریتی می‌تواند بر اساس دسته/وضعیت فیلتر کند.

## تست‌ها

- `test_phase2_regressions.py`: هشدارهای مستقل در برابر رده سنی، حفظ شاهد در ورودی `unknown`،
  تعارض present/absent، اولویت دستی، عدم استنتاج از ژانر.
- تست‌های فاز ۳: فیلتر/جست‌وجوی هشدارها و مؤثر بودن شواهد پس از upsert مکرر.

## نمونه رفتار مؤثر

| شاهد منبع A | شاهد منبع B | نتیجه مؤثر |
|---|---|---|
| violence: present / moderate | violence: absent | تعارض؛ هر دو حفظ؛ نمایش نیازمند بازبینی/اولویت دستی |
| violence: present / mild | violence: unknown | present/mild معتبر می‌ماند |
| دستی: absent | خودکار: present/severe | دستی اولویت دارد |
| بدون شاهد | — | بدون ردیف مؤثر/`unknown`، نه `absent` |

## محدودیت‌ها

- منابع فعلی (f2m/zard/HexDL) ممکن است داده ساخت‌یافته هشدار نداشته باشند؛ در این حالت فقط
  ورودی دستی/منابع آینده تأمین‌کننده است. وسعت پوشش هشدارها در تولید فعلی `NOT VERIFIED`
  (جدول وجود ندارد و مهاجرت نشده است).
- دامنه/دسته‌ها در کد تعریف شده‌اند؛ افزودن دسته جدید نیازمند به‌روزرسانی `normalize_category` و
  مستندات است.
- رفتار Rust/UI در نمایش هشدارها بیلد نشده (`NOT VERIFIED`).

========== END FILE: CONTENT_WARNINGS.md ==========

========== BEGIN FILE: metadata\DOCUMENTARY_CLASSIFICATION.md ==========

# تشخیص و طبقه‌بندی مستند (Documentary Classification)

## قواعد تشخیص (`metadata.py`, پارسرها — `VERIFIED`)

- `metadata.is_documentary_genres`: تشخیص از ژانر/برچسب صفحه (مثل «مستند»، Documentary) و
  شواهد صفحه؛ نه از واژه‌های عمومی منو/فوتر.
- `metadata.derive_fields` / `enrich_result`: پرچم `is_documentary` و پرچم‌های مرتبط
  (`is_animation`, `is_anime`, `is_iranian`, `media_type` در صورت وجود) را محاسبه/ادغام می‌کند.
- در Zard، واژه‌های منو نمی‌توانند ژانر/مستند بسازند؛ استخراج فقط از برچسب‌های ساخت‌یافته/ابتدای
  متن معتبر است (`extract_genres_from_text`, `_value_after`).
- در HexDL، افزونه باید پرچم مستند را برای صفحات مستند ست کند (اصلاح فاز ۱).
- **ادغام:** `is_documentary` با `max` ادغام می‌شود؛ رفرش ناقص/فقدان واژه مستند پرچم موجود را پاک
  نمی‌کند (اصلاح فاز ۲؛ `test_phase2_regressions.py`).

## یافته‌های تولید (dry-run فاز ۱)

از `docs/qa/phase1_production_audit_summary.json` و گزارش فاز ۱:
- **7,048** اصلاح پیشنهادی `is_documentary` (مواردی که باید ۰ یا ۱ شوند)
- **770** مورد نیازمند بازبینی دستی (`review_queue`/صف بازبینی)
- **35** صفحه غیرعنوان HexDL که نباید به عنوان تبدیل شوند
- snapshot فاز ۳: ۸٬۲۱۹ عنوان مستند و ۷٬۹۹۶ غیرمستند (۸٬۲۱۹ + ۷٬۹۹۶ = ۱۶٬۲۱۵).
- هیچ اصلاحی روی تولید اعمال نشد؛ اسکریپت `scripts/repair_documentary.py` با dry-run پیش‌فرض
  و بکاپ بومی قابل اجراست.

## ابزارها

- `scripts/repair_documentary.py`: `inspect`, `native_backup`, `main`؛ گزارش شمارش/نمونه‌ها و
  اعمال فقط با فلگ صریح (طبق کد/مستندات اسکریپت).
- `scripts/audit_ratings.py`/`repair_ratings.py` هم‌زمان داده‌های امتیاز/رده را پوشش می‌دهند.
- `scripts/plugins/hexdl_documentary.py` (`_type_name`, `_meta`, `parse_detail`) مسئول پرچم/نوع
  مستند در واردات دستی است.

## تست‌ها

- `test_phase2_regressions.py`: حفظ `is_documentary` هنگام رفرش ناقص؛ عدم بازنویسی با ارزش خالی.
- تست‌های فاز ۱/پارسر: تشخیص مستند/غیرمستند در fixtureهای f2m/zard/HexDL (طبق گزارش فاز ۱).
- `test_phase3_mission_scenario.py`: چرخه کامل شامل متادیتا/پرچم‌ها در ۳۲ مرحله.

## محدودیت‌ها و تصمیم آینده

- طبقه‌بندی heuristic است؛ موارد مرزی (مستند-نمایشی، سریال مستند) ممکن است به بازبینی نیاز داشته باشند.
- ۷۷۰ مورد بازبینی + ۳۵ صفحه غیرعنوان باید پیش از هر اصلاح انبوه بررسی شوند.
- پس از مهاجرت اسکیمای ۵ و اجرای تعمیر کنترل‌شده، توصیه می‌شود ممیزی مجدد (فقط‌خواندنی) اجرا و
  نتیجه در گزارش ثبت شود (`PLANNED`).

========== END FILE: DOCUMENTARY_CLASSIFICATION.md ==========

========== BEGIN FILE: metadata\IMDB_EXTRACTION.md ==========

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

========== END FILE: IMDB_EXTRACTION.md ==========

========== BEGIN FILE: metadata\METADATA_PIPELINE.md ==========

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
  `test_idempotent_ingestion_keeps_completeness`).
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

========== END FILE: METADATA_PIPELINE.md ==========

========== BEGIN FILE: project\PROJECT_CURRENT_STATE.md ==========

# وضعیت فعلی پروژه — ۲۰۲۶-۱۲-۲۰

## خط وضعیت سریع

| موضوع | وضعیت | شاهد |
|---|---|---|
| تست پایتون | `216 passed in 24.76s` (اجرای فاز ۴) | `docs/qa/phase4_full_tests.log` |
| تست هدفمند فاز ۳ + بومی | `28 passed in 9.32s` | گزارش فاز ۳ |
| `npx tsc --noEmit` / `npm run lint` | خروج ۰ | `docs/qa/phase4_tsc.log` |
| `compileall` | خروج ۰ | اجرای فاز ۴ |
| Rust / Tauri build | `BLOCKED` (نبود `cargo`/`rustc`) | `PRIMARY_COMPUTER_RECOVERY.md` |
| تست UI | `NOT VERIFIED` | — |
| تست زنده منابع | `NOT VERIFIED` (Zard 451 از IP غیرایرانی) | `SELECTORS.md` |
| دیتابیس تولید | اسکیمای ۴، ۱۶٬۲۱۵ عنوان، دست‌نخورده | snapshot فاز ۳ |
| مهاجرت تولید به اسکیمای ۵ | انجام‌نشده، نیازمند بکاپ/تأیید | گزارش فاز ۱/۳ |
| آلودگی تاریخی | ۷٬۰۴۸ اصلاح پیشنهادی، ۷۷۰ بازبینی، ۶ امتیاز خارج بازه، ۲۲ مشکوک | `phase1_production_audit_summary.json` |
| ممیزی تکراری تولید | ۱۷٬۷۶۸ کاندید، ۷۷ تأییدشده، ۱۴۸ پراطمینان، ۲۹۱ گروه ID یکسان | `phase3_duplicate_audit.json` |
| بنچمارک ۱۶k | فیلتر ترکیبی ۲۸۶ms، آمار ۴۵ms، جست‌وجوی فارسی ۱٬۲۰۶ms | `bench_phase3.json` |
| مستندات دائمی | ساخته شد؛ اعتبارسنجی در `qa/DOCUMENTATION_AUDIT.md` | `scripts/validate_docs.py` |

## وضعیت کد فعلی

- **پایتون (`catalog_scraper/`)**: موتور کامل خط لوله، اسکیمای ۵، هویت/ادغام، جست‌وجوی مدیریتی،
  رده/هشدار، رسانه، حالت‌های دسترسی، لاگ ساخت‌یافته و اسکریپت‌های ممیزی/بنچمارک فعال و تست‌شده‌اند.
- **Rust/Tauri (`src-tauri/`)**: فرمان‌های کاتالوگ، کتابخانه، اسکن، درایو، جابجایی، TMDB، افزونه و
  جست‌وجو در سورس موجودند و در `src-tauri/src/lib.rs` ثبت شده‌اند؛ اما بدون `cargo`/`rustc` کامپایل و
  تست نشده‌اند. تغییر فاز ۲ در `local_assets.rs` (`looks_kids`) بدون بیلد است.
- **رابط کاربری (`src/`)**: کد React موجود است؛ فقط `tsc --noEmit` پاس شده و تست تعاملی/مرورگری انجام نشده است.
- **دیتابیس تولید**: `D:\DOWNBOX\data\catalog.sqlite3` + WAL 84MB، mtime `2026-12-19 18:44:42`
  بدون تغییر. فاقد جداول `title_age_ratings`/`content_warnings`، ستون `age_rating_status` و ایندکس‌های
  جدید است. جزئیات: [DATABASE_STATISTICS.md](../database/DATABASE_STATISTICS.md).

## وضعیت مستندات

- تمام مسیرهای خواسته‌شده در `docs/` ساخته شدند؛ مستندات موجود `docs/qa/` حفظ شد.
- نقطه شروع تحویل: [AI_HANDOVER.md](../handover/AI_HANDOVER.md).
- باگ‌های ثبت‌شده با شواهد و تست: [BUG_REGISTER.md](../qa/BUG_REGISTER.md).
- کارهای بعدی: [NEXT_ACTIONS.md](../handover/NEXT_ACTIONS.md) و
  [EXOBOX_AUTONOMOUS_TASK_QUEUE.md](../qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md).

## هشدارهای فوری

1. **پیش از هر نوشتن روی تولید:** بکاپ تازه بگیرید و مهاجرت اسکیمای ۴→۵ را در پنجره کنترل‌شده اجرا کنید.
2. **هیچ تعمیر/ادغام انبوهی را خودکار اجرا نکنید:** اسکریپت‌های repair پیش‌فرض dry-run دارند و ممیزی
   تکراری‌ها فقط پیشنهاد می‌دهد.
3. **اعتبارنامه‌های نمونه در سورس:** `catalog_scraper/config.py` و `catalog_scraper/.env.example` شامل
   مقادیر پیش‌فرض شبیه اعتبارنامه واقعی هستند؛ مقادیر در مستندات تکرار نشده‌اند. چرخش گذرواژه و حذف
   مقادیر از سورس/توزیع پیشنهاد می‌شود (`KNOWN_ISSUES`).

========== END FILE: PROJECT_CURRENT_STATE.md ==========

========== BEGIN FILE: project\PROJECT_HISTORY.md ==========

# تاریخچه پروژه EXOBOX

این سند بین سه منبع تمایز می‌گذارد: (۱) تاریخچه قدیمی ثبت‌شده در `CHANGELOG.md` ریشه پروژه
(`REPORTED`؛ تاریخ‌های ۲۰۲۶-۱۲-۱۴ تا ۲۰۲۶-۱۲-۱۷)، (۲) یافته‌های مهندسی فازهای ۱ تا ۳ روی رایانه اصلی
(`VERIFIED`/`PARTIALLY VERIFIED` طبق گزارش‌های QA)، و (۳) مستندسازی فاز ۴ (همین کار).

## ۱. مسیر قدیمی پروژه (REPORTED)

بر اساس `CHANGELOG.md` ریشه:

- **فاز ۱ تا ۲ (نسخه وب و طراحی دسکتاپ، نصب‌کننده):** رابط React/Vite برای مدیریت آرشیو چند هارد،
  طراحی بک‌اند Rust/Tauri v2، ساخت نصب‌کننده ویندوز.
- **فاز ۳ (اسکرپر Film2Media و اتصال دسکتاپ):** اسکرپر ماژولار `scraper/film2media/` با ورود/کپچا و
  UUIDv5؛ پل `commands/film2media.rs` و جدول‌های `f2m_items`/`f2m_assets`/`f2m_runs`؛ رفع مشکلات
  کپچا، UTF-8 روی کنسول ویندوز، تکرارنکردن و پشتیبان JSON.
- **فاز ۴ (موتور کاتالوگ کامل):** ساخت `catalog_scraper/` برای f2m و zard، صف پایدار `items_state`،
  جلوگیری از تکراری بین دو سایت، حالت `--metadata-only`، فایل وضعیت زنده و فرمان‌های
  `catalog_status`/`catalog_run`/`catalog_sync`.
- **فاز ۱۲ تا ۱۶ (نسخه‌های ۱.۱.۰ تا ۱.۱.۳):** افزونه اسکرپر دستی، دوبله/زیرنویس دقیق، داده متنی کامل،
  ارتقای موتور و ترمیم، حالت بی‌وقفه، اسکرپر موازی + TMDB + تریلر + لیست خطاها.
- جزئیات کامل در `CHANGELOG.md` و `DESKTOP.md` ریشه پروژه حفظ شده است.

## ۲. تفاوت نسخه لپ‌تاپ و رایانه اصلی (REPORTED/VERIFIED)

- در گزارش‌های لپ‌تاپ (میزبان `DESKTOP-FANNLUQ`، کپی کاری در `Temp`)، فقط پایگاه‌داده کوچک پروژه
  `catalog\catalog.sqlite3` دیده شده بود (۵ عنوان) و اعداد تاریخی ۱۶٬۲۱۵-title در آن محیط بازتولید نشد.
- روی رایانه اصلی (`Rayaneh_Komak`) در ۲۰۲۶-۱۲-۲۰، پایگاه‌داده واقعی در
  `D:\DOWNBOX\data\catalog.sqlite3` پیدا شد (`docs/qa/PRIMARY_COMPUTER_RECOVERY.md`, `VERIFIED` فقط‌خواندنی).
- گزارش فاز ۱ لپ‌تاپ در `docs/qa/EXOBOX_PHASE_01_REPORT_LAPTOP_ARCHIVE.md` بایگانی شد؛ گزارش فاز ۲
  لپ‌تاپ نیز در `docs/qa/EXOBOX_PHASE_02_REPORT_LAPTOP_ARCHIVE.md` نگه داشته شده است.

## ۳. فازهای مهندسی روی رایانه اصلی (۲۰۲۶-۱۲-۲۰)

### فاز ۱ — بازیابی، سلامت پایگاه‌داده، اصلاح اسکرپرها (`PARTIALLY VERIFIED`)
- خط پایه: `133 passed, 3 failed in 26.56s` (`VERIFIED`).
- بکاپ بومی SQLite از تولید با `integrity_check=ok` و `foreign_key_check=0`.
- توضیح اختلاف ۱۲۴ عنوان: `16,215 − 16,091 = 124` = ۵۲ عنوان فقط HexDL + ۷۲ عنوان بدون منبع.
- اصلاحات: HexDL (`is_documentary`, IMDb rating)، پارسر Zard (`.zn-*` و خطوط برچسب‌دار)،
  `stats.titles_by_site` با JOIN، تراکنش/rollback مهاجرت، جداسازی خرابی منابع.
- نتیجه: `170 passed in 14.25s`؛ Rust و تست زنده `NOT VERIFIED`.
- جزئیات: [گزارش فاز ۱](../qa/EXOBOX_PHASE_01_REPORT.md).

### فاز ۲ — ایمنی محتوا، کیفیت متادیتا، رسانه (`PARTIALLY VERIFIED`)
- رده سنی و هشدارهای محتوایی مستقل با شواهد هر منبع، تعارض و ردیف دستی.
- اعتبارسنجی عددی در `Store._clean_payload`؛ جداسازی امتیاز TMDB از IMDb؛ حفظ `is_documentary` در
  رفرش ناقص؛ رد تصاویر placeholder؛ ممیزی غیرمخرب سازگاری رسانه تولید.
- تست بومی ffmpeg/ffprobe و قفل فایل ویندوز؛ سیاست فشرده‌سازی تریلر بعداً به «حفظ رزولوشن + سقف بیت‌ریت»
  به‌روزرسانی شد.
- نتیجه: `205 passed in 87.28s`؛ Rust (`local_assets.rs`) بیلد نشد.
- جزئیات: [گزارش فاز ۲](../qa/EXOBOX_PHASE_02_REPORT.md).

### فاز ۳ — هویت کانونیکال، ممیزی تکراری، همگام‌سازی، جست‌وجو، پایداری (`PARTIALLY VERIFIED`)
- ممیزی کامل فقط‌خواندنی تولید: ۱۶٬۲۱۵ عنوان، ۱۷٬۷۶۸ کاندید جفت، ۲۹۱ گروه با ID خارجی یکسان؛
  هیچ ادغامی روی تولید انجام نشد.
- تقویت هویت/ادغام، ۷ تست تکمیلی، سناریوی کامل ۳۲ مرحله‌ای با ffmpeg واقعی، لاگ ساخت‌یافته
  `log_operation`، فیلترهای جست‌وجوی مدیریتی و `missing_field`، حالت‌های دسترسی/دانلود.
- بنچمارک ایزوله ۱۶٬۰۰۰ عنوانی با بهبود فیلتر ترکیبی (حدود ۹۳ برابر) و آمار (حدود ۴۲۴ برابر).
- اصلاح `completeness` در رفرش ناقص؛ بهینه‌سازی و سخت‌گیری ممیزی تکراری‌ها.
- نتیجه: `216 passed in 24.01s`؛ Rust و تست زنده `NOT VERIFIED`؛ دیتابیس تولید دست‌نخورده اسکیمای ۴.
- جزئیات: [گزارش فاز ۳](../qa/EXOBOX_PHASE_03_REPORT.md).

### فاز ۴ — مستندسازی دائمی، ممیزی و تحویل (همین کار)
- ایجاد ساختار کامل `docs/`، ثبت باگ‌ها، تاریخچه، شواهد تست، دستورالعمل تحویل، اسکریپت اعتبارسنجی
  مستندات و گزارش فاز ۴. وضعیت نهایی در [گزارش فاز ۴](../qa/EXOBOX_PHASE_04_REPORT.md).

## ۴. وضعیت نسخه‌ها و اسکیما

- اسکیمای فعلی کد: `SCHEMA_VERSION = 5` (`VERIFIED` در `catalog_scraper/store.py`).
- دیتابیس تولید: اسکیمای ۴، `scraper_version = 1.1.3` (`VERIFIED` فقط‌خواندنی؛ مهاجرت انجام نشد).
- پایگاه‌داده pilot پروژه: اسکیمای ۳، `scraper_version = 1.1.0`، ۵ عنوان (`VERIFIED` فقط‌خواندنی).
- `catalog/manifest.json`: `schema_version = 1`، `scraper_version = 1.0.0`، تاریخ ۲۰۲۶-۱۲-۱۴؛
  نسبت به دیتابیس pilot قدیمی/ناسازگار است (`VERIFIED` از محتوای فایل؛ علت دقیق `UNKNOWN`).
- جزئیات در [مهاجرت‌ها](../database/DATABASE_MIGRATIONS.md) و [آمار پایگاه‌داده](../database/DATABASE_STATISTICS.md).

========== END FILE: PROJECT_HISTORY.md ==========

========== BEGIN FILE: project\PROJECT_OVERVIEW.md ==========

# نمای کلی پروژه EXOBOX

## هویت پروژه

- نام کاربری/محصول: **EXOBOX** با نام محصول دسکتاپ **سینماتک مک (Cinematec Organizer)**
- نوع: برنامه دسکتاپ ویندوز برای آرشیو، مرتب‌سازی، جست‌وجو و کاتالوگ فیلم و سریال + موتور کامل کاتالوگ با پایتون
- نسخه‌های ثبت‌شده: `package.json` و `src-tauri/Cargo.toml` نسخه `1.1.6`؛ `catalog_scraper/store.py`
  ثابت `SCRAPER_VERSION = "1.1.3"` و `SCHEMA_VERSION = 5`.
- مسیر پروژه روی رایانه اصلی: `G:\ExoBox\exobox apps 2\orgnizerbox` — دیسک محلی ویندوز، بدون مخزن Git (`VERIFIED`).
- تاریخ این گردآوری: ۲۰۲۶-۱۲-20.

## هدف محصول

1. نگهداری آرشیو آفلاین فیلم/سریال کاربر روی چند هارد و مرتب‌سازی/انتقال ایمن فایل‌ها (`src-tauri`, `src/`).
2. ساخت کاتالوگ کامل و قابل‌جست‌وجو از منابع **Film2Media (f2m)**، **ZardFilm (zard)** و افزونه‌ها
   (از جمله HexDL) در SQLite، شامل متادیتا، لینک‌های ۴۸۰/۷۲۰، فصل/قسمت، پوستر/بنر، تریلر فشرده و زیرنویس.
3. جلوگیری از دانلود فیلم/قسمت کامل: لایه HTTP فقط متادیتا، لینک و رسانه‌های مجاز (پوستر/بنر/تریلر کوتاه)
   را می‌پذیرد (`VERIFIED` با تست‌های `test_guard.py`).
4. ارائه متادیتای ایمن و باکیفیت: رده سنی، هشدارهای مستقل محتوایی، اعتبارسنجی عددی و جلوگیری از انتساب اشتباه
   امتیاز سایت/TMDB به IMDb (`VERIFIED` در پایتون؛ فیلتر Rust خانواده `NOT VERIFIED` چون بیلد نشد).
5. همگام‌سازی تکرارپذیر (idempotent)، هویت کانونیکال پایدار، ممیزی غیرمخرب تکراری‌ها و جست‌وجوی مدیریتی.

## فناوری‌ها (خلاصه)

| لایه | فناوری | شاهد |
|---|---|---|
| دسکتاپ | Tauri v2، Rust (edition 2021، `rust-version 1.77.2`)، SQLx/SQLite، Tokio | `src-tauri/Cargo.toml` |
| رابط کاربری | React 19، Vite 8، TypeScript 7، Tailwind CSS 4، lucide-react، motion | `package.json` |
| سرور توسعه/وب | Express + tsx در `server.ts` | `package.json` |
| موتور کاتالوگ | Python 3.13.14، SQLite FTS5، requests، BeautifulSoup/lxml، PyYAML، Pillow، jdatetime | `catalog_scraper/requirements.txt`، محیط `VERIFIED` |
| رسانه | ffmpeg/ffprobe 9.0.2، libx264/AAC | محیط `VERIFIED` |
| تست | pytest برای پایتون؛ تست‌های Rust در `src-tauri/src/backend_tests.rs` اما اجرا نشده | `docs/qa/TEST_RESULTS.md` |

## اجزای اصلی

- `catalog_scraper/` — موتور خط فرمان و کتابخانه پایتون: کشف، احراز هویت، پارس، ذخیره، رسانه، TMDB، گزارش.
- `src-tauri/` — بک‌اند Rust/Tauri: فرمان‌های کاتالوگ، کتابخانه/اسکن، درایوها، جابجایی، جست‌وجو، تنظیمات، افزونه.
- `src/` — رابط React؛ `server.ts` — سرور وب/توسعه.
- `scripts/` — ممیزی‌ها، تعمیرهای کنترل‌شده، بنچمارک، مرج کنترل‌شده پایگاه‌داده و ابزارهای کشف.
- `scraper/` — اسکرپر قدیمی دستی Film2Media؛ `extension/` — افزونه مرورگر؛ `installer/` — نصب‌کننده‌های ویندوز.
- پایگاه‌داده تولید: `D:\DOWNBOX\data\catalog.sqlite3` (+WAL) با ۱۶٬۲۱۵ عنوان (`VERIFIED` فقط‌خواندنی).
- پایگاه‌داده pilot داخل پروژه: `catalog/catalog.sqlite3` با ۵ عنوان، اسکیمای ۳ (`VERIFIED` فقط‌خواندنی).

## وضعیت کلی (۲۰۲۶-۱۲-۲۰)

- فازهای مهندسی ۱ تا ۳ در پایتون عمدتاً `VERIFIED` هستند؛ جمع تست‌ها ۲۱۶ پاس (`VERIFIED`).
- Rust/UI به دلیل نبود `cargo`/`rustc` فقط بررسی کد شده است: `BLOCKED` برای بیلد و تست.
- تست زنده منابع انجام نشده است (Zard از IP غیرایرانی HTTP 451): `NOT VERIFIED`.
- دیتابیس تولید عمداً تغییر نکرده است: اسکیمای ۴ در برابر کد ۵، آلودگی‌های تاریخی و یافته‌های ممیزی
  نیازمند تصمیم/اجرای کنترل‌شده کاربر هستند.
- گزارش کامل وضعیت: [PROJECT_CURRENT_STATE.md](PROJECT_CURRENT_STATE.md) و
  [EXOBOX_CURRENT_STATE.md](../qa/EXOBOX_CURRENT_STATE.md).

========== END FILE: PROJECT_OVERVIEW.md ==========

========== BEGIN FILE: project\PROJECT_REQUIREMENTS.md ==========

# نیازمندی‌های پروژه EXOBOX

این سند نیازمندی‌های قابل‌بازیابی از کد، گزارش‌های QA و دستورهای فازهای ۱ تا ۴ را ثبت می‌کند.
هر نیازمندی با وضعیت پیاده‌سازی/تأیید مشخص شده است.

## ۱. نیازمندی‌های کسب‌وکار و محصول

| شناسه | نیازمندی | وضعیت |
|---|---|---|
| REQ-001 | آرشیو و مرتب‌سازی آفلاین فیلم/سریال روی دیسک‌های محلی و چند هارد | `PARTIALLY VERIFIED` (Rust/UI بیلد نشد) |
| REQ-002 | ساخت کاتالوگ کامل از Film2Media و ZardFilm با قابلیت ادامه پس از قطع | `VERIFIED` در تست‌های mock؛ تست زنده `NOT VERIFIED` |
| REQ-003 | جلوگیری از دانلود فیلم/قسمت کامل؛ فقط متادیتا، لینک، پوستر/بنر/تریلر کوتاه | `VERIFIED` (تست‌های `test_guard.py`) |
| REQ-004 | لینک‌های ۴۸۰/۷۲۰؛ ۱۰۸۰ فقط به‌صورت پرچم `has_1080` و بدون ذخیره لینک | `VERIFIED` |
| REQ-005 | جست‌وجوی مدیریتی فارسی/انگلیسی/IMDb/سال/ژانر/منبع/رده/هشدار/رسانه/دانلود | `VERIFIED` در `Store.search_titles`؛ UI/Rust `PARTIALLY VERIFIED` |
| REQ-006 | یک اثر واقعی = یک عنوان کانونیکال با چند منبع/نسخه/لینک/رسانه | `VERIFIED` در پایتون |
| REQ-007 | جلوگیری از ادغام خودکار آثار جدا (remake، فیلم/سریال، ID متعارض) | `VERIFIED` |
| REQ-008 | همگام‌سازی تکرارپذیر با پاسخ ناقص/قطع/ادامه | `VERIFIED` |
| REQ-009 | رده‌بندی سنی و هشدارهای محتوایی مستقل با تعارض/دستی | `VERIFIED` در پایتون؛ Rust `NOT VERIFIED` |
| REQ-010 | رسانه معتبر (WebP/MP4) با اعتبارسنجی واقعی و جایگزینی اتمیک | `VERIFIED` با PIL و ffmpeg/ffprobe 9.0.2 |
| REQ-011 | پشتیبانی از درایو قطع/وصل مجدد بدون حذف ارجاع یا دانلود مجدد | `VERIFIED` در `media_state.py` |
| REQ-012 | گزارش و لاگ ساخت‌یافته بدون افشای داده حساس | `VERIFIED` (تست‌های لاگ/redaction) |
| REQ-013 | کارایی مناسب در کاتالوگ تاریخی ~۱۶٬۰۰۰ عنوان | `PARTIALLY VERIFIED` (بنچمارک ایزوله؛ جست‌وجوی فارسی full scan) |
| REQ-014 | مستندسازی دائمی و قابل‌اعتبارسنجی برای تحویل به عامل/توسعه‌دهنده | `VERIFIED` در صورت پاس `scripts/validate_docs.py` |

## ۲. نیازمندی‌های ایمنی داده و تولید

- پایگاه‌داده تولید `D:\DOWNBOX\data\catalog.sqlite3` فقط‌خواندنی بررسی شود؛ تغییر، تعمیر، ادغام یا حذف
  خودکار ممنوع است. هر اجرای اصلاحی باید ابتدا dry-run و سپس با تأیید کاربر و بکاپ انجام شود (`VERIFIED` رعایت‌شده).
- تست‌ها فقط روی دیتابیس‌ها و پوشه‌های موقت/disposable اجرا شوند (`VERIFIED`).
- مهاجرت اسکیما افزایشی و تراکنشی باشد؛ اگر نسخه دیتابیس از کد جدیدتر است، بدون تغییر رد شود (`VERIFIED`).
- اسرار/کوکی‌ها/گذرواژه‌ها در مستندات و لاگ‌ها افشا نشوند (`VERIFIED` برای مستندات و لاگ ساخت‌یافته؛
  وجود پیش‌فرض‌های اعتبارنامه در سورس/config یک ریسک امنیتی جداگانه ثبت‌شده است).

## ۳. نیازمندی‌های فنی

- SQLite با WAL، `busy_timeout=30000`، `synchronous=NORMAL`، `foreign_keys=ON` (`VERIFIED` در اسکیما).
- مسیرهای رسانه در دیتابیس نسبی و نسبت به پوشه `catalog` باشند (`VERIFIED`).
- تشخیص هویت با شواهد معتبر: IMDb/TMDB، نام نرمال + سال + نوع؛ سال نامشخص فقط به عنوان یکتا؛
  شواهد متعارض → جدا/صف بازبینی (`VERIFIED`).
- پاسخ ناقص منبع نباید متادیتای موجود، `is_documentary`، رده دستی، هشدارها، رسانه یا `completeness` را
  کاهش دهد (`VERIFIED`؛ اصلاح فاز ۲ و ۳).
- جدا کردن خطاهای منبع (timeout، 451، 429، 403/404، بلاک مکرر) و ادامه منابع مستقل (`VERIFIED` mock؛
  زنده `NOT VERIFIED`).
- پشتیبانی از افزونه‌های اسکرپر دستی Python/YAML/JSON با اعتبارسنجی (`VERIFIED` تست `test_plugins.py`).

## ۴. نیازمندی‌های رسانه و ذخیره‌سازی

- پوستر حداکثر ۶۰۰×۹۰۰، بنر ۱۲۸۰×۷۲۰، عکس بازیگر ۳۰۰×۴۵۰؛ خروجی WebP کیفیت ۸۰ (`VERIFIED`).
- رد HTML/خراب/ناقص/صفر بایت/placeholder کمتر از ۸×۸ (`VERIFIED`).
- تریلر مستقیم با ffmpeg/ffprobe اعتبارسنجی و فشرده شود؛ رزولوشن منبع حفظ شود و بیت‌ریت با CRF 30 و
  سقف وابسته به رزولوشن کنترل شود؛ تلاش دوم CRF 32 بدون صدا همان رزولوشن (`VERIFIED` بومی).
- تریلر نامعتبر موجود تا رسیدن جایگزین معتبر حفظ شود؛ فایل نیمه‌کاره/موقت پاک شود (`VERIFIED`).
- حالت‌های `verified_available`، `missing`، `corrupt`، `disconnected_drive`، `temporarily_inaccessible`،
  `unverified` و حالت‌های دانلود جدا باشند؛ قطع درایو باعث حذف ارجاع/دانلود مجدد نشود (`VERIFIED`).
- درخواست هم‌زمان دانلود یک مقصد فقط یک بار اجرا شود؛ قفل WinError 32 با تلاش محدود مدیریت شود (`VERIFIED`).

## ۵. نیازمندی‌های محتوا

- رده‌سنتی: پشتیبانی G/PG/PG-13/R/NC-17/TV-*/U/12/12A/15/16+/18+/همه سنین/برچسب فارسی؛
  `Not Rated`/`Unrated` → `unrated`؛ خالی → `missing`/`unknown`؛ ورود دستی اولویت دارد (`VERIFIED`).
- هشدارها: دسته‌های مستقل، `present/absent/unknown`، `none/mild/moderate/severe/unknown`؛ تعارض حفظ؛
  `unknown` داده معتبر را پاک نمی‌کند؛ از ژانر استنتاج نمی‌شود (`VERIFIED`).
- مستند: تشخیص از ژانر/شواهد صفحه، نه واژه‌های منوی سایت؛ رفرش ناقص پرچم را پاک نکند (`VERIFIED`).

## ۶. نیازمندی‌های مستندسازی (فاز ۴)

- ساخت ساختار کامل `docs/`، ثبت باگ با شناسه پایدار `EXO-BUG-NNNN`، تاریخچه تغییرات و تصمیم‌ها،
  مرجع ماژول‌ها و اسکیمای کامل، دیاگرام‌های Mermaid، تحویل AI/توسعه‌دهنده، اعتبارسنجی خودکار و
  گزارش فاز ۴ به فارسی با وضعیت نهایی دقیق (`VERIFIED` پس از اجرای اعتبارسنجی؛ به `qa/DOCUMENTATION_AUDIT.md` رجوع کنید).

## ۷. خارج از محدوده / به تعویق افتاده

- موتور دانلود جدید (aria2 یا مشابه): به فاز بعد موکول شد؛ فاز ۳ فقط منطق موجود را اصلاح کرد.
- توزیع روی چند هارد برای موتور کاتالوگ، UI تبلت، Telegram، بازطراحی نامرتبط یا تغییر فریم‌ورک: خارج از محدوده.
- تست زنده F2M/Zard/HexDL و بیلد Rust تا فراهم‌شدن محیط (IP ایران، `cargo`/`rustc`) به تعویق افتاده است.

========== END FILE: PROJECT_REQUIREMENTS.md ==========

========== BEGIN FILE: project\PROJECT_ROADMAP.md ==========

# نقشه راه پروژه EXOBOX

اولویت‌ها بر اساس ریسک داده، صحت و قابلیت تأیید مرتب شده‌اند. برچسب `PLANNED` به معنی پیاده‌سازی‌نشده است.

## P0 — ایمنی داده و مهاجرت تولید (نیازمند تأیید کاربر)

1. **بکاپ تازه و بررسی‌شده تولید:** ساخت بکاپ با SQLite Backup API و اجرای `integrity_check`/`foreign_key_check`
   روی نسخه بکاپ؛ ثبت sha256 و اندازه. (بکاپ فاز ۱ موجود است اما قبل از هر تغییر جدید باید بکاپ تازه
   گرفته شود.) — `PLANNED` / نیازمند تأیید.
2. **مهاجرت اسکیمای ۴→۵ در پنجره کنترل‌شده:** ابتدا روی کپی کامل تست، سپس اجرای برنامه/اسکرپر با کد
   جدید و بررسی schema/ردیف‌ها/`v_catalog`/integrity. — `PLANNED` / نیازمند تأیید.
3. **تعمیر داده تاریخی بر اساس تصمیم کاربر:** `repair_documentary.py` (۷٬۰۴۸ اصلاح پیشنهادی + ۷۷۰ بازبینی)،
   `repair_ratings.py` (۶ خارج از بازه + ۲۲ بازبینی)، بررسی ۳۵ صفحه غیرعنوان HexDL و ۲۲۹ گروه منبع تکراری.
   همه باید با dry-run، بکاپ و تأیید اجرا شوند. — `PLANNED` / نیازمند تأیید.

## P1 — تأیید محیط توسعه و منابع

4. **بیلد و تست Rust/Tauri:** نصب `cargo`/`rustc` (زنجیره ابزار سازگار با `rust-version 1.77.2`)، اجرای
   `cargo test`/`cargo check` و ساخت نصب‌کننده؛ سپس تست UI و فرمان‌های کاتالوگ/کتابخانه. — `BLOCKED`.
5. **تست زنده منابع روی IP ایران:** ZardFilm (451 از IP فعلی)، ورود/کپچای F2M، و در صورت دسترسی
   نمونه HTML واقعی HexDL؛ اعتبارسنجی پارسرها با داده واقعی. — `NOT VERIFIED` / `BLOCKED`.
6. **تست یکپارچه UI با `search_titles`:** اطمینان از پوشش فیلترهای مدیریتی جدید (رده/هشدار/متادیتای ناقص)
   در فرمان‌های Rust و UI بدون بازطراحی نامرتبط. — `NOT VERIFIED`.

## P2 — کیفیت داده و تکراری‌ها

7. **بازبینی انسانی ممیزی تکراری‌ها:** بررسی ۷۷ `confirmed_duplicate`، ۱۴۸ `high_confidence` و
   ۲۹۱ گروه ID یکسان؛ ادغام فقط روی کپی دیتابیس با `merge_titles(dry_run=True)` و rollback/بکاپ. — `PLANNED`.
8. **کاهش کاندیدهای مبهم ممیزی:** بررسی ۳٬۹۵۰ مورد `ambiguous` و بهبود تدریجی قواعد شباهت نام/سال
   بدون ادغام خودکار. — `PLANNED`.
9. **پاک‌سازی/بررسی رسانه تاریخی:** ۱ فایل ناموجود، ۷۸ فایل یتیم، ۱۰٬۶۹۱ مسیر مشترک (شامل ۷۵۶ بین عنوان‌ها)
   و ۱ عنوان با دو تریلر ok — تصمیم کاربر و ابزار گزارش‌گیری، بدون حذف خودکار. — `PLANNED`.

## P3 — عملکرد و تکامل

10. **بهینه‌سازی جست‌وجوی فارسی:** افزودن ستون/ایندکس نرمال‌شده یا FTS با حفظ صحت نرمال‌سازی؛ هدف کاهش
    زمان ~۱٫۲ ثانیه‌ای در ۱۶٬۰۰۰ عنوان. — `PLANNED`.
11. **تکمیل پرووننس متادیتا:** ستون جدا برای آرای IMDb و منبع شمارش فصل/قسمت؛ مدیریت بهتر جایگزینی
    عنوان فارسی از منبع دوم. — `PLANNED`.
12. **بازفشرده‌سازی اختیاری تریلرهای قدیمی:** فقط با تصمیم کاربر و بکاپ؛ سیاست فعلی تریلرهای قدیمی را
    دست نمی‌زند. — `DEFERRED`.
13. **موتور دانلود جدید:** خارج از محدوده فاز ۳؛ در صورت نیاز در فاز بعد (با رعایت حالت‌های `media_state`). — `DEFERRED`.
14. **موارد خارج از محدوده:** UI تبلت، Telegram، aria2، توزیع چند-هاردی کاتالوگ، بازطراحی/تغییر فریم‌ورک. — `DEFERRED`.

## معیارهای پایان فازهای بعدی

- هر تغییر: تست رگرسیون جدید/به‌روز، اجرای `pytest`، `npx tsc --noEmit`، `compileall` و
  `python scripts/validate_docs.py`.
- هر تغییر داده: بکاپ، dry-run، تأیید کاربر، ثبت در `BUG_REGISTER`/`CHANGELOG` و شواهد در `docs/qa/`.

========== END FILE: PROJECT_ROADMAP.md ==========

========== BEGIN FILE: qa\BASELINE_TEST_RESULTS.md ==========

# نتیجه خط پایه تست‌ها — EXOBOX (کامپیوتر اصلی)

تاریخ: ۲۰۲۶-۱۲-۲۰
دستور: `python -m pytest catalog_scraper/tests -q`
محیط: `G:\ExoBox\exobox apps 2\orgnizerbox`، Python 3.13.14، بدون مخزن Git

## ۱. نتیجه خط پایه (پیش از هر اصلاح)

**133 passed, 3 failed in 26.56s**

نتیجه تاریخی «53 passed, 4 failed» از لپ‌تاپ با وضعیت فعلی این کامپیوتر یکسان نبود و بازتولید نشد. سه شکست واقعی خط پایه در ادامه ثبت شده است.

## ۲. جزئیات شکست‌های خط پایه

### شکست ۱
- شناسه: `catalog_scraper/tests/test_phase3_e2e.py::test_phase3_isolated_e2e_30_steps`
- فایل: `catalog_scraper/tests/test_phase3_e2e.py` خط ۴۳۹
- پیام: `AssertionError: assert (0 == 1)` برای `combo["total"]`
- رفتار مورد انتظار: فیلتر ترکیبی `type=series, source=zard, age_status=rated, warning_category=violence, warning_status=present, has_download=True, has_poster=True` یک عنوان (Dexter) برگرداند.
- رفتار مشاهده‌شده: صفر عنوان.
- علت احتمالی/تأییدشده: فیلتر `has_poster=True` در `Store.search_titles` فقط پوستر با `status='ok'` و `file_path` غیرخالی را می‌پذیرد. در تست فقط برای فیلم Verity پوستر دانلود شده بود و پوستر Dexter در وضعیت `pending` بود. با اجرای مرحله‌به‌مرحله فیلترها تأیید شد که تنها `has_poster=True` نتیجه را صفر می‌کند.
- پیش از تغییرات: بله (در اجرای اول قبل از هر ویرایش مشاهده شد).
- اصلاح: در ستاپ تست، دانلود و ثبت پوستر معتبر برای Dexter اضافه شد؛ منطق تولیدی فیلتر ضعیف نشد.

### شکست ۲
- شناسه: `catalog_scraper/tests/test_zard_parse.py::test_detail_basics`
- فایل: `catalog_scraper/tests/test_zard_parse.py` خط ۳۳ (و پس از اصلاح اول، خط ۳۷)
- پیام اول: `AssertionError: assert [] == ['Chris Columbus']` برای `directors`
- پس از اصلاح directors، پیام دوم: `assert None == 6.9` برای `imdb_rating`
- رفتار مورد انتظار: استخراج کارگردان و امتیاز IMDb از fixture ساختگی `zard-detail-synthetic.html`.
- رفتار مشاهده‌شده: کارگردان خالی و سپس IMDb خالی.
- علت تأییدشده: fixture ساختگی از کلاس‌های `.zn-*` و خط متنی `کارگردان: Chris Columbus` و `IMDb: 6.9` استفاده می‌کند، ولی پارسر فقط `.zh-cast`، `.zh-info` و ساختار `.zh-crew` را می‌شناخت.
- پیش از تغییرات: بله.
- اصلاح: در `catalog_scraper/parsers/zard.py` انتخابگر `.zn-cast`، `.zn-info` و fallback خط برچسب‌دار برای کارگردان/نویسنده اضافه شد.

### شکست ۳
- شناسه: `catalog_scraper/tests/test_zard_parse.py::test_cast_dedupe`
- فایل: `catalog_scraper/tests/test_zard_parse.py` خط ۶۱
- پیام: `AssertionError: assert 0 == 1` برای `names.count("Tom Hanks")`
- رفتار مورد انتظار: بازیگران از بلوک `.zn-cast` استخراج و تکراری‌ها حذف شوند.
- رفتار مشاهده‌شده: لیست بازیگران خالی.
- علت تأییدشده: همان علت شکست ۲؛ انتخابگر `.zn-cast` پوشش داده نمی‌شد.
- پیش از تغییرات: بله.
- اصلاح: انتخابگر `.zn-cast a[href*='/person/']` اضافه شد و تست پاس شد.

## ۳. وضعیت پس از اصلاحات

- `python -m pytest catalog_scraper/tests -q` → **170 passed in 14.25s** (۱۶۹ تست قبلی + تست‌های جدید؛ هیچ شکستی باقی نماند)
- تست‌های جدید این فاز: ۳۴ مورد در ۵ فایل:
  - `test_phase1_migration.py` (۴)
  - `test_phase1_source_failures.py` (۱۳)
  - `test_phase1_stats.py` (۶)
  - `test_phase1_hexdl_plugin.py` (۹)
  - `test_phase1_repair_scripts.py` (۲)
- `npx tsc --noEmit` → exit 0 (بدون خطا)
- `python -m compileall -q catalog_scraper scripts/plugins scripts/repair_ratings.py scripts/audit_ratings.py` → موفق
- بیلد/تست Rust: اجرا نشد (`cargo`/`rustc` نصب نیست)
- تست زنده لاگین/کپچا و اسکرپ زنده زردفیلم/HexDL: اجرا نشد

========== END FILE: BASELINE_TEST_RESULTS.md ==========

========== BEGIN FILE: qa\BUG_REGISTER.md ==========

# ثبت باگ‌های EXOBOX

قالب هر باگ همه فیلدهای خواسته‌شده را دارد. «وضعیت» فقط زمانی `VERIFIED`/`FIXED VERIFIED` است که
تست رگرسیون با نتیجه پاس در شواهد ثبت شده باشد. تاریخ‌ها ۲۰۲۶-۱۲-۲۰ (تاریخ محلی سیستم؛ ساعت/منطقه
زمانی در شواهد ثبت نشده) هستند، مگر تاریخ دیگری ذکر شود. فایل شواهد اصلی هر فاز:
`EXOBOX_PHASE_01_REPORT.md` تا `03` و JSONهای همراه در `docs/qa/`.

---

## EXO-BUG-0001 — پارسر Zard برای ساختار واقعی صفحه و تکرار بازیگران ناقص بود
- **Severity / Priority / Status:** High / P1 / `FIXED VERIFIED` (تست‌های ایزوله؛ زنده `NOT VERIFIED`)
- **Discovery date:** ۲۰۲۶-۱۲-۲۰ (خط پایه فاز ۱؛ خطای `test_detail_basics`/`test_cast_dedupe` در BASELINE لپ‌تاپ نیز REPORTED بود)
- **Affected modules/files/functions:** `catalog_scraper/parsers/zard.py` (`parse_detail`, `_collect_links`, `_group_versions`, `_split_person`, `_crew`, `_dedupe_people`, `_value_after`)؛ `metadata.py` (`extract_genres_from_text`)
- **Original behavior:** ساختار واقعی `.zn-*`/خطوط برچسب‌دار(خلاصه/کارگردان/بازیگران) و تفکیک لینک‌ها/افراد در پارسر پوشش کافی نداشت؛ تست‌های پایه Zard شکست می‌خوردند.
- **Expected behavior:** استخراج درست عنوان، ژانر، عوامل، فصل/قسمت، نسخه‌ها، کیفیت gateway (۴۸۰/۷۲۰ و پرچم ۱۰۸۰) و حذف افراد تکراری.
- **Reproduction steps / fixture / observed failure:** اجرای `test_zard_parse.py::test_detail_basics` و `test_cast_dedupe` روی fixtureهای Zard؛ شکست در خط پایه (جزئیات در `BASELINE_TEST_RESULTS.md` و گزارش فاز ۱).
- **Root cause / technical explanation:** سلکتورها/الگوهای استخراج با HTML واقعی Zard هم‌خوان نبودند و لیست بازیگران/لینک‌ها بدون نرمال‌سازی/یکتاسازی پردازش می‌شد.
- **Implemented correction / reason:** اصلاح پارسر برای `.zn-*`، خطوط برچسب‌دار، گروه‌بندی نسخه/لینک، جداکردن Dexter بر اساس صدا/فصل و dedupe افراد؛ حفظ داده در برابر منو/فوتر.
- **Database impact:** فقط داده ورودی جدید/رفرش‌شده؛ تولید تغییر نکرد. **User-data impact:** هیچ داده کاربر حذف/تغییر نکرد (dry/ایزوله). **Compatibility impact:** سازگار با اسکیما ۵؛ ورودی قدیمی حفظ می‌شود.
- **Regression test ID(s):** `test_zard_parse.py::test_detail_basics`, `test_zard_parse.py::test_cast_dedupe`, `test_zard_parse.py::test_gateway_quality_mapping_and_1080_flag`, `test_phase1_regressions.py::test_zard_dexter_links_split_by_audio_and_season`
- **Test command:** `python -m pytest catalog_scraper/tests/test_zard_parse.py catalog_scraper/tests/test_phase1_regressions.py -q`
- **Before-fix result:** شکست تست‌های پایه Zard (`FAILED`, گزارش خط پایه). **After-fix result:** پاس در مجموعه ۲۱۶ تست (`VERIFIED`).
- **Remaining risks:** تست زنده روی IP ایران انجام نشد؛ تغییرات سایت ممکن است سلکتورها را بشکند. **Rollback:** بازگردانی تغییرات `parsers/zard.py`/`metadata.py` از کپی پیشین (در نبود Git، بکاپ دستی)؛ داده تولید دست‌نخورده است.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، `docs/qa/BASELINE_TEST_RESULTS.md`، `test_zard_parse.py`، `test_phase1_regressions.py`.

---

## EXO-BUG-0002 — افزونه HexDL پرچم مستند و IMDb را نادرست مدیریت و صفحات غیرعنوان را وارد می‌کرد
- **Severity / Priority / Status:** High / P1 / `FIXED VERIFIED` (ابزار/تست؛ داده تولید فقط dry-run)
- **Affected modules/files/functions:** افزونه HexDL (`scripts/plugins/hexdl_documentary.py` و نسخه AppData): `parse_detail`, `_extract_imdb_rating`, `_meta`, `_type_name`, `_get_downloads`
- **Original behavior:** `is_documentary` همیشه ۰ می‌شد؛ امتیاز IMDb از امتیاز رضایت/عناصر عمومی اشتباه خوانده می‌شد؛ صفحات غیرعنوان به عنوان تبدیل می‌شدند.
- **Expected behavior:** تشخیص مستند از ژانر/URL آرشیو/شواهد؛ پذیرش IMDb فقط با برچسب/ساختار معتبر (`tt`/بازه معتبر)؛ رد صفحات غیرعنوان.
- **Reproduction steps / fixture / observed:** تست‌های `test_phase1_hexdl_plugin.py` با fixture صفحه مستند/غیرمستند/آرشیو/امتیاز سایت/صفحه غیرعنوان؛ در تولید ۳۵ صفحه غیرعنوان شناسایی شد و بخشی از ۷٬۰۴۸ اصلاح پیشنهادی مستند بود.
- **Root cause:** منطق افزونه از پرچم/برچسب‌ها و شناسه IMDb ساختارمند استفاده نمی‌کرد و اعتبارسنجی نوع صفحه نداشت.
- **Implemented correction / reason:** اصلاح افزونه (پرچم مستند، IMDb معتبر، رد صفحه غیرعنوان)؛ نسخه اصلی در `docs/qa/backups/` بکاپ شد.
- **Database impact:** فقط ورود جدید/تعمیر آینده؛ تولید تغییر نکرد. **User-data impact:** ندارد. **Compatibility impact:** نتیجه افزونه با قرارداد Store/`_clean_payload` سازگار است.
- **Regression test IDs:** همه ۹ تست `test_phase1_hexdl_plugin.py` از جمله `test_non_documentary_page_is_not_marked_documentary`, `test_documentary_genre_marks_documentary`, `test_documentary_archive_url_marks_documentary`, `test_site_satisfaction_score_is_not_imdb_rating`, `test_explicit_imdb_label_is_accepted`, `test_out_of_range_imdb_value_is_rejected`, `test_non_title_page_is_rejected`
- **Command:** `python -m pytest catalog_scraper/tests/test_phase1_hexdl_plugin.py -q`
- **Before-fix:** تست‌ها/ممیزی رفتار نادرست را نشان می‌دادند (۳۵ صفحه غیرعنوان؛ `is_documentary=0`). **After-fix:** ۹ تست پاس؛ در مجموعه ۲۱۶ پاس (`VERIFIED`).
- **Remaining risks:** HTML واقعی HexDL در دسترس نبود؛ ۳۵ مورد تولید نیازمند بازبینی/تعمیر کنترل‌شده است. **Rollback:** بازگردانی افزونه از `docs/qa/backups/` یا کپی قبلی؛ داده تولید دست‌نخورده.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، `test_phase1_hexdl_plugin.py`، `phase1_production_audit_summary.json`.

---

## EXO-BUG-0003 — آمار `titles_by_site` و شمارش منابع/عنوان‌های یتیم نادرست بود
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/store.py` (`stats`, `pair_sites`), `catalog_scraper/qa.py` (`build_report`, `coverage`)
- **Original behavior:** شمارش منابع/عنوان‌ها با تکرار/منبع یتیم اشتباه جمع می‌شد (یا JOIN نادرست)؛ آمار با واقعیت هم‌خوان نبود.
- **Expected behavior:** `sources` ردیف‌ها، عناوین یکتا به تفکیک سایت، حذف منبع یتیم از شمارش عناوین یکتا و گزارش یتیم جداگانه.
- **Reproduction / fixture / observed:** `test_phase1_stats.py` موارد خالی/یک/چند منبع/تکرار/یتیم و `test_phase1_regressions.py::test_stats_reconcile_distinct_titles_and_sources`.
- **Root cause:** شمارش با JOIN ساده/بدون `DISTINCT`/فیلتر یتیم؛ تست‌های آماری پایه این حالت‌ها را پوشش نمی‌دادند.
- **Correction / reason:** اصلاح `stats` با شمارش درست/`DISTINCT` و کنارگذاشتن یتیم‌ها از عناوین، گزارش یتیم جداگانه.
- **DB impact:** فقط خواندن؛ **User-data impact:** ندارد؛ **Compatibility:** خروجی آمار موجود حفظ شده و اعداد اصلاح شدند.
- **Regression tests:** `test_phase1_stats.py` (۶ تابع) و `test_phase1_regressions.py::test_stats_reconcile_distinct_titles_and_sources`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase1_stats.py catalog_scraper/tests/test_phase1_regressions.py -q`
- **Before/After:** پیش از اصلاح تست‌های جدید/آمار خطا می‌دادند (`FAILED` در خط پایه/توسعه)؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** آمار معنایی وابسته به داده تاریخی است (۲۲۹ گروه منبع تکراری/یتیم). **Rollback:** بازگردانی `store.stats`/`qa.coverage` از کپی پیشین؛ داده تغییر نکرده.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، `test_phase1_stats.py`.

---

## EXO-BUG-0004 — صفحات چالش HTTP 200 (Cloudflare/Anubis) به‌عنوان محتوای معتبر پذیرفته می‌شدند
- **Severity / Priority / Status:** High / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/http.py` (`HttpClient._request`, `_blocked`, `_classify`, `_solve_anubis`, `get`), `runner.py`/`pipeline.py` (ادامه منبع)
- **Original behavior:** پاسخ 200 حاوی چالش ممکن بود به پارسر برود و صفحه/biography خالی/خطا تولید کند یا retry بی‌پایان ایجاد شود؛ 451/403/429 به‌درستی محدود نمی‌شد.
- **Expected behavior:** تشخیص چالش و پرتاب `Blocked`/`GeoBlocked`؛ ۴۵۱ فوری فقط منبع مربوط را متوقف کند؛ retry برای خطاهای موقت محدود بماند.
- **Reproduction / fixture / observed:** `test_phase1_source_failures.py` و `test_phase1_regressions.py` با HTML چالش Cloudflare/Anubis، پاسخ خالی/خراب، 403/451/timeout.
- **Root cause:** تشخیص چالش صرفاً بر اساس کد وضعیت بود و بدنه 200 بررسی نمی‌شد؛ دسته‌بندی خطا و سقف retry ناقص بود.
- **Correction / reason:** تشخیص چالش از محتوای پاسخ، دسته‌بندی خطا، توقف 451/بلوک فقط برای همان منبع و محدودسازی retry/timeout.
- **DB impact:** خطاها در `errors` ثبت می‌شوند؛ **User-data impact:** ندارد؛ **Compatibility:** خطاهای جدید `HttpError`/`Blocked`/`GeoBlocked` برای فراخوان‌ها قابل مدیریت است.
- **Regression tests:** `test_phase1_source_failures.py` (۱۰ تابع) از جمله `test_http_200_cloudflare_challenge_is_not_accepted_as_content`, `test_http_200_anubis_challenge_is_not_accepted_as_content`, `test_http_451_is_geo_blocked_immediately`, `test_http_retryable_status_is_bounded_and_blocked`; `test_phase3_regressions.py::test_451_pauses_only_affected_source_and_other_source_continues`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase1_source_failures.py catalog_scraper/tests/test_phase1_regressions.py catalog_scraper/tests/test_phase3_regressions.py -q`
- **Before/After:** تست‌های چالش/451 در خط پایه/توسعه شکست می‌خوردند؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** سایت‌ها ممکن است الگوهای چالش جدید اضافه کنند؛ تست زنده `NOT VERIFIED`. **Rollback:** بازگردانی `http.py`؛ خطاها فقط لاگ/DB ایزوله را تغییر می‌دهند.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، [گزارش فاز ۳](EXOBOX_PHASE_03_REPORT.md)، تست‌ها.

---

## EXO-BUG-0005 — مهاجرت بدون rollback/محافظت از اسکیمای جدیدتر می‌توانست داده را خراب کند
- **Severity / Priority / Status:** High / P0 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/store.py` (`Store._migrate`, `SchemaVersionError`, `transaction`, `rollback`)
- **Original behavior:** مهاجرت/خطای میانی یا باز کردن دیتابیس با نسخه جدیدتر از کد، محافظت تراکنشی/رد کامل نداشت؛ خطر تغییر ناخواسته/نیمه‌کاره دیتابیس.
- **Expected behavior:** مهاجرت افزایشی v3/v4 با حفظ داده، رد نسخه جدیدتر بدون هیچ تغییر، rollback کامل در خطا و امکان retry.
- **Reproduction / fixture / observed:** `test_phase1_migration.py` با DB v3/v4، DB جدیدتر و خطای تزریق‌شده.
- **Root cause:** نبود تراکنش/rollback کامل و بررسی نسخه جدیدتر پیش از تغییر.
- **Correction / reason:** اجرای مهاجرت در تراکنش، rollback در خطا، رد نسخه جدیدتر و تست‌های مهاجرت.
- **DB impact:** تولید دست‌نخورده (اسکیمای ۴)؛ **User-data impact:** محافظت از داده موجود؛ **Compatibility:** v3/v4 به ۵ ارتقا می‌یابد.
- **Regression tests:** `test_phase1_migration.py` (۴ تابع) و `test_phase1_regressions.py::test_store_rejects_newer_schema_version`, `test_store_upgrades_older_schema`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase1_migration.py catalog_scraper/tests/test_phase1_regressions.py -q`
- **Before/After:** تست‌های مهاجرت/rollback قبل از اصلاح شکست می‌خوردند؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** مهاجرت واقعی تولید ۴→۵ هنوز اجرا نشده و باید با بکاپ/آزمون کپی انجام شود. **Rollback:** rollback خودکار تراکنش؛ در سطح داده، بازگردانی از بکاپ بومی.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، `test_phase1_migration.py`، [DATABASE_MIGRATIONS.md](../database/DATABASE_MIGRATIONS.md).

---

## EXO-BUG-0006 — کلاس‌های عمومی امتیاز به‌اشتباه به‌عنوان امتیاز IMDb ثبت می‌شدند
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/parsers/f2m.py` (استخراج امتیاز)، `scraper/film2media/` (پارسر قدیمی)، `parsers/common.py`/`store._clean_payload`
- **Original behavior:** عناصر دارای کلاس عمومی rating (مثل امتیاز رضایت/سایت) بدون شواهد IMDb به `imdb_rating` نگاشت می‌شدند.
- **Expected behavior:** فقط مقدار دارای بافت/برچسب معتبر IMDb پذیرفته شود؛ امتیاز عمومی/سایت در فیلد خودش یا رد شود.
- **Reproduction / fixture / observed:** `test_phase1_regressions.py::test_f2m_parser_rating_requires_imdb_context` و `test_legacy_parser_ignores_generic_rating_classes`.
- **Root cause:** سلکتور کلاس عمومی بدون بررسی متن/شناسه IMDb.
- **Correction / reason:** محدودکردن استخراج به بافت معتبر IMDb و اعتبارسنجی مقدار؛ تست‌های رگرسیون.
- **DB impact:** فقط ورود آینده/اصلاح داده با اسکریپت؛ **User-data impact:** ندارد؛ **Compatibility:** داده موجود حذف نمی‌شود.
- **Regression tests:** `test_phase1_regressions.py::test_f2m_parser_rating_requires_imdb_context`, `::test_legacy_parser_ignores_generic_rating_classes`; همچنین `test_phase2_metadata_quality.py` برای مرزها.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase1_regressions.py catalog_scraper/tests/test_phase2_metadata_quality.py -q`
- **Before/After:** تست‌های رگرسیون قبل از اصلاح خطا می‌دادند؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** ۵٬۲۰۶ ناسازگاری سایت/۲۲ مورد دقت مشکوک در داده تاریخی باقی است. **Rollback:** بازگردانی پارسر؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، `test_phase1_regressions.py`، [IMDB_EXTRACTION.md](../metadata/IMDB_EXTRACTION.md).

---

## EXO-BUG-0007 — واژه‌های منو/متن صفحه باعث تشخیص اشتباه مستند/انیمیشن می‌شدند
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/metadata.py` (`is_documentary_genres`, `extract_genres_from_text`, `derive_fields`), `parsers/zard.py`, افزونه HexDL
- **Original behavior:** واژه‌های ناوبری/متن کامل صفحه می‌توانستند `is_documentary`/انیمیشن را فعال کنند؛ در HexDL پرچم از متن صفحه گرفته می‌شد.
- **Expected behavior:** تشخیص فقط از ژانر/برچسب ساخت‌یافته/شواهد معتبر؛ منو/فوتر بی‌اثر.
- **Reproduction / fixture / observed:** `test_phase1_regressions.py::test_zard_nav_keyword_does_not_mark_documentary`, `::test_plugin_documentary_uses_genres_not_page_text`, `test_metadata_animation.py::test_site_menu_words_do_not_mark_title_as_animation`.
- **Root cause:** جست‌وجوی واژه در کل متن بدون محدودسازی به ژانر/برچسب.
- **Correction / reason:** استخراج فقط از ابتدای برچسب/ژانرهای شناخته‌شده و شواهد ساخت‌یافته.
- **DB impact:** تولید دست‌نخورده؛ **User-data impact:** ندارد؛ **Compatibility:** خروجی پرچم‌ها ممکن است برای ورودی جدید دقیق‌تر باشد.
- **Regression tests:** تست‌های نام‌برده + تست‌های `test_metadata_animation.py`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase1_regressions.py catalog_scraper/tests/test_metadata_animation.py -q`
- **Before/After:** تست‌ها پیش از اصلاح شکست می‌خوردند؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** ۷٬۰۴۸ اصلاح پیشنهادی/۷۷۰ بازبینی مستند در تولید باقی است. **Rollback:** بازگردانی `metadata.py`؛ داده تغییر نکرده.
- **Evidence:** [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، [DOCUMENTARY_CLASSIFICATION.md](../metadata/DOCUMENTARY_CLASSIFICATION.md).

---

## EXO-BUG-0008 — اعتبارسنجی عددی نبود و ورودی نامعتبر می‌توانست مقدار معتبر را بازنویسی کند
- **Severity / Priority / Status:** High / P0 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/store.py` (`_clean_payload`, `upsert_title`, `_persist_rows`)
- **Original behavior:** امتیاز خارج بازه/منفی، runtime/votes غیرعددی/منفی، درصد نامعتبر ذخیره یا جایگزین مقدار معتبر می‌شد.
- **Expected behavior:** رد/حذف مقادیر نامعتبر؛ نگه‌داشتن مقدار معتبر موجود در رفرش نامعتبر؛ مرزهای معتبر (مثلاً 10) حفظ شوند.
- **Reproduction / fixture / observed:** `test_phase2_metadata_quality.py::test_invalid_numeric_fields_are_rejected_on_insert`, `::test_invalid_refresh_never_replaces_valid_rating`, `::test_valid_rating_boundaries_are_kept`.
- **Root cause:** تبدیل مستقیم ورودی بدون بازه/نوع‌سنجی در لایه ذخیره.
- **Correction / reason:** `_clean_payload` با اعتبارسنجی نوع/بازه و ادغام محافظه‌کارانه.
- **DB impact:** فقط ورودی جدید/رفرش؛ **User-data impact:** محافظت از داده موجود؛ **Compatibility:** داده قبلی حذف نمی‌شود.
- **Regression tests:** `test_phase2_metadata_quality.py` و بخش‌هایی از `test_phase2_regressions.py`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase2_metadata_quality.py -q`
- **Before/After:** تست‌های کیفیت داده قبل از اصلاح خطا می‌دادند؛ پس از اصلاح پاس (`VERIFIED` در مجموعه ۲۱۶).
- **Remaining risks:** ۶ امتیاز خارج بازه/۲۲ مورد دقت مشکوک در داده تاریخی نیازمند تعمیر کنترل‌شده است. **Rollback:** بازگردانی `_clean_payload`؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۲](EXOBOX_PHASE_02_REPORT.md)، `test_phase2_metadata_quality.py`.

---

## EXO-BUG-0009 — امتیاز TMDB به‌عنوان `imdb_rating` ذخیره می‌شد
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/tmdb.py` (`enrich_title`, `_map`), `store.py` (ادغام `meta_json`)
- **Original behavior:** امتیاز/داده TMDB می‌توانست فیلد امتیاز IMDb را بازنویسی/پر کند.
- **Expected behavior:** TMDB فقط فیلدهای خالی را پر کند و امتیازش در `meta_json.tmdb` بماند؛ `imdb_rating` هرگز از TMDB نیاید.
- **Reproduction / fixture / observed:** `test_phase2_metadata_quality.py::test_tmdb_score_is_not_mapped_to_imdb_rating` و `test_parallel.py::test_enrich_title_fills_only_empty_fields`.
- **Root cause:** نگاشت مستقیم فیلد امتیاز در `_map`/enrich.
- **Correction / reason:** جداسازی فضای نام TMDB و فقط پرکردن خالی.
- **DB impact:** `titles.meta_json`؛ **User-data impact:** ندارد؛ **Compatibility:** ساختار `meta_json` حفظ می‌شود.
- **Regression tests:** `test_phase2_metadata_quality.py::test_tmdb_score_is_not_mapped_to_imdb_rating`, `test_parallel.py::test_enrich_title_fills_only_empty_fields`, `::test_enrich_title_not_found_marks_error_and_no_trailer`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase2_metadata_quality.py catalog_scraper/tests/test_parallel.py -q`
- **Before/After:** تست نگاشت قبل از اصلاح شکست می‌خورد؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** فراخوانی زنده TMDB در این محیط تست نشد (`NOT VERIFIED`). **Rollback:** بازگردانی `tmdb.py`؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۲](EXOBOX_PHASE_02_REPORT.md)، `test_phase2_metadata_quality.py`.

---

## EXO-BUG-0010 — رفرش خالی/ناقص می‌توانست داده معتبر (از جمله `is_documentary`) را پاک کند
- **Severity / Priority / Status:** High / P0 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/store.py` (`upsert_title`, `_persist_rows`), `runner.py` (ادغام نتیجه)
- **Original behavior:** پاسخ ناقص/HTML نامعتبر/رفرش خالی می‌توانست مقدارهای موجود را خالی/صفر کند و پرچم‌ها/وضعیت تریلر را تغییر دهد.
- **Expected behavior:** خالی/نامعتبر داده معتبر را بازنویسی نکند؛ تکرار پایدار (idempotent) باشد؛ پرچم‌ها max؛ تریلر ناموجود وضعیت ok قبلی را خراب نکند.
- **Reproduction / fixture / observed:** `test_phase2_regressions.py::test_empty_refresh_does_not_overwrite_and_repeat_is_stable`, `::test_html_fragments_invalid_imdb_year_and_duplicates`, `::test_find_title_does_not_attach_source_to_other_year`, `::test_title_refresh_queues_trailer_without_marking_ok`, `::test_asset_and_trailer_refresh_do_not_reset_ok_state`.
- **Root cause:** ادغام مقادیر ورودی بدون سیاست «فقط غیرخالی/معتبر» و بدون max برای پرچم‌ها.
- **Correction / reason:** سیاست ادغام محافظه‌کارانه + تست‌های رگرسیون فاز ۲.
- **DB impact:** فقط ورودی جدید؛ **User-data impact:** محافظت از داده؛ **Compatibility:** داده قدیم حفظ می‌شود.
- **Regression tests:** تست‌های نام‌برده و `test_phase2_metadata_quality.py`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase2_regressions.py -q`
- **Before/After:** تست‌های رگرسیون قبل از اصلاح شکست می‌خوردند؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** داده تاریخی آلوده با اسکریپت‌های تعمیر جدا بررسی می‌شود. **Rollback:** بازگردانی منطق upsert/runner؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۲](EXOBOX_PHASE_02_REPORT.md)، `test_phase2_regressions.py`.

---

## EXO-BUG-0011 — تصاویر placeholder بسیار کوچک به‌عنوان پوستر/بنر معتبر ذخیره می‌شدند
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/media.py` (`validate_image`, `fetch_image`)
- **Original behavior:** تصویر بسیار کوچک (کمتر از ۸×۸) با وجود فرمت تصویری معتبر پذیرفته و جایگزین رسانه می‌شد.
- **Expected behavior:** رد placeholderهای کوچک/خراب/HTML و حفظ تصویر معتبر موجود.
- **Reproduction / fixture / observed:** `test_phase2_metadata_quality.py::test_tiny_placeholder_image_is_rejected`؛ `test_phase2_regressions.py::test_invalid_artwork_is_rejected`.
- **Root cause:** بررسی فقط باز شدن با PIL/فرمت، بدون حداقل ابعاد.
- **Correction / reason:** حداقل ابعاد ۸×۸ در `validate_image` و اعتبارسنجی سخت‌گیرانه.
- **DB impact:** فقط وضعیت asset جدید؛ **User-data impact:** ندارد؛ **Compatibility:** مسیر/فرمت خروجی تغییر نکرد.
- **Regression tests:** تست‌های نام‌برده + `test_phase2_regressions.py::test_valid_artwork_formats_and_cached_reuse`, `::test_valid_artwork_preserved_when_refresh_fails`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase2_metadata_quality.py catalog_scraper/tests/test_phase2_regressions.py -q`
- **Before/After:** تست placeholder قبل از اصلاح شکست می‌خورد؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** تصاویر کوچک اما بزرگ‌تر از ۸×۸ ممکن است هنوز نامناسب باشند؛ معیار ابعاد هدف/کیفیت در future. **Rollback:** بازگردانی `media.validate_image`؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۲](EXOBOX_PHASE_02_REPORT.md)، `test_phase2_metadata_quality.py`.

---

## EXO-BUG-0012 — سیاست فشرده‌سازی تریلر رزولوشن ۷۲۰p را کاهش می‌داد/با نیاز کاربر هم‌خوان نبود
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED` (بومی)
- **Affected modules/files/functions:** `catalog_scraper/media.py` (`compress`, `trailer_bitrate_kbps`, `fetch_trailer`)
- **Original behavior:** سیاست قبلی (crf/resolution) 720p را کوچک می‌کرد و سقف بیت‌ریت وابسته به رزولوشن نداشت؛ خروجی کم‌کیفیت‌تر از منبع ممکن بود.
- **Expected behavior:** حفظ ابعاد منبع؛ CRF 30 + سقف بیت‌ریت 480p:900/720p:1600/1080p:2800/بالاتر:4500 kbps؛ تلاش دوم CRF 32 بدون صدا؛ رد خروجی کم‌رزولوشن‌تر.
- **Reproduction / fixture / observed:** تست‌های بومی `test_phase2_native_media.py::test_native_compress_keeps_720p_and_lowers_bitrate`, `::test_native_fetch_trailer_keeps_720p_and_reduces_size`, `::test_fetch_trailer_retry_keeps_resolution`.
- **Root cause:** سیاست قدیمی فشرده‌سازی/نگاشت بیت‌ریت با نیاز «حفظ ۷۲۰p و کاهش حجم» هم‌خوان نبود.
- **Correction / reason:** بازنویسی `compress`/`trailer_bitrate_kbps` و تست‌های واقعی ffmpeg.
- **DB impact:** فیلدهای `crf`/ابعاد/حجم تریلر جدید؛ تریلرهای قدیمی دست‌نخورده. **User-data impact:** ندارد. **Compatibility:** تریلرهای ok قبلی بازنویسی نمی‌شوند.
- **Regression tests:** سه تست نام‌برده + تست‌های ۴۸۰p/۱۰۸۰p و تلاش دوم در همان فایل.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase2_native_media.py -q`
- **Before/After:** تست‌های قدیمی/رگرسیون شکست می‌خوردند؛ پس از اصلاح ۱۹ مورد بومی پاس (`VERIFIED`).
- **Remaining risks:** تریلرهای قدیمی تولید بازفشرده نشده‌اند؛ سیاست روی تریلرهای جدید/تعمیرشده اعمال می‌شود. **Rollback:** بازگردانی `media.py`؛ فایل‌های موجود دست‌نخورده‌اند.
- **Evidence:** [گزارش فاز ۲](EXOBOX_PHASE_02_REPORT.md)، [TRAILER_PROCESSING.md](../media/TRAILER_PROCESSING.md).

---

## EXO-BUG-0013 — رفرش ناقص `completeness` عنوان را کاهش می‌داد
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/runner.py` (ادغام/ذخیره نتیجه)، `store.py` (`upsert_title`)
- **Original behavior:** ورود مجدد/پاسخ ناقص می‌توانست `completeness` را کمتر از مقدار قبلی ذخیره کند.
- **Expected behavior:** `completeness` با `max` حفظ شود؛ ورود مکرر پایدار بماند.
- **Reproduction / fixture / observed:** `test_phase3_extended.py::test_idempotent_ingestion_keeps_completeness`.
- **Root cause:** محاسبه/جایگزینی مقدار جدید بدون مقایسه با مقدار موجود.
- **Correction / reason:** حفظ حداکثر در runner/store؛ تست idempotency فاز ۳.
- **DB impact:** `titles.completeness`؛ **User-data impact:** محافظت از داده؛ **Compatibility:** بدون تغییر اسکیما.
- **Regression tests:** `test_phase3_extended.py::test_idempotent_ingestion_keeps_completeness`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase3_extended.py -q`
- **Before/After:** تست قبل از اصلاح شکست می‌خورد؛ پس از اصلاح پاس در ۲۱۶ (`VERIFIED`).
- **Remaining risks:** رفرش کامل‌تر در صورت نبود داده کافی نمی‌تواند ناقص‌بودن را پایین بیاورد؛ منطق «کاهش فقط با شواهد کامل» آینده. **Rollback:** بازگردانی تغییر runner/store؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۳](EXOBOX_PHASE_03_REPORT.md)، `test_phase3_extended.py`.

---

## EXO-BUG-0014 — ممیزی تکراری کند (N+1/درجه دوم) و طبقه‌بندی آن بیش‌ازحد تهاجمی/اشتباه بود
- **Severity / Priority / Status:** Medium / P1 / `FIXED VERIFIED` (الگوریتم/تست؛ ممیزی تولید فقط‌خواندنی)
- **Affected modules/files/functions:** `scripts/audit_duplicates.py` (`audit_database`, `classify_pair`, `_tokens`, `_name_match`, `_suggest_keep`, `relative_conflict`)
- **Original behavior:** شمارش‌های N+1 و سطل‌های توکن درجه دوم زمان‌بر بودند؛ نام‌های مشابه بدون ID یکسان `conflicting_identity` می‌ساختند؛ containment ضعیف `high_confidence`/conflict می‌داد.
- **Expected behavior:** ممیزی فقط‌خواندنی سریع؛ طبقه‌بندی محافظه‌کار: ناهم‌نام/ID متفاوت conflict نباشد؛ containment ضعیف → `ambiguous`؛ `confirmed/high` فقط با شواهد قوی.
- **Reproduction / fixture / observed:** `test_phase3_regressions.py::test_duplicate_audit_is_read_only_and_classifies_pairs` و ممیزی تولید (۱۶٬۲۱۵ عنوان، ۱۷٬۷۶۸ کاندید، ۷۷ confirmed، ۱۴۸ high، ۳٬۹۵۰ ambiguous، ۸۵۷ conflicting، ۱۲٬۷۳۶ separate، ۲۹۱ گروه ID؛ ۵۸۷٫۰۸۶s).
- **Root cause:** پیاده‌سازی اولیه N+1، سطل‌بندی بدون سقف DF و قواعد شباهت بدون شرط نام/ID.
- **Correction / reason:** شمارش دسته‌ای، سقف DF≤200، شرط نام/ID یکسان برای conflic، انتقال containment ضعیف به ambiguous.
- **DB impact:** فقط خواندن (`mode=ro`)؛ **User-data impact:** هیچ ادغامی انجام نشد؛ **Compatibility:** خروجی JSON با فیلدهای طبقه‌بندی.
- **Regression tests:** `test_phase3_regressions.py::test_duplicate_audit_is_read_only_and_classifies_pairs`.
- **Command:** `python -m pytest catalog_scraper/tests/test_phase3_regressions.py -q`
- **Before/After:** تست/ممیزی اولیه خطاهای الگوریتم را نشان می‌داد؛ پس از اصلاح تست پاس و ممیزی تولید کامل شد (`VERIFIED` الگوریتم؛ ادغام `OPEN`).
- **Remaining risks:** الگوریتم heuristic است؛ ۳٬۹۵۰ ambiguous و ۲۹۱ گروه ID نیازمند بازبینی انسانی‌اند. **Rollback:** بازگردانی اسکریپت؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۳](EXOBOX_PHASE_03_REPORT.md)، `phase3_duplicate_audit.json`.

---

## EXO-BUG-0015 — جایگزینی ناموفق فایل قفل‌شده/موقت به‌اشتباه `STATE_MISSING` برمی‌گرداند
- **Severity / Priority / Status:** High / P1 / `FIXED VERIFIED`
- **Affected modules/files/functions:** `catalog_scraper/media_state.py` (`classify_media`, `download_action`), `integrity.py` (`atomic_replace`, `FileReplacementError`)
- **Original behavior:** خطای جایگزینی هنگام قفل موقت فایل (WinError 32/5) می‌توانست وضعیت `missing` و در نتیجه ریسک دانلود مجدد/حذف ارجاع شود.
- **Expected behavior:** خطای دسترسی/قفل → `temporarily_inaccessible`؛ حفظ ارجاع؛ `auto_redownload=False`؛ دانلود هم‌زمان یک مقصد یک بار.
- **Reproduction / fixture / observed:** `test_phase3_regressions.py::test_media_states_version_identity_and_download_guards`, `::test_locked_download_skips_valid_and_is_safe_on_failure`؛ `test_phase2_native_media.py::test_native_persistent_lock_blocks_replacement_until_release`.
- **Root cause:** نگاشت خطای جایگزینی به حالت نبود فایل و نبود تفکیک حالت دسترسی/قطع درایو.
- **Correction / reason:** افزودن/تثبیت حالت‌های شش‌گانه و `download_action`/`run_locked_download`؛ نگاشت خطای قفل به `temporarily_inaccessible`.
- **DB impact:** فقط خواندن/گزارش وضعیت؛ **User-data impact:** جلوگیری از حذف/دانلود مجدد؛ **Compatibility:** وضعیت‌ها/ثابت‌های جدید API.
- **Regression tests:** تست‌های نام‌برده + `test_phase3_extended.py` (حالت‌ها/لاگ).
- **Command:** `python -m pytest catalog_scraper/tests/test_phase3_regressions.py catalog_scraper/tests/test_phase2_native_media.py -q`
- **Before/After:** تست‌های حالت/قفل قبل از اصلاح شکست می‌خوردند؛ پس از اصلاح پاس (`VERIFIED`).
- **Remaining risks:** رفتار قفل در ویندوزهای/آنتی‌ویروس‌های دیگر ممکن است متفاوت باشد؛ موتور دانلود جدید باید همین قرارداد را رعایت کند. **Rollback:** بازگردانی `media_state.py`/`integrity.py`؛ داده تولید تغییر نکرده.
- **Evidence:** [گزارش فاز ۳](EXOBOX_PHASE_03_REPORT.md)، [DOWNLOAD_MANAGEMENT.md](../media/DOWNLOAD_MANAGEMENT.md).

---

## EXO-BUG-0016 — دیتابیس تولید (اسکیمای ۴) با کد فعلی (اسکیمای ۵) هم‌خوان نیست — OPEN
- **Severity / Priority / Status:** High / P0 / `OPEN` / `BLOCKED` (نیازمند بکاپ/تأیید کاربر)
- **Affected modules/files/functions:** `catalog_scraper/store.py` (`SCHEMA_VERSION`, `_migrate`)؛ دیتابیس `D:\DOWNBOX\data\catalog.sqlite3`
- **Original behavior:** تولید اسکیمای ۴ است؛ جداول `title_age_ratings`/`content_warnings` و ستون `age_rating_status` و برخی ایندکس‌ها/قابلیت‌های فاز ۲/۳ را ندارد.
- **Expected behavior:** نسخه هم‌خوان اسکیمای ۵ پس از مهاجرت کنترل‌شده و آزمون کپی.
- **Reproduction / observed:** snapshot فاز ۳: schema_version=4؛ نبود جداول/ستون/ایندکس‌ها (فقط‌خواندنی).
- **Root cause:** کد فاز ۲/۳ تکامل یافت اما مهاجرت تولید عمداً انجام نشد تا داده دست‌نخورده بماند.
- **Implemented correction:** هیچ (عمدی)؛ `docs/qa/PRIMARY_COMPUTER_RECOVERY.md` و گزارش‌ها فقط وضعیت را ثبت کرده‌اند.
- **DB/User-data impact:** فعلاً صفر؛ هر مهاجرت اشتباه می‌تواند داده را خراب کند. **Compatibility:** اجرای کد جدید روی تولید بدون مهاجرت/با کد قدیمی ناسازگاری قابلیت ایجاد می‌کند.
- **Regression tests:** `test_phase1_migration.py` و `test_phase2/3` روی DB موقت صحت مهاجرت را تأیید کرده‌اند؛ مسیر تولید تست نشده.
- **Command (پیشنهادی، فقط پس از تأیید):** ابتدا بکاپ بومی، سپس آزمون مهاجرت روی کپی؛ `python -m pytest catalog_scraper/tests/test_phase1_migration.py -q`.
- **Before/After:** پیش از اصلاح: تولید schema 4؛ پس از اصلاح (انجام‌نشده): انتظار schema 5. **وضعیت فعلی:** باز.
- **Remaining risks:** مهاجرت بدون بکاپ/توقف نویسنده، ناسازگاری manifest/UI. **Rollback:** rollback تراکنش یا بازگردانی از بکاپ بومی.
- **Evidence:** [DATABASE_MIGRATIONS.md](../database/DATABASE_MIGRATIONS.md)، `phase3_production_snapshot.json`، [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md).

---

## EXO-BUG-0017 — پایگاه‌داده pilot و manifest اسکیمای قدیمی/ناسازگار دارند — OPEN
- **Severity / Priority / Status:** Medium / P2 / `OPEN`
- **Affected modules/files/functions:** `catalog/catalog.sqlite3`، `catalog/manifest.json`، `catalog/INTEGRATION.md`؛ `store.py` (`export_manifest`)
- **Original behavior:** pilot اسکیمای ۳/scraper 1.1.0 است؛ manifest اسکیمای ۱/scraper 1.0.0 (2026-12-14) و INTEGRATION قدیمی؛ manifest با DB هم‌خوان نیست.
- **Expected behavior:** manifest و مستندات خروجی بازتولیدشده با نسخه فعلی (اسکیما ۵/scraper 1.1.3).
- **Reproduction / observed:** بازرسی مستقیم فایل‌ها در فاز ۴ (`VERIFIED`).
- **Root cause:** خروجی‌های pilot قبل از ارتقای موتور تولید شده‌اند و بازتولید نشده‌اند.
- **Implemented correction:** هیچ؛ فقط ثبت/مستند شد. **DB impact:** فقط فایل pilot (نه تولید)؛ **User-data impact:** ندارد.
- **Compatibility:** مصرف‌کننده manifest/INTEGRATION باید بداند قدیمی/ناسازگار است. **Regression tests:** `test_phase1_migration.py` مهاجرت v3 را پوشش می‌دهد؛ خود فایل pilot تغییر نکرده.
- **Command:** پس از تصمیم روی کپی: `python -m catalog_scraper report` (با `CATALOG_DIR` کپی).
- **Before/After:** فعلی ناسازگار؛ اصلاح `PLANNED`. **Remaining risks:** گمراهی مصرف‌کننده خروجی pilot. **Rollback:** فایل‌های اصلی pilot/manifest حفظ شده‌اند.
- **Evidence:** [DATABASE_STATISTICS.md](../database/DATABASE_STATISTICS.md)، `catalog/manifest.json`، `PRIMARY_COMPUTER_RECOVERY.md`.

---

## EXO-BUG-0018 — آلودگی داده تاریخی (`is_documentary`، امتیاز و صفحات غیرعنوان) اصلاح انبوه نشده — OPEN
- **Severity / Priority / Status:** High / P1 / `OPEN` / `PLANNED`
- **Affected modules/files/functions:** `scripts/repair_documentary.py`, `scripts/repair_ratings.py`, `scripts/audit_ratings.py`؛ داده تولید
- **Original behavior:** ۷٬۰۴۸ اصلاح پیشنهادی مستند، ۷۷۰ مورد بازبینی، ۳۵ صفحه غیرعنوان HexDL، ۶ امتیاز خارج بازه، ۲۲ مورد دقت مشکوک، ۵٬۲۰۶ ناسازگاری سایت، ۱٬۹۱۹ فیلد مفقود در تولید؛ ۲۲۹ گروه منبع تکراری/یتیم.
- **Expected behavior:** داده پاک‌سازی‌شده پس از بازبینی انسانی/تصمیم کاربر، با بکاپ و گزارش قبل/بعد.
- **Reproduction / observed:** `phase1_production_audit_summary.json` و dry-run ابزارها؛ ابزار تعمیر با dry-run/بکاپ/بازبینی تست شده است.
- **Root cause:** داده قدیمی از پارسرها/منتخب‌های قبل از اصلاحات فاز ۱/۲ و نبود قواعد محافظه‌کارانه؛ برخی موارد (۵٬۲۰۶ ناسازگاری) ممکن است طبیعی/اطلاعاتی باشند.
- **Implemented correction:** اسکریپت‌های تعمیر کنترل‌شده و تست‌های `test_phase1_repair_scripts.py`؛ داده تولید عمداً تغییر نکرده.
- **DB/User-data impact:** فعلاً صفر؛ اصلاح نیازمند بکاپ/بازبینی. **Compatibility:** پس از اصلاح، آمار/جست‌وجو تغییر می‌کند.
- **Regression tests:** `test_phase1_repair_scripts.py::test_documentary_repair_dry_run_apply_backup_and_repeat`, `::test_rating_repair_dry_run_apply_backup_and_repeat`؛ `test_phase1_hexdl_plugin.py`؛ `test_phase2_regressions.py`.
- **Command:** روی کپی/تست: `python -m pytest catalog_scraper/tests/test_phase1_repair_scripts.py -q`؛ اجرای واقعی فقط با تأیید کاربر و بکاپ.
- **Before/After:** ابزار در تست ایزوله پاس (`VERIFIED`)؛ داده تولید بدون تغییر (باز). **Remaining risks:** اصلاح بر اساس heuristic؛ نیاز به بازبینی ۷۷۰ مورد و ۳۵ صفحه. **Rollback:** بکاپ بومی قبل از اعمال؛ عدم اعمال = بدون ریسک.
- **Evidence:** `phase1_production_audit_summary.json`، [گزارش فاز ۱](EXOBOX_PHASE_01_REPORT.md)، [DATABASE_INTEGRITY.md](../database/DATABASE_INTEGRITY.md).

---

## EXO-BUG-0019 — ناسازگاری‌های رسانه تاریخی در تولید (فایل ناموجود/یتیم/مشترک/تریلر تکراری) — OPEN
- **Severity / Priority / Status:** Medium / P2 / `OPEN` / `PLANNED`
- **Affected modules/files/functions:** `scripts/audit_media_consistency.py`، `media_state.py`؛ داده/فایل‌های تولید
- **Original behavior:** ممیزی فاز ۲: `missing_files=1`, `orphans=78`, `shared_file_paths=10,691` (شامل ۷۵۶ بین عنوان‌ها)، `trailer_duplicate_titles=1`؛ ارجاع یکتا ۳۴٬۵۳۵ در برابر ۳۴٬۶۱۲ فایل.
- **Expected behavior:** ارجاع‌های رسانه سالم/یکتا یا مستند با تصمیم مالک داده؛ بدون حذف خودکار.
- **Reproduction / observed:** `phase2_production_media_audit.json`؛ ابزار فقط‌خواندنی.
- **Root cause:** داده/فایل‌های قدیمی، ادغام‌ها یا جابه‌جایی‌های قبلی؛ انتقال/کپی بدون پاک‌سازی.
- **Implemented correction:** ابزار ممیزی غیرمخرب و تست‌های آن؛ هیچ فایلی حذف/تعمیر نشد.
- **DB/User-data impact:** صفر در این فاز؛ حذف/تعمیر آینده نیازمند بکاپ. **Compatibility:** گزارش‌ها فقط خواندنی‌اند.
- **Regression tests:** `test_phase2_media_audit.py` (۵ تابع) و `test_phase2_native_media.py`.
- **Command:** `python scripts/audit_media_consistency.py` (فقط‌خواندنی؛ مسیر را بررسی کنید).
- **Before/After:** ابزار پاس/گزارش کامل؛ یافته‌ها باز. **Remaining risks:** حذف اشتباه فایل مشترک/یتیم. **Rollback:** فایل‌ها دست‌نخورده‌اند.
- **Evidence:** [MEDIA_VALIDATION.md](../media/MEDIA_VALIDATION.md)، `phase2_production_media_audit.json`، [گزارش فاز ۲](EXOBOX_PHASE_02_REPORT.md).

---

## EXO-BUG-0020 — پیش‌فرض‌های اعتبارنامه شبیه واقعی در سورس و `.env.example` — OPEN (امنیتی)
- **Severity / Priority / Status:** High / P0 / `OPEN` (امنیت/بهداشت اعتبارنامه)
- **Affected modules/files/functions:** `catalog_scraper/config.py` (`Settings.f2m_username`, `Settings.f2m_password`)، `catalog_scraper/.env.example`
- **Original behavior:** مقادیر پیش‌فرض شبیه نام کاربری/گذرواژه واقعی F2M در کد و الگوی محیطی وجود دارد (مقادیر در این مستندات تکرار نشد).
- **Expected behavior:** حذف مقادیر واقعی از سورس/الگو، استفاده از متغیر محیطی/placeholder، چرخش گذرواژه در صورت افشا.
- **Reproduction / observed:** بازرسی فقط‌خواندنی فایل‌ها در فاز ۴؛ مستندات با `validate_docs.py` از نظر وجود این مقادیر بررسی می‌شوند.
- **Root cause:** مقدار پیش‌فرض توسعه/تست به‌جای placeholder در کد مانده است.
- **Implemented correction:** هیچ؛ فقط ثبت امنیتی و پرهیز از تکرار مقادیر در مستندات (`VERIFIED` نبود مقدار در docs).
- **DB/User-data impact:** ریسک افشای اعتبارنامه/سوءاستفاده. **Compatibility:** تغییر پیش‌فرض نیازمند مستندسازی/تنظیم محیط.
- **Regression tests:** ندارد (اسکن امنیتی `validate_docs.py` نبود مقدار در مستندات را بررسی می‌کند).
- **Command:** `python scripts/validate_docs.py` (بخش sensitive scan).
- **Before/After:** باز؛ نیازمند اقدام کاربر. **Remaining risks:** تا چرخش گذرواژه/حذف مقدار، اعتبارنامه در معرض است.
- **Rollback:** ندارد/فقط تنظیم مقدار محیطی جدید. **Evidence:** `catalog_scraper/config.py`، `catalog_scraper/.env.example`، [CONFIGURATION.md](../development/CONFIGURATION.md).

---

## EXO-BUG-0021 — اجرای کامل `PRAGMA integrity_check` روی تولید زنده تکمیل نشد — OPEN/BLOCKED
- **Severity / Priority / Status:** Medium / P1 / `OPEN` / `BLOCKED`
- **Affected modules/files/functions:** `scripts/audit_duplicates.py`/بررسی‌های DB؛ دیتابیس تولید با WAL فعال
- **Original behavior:** اجرای `integrity_check` روی فایل زنده تولید بیش از ۲۲ دقیقه طول کشید و متوقف/ناتمام ماند؛ بکاپ فاز ۱ سالم بود و FK snapshot صفر بود.
- **Expected behavior:** نتیجه کامل `integrity_check=ok` روی کپی/بکاپ آفلاین تازه.
- **Reproduction / observed:** `phase3_production_snapshot.json`/گزارش فاز ۳ (integrity skipped/timeout).
- **Root cause:** WAL فعال/حجم ۴۰۰MB/رقابت I/O در زمان اجرا.
- **Implemented correction:** هیچ روی تولید؛ توصیه اجرای روی بکاپ/کپی آفلاین ثبت شد.
- **DB/User-data impact:** ندارد (بررسی فقط‌خواندنی ناتمام). **Compatibility:** —
- **Regression tests:** تست‌های ایزوله سالم‌بودن DB را تأیید می‌کنند؛ تولید نه.
- **Command:** روی بکاپ آفلاین: `sqlite3 <backup> "PRAGMA integrity_check; PRAGMA foreign_key_check;"`
- **Before/After:** ناتمام → نیازمند اجرای آفلاین. **Remaining risks:** وجود خطای پنهان دیسک/صفحه تا زمان بررسی آفلاین. **Rollback:** بررسی فقط‌خواندنی است.
- **Evidence:** [DATABASE_INTEGRITY.md](../database/DATABASE_INTEGRITY.md)، `phase3_production_snapshot.json`.

========== END FILE: BUG_REGISTER.md ==========

========== BEGIN FILE: qa\EXOBOX_AUTONOMOUS_TASK_QUEUE.md ==========

# صف وظایف خودکار EXOBOX

اولویت از بالا به پایین. وضعیت‌ها: `READY` (بدون وابستگی بیرونی)، `BLOCKED` (نیازمند محیط/دسترسی)،
`NEEDS USER APPROVAL` (نوشتن/تغییر داده یا بکاپ تولید)، `VERIFIED` (تمام‌شده با شاهد).
هیچ وظیفه‌ای نباید بدون رعایت قواعد ایمنی داده اجرا شود.

## P0 — ایمنی داده (NEEDS USER APPROVAL / BLOCKED)

| ID | وظیفه | وضعیت | پیش‌نیاز | معیار پذیرش |
|---|---|---|---|---|
| TASK-001 | بازبینی/تأیید کاربر برای ادامه کار روی تولید | `NEEDS USER APPROVAL` | تصمیم کاربر | تأیید کتبی/صریح در گفت‌گو ثبت شود |
| TASK-002 | بکاپ تازه بومی SQLite از تولید + `integrity_check`/`foreign_key_check` روی بکاپ | `NEEDS USER APPROVAL` | TASK-001 | sha256/اندازه/نتیجه `ok`/FK=0 ثبت و در `docs/qa/` ذخیره شود |
| TASK-003 | آزمون مهاجرت schema 4→5 روی کپی بکاپ و مقایسه شمارش/نما/FTS | `NEEDS USER APPROVAL` | TASK-002 | کپی با کد فعلی به schema 5 برسد؛ ردیف‌ها حفظ؛ گزارش ثبت شود |
| TASK-004 | اجرای مهاجرت تولید در پنجره توقف سرویس‌ها (فقط پس از موفقیت TASK-003) | `NEEDS USER APPROVAL` | TASK-003 | DB تولید schema 5 و سالم؛ بکاپ جدید؛ گزارش؛ mtime جدید ثبت |
| TASK-005 | تعمیر داده تاریخی با dry-run/بکاپ/بازبینی (مستند/امتیاز/رده/صفحات غیرعنوان) | `NEEDS USER APPROVAL` | TASK-004 | تصمیم مورد‌به‌مورد؛ قبل/بعد/بازبینی ثبت؛ داده مشکوک حذف نشود |
| TASK-006 | اجرای `integrity_check` کامل روی بکاپ/کپی آفلاین تازه تولید | `READY` (روی بکاپ؛ بدون تغییر تولید) | TASK-002 | نتیجه کامل ثبت شود (`EXO-BUG-0021`) |

## P1 — تأیید محیط و منابع

| ID | وظیفه | وضعیت | پیش‌نیاز | معیار پذیرش |
|---|---|---|---|---|
| TASK-007 | نصب `cargo`/`rustc` سازگار با Rust 1.77.2 و بیلد/تست `src-tauri` | `BLOCKED` | محیط Rust/Tauri | `cargo test`/`cargo check` و ساخت دسکتاپ با نتیجه ثبت؛ رفع ابهام `looks_kids` |
| TASK-008 | تست UI/Tauri فرمان‌های کاتالوگ/کتابخانه/جست‌وجوی جدید | `BLOCKED` | TASK-007 | تست واقعی UI و ثبت نتیجه/اسکرین‌شات در صورت نیاز |
| TASK-009 | تست زنده F2M/Zard/HexDL/TMDB روی IP ایران و ورود واقعی | `BLOCKED` | شبکه ایران/اعتبارنامه/HTML واقعی | پارسرها با داده زنده تأیید؛ خطاهای 451/ورود ثبت؛ تست زنده در `TEST_RESULTS` |
| TASK-010 | تست امنیت/پاک‌سازی اعتبارنامه‌های پیش‌فرض (EXO-BUG-0020) | `NEEDS USER APPROVAL` | تصمیم کاربر | حذف مقدار از سورس/الگو، چرخش گذرواژه، تأیید نسخه‌ها |

## P2 — کیفیت داده و تکراری‌ها (روی کپی/با تأیید)

| ID | وظیفه | وضعیت | پیش‌نیاز | معیار پذیرش |
|---|---|---|---|---|
| TASK-011 | بازبینی ۷۷ `confirmed_duplicate` و ۱۴۸ `high_confidence` | `NEEDS USER APPROVAL` | TASK-002 | لیست بازبینی و تصمیم؛ هر ادغام با dry-run/بکاپ/تست |
| TASK-012 | بررسی ۲۹۱ گروه ID خارجی یکسان و ۸۵۷ مورد conflicting | `NEEDS USER APPROVAL` | TASK-002 | طبقه‌بندی/تصمیم مستند؛ موارد نامطمئن به review_queue |
| TASK-013 | بررسی ۳٬۹۵۰ مورد ambiguous و بهبود قواعد (در صورت نیاز) | `READY` (تحلیل فقط‌خواندنی) | — | گزارش تحلیلی/تست رگرسیون؛ بدون ادغام خودکار |
| TASK-014 | بررسی ۱ فایل ناموجود/۷۸ یتیم/۷۵۶ مسیر مشترک رسانه تولید | `NEEDS USER APPROVAL` | TASK-002 | تصمیم مالک داده؛ عملیات با بکاپ؛ گزارش قبل/بعد |
| TASK-015 | به‌روزرسانی/بازتولید manifest و INTEGRATION پایگاه‌داده pilot (EXO-BUG-0017) | `READY` (روی کپی) | — | خروجی سازگار schema/scraper؛ فایل اصلی بدون تأیید تغییر نکند |

## P3 — بهبودها (PLANNED)

| ID | وظیفه | وضعیت | پیش‌نیاز | معیار پذیرش |
|---|---|---|---|---|
| TASK-016 | بهینه‌سازی جست‌وجوی فارسی (FTS/ستون نرمال‌شده) با حفظ صحت Unicode | `READY` (کد/تست؛ benchmark) | — | بنچمارک بهبود؛ تست‌های نرمال‌سازی/فیلتر پاس؛ بدون regression |
| TASK-017 | افزودن پرووننس آرای IMDb/منبع شمارش فصل‌ها | `READY` (طراحی/کد) | — | مهاجرت افزایشی + تست؛ docs/DB به‌روز |
| TASK-018 | بررسی اختیاری بازفشرده‌سازی تریلرهای قدیمی | `DEFERRED` | تصمیم کاربر + بکاپ | سیاست/تست/گزارش؛ فقط با تأیید |
| TASK-019 | موتور دانلود جدید یا توزیع چند-هاردی کاتالوگ | `DEFERRED` | تصمیم محصول | خارج از محدوده فعلی؛ طراحی جدا |

## وظیفه دائمی مستندسازی

| ID | وظیفه | وضعیت | معیار پذیرش |
|---|---|---|---|
| TASK-020 | به‌روزرسانی مستندات/باگ‌ها/تست‌ها/CHANGELOG پس از هر تغییر معنادار | `READY` (همیشه) | `python scripts/validate_docs.py` پاس؛ شواهد واقعی ثبت؛ اسناد بدون تغییر بازنویسی نشوند |

## ترتیب پیشنهادی اجرا

`TASK-001 → TASK-002 → TASK-003 → TASK-004 → TASK-005/006 → TASK-007/008 → TASK-009 → TASK-010 → TASK-011...015 → TASK-016/017`.
هر وظیفه `BLOCKED`/`NEEDS USER APPROVAL` را بدون تأیید صریح شروع نکنید.

========== END FILE: EXOBOX_AUTONOMOUS_TASK_QUEUE.md ==========

========== BEGIN FILE: qa\EXOBOX_CURRENT_STATE.md ==========

# EXOBOX — وضعیت فعلی (۲۰۲۶-۱۲-۲۰)

## نمای یک‌نگاه

| حوزه | وضعیت |
|---|---|
| کد پایتون موتور کاتالوگ | `VERIFIED` در تست‌های ایزوله: `216 passed in 24.76s` |
| کیفیت کد فرانت‌اند | `PARTIALLY VERIFIED`: `npx tsc --noEmit` exit 0؛ UI تست نشده |
| Rust/Tauri | `BLOCKED`: `cargo`/`rustc` نصب نیست |
| دیتابیس تولید | `VERIFIED` فقط‌خواندنی: schema 4، ۱۶٬۲۱۵ عنوان، دست‌نخورده |
| مهاجرت به schema 5 | `PLANNED` / نیازمند بکاپ + تأیید کاربر |
| داده تاریخی | اصلاح‌نشده: ۷٬۰۴۸/۷۷۰ مستند، ۶ خارج بازه، ۲۲ مشکوک، ۳۵ غیرعنوان، ۲۲۹ منبع تکراری |
| ممیزی تکراری | `VERIFIED` فقط‌خواندنی: ۱۷٬۷۶۸ کاندید؛ ۷۷ confirmed، ۱۴۸ high، ۳٬۹۵۰ ambiguous |
| رسانه تولید | `VERIFIED` ممیزی: ۱ ناموجود، ۷۸ یتیم، ۱۰٬۶۹۱ مشترک |
| منابع زنده | `NOT VERIFIED` (Zard 451؛ F2M/TMDB/HexDL زنده تست نشده) |
| مستندات دائمی | ساخته شد؛ نتیجه اعتبارسنجی: `DOCUMENTATION_AUDIT.md` |
| وضعیت مستندسازی نهایی | در `EXOBOX_PHASE_04_REPORT.md` |

## آنچه اکنون کار می‌کند (تأییدشده)

- ساخت/مهاجرت اسکیما ۵ در DB موقت، FTS5/نمای `v_catalog`.
- کشف/پارسرهای f2m/zard/افزونه با fixture؛ محافظ دانلود فیلم؛ دسته‌بندی خطا/451/چالش‌ها.
- هویت کانونیکال پایدار، ادغام کنترل‌شده (dry-run/rollback)، جلوگیری از ادغام سال/نوع/ID متعارض.
- رده سنی/هشدار شواهد‌محور، اعتبارسنجی عددی، جداسازی TMDB/IMDb، حفظ داده در رفرش ناقص.
- رسانه: تصویر WebP معتبر، تریلر با ffmpeg/ffprobe و حفظ ۷۲۰p/سقف بیت‌ریت، جایگزینی اتمیک/قفل.
- حالت‌های `media_state` و `run_locked_download`؛ لاگ ساخت‌یافته/redaction.
- جست‌وجوی مدیریتی با فیلترهای جدید و ایندکس‌های فاز ۳؛ ممیزی تکراری/رسانه/رده؛ بنچمارک ایزوله.
- MEMORY: گزارش‌های خطا/وضعیت `report`/`storage`/`errors`.

## آنچه تأیید نشده/باز است

- بیلد و تست Rust/Tauri و UI (`BLOCKED`/`NOT VERIFIED`).
- تست زنده منابع روی IP ایران/ورود واقعی (`NOT VERIFIED`).
- مهاجرت تولید/تعمیر داده/ادغام تکراری‌ها/پاک‌سازی رسانه (عمدی انجام نشده).
- `integrity_check` کامل تولید روی فایل زنده (روی بکاپ/کپی آفلاین انجام دهید).
- امنیت اعتبارنامه‌های پیش‌فرض در `config.py`/`.env.example` (EXO-BUG-0020).
- بهینه‌سازی جست‌وجوی فارسی و پرووننس کامل IMDb/فصل‌ها (`PLANNED`).

## قواعد به‌روزرسانی این سند

پس از هر تغییر معنادار: [BUG_REGISTER](BUG_REGISTER.md)، [CHANGELOG](../history/CHANGELOG.md)،
[TEST_RESULTS](TEST_RESULTS.md)، [AUTONOMOUS_TASK_QUEUE](EXOBOX_AUTONOMOUS_TASK_QUEUE.md)،
[NEXT_ACTIONS](../handover/NEXT_ACTIONS.md) و این سند را به‌روز کنید. برای تغییرات داده، بکاپ و
شواهد را در `docs/qa/` نگه دارید.

## مسیر شروع مجدد

[AI_HANDOVER](../handover/AI_HANDOVER.md) → [RESUME_INSTRUCTIONS](../handover/RESUME_INSTRUCTIONS.md)
→ [NEXT_ACTIONS](../handover/NEXT_ACTIONS.md).

========== END FILE: EXOBOX_CURRENT_STATE.md ==========

========== BEGIN FILE: qa\EXOBOX_PHASE_01_CHECKLIST.md ==========

# EXOBOX Phase 1 — Persistent Checklist

Updated: 2026-12-19 (local time)

## Environment / safety
- [x] Local working copy: `C:\Users\Ehsan\AppData\Local\Temp\exobox_phase1\work`
- [x] Production DB read-only audit only; not modified
- [x] Native backup verified (`docs/qa/backups/catalog_before_phase1_20261219-205403.sqlite3`, sha256 `591a0509...`)
- [x] No production repair applied

## Database identity investigation
- [x] Config/log/settings inspected: `catalog/catalog.sqlite3` is the configured catalog DB
- [x] Only two SQLite files exist in project: production DB and the Phase 1 backup
- [x] No `.env`; desktop app DB `cinematec.db` not present in laptop AppData
- [x] Historical 16,215 / 11,157 / 9,928 / 4,994 / 124 figures: not present in any project file; NOT REPRODUCED
- [x] Current catalog DB has 5 titles / 4 sources from pilot runs (`per_site` 2–3); stale manifest schema 1

## Baseline tests
- [x] Baseline preserved: 53 passed, 4 failed
- [x] Exact failures recorded in report (f2m date, jalali conversion, zard age badge, zard cast)

## Bug fixes (regression test written before fix)
- [x] 1 Statistics reconciliation (`stats()` new fields, `coverage()` distinct titles) — PASS
- [x] 2 Schema version guard (reject newer schema; v3→v4 upgrade still works) — PASS
- [x] 3 Documentary classification (genre-only; Zard + plugins + repair script) — PASS
- [x] 4 IMDb rating extraction (legacy + f2m + zard; audit script) — PASS
- [x] 5 Zard link extraction (audio boxes, seasons, episodes, 1080 excluded) — PASS
- [x] 6 HTTP 200 challenge / Anubis detection — PASS

## Verification
- [x] New regression file: 10 passed
- [x] Full suite: 63 passed, 4 pre-existing failed
- [x] Repair/audit scripts tested on local DB copy only (dry-run, apply + backup path)
- [x] Verified changes on shared project; production DB and backup hashes checked

## Open / unverified
- [ ] HexDL source absent — NOT REPRODUCED; mapped to real f2m/zard parsers
- [ ] Dexter 68-link historical count vs 66 links in fixture — NOT REPRODUCED
- [ ] Source-failure isolation: code review only, no new regression test — NOT TESTED
- [ ] 16,215-title historical catalog belongs to another component/external install — unverified

========== END FILE: EXOBOX_PHASE_01_CHECKLIST.md ==========

========== BEGIN FILE: qa\EXOBOX_PHASE_01_REPORT.md ==========

# گزارش فاز ۱ EXOBOX — بازیابی، سلامت پایگاه‌داده، اصلاح اسکرپرها و تست رگرسیون

تاریخ: ۲۰۲۶-۱۲-۲۰
محیط: کامپیوتر اصلی (`Rayaneh_Komak`)، مسیر محلی `G:\ExoBox\exobox apps 2\orgnizerbox`، Python 3.13.14
گزارش‌های مرتبط: `docs/qa/PRIMARY_COMPUTER_RECOVERY.md`، `docs/qa/BASELINE_TEST_RESULTS.md`

---

## ۱. خلاصه اجرایی

- پایگاه‌داده تولیدی واقعی روی کامپیوتر اصلی پیدا شد: `D:\DOWNBOX\data\catalog.sqlite3` با **۱۶٬۲۱۵ عنوان**. گزارش‌های قبلی روی لپ‌تاپ فقط پایگاه‌داده pilot پروژه (۵ عنوان) را دیده بودند.
- اختلاف تاریخی ۱۲۴ عنوان کاملاً توضیح داده شد: اتحاد دو منبع اصلی ۱۶٬۰۹۱ عنوان است؛ ۵۲ عنوان فقط از HexDL آمده و ۷۲ عنوان هیچ منبعی ندارند (۱۶٬۰۹۱ + ۵۲ + ۷۲ = ۱۶٬۲۱۵).
- از پایگاه‌داده تولیدی بکاپ بومی SQLite گرفته و تأیید شد (integrity `ok`، صفر نقض کلید خارجی). پایگاه‌داده تولیدی در این فاز تغییر نکرد.
- تست‌های رگرسیون جدید برای مهاجرت اسکیما، جداسازی خرابی منابع، آمار، پلاگین HexDL و اسکریپت‌های تعمیر نوشته شد.
- باگ‌های تأییدشده اصلاح شدند: `is_documentary = ... else 1` در پلاگین HexDL، استخراج امتیاز سایت به‌جای IMDb در HexDL، شمارش `titles_by_site` با منابع یتیم، نبود rollback در مهاجرت ناموفق، و fallbackهای پارسر Zard برای ساختار fixture.
- نتیجه تست‌ها: خط پایه **۱۳۳ PASS / ۳ FAIL** → پس از اصلاحات **۱۷۰ PASS / ۰ FAIL**. `tsc --noEmit` بدون خطا.

---

## ۲. اعتبارسنجی محیط و بازیابی کارهای قبلی

جزئیات کامل در `PRIMARY_COMPUTER_RECOVERY.md`. خلاصه:

- مسیر محلی `G:` است (نه SMB)، دیسک ۱۵۶GB آزاد، Git وجود ندارد.
- Python 3.13.14، Node v26.13.0، ffmpeg/ffprobe موجود؛ `cargo`/`rustc` نصب نیست.
- برنامه `cinematec-organizer.exe` در حال اجرا بود؛ اسکرپر متوقف بود.
- کارهای پایتون فازهای ۱، ۲ و ۳ در پروژه موجود و با تست‌ها تأیید شدند. تغییر Rust فاز ۲ موجود است ولی بیلد نشد.
- پلاگین HexDL فقط در `%APPDATA%\com.cinematec.organizer\scrapers\hexdl_documentary (1).py` نصب شده بود؛ اصلاحیه در `scripts/plugins/hexdl_documentary.py` ثبت و روی نسخه نصب‌شده اعمال شد. نسخه اصلی بکاپ شد.

---

## ۳. خط پایه تست‌ها (قبل از تغییرات)

`python -m pytest catalog_scraper/tests -q` → **133 passed, 3 failed in 26.56s**

سه شکست (جزئیات کامل در `BASELINE_TEST_RESULTS.md`):

1. `test_phase3_e2e.py::test_phase3_isolated_e2e_30_steps` — فیلتر `has_poster=True` برای Dexter صفر نتیجه می‌داد چون در ستاپ تست پوستر Dexter دانلود نشده بود.
2. `test_zard_parse.py::test_detail_basics` — fixture ساختگی از `.zn-info`/`.zn-cast` و خط «کارگردان: …» استفاده می‌کند؛ پارسر فقط `.zh-*` را می‌شناخت.
3. `test_zard_parse.py::test_cast_dedupe` — همان مشکل انتخابگر `.zn-cast`.

هر سه از پیش موجود بودند و ربطی به تغییرات این فاز نداشتند.

---

## ۴. هویت پایگاه‌داده و بکاپ

### کاندیدها (بررسی read-only)
- **تولیدی:** `D:\DOWNBOX\data\catalog.sqlite3` — ۴۱۶٬۷۸۰٬۲۸۸ بایت + WAL ۸۴MB، اسکیما ۴، اسکرپر ۱٫۱٫۳، ۱۶٬۲۱۵ عنوان، ۲۲٬۵۳۲ منبع، ۲۳۰٬۵۵۵ لینک، ۲۱٬۵۷۹ نسخه، ۴۳٬۷۷۳ رسانه، ۱۳٬۸۵۹ تریلر. `settings.json` (`storage_dir: D:\DOWNBOX\data`) و `report.json`/`manifest.json`/`catalog_run.log` همین مسیر را نشان می‌دهند.
- `D:\DOWNBOX\data\catalog.sqlite3.bak-20261219` — بکاپ ۴۰۲MB با اسکیمای ۴ و همان جداول کاتالوگ.
- `%APPDATA%\com.cinematec.organizer\cinematec.db` — ۷۷MB؛ جداول کتابخانه/دانلود خود برنامه (`media_items`، `f2m_items`، `actors`، `seasons`…)؛ کاتالوگ اسکرپر نیست.
- `catalog\catalog.sqlite3` — ۲٫۶MB، اسکیما ۳، ۵ عنوان؛ باقی‌مانده pilot قدیمی و پایگاه‌داده فعال برنامه نیست.

### بکاپ جدید (قبل از هرگونه تغییر احتمالی)
- مسیر: `docs/qa/backups/catalog_prod_before_phase1_20261220-100003.sqlite3`
- اندازه: ۴۱۶٬۸۱۳٬۰۵۶ بایت
- sha256: `b5f715230a5989c2fa417795bf50b8fec11d0e488affba98637743e6cf32cc1a`
- ساخت با SQLite Backup API از اتصال read-only؛ نتیجه بررسی: `integrity_check = ok`، `foreign_key_check = 0`، اسکیما ۴، titles 16215، sources 22532، links 230555، versions 21579، assets 43773، trailers 13859.
- mtime و اندازه پایگاه‌داده تولیدی و WAL پس از کار ثابت ماند (تغییر نکرد).

---

## ۵. ممیزی آمار و ریشه اختلاف ۱۲۴ عنوان

روی یک اسنپ‌شات ثابت از پایگاه‌داده تولیدی:

| شاخص | تعداد |
|---|---|
| کل عنوان‌ها | ۱۶٬۲۱۵ (۱۲٬۸۸۲ فیلم، ۳٬۳۳۳ سریال) |
| f2m (عنوان متمایز) | ۱۱٬۱۵۷ |
| zard (عنوان متمایز) | ۹٬۹۲۸ |
| اشتراک f2m و zard | ۴٬۹۹۴ |
| اتحاد f2m ∪ zard | ۱۶٬۰۹۱ |
| فقط hexdl_doc | ۵۲ |
| عنوان بدون منبع | ۷۲ |
| عنوان دارای منبع | ۱۶٬۱۴۳ |
| منابع یتیم | ۰ |
| ردیف‌های منبع تکراری (همان site+title با URL متفاوت) | ۲۲۹ گروه (۷۵ f2m + ۱۵۴ zard)؛ همان (site,url) تکراری: ۰ |
| منابع by site | f2m 11,244 / zard 10,115 / hexdl_doc 88 / tmdb 1,085 |

**توضیح ۱۲۴:** `۱۶٬۲۱۵ − ۱۶٬۰۹۱ = ۱۲۴` = ۵۲ عنوان فقط HexDL + ۷۲ عنوان بدون منبع. این عدد حاصل جمع‌زدن اشتباه دو منبع اصلی با کل جدول عنوان‌هاست، نه از دست رفتن رکورد.

**اصلاح آمار:** `Store.stats()["titles_by_site"]` قبلاً منابع یتیم (title_id بدون ردیف در titles) را هم می‌شمرد. اکنون با `JOIN titles` شمارش می‌شود. تست‌های جدید `test_phase1_stats.py` تعریف همه شاخص‌ها را پوشش می‌دهند: دیتابیس خالی، یک عنوان/یک منبع، چند منبع، عنوان بدون منبع، منبع تکراری با URL متفاوت، چند نسخه/چند لینک، منبع یتیم، و تطابق `stats()` با SQL مستقیم و `v_catalog`.

---

## ۶. اسکیما و مهاجرت

- پایگاه‌داده تولیدی اسکیمای ۴ دارد؛ کد فعلی `SCHEMA_VERSION = 5` است (افزودن ستون‌ها/جداول رده سنی و هشدارها + ایندکس‌ها). مهاجرت افزایشی است و داده‌ها را پاک نمی‌کند.
- **اصلاح:** `Store.__init__` اکنون مهاجرت را داخل تراکنش `BEGIN IMMEDIATE` اجرا می‌کند و در صورت خطا rollback کرده و اتصال را می‌بندد. قبلاً یک مهاجرت نیمه‌کاره می‌توانست ستون‌ها را اضافه‌شده باقی بگذارد.
- تست‌های جدید `test_phase1_migration.py` روی دیتابیس‌های disposable با ساختار تاریخی ۳ و ۴:
  - ارتقای ۳→۵ و ۴→۵ با حفظ عنوان/منبع/نسخه/لینک، افزودن ستون‌ها و جداول جدید، سالم بودن `v_catalog` و integrity/FK، و idempotent بودن اجرای دوم.
  - رد اسکیمای جدیدتر (۶) بدون تغییر داده یا اسکیما.
  - مهاجرت ناموفق: rollback کامل، باقی ماندن `schema_version=4` و امکان ارتقای موفق در باز شدن بعدی.
- **نکته:** پایگاه‌داده تولیدی عمداً ارتقا داده نشد؛ اولین باز شدن با کد جدید آن را به ۵ می‌برد (بکاپ آماده است).

---

## ۷. اصلاحات ZardFilm

- طبقه‌بندی مستند مبتنی بر ژانر (بدون متن منو) و جداسازی لینک دوبله/زیرنویس بر اساس جعبه‌ها از فاز ۱ موجود بود و تست‌های آن (`test_zard_nav_keyword_does_not_mark_documentary`، `test_zard_dexter_links_split_by_audio_and_season`) پاس می‌شوند.
- **اصلاح جدید:** پشتیبانی از ساختار `.zn-info`، `.zn-cast` و خطوط برچسب‌دار ساده (`کارگردان: ...`) در `parsers/zard.py`؛ دو تست قدیمی `test_detail_basics` و `test_cast_dedupe` پاس شدند.
- عدد تاریخی «۶۸ لینک Dexter» با fixture فعلی بازتولید نشد: fixture ۶۶ لینک ۴۸۰/۷۲۰ (۳۴ زیرنویس + ۳۲ دوبله) و ۹۹ لینک با احتساب ۱۰۸۰ دارد. ثبت به‌عنوان NOT REPRODUCED. بررسی زنده Zard انجام نشد (نیاز به IP ایران؛ در لاگ قبلی HTTP 451).

---

## ۸. اصلاحات Film2Media و HexDL

### Film2Media
- تست‌های موجود جداسازی امتیاز IMDb از امتیاز سایت (`test_legacy_parser_ignores_generic_rating_classes`، `test_f2m_parser_rating_requires_imdb_context`) پاس هستند؛ مقدار ۹٫۵۱ برای امتیاز سایت دیگر IMDb ذخیره نمی‌شود.

### HexDL (پلاگین نصب‌شده در AppData)
- **باگ تأییدشده ۱:** `is_documentary = ... else 1` باعث می‌شد همه صفحه‌ها (حتی صفحات «درباره ما» و «تبلیغات») مستند ثبت شوند. اصلاح: `else 0` و تشخیص از ژانر/مسیر آرشیو مستند؛ همچنین صفحه‌های غیرعنوان (بدون عنوان/سال/ژانر/لینک) با خطای روشن رد می‌شوند.
- **باگ تأییدشده ۲:** هر `aggregateRating` سایت (از جمله امتیاز رضایت ۹٫۵۱) به‌عنوان IMDb ذخیره می‌شد. اصلاح: `_extract_imdb_rating` فقط از شواهد صریح IMDb (برچسب متنی IMDb، عنصر DOM با نام imdb، یا aggregateRating متعلق به شیء با ارجاع imdb.com) استفاده می‌کند؛ مقدار خارج از بازه ۰<r≤10 رد می‌شود و هیچ گرد کردن/تقسیم حدسی انجام نمی‌شود.
- تست‌های جدید `test_phase1_hexdl_plugin.py` با fixture ساختگی و برچسب‌دار synthetic (HTML اصلی HexDL در پروژه نبود): عدم مستندسازی صفحه عادی، تشخیص مستند با ژانر/URL، رد امتیاز رضایت سایت، پذیرش IMDb صریح و ارقام فارسی، رد مقدار خارج بازه، رد صفحه غیرعنوان.
- نسخه پروژه `scripts/plugins/hexdl_documentary.py` و نسخه نصب‌شده AppData یکسان‌اند (sha256 `b2e9b4be...`). نسخه اصلی قبل از اصلاح: `docs/qa/backups/hexdl_documentary_plugin_original_20261220.py`.

---

## ۹. جداسازی خرابی منابع (Source Failure Isolation)

تست‌های جدید `test_phase1_source_failures.py` با پاسخ‌های mocked و retry محدود:

- HTTP 200 محتوای معتبر → برگشت محتوا.
- HTTP 200 خالی و HTML خراب → بدون کرش در کلاینت/پارسر.
- 403/404 غیر چالشی → `HttpError` بدون تلاش بی‌پایان (۱ درخواست).
- 403 چالشی، 429، 500، 503 → تلاش محدود به `max_retries` سپس `Blocked`.
- 451 → `GeoBlocked` فوری و توقف فقط همان منبع (تست E2E مرحله ۱۷-۱۸ هم منبع دیگر را ادامه می‌دهد).
- timeout اتصال → تلاش محدود سپس `HttpError`.
- 200 چالشی Cloudflare/Anubis → هرگز محتوای معتبر تلقی نمی‌شود (`Blocked`).

---

## ۱۰. داده‌های تاریخی: dry-run فقط (بدون تغییر تولید)

اسکریپت‌ها روی `D:\DOWNBOX\data\catalog.sqlite3` به‌صورت read-only/dry-run اجرا شدند:

- `scripts/repair_documentary.py` → **۷٬۰۴۸ اصلاح پیشنهادی** (۷٬۰۴۶ مورد ۱→۰ و ۲ مورد ۰→۱) و **۷۷۰ مورد بازبینی** (ژانر خالی). توزیع آلودگی: zard 7014 دارای ژانر + 713 بدون ژانر، f2m 2986 + 4، hexdl 60 + 28 (برای عنوان‌های مشترک ممکن است جمع منابع از تعداد عنوان بیشتر باشد).
- `scripts/audit_ratings.py` → ۱۶٬۲۱۵ عنوان بررسی شد: `out_of_range=6` (همه ۰٫۰)، `excessive_precision=22`، `site_score_mismatch=5206` (اطلاعاتی)، `missing=1919`. اجرای اسکریپت بهینه شد (LEFT JOIN به‌جای زیرکوئری همبسته) تا روی پایگاه‌داده تولیدی قابل اجرا باشد.
- `scripts/repair_ratings.py` (جدید) → dry-run: ۶ مورد خارج از بازه (۰٫۰) قابل پاک‌سازی، ۲۲ مورد اعشار بیش از یک رقم فقط برای بازبینی. `--apply` فقط مقدارهای تأییدشده خارج بازه را پاک می‌کند، اول بکاپ بومی می‌سازد و تکرار آن بی‌خطر است.
- HexDL در تولید: ۸۸ منبع، همه ۸۸ عنوان `is_documentary=1`؛ ۳۵ عنوان عنوان_en/سال ندارند (صفحات غیرعنوان) و ۲۸ مورد ژانر خالی دارند. این‌ها نیاز به بازبینی/پاک‌سازی دستی دارند و خودکار تغییر نکردند.
- `scripts/repair_ratings.py` و `repair_documentary.py` روی دیتابیس موقت در تست‌ها آزمایش شدند (`test_phase1_repair_scripts.py`): dry-run بدون تغییر، apply با بکاپ، تکرار بی‌اثر و عدم تغییر موارد بدون شواهد.
- هیچ اصلاح انبوهی روی پایگاه‌داده تولیدی اعمال نشد (طبق دستور).

---

## ۱۱. فایل‌های تغییرکرده و جدید

تغییرکرده:
- `catalog_scraper/store.py` — `titles_by_site` با JOIN به titles؛ شروع صریح تراکنش مهاجرت و rollback/close در خطا.
- `catalog_scraper/parsers/zard.py` — `.zn-cast`/`.zn-info` و fallback کارگردان/نویسنده برای خطوط برچسب‌دار.
- `catalog_scraper/tests/test_phase3_e2e.py` — ستاپ تست: ثبت پوستر تأییدشده برای Dexter.
- `scripts/audit_ratings.py` — بهینه‌سازی کوئری برای دیتابیس بزرگ.
- پلاگین نصب‌شده AppData: `scrapers\hexdl_documentary (1).py` — هم‌سان با اصلاحیه.

جدید:
- `scripts/plugins/hexdl_documentary.py` (نسخه اصلاح‌شده و قابل ردیابی)
- `scripts/repair_ratings.py`
- `catalog_scraper/tests/test_phase1_migration.py`
- `catalog_scraper/tests/test_phase1_source_failures.py`
- `catalog_scraper/tests/test_phase1_stats.py`
- `catalog_scraper/tests/test_phase1_hexdl_plugin.py`
- `catalog_scraper/tests/test_phase1_repair_scripts.py`
- `docs/qa/PRIMARY_COMPUTER_RECOVERY.md`
- `docs/qa/BASELINE_TEST_RESULTS.md`
- `docs/qa/EXOBOX_PHASE_01_REPORT.md` (این فایل؛ گزارش قدیمی به `EXOBOX_PHASE_01_REPORT_LAPTOP_ARCHIVE.md` منتقل شد)
- `docs/qa/phase1_production_audit_summary.json`
- `docs/qa/phase1_audit_commands.log`
- `docs/qa/backups/catalog_prod_before_phase1_20261220-100003.sqlite3`
- `docs/qa/backups/hexdl_documentary_plugin_original_20261220.py`

---

## ۱۲. دستورها و نتایج واقعی

| دستور | نتیجه |
|---|---|
| `python -m pytest catalog_scraper/tests -q` (خط پایه) | 133 passed, 3 failed in 26.56s |
| `python -m pytest catalog_scraper/tests -q` (نهایی) | **170 passed in 14.25s** |
| `python -m pytest catalog_scraper/tests/test_phase1_migration.py` (درون مجموعه) | 4 passed |
| `python -m pytest catalog_scraper/tests/test_phase1_source_failures.py` | 13 passed |
| `python -m pytest catalog_scraper/tests/test_phase1_stats.py` | 6 passed |
| `python -m pytest catalog_scraper/tests/test_phase1_hexdl_plugin.py` | 9 passed |
| `python -m pytest catalog_scraper/tests/test_phase1_repair_scripts.py` | 2 passed |
| `python -m pytest catalog_scraper/tests/test_phase3_e2e.py` | 1 passed (قبلاً fail) |
| `python -m pytest catalog_scraper/tests/test_zard_parse.py` | 5 passed (قبلاً 2 fail) |
| `npx tsc --noEmit` | exit 0 |
| `python -m compileall -q catalog_scraper scripts/plugins ...` | موفق |
| `python scripts/repair_documentary.py --db D:/DOWNBOX/data/catalog.sqlite3 --json` | dry-run، fixes=7048، review=770 |
| `python scripts/audit_ratings.py --db D:/DOWNBOX/data/catalog.sqlite3 --json` | 16215 بررسی؛ out_of_range=6، excessive_precision=22، site_score_mismatch=5206، missing=1919 |
| `python scripts/repair_ratings.py --db D:/DOWNBOX/data/catalog.sqlite3 --json` | dry-run، fixes=6، review=22 |
| بکاپ بومی + `PRAGMA integrity_check`/`foreign_key_check` | ok / 0 violation |
| `cargo`/`rustc` | موجود نیست؛ بیلد Rust اجرا نشد |

---

## ۱۳. موارد باز و ریسک‌ها

- آلودگی تاریخی `is_documentary` (۷٬۰۴۸ قابل‌اصلاح + ۷۷۰ نیازمند بازبینی)، ۶ امتیاز خارج بازه، ۲۲ امتیاز با اعشار مشکوک و ۳۵ صفحه غیرعنوان HexDL در پایگاه‌داده تولیدی باقی مانده‌اند؛ اعمال repair نیاز به تصمیم/اجرای جداگانه دارد (بکاپ موجود است).
- اسکیمای پایگاه‌داده تولیدی ۴ است؛ با اولین اجرای کد جدید به ۵ ارتقا می‌یابد. روی کپی/دیتابیس موقت تست شده ولی روی خود تولید اجرا نشده تا مالکیت کاربر حفظ شود.
- ۲۲۹ گروه منبع تکراری (یک عنوان با چند URL از یک سایت، عمدتاً مجموعه‌ها/صفحات تکراری f2m و zard) فقط شناسایی شد؛ ادغام خودکار انجام نشد.
- HexDL HTML واقعی برای تست در دسترس نبود؛ fixtureها synthetic هستند و اسکرپ زنده HexDL/Zard/F2M در این فاز اجرا نشد.
- لاگین/کپچای زنده F2M و نوتیف صدا در این فاز تست نشد.
- بیلد Rust و UI دسکتاپ تأیید نشد (`cargo` نیست)؛ تغییر `local_assets.rs` فاز ۲ بدون بیلد مانده است.
- عدد تاریخی ۶۸ لینک Dexter با fixture فعلی (۶۶ لینک ۴۸۰/۷۲۰، ۹۹ با ۱۰۸۰) بازتولید نشد.
- هیچ مخزنی برای Git وجود ندارد؛ تغییرات قابل commit/بازبینی در تاریخچه نیستند.

---

PHASE 1 PARTIALLY VERIFIED

========== END FILE: EXOBOX_PHASE_01_REPORT.md ==========

========== BEGIN FILE: qa\EXOBOX_PHASE_01_REPORT_LAPTOP_ARCHIVE.md ==========

# گزارش فاز ۱ EXOBOX — اصلاح و راستی‌آزمایی

تاریخ: ۲۰۲۶-۱۲-۱۹
محدوده: `catalog_scraper`، `scripts`، `scraper/film2media` در پروژه `orgnizerbox`

---

## ۱. خلاصه اجرایی

فاز ۱ روی یک کپی کاری محلی اجرا شد. پایگاه‌داده تولید تغییر نکرد و بکاپ اولیه دست‌نخورده ماند. پنج باگ تأییدشده (به‌همراه گارد نسخه اسکیما و تشخیص چالش HTTP 200) با تست رگرسیون بازتولید، اصلاح و دوباره آزمایش شدند. نتیجه تست‌ها: ۱۰ تست جدید PASS، و کل مجموعه ۶۳ PASS / ۴ FAIL که همان ۴ شکست از پیش موجود خط پایه است. دو مورد تاریخی HexDL و «۶۸ لینک Dexter» در این مخزن قابل بازتولید نبودند و به‌عنوان NOT REPRODUCED ثبت شدند.

## ۲. محیط اجرا

- میزبان: `DESKTOP-FANNLUQ`
- پایتون: `C:\Users\Ehsan\AppData\Local\Programs\Python\Python312\python.exe`
- پروژه روی اشتراک SMB: `\\192.168.1.50\G\ExoBox\exobox apps 2\orgnizerbox`
- کپی کاری و پایگاه‌داده تست: `C:\Users\Ehsan\AppData\Local\Temp\exobox_phase1\work` (دیسک فیزیکی لپ‌تاپ)
- پروژه مخزن Git ندارد؛ بنابراین مقایسه با نسخه مبنا ممکن نبود.
- ابزارها: pytest 9.2.0 و کتابخانه‌های requests / bs4 / yaml / lxml موجود بودند.

## ۳. هویت پایگاه‌داده و اختلاف ۱۶٬۲۱۵ عنوان

- تنها فایل SQLite داخل پروژه `catalog/catalog.sqlite3` است (به‌همراه یک کپی بکاپ فاز ۱). هیچ پایگاه‌داده دیگری با پسوند `.db` یا `.sqlite` در پروژه پیدا نشد.
- فایل `.env` وجود ندارد. `state/pilot.log`، `state/last_run.json`، `state/logs/catalog.log`، `catalog/report.json` و `catalog/manifest.json` همگی مسیر `catalog/catalog.sqlite3` را به‌عنوان پایگاه‌داده فعال ثبت کرده‌اند.
- پایگاه‌داده اپلیکیشن دسکتاپ (`cinematec.db`، در پوشه داده Tauri با شناسه `com.cinematec.organizer`) روی این لپ‌تاپ پیدا نشد؛ بنابراین این کپی برنامه روی این دستگاه مقداردهی نشده است.
- محتوای فعلی پایگاه‌داده: ۵ عنوان (۱ فیلم، ۴ سریال)، ۴ ردیف منبع (همه `f2m`)، ۱۶ لینک، اسکیما ۳، نسخه اسکرپر ۱٫۱٫۰، integrity `ok`، بدون نقض کلید خارجی. لاگ‌ها نشان می‌دهند این داده‌ها نتیجه اجراهای آزمایشی با `per_site` برابر ۲ یا ۳ است (`phase=pilot` / `phase=export`). پس این فایل پایگاه‌داده کاتالوگِ پیکربندی‌شده و فعال است، اما محتوای آن فقط داده خلبانی (pilot) است — نه کاتالوگ کامل.
- عدد ۱۶٬۲۱۵ و اعداد تاریخی دیگر (۱۱٬۱۵۷ / ۹٬۹۲۸ / ۴٬۹۹۴ / ۱۲۴) در هیچ فایل مخزن یافت نشدند. این اعداد با داده‌های موجود پروژه قابل بازتولید نیستند و احتمالاً به یک نسخه/کامپوننت قدیمی یا نصب دیگری مربوط‌اند. وضعیت: **NOT REPRODUCED**؛ در نتیجه هیچ اصلاح تولیدی بر پایه آن‌ها انجام نشد.
- شمارنده‌های سایت `zard` در `site_counters` (۱۲ بخش، جمع ۱۷٬۰۰۰) تعداد بخش‌های سایت هستند، نه تعداد عنوان‌های ذخیره‌شده.
- `catalog/manifest.json` کهنه است (schema 1، scraper 1.0.0) و آمار آن با پایگاه‌داده تولید فعلی هم‌خوان نیست.

## ۴. بکاپ اولیه

- مسیر: `docs/qa/backups/catalog_before_phase1_20261219-205403.sqlite3`
- اندازه: ۲٬۶۴۶٬۰۱۶ بایت
- sha256: `591a0509560185a66754f23caf6e6898dda7b4ab9a7336e2b1737212bc9c7efc`
- با SQLite Backup API روی اتصال `PRAGMA query_only=ON` ساخته شد؛ integrity `ok`؛ ۵ عنوان، ۴ منبع، ۳ version، ۱۶ link، اسکیما ۳.
- پس از کار، hash بکاپ و نبود تغییر در پایگاه‌داده تولید دوباره بررسی شد. پایگاه‌داده تولید: ۲٬۶۴۶٬۰۱۶ بایت، mtime ثابت `Dec 16 19:48`، sha256 `68d2ce48f1dd739eb080ed7347be848ad4d413b246ef54e16eb2d8380ced14e5`.

## ۵. نتایج خط پایه (قبل از تغییرات)

دستور روی کپی کاری محلی: `python -m pytest catalog_scraper/tests -q`

نتیجه: **۵۳ passed, ۴ failed** (۲۱ تا ۳۳ ثانیه). چهار شکست از پیش موجود:

1. `test_f2m_parse.py::test_movie_metadata` — `AssertionError: assert None == '1405/09/23'`؛ داده `release` از پارسر خالی است.
2. `test_utils_match.py::test_jalali_conversion` — `jalali_to_gregorian('1405/09/23')` مقدار `None` برمی‌گرداند (تبدیل تاریخ جلالی پیاده‌سازی نشده/کامل نیست).
3. `test_zard_parse.py::test_detail_basics` — `age_badge_site` برابر `'20'` است ولی تست انتظار شروع با `+18` دارد (تشخیص نشان سن از متن صفحه اشتباه است).
4. `test_zard_parse.py::test_cast_dedupe` — لیست بازیگران خالی است (`names.count("Tom Hanks") == 0` به‌جای ۱)؛ استخراج بازیگر از fixture مصنوعی کار نمی‌کند.

این چهار مورد جزو پنج باگ تأییدشده فاز ۱ نبودند و بدون تغییر باقی ماندند.

## ۶. مغایرت‌های آماری کشف‌شده

- ۵ عنوان، ۴ ردیف منبع: ۱ عنوان بدون منبع، ۰ منبع یتیم، ۰ ردیف منبع تکراری، ۰ عنوان مشترک بین دو سایت.
- یک جفت عنوان شبیه تکراری: `Falling Skies` (دارای منبع f2m) و `Falling Skies 2011` (بدون منبع؛ `title_en_norm = falling skies 2011`).
- `items_state` سایت f2m: ۱۱٬۲۴۰ کشف‌شده، ۳ پردازش‌شده.
- آمار قبلی `stats()` تعداد `sources` را گزارش می‌کرد بدون تفکیک عنوان‌های دارای/بدون منبع و مشترک؛ `coverage()` هم ردیف‌های منبع را می‌شمرد نه عنوان‌های متمایز متصل به `titles`.

## ۷. باگ ۱ — آشتی آمار (Statistics Reconciliation) — PASS

- بازتولید: تست جدید `test_stats_reconcile_distinct_titles_and_sources` روی `Store`؛ پیش از اصلاح فیلدهای `titles_with_source` / `titles_without_source` / `titles_shared` / `orphan_sources` / `titles_by_site` وجود نداشتند و `coverage` ردیف‌های منبع را می‌شمرد.
- ریشه: `Store.stats()` فقط `COUNT(*) FROM sources` داشت و `qa.coverage()` روی `sources` بدون join به `titles` می‌شمرد.
- اصلاح: افزودن پنج شاخص جدید در `catalog_scraper/store.py` و شمردن `COUNT(DISTINCT s.title_id)` با join به `titles` در `catalog_scraper/qa.py`.
- نتیجه تست پس از اصلاح: PASS. آمار Rust (`src-tauri/src/commands/catalog.rs`) بررسی شد و شمارش‌ها (`total_titles` از `titles`، `f2m_titles`/`zard_titles` متمایز، `both_titles` اشتراک) سازگار بودند؛ تغییر Rust لازم نبود و کامپایل Rust اجرا نشد.

## ۸. باگ ۲ — گارد نسخه اسکیما — PASS

- بازتولید: تست‌های `test_store_rejects_newer_schema_version` و `test_store_upgrades_older_schema`. قبلاً `Store.__init__` بی‌قید و شرط اسکیما را اجرا و نسخه را ۴ می‌کرد و نسخه جدیدتر را نمی‌پذیرفت/رد نمی‌کرد.
- ریشه: نبود بررسی `meta.schema_version` پیش از `executescript(SCHEMA)` و `_migrate()`.
- اصلاح: کلاس `SchemaVersionError` و بررسی نسخه موجود در `Store.__init__`؛ در صورت بزرگ‌تر بودن از ۴ خطا با پیام روشن می‌دهد. مسیر ارتقای ۳ به ۴ همچنان کار می‌کند (تست مهاجرت جداگانه روی کپی بکاپ: قبل ۳ / بعد ۴؛ داده‌ها حفظ شد؛ ستون‌های `items_state.lease_until`، `assets.error_kind`، `trailers.error_kind` اضافه شد؛ اجرای دوم idempotent).
- نتیجه: هر دو تست PASS.

## ۹. باگ ۳ — طبقه‌بندی مستند — PASS

- بازتولید: `zard.parse_detail` روی `zard-movie.html` (Clayface) و `zard-series.html` (Dexter) مقدار `is_documentary=1` می‌داد، چون در متن ۶۰۰۰ کاراکتر اول صفحه منوی ژانر سایت عبارت «مستند ۳۵۶» دارد.
- ریشه: `int("مستند" in text[:6000])` در `parsers/zard.py` و جست‌وجوی کلیدواژه در کل متن صفحه در `plugins.py`.
- اصلاح: تابع `is_documentary_genres()` در `metadata.py` که فقط از لیست ژانر نرمال‌شده استفاده می‌کند؛ Zard نتیجه را از `genres` می‌گیرد؛ افزونه‌های declarative نیز فقط از ژانرهای استخراج‌شده استفاده می‌کنند؛ `f2m.py` از قبل `"مستند" in genres_fa` داشت.
- اسکریپت `scripts/repair_documentary.py`: به‌صورت پیش‌فرض dry-run است؛ `--apply` فقط ردیف‌هایی را اصلاح می‌کند که شواهد ژانر دارند، پیش از نوشتن بکاپ بومی SQLite می‌سازد و ردیف‌های بدون ژانر را فقط برای بازبینی گزارش می‌کند. روی کپی محلی بکاپ تست شد: dry-run صفر تغییر روی داده تولیدی فعلی؛ روی کپی دست‌کاری‌شده یک اصلاح `1 -> 0` اعمال شد و بکاپ ساخته شد.
- نتیجه تست‌ها: `test_zard_nav_keyword_does_not_mark_documentary` و `test_plugin_documentary_uses_genres_not_page_text` PASS.

## ۱۰. باگ ۴ — استخراج امتیاز IMDb — PASS

- بازتولید:
  - پارسر قدیمی `scraper/film2media/parser.py`: صفحه با فقط `<div class="rating">9.51</div>` مقدار `9.5` می‌داد (انتخابگر عمومی `.rating/.vote/.star` و الگوی برش `(\d\.\d)`). صفحه با `.imdb 7.1` مقدار ۷٫۱ می‌داد.
  - `catalog_scraper/parsers/f2m.py`: هر الگوی `x / 10` در متن معرفی را IMDb می‌گرفت.
  - Zard: اعتبارسنجی فقط `>10` بود و اعشار/صفر را کامل بررسی نمی‌کرد.
- اصلاح: حذف انتخابگرهای عمومی `.rating/.vote/.star` از پارسر قدیمی، پذیرش فقط انتخابگرهای IMDb/`itemprop`، پشتیبانی اعشار و اعتبارسنجی `0 < value <= 10`؛ در `f2m.py` استخراج از آیکون `#icon-imdb` یا برچسب صریح `IMDb`؛ در `zard.py` الگوی اعشاری و اعتبارسنجی بازه.
- اسکریپت `scripts/audit_ratings.py`: فقط‌خواندنی؛ امتیازهای خارج از بازه، اعشار بیش از یک رقم، اختلاف با `user_rating_pct/10` (اطلاعاتی) و عنوان‌های دارای منبع بدون امتیاز را گزارش می‌کند. روی کپی محلی بکاپ: ۵ عنوان بررسی شد؛ فقط `Verity` بدون امتیاز IMDb بود؛ مورد دیگری نبود.
- نتیجه تست‌ها: `test_legacy_parser_ignores_generic_rating_classes` و `test_f2m_parser_rating_requires_imdb_context` PASS.

## ۱۱. باگ ۵ — استخراج لینک Zard و موضوع Dexter 68 لینک — PASS (با ثبت عدم تطابق تاریخی)

- بازتولید: `zard.parse_detail` روی `zard-series.html` (Dexter) یک نسخه `hardsub` با ۶۶ لینک برمی‌گرداند و همه برچسب اشتباه داشتند؛ جعبه‌های `.zdl-box.zdl-v-sub` و `.zdl-box.zdl-v-dub` و بلوک‌های `.zdl-season` نادیده گرفته می‌شدند.
- ساختار واقعی fixture: ۲ جعبه، هر جعبه ۲ فصل = ۴ بلوک `.zdl-season`؛ ۹۹ لینک `a[data-zdl-q]` شامل ۳۳ لینک ۱۰۸۰p (فقط برای پرچم `has_1080`) و ۶۶ لینک ۴۸۰/۷۲۰p:
  - زیرنویس فارسی چسبیده: ۳۴ لینک (فصل ۱: ۱۰ قسمت، فصل ۲: ۷ قسمت؛ ۴۸۰/۷۲۰)
  - دوبله فارسی: ۳۲ لینک (فصل ۱: ۱۰ قسمت، فصل ۲: ۶ قسمت؛ ۴۸۰/۷۲۰)
- ریشه: حلقه ۲۰۲۶ همه `a[href]` داخل هر episode را بدون توجه به جعبه صدا و بدون محدودیت به `data-zdl-q` جمع می‌کرد؛ سپس `_group_versions` صدا را فقط از نام فایل حدس می‌زد. حلقه قدیمی هم لنگرهای داخل جعبه ۲۰۲۶ را دوباره می‌خواند.
- اصلاح: در `parsers/zard.py` هر بلوک `.zdl-season` صدا را از جعبه والد (`zdl-v-dub` → `dubbed_dual`، `zdl-v-sub` → `hardsub`) می‌گیرد؛ فقط `a[data-zdl-q][href]` داخل `.zdl-ep` خوانده می‌شود؛ حلقه قدیمی لنگرهای داخل `.zdl` را رد می‌کند؛ `audio` صریح در هر لینک ذخیره و در `_group_versions` ترجیح داده می‌شود.
- نتیجه تست: `test_zard_dexter_links_split_by_audio_and_season` PASS (۳۴ + ۳۲ = ۶۶ لینک، فصل/قسمت/کیفیت/هاست‌های دانلود معتبر، بدون m3u8).
- HexDL: هیچ منبع یا کد HexDL در پروژه وجود ندارد؛ منابع واقعی `f2m` (Film2Media) و `zard` (ZardFilm) هستند. یافته‌های HexDL **NOT REPRODUCED** و اصلاحات به معادل‌های واقعی نگاشت شد.
- عدد تاریخی «۶۸ لینک Dexter» با fixture فعلی قابل بازتولید نیست: در حالت ۴۸۰/۷۲۰ عدد ۶۶ است و با احتساب ۱۰۸۰ برابر ۹۹؛ عدد ۶۸ در هیچ فایل مخزن یافت نشد. وضعیت: **NOT REPRODUCED** (احتمالاً صفحه/نسخه منبع تغییر کرده است).

## ۱۲. باگ ۶ — تشخیص صفحه چالش با HTTP 200 — PASS

- بازتولید: تست‌های `test_http_200_cloudflare_challenge_raises_blocked` و `test_http_200_anubis_challenge_raises_blocked`. قبلاً پاسخ ۲۰۰ حاوی صفحه چالش/Anubis محتوای معتبر تلقی می‌شد.
- اصلاح: در `catalog_scraper/http.py` نشانگر Anubis در هر دو نقل‌قول تشخیص داده می‌شود؛ وضعیت ۲۰۰ همراه با نشانگرهای WAF/Cloudflare یا Anubis مانند ۴۰۳/۵۰۳ با تلاش محدود مجدداً امتحان می‌شود و پس از پایان تلاش‌ها `Blocked` بالا می‌آید؛ `_classify` هم برای ۲۰۰ چالشی `Blocked` می‌دهد.
- نتیجه: هر دو تست PASS.

## ۱۳. جداسازی خرابی منابع (Source Failure Isolation)

- کد `Runner.fetch` و `HttpClient` بازبینی شد: خطای هر آیتم در حلقه همان آیتم گرفته می‌شود؛ `GeoBlocked` فقط همان سایت را متوقف و آیتم را دوباره صف می‌کند؛ کدهای ۴۰۴/۴۲۹/۴۵۱/۵xx در `HttpClient` با retry محدود مدیریت می‌شوند.
- تست رگرسیون جداگانه‌ای برای این مورد اضافه نشد و تست‌های موجود فقط پوشش غیرمستقیم دارند. وضعیت صادقانه: **NOT TESTED** (فقط بازبینی کد و اجرای موفق مجموعه موجود). این مورد از باگ‌های تأییدشده پنج‌گانه نبود.

## ۱۴. اجرای تست‌ها (دستورها و نتایج)

روی کپی کاری محلی `C:\Users\Ehsan\AppData\Local\Temp\exobox_phase1\work`:

- پیش از اصلاح: `python -m pytest catalog_scraper/tests -q` → **53 passed, 4 failed**
- تست‌های رگرسیون جدید: `python -m pytest catalog_scraper/tests/test_phase1_regressions.py -q` → **10 passed**
- پس از اصلاح: `python -m pytest catalog_scraper/tests -q` → **63 passed, 4 failed** (همان ۴ شکست از پیش موجود؛ بدون شکست جدید)
- تست اسکریپت‌ها روی کپی محلی بکاپ (نه پایگاه‌داده تولید):
  - `python scripts/repair_documentary.py --db <copy> --json` → dry-run، صفر اصلاح روی داده فعلی
  - `python scripts/repair_documentary.py --db <copy> --apply --backup-dir <dir>` → روی کپی دست‌کاری‌شده یک اصلاح و ساخت بکاپ بومی موفق
  - `python scripts/audit_ratings.py --db <copy>` → ۵ عنوان، فقط ۱ مورد missing (`Verity`)

## ۱۵. فایل‌های تغییرکرده و انتقال به پروژه مشترک

- `catalog_scraper/store.py` (گارد نسخه اسکیما و فیلدهای آمار)
- `catalog_scraper/qa.py` (شمارش متمایز عنوان‌ها)
- `catalog_scraper/metadata.py` (`is_documentary_genres`)
- `catalog_scraper/parsers/zard.py` (امتیاز، مستند، لینک‌ها و صدا)
- `catalog_scraper/parsers/f2m.py` (استخراج امتیاز IMDb)
- `catalog_scraper/plugins.py` (مستند از ژانر)
- `catalog_scraper/http.py` (چالش ۲۰۰/Anubis)
- `scraper/film2media/parser.py` (امتیاز IMDb)
- فایل جدید `catalog_scraper/tests/test_phase1_regressions.py`
- فایل‌های جدید `scripts/repair_documentary.py` و `scripts/audit_ratings.py`
- فایل‌های مستند `docs/qa/EXOBOX_PHASE_01_CHECKLIST.md` و همین گزارش

همه تغییرات ابتدا روی کپی محلی آزمایش و سپس روی پروژه SMB نوشته و با کپی محلی همگام شد؛ پایگاه‌داده تولید و بکاپ اولیه تغییر نکردند. هیچ مسیر ماشین در کد هاردکد نشد و هیچ اعتبارنامه‌ای در گزارش نیامد.

## ۱۶. جدول وضعیت

| مورد | وضعیت |
|---|---|
| اعتبارسنجی محیط و کپی محلی | PASS |
| بکاپ بومی و صحت آن | PASS |
| حفظ خط پایه ۵۳ PASS / ۴ FAIL | PASS |
| هویت پایگاه‌داده فعال (پایگاه کاتالوگ با داده pilot) | PASS |
| بازتولید عدد تاریخی ۱۶٬۲۱۵ عنوان | NOT REPRODUCED |
| باگ ۱: آشتی آمار | PASS |
| باگ ۲: گارد نسخه اسکیما | PASS |
| باگ ۳: طبقه‌بندی مستند | PASS |
| باگ ۴: استخراج امتیاز IMDb | PASS |
| باگ ۵: لینک‌های Zard | PASS |
| موضوع HexDL | NOT REPRODUCED |
| موضوع Dexter 68 لینک | NOT REPRODUCED (fixture: ۶۶ لینک ۴۸۰/۷۲۰، ۹۹ با ۱۰۸۰) |
| باگ ۶: صفحه چالش HTTP 200 | PASS |
| جداسازی خرابی منابع (تست جدید) | NOT TESTED (فقط بازبینی کد) |
| چهار شکست از پیش موجود | FAIL (خارج از محدوده، بدون تغییر) |
| تغییر پایگاه‌داده تولید | NOT TESTED/BLOCKED طبق دستور (عمداً انجام نشد؛ فقط dry-run) |
| نوشتن گزارش فارسی | PASS |

## ۱۷. تصمیم نهایی

پنج باگ تأییدشده و باگ چالش HTTP 200 با تست رگرسیون اصلاح و راستی‌آزمایی شدند. خط پایه تست حفظ شد و هیچ رگرسیون جدیدی وجود ندارد. موارد HexDL، عدد ۶۸ لینک، عدد ۱۶٬۲۱۵ و جداسازی خرابی منابع به‌عنوان بازتولیدنشده/آزمایش‌نشده ثبت شده‌اند و پایگاه‌داده تولید عمداً تغییر نکرده است.

PHASE 1 VERIFIED — READY FOR PHASE 2

========== END FILE: EXOBOX_PHASE_01_REPORT_LAPTOP_ARCHIVE.md ==========

========== BEGIN FILE: qa\EXOBOX_PHASE_02_REPORT.md ==========

# گزارش فاز ۲ — EXOBOX: ایمنی محتوا، کیفیت متادیتا، یکپارچگی آثار و رسانه

تاریخ اجرا: ۲۰۲۶-۱۲-۲۰
سیستم: رایانه اصلی ویندوزی (`Rayaneh_Komak`)، مسیر پروژه: `G:\ExoBox\exobox apps 2\orgnizerbox`
وضعیت مخزن: پروژه مخزن Git ندارد (`fatal: not a git repository`)؛ بنابراین «بازبینی منبع/کامیت» با هش Git ممکن نیست.
گزارش قبلی فاز ۲ (نسخه لپ‌تاپ، ۲۰۲۶-۱۲-۱۹) به `docs/qa/EXOBOX_PHASE_02_REPORT_LAPTOP_ARCHIVE.md` بایگانی شد.
این گزارش فقط نتیجه اجرای واقعی تست‌ها، بررسی کد و ممیزی فقط‌خواندنی تولید است. هیچ داده یا فایلی در دیتابیس
تولیدی تغییر داده یا حذف نشد.

---

## ۱. خلاصه وضعیت

| حوزه | وضعیت | توضیح کوتاه |
|---|---|---|
| بازبینی و تست‌های رگرسیون فاز ۱ | VERIFIED | ۴۴ تست فاز ۱ دوباره اجرا و پاس شد؛ کل مجموعه تست‌ها: ۲۰۵ پاس. |
| ۲.۱ رده‌بندی سنی (پایتون) | VERIFIED | استخراج/نرمال‌سازی/ذخیره شواهد، خالی/ناشناخته/Unrated، دستی و تعارض تست شد. |
| ۲.۱ فیلتر خانواده در Rust | PARTIALLY VERIFIED | `local_assets.rs` بررسی کد شد؛ `cargo`/`rustc` روی این سیستم نصب نیست و کامپایل/تست نشد. |
| ۲.۲ هشدارهای محتوایی مستقل | VERIFIED | وضعیت present/absent/unknown، شدت‌ها، تعارض، دستی و رفرش ناقص تست شد. |
| ۲.۳ کیفیت متادیتا | VERIFIED (اصلاح شد) | اعتبارسنجی عددی، حذف انتساب امتیاز TMDB به IMDb، حفظ `is_documentary` در رفرش ناقص. |
| ۲.۴ سلامت پوستر/بنر | VERIFIED | اعتبارسنجی واقعی JPEG/PNG/WebP، رد HTML/خالی/truncated/خراب/placeholder، کش و جایگزینی اتمیک. |
| ۲.۵ تشخیص تریلر | VERIFIED (تست‌های موجود) | تشخیص مبتنی بر بافت صفحه؛ تریلر نامشخص نامطبقه‌بندی می‌ماند؛ وضعیت‌ها مستقل‌اند. |
| ۲.۶ اعتبارسنجی واقعی ویدیو | VERIFIED (بومی) | `ffmpeg`/`ffprobe` 9.0.2 نصب است؛ ۱۶ تست بومی با ویدیوی واقعی MP4 پاس شد. |
| ۲.۷ قفل فایل ویندوز / WinError 32 | VERIFIED (بومی) | قفل پایدار با هندل باز، سقف تلاش، آزادسازی و موفقیت مجدد، پاک‌سازی فایل قفل‌شده. |
| ۲.۸ ممیزی سازگاری رسانه | VERIFIED (فقط‌خواندنی) | اسکریپت ممیزی + ۵ تست؛ اجرا روی تولید بدون تغییر داده؛ ۴ مشکل تاریخی گزارش شد. |
| ۲.۹ تست یکپارچه E2E | VERIFIED | مجموعه‌داده کامل با تریلر واقعی و ۱۴ سناریوی خواسته‌شده؛ اجرای مکرر پایدار. |
| داده تاریخی تولید | نیازمند بازبینی/تصمیم کاربر | آلودگی‌های تاریخی عمداً تغییر داده نشد؛ دیتابیس تولید همچنان اسکیمای ۴ است. |

---

## ۲. بازبینی و حفظ اصلاحات فاز ۱

- گزارش و بکاپ فاز ۱ موجود و معتبر است:
  `docs/qa/backups/catalog_prod_before_phase1_20261220-100003.sqlite3`.
- دیتابیس تولید `D:\DOWNBOX\data\catalog.sqlite3` در این فاز فقط با `mode=ro` خوانده شد.
  زمان تغییر فایل اصلی قبل و بعد از ممیزی یکسان است: `2026-12-19 18:44:42` و WAL: `18:45:11`.
- تست‌های رگرسیون فاز ۱ دوباره اجرا شد:
  `test_phase1_regressions.py`, `test_phase1_migration.py`, `test_phase1_stats.py`,
  `test_phase1_source_failures.py`, `test_phase1_hexdl_plugin.py`, `test_phase1_repair_scripts.py`
  → **44 passed in 4.44s**.
- تست کامل پروژه:
  `python -m pytest catalog_scraper/tests -q` → **205 passed in 87.28s**.
- `npx tsc --noEmit` → خروج ۰. `python -m compileall -q catalog_scraper scripts/audit_media_consistency.py` → خروج ۰.
- اصلاحات فاز ۱ (پلاگین HexDL، پارسر Zard، `stats.titles_by_site`، تراکنش migration، اسکریپت‌های
  `audit_ratings.py`/`repair_ratings.py`/`repair_documentary.py`) دست‌نخورده باقی ماندند؛ فقط تست
  `test_phase1_repair_scripts.py` برای شبیه‌سازی داده آلوده تاریخی از `UPDATE` مستقیم استفاده می‌کند
  چون ذخیره‌سازی جدید مقدار نامعتبر را رد می‌کند.

---

## ۳. رده‌بندی سنی

- پوشش کلاس‌ها: G، PG، PG-13، R، NC-17، TV-Y، TV-Y7، TV-G، TV-PG، TV-14، TV-MA، U، 12، 12A،
  15، 16+، 18+، Not Rated، Unrated، «همه سنین» فارسی، برچسب‌های عددی/فارسی «بالای ۱۸ سال» و «12+».
- مقدار خام (`raw_value`)، سیستم (`MPAA`/`TV`/`BBFC`/`numeric`)، کشور، حداقل سن، وضعیت
  (`rated`/`unrated`/`missing`/`unknown`) و منبع در `title_age_ratings` جدا نگهداری می‌شوند و
  نرمال‌سازی در ستون‌های `titles.age_rating_*` قرار می‌گیرد.
- شواهد هر منبع ردیف جدا دارد؛ رده دستی (`set_manual_age_rating`) هرگز با رفرش خودکار بازنویسی
  نمی‌شود؛ تعارض با `age_rating_conflict=1` حفظ می‌شود.
- «Not Rated»/«Unrated» با وضعیت `unrated` ذخیره می‌شوند و به‌عنوان رده آزاد/کودک در نظر گرفته
  نمی‌شوند. مقدار خالی صریحاً `missing`/`unknown` است و هیچ رده‌ای ساخته نمی‌شود.
- تست‌های `test_phase2_regressions.py` و `test_phase2_integration_dataset.py` این موارد را تأیید کردند.
- **محدودیت:** فیلتر `looks_kids` در `src-tauri/src/commands/local_assets.rs` (رده‌های ناشناخته/Unrated
  غیرخانوادگی، ژانر خانوادگی به‌تنهایی کافی نیست) فقط بازبینی کد شد؛ چون `cargo`/`rustc` نصب نیست
  کامپایل و تست بومی Rust انجام نشد.

---

## ۴. هشدارهای محتوایی مستقل

- دسته‌ها شامل محتوای جنسی، برهنگی، خشونت، خون‌ریزی، فحش، مواد، الکل، سیگار، صحنه‌های ترسناک،
  مضامین آزاردهنده و دسته‌های دیگر موجود در `age_rating.py`.
- وضعیت `present`/`absent`/`unknown` و شدت `none`/`mild`/`moderate`/`severe`/`unknown` در جدول
  `content_warnings` برای هر منبع ردیف جدا دارند و کاملاً مستقل از رده سنی و ژانر ارزیابی می‌شوند.
- تعارض (`conflict=1`) حفظ می‌شود؛ `unknown` داده معتبر را پاک نمی‌کند؛ رکورد دستی اولویت دارد؛
  از ژانر شدت استنتاج نمی‌شود.
- تست‌های موجود و تست یکپارچه جدید: تأیید غیبت صریح (`absent/none` برای صحنه‌های ترسناک)،
  ناشناخته بودن دسته‌های ثبت‌نشده، تعارض مواد مخدر بین دو منبع و حفظ رکورد دستی.

---

## ۵. کیفیت متادیتا

مستند کامل تمام فیلدها (منبع استخراج، اعتبارسنجی، نرمال‌سازی، محل DB، به‌روزرسانی، تعارض، مقدار خالی)
در `docs/qa/METADATA_FIELD_MATRIX.md` نوشته شد. اصلاحات این فاز:

1. **اعتبارسنجی عددی در `Store._clean_payload`** (`catalog_scraper/store.py`):
   - `imdb_rating` فقط عدد متناهی در بازه `0 < r <= 10` پذیرفته می‌شود؛ `0`، منفی، `95.1`، `NaN`،
     `inf`، متن و مقدار خالی حذف می‌شوند و داده معتبر قبلی را بازنویسی نمی‌کنند.
   - `votes` عدد صحیح ۰ تا ۱۰^۱۲؛ `runtime_min` عدد صحیح ۱ تا ۱۰۰۰۰؛ `user_rating_pct` عدد ۰ تا ۱۰۰.
   - تست‌های جدید `test_phase2_metadata_quality.py`: ۱۳ پاس (شامل مرزهای معتبر ۰.۱ و ۱۰).
2. **حذف انتساب اشتباه امتیاز TMDB به IMDb** (`catalog_scraper/tmdb.py`):
   - قبلاً `vote_average` تی‌ام‌دی‌بی در ستون `imdb_rating` ذخیره می‌شد. اکنون در
     `meta_json.tmdb.rating` و `vote_count` در `meta_json.tmdb.votes` ذخیره می‌شود و `imdb_rating`
     دست‌نخورده می‌ماند. تست `test_parallel.py` و تست جدید `_map` این رفتار را تأیید می‌کنند.
3. **حفظ پرچم مستند در رفرش ناقص** (`catalog_scraper/runner.py`):
   - تست یکپارچه نشان داد رفرش منبع دوم بدون فیلد `is_documentary` مقدار ۱ را به ۰ برمی‌گرداند.
     `is_documentary` به پرچم‌های ادغامی با `max` اضافه شد و اکنون رفرش ناقص آن را پاک نمی‌کند.
4. **رد تصاویر کوچک/placeholder** (`catalog_scraper/media.py`): ابعاد کمتر از ۸×۸ به‌عنوان placeholder رد می‌شود.
5. موارد موجود نیز با تست تأیید شدند: عدم جایگزینی مقدار معتبر با خالی، یکسان‌سازی ی/ک فارسی-عربی،
   حذف تکراری ژانر/کارگردان/بازیگر، اعتبار IMDb ID و سال، تمیزکاری HTML، و ادغام افراد.

**محدودیت‌های باقی‌مانده:** ستون جدا برای «آرای IMDb» وجود ندارد (`votes` عمومی است)؛ عنوان فارسی
غیرخالی از منبع دوم می‌تواند جایگزین شود؛ منبع دقیق تعداد فصل/قسمت در ستون‌های خلاصه ثبت نمی‌شود.

---

## ۶. اولویت منابع و ادغام

قواعد در `METADATA_FIELD_MATRIX.md` مستند شد: هیچ منبعی اولویت جهانی ندارد.
شناسه‌ها فقط از فیلد رسمی خود منبع؛ تعارض IMDb ID برای همان عنوان/سال → اثر جدا و بدون ترکیب متادیتا
(تست شد: `tt1234567` و `tt9999999` جدا ماندند). امتیاز IMDb فقط از شواهد IMDb؛ امتیاز TMDB جدا.
رده سنی و هشدارها شاهد به‌شاهد با منبع؛ دستی بر خودکار مقدم؛ `unknown` نابودکننده نیست.
فیلدهای خالی جای مقدار موجود را نمی‌گیرند؛ لیست‌ها اجتماع بدون تکرار؛ پرچم‌ها با `max`؛ TMDB فقط
خالی‌ها را پر می‌کند. تست یکپارچه رفرش ناقص و تکرار کامل ورود را تأیید کرد.

---

## ۷. پوستر، بنر و سایر آثار هنری

- اعتبارسنجی واقعی با PIL: بازگشایی، `verify()` و `load()`، فرمت JPEG/PNG/WebP، ابعاد معتبر و
  رد HTML، صفر بایت، PNG/GIF ناقص، داده خراب و placeholder کمتر از ۸×۸.
- کش: تصویر سالم موجود بدون دانلود مجدد برگردانده می‌شود؛ در صورت خطای دانلود جایگزین، فایل سالم
  قبلی حفظ می‌شود. تصویر نامعتبر جدید هرگز فایل سالم را جایگزین نمی‌کند.
- فایل موقت یکتا در temp سیستم و کنار مقصد، نوشتن WebP، اعتبارسنجی خروجی و جایگزینی اتمیک؛
  قفل مقصد برای درخواست‌های هم‌زمان؛ گزارش خطای ذخیره‌سازی موقت.
- تست یکپارچه: پوستر معتبر ذخیره و دوباره استفاده شد؛ HTML به‌عنوان پوستر رد شد و فایل ساخته نشد؛
  سپس پوستر معتبر جایگزین شد. ممیزی تولید مسیرهای مشترک/تکراری تاریخی را گزارش کرد (بخش ۱۰).

---

## ۸. تشخیص تریلر و اعتبارسنجی واقعی ویدیو

- تشخیص تریلر بر اساس بافت صفحه/متادیتا است؛ URL یا پسوند MP4 به‌تنهایی کافی نیست؛ محتوای مشکوک
  (فیلم کامل/قسمت/تبلیغ) رد می‌شود؛ scrape فقط `pending` یا `external_only` می‌سازد، نه `ok`.
  وضعیت متادیتا، تصویر، کشف تریلر، دانلود، اعتبارسنجی و موجودیت فیلم مستقل‌اند؛ شکست تریلر متادیتا
  را باطل نمی‌کند.
- `ffmpeg`/`ffprobe` 9.0.2 روی رایانه اصلی موجود است. ۱۶ تست بومی
  (`test_phase2_native_media.py`) با فایل‌های واقعی تولیدشده اجرا و پاس شد:
  - MP4 واقعی H.264/AAC: `valid` با ابعاد 160×90 و مدت ~۲ ثانیه.
  - صوت AAC با پسوند `.mp4` → `invalid` (جریان ویدیویی معتبر ندارد).
  - MP4 ناقص (truncated) → `invalid`، فایل خراب → `invalid`، HTML → `invalid`، فایل صفر بایت → `invalid`.
  - تریلر معتبر دانلود، فشرده و با ffprobe دوباره تأیید شد؛ بار دوم بدون دانلود مجدد برگردانده شد.
  - HTML/صوت/ناقص/خراب در `fetch_trailer` رد شدند و فایل خروجی/موقت باقی نماند.
  - ویدیوی بلندتر از سقف مدت (`trailer_max_duration_s`) رد شد («probably not a trailer»).
  - تریلر نامعتبر موجود تا رسیدن جایگزین معتبر حفظ شد، سپس با ویدیوی معتبر جایگزین و تأیید شد.
  - قطع شبیه‌سازی‌شده در فشرده‌سازی: هر دو تلاش (با صدا/بدون صدا) شکست خورد، فایل نیمه‌کاره و موقت
    پاک شد، خروجی ناقص ساخته نشد.
- حالت `unverified` هنگام نبود ffprobe/ffmpeg و رد پاسخ‌های HTML/JSON/خالی/صوت در تست‌های
  رگرسیون فاز ۲ پوشش داده شده است.
- **سیاست فشرده‌سازی تریلر (به‌روزرسانی ۲۰۲۶-۱۲-۲۰):** رزولوشن اصلی منبع حفظ می‌شود (۷۲۰p روی
  ۱۲۸۰×۷۲۰ می‌ماند و کوچک‌سازی به ۳۶۰p حذف شد). بیت‌ریت با `libx264 -preset medium`، CRF 30 و
  سقف نرخ وابسته به رزولوشن کنترل می‌شود (۴۸۰p: ۹۰۰، ۷۲۰p: ۱۶۰۰، ۱۰۸۰p: 2800، بالاتر: ۴۵۰۰ kbps).
  در صورت عبور از حجم هدف، تلاش دوم با CRF 32 و بدون صدا و همان رزولوشن انجام می‌شود. اعتبارسنجی
  خروجی، پایین‌بودن رزولوشن از منبع را رد می‌کند. تست بومی ۷۲۰p تأیید کرد خروجی ۱۲۸۰×۷۲۰ است،
  حجم و بیت‌ریت نسبت به منبع کم شد و بیت‌ریت زیر سقف ۱۶۰۰ kbps ماند.

---

## ۹. قفل فایل ویندوز — WinError 32

- تست بومی قفل پایدار (`test_native_persistent_lock_blocks_replacement_until_release`):
  هندل باز فایل مقصد، جایگزینی را با `FileReplacementError` (WinError 32/5) و پس از تعداد تلاش محدود
  متوقف کرد؛ فایل قدیمی و موقت سالم ماندند؛ پس از بستن هندل، جایگزینی موفق شد.
- تست بومی پاک‌سازی فایل موقت قفل‌شده: `safe_unlink` مقدار `False` برگرداند و هشدار «cleanup failed»
  ثبت کرد؛ پس از آزادسازی هندل حذف موفق شد.
- تست‌های موجود نیز پاس شدند: تلاش محدود روی WinError 32 تزریقی، PermissionError، فضای دیسک پر،
  دو thread هم‌زمان روی یک مقصد، دو دانلود هم‌زمان تصویر با قفل مقصد و عدم باقی‌ماندن `.part`.
- هیچ پردازه کاربری متوقف نشد و محافظت‌های سیستم‌عامل تغییر نکرد.

---

## ۱۰. ممیزی سازگاری حافظه رسانه (تولید — فقط‌خواندنی)

اسکریپت جدید `scripts/audit_media_consistency.py` با اتصال `mode=ro`، بدون حذف/جابه‌جایی/ترمیم،
فایل‌های `media` را با ارجاع‌های DB مقایسه می‌کند. تست‌های `test_phase2_media_audit.py` (۵ تست)
گزارش‌دهی، عدم تغییر DB/فایل‌ها و حالت درایو/پوشه قطع‌شده را تأیید کردند.

اجرای واقعی روی تولید:
`python scripts/audit_media_consistency.py --db "D:/DOWNBOX/data/catalog.sqlite3" --storage-dir "D:/DOWNBOX/data" --json --sample-limit 100`
(خروج کامل: `docs/qa/phase2_production_media_audit.json`؛ `storage_connected=true`، `read_only=true`،
`references_preserved=true`، `checks_skipped=[]`، خروج ۰)

| شاخص | مقدار |
|---|---:|
| assets کل / دارای فایل / وضعیت ok | 43773 / 43754 / 43754 |
| trailers کل / دارای فایل / وضعیت ok | 13859 / 2188 / 2184 |
| فایل‌های ارجاع‌شده یکتا / فایل‌های روی دیسک | 34535 / 34612 |
| ارجاع به فایل ناموجود (`missing_files`) | 1 |
| فایل خالی | 0 |
| مسیر نامعتبر/مطلق/traversal | 0 |
| فایل یتیم (`orphan_files`) | 78 |
| فایل موقت باقی‌مانده | 0 |
| ردیف ok بدون `file_path` | 0 |
| منبع تکراری asset | 0 |
| مسیر مشترک بین چند ردیف (`shared_file_paths`) | 10691 |
| عنوان با بیش از یک تریلر ok | 1 |

جزئیات موارد مشکوک (برای بازبینی کاربر، بدون حذف خودکار):
- **۱ ارجاع ناموجود:** تریلر `925bd8cf-...` برای عنوان `10bec62c-...` با وضعیت `ok` و مسیر
  `media/trailers/10bec62c-....mp4` روی دیسک نیست.
- **۷۸ فایل یتیم:** ۲۴ فایل در `media/images` (پوشه قدیمی)، ۱۵ بنر، ۱۵ پوستر، ۲۴ تریلر.
- **۱۰۶۹۱ مسیر مشترک:** ۱۰۶۸۶ گروه فقط بین assetها (۹۹۳۰ گروه در یک عنوان/نوع با چند `source_url`
  مختلف مثل پوسترهای f2m/zard/hexdl که به یک فایل اشاره می‌کنند؛ ۷۵۶ گروه بین ۲ عنوان مختلف =
  ریسک برخورد نام فایل/اشتراک تصویر) و ۵ گروه فقط بین تریلرها.
- **۱ عنوان با دو تریلر ok:** هر دو ردیف به یک مسیر `media/trailers/6eb7b1c4-....mp4` اشاره می‌کنند.
- هیچ فایل یتیم/موقت/مشکوکی حذف نشد و هیچ رکوردی اصلاح نشد.

---

## ۱۱. تست یکپارچه Phase 2

فایل جدید `catalog_scraper/tests/test_phase2_integration_dataset.py` با دیتابیس و پوشه رسانه موقت
و ffmpeg/ffprobe واقعی، تمام موارد خواسته‌شده را در یک مجموعه‌داده کنترل‌شده پوشش می‌دهد:
فیلم معمولی، سریال معمولی، فیلم مستند، سریال مستند، عنوان با رده سنی، عنوان بدون رده، عنوان با
هشدار محتوا، متادیتای متعارض (منبع ناقص و اثر با IMDb متفاوت)، پوستر معتبر، پوستر نامعتبر، تریلر
معتبر، تریلر نامعتبر، عملیات رسانه قطع‌شده، رفرش عنوان موجود، خطای موقت منبع. نتیجه:

- **1 passed in 3.90s** (علاوه بر `test_phase2_e2e.py` قبلی که در مجموعه ۲۰۵ تست پاس شد).
- تأیید شد: رده‌های PG-13، 18+، TV-PG، TV-14 دستی، missing و unrated؛ `raw_value="Not Rated"` با
  منبع f2m؛ تعارض هشدار مواد مخدر با حفظ وضعیت present/mild؛ ناشناخته بودن کامل هشدارهای عنوان
  بدون رده؛ `is_documentary=1` برای سریال مستند پس از رفرش منبع دوم؛ جدا ماندن دو اثر هم‌نام با
  IMDb متفاوت؛ کش پوستر معتبر؛ رد پوستر HTML و جایگزینی با معتبر؛ تریلر واقعی ok؛ HTML رد؛ قطع
  فشرده‌سازی و پاک‌سازی موقت و موفقیت تلاش مجدد؛ حفظ متادیتا/رده دستی/رسانه در رفرش ناقص؛
  ثبات کامل شمارش‌ها و فیلدها در ورود مکرر؛ `PRAGMA integrity_check=ok` و `foreign_key_check` خالی؛
  ممیزی نهایی رسانه با missing/orphan/temp/shared صفر.
- خطای موقت منبع: آیتم در `items_state` با وضعیت `discovered` و `attempts=1` باقی ماند، خطای
  `temporary` ثبت شد و هیچ عنوانی ساخته نشد.

---

## ۱۲. محدودیت‌های حل‌نشده

1. **Rust کامپایل/تست نشد:** `cargo`/`rustc` روی رایانه اصلی نصب نیست؛ فیلتر `looks_kids` و
   تغییرات Rust فقط بازبینی کد شدند.
2. **تست زنده منابع انجام نشد:** Zard با IP غیرایرانی HTTP 451 می‌دهد؛ ورود/کپچای زنده F2M تست نشد؛
   برای HexDL نمونه HTML اصلی در دسترس نبود و تست‌ها مصنوعی/بر پایه fixture هستند.
3. **داده تاریخی تولید تغییر نکرد:** دیتابیس تولید همچنان اسکیمای ۴ است؛ migration کد (اسکیمای ۵)
   در اجرای بعدی برنامه/اسکراپر انجام می‌شود. بکاپ تأییدشده فاز ۱ موجود است.
4. **ممیزی تولید فقط گزارش داد:** ۴ موردممیزی رسانه و مسائل تاریخی فاز ۱ (۷۰۴۸ اصلاح
   `is_documentary`، ۷۷۰ مورد بدون ژانر برای بازبینی، ۶ امتیاز خارج از بازه ۰.۰، ۲۲ امتیاز با دقت
   مشکوک، ۳۵ صفحه غیرعنوان HexDL، ۲۲۹ گروه منبع تکراری) به تصمیم کاربر و اجرای کنترل‌شده اسکریپت‌های
   repair نیاز دارند. همچنین عنوان‌هایی که قبلاً فقط از TMDB امتیاز گرفته‌اند ممکن است امتیاز
   `vote_average` را در `imdb_rating` داشته باشند و باید پیش از هر اصلاح بررسی شوند.
5. **مستندسازی/پرووننس:** ستون جدا برای آرای IMDb و منبع تعداد فصل/قسمت وجود ندارد؛ عنوان فارسی
   غیرخالی از منبع دوم می‌تواند جایگزین شود (در ماتریس ثبت شد).
6. **ممیزی مشترک‌ها:** ۷۵۶ مسیر مشترک بین دو عنوان و ۱۰۶۹۱ مسیر مشترک نیاز به بررسی دستی/ابزار
   گزارش‌گیری تفصیلی دارند؛ این فاز عمداً چیزی حذف یا ادغام نکرد.

---

## ۱۳. شواهد و فایل‌های تغییریافته

دستورهای کلیدی و نتیجه واقعی:
- `python -m pytest catalog_scraper/tests -q` → **205 passed in 87.28s**
- تست‌های فاز ۱ (۶ فایل) → **44 passed in 4.44s**
- `python -m pytest catalog_scraper/tests/test_phase2_metadata_quality.py -q` → **13 passed**
- `python -m pytest catalog_scraper/tests/test_phase2_native_media.py -q` → **16 passed**
- `python -m pytest catalog_scraper/tests/test_phase2_media_audit.py -q` → **5 passed**
- `python -m pytest catalog_scraper/tests/test_phase2_integration_dataset.py -q` → **1 passed**
- `npx tsc --noEmit` → خروج ۰؛ `python -m compileall -q catalog_scraper scripts/audit_media_consistency.py` → خروج ۰
- ممیزی تولید → خروج ۰، خروجی `docs/qa/phase2_production_media_audit.json`، بدون تغییر mtime دیتابیس.

فایل‌های تغییر یافته:
- `catalog_scraper/store.py` (اعتبارسنجی عددی)
- `catalog_scraper/tmdb.py` (حذف انتساب امتیاز TMDB به IMDb)
- `catalog_scraper/runner.py` (حفظ `is_documentary` در ادغام)
- `catalog_scraper/media.py` (رد placeholder کوچک)
- `catalog_scraper/tests/test_parallel.py`، `catalog_scraper/tests/test_phase1_repair_scripts.py` (به‌روزرسانی انتظار تست مطابق رفتار اصلاح‌شده)

فایل‌های جدید:
- `scripts/audit_media_consistency.py`
- `catalog_scraper/tests/test_phase2_metadata_quality.py`
- `catalog_scraper/tests/test_phase2_native_media.py`
- `catalog_scraper/tests/test_phase2_media_audit.py`
- `catalog_scraper/tests/test_phase2_integration_dataset.py`
- `docs/qa/METADATA_FIELD_MATRIX.md`
- `docs/qa/phase2_production_media_audit.json`
- `docs/qa/EXOBOX_PHASE_02_REPORT_LAPTOP_ARCHIVE.md` (بایگانی گزارش قبلی)
- `docs/qa/EXOBOX_PHASE_02_REPORT.md` (این گزارش)

با توجه به پاس شدن تست‌های بومی و تست یکپارچه، اما کامپایل‌نشدن بخش Rust و باقی‌ماندن محدودیت‌های
تست زنده منابع و داده‌های تاریخی تولید:

PHASE 2 PARTIALLY VERIFIED

========== END FILE: EXOBOX_PHASE_02_REPORT.md ==========

========== BEGIN FILE: qa\EXOBOX_PHASE_02_REPORT_LAPTOP_ARCHIVE.md ==========

# گزارش فاز ۲ از ۳ — EXOBOX

تاریخ اجرا: ۲۰۲۶-۱۲-۱۹
دامنه: اصلاح طبقه‌بندی سنی، هشدارهای محتوایی مستقل، صحت و ادغام فراداده، سلامت پوستر/بنر، تشخیص تریلر، اعتبارسنجی MP4، و مدیریت قفل فایل/خطای WinError 32 در ویندوز.

این گزارش فقط نتیجهٔ اجرای واقعی تست‌ها و بررسی کد است. هیچ داده‌ای در دیتابیس تولیدی تغییر نکرد و هیچ رسانه‌ای حذف نشد.

---

## ۱. خلاصهٔ وضعیت

| حوزه | وضعیت | توضیح کوتاه |
|---|---|---|
| ۲.۱ طبقه‌بندی سنی | VERIFIED (پایتون) / PARTIALLY VERIFIED (Rust) | قواعد پایتون با تست پوشش داده شد؛ تغییر فیلتر Family در Rust نوشته شد ولی چون `cargo`/`rustc` نصب نیست کامپایل/تست نشد. |
| ۲.۲ هشدارهای محتوایی | VERIFIED | مستقل از ژانر و رده سنی؛ present/absent/unknown و شدت‌ها؛ منابع، تعارض، بازبینی دستی و refresh ناقص تست شد. |
| ۲.۳ صحت فراداده | VERIFIED | ادغام قطعی، عدم بازنویسی با مقدار خالی، پاکسازی HTML/کاراکتر فارسی، اعتبار IMDb/سال، جلوگیری از انتساب سال اشتباه. |
| ۲.۴ سلامت پوستر/بنر | VERIFIED (با تست تصاویر واقعی JPEG/PNG/WebP) | اعتبارسنجی محتوا، تمپ یکتا، جایگزینی اتمیک، حفظ فایل سالم، خطای فضای ذخیره‌سازی، دو worker هم‌زمان. |
| ۲.۵ تشخیص تریلر | VERIFIED | تشخیص مبتنی بر بافت صفحه؛ تریلر نامشخص نامطبقه‌بندی می‌ماند؛ scrape وضعیت pending/external_only می‌سازد نه ok. |
| ۲.۶ اعتبارسنجی MP4 | PARTIALLY VERIFIED / BLOCKED (بومی) | چون `ffmpeg`/`ffprobe` روی این سیستم نصب نیست، اعتبارسنجی بومی ویدیو اجرا نشد؛ رفتار «unverified» تست شد و اعتبارسنجی با `probe` شبیه‌سازی‌شده (mocked) تست شد. |
| ۲.۷ قفل فایل ویندوز | VERIFIED (تست بومی قفل فایل) + mocked برای WinError 32 گذرا | تست واقعی با هندل باز فایل روی ویندوز اجرا شد؛ تلاش مجدد/سقف تلاش/خطای دائمی با شبیه‌سازی خطای 32 تست شد. |
| تست یکپارچهٔ ورود دوباره | VERIFIED | دو بار ورود کامل با دیتابیس و پوشهٔ رسانهٔ موقت ایزوله؛ بدون تکرار/ریست/دانلود اضافی. |

---

## ۲. فایل‌های تغییر یافته / افزوده شده

فایل‌های جدید:
- `catalog_scraper/age_rating.py` — تفسیر رده سنی (MPAA/TV/BBFC/عددی/فارسی/Not Rated/Unrated/نامشخص)، حفظ مقدار خام و نرمال‌شده، سیستم/کشور/منبع، استخراج و نرمال‌سازی هشدارهای محتوایی.
- `catalog_scraper/integrity.py` — قفل per-destination، تولید مسیر موقت یکتا، جایگزینی اتمیک با تلاش محدود و مدیریت PermissionError/WinError 5/32/33، حذف ایمن با گزارش خطا.
- `catalog_scraper/tests/test_phase2_regressions.py` — ۵۶ تست رگرسیون فاز ۲.
- `catalog_scraper/tests/test_phase2_e2e.py` — ۱ تست یکپارچهٔ ورود دوباره.

فایل‌های اصلاح‌شده:
- `catalog_scraper/store.py` — اسکیمای نسخهٔ ۵، ستون‌های `age_rating_*`، جدول‌های `title_age_ratings` و `content_warnings`، ادغام محافظه‌کارانه، جلوگیری از بازنویسی دیتای معتبر با مقدار خالی، حفظ وضعیت `ok` دارایی/تریلر در refresh، اصلاح `find_title` برای سال‌های متفاوت.
- `catalog_scraper/runner.py` — ثبت شواهد رده سنی و هشدارها در زمان persist؛ تریلر فقط در صف قرار می‌گیرد.
- `catalog_scraper/utils.py` — `clean_text` اکنون HTML را unescape و تگ‌ها را حذف می‌کند.
- `catalog_scraper/http.py` — فایل موقت یکتا به‌جای `.part` ثابت، بستن پاسخ در مسیرهای خطا، جایگزینی اتمیک با تلاش مجدد.
- `catalog_scraper/media.py` — اعتبارسنجی واقعی تصویر (JPEG/PNG/WebP و رد HTML/JSON/خالی/خراب)، مسیر موقت یکتا، قفل مقصد، جایگزینی اتمیک، حفظ فایل سالم قبلی؛ اعتبارسنجی ویدیو با ffprobe/محتوای واقعی، وضعیت `unverified` در نبود ابزار، عدم حذف تریلر سالم قبلی در خطا.
- `catalog_scraper/parsers/common.py` — `find_trailers` مبتنی بر بافت تریلر، `extract_age_label`، `is_age_code`، `valid_imdb_id`.
- `catalog_scraper/parsers/f2m.py` — استخراج رده سنی از برچسب صریح، هشدارهای محتوایی، تریلر بافت‌محور، اعتبار IMDb.
- `catalog_scraper/parsers/zard.py` — رفع باگ نشان سنی (`+18`/«بالای 18 سال»)، حذف حدس عددی خطرناک، استخراج MPAA فقط از برچسب رده سنی، هشدارها، تریلر بافت‌محور، اعتبار IMDb.
- `catalog_scraper/tests/test_store.py` و `test_plugins.py` — انتظار نسخهٔ اسکیما از ۴ به ۵ به‌روزرسانی شد.
- `src-tauri/src/commands/local_assets.rs` — فیلتر `looks_kids`: رده ناموجود/نامشخص/Unrated/Not Rated دیگر «کودک‌پسند» محسوب نمی‌شود و ژانر Family به‌تنهایی کافی نیست؛ تست واحد مربوطه به‌روزرسانی شد. **این تغییر کامپایل و تست نشده است.**

---

## ۳. پوشش تست‌ها و دستورات اجرا شده

محیط اجرا: کپی کاری محلی `C:\Users\Ehsan\AppData\Local\Temp\exobox_phase1\work` از پروژهٔ SMB (پروژه مخزن git ندارد). تست‌ها با دیتابیس و پوشه‌های موقت ایزوله اجرا شدند و به دیتابیس/رسانهٔ تولیدی دست نزدند.

دستورها و نتایج واقعی:

1. `python -m pytest catalog_scraper/tests/test_phase2_regressions.py catalog_scraper/tests/test_phase2_e2e.py -q`
   - نتیجه: **57 passed in 17.39s** (۵۶ رگرسیون + ۱ E2E)
2. `python -m pytest catalog_scraper/tests/test_phase1_regressions.py -q`
   - نتیجه: **10 passed in 6.37s** (حفظ کامل رگرسیون فاز ۱)
3. `python -m pytest catalog_scraper/tests -q`
   - نتیجه: **120 passed, 4 failed in 34.75s**
   - ۴ شکست، شکست‌های از قبل موجود در فاز ۱ هستند و در این فاز ایجاد نشدند:
     - `test_f2m_parse.py::test_movie_metadata` (نبود `release_g` / تاریخ)
     - `test_utils_match.py::test_jalali_conversion`
     - `test_zard_parse.py::test_detail_basics` (داده‌های fixture برای کارگردان/بازیگر ناقص است؛ ادعاهای سنی اصلاح‌شده الان پاس می‌شوند ولی assertion قدیمی کارگردان خالی می‌ماند)
     - `test_zard_parse.py::test_cast_dedupe` (cast خالی در fixture)

پوشش تفصیلی تست‌های فاز ۲:
- **۲.۱ سنی:** همهٔ کدهای MPAA (G/PG/PG-13/R/NC-17)، همهٔ کدهای TV (TV-Y تا TV-MA)، U/12/12A/15/16+/18+، برچسب‌های فارسی («بالای ۱۸ سال»، «مناسب همه سنین»، «رده سنی: ...»)، Not Rated/Unrated/نامشخص/خالی، حفظ مقدار خام با ارقام فارسی، تعارض منابع، بازبینی دستی و مقاومت در برابر refresh ناقص، تست دقیق fixtureهای zard و f2m.
- **۲.۲ هشدار:** استقلال از رده سنی، تفاوت absent و unknown، شدت none/mild/moderate/severe/unknown، تعارض منابع، حفظ شاهد معتبر در refresh ناقص، اولویت بازبینی دستی، برچسب‌های انگلیسی و فارسی، رد دسته‌بندی نامعتبر.
- **۲.۳ فراداده:** عدم بازنویسی مقدار معتبر با خالی، پایداری refresh تکراری، پاکسازی HTML/entity، یکسان‌سازی ی/ک فارسی، حذف تکرار ژانر/کارگردان، رد IMDb نامعتبر، رد سال خارج بازه، جلوگیری از انتساب منبع با سال متفاوت، حفظ وضعیت `ok` پوستر/تریلر در refresh.
- **۲.۴ تصویر:** JPEG/PNG/WebP واقعی، HTML/خالی/PNG ناقص/GIF غیرمجاز، عدم باقی‌ماندن فایل خراب، حفظ تصویر سالم در خطای دانلود، خطای مسیر ذخیره‌سازی، درخواست هم‌زمان دو thread و تنها یک دانلود.
- **۲.۵ تریلر:** تریلر + فیلم کامل، چند تریلر، فقط فیلم کامل، تبلیغات، بدون تریلر، HTML خراب، ویدیوی مبهم با پسوند mp4، عدم ثبت وضعیت ok در scrape، حفظ تریلر سالم قبلی.
- **۲.۶ ویدیو:** فایل خالی، HTML با پسوند mp4، فایل ناقص/خراب، فقط صدا، کانتینر نامعتبر، خطای قطع دانلود، وضعیت `unverified` بدون ffprobe، حفظ بایت‌های تریلر قبلی.
- **۲.۷ قفل:** تلاش مجدد پس از خطای گذرای WinError 32 (mocked)، خطای دائمی با سقف تلاش، PermissionError/ENOSPC، خطای پاکسازی و لاگ، تست **بومی ویندوز** با قفل واقعی هندل فایل و سپس آزادسازی، جایگزینی هم‌زمان از دو thread.
- **E2E:** فیلم عادی، سریال، مستند، عنوان بدون راهنمای والدین، رده سنی و هشدار، چند پوستر/بنر، تریلر معتبر (mocked)، تریلر نامعتبر، ادغام منبع دوم ناقص، ورود دوباره بدون تکرار/ریست/دانلود اضافی.

---

## ۴. محدودیت‌ها و موارد تست‌نشده

- `ffmpeg` و `ffprobe` روی این سیستم نصب نیستند (`shutil.which` خالی است). بنابراین:
  - اعتبارسنجی بومی MP4 واقعی و تست‌های ffprobe واقعی **BLOCKED / NOT TESTED بومی** هستند.
  - رفتار کد در نبود ffprobe (گزارش `unverified` و هرگز `ok` نشدن) تست شد.
  - سناریوهای معتبر/خراب ویدیو با `probe` و `compress` شبیه‌سازی‌شده (mocked) تست شدند؛ این نتایج با نتیجهٔ بومی Windows/ffprobe یکی نیستند.
- `cargo`/`rustc` نصب نیست. تغییر `src-tauri/src/commands/local_assets.rs` فقط به‌صورت متنی روی SMB ذخیره شد و **کامپایل/تست Rust انجام نشد**؛ امکان تأیید نهایی فیلتر Family در برنامهٔ دسکتاپ وجود ندارد.
- مسیر قدیمی `scraper/film2media/` در این فاز بازبینی/تست نشد و در پوشش تست قرار ندارد.
- پروژه مخزن git ندارد؛ «مرور diff» با مقایسهٔ فایل‌های تغییر‌یافته و کپی کاری انجام شد (۱۴ فایل پایتون/تست همسان؛ Rust فقط روی SMB ویرایش شد).
- دیتابیس تولیدی تغییر نکرد:
  - `catalog/catalog.sqlite3` — mtime: 2026-12-16 19:48، حجم: 2,646,016 بایت، SHA-256: `68d2ce48f1dd739eb080ed7347be848ad4d413b246ef54e16eb2d8380ced14e5`
  - پشتیبان فاز ۱: `docs/qa/backups/catalog_before_phase1_20261219-205403.sqlite3` — SHA-256: `591a0509560185a66754f23caf6e6898dda7b4ab9a7336e2b1737212bc9c7efc`
- اعتبارنامه‌های موجود در `catalog_scraper/config.py` در این گزارش ذکر نشدند و تغییری نکردند.

---

## ۵. نتیجه‌گیری

رفع باگ‌های پایتون و تست‌های ایزوله کامل شد و رگرسیون فاز ۱ حفظ شد. اما دو شرط تأیید بومی هنوز محقق نشده است:
1. اعتبارسنجی بومی MP4 با ffprobe/ffmpeg واقعی اجرا نشد (فقط mocked و حالت unverified تست شد).
2. تغییر فیلتر Family در Rust کامپایل و تست نشد.

بنابراین فاز ۲ به‌صورت کامل تأییدشده نیست.

PHASE 2 INCOMPLETE — DO NOT PROCEED

========== END FILE: EXOBOX_PHASE_02_REPORT_LAPTOP_ARCHIVE.md ==========

========== BEGIN FILE: qa\EXOBOX_PHASE_03_REPORT.md ==========

# گزارش فاز ۳ — EXOBOX: هویت کانونیکال، حذف تکراری، همگام‌سازی، جست‌وجو و پایداری سیستم

تاریخ اجرا: ۲۰۲۶-۱۲-۲۰
سیستم: رایانه اصلی ویندوزی، مسیر پروژه: `G:\ExoBox\exobox apps 2\orgnizerbox`
وضعیت مخزن: پروژه مخزن Git ندارد (`fatal: not a git repository`)؛ بازبینی «diff/کامیت» با هش Git ممکن نیست.
این گزارش فقط نتیجه اجرای واقعی تست‌ها، بررسی کد، بنچمارک ایزوله و ممیزی فقط‌خواندنی تولید است.
هیچ داده، فایل یا رکوردی در دیتابیس تولیدی تغییر داده، حذف یا ادغام نشد.

---

## ۱. خلاصه وضعیت

| حوزه | وضعیت | توضیح کوتاه |
|---|---|---|
| بازبینی فاز ۱ و ۲ و رگرسیون | VERIFIED | ۲۱۶ تست پاس شد؛ `tsc` و `compileall` خروج ۰؛ دیتابیس تولید دست‌نخورده ماند. |
| هویت کانونیکال عنوان (پایتون) | VERIFIED | شناسه پایدار، ادغام چند منبع، حفظ remake/فیلم-سریال/ID متعارض و صف بازبینی تست شد. |
| ممیزی تکراری‌های تاریخی (dry-run) | VERIFIED (فقط‌خواندنی) | گزارش کامل تولید ساخته شد؛ هیچ ادغامی روی تولید اجرا نشد؛ `integrity_check` روی تولید اجرا نشد. |
| همگام‌سازی تکراری (idempotent) | VERIFIED | سه اجرای متوالی مجموعه داده ثابت، snapshot یکسان داد؛ رفرش ناقص دیگر `completeness` را کم نمی‌کند. |
| هویت نسخه رسانه | VERIFIED | نسخه‌های dub/sub/کیفیت فصل‌ها مستقل ماندند؛ فایل محلی معتبر بازنویسی نشد. |
| حالت‌های دسترسی/دانلود | VERIFIED | قطع/اتصال مجدد، قفل ویندوز، خرابی، درخواست هم‌زمان و عدم حذف ارجاع تست شد. |
| جست‌وجو و مدیریت (هسته پایتون) | VERIFIED | نرمال‌سازی فارسی، فیلترهای ترکیبی، صفحه‌بندی پایدار و فیلتر متادیتای ناقص تست شد. |
| رابط مدیریتی Rust/UI | PARTIALLY VERIFIED | `cargo`/`rustc` نصب نیست؛ کامپایل، تست Rust و تست تعاملی UI انجام نشد. |
| خطا و لاگ ساخت‌یافته | VERIFIED | فیلدهای عملیاتی و حذف داده حساس تست شد؛ خطای ۴۵۱/۴۲۹ و منبع مستقل تست شد. |
| بنچمارک عملکرد | VERIFIED (ایزوله) | ۱۶٬۰۰۰ عنوان مصنوعی؛ بهبودهای بزرگ در فیلتر ترکیبی/آمار/جست‌وجوی انگلیسی؛ جست‌وجوی فارسی هنوز full scan است. |
| سناریوی کامل ۳۲ مرحله‌ای | VERIFIED (ایزوله) | یک تست کامل با ffmpeg/ffprobe واقعی، پوستر معتبر/نامعتبر و رهگیری خطاها پاس شد. |
| داده و مهاجرت تولید | نیازمند تصمیم/اجرای کنترل‌شده | تولید هنوز اسکیمای ۴ است؛ جداول رده/هشدار و ایندکس‌های جدید در آن نیست؛ مهاجرت فقط روی کپی تست شد. |

---

## ۲. بازبینی کارهای قبلی و آمار تولید

- گزارش‌های فاز ۱ و ۲ و ماتریس متادیتا بررسی شدند. اصلاحات فاز ۱ و ۲ حفظ شد؛ رگرسیون کامل پاس شد
  (بخش ۱۲).
- دیتابیس تولید `D:\DOWNBOX\data\catalog.sqlite3` فقط با `mode=ro` خوانده شد. زمان تغییر فایل اصلی
  قبل و بعد از کار یکسان است: `2026-12-19 18:44:42` و WAL: `18:45:11`. بکاپ تأییدشده فاز ۱ موجود است:
  `docs/qa/backups/catalog_prod_before_phase1_20261220-100003.sqlite3`.
- آمار در یک تراکنش خواندنی واحد (snapshot سازگار) گرفته شد؛ خروجی:
  `docs/qa/phase3_production_snapshot.json` (زمان: ۷۲٫۴۹۵ ثانیه).
  - `titles`: ۱۶٬۲۱۵ (فیلم ۱۲٬۸۸۲، سریال ۳٬۳۳۳؛ مستند ۸٬۲۱۹، غیرمستند ۷٬۹۹۶)
  - `sources`: ۲۲٬۵۳۲؛ به تفکیک سایت: f2m 11,244، zard 10,115، tmdb 1,085، hexdl_doc 88
  - `links`: ۲۳۰٬۵۵۵؛ `versions`: ۲۱٬۵۷۹؛ `assets`: ۴۳٬۷۷۳؛ `trailers`: ۱۳٬۸۵۹
  - `subtitles`: ۱۳٬۶۳۵؛ `items_state`: ۳۷٬۵۵۴؛ `people`: ۲۵٬۰۵۲؛ `title_people`: ۳۰٬۸۱۵؛ `errors`: ۲۵۶؛ `review_queue`: ۰
- **وضعیت اسکیمای تولید:** `meta.schema_version = 4` است. در تولید این موارد وجود ندارد:
  جدول‌های `title_age_ratings` و `content_warnings`، ستون `age_rating_status` و ایندکس‌های جدید فاز ۳.
  کد فعلی `SCHEMA_VERSION = 5` است. طبق سیاست پروژه، مهاجرت خودکار روی تولید اجرا نشد؛
  مهاجرت و ساخت جداول/ایندکس‌ها فقط روی دیتابیس‌های موقت تست شده است.
- `PRAGMA integrity_check` روی دیتابیس زنده تولید اجرا نشد؛ اجرای قبلی روی WAL بزرگ پس از بیش از
  ۲۲ دقیقه متوقف شد. یکپارچگی در همه تست‌های ایزوله و بکاپ فاز ۱ تأیید شده است.
- خواندن دیتابیس تولید کند بود (بعضی شمارش‌ها ده‌ها ثانیه)؛ همه دسترسی‌ها فقط‌خواندنی و بدون توقف
  برنامه بود.

---

## ۳. هویت کانونیکال عنوان

- شناسه پایدار در `catalog_scraper/store.py` (`Store.title_id`, خط ۷۹۵) از ترکیب
  `title_en_norm` (یا `unknown`)، سال و نوع ساخته می‌شود.
- `find_title` (خط ۸۲۲) با شواهد قابل‌اعتماد تطبیق می‌دهد: IMDb/TMDB معتبر، نام نرمال‌شده + سال + نوع،
  و سال نامشخص. قواعد محافظتی:
  - سال‌های متفاوت با اختلاف زیاد (remake) جدا می‌مانند.
  - سریال و فیلم هم‌نام هرگز یکی نمی‌شوند.
  - IMDb/TMDB متعارض باعث ادغام نمی‌شود و به بازبینی می‌رود.
  - سال نامشخص فقط وقتی به یک عنوان یکتا متصل می‌شود که چند نسخه remake وجود نداشته باشد.
- یک عنوان کانونیکال می‌تواند چند `sources`، `versions`، `links`، `assets`، `trailers` و `subtitles`
  داشته باشد؛ همه در جدول‌های فرزند با `title_id` نگه داشته می‌شوند.
- `merge_titles` (خط ۱۸۹۲) فقط با `dry_run` یا فراخوانی صریح روی کپی موقت اجرا می‌شود؛ انتقال
  روابط، جلوگیری از حذف رکوردهای مشترک، بازبینی خطا و rollback در `test_phase3_regressions.py` تست شد.
  `record_review_pair` برای جفت‌های مشکوک صف بازبینی می‌سازد.
- **محدودیت:** شباهت نام به‌تنهایی هرگز مبنای ادغام نیست؛ در ممیزی، تطابق‌های ضعیف مانند «شامل بودن نام»
  فقط «مبهم» هستند و پیشنهاد ادغام ندارند.

---

## ۴. ممیزی تکراری‌های تاریخی (غیرمخرب)

- اسکریپت `scripts/audit_duplicates.py` دیتابیس را با `mode=ro` باز می‌کند و هیچ نوشتنی ندارد.
  خروجی dry-run برای هر کاندید شامل این فیلدهاست: شناسه دو عنوان، نوع، سال، IMDb/TMDB، منابع،
  ارجاع‌های رسانه محلی، شمارش منابع/نسخه‌ها/لینک‌ها/دارایی‌ها/تری‌لرها/زیرنویس‌ها، شواهد تطابق،
  شواهد تعارض، پیشنهاد نگه‌داشتن/ادغام و عملیات پیشنهادی.
- کلاس‌ها: `confirmed_duplicate`، `high_confidence`، `ambiguous`، `conflicting_identity`،
  `legitimate_separate`.
- بهینه‌سازی‌های انجام‌شده: شمارش فرزندان به‌صورت دسته‌ای (رفع N+1)، سطل‌بندی توکن‌های متمایز برای
  جلوگیری از انفجار O(n²) روی واژه‌های عمومی، رد کردن جفت‌های بدون شباهت نام/ID مشترک، و توزیع
  متعادل فهرست نمونه بین کلاس‌ها تا کلاس‌های مهم پنهان نشوند.
- نتیجه ممیزی تولید (`docs/qa/phase3_duplicate_audit.json`، `--skip-integrity --limit 500`):
  - زمان اجرا: ۵۸۷٫۰۸۶ ثانیه؛ کل عنوان‌ها: ۱۶٬۲۱۵؛ `foreign_key_check`: ۰ نقض.
  - جفت‌های کاندید تحلیل‌شده: ۱۷٬۷۶۸
  - شمارش کلاس‌ها: confirmed_duplicate = ۷۷، high_confidence = ۱۴۸،
    ambiguous = ۳٬۹۵۰، conflicting_identity = ۸۵۷، legitimate_separate = ۱۲٬۷۳۶.
  - کاندیدهای نمونه ذخیره‌شده (متعادل): ۴۷۷؛ گروه‌های تکراری با ID خارجی یکسان:
    ۲۹۱ گروه (۲۸۱ گروه دوتایی، ۷ گروه سه‌تایی، ۲ گروه چهارتایی، ۱ گروه پنج‌تایی).
  - نمونه شواهد:
    - confirmed_duplicate: «Black Snow» (۲۰۲۲ و ۲۰۲۳) با IMDb یکسان `tt21263178`؛ «Doom Patrol»
      (۲۰۱۹/۲۰۱۹) با `tt8416494`.
    - high_confidence: «53Sundays / 53 Sundays» (۲۰۲۶) و «The Rays and Shadows / Les Rayons et les Ombres»
      (۲۰۲۶ با عنوان فارسی یکسان).
    - ambiguous: «Manhunt / American Manhunt: Osama bin Laden» (شامل بودن نام و اختلاف سال ۱)؛
      «What We Hide / Hide» (شامل بودن نام، نوع و IMDb متفاوت، اختلاف سال ۱).
    - conflicting_identity: «The Guest» (فیلم ۲۰۱۴ / سریال ۲۰۲۵ با IMDb متفاوت)؛
      «Shooter» (سریال ۲۰۱۶ / فیلم ۲۰۰۷).
    - legitimate_separate: «Blossoms of Power» (۲۰۲۶) و «Power» (۲۰۱۴) با اختلاف ۱۲ سال.
- **محدودیت‌ها:** `integrity_check` روی تولید اجرا نشد (`skipped` در JSON). ممیزی یک ابزار کشف
  کاندید است، نه حکم خودکار؛ همه ادغام‌ها نیاز به بازبینی انسانی و اجرای کنترل‌شده روی کپی/بکاپ دارند.
  هیچ ادغام یا حذفی روی تولید انجام نشد. همچنین ممیزی از روی تغییرات نهایی کد اجرا شد؛ بنچمارک بخش ۱۰
  روی نسخه قبلی الگوریتم ممیزی اجرا شده و تنها زمان ممیزی ممکن است کمی متفاوت باشد.

---

## ۵. همگام‌سازی تکراری و idempotent

- تست `test_idempotent_ingestion_three_runs_with_updates_and_rollback` در
  `catalog_scraper/tests/test_phase3_extended.py` این موارد را پوشش می‌دهد:
  عنوان موجود بدون تغییر، به‌روزرسانی متادیتا، منبع جدید، کیفیت جدید، زبان/دوبله/زیرنویس جدید،
  قسمت جدید، فصل جدید، پوستر/تری‌لر جایگزین، پاسخ ناقص منبع، قطع همگام‌سازی و ادامه آن.
- سه اجرای متوالی مجموعه داده ثابت، snapshot یکسان داد: تعداد عنوان‌ها، شناسه‌های کانونیکال،
  منابع، نسخه‌ها، لینک‌ها، دارایی‌ها، تری‌لرها و مقادیر نرمال‌شده یکسان بودند؛ فقط فیلدهای عملیاتی
  زمان‌دار (مانند `updated_at`, `last_crawled`, `checked_at`) در snapshot حذف شده‌اند.
- **باگ اصلاح‌شده:** پاسخ ناقص یک منبع، `completeness` عنوان را از مقدار قبلی پایین می‌آورد.
  اکنون در `runner.py` هنگام ادغام، `completeness = max(incoming, existing)` حفظ می‌شود؛ همچنین
  `is_documentary`، رده دستی، هشدارها، رسانه و متادیتای موجود پاک نمی‌شوند.
- شکست وسط تراکنش (تزریق خطا در `upsert_link`) کل تغییرات را rollback کرد؛ ادامه همگام‌سازی همان
  آیتم را با شناسه درست ذخیره کرد.
- **محدودیت:** پوشش تست روی داده کنترل‌شده و مصنوعی است؛ تست زنده منابع انجام نشد (بخش ۱۳).

---

## ۶. هویت نسخه رسانه

- هویت نسخه از `media_state.version_identity(title_id, audio, season)` ساخته می‌شود؛ کیفیت‌ها
  روی لینک‌ها نگه داشته می‌شوند تا نسخه‌های ۴۸۰/۷۲۰ و لینک‌های اضافه بدون ساخت نسخه تکراری ثبت شوند.
- نسخه `hardsub` (زیرنویس‌چسبیده)، `dubbed_dual` (دوبله)، فصل‌ها و قسمت‌های سریال مستقل ماندند؛
  افزودن قسمت ۲ و فصل ۲ عنوان سریال را تکراری نکرد.
- تست‌ها تأیید کردند که ادغام نسخه‌های یکسان فقط در عملیات ادغام کنترل‌شده رخ می‌دهد و تنوع‌های
  legit (کیفیت/دوبله/زیرنویس/فصل) حفظ می‌شوند. فایل محلی معتبر هرگز بازنویسی یا حذف نشد.

---

## ۷. حالت‌های دانلود و دسترسی محلی

- `catalog_scraper/media_state.py` ثابت‌ها و توابع زیر را اضافه/تکمیل کرد:
  `STATE_METADATA_AVAILABLE/MISSING`، `STATE_LINK_AVAILABLE`، `DOWNLOAD_NOT_STARTED/IN_PROGRESS/INTERRUPTED/FAILED/COMPLETED`،
  `classify_media`، `classify_download_state`، `classify_availability`، `download_action` و
  `run_locked_download`.
- رفتارهای تأییدشده:
  - فایل معتبر یا نسخه یکسان: بدون دانلود مجدد (`keep_valid_no_download`).
  - درایو قطع یا فایل موقتاً غیرقابل‌دسترس/قفل‌شده: `disconnected_drive` یا
    `temporarily_inaccessible`، حفظ ارجاع، بدون حذف و بدون دانلود خودکار.
  - اتصال مجدد: با checksum/probe تأیید شد و دانلود مجدد انجام نشد.
  - فایل خراب: فقط با درخواست صریح تعمیر می‌شود (`explicit_repair_only`).
  - دانلود ناقص/متوقف‌شده: حفظ ارجاع؛ درخواست تکراری و هم‌زمان فقط یک بار دانلود را اجرا کرد
    (`test_locked_download_skips_valid_and_is_safe_on_failure`).
  - قفل پایدار ویندوز در `test_native_locked_destination_is_temporarily_inaccessible` تست شد؛
    خطای جایگزینی به‌جای `missing` وضعیت `temporarily_inaccessible` می‌دهد.
- موتور دانلود جدید ساخته نشد؛ فقط منطق موجود اصلاح و تست شد.

---

## ۸. جست‌وجو و مدیریت

- `Store.search_titles` این فیلترها را دارد: فارسی/انگلیسی/عنوان اصلی/نام جایگزین، IMDb، سال،
  نوع (فیلم/سریال)، مستند، ژانر، منبع، رده سنی، دسته/وضعیت/شدت هشدار، هشدار عمومی، متادیتای ناقص،
  حداقل تکمیل، پوستر، تری‌لر، دانلود و وضعیت محلی؛ همراه با `page`, `limit`, `sort`.
- `missing_field` اضافه شد و فیلدهای `imdb/imdb_id`, `year`, `rating/imdb_rating`, `synopsis`,
  `age`, `genre`, `poster`, `trailer`, `cast`, `download/links` را پشتیبانی می‌کند.
- فیلتر هشدار «نامشخص» اصلاح شد: عنوان‌هایی برمی‌گردند که هیچ شاهد present/absent برای آن دسته ندارند؛
  داده‌های present/absent موجود را نادیده نمی‌گیرد.
- نرمال‌سازی جست‌وجو شامل «ی/ي»، «ک/ك»، ارقام فارسی/عربی/انگلیسی، ZWNJ، فاصله‌های اضافه، علائم
  رایج و تفاوت حروف بزرگ/کوچک انگلیسی است. مقدار نمایشی اصلی در دیتابیس دست‌نخورده می‌ماند.
- تست‌ها تأیید کردند: جست‌وجوی فارسی/انگلیسی/IMDb، سال، مستند، ژانر، فیلتر ترکیبی، نتیجه خالی،
  پاک‌کردن فیلترها، مرتب‌سازی پایدار، صفحه‌بندی بدون تکرار/حذف رکورد، و رده/هشدار نامشخص.
- **محدودیت:** رابط کاربری و فرمان‌های Rust (`src-tauri`, از جمله `media::search` در
  `src-tauri/src/commands/media.rs`) کامپایل و تست تعاملی نشدند؛ تغییر بصری/بازطراحی انجام نشد و
  تست UI اجرا نشد. جست‌وجوی مدیریتی پایتون با `search_titles` تست شد.

---

## ۹. خطا و لاگ ساخت‌یافته

- `log_operation` در `catalog_scraper/utils.py` (خط ۳۸۵) یک خط ساخت‌یافته با این فیلدها تولید می‌کند:
  `ts`, `op`, `source`, `title_id`, `version_id`, `asset`, `status`, `retry`, `error_category`,
  `outcome`, `details`. خط با `sanitize_sensitive` پاک‌سازی می‌شود.
- عملیات ثبت‌شده: `persist_title` پس از ذخیره موفق در `runner.py`، `fetch_item` در خطای منبع در
  `pipeline.py`، `image_fetch` و `trailer_fetch` در موفقیت/شکست در `media.py`.
- تست‌ها تأیید کردند: فیلدهای الزامی در لاگ خطا/موفقیت وجود دارند، توکن/رمز در لاگ ساخت‌یافته
  لو نمی‌رود، خطای تصویر/تری‌لر/ذخیره لاگ می‌شود، HTTP 429/451 موقت طبقه‌بندی و تلاش‌ها محدود
  می‌شوند، ۴۵۱ فقط منبع متأثر را متوقف می‌کند و منبع دیگر ادامه می‌دهد. بازیابی پس از restart در
  تست‌های موجود/سناریوی ۳۲ مرحله‌ای بررسی شد.

---

## ۱۰. بنچمارک عملکرد (ایزوله)

**شرایط:** دیتابیس مصنوعی در پوشه موقت، ۱۶٬۰۰۰ عنوان، ۱۴٫۵ مگابایت، ساخت در ۵٫۲۷ ثانیه؛
`repeats=5` و میانه گزارش شده است. مقایسه «با ایندکس‌های فاز ۳» و «همان دیتابیس پس از حذف ۸ ایندکس
جدید» (`idx_titles_imdb`, `idx_titles_tmdb`, `idx_titles_documentary`, `idx_titles_age_status`,
`idx_versions_title`, `idx_sources_title`, `idx_links_title`, `idx_subtitles_title`) انجام شد.
خروجی: `docs/qa/bench_phase3.json`.

| اندازه‌گیری | با ایندکس فاز ۳ (میانه ms) | بدون ایندکس جدید (میانه ms) |
|---|---:|---:|
| جست‌وجوی فارسی (`q`) | ۱۲۰۶٫۳۸۲ | ۱۱۵۸٫۹۲۶ |
| جست‌وجوی انگلیسی (`q`) | ۳۱۷٫۶۹۹ | ۶۸۹٫۵۳۴ |
| فیلتر ترکیبی | ۲۸۶٫۶۸۰ | ۲۶٬۶۶۰٫۸۸۳ |
| صفحه‌بندی | ۳۲۳٫۳۱۹ | ۸۵۷٫۶۱۸ |
| جست‌وجوی قدیمی (`store.search`) | ۴۵۳٫۱۷۸ | ۶۸۸٫۹۰۸ |
| جزئیات عنوان (`title_detail`) | ۰٫۱۱۲ | ۰٫۷۹۱ |
| آمار (`stats`) | ۴۴٫۹۱۱ | ۱۹٬۰۳۶٫۰۹۳ |
| ممیزی تکراری‌ها | ۱۵۴۰٫۹۸۵ | ۲۹۹۹٫۳۰۵ |
| `find_title` | ۷٫۰۴۰ | ۹٫۵۵۳ |
| ۱۰ بار ذخیره همگام‌سازی | ۴٫۸۳۵ | ۱۹٫۵۵۳ |

- **نقشه پرس‌وجو:** پیش از بهبود، جست‌وجوی IMDb از `idx_titles_type_year` استفاده می‌کرد؛ اکنون از
  `idx_titles_imdb` استفاده می‌کند. زیرپرس‌وجوی منبع از `sqlite_autoindex_sources_2(site)` به
  `COVERING INDEX idx_sources_title(title_id, site)` تغییر کرد. «شمارش صفحه» از ایندکس پوششی
  `idx_titles_type_year` استفاده می‌کند. جست‌وجوی متنی فارسی/انگلیسی همچنان `SCAN t` است چون
  `exo_norm` یک تابع پایتونی است و `LIKE` روی خروجی آن نمی‌تواند از ایندکس معمولی استفاده کند.
- **نتیجه مهم:** فیلتر ترکیبی حدود ۹۳ برابر، آمار حدود ۴۲۴ برابر، جست‌وجوی انگلیسی حدود ۲٫۲ برابر و
  ممیزی حدود ۲ برابر سریع‌تر شدند. جست‌وجوی فارسی در ۱۶٬۰۰۰ عنوان حدود ۱٫۲ ثانیه است و همچنان
  گلوگاه اصلی است؛ برای آن ایندکس/ستون نرمال‌شده یا FTS اضافه نشد تا صحت نرمال‌سازی Unicode حفظ
  شود (پیشنهاد برای فاز بعد).
- **محدودیت:** زمان راه‌اندازی کامل اپلیکیشن Tauri اندازه‌گیری نشد چون Rust قابل ساخت نبود.
  بنچمارک روی WAL/استوریج همین سیستم اجرا شد؛ «ممیزی تکراری» در بنچمارک با نسخه‌ای از الگوریتم
  قبل از سخت‌گیری نهایی طبقه‌بندی اجرا شد، بنابراین اعداد آن یک تخمین قابل‌مقایسه است.

---

## ۱۱. سناریوی کامل ۳۲ مرحله‌ای (ایزوله)

فایل جدید `catalog_scraper/tests/test_phase3_mission_scenario.py` با دیتابیس و پوشه‌های موقت،
PIL و ffmpeg/ffprobe واقعی (ویدیوی ۲ ثانیه‌ای ۱۶۰×۹۰) اجرا شد: **1 passed in 11.50s**.
مراحل ۰۱ تا ۳۲ با assertion معنادار:

01. ساخت دیتابیس تمیز و بررسی `integrity_check=ok` و شمارش صفر.
02. ورود فیلم معمولی با پوستر، تری‌لر، نسخه زیرنویس و مشخصات کامل.
03. ورود سریال معمولی با فصل ۱ و قسمت ۱.
04. ورود مستند با `is_documentary=1`.
05. ورود همان فیلم از منبع دوم؛ همان شناسه کانونیکال و دو منبع.
06. افزودن کیفیت ۴۸۰ در کنار ۷۲۰؛ لینک‌ها بدون نسخه تکراری.
07. افزودن نسخه دوبله (`dubbed_dual`) و بررسی `has_dub` و تفاوت هویت نسخه.
08. بررسی نسخه زیرنویس‌چسبیده و ردیف زیرنویس مستقل.
09. افزودن قسمت ۲ به فصل موجود؛ بدون ساخت عنوان تکراری.
10. افزودن فصل ۲؛ نسخه/لینک جدید و بدون تکرار عنوان.
11. استخراج IMDb (`tt1160419`) و امتیاز ۸٫۱ و یکتایی شناسه.
12. رده‌های PG-13، TV-MA، خالی/ناشناخته، رده دستی R و تعارض برچسب.
13. هشدار خشونت present/moderate، برهنگی unknown، تعارض absent و حفظ مستند.
14. ذخیره پوستر معتبر با PIL و تأیید WebP و فایل روی دیسک.
15. رد بنر HTML نامعتبر و دست‌نخورده ماندن پوستر معتبر.
16. ذخیره تری‌لر معتبر با ffmpeg/ffprobe واقعی و تأیید خروجی.
17. رد تری‌لر HTML نامعتبر و حفظ متادیتای عنوان.
18. شبیه‌سازی timeout منبع؛ آیتم در `discovered` با attempts=1 و خطای temporary.
19. شبیه‌سازی HTTP 451؛ توقف/block فقط برای f2m و خطای `GEO_BLOCKED`.
20. ادامه منبع zard و موفقیت آیتم آن مستقل از f2m.
21. قطع همگام‌سازی وسط ذخیره؛ rollback کامل و برابری همه شمارش‌ها.
22. ادامه همگام‌سازی همان آیتم و ذخیره موفق لینک.
23. قطع درایو؛ حالت `disconnected_drive`، حفظ ارجاع و عدم دانلود/حذف خودکار.
24. اتصال مجدد؛ تأیید `verified_available`، checksum/probe و عدم دانلود مجدد.
25. تکرار سه‌باره ورود کامل مجموعه داده (فیلم/سریال/مستند).
26. شناسه‌های کانونیکال و تعداد عنوان‌ها ثابت؛ هیچ عنوان یا IMDb تکراری ساخته نشد.
27. تطابق `store.stats()` با شمارش مستقیم جداول و منابع.
28. جست‌وجوی فارسی (تلماسه/توئین پیکس با ZWNJ)، انگلیسی با حروف بزرگ/خط تیره، IMDb و سال.
29. فیلتر ترکیبی، صفحه‌بندی ۲ صفحه‌ای بدون تکرار/حذف، نتیجه خالی و پاک‌شدن فیلتر.
30. `integrity_check=ok`، `foreign_key_check` خالی و نبود فرزند یتیم.
31. بستن و بازگشایی مجدد Catalog/Store (شبیه‌سازی restart).
32. برابری کامل شمارش‌ها، متادیتا، جست‌وجو و integrity پس از restart.

---

## ۱۲. رگرسیون و بررسی‌های نهایی

- `python -m pytest catalog_scraper/tests -q` → **216 passed in 24.01s** (خروج ۰).
- تست‌های هدفمند بومی/فاز ۳:
  `test_phase2_native_media.py` + `test_phase3_mission_scenario.py` + `test_phase3_e2e.py` +
  `test_phase3_extended.py` → **28 passed in 9.32s** (خروج ۰).
- `npx tsc --noEmit` → خروج ۰؛ `npm run lint` (همان `tsc --noEmit`) → خروج ۰.
- `python -m compileall -q catalog_scraper scripts/audit_duplicates.py scripts/bench_phase3.py` → خروج ۰.
- تست‌های فاز ۱ و ۲ و اصلاحات فشرده‌سازی تریلر فاز ۲ در مجموعه کامل پاس شدند؛ سیاست
  «۷۲۰p به ۷۲۰p با سقف بیت‌ریت» و retry بدون صدا حفظ شد.
- **انجام‌نشده:** `cargo check/test`، ساخت Tauri، تست UI و بازبینی Git diff (پروژه Git ندارد).
  فایل‌های تغییریافته از روی سیستم فایل و تست‌ها بررسی شدند.

---

## ۱۳. مشکلات باقی‌مانده و کارهای حل‌نشده تولید

1. **Rust کامپایل/تست نشد:** `cargo` و `rustc` روی سیستم نیست؛ فرمان‌های Rust و UI مدیریتی فقط
   بازبینی شدند. هیچ تست یا build Rust ادعا نمی‌شود.
2. **تست زنده منابع انجام نشد:** Zard با IP غیرایرانی HTTP 451 می‌دهد؛ ورود/کپچای زنده F2M تست نشد؛
   نمونه HTML اصلی HexDL در دسترس نبود. همه تست‌های منبع با fixture/worker ساختگی هستند.
3. **مهاجرت تولید انجام نشد:** دیتابیس تولید اسکیمای ۴ است و جداول/ستون‌های رده سنی، هشدارها و
   ایندکس‌های جدید در آن نیست. اجرای بعدی کد می‌تواند آن را به اسکیمای ۵ ارتقا دهد؛ این کار باید
   فقط با بکاپ تازه و تصمیم کاربر انجام شود. هیچ تغییری در تولید اعمال نشد.
4. **داده‌های تاریخی آلوده اصلاح نشدند:** موارد فاز ۱ و ۲ (از جمله ۷۰۴۸ اصلاح پیشنهادی
   `is_documentary`، ۷۷۰ عنوان بدون ژانر برای بازبینی، ۶ امتیاز خارج از بازه، ۲۲ امتیاز با دقت مشکوک،
   ۳۵ صفحه غیرعنوان HexDL و گروه‌های منبع تکراری) به تصمیم کاربر و اسکریپت‌های کنترل‌شده نیاز دارند.
5. **ممیزی تکراری‌ها dry-run بود:** ۲۹۱ گروه تکراری با ID خارجی یکسان یافت شد و هزاران کاندید دیگر
   نیاز به بازبینی انسانی دارند؛ هیچ ادغام یا حذف تولیدی انجام نشد. `integrity_check` روی تولید
   به‌دلیل کندی/WAL بزرگ اجرا نشد.
6. **جست‌وجوی فارسی هنوز full scan است:** حدود ۱٫۲ ثانیه در ۱۶٬۰۰۰ عنوان؛ ایندکس/FTS برای آن
   اضافه نشد. جست‌وجوی UI/Rust و تست تعاملی بررسی نشد.
7. **محدودیت‌های رسانه:** تریلرهای قدیمی بازفشرده‌سازی نمی‌شوند (سیاست عمدی)؛ فایل‌های
   مشترک/یتیم/جامانده تولیدی از فاز ۲ فقط گزارش شده‌اند و حذف/تعمیر نشدند.
8. **پرووننس و مدل داده:** ستون جدا برای منبع امتیاز IMDb و منبع شمارش فصل/قسمت وجود ندارد؛
   عنوان فارسی غیرخالی از منبع دوم می‌تواند جایگزین شود (مستند در ماتریس فاز ۲).

---

## ۱۴. شواهد، فایل‌ها و دستورها

- `docs/qa/phase3_production_snapshot.json` — آمار snapshot سازگار تولید (بدون تغییر تولید).
- `docs/qa/phase3_duplicate_audit.json` و `docs/qa/phase3_duplicate_audit.log` — ممیزی کامل dry-run.
- `docs/qa/bench_phase3.json` و `docs/qa/bench_phase3.log` — بنچمارک ۱۶٬۰۰۰ عنوانی.
- `docs/qa/phase3_full_tests.log` — خروجی ۲۱۶ تست؛ `docs/qa/phase3_tsc.log` — خروجی `tsc`.

فایل‌های تغییر یافته در این فاز:
- `catalog_scraper/store.py` — ایندکس‌های فاز ۳، `missing_field`، اصلاح فیلتر هشدار نامشخص
- `catalog_scraper/media_state.py` — ثابت/توابع حالت دانلود و دسترسی، اصلاح `run_locked_download`
- `catalog_scraper/utils.py` — `log_operation` ساخت‌یافته و پاک‌سازی داده حساس
- `catalog_scraper/runner.py` — لاگ `persist_title` و حفظ `completeness` در رفرش ناقص
- `catalog_scraper/pipeline.py` — لاگ ساخت‌یافته `fetch_item`
- `catalog_scraper/media.py` — لاگ ساخت‌یافته `image_fetch`/`trailer_fetch` و حفظ سیاست فشرده‌سازی
- `scripts/audit_duplicates.py` — بهینه‌سازی ممیزی، شواهد/فیلدهای کامل‌تر، سخت‌گیری طبقه‌بندی، `--skip-integrity`
- `docs/qa/EXOBOX_PHASE_03_REPORT.md` — این گزارش

فایل‌های جدید تست:
- `catalog_scraper/tests/test_phase3_extended.py` — ۷ تست تکمیلی (ممیزی، حالت‌ها، قفل بومی، لاگ، جست‌وجو، همگام‌سازی سه‌باره)
- `catalog_scraper/tests/test_phase3_mission_scenario.py` — سناریوی کامل ۳۲ مرحله‌ای

تست‌های موجود فاز ۳ (بازبینی و اجرای مجدد):
- `catalog_scraper/tests/test_phase3_regressions.py` — ۱۱ تست
- `catalog_scraper/tests/test_phase3_e2e.py` — E2E ایزوله ۳۰ مرحله‌ای
- `scripts/bench_phase3.py` — بنچمارک ایزوله (خروجی واقعی ثبت شد)

با توجه به پاس‌شدن تست‌های پایتون/بومی/سناریوی ۳۲ مرحله‌ای و ثبت شواهد واقعی، اما کامپایل‌نشدن
بخش Rust و تست‌نشدن UI/منابع زنده و باقی‌ماندن مهاجرت و داده‌های تاریخی تولید:

PHASE 3 PARTIALLY VERIFIED

========== END FILE: EXOBOX_PHASE_03_REPORT.md ==========

========== BEGIN FILE: qa\KNOWN_ISSUES.md ==========

# مسائل شناخته‌شده EXOBOX (۲۰۲۶-۱۲-۲۰)

این فهرست شامل مسائل باز/محدودیت‌ها/ریسک‌های تأییدنشده است. جزئیات باگ‌های دارای شناسه در
[BUG_REGISTER.md](BUG_REGISTER.md) آمده است.

## ۱. داده و اسکیما

1. **ناسازگاری اسکیمای تولید (EXO-BUG-0016):** تولید در اسکیمای ۴ است؛ کد به ۵ رسیده
   (`title_age_ratings`, `content_warnings`, `age_rating_status`, ایندکس‌های جدید). مهاجرت انجام
   نشده؛ قبل از آن بکاپ تازه و آزمون روی کپی لازم است.
2. **داده تاریخی آلوده (EXO-BUG-0018):** ۷٬۰۴۸ اصلاح پیشنهادی مستند، ۷۷۰ بازبینی، ۳۵ صفحه
   غیرعنوان HexDL، ۶ امتیاز خارج بازه، ۲۲ مورد دقت مشکوک، ۵٬۲۰۶ ناسازگاری سایت (اطلاعاتی)،
   ۱٬۹۱۹ فیلد مفقود، ۲۲۹ گروه منبع تکراری/یتیم. هیچ اصلاحی اعمال نشد.
3. **ناسازگاری pilot/manifest (EXO-BUG-0017):** `catalog/catalog.sqlite3` اسکیمای ۳،
   `catalog/manifest.json` اسکیمای ۱/نسخه ۱٫۰٫۰ (۲۰۲۶-۱۲-۱۴)، `catalog/INTEGRATION.md` قدیمی.
4. **یکپارچگی کامل تولید نامشخص (EXO-BUG-0021):** `PRAGMA integrity_check` زنده به‌دلیل WAL/حجم
   بیش از ۲۲ دقیقه طول کشید؛ فقط بکاپ/کپی سالم و FK=0 تأیید شده است.
5. **روابط منطقی بدون FK:** فقط `title_people`, `title_age_ratings`, `content_warnings` دارای FK
   واقعی‌اند؛ یتیم‌های منطقی ممکن است در داده تاریخی وجود داشته باشند.
6. **محدودیت پرووننس متادیتا:** ستون مستقل برای آرای IMDb و منبع شمارش فصل/قسمت وجود ندارد؛
   `age_rating_*` روی `titles` با جدول شاهد ممکن است در آینده هم‌خوان‌سازی نیاز داشته باشد.
7. **تاریخچه بدون Git:** diff/rollback رسمی ممکن نیست؛ تاریخچه از گزارش‌ها/فایل‌ها بازسازی شده
   (`PARTIALLY VERIFIED`). برخی جزئیات/تاریخ‌ها `UNKNOWN` هستند.

## ۲. رسانه و ذخیره‌سازی

8. **یافته‌های رسانه تولید (EXO-BUG-0019):** ۱ فایل ناموجود، ۷۸ فایل یتیم، ۱۰٬۶۹۱ مسیر مشترک
   (۷۵۶ بین عنوان‌ها)، ۱ عنوان با دو تریلر ok؛ هیچ حذف/تعمیری انجام نشد.
9. **تریلرهای قدیمی:** سیاست جدید حفظ رزولوشن/سقف بیت‌ریت فقط روی تریلرهای جدید/تعمیرشده اعمال
   می‌شود؛ تریلرهای قدیمی بازفشرده نشده‌اند (`DEFERRED`).
10. **تست/پردازش تریلر وابسته به ffmpeg/ffprobe** است؛ نبود آن‌ها باعث skip تست بومی/خطای رسانه
    می‌شود. yt-dlp/embed در محیط فعلی `NOT VERIFIED`.
11. **موتور دانلود جدید** (aria2/مشابه) پیاده نشده؛ فقط قواعد حالت/قفل در `media_state` هست.

## ۳. Rust / UI / یکپارچگی دسکتاپ

12. **بیلد و تست Rust/Tauri (`BLOCKED`):** `cargo`/`rustc` نصب نیست؛ فرمان‌ها/تست‌های
    `src-tauri` (از جمله `local_assets.rs::looks_kids`) کامپایل/اجرا نشده‌اند.
13. **رابط کاربری (`NOT VERIFIED`):** فقط `npx tsc --noEmit` پاس شده؛ تست تعاملی/مرورگری/مکمل
    فیلترهای جدید مدیریتی در UI انجام نشده است.
14. **افزونه مرورگر/نصب‌کننده/اسکرپر قدیمی:** در این فازها تست نشده‌اند؛ `scraper/film2media/`
    قدیمی است و موتور اصلی محسوب نمی‌شود.
15. **کتابخانه برنامه (`cinematec.db`):** از کاتالوگ اسکرپر جداست؛ همگام‌سازی/سازگاری اسکیمای آن
    با نسخه‌های جدید در این فاز بررسی نشد.

## ۴. منابع خارجی

16. **تست زنده منابع انجام نشد:** Zard از IP غیرایرانی HTTP 451؛ F2M نیازمند ورود/کپچا/IP ایران؛
    HexDL HTML واقعی در دسترس نبود؛ TMDB تماس زنده تست نشد. رفتار واقعی سایت‌ها `NOT VERIFIED`.
17. **تغییر ساختار سایت‌ها:** بدون تست زنده، شکستن سلکتورها ممکن است تا اجرای `preflight`/گزارش
    پوشش دیر تشخیص داده شود؛ `parse_health` کمک می‌کند اما جای تست زنده را نمی‌گیرد.

## ۵. عملکرد و پایداری

18. **جست‌وجوی فارسی full scan است:** بنچمارک ایزوله ۱۶k: حدود ۱٬۲۰۶ms در برابر ۱٬۱۵۹ms بدون
    ایندکس؛ فیلتر ترکیبی/آمار بهبود بزرگ دارند. بهینه‌سازی FTS/ستون نرمال‌شده `PLANNED`.
19. **ممیزی تکراری heuristic است:** ۳٬۹۵۰ ambiguous، ۸۵۷ conflicting (با قواعد جدید)، ۲۹۱ گروه ID
    یکسان نیازمند بازبینی انسانی است؛ ادغام خودکار عمداً وجود ندارد.
20. **لاگ/وضعیت:** `state/` حاوی کوکی/وضعیت حساس است؛ نباید منتشر شود. `sanitize_sensitive` در
    لاگ ساخت‌یافته اعمال شده اما هرگز نباید داده حساس وارد ورودی لاگ شود.

## ۶. امنیت

21. **اعتبارنامه‌های پیش‌فرض در سورس (EXO-BUG-0020):** `catalog_scraper/config.py` و
    `catalog_scraper/.env.example` مقادیر شبیه اعتبارنامه واقعی F2M دارند. مقادیر در مستندات
    تکرار نشدند؛ چرخش گذرواژه، حذف مقادیر از سورس/الگو و استفاده از placeholder توصیه می‌شود.

## ۷. محدودیت‌های محیط/تست

22. **محیط غیرایرانی/بدون Rust:** بخشی از تحویل (بیلد دسکتاپ/تست زنده) تا فراهم‌شدن محیط
    `BLOCKED`/`NOT VERIFIED` است؛ این محدودیت در تحویل‌ها ثبت شده است.

========== END FILE: KNOWN_ISSUES.md ==========

========== BEGIN FILE: qa\METADATA_FIELD_MATRIX.md ==========

# EXOBOX — ماتریس کیفیت متادیتا و قواعد ادغام (Phase 2)

این سند بر اساس کد فعلی پروژه در `G:\ExoBox\exobox apps 2\orgnizerbox` نوشته شده است.
مبنای متغیرها: `catalog_scraper/store.py` (اسکیمای ۵)، `runner.py`، `metadata.py`،
`parsers/f2m.py`، `parsers/zard.py`، `tmdb.py`، `age_rating.py` و `media.py`.
دیتابیس تولید همچنان اسکیمای ۴ است و تغییر داده‌ای در آن انجام نشد.

## 1) فیلدهای متادیتا

| فیلد | منبع استخراج | قواعد اعتبارسنجی | نرمال‌سازی | محل در DB | قاعده به‌روزرسانی | رفتار تعارض | رفتار مقدار خالی |
|---|---|---|---|---|---|---|---|
| Canonical ID | تولید داخلی (`Store.title_id` / `stable_id`) | پایدار بر پایه عنوان نرمال‌شده، سال و نوع | `title_norm` (حروف کوچک، حذف فاصله/نشانه، یکسان‌سازی فارسی/عربی) | `titles.id` | هرگز از منبع خارجی گرفته نمی‌شود؛ در ادغام ثابت می‌ماند | شناسه دوم فقط وقتی ساخته می‌شود که تعارض هویت (مثل IMDb متفاوت) باشد | بدون عنوان قابل استفاده، خطا (`no usable title`) |
| IMDb ID | صفحه فیلم/سریال، `external_ids` در TMDB | فقط `^tt\d{7,10}$` | حذف فاصله؛ مقدار نامعتبر حذف می‌شود | `titles.imdb_id` | فقط اگر خالی باشد پر می‌شود (`enrich_title` و ادغام منبع) | IMDb متفاوت برای همان عنوان/سال → اثر جدا، بدون ترکیب متادیتا | خالی می‌ماند؛ حدس زده نمی‌شود |
| TMDB ID | پاسخ TMDB | رشته عددی از پاسخ API | رشته | `titles.tmdb_id` | فقط اگر خالی باشد | شناسه متفاوت در جست‌وجو رد می‌شود/جدا نگه داشته می‌شود | خالی می‌ماند |
| عنوان اصلی (English) | صفحه منبع / TMDB | غیرخالی؛ حذف HTML با `clean_text` | `clean_text` + یکسان‌سازی نرمال | `titles.title_en`, `title_en_norm` | در ادغام، عنوان موجود حفظ و عنوان متفاوت منبع جدید به `aka` افزوده می‌شود | عنوان متفاوت حذف نمی‌شود؛ در `aka` نگه داشته می‌شود | اگر موجود خالی باشد از منبع بعدی پر می‌شود |
| عنوان فارسی | صفحه منبع / TMDB | متن تمیز | `unify_persian` + `clean_text` (یه/ک عربی → فارسی) | `titles.title_fa` | مقدار غیرخالی جدید جایگزین می‌شود؛ رفرش خالی مقدار قبلی را حفظ می‌کند | عنوان فارسی متفاوت منبع دیگر بازنویسی می‌شود (بدون ردیف تعارض جدا)؛ در `aka`/منابع باقی می‌ماند | خالی قبلی پر می‌شود؛ خالی جدید نادیده گرفته می‌شود |
| عنوان‌های جایگزین | `aka` صفحه منبع، `alternative_titles` TMDB | حذف تکراری | `unify_persian`، یکسان‌سازی فاصله | `titles.aka` (JSON) | ادغام اجتماع مقادیر قبلی و جدید بدون تکرار | همه نگه داشته می‌شوند | لیست خالی موجود حفظ می‌شود |
| سال انتشار | صفحه منبع / TMDB | عدد صحیح ۱۸۷۰ تا ۲۱۰۰؛ غیرعدد → NULL | `int` | `titles.year` | مقدار خالی با قبلی پر می‌شود؛ مقدار عددی غیرخالی به‌روزرسانی می‌شود | سال متفاوت باعث شناسه جدا در شناسایی می‌شود | قبلی حفظ می‌شود |
| تاریخ انتشار | `release_dates` صفحه منبع / TMDB `site_published_at` | رشته تاریخ/متن | `clean_text` | `titles.release_dates` (JSON), `site_published_at` | فقط خالی‌ها پر می‌شوند | داده قبلی حفظ می‌شود | قبلی حفظ می‌شود |
| امتیاز IMDb | فقط شواهد IMDb در صفحه منبع (`_extract_imdb_rating`)؛ TMDB دیگر در `imdb_rating` ذخیره نمی‌شود | عدد متناهی با `0 < x <= 10`؛ مقدار متنی/خارج از بازه/NaN حذف می‌شود | `float` (جداکننده اعشار کاما پذیرفته می‌شود) | `titles.imdb_rating` | مقدار معتبر جدید به‌روزرسانی می‌کند؛ مقدار نامعتبر/خالی داده معتبر قبلی را پاک نمی‌کند | امتیاز TMDB در `meta_json.tmdb.rating` و رأی در `meta_json.tmdb.votes` ذخیره می‌شود و با IMDb اشتباه نمی‌شود | NULL می‌ماند یا قبلی حفظ می‌شود |
| امتیاز TMDB | `vote_average` پاسخ TMDB | عدد ۰..۱۰ (اعشار یک رقم) | `round(...,1)` | `titles.meta_json` → `tmdb.rating` | فقط در متادیتای TMDB نوشته می‌شود | هرگز جای `imdb_rating` را نمی‌گیرد | خالی/NULL |
| آرای TMDB | `vote_count` پاسخ TMDB | عدد صحیح | `int` | `titles.meta_json` → `tmdb.votes` | فقط متادیتای TMDB | جدا از `titles.votes` | خالی/NULL |
| رأی/امتیاز منبع | صفحه منبع (`votes`، `user_rating_pct`) | `votes` عدد صحیح ۰..۱۰^۱۲؛ `user_rating_pct` عدد ۰..۱۰۰؛ نامعتبر حذف | `int` / `float` | `titles.votes`, `titles.user_rating_pct` | مقدار معتبر جدید به‌روزرسانی؛ مقدار نامعتبر/خالی داده قبلی را حفظ می‌کند | رأی سایت‌های مختلف روی یک فیلد عمومی می‌نشیند (بدون تفکیک منبع در ستون) — محدودیت شناخته‌شده | قبلی حفظ می‌شود |
| نوع (فیلم/سریال) | صفحه منبع / TMDB | `movie` یا `series` | مقدار ثابت | `titles.type`, `media_type` | در ادغام نوع اثر موجود حفظ می‌شود | نوع متفاوت شناسه جدا می‌سازد (بازسازی/اقتباس) | پیش‌فرض `movie` |
| وضعیت مستند | ژانر/کلیدواژه/نشانه صفحه منبع + `metadata.derive_fields` | عدد ۰/۱ | `int` | `titles.is_documentary` | در ادغام `max` مقدار قبلی و جدید (رفرش ناقص نمی‌تواند ۱ را ۰ کند؛ اصلاح Phase 2) | شاهد مستند در هر منبع کافی است؛ اصلاح تاریخی فقط با `scripts/repair_documentary.py` | مقدار قبلی حفظ می‌شود |
| ژانرها | صفحه منبع / TMDB | حذف خالی و تکراری؛ نقشه انگلیسی→فارسی | `normalize_genres` + `unify_persian` | `titles.genres` (JSON), `genres_slug` | ادغام اجتماع مقادیر قبلی و جدید بدون تکرار؛ رفرش خالی قبلی را حفظ می‌کند | اجتماع ژانرها؛ تضاد حذف نمی‌شود | قبلی حفظ می‌شود |
| کشورهای تولید | صفحه منبع / TMDB `origin_country` | لیست اشیای `{fa, iso}` یا رشته؛ حذف تکراری | نرمال‌سازی `metadata` | `titles.countries` (JSON), `country_inferred` | فقط اگر لیست موجود خالی باشد پر می‌شود (`enrich_title`)؛ در `_persist_rows` لیست غیرخالی جدید جایگزین می‌شود | مقدار قبلی موجود در TMDB بازنویسی نمی‌شود؛ منبع دوم در ادغام می‌تواند جایگزین کند | قبلی حفظ می‌شود |
| زبان‌ها | صفحه منبع / TMDB | حذف تکراری | `metadata` | `titles.languages` (JSON) | مانند کشورها | مانند کشورها | قبلی حفظ می‌شود |
| کارگردان | صفحه منبع / TMDB credits | حذف خالی/تکراری | `unify_persian` | `titles.directors` (JSON) و `title_people` | ادغام بدون تکرار؛ TMDB فقط اگر هیچ بازیگری ثبت نشده باشد افراد را اضافه می‌کند | اجتماع مقادیر؛ تعارض حل نمی‌شود چون منبع معتبر واحدی وجود ندارد | قبلی حفظ می‌شود |
| نویسنده | صفحه منبع / TMDB credits | حذف خالی/تکراری | `unify_persian` | `titles.writers` (JSON) و `title_people` | مانند کارگردان | مانند کارگردان | قبلی حفظ می‌شود |
| بازیگران | صفحه منبع / TMDB credits | حذف خالی؛ ادغام افراد با `merge_people` | `person_name_norm`؛ یکسان‌سازی فارسی/عربی | `title_people` + `people` | در `_persist_rows` `link_people` ادغام می‌کند؛ TMDB فقط وقتی هیچ بازیگری نیست | افراد هم‌نام با alias/نرمال‌سازی ادغام؛ نقش‌های متفاوت حفظ می‌شوند | لیست قبلی حفظ می‌شود |
| مدت زمان | صفحه منبع / TMDB | عدد صحیح ۱..۱۰۰۰۰ دقیقه؛ نامعتبر حذف | `int` | `titles.runtime_min` | مقدار معتبر جدید به‌روزرسانی؛ خالی/نامعتبر قبلی را حفظ می‌کند | مقدار جدید غیرخالی جایگزین می‌شود (تعارض منبع تفکیک نمی‌شود) | قبلی حفظ می‌شود |
| تعداد فصل | صفحه منبع | عدد صحیح ≥۰ | `int` | `titles.latest_season` | فقط خالی پر می‌شود (`_persist_rows` فیلدهای خالی را از قبلی پر می‌کند) | مقدار غیرخالی جدید می‌تواند جایگزین شود؛ مقدار قبلی در `meta_json`/منابع باقی می‌ماند | قبلی حفظ می‌شود |
| تعداد قسمت | صفحه منبع | عدد صحیح ≥۰ | `int` | `titles.latest_episode` | مانند فصل | مانند فصل | قبلی حفظ می‌شود |
| خلاصه کوتاه/کامل | صفحه منبع / TMDB overview | حذف HTML و فاصله اضافه | `clean_text` + `unify_persian` | `titles.synopsis_short`, `synopsis_full`, `plot_fa` | رفرش خالی مقدار قبلی را حفظ می‌کند؛ مقدار غیرخالی جدید جایگزین می‌شود | متن منبع جدید غیرخالی جایگزین می‌شود؛ نسخه قبلی در `meta_json` می‌ماند (در `_persist_rows` کلیدهای قدیمی meta حفظ می‌شوند) | قبلی حفظ می‌شود |
| رده سنی | برچسب صفحه (`mpaa_rating`/`age_badge_site`) با `parse_age_rating`؛ ورود دستی | سیستم/کشور/raw/نرمال/حداقل سن/وضعیت | مقدار خام حفظ، نرمال جدا (`PG-13`, `18+`, `TV-PG`, `UNRATED`, `UNKNOWN`...) | `title_age_ratings` (شواهد هر منبع) و ستون‌های `titles.age_rating_*` | هر شاهد در جدول شواهد ثبت می‌شود؛ رده دستی هرگز بازنویسی نمی‌شود | تعارض با `age_rating_conflict=1` و حفظ همه شواهد؛ رده دستی اولویت دارد | `status=missing/unknown` صریح؛ هیچ رده‌ای ساخته نمی‌شود |
| هشدارهای محتوا | برچسب/page context منبع (`extract_content_warnings`) / ورودی دستی | دسته‌های مجاز، وضعیت `present/absent/unknown`، شدت `none/mild/moderate/severe/unknown` | `parse_warning_item` (فارسی/انگلیسی) | `content_warnings` (هر منبع ردیف جدا) | هر شاهد ثبت می‌شود؛ رفرش ناقص (`unknown`) داده معتبر را پاک نمی‌کند | وضعیت‌های متفاوت → `conflict=1`؛ `present` بر `absent` در نمای مؤثر اولویت دارد و شدت معتبر حفظ می‌شود؛ رکورد دستی اولویت دارد | `unknown` صریح؛ از ژانر استنتاج نمی‌شود |
| ارجاع منابع | URL صفحه منبع + پارسر | URL غیرخالی | canonical slug/parser version | `sources` | هر منبع/URL ردیف پایدار؛ تکرار همان ردیف را به‌روزرسانی می‌کند | چند منبع برای یک اثر مجاز و قابل ردیابی | بدون منبع، اثر یتیم می‌ماند (در E2E بررسی شد) |
| آخرین به‌روزرسانی موفق | زمان داخلی `utc_now()` | ISO UTC | ISO 8601 | `titles.updated_at`, `sources.last_seen`/`updated_at` | هر ذخیره موفق به‌روزرسانی می‌کند؛ خطای منبع تاریخ اثر را تغییر نمی‌دهد | — | — |

## 2) اولویت منابع و قواعد ادغام (Section 5)

هیچ منبعی اولویت جهانی ندارد. رفتار فعلی بر پایه شواهد فیلد است:

1. **شناسه‌ها (IMDb/TMDB):** فقط از خود منبع/فیلد رسمی؛ اگر دو منبع برای یک عنوان/سال شناسه IMDb متفاوت بدهند،
   اثر دوم با شناسه پایدار جدا ذخیره می‌شود و متادیتای دو اثر با هم ترکیب نمی‌شود.
2. **امتیاز IMDb:** فقط از شواهد IMDb؛ امتیاز `vote_average` تی‌ام‌دی‌بی در `meta_json.tmdb.rating` می‌رود
   (اصلاح Phase 2). رأی/امتیاز سایت در ستون‌های عمومی `votes`/`user_rating_pct` است.
3. **رده سنی:** شاهد هر منبع در `title_age_ratings` با `source_site` و `raw_value` نگه داشته می‌شود؛
   ورود دستی (`set_manual_age_rating`) بر همه شواهد خودکار اولویت دارد و بازنویسی نمی‌شود؛
   شواهد متفاوت حذف نمی‌شوند و `age_rating_conflict` علامت می‌خورد.
4. **هشدارها:** رکورد هر منبع جدا است؛ رکورد دستی بر خودکار اولویت دارد؛ `unknown` هرگز
   داده `present`/`absent` معتبر را پاک نمی‌کند؛ تضاد با `conflict` حفظ می‌شود.
5. **فیلدهای متنی/لیستی:** در رفرش incomplete مقدار خالی جای مقدار موجود را نمی‌گیرد؛
   لیست‌ها (ژانر، کارگردان، نویسنده، aka، استودیو، کشور، زبان) اجتماع بدون تکرار می‌شوند؛
   `title_en` موجود حفظ و اسم متفاوت در `aka` ثبت می‌شود؛ پرچم‌های حضور (`has_dub`، `is_documentary` و ...)
   با `max` حفظ می‌شوند؛ `type` و شناسه اثر ثابت می‌مانند.
6. **TMDB:** فقط فیلدهای خالی را پر می‌کند (عنوان، خلاصه، سال، مدت، شناسه‌ها، لیست‌های خالی، افراد اگر خالی،
   پوستر/بنر اگر تصویر سالمی وجود ندارد) و امتیاز خود را جدا نگه می‌دارد.
7. **محدودیت‌های شناخته‌شده:** ستون جدا برای «آرای IMDb» وجود ندارد (`votes` عمومی است)؛
   عنوان فارسی غیرخالی از منبع دوم می‌تواند جایگزین شود؛ تاریخ دقیق انتشار در `release_dates` متنی است؛
   تعداد فصل/قسمت از منابع مختلف در ستون‌های خلاصه ادغام می‌شود و منبع هر عدد جدا ثبت نمی‌شود؛
   برای رفع داده‌های تاریخی آلوده، اسکریپت‌های `audit_ratings.py`/`repair_ratings.py`/`repair_documentary.py`
   به‌صورت پیش‌فرض dry-run هستند و اجرای واقعی تصمیم کاربر است.

========== END FILE: METADATA_FIELD_MATRIX.md ==========

========== BEGIN FILE: qa\PRIMARY_COMPUTER_RECOVERY.md ==========

# بازیابی و بررسی وضعیت روی کامپیوتر اصلی — EXOBOX

تاریخ بررسی: ۲۰۲۶-۱۲-۲۰

## ۱. اعتبارسنجی محیط اجرا

| مورد | مقدار واقعی |
|---|---|
| نام میزبان | `Rayaneh_Komak` |
| سیستم‌عامل | Windows (`MINGW64_NT-10.0-26300`) |
| مسیر کاری فعلی | `G:\ExoBox\exobox apps 2\orgnizerbox` |
| نوع مسیر | دیسک فیزیکی محلی `G:` (UNC یا share نیست) |
| فضای دیسک G | ۹۳۶ گیگابایت کل، ۱۵۶ گیگابایت آزاد |
| پایتون | `Python 3.13.14` |
| مخزن Git | وجود ندارد (`fatal: not a git repository`) |
| Node.js | `v26.13.0` موجود |
| Rust/Cargo | نصب نیست (`cargo` و `rustc` پیدا نشدند) |
| ffmpeg/ffprobe | موجود در PATH (نسخه winget 9.0.2) |
| پروسه در حال اجرا | `cinematec-organizer.exe` (PID 13800)؛ اسکرپر متوقف (`state=stopped`) |

مسیر تاریخی لپ‌تاپ (`\\192.168.1.50\G\ExoBox\exobox apps 2\orgnizerbox`) دسترسی ندارد؛ همه کارها روی مسیر محلی `G:` انجام شد. هیچ مسیری در کد تولیدی هاردکد نشد.

## ۲. شواهد کارهای قبلی (لپ‌تاپ)

- `docs/qa/EXOBOX_PHASE_01_REPORT.md` (لپ‌تاپ، میزبان `DESKTOP-FANNLUQ`، کپی کاری در `Temp`) و `EXOBOX_PHASE_02_REPORT.md` موجود بودند. گزارش فاز ۱ قدیمی به `docs/qa/EXOBOX_PHASE_01_REPORT_LAPTOP_ARCHIVE.md` منتقل شد.
- فایل‌های فاز ۳ روی همین کامپیوتر وجود دارند (نوشته‌شده ۲۰۲۶-۱۲-۲۰ صبح): `test_phase3_regressions.py`، `test_phase3_e2e.py`، `scripts/bench_phase3.py`، `scripts/audit_duplicates.py`، تغییرات `store.py`/`runner.py`/`media_state.py`/`utils.py`. گزارش فاز ۳ در مخزن نبود.
- تغییر Rust فاز ۲ (`src-tauri/src/commands/local_assets.rs`، mtime ۲۰۲۶-۱۲-۱۹ ۲۱:۵۹) روی پروژه هست، اما چون `cargo`/`rustc` نصب نیست کامپایل و تست نشد.
- پروژه مخزن Git ندارد؛ بنابراین diff رسمی ممکن نیست و تغییرات با مقایسه فایل‌ها و تست‌ها بررسی شد.
- بکاپ‌های قبلی (`catalog_before_phase1_...` و `catalog_before_phase3_...`) هر دو SQLite معتبر با schema 3 و ۵ عنوان هستند؛ این‌ها فقط کپی پایگاه‌داده کوچک پروژه‌اند، نه کاتالوگ کامل.

**نتیجه:** تغییرات پایتون فازهای ۱ و ۲ و کارهای فاز ۳ به پروژه منتقل شده‌اند و با تست‌ها تأیید می‌شوند؛ تغییر Rust منتقل شده ولی تأیید بیلد ندارد.

## ۳. کاندیدهای پایگاه‌داده و هویت پایگاه‌داده واقعی

| مسیر | اندازه | mtime | اسکیما | محتوا | هدف / شواهد |
|---|---|---|---|---|---|
| `D:\DOWNBOX\data\catalog.sqlite3` (+ `-wal` 84MB) | ۴۱۶٬۷۸۰٬۲۸۸ بایت | ۲۰۲۶-۱۲-۱۹ ۱۸:۴۴ | ۴، اسکرپر ۱٫۱٫۳ | ۱۶٬۲۱۵ عنوان، ۲۲٬۵۳۲ منبع، ۲۳۰٬۵۵۵ لینک، ۲۱٬۵۷۹ نسخه، ۴۳٬۷۷۳ رسانه، ۱۳٬۸۵۹ تریلر، ۳۷٬۵۵۴ آیتم صف | **پایگاه‌داده تولیدی کاتالوگ**. `settings.json` مقدار `storage_dir` را `D:\DOWNBOX\data` گذاشته؛ `report.json`، `manifest.json`، `INTEGRATION.md` و `catalog_run.log` همین مسیر را `db` ثبت کرده‌اند. عدد ۱۶٬۲۱۵ عنوان دقیقاً با آمار تاریخی مطابقت دارد. |
| `D:\DOWNBOX\data\catalog.sqlite3.bak-20261219` | ۴۰۲٬۳۶۲٬۳۶۸ بایت | ۲۰۲۶-۱۲-۱۹ ۰۹:۲۹ | ۴، اسکرپر ۱٫۱٫۳ | جداول کاتالوگ؛ اسکیمای ۴ | بکاپ کاتالوگ تولیدی پیش از اجرای ۱۹ دسامبر |
| `C:\Users\HDDID\AppData\Roaming\com.cinematec.organizer\cinematec.db` | ۷۷٬۵۸۶٬۴۳۲ بایت | ۲۰۲۶-۱۲-۲۰ ۰۹:۰۷ | — | جداول `media_items`، `f2m_items`، `f2m_assets`، `actors`، `seasons`، `storage_drives` و … | پایگاه‌داده محلی خود برنامه دسکتاپ (کتابخانه/دانلود/صف)؛ جداول `titles`/`sources`/`links` کاتالوگ را ندارد و کاتالوگ کاتالوگ‌اسکرپر نیست |
| `catalog\catalog.sqlite3` (داخل پروژه) | ۲٬۶۴۶٬۰۱۶ بایت | ۲۰۲۶-۱۲-۱۶ ۱۹:۴۸ | ۳، اسکرپر ۱٫۱٫۰ | ۵ عنوان، ۴ منبع، ۱۶ لینک | باقی‌مانده اجراهای pilot قدیمی؛ پایگاه‌داده فعال برنامه نیست |
| `docs\qa\backups\catalog_before_phase1_...` و `..._phase3_...` | ۲٬۶۴۶٬۰۱۶ بایت | ۲۰۲۶-۱۲-۱۹ | ۳، اسکرپر ۱٫۱٫۰ | ۵ عنوان | بکاپ همان پایگاه‌داده pilot پروژه |

**ریشه اختلاف گزارش‌ها:** گزارش‌های قبلی روی لپ‌تاپ فقط `catalog\catalog.sqlite3` را دیده بودند چون درایو `D:` و پوشه AppData آن دستگاه وجود نداشت. روی کامپیوتر اصلی، پایگاه‌داده فعال و کامل همان `D:\DOWNBOX\data\catalog.sqlite3` است.

## ۴. وضعیت انتقال تغییرات

- انتقال‌یافته و تأییدشده با تست: اصلاحات پایتون فاز ۱، فاز ۲ و فاز ۳ (تست‌های رگرسیون همگی پاس می‌شوند).
- انتقال‌یافته بدون تأیید بیلد: تغییر فیلتر Family در `local_assets.rs` (Rust).
- ناقص/نیازمند توجه: پلاگین HexDL فقط در پوشه افزونه‌های AppData (`scrapers\hexdl_documentary (1).py`) نصب شده بود و نسخه‌ای از آن در پروژه نبود؛ اصلاحیه در `scripts/plugins/hexdl_documentary.py` ثبت و روی نسخه نصب‌شده هم اعمال شد (نسخه اصلی در `docs/qa/backups/hexdl_documentary_plugin_original_20261220.py`).
- پایگاه‌داده تولیدی در این مرحله تغییر نکرد؛ mtime فایل اصلی و WAL ثابت ماند.

## ۵. نکات باز

- آلودگی تاریخی `is_documentary` و امتیازها در پایگاه‌داده تولیدی فقط با dry-run بررسی شد و عمداً اعمال نشد.
- اسکیمای پایگاه‌داده تولیدی ۴ است و کد فعلی ۵ را پشتیبانی می‌کند؛ ارتقا در اولین باز شدن با کد جدید انجام می‌شود (بکاپ تهیه شده).
- بیلد Rust و تست بصری برنامه انجام نشد.

========== END FILE: PRIMARY_COMPUTER_RECOVERY.md ==========

========== BEGIN FILE: qa\REGRESSION_TESTS.md ==========

# تست‌های رگرسیون و نگاشت به باگ‌ها

شناسه‌ها به شکل `<فایل>::<تابع>` هستند. همه تست‌های زیر در اجرای فاز ۴
(`python -m pytest catalog_scraper/tests -q` → `216 passed in 24.76s`) پاس شده‌اند، مگر جایی که
«اجرا نشده» ذکر شده باشد.

## نگاشت باگ → تست

| باگ | تست(های) اصلی | فایل | نتیجه فعلی |
|---|---|---|---|
| EXO-BUG-0001 | `test_detail_basics`, `test_cast_dedupe`, `test_gateway_quality_mapping_and_1080_flag`, `test_zard_dexter_links_split_by_audio_and_season` | `test_zard_parse.py`, `test_phase1_regressions.py` | پاس (`VERIFIED`) |
| EXO-BUG-0002 | `test_non_documentary_page_is_not_marked_documentary`, `test_documentary_genre_marks_documentary`, `test_documentary_archive_url_marks_documentary`, `test_site_satisfaction_score_is_not_imdb_rating`, `test_explicit_imdb_label_is_accepted`, `test_out_of_range_imdb_value_is_rejected`, `test_non_title_page_is_rejected` | `test_phase1_hexdl_plugin.py` | پاس (`VERIFIED`) |
| EXO-BUG-0003 | `test_stats_reconcile_distinct_titles_and_sources`, `test_duplicate_source_associations_are_counted_as_rows_not_titles`, `test_orphan_source_is_reported_and_excluded_from_distinct_title_counts`, `test_stats_empty_database`, `test_stats_one_title_one_source` | `test_phase1_stats.py`, `test_phase1_regressions.py` | پاس (`VERIFIED`) |
| EXO-BUG-0004 | `test_http_200_cloudflare_challenge_raises_blocked`, `test_http_200_anubis_challenge_raises_blocked`, `test_http_200_cloudflare_challenge_is_not_accepted_as_content`, `test_http_200_anubis_challenge_is_not_accepted_as_content`, `test_http_403_challenge_page_is_blocked`, `test_http_451_is_geo_blocked_immediately` | `test_phase1_regressions.py`, `test_phase1_source_failures.py` | پاس (`VERIFIED`) |
| EXO-BUG-0005 | `test_migrates_v3_database_and_preserves_data`, `test_migrates_v4_database_and_preserves_data`, `test_newer_unsupported_schema_is_rejected_without_changes`, `test_failed_migration_rolls_back_and_can_retry` | `test_phase1_migration.py` | پاس (`VERIFIED`) |
| EXO-BUG-0006 | `test_f2m_parser_rating_requires_imdb_context`, `test_legacy_parser_ignores_generic_rating_classes` | `test_phase1_regressions.py` | پاس (`VERIFIED`) |
| EXO-BUG-0007 | `test_zard_nav_keyword_does_not_mark_documentary`, `test_plugin_documentary_uses_genres_not_page_text`, `test_site_menu_words_do_not_mark_title_as_animation` | `test_phase1_regressions.py`, `test_metadata_animation.py` | پاس (`VERIFIED`) |
| EXO-BUG-0008 | `test_invalid_numeric_fields_are_rejected_on_insert`, `test_invalid_refresh_never_replaces_valid_rating`, `test_valid_rating_boundaries_are_kept` | `test_phase2_metadata_quality.py` | پاس (`VERIFIED`) |
| EXO-BUG-0009 | `test_tmdb_score_is_not_mapped_to_imdb_rating` | `test_phase2_metadata_quality.py` | پاس (`VERIFIED`) |
| EXO-BUG-0010 | `test_empty_refresh_does_not_overwrite_and_repeat_is_stable`, `test_html_fragments_invalid_imdb_year_and_duplicates`, `test_title_refresh_queues_trailer_without_marking_ok` | `test_phase2_regressions.py` | پاس (`VERIFIED`) |
| EXO-BUG-0011 | `test_tiny_placeholder_image_is_rejected`, `test_invalid_artwork_is_rejected` | `test_phase2_metadata_quality.py`, `test_phase2_regressions.py` | پاس (`VERIFIED`) |
| EXO-BUG-0012 | `test_native_compress_keeps_720p_and_lowers_bitrate`, `test_native_fetch_trailer_keeps_720p_and_reduces_size`, `test_fetch_trailer_retry_keeps_resolution` | `test_phase2_native_media.py` | پاس (`VERIFIED` بومی) |
| EXO-BUG-0013 | `test_idempotent_ingestion_keeps_completeness` (در `test_phase3_extended.py`) | `test_phase3_extended.py` | پاس (`VERIFIED`) |
| EXO-BUG-0014 | `test_duplicate_audit_is_read_only_and_classifies_pairs` (و ممیزی واقعی تولید) | `test_phase3_regressions.py` | پاس (`VERIFIED`) |
| EXO-BUG-0015 | `test_media_states_version_identity_and_download_guards`, `test_locked_download_skips_valid_and_is_safe_on_failure`, `test_native_persistent_lock_blocks_replacement_until_release` | `test_phase3_regressions.py`, `test_phase2_native_media.py` | پاس (`VERIFIED`) |
| EXO-BUG-0016 (باز) | — (نیازمند تصمیم/اجرا روی کپی) | — | `OPEN/BLOCKED` |
| EXO-BUG-0017 (باز) | — | — | `OPEN` |
| EXO-BUG-0018 (باز) | `test_documentary_repair_dry_run_apply_backup_and_repeat`, `test_rating_repair_dry_run_apply_backup_and_repeat` (فقط صحت ابزار/اجرای ایزوله) | `test_phase1_repair_scripts.py` | ابزار `VERIFIED`؛ داده تولید اصلاح نشده (`OPEN/PLANNED`) |
| EXO-BUG-0019 (باز) | `test_audit_reports_consistency_problems_without_modifying_anything` و ممیزی تولید | `test_phase2_media_audit.py` | پاس؛ یافته‌های تولید `OPEN` |
| EXO-BUG-0020 (باز، امنیتی) | — | — | `OPEN` |
| EXO-BUG-0021 (باز) | — | — | `BLOCKED` |

## مجموعه‌های تست بر اساس فاز

### فاز ۱ (`test_phase1_*.py`) — ۴۱ تست
- `test_phase1_hexdl_plugin.py` (۹): مستند/IMDb/صفحه غیرعنوان در افزونه.
- `test_phase1_migration.py` (۴): مهاجرت v3/v4، رد نسخه جدیدتر، rollback.
- `test_phase1_regressions.py` (۱۰): آمار، Zard، مستند/ژانر، HTTP چالش‌ها، IMDb.
- `test_phase1_repair_scripts.py` (۲): dry-run/apply/backup/repeat.
- `test_phase1_source_failures.py` (۱۰): 200 معتبر/خالی/خراب، 4xx/403/451، retry محدود، timeout.
- `test_phase1_stats.py` (۶): آمار خالی/یک/چند منبع/یتیم/تکرار.

### فاز ۲ (`test_phase2_*.py`) — ۵۹ تست
- `test_phase2_metadata_quality.py` (۵): عدد نامعتبر، حفظ امتیاز معتبر، مرزها، TMDB، placeholder.
- `test_phase2_media_audit.py` (۵): ممیزی غیرمخرب/CLI/JSON/DB گمشده/ردیف‌های Store.
- `test_phase2_native_media.py` (۱۲): ویدیو واقعی/جعلی، تریلر معتبر/نامعتبر/طولانی، حفظ تریلر معتبر،
  پاک‌سازی موقت، ۷۲۰p و بیت‌ریت، retry، قفل دائمی/موقت.
- `test_phase2_regressions.py` (۳۵): رده‌های فیلم/سریال/فارسی/همه نظام‌ها/تعارض/دستی، هشدارها،
  رفرش خالی/تکرارپذیر، HTML نامعتبر، عدم اتصال سال اشتباه، رسانه/کش/قفل/اتمیک، اعتبارسنجی ویدیو،
  تریلر.
- `test_phase2_e2e.py` (۱) و `test_phase2_integration_dataset.py` (۱): E2E و مجموعه کنترل‌شده.

### فاز ۳ (`test_phase3_*.py`) — ۲۰ تست
- `test_phase3_regressions.py` (۱۱): هویت/remake/ID متعارض، persist اتمیک/rollback، ادغام dry-run،
  ممیزی تکراری فقط‌خواندنی، جست‌وجو/نرمال‌سازی/صفحه‌بندی، حالت‌های رسانه/قفل، redaction/خطا،
  451 فقط منبع، rate limit/خطای دائم.
- `test_phase3_extended.py` (۷): idempotency/completeness، جست‌وجوی پیشرفته/فیلترها، خروجی/گزارش،
  لاگ ساخت‌یافته، ذخیره‌سازی/خطاهای رسانه، هویت/ادغام تکمیلی.
- `test_phase3_e2e.py` (۱): E2E ۳۰ مرحله‌ای.
- `test_phase3_mission_scenario.py` (۱): ۳۲ مرحله با ffmpeg واقعی.

### تست‌های پایه/حوزه‌ای (قبل از فازها)
`test_auth.py`, `test_f2m_parse.py`, `test_guard.py`, `test_merge_catalog.py`,
`test_metadata_animation.py`, `test_parallel.py`, `test_plugins.py`, `test_store.py`,
`test_utils_match.py`, `test_zard_parse.py` (جمع ۵۳ تابع).

## تست‌های اجرا‌نشده/مشروط

- Rust: `src-tauri/src/backend_tests.rs` و تست‌های ماژول‌ها — `BLOCKED` (نبود cargo/rustc).
- UI/مرورگر/E2E واقعی — `NOT VERIFIED`.
- تست زنده منابع/TMDB — `NOT VERIFIED`.
- تست‌های بومی در محیط بدون ffmpeg/ویندوز skip می‌شوند؛ در رایانه اصلی اجرا شدند.

## دستورهای اجرا

```bash
python -m pytest catalog_scraper/tests -q
python -m pytest catalog_scraper/tests/test_phase3_regressions.py -q
python -m pytest catalog_scraper/tests/test_phase2_native_media.py -q
```

========== END FILE: REGRESSION_TESTS.md ==========

========== BEGIN FILE: qa\TEST_RESULTS.md ==========

# نتایج تست‌ها EXOBOX

این سند نتایج تاریخی و اجراهای واقعی را جدا ثبت می‌کند. تاریخ‌ها تاریخ محلی سیستم‌اند؛ ساعت/منطقه
زمانی فقط در لاگ‌ها/نام فایل‌ها ثبت شده است. «خط پایه» یعنی وضعیت پیش از اصلاحات فاز مربوط.

## ۱. مقایسه خط پایه‌ها و نتایج فعلی

| مرحله/میزبان | زمان اجرا | نتیجه | برچسب | شاهد |
|---|---|---|---|---|
| خط پایه تاریخی لپ‌تاپ (`DESKTOP-FANNLUQ`) | REPORTED | ۵۳ پاس / ۴ خطا | `REPORTED` (در رایانه اصلی بازتولید نشد) | `docs/qa/BASELINE_TEST_RESULTS.md`، گزارش‌های بایگانی لپ‌تاپ |
| خط پایه رایانه اصلی — پیش از فاز ۱ | ۲۰۲۶-۱۲-۲۰ | `133 passed, 3 failed in 26.56s` | `VERIFIED` | گزارش فاز ۱ |
| پس از فاز ۱ | ۲۰۲۶-۱۲-۲۰ | `170 passed in 14.25s` | `VERIFIED` | `docs/qa/EXOBOX_PHASE_01_REPORT.md` |
| خط پایه فاز ۲ (شروع فاز) | ۲۰۲۶-۱۲-۲۰ | `205 passed in 87.28s` | `VERIFIED` | `docs/qa/EXOBOX_PHASE_02_REPORT.md` |
| پس از فاز ۲/۳ (تست هدفمند) | ۲۰۲۶-۱۲-۲۰ | `28 passed in 9.32s` | `VERIFIED` | گزارش فاز ۳ |
| پس از فاز ۳ | ۲۰۲۶-۱۲-۲۰ | `216 passed in 24.01s` | `VERIFIED` | `docs/qa/phase3_full_tests.log` |
| اجرای مجدد فاز ۴ | ۲۰۲۶-۱۲-۲۰ | `216 passed in 24.76s` (exit 0) | `VERIFIED` | `docs/qa/phase4_full_tests.log` |

خطاهای خط پایه اولیه (۳ مورد) شامل `test_phase3_isolated_e2e_30_steps` (مشکل poster در تست) و
`test_zard_parse.py::test_detail_basics` و `test_cast_dedupe` بود (`REPORTED` در
`BASELINE_TEST_RESULTS.md`)؛ با اصلاحات پارسر/تست‌ها برطرف شدند. در خط پایه فاز ۱ نیز ۳ خطا
(شامل Zard/تست E2E) وجود داشت (`REPORTED` در گزارش فاز ۱).

## ۲. اجرای واقعی فاز ۴ (۲۰۲۶-۱۲-۲۰)

| بررسی | دستور | نتیجه | جزئیات |
|---|---|---|---|
| pytest کامل | `python -m pytest catalog_scraper/tests -q` | **216 passed in 24.76s**، exit 0 | `docs/qa/phase4_full_tests.log`؛ ۰ failed، ۰ skipped |
| TypeScript | `npx tsc --noEmit` | exit 0 (بدون خطا) | `docs/qa/phase4_tsc.log` |
| compileall | `python -m compileall -q catalog_scraper scripts/audit_duplicates.py scripts/bench_phase3.py` | exit 0 | اجرا در فاز ۴ |
| Rust build/test | — | `BLOCKED` | `cargo`/`rustc: command not found` |
| تست UI/مرورگر | — | `NOT VERIFIED` | اجرا نشد |
| تست زنده منابع | — | `NOT VERIFIED` | Zard از IP غیرایرانی 451؛ F2M/ورود تست نشد |
| اعتبارسنجی مستندات | `python scripts/validate_docs.py` | نتیجه در `DOCUMENTATION_AUDIT.md` | پس از ساخت همه اسناد اجرا شد |

محیط اجرای فاز ۴: Windows (Git Bash)، Python 3.13.14، Node v26.13.0، ffmpeg/ffprobe 9.0.2؛
وابستگی‌های پروژه از قبل نصب بودند و در فاز ۴ نصب/تغییر داده نشدند.

### تست‌های هدفمند/ویژه

- `test_phase2_native_media.py`: ۱۲ تابع (۱۹ مورد با parametrize/تست‌ها) شامل ffmpeg/ffprobe واقعی
  و قفل فایل ویندوز؛ در اجرای کامل و هدفمند پاس شدند.
- `test_phase3_mission_scenario.py`: ۱ تابع، سناریوی کامل ۳۲ مرحله‌ای با ffmpeg واقعی؛ در گزارش
  فاز ۳ پاس ۱۱٫۵۰s و در اجرای کامل فاز ۴ نیز در مجموعه ۲۱۶ پاس است.
- `test_phase3_e2e.py`: ۱ تابع E2E ۳۰ مرحله‌ای؛ در اجرای کامل پاس شد.
- `test_phase3_regressions.py` (۱۱ تابع) و `test_phase3_extended.py` (۷ تابع): پاس در مجموعه.
- `scripts/validate_docs.py`: نتایج در `DOCUMENTATION_AUDIT.md`.

## ۳. نتایج تاریخی/مشاهده‌شده در گزارش‌های فازها

- **فاز ۱:** رفع خطاهای Zard (`test_detail_basics`, `test_cast_dedupe`)؛ ۱۶ تست جدید/مرتبط؛
  اجرای نهایی ۱۷۰ پاس. تست‌های زنده/rust اجرا نشدند.
- **فاز ۲:** ۱۲ تابع تست بومی ffmpeg اضافه شد؛ خط پایه فاز ۲ ۲۰۵ پاس؛ ۶ تست جدید/تکمیلی؛
  Rust `looks_kids` بیلد نشد.
- **فاز ۳:** ۲۸ تست هدفمند (فاز ۲ بومی/رسانه + فاز ۳) در ۹٫۳۲s؛ کل ۲۱۶ پاس در ۲۴٫۰۱s.
- **شواهد ممیزی واقعی (نه pytest):**
  - ممیزی تکراری تولید: ۱۶٬۲۱۵ عنوان، ۱۷٬۷۶۸ کاندید، ۷۷ confirmed، ۱۴۸ high، ۳٬۹۵۰ ambiguous،
    ۸۵۷ conflicting، ۱۲٬۷۳۶ separate، ۲۹۱ گروه ID یکسان، FK=0، زمان ۵۸۷٫۰۸۶s
    (`phase3_duplicate_audit.json`).
  - snapshot تولید: ۷۲٫۴۹۵s (`phase3_production_snapshot.json`).
  - ممیزی رسانه: `phase2_production_media_audit.json`.
  - ممیزی امتیاز/مستند: `phase1_production_audit_summary.json`.
  - بنچمارک ۱۶k: `bench_phase3.json`.

## ۴. تست‌های ناموجود/اجرا‌نشده/مشروط

- **Rust/Tauri (`backend_tests.rs` و تست‌های فرمان‌ها):** کد وجود دارد؛ به‌دلیل نبود `cargo`/`rustc`
  اجرا نشده (`BLOCKED`). هیچ نتیجه‌ای برای آن‌ها ادعا نمی‌شود.
- **UI/مرورگر/E2E واقعی رابط:** اجرا نشده (`NOT VERIFIED`).
- **تست زنده F2M/Zard/HexDL/TMDB:** اجرا نشده (`NOT VERIFIED`/`BLOCKED`).
- **تست‌های بومی روی محیط بدون ffmpeg/غیرویندوز:** skip/ناسازگار؛ روی رایانه اصلی پاس شده‌اند.
- **تست تاریخی لپ‌تاپ:** قابل بازتولید نبود (`REPORTED`).

## ۵. قواعد گزارش آینده

هر اجرا باید دستور، نتیجه (پاس/خطا/اسکیپ)، زمان و لاگ/شاهد را ثبت کند. تست‌های skip شده نباید
به‌عنوان پاس گزارش شوند. برای تغییرات جدید، خط پایه قبل و نتیجه بعد را در همین فایل و
`BUG_REGISTER.md` به‌روزرسانی کنید.

========== END FILE: TEST_RESULTS.md ==========

========== BEGIN FILE: qa\TESTING_GUIDE.md ==========

# راهنمای تست EXOBOX

## دستورهای اصلی

```bash
# کل تست‌های پایتون (پیش‌فرض: ۲۱۶ مورد)
python -m pytest catalog_scraper/tests -q

# فقط یک فایل/تست
python -m pytest catalog_scraper/tests/test_phase3_regressions.py -q
python -m pytest catalog_scraper/tests/test_phase3_regressions.py::test_identity_merges_sources_and_stays_stable_on_repeated_import -q

# تست‌های بومی رسانه (نیازمند ffmpeg/ffprobe)
python -m pytest catalog_scraper/tests/test_phase2_native_media.py -q

# بررسی تایپ و لینت
npx tsc --noEmit
npm run lint

# سینتکس پایتون
python -m compileall -q catalog_scraper scripts/audit_duplicates.py scripts/bench_phase3.py

# اعتبارسنجی مستندات فاز ۴
python scripts/validate_docs.py
```

- Rust/Tauri (در محیط فعلی `BLOCKED` چون cargo/rustc نیست):
  `cargo test --manifest-path src-tauri/Cargo.toml` یا `cargo check --manifest-path src-tauri/Cargo.toml`
  و `npm run desktop:build`.
- هیچ تستی نباید به دیتابیس تولید اشاره کند؛ تست‌ها با `tmp_path`/tempdir و `Settings` موقت اجرا
  می‌شوند. برای اجرای دستی CLI، `CATALOG_DIR` و `STATE_DIR` را موقت ست کنید.

## محیط اجرا و وابستگی‌های تست

- Python 3.13.14؛ pytest موجود؛ ffmpeg/ffprobe 9.0.2 در PATH رایانه اصلی.
- تست‌های بومی در نبود ffmpeg/ffprobe skip می‌شوند؛ برخی تست‌ها به رفتار قفل فایل ویندوز وابسته‌اند.
- تست‌های شبکه‌ای با mock/سرور ساختگی/HTML fixture اجرا می‌شوند؛ **هیچ تست زنده‌ای به F2M/Zard/HexDL
  وصل نمی‌شود**. Zard از IP غیرایرانی 451 می‌دهد.
- تست UI/مرورگر و تست Rust اجرا نشده‌اند (`NOT VERIFIED`/`BLOCKED`).

## ساختار تست‌ها (`catalog_scraper/tests/`)

۲۶ فایل، ۱۷۳ تابع تست (با parametrize/زیرتست‌ها ۲۱۶ مورد):

| فایل | تعداد تابع | حوزه |
|---|---:|---|
| `test_auth.py` | 3 | فرم ورود/کپچا |
| `test_f2m_parse.py` | 7 | پارس F2M: لیست/جزئیات/فصل/کیفیت/متادیتا |
| `test_guard.py` | 5 | محافظ دانلود فیلم/تریلر/451 |
| `test_merge_catalog.py` | 1 | مرج کنترل‌شده کاتالوگ |
| `test_metadata_animation.py` | 6 | ژانر/انیمیشن/منو |
| `test_parallel.py` | 8 | صف/lease/خطا/TMDB/complete |
| `test_phase1_hexdl_plugin.py` | 9 | افزونه HexDL/IMDb/مستند/صفحه غیرعنوان |
| `test_phase1_migration.py` | 4 | مهاجرت/rollback/نسخه جدیدتر |
| `test_phase1_regressions.py` | 10 | رگرسیون‌های فاز ۱ |
| `test_phase1_repair_scripts.py` | 2 | dry-run/apply/backup اسکریپت‌های تعمیر |
| `test_phase1_source_failures.py` | 10 | خطاهای HTTP/چالش/451/retry |
| `test_phase1_stats.py` | 6 | آمار titles/sources/یتیم |
| `test_phase2_e2e.py` | 1 | E2E فاز ۲ |
| `test_phase2_integration_dataset.py` | 1 | مجموعه داده کنترل‌شده |
| `test_phase2_media_audit.py` | 5 | ممیزی رسانه غیرمخرب |
| `test_phase2_metadata_quality.py` | 5 | اعتبارسنجی عددی/TMDB/placeholder |
| `test_phase2_native_media.py` | 12 | رسانه بومی ffmpeg/قفل/تصویر |
| `test_phase2_regressions.py` | 35 | رده/هشدار/متن/رسانه/اتمیک |
| `test_phase3_e2e.py` | 1 | E2E ۳۰ مرحله‌ای |
| `test_phase3_extended.py` | 7 | جست‌وجو/هویت/لاگ/ایندکس |
| `test_phase3_mission_scenario.py` | 1 | سناریوی ۳۲ مرحله‌ای با ffmpeg واقعی |
| `test_phase3_regressions.py` | 11 | هویت/ادغام/ممیزی/جست‌وجو/حالت‌ها |
| `test_plugins.py` | 3 | افزونه YAML/Python/خطا |
| `test_store.py` | 9 | اسکیما/upsert/FTS/view/گپ‌ها |
| `test_utils_match.py` | 6 | نرمال‌سازی/نام فایل/تاریخ/کشور |
| `test_zard_parse.py` | 5 | پارس Zard/gateway/1080/cast |

## شناسه تست و افزودن تست جدید

- شناسه پیشنهادی در مستندات: `<file>::<function>` مثل
  `test_phase3_regressions.py::test_persist_is_atomic_and_rolls_back_on_failure`.
- برای هر باگ: تست رگرسیون در فایل فاز مربوط (`test_phaseN_regressions.py`) یا فایل حوزه‌ای اضافه
  کنید؛ در `BUG_REGISTER.md` شناسه و نتیجه قبل/بعد را ثبت کنید.
- fixtureها در `catalog_scraper/tests/fixtures/`؛ از نوشتن داده واقعی/حساس در fixture خودداری کنید.
- تست باید ایزوله، تکرارپذیر و بدون شبکه واقعی باشد؛ زمان/وابستگی سیستم را mock کنید (به‌جز تست‌های
  بومی که آگاهانه ffmpeg/ویندوز را می‌آزمایند).

## تفسیر خروجی و خطاهای رایج

- `passed`/`failed`/`skipped` را ثبت کنید؛ skip تست بومی در محیط بدون ffmpeg طبیعی است اما در
  رایانه اصلی باید اجرا شود.
- اگر تست `test_phase3_isolated_e2e_30_steps` از نظر poster شکست خورد، خطای واقعی fixture/رسانه را
  بررسی کنید (در خط پایه لپ‌تاپ همین رخ داده بود؛ روی رایانه اصلی پاس شد).
- اعتبارسنجی مستندات (`validate_docs.py`) بررسی می‌کند: وجود فایل‌های الزامی، لینک‌های نسبی، مسیرهای
  کد/فایل، `Class.func`/`Store.func`، جدول/ستون‌های اسکیمای ۵، شناسه تست‌ها، سازگاری باگ‌ها/وضعیت،
  بلوک‌های Mermaid، و نبود مقادیر حساس در مستندات.

========== END FILE: TESTING_GUIDE.md ==========

========== BEGIN FILE: README.md ==========

# مستندات دائمی EXOBOX (سینماتک مک)

این پوشه مرجع دائمی و مبتنی بر شواهد پروژه EXOBOX است. هدف آن است که یک توسعه‌دهنده یا عامل هوش مصنوعی
بتواند بدون دسترسی به گفت‌گوهای قبلی، پروژه را بفهمد، آزمایش کند و کار را ادامه دهد.

- تاریخ گردآوری: ۲۰۲۶-۱۲-۲۰
- مسیر پروژه روی رایانه اصلی: `G:\ExoBox\exobox apps 2\orgnizerbox`
- مخزن Git: وجود ندارد (`fatal: not a git repository`)؛ تاریخچه از گزارش‌های موجود و فایل‌های واقعی بازسازی شده است.
- خط پایه شواهد: کد فعلی، گزارش‌های `docs/qa/EXOBOX_PHASE_01_REPORT.md` تا `EXOBOX_PHASE_03_REPORT.md`،
  دیتابیس‌های فقط‌خواندنی، تست‌های اجراشده و خروجی‌های ترمینال.

## برچسب‌های شواهد

در همه مستندات از این برچسب‌ها استفاده می‌شود:

| برچسب | معنی |
|---|---|
| `VERIFIED` | با کد فعلی و تست/اجرای واقعی در همین پروژه تأیید شده است. |
| `PARTIALLY VERIFIED` | بخشی تأیید شده و بخشی (مثلاً Rust یا تست زنده) تأیید نشده است. |
| `REPORTED` | در گزارش یا مستند قبلی آمده و شاهد مستقیم اجرای مجدد در این گردآوری ثبت نشده است. |
| `INFERRED` | از کد یا شواهد غیرمستقیم نتیجه‌گیری شده است. |
| `NOT VERIFIED` | ادعا یا امکان آن بررسی نشده است. |
| `UNKNOWN` | شاهد کافی برای تعیین وضعیت وجود ندارد. |
| `FAILED` | اجرا/آزمون واقعی شکست خورده است. |
| `BLOCKED` | به دلیل محیط یا وابستگی بیرونی قابل اجرا نیست. |

## نقشه مستندات

### پروژه
- [نمای کلی پروژه](project/PROJECT_OVERVIEW.md)
- [تاریخچه پروژه](project/PROJECT_HISTORY.md)
- [نیازمندی‌های پروژه](project/PROJECT_REQUIREMENTS.md)
- [وضعیت فعلی پروژه](project/PROJECT_CURRENT_STATE.md)
- [نقشه راه](project/PROJECT_ROADMAP.md)

### معماری
- [معماری سیستم](architecture/SYSTEM_ARCHITECTURE.md)
- [ساختار پروژه](architecture/PROJECT_STRUCTURE.md)
- [مرجع ماژول‌ها](architecture/MODULE_REFERENCE.md)
- [جریان داده](architecture/DATA_FLOW.md)
- [وابستگی‌ها](architecture/DEPENDENCIES.md)
- [تصمیم‌های معماری](architecture/ARCHITECTURE_DECISIONS.md)

### پایگاه‌داده
- [نمای کلی پایگاه‌داده](database/DATABASE_OVERVIEW.md)
- [فرهنگ کامل اسکیما](database/DATABASE_SCHEMA.md)
- [روابط پایگاه‌داده](database/DATABASE_RELATIONSHIPS.md)
- [مهاجرت‌ها](database/DATABASE_MIGRATIONS.md)
- [آمار پایگاه‌داده](database/DATABASE_STATISTICS.md)
- [یکپارچگی پایگاه‌داده](database/DATABASE_INTEGRITY.md)
- [پشتیبان‌گیری و بازیابی](database/DATABASE_BACKUP_AND_RESTORE.md)

### اسکرپرها
- [معماری اسکرپر](scrapers/SCRAPER_ARCHITECTURE.md)
- [HexDL](scrapers/HEXDL.md)
- [Film2Media](scrapers/FILM2MEDIA.md)
- [ZardFilm](scrapers/ZARDFILM.md)
- [راهنمای افزودن منبع](scrapers/SOURCE_INTEGRATION_GUIDE.md)

### متادیتا
- [خط لوله متادیتا](metadata/METADATA_PIPELINE.md)
- [استخراج IMDb](metadata/IMDB_EXTRACTION.md)
- [رده‌بندی سنی](metadata/AGE_RATINGS.md)
- [هشدارهای محتوا](metadata/CONTENT_WARNINGS.md)
- [تشخیص مستند](metadata/DOCUMENTARY_CLASSIFICATION.md)

### رسانه
- [خط لوله رسانه](media/MEDIA_PIPELINE.md)
- [پوستر و بنر](media/POSTERS_AND_BANNERS.md)
- [پردازش تریلر](media/TRAILER_PROCESSING.md)
- [اعتبارسنجی رسانه](media/MEDIA_VALIDATION.md)
- [مدیریت دانلود](media/DOWNLOAD_MANAGEMENT.md)
- [مدیریت ذخیره‌سازی](media/STORAGE_MANAGEMENT.md)

### توسعه
- [راه‌اندازی توسعه](development/DEVELOPMENT_SETUP.md)
- [محیط ویندوز](development/WINDOWS_ENVIRONMENT.md)
- [پیکربندی](development/CONFIGURATION.md)
- [عیب‌یابی](development/TROUBLESHOOTING.md)

### کنترل کیفیت (QA)
- [راهنمای تست](qa/TESTING_GUIDE.md)
- [نتایج تست‌ها](qa/TEST_RESULTS.md)
- [ثبت باگ‌ها](qa/BUG_REGISTER.md)
- [تست‌های رگرسیون](qa/REGRESSION_TESTS.md)
- [مسائل شناخته‌شده](qa/KNOWN_ISSUES.md)
- [وضعیت فعلی EXOBOX](qa/EXOBOX_CURRENT_STATE.md)
- [صف وظایف خودکار](qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md)
- [گزارش ممیزی مستندات](qa/DOCUMENTATION_AUDIT.md)
- [گزارش فاز ۴](qa/EXOBOX_PHASE_04_REPORT.md)
- گزارش‌های تاریخی: [فاز ۱](qa/EXOBOX_PHASE_01_REPORT.md)، [فاز ۲](qa/EXOBOX_PHASE_02_REPORT.md)،
  [فاز ۳](qa/EXOBOX_PHASE_03_REPORT.md)
- شواهد تکمیلی: [خط پایه تست‌ها](qa/BASELINE_TEST_RESULTS.md)، [بازیابی رایانه اصلی](qa/PRIMARY_COMPUTER_RECOVERY.md)،
  [ماتریس متادیتا](qa/METADATA_FIELD_MATRIX.md)

### تاریخچه
- [تغییرات](history/CHANGELOG.md)
- [تاریخچه فایل‌ها](history/FILE_CHANGE_HISTORY.md)
- [تصمیم‌های مهندسی](history/ENGINEERING_DECISIONS.md)
- [تاریخچه نشست‌ها](history/SESSION_HISTORY.md)

### تحویل
- [تحویل به عامل هوش مصنوعی](handover/AI_HANDOVER.md) — **از این فایل شروع کنید**
- [تحویل به توسعه‌دهنده](handover/DEVELOPER_HANDOVER.md)
- [اقدام‌های بعدی](handover/NEXT_ACTIONS.md)
- [دستورالعمل ادامه کار](handover/RESUME_INSTRUCTIONS.md)

## قواعد دائمی مستندسازی

هر تغییر مهندسی آینده باید در همان کار این موارد را به‌روز کند:
`qa/BUG_REGISTER.md`، `history/CHANGELOG.md`، مستندات فنی مرتبط، `qa/TEST_RESULTS.md`،
`qa/EXOBOX_CURRENT_STATE.md`، `qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md` و `handover/NEXT_ACTIONS.md`.
اعتبارسنجی مستندات با `python scripts/validate_docs.py` انجام می‌شود؛ جزئیات در
[راهنمای تست](qa/TESTING_GUIDE.md) و [ممیزی مستندات](qa/DOCUMENTATION_AUDIT.md) است.

========== END FILE: README.md ==========

========== BEGIN FILE: scrapers\FILM2MEDIA.md ==========

# منبع Film2Media (f2m)

## هویت و پیکربندی (`VERIFIED` در `sites.yaml`)

| مورد | مقدار |
|---|---|
| کلید سایت | `f2m` |
| Base URL | `https://www.rayanvand.top` |
| Aliasها | دامنه‌های جایگزین در `sites.yaml`؛ `SiteConfig.canonical` آن‌ها را به base فعلی نگاشت می‌کند |
| ورود | لازم (`requires_login: true`)؛ `login_url: /profile/` |
| محدودیت شبکه | `requires_iran_ip: true` |
| کشف | sitemap/listing/page‌بندی (`sites.yaml`) |
| داده تولید | ۱۱٬۲۴۴ ردیف `sources` روی ۱۱٬۱۵۷ عنوان |

## احراز هویت و کپچا

- کلاس‌ها: `auth.LoginManager` (`ensure_login`, `session_is_valid`, `relogin_on_expiry`),
  `LoginForm`/`parse_login_form`, `CaptchaChallenge`, `CaptchaProvider`, `LocalProvider`,
  `FileCodeProvider` (کد امنیتی از فایل/کاربر)، `build_provider`.
- حالت‌ها: `captcha_mode` پیش‌فرض `local`؛ گزینه‌های دیگر طبق CLI/README (مرورگر/فایل/اعلان).
- کوکی‌ها در `state/cookies_*.json` ذخیره می‌شوند (حساس؛ در مستندات نقل نمی‌شود).
- **امنیت:** `config.py` و `.env.example` مقادیر پیش‌فرض شبیه اعتبارنامه واقعی دارند؛ مقادیر در
  مستندات تکرار نشده‌اند. چرخش اعتبارنامه و حذف مقادیر از سورس/توزیع توصیه می‌شود.
- تست زنده ورود/کپچا روی رایانه اصلی انجام نشد (`NOT VERIFIED`).

## پارس صفحه (`parsers/f2m.py`)

توابع (`VERIFIED` از AST): `parse_listing`, `parse_next_page`, `parse_detail`, `_field`,
`_external_id`, `_people_list`, `_parse_season_pages`, `parse_season_directory`, `_parse_download_box`.

- استخراج: عنوان فارسی/انگلیسی، سال، ژانر، کشور/زبان، IMDb، خلاصه، کارگردان/نویسنده، فصل‌ها،
  نسخه‌های دوبله/هاردساب، لینک‌ها، پوستر/بنر/تریلر/زیرنویس.
- کیفیت: `parse_quality`/`parse_qualities` در `parsers/common.py`؛ فقط ۴۸۰/۷۲۰ به `links` می‌رود و
  ۱۰۸۰ فقط `has_1080` را ست می‌کند.
- صدا: فقط `dubbed_dual`/`hardsub` طبق CHECK اسکیما.
- افراد: HTML F2M فهرست بازیگر/افراد ندارد (`SELECTORS.md`)؛ فقط فیلدهای متنی موجود ذخیره می‌شوند.
- IMDb: امتیاز/شناسه فقط با شواهد معتبر صفحه؛ مقدار نامعتبر حذف می‌شود.

## جریان داده

1. `discovery.seed` URLهای صفحه‌های f2m را در `items_state` می‌ریزد.
2. `Runner.fetch` با `HttpClient` و کوکی/ورود صفحه را می‌گیرد.
3. `f2m.parse_detail` نتیجه را می‌سازد (برای فصل‌ها `_parse_season_pages`/`parse_season_directory`).
4. `Runner._persist_rows` با `Store.find_title`/`_conflicting_ids` عنوان را تطبیق/ایجاد و منابع،
   نسخه‌ها، لینک‌ها، رسانه‌ها، زیرنویس‌ها و افراد را در یک تراکنش ذخیره می‌کند.
5. `Meta/age_rating` شواهد رده/هشدار را اضافه می‌کند؛ `pipeline.MediaWorkerContext` رسانه‌ها را
   پردازش می‌کند.

## خطاها و تست‌ها

- خطای ورود/کپچا: `LoginError`/`FatalLoginError`/`CaptchaAborted`.
- خطای HTTP: `HttpError`, `AuthExpired`, `Blocked`, `GeoBlocked`؛ 451 منبع را متوقف می‌کند.
- محافظ دانلود: `http.DownloadRefused` / `is_movie_download`.
- تست‌های موجود: تست‌های `test_guard.py`، تست‌های e2e/پارسر (فهرست کامل در
  [TEST_RESULTS.md](../qa/TEST_RESULTS.md) و [REGRESSION_TESTS.md](../qa/REGRESSION_TESTS.md)).
- `test_phase3_e2e.py` (۳۰ مرحله‌ای) و `test_phase3_mission_scenario.py` (۳۲ مرحله‌ای) مسیر کامل
  شامل ورود/کپچا/پارس/ذخیره/رسانه را با fixtureها/سرور ساختگی تأیید می‌کنند.

## محدودیت‌ها

- تست زنده روی IP غیرایرانی/بدون اعتبارنامه معتبر انجام نشد؛ سلکتورها بر اساس یافته‌های
  ۲۰۲۶-۱۲-۱۴ (`SELECTORS.md`) هستند و ممکن است سایت تغییر کرده باشد.
- تاریخچه قدیمی `scraper/film2media/` (UUIDv5، JSON) با موتور جدید یکسان نیست؛ برای ادامه کار
  فقط `catalog_scraper` مرجع است.
- در تولید، ۲۲۹ گروه منبع تکراری/موارد یتیم نیازمند بررسی/ادغام کنترل‌شده گزارش شده است.

========== END FILE: FILM2MEDIA.md ==========

========== BEGIN FILE: scrapers\HEXDL.md ==========

# منبع HexDL (افزونه واردات دستی)

## هویت و مسیر

- نوع: افزونه اسکرپر دستی (Python) در `scripts/plugins/hexdl_documentary.py`؛ نسخه نصب‌شده در
  AppData برنامه با نام `hexdl_documentary (1).py` قرار دارد (`REPORTED`/`VERIFIED` در بررسی فاز ۱).
- داده تولید: ۸۸ ردیف `sources` با `site='hexdl_doc'`؛ ۵۲ عنوان فقط از این منبع در اختلاف ۱۲۴
  نقش دارند (`VERIFIED` فاز ۱).
- نسخه اصلی افزونه قبل از اصلاح در `docs/qa/backups/` بکاپ شده است.

## مسئولیت‌ها و توابع

ماژول شامل `parse_detail`, `parse_listing`, `parse_next_page` و کمکی‌های `_extract_imdb_rating`,
`_get_downloads`, `_meta`, `_names`, `_extract_year`, `_extract_runtime`, `_labeled_info`,
`_people_from_cards` است (`VERIFIED` از AST کد).

- هدف: واردات دستی عناوین مستند از صفحات HexDL که در منابع اصلی نیستند.
- خروجی: نتیجه سازگار با خط لوله (`parse_detail`) شامل عنوان/سال/ژانر/خلاصه/امتیاز IMDb/دانلودها.

## اصلاح فاز ۱ (`VERIFIED` در dry-run و تست)

- **مشکل:** `is_documentary` همیشه ۰ ذخیره می‌شد (صفحه/افزونه پرچم مستند را ست نمی‌کرد) و
  استخراج IMDb rating ناقص بود.
- **اصلاح:** پرچم `is_documentary` در نتیجه افزونه/پارسر ست شد؛ استخراج IMDb rating از صفحه
  اصلاح شد؛ اعتبارسنجی صفحه‌های غیرعنوان اضافه شد.
- **اثر:** از ۷٬۰۴۸ اصلاح پیشنهادی مستند در ممیزی فاز ۱، بخشی مربوط به HexDL/منابع دیگر است؛
  اصلاح روی تولید اعمال نشد (dry-run). ۳۵ صفحه غیرعنوان HexDL شناسایی شد.
- **تست‌ها:** تست‌های اختصاصی فاز ۱ در `docs/qa/EXOBOX_PHASE_01_REPORT.md` گزارش شده‌اند؛ برای
  جزئیات فایل/تابع به [REGRESSION_TESTS.md](../qa/REGRESSION_TESTS.md) و لیست تست‌ها رجوع کنید.

## استخراج و قواعد

- فقط داده‌های موجود در صفحه؛ جنسیت/ژانر و پرچم مستند از شواهد صفحه/ژانر.
- صفحه غیرعنوان (لیست/آرشیو) نباید به عنوان تبدیل شود؛ ۳۵ مورد در تولید بازبینی لازم دارد.
- IMDb rating فقط با شناسه/مقدار معتبر؛ در غیر این صورت خالی (نه صفر).
- دانلود فیلم/قسمت ممنوع است؛ افزونه فقط متادیتا/لینک‌ها را برمی‌گرداند و رسانه‌ها از همان مسیر
  محافظت‌شده `media.py` عبور می‌کنند.

## نصب و استفاده

1. فایل افزونه در پوشه پلاگین‌های برنامه (`%APPDATA%\com.cinematec.organizer\scrapers\`) قرار گیرد.
2. بررسی بارگذاری: `python -m catalog_scraper plugins` (باید بدون خطا شناسایی شود).
3. واردات از طریق UI/دستور مربوط یا CLI با پلاگین انتخاب‌شده.
4. پیش از جایگزینی نسخه، از فایل فعلی بکاپ بگیرید.

## محدودیت‌ها (`NOT VERIFIED`/`UNKNOWN`)

- HTML واقعی HexDL در این محیط در دسترس نبود؛ تست‌ها با fixture مصنوعی/رفتار موجود انجام شده‌اند.
- دلیل وجود ۳۵ صفحه غیرعنوان و صحت ۵۲ عنوان فقط-HexDL نیازمند بازبینی داده تولید است.
- وابستگی به نسخه نصب‌شده در AppData (خارج از پروژه) ممکن است با کپی پروژه همگام نباشد.

========== END FILE: HEXDL.md ==========

========== BEGIN FILE: scrapers\SCRAPER_ARCHITECTURE.md ==========

# معماری اسکرپر EXOBOX

موتور اصلی در `catalog_scraper/` است (پایتون ۳.۱۳). اسکرپر قدیمی `scraper/film2media/` فقط تاریخی/دستی
است و مبنای مستندات این بخش نیست.

## نمودار گردش کار اسکرپر

```mermaid
flowchart TD
    A["CLI: catalog_scraper (run-all / pilot / incremental / refresh)"] --> B["config.Settings.from_env + sites.yaml"]
    B --> C{"preflight"}
    C --> D["discovery.seed برای هر سایت (sitemap/listing/صفحه‌بندی)"]
    D --> E[("items_state (site,url,status,lease)")]
    E --> F["Runner.fetch / pipeline worker هر منبع"]
    F --> G["auth.ensure_login (f2m در صورت نیاز؛ کپچا/کوکی)"]
    G --> H["http.HttpClient.get/detail"]
    H --> I{"پاسخ معتبر؟"}
    I -->|"451 GeoBlocked"| J["توقف فقط همان منبع"]
    I -->|"خطای موقت 429/5xx/timeout"| K["requeue تا max_item_attempts + errors"]
    I -->|"خطای دائم/صفحه نامعتبر"| L["failed + errors"]
    I -->|"بله"| M["parsers: f2m.parse_detail / zard.parse_detail / plugin.parse_detail"]
    M --> N["metadata.enrich_result + age_rating"]
    N --> O["Runner._persist_rows → Store.transaction"]
    O --> P["titles / sources / versions / links / assets / trailers / subtitles / people"]
    P --> Q["صف رسانه (pending) + TMDB enrich_title"]
    Q --> R["MediaWorker: تصویر/تریلر (media.py + integrity.py)"]
    R --> S["mark_items parsed/duplicate + به‌روزرسانی شمارنده"]
    S --> T["export: catalog.jsonl، manifest.json، report.json، INTEGRATION.md"]
```

## اجزای کلیدی (توابع واقعی)

| مرحله | ماژول/تابع | توضیح |
|---|---|---|
| پیکربندی | `config.Settings.from_env`, `SiteConfig.canonical` | بارگذاری `.env`/`sites.yaml`/CLI |
| کشف | `discovery.seed`, `discovery.preflight`, `discovery.parse_counters` | sitemap/لیستینگ/فیلتر regex/شمارنده |
| HTTP | `http.HttpClient.get`, `.download`, `.probe`, `is_movie_download` | تأخیر/retry/کپچا/بلاک/محافظ فیلم |
| ورود | `auth.LoginManager.ensure_login`, `LocalProvider`, `FileCodeProvider` | F2M؛ کپچا محلی/فایل/مرورگر/اعلان |
| پارس | `parsers.f2m.parse_detail`, `parsers.zard.parse_detail`, افزونه‌ها | استخراج ساخت‌یافته از HTML |
| متادیتا | `metadata.enrich_result`, `metadata.derive_fields`, `age_rating.parse_age_rating` | ژانر/پرچم/رده/هشدار |
| ذخیره | `store.Store.upsert_title`, `_persist_rows` (در Runner) | تراکنش، هویت/ادغام، ضد تکرار |
| صف | `store.Store.queue_urls`, `claim_urls`, `mark_items`, `dequeue_expired_leases` | وضعیت پایدار و lease |
| موازی | `pipeline.run_parallel`, `MediaWorkerContext`, `_tmdb_worker` | worker هر منبع + pool رسانه + TMDB |
| خطا | `http.classify_error`, `store.record_error`, `store.resolve_error` | جدول `errors` + لاگ ساخت‌یافته |
| گزارش | `qa.build_report`, `matchdoc.write_integration_md`, `store.export_manifest` | خروجی وضعیت/پوشش |

## قواعد عملیاتی

- هر سایت worker مستقل دارد؛ `GeoBlocked`/`Blocked` فقط همان منبع را متوقف می‌کند
  (`test_451_pauses_only_affected_source_and_other_source_continues`).
- ورود مجدد و کوکی‌ها در `state/` نگه‌داری می‌شوند؛ کوکی حساس است و در مستندات نقل نمی‌شود.
- محدودیت‌ها: `fetch_batch=100`, `max_item_attempts=3`, `lease_seconds=900`, تأخیر
  `1.2–2.8s`، `timeout=40s`، `max_retries=4` (پیش‌فرض‌های `Settings`).
- کارهای رسانه فقط برای URLهای مجاز است؛ `http.DownloadRefused` مانع دانلود فیلم/قسمت می‌شود.
- تکرارپذیری: ورود مجدد همان آیتم idempotent است؛ پاسخ ناقص داده معتبر را پاک نمی‌کند و
  `completeness` با max حفظ می‌شود (`test_idempotent_ingestion_keeps_completeness`).
- حالت `--metadata-only` رسانه دانلود نمی‌کند؛ حالت `continuous` چرخه را تکرار می‌کند.
- متن‌های ذخیره‌شده در `titles` و `sources` از URL کانونیکال و `stable_id` استفاده می‌کنند.

## منابع پشتیبانی‌شده (فعلی)

1. **Film2Media**: `sites.yaml` کلید `f2m`، نیازمند ورود و IP ایران. جزئیات: [FILM2MEDIA.md](FILM2MEDIA.md).
2. **ZardFilm**: کلید `zard`، بدون ورود، نیازمند IP ایران. جزئیات: [ZARDFILM.md](ZARDFILM.md).
3. **افزونه HexDL**: بارگذاری دستی از AppData یا `scripts/plugins/`. جزئیات: [HEXDL.md](HEXDL.md).
4. **افزونه‌های عمومی**: Python/YAML/JSON طبق [SOURCE_INTEGRATION_GUIDE.md](SOURCE_INTEGRATION_GUIDE.md).

## خطاها و محدودیت‌ها

- تست‌های زنده F2M/Zard/HexDL روی IP فعلی انجام نشد (`NOT VERIFIED`/`BLOCKED`).
- محافظ فیلم بر اساس URL/Content-Type/حجم است؛ لایه‌های دیگر (مثلاً دانلود مستقیم کاربر) خارج از
  این موتور است.
- `pipeline` از چند اتصال SQLite/WAL استفاده می‌کند؛ هر worker باید خطاهای قفل را retry کند
  (`_upsert_with_retry`).
- الگوریتم‌های حذف تکرار مبتنی بر قاعده‌اند و در موارد مبهم به `review_queue`/صف بازبینی متکی‌اند.

========== END FILE: SCRAPER_ARCHITECTURE.md ==========

========== BEGIN FILE: scrapers\SOURCE_INTEGRATION_GUIDE.md ==========

# راهنمای افزودن منبع جدید (Source Integration Guide)

مرجع اصلی: `catalog_scraper/SCRAPER_PLUGIN_GUIDE.md` (موجود در پروژه) و `catalog_scraper/plugins.py`.
افزونه‌ها از پوشه پلاگین‌های `Settings` (و `scripts/plugins/` در پروژه) بارگذاری می‌شوند.

## انواع افزونه

`plugins.load_plugins` فرمت‌های `.py`، `.yaml`، `.yml` و `.json` را می‌پذیرد:

1. **اعلانی (Declarative)**: YAML/JSON با متادیتای سایت و قواعد استخراج (با `_build_declarative_parser`،
   `_site_config_from_meta`, `_extract`, `_apply_regex`).
2. **Python**: فایل `.py` با توابع `parse_detail`, در صورت نیاز `parse_listing` و `parse_next_page`
   که یک `LoadedPlugin` می‌سازد (`_load_python`, `_validate_meta`).

## گام‌های افزودن منبع

1. **تعریف سایت**: در `sites.yaml` (یا متادیتای افزونه) کلید یکتا، `base_url`، دامنه‌های alias،
   `requires_login`/`requires_iran_ip`، `login_url`/`profile_url`، `listing_pages`/`sitemap_url`،
   الگوهای `item_path_regex`/`skip_path_regex`، صفحه‌بندی و `gateway_quality` را مشخص کنید.
2. **پارسر**: در `catalog_scraper/parsers/<site>.py` یا افزونه Python، تابع `parse_detail(html, url, ...)`
   را پیاده کنید و خروجی سازگار با `Runner._persist_rows` برگردانید: `title_fa`, `title_en`, `year`,
   `type`, `genres`, `countries`, `languages`, `imdb_id`, `imdb_rating`, `story`, `versions`,
   `links`, `assets`, `trailers`, `subtitles`, `cast`/`crew` (کلیدهای واقعی را از
   `parsers/f2m.py`/`zard.py` و تست‌ها تأیید کنید).
3. **قواعد محصول**: کیفیت فقط ۴۸۰/۷۲۰ به `links`؛ ۱۰۸۰ فقط `has_1080`؛ صدا فقط `dubbed_dual`/
   `hardsub`؛ هیچ دانلود فیلم/قسمت؛ مسیر رسانه نسبی؛ متادیتای خالی داده معتبر را پاک نکند.
4. **ثبت/اعتبارسنجی**: `python -m catalog_scraper plugins` (خروجی `OK`/`ERROR`)؛ افزونه نامعتبر
   باید پیام روشن بدهد و بارگذاری منابع دیگر را متوقف نکند.
5. **تست**: fixture HTML و تست‌های `test_plugins.py` و تست E2E؛ حداقل تست‌های:
   - پارس صفحه معتبر/ناقص/غیرعنوان؛
   - کیفیت/نسخه/لینک؛
   - عدم ذخیره لینک ۱۰۸۰؛
   - خطای 451 منبع فقط خودش را متوقف کند؛
   - idempotent بودن ورود مجدد.
6. **اعتبارنامه‌ها**: هرگز مقدار واقعی را در کد/مستند/تست ننویسید؛ از متغیر محیطی/فایل `state/`
   استفاده کنید و مقادیر نمونه را در `.env.example` به‌صورت placeholder بگذارید.
7. **مستندسازی**: یک فایل `docs/scrapers/<NAME>.md` با ساختار `HEXDL.md`/`FILM2MEDIA.md` بسازید و
   در `docs/README.md` و `docs/qa/EXOBOX_AUTONOMOUS_TASK_QUEUE.md` ثبت کنید.

## قرارداد خطا و صف

- خطاهای موقت (`http.classify_error`: timeout/429/5xx) → `requeue` تا `max_item_attempts`.
- `Blocked`/`GeoBlocked` → توقف همان منبع تا رفع؛ `AuthExpired` → `ensure_login` مجدد.
- هر خطا در `errors` با `stage`/`site`/`url`/`message`/`kind`/`status` ثبت شود؛ پیام نباید کوکی/
  گذرواژه داشته باشد.
- `Runner._duplicate_of_other_site` و `Store.find_title` از ورود دوباره عنوان در منبع دوم جلوگیری
  می‌کنند؛ شواهد متعارض به `review_queue` می‌رود.

## ضدالگوها

- استفاده از انتخابگرهای شکننده بدون `parse_health`؛ ذخیره مقدار صفر برای امتیاز ناموجود؛ نسبت دادن
  امتیاز سایت به `imdb_rating`؛ نوشتن مستقیم SQL بدون `Store`؛ حذف خودکار داده در صورت خطا؛
  ذخیره URL با alias غیرکانونیکال (از `SiteConfig.canonical`/`normalize_url` استفاده کنید).

## تست‌های مرتبط

`test_plugins.py` (بارگذاری/اعتبارسنجی/پارس اعلانی)، `test_guard.py`، `test_phase3_e2e.py`،
`test_phase3_mission_scenario.py` و تست‌های `test_451*`. فهرست کامل در
[TESTING_GUIDE.md](../qa/TESTING_GUIDE.md).

========== END FILE: SOURCE_INTEGRATION_GUIDE.md ==========

========== BEGIN FILE: scrapers\ZARDFILM.md ==========

# منبع ZardFilm (zard)

## هویت و پیکربندی (`VERIFIED` در `sites.yaml`)

| مورد | مقدار |
|---|---|
| کلید سایت | `zard` |
| Base URL | `https://zardfilm.in` |
| ورود | لازم نیست (`requires_login: false`) |
| محدودیت شبکه | `requires_iran_ip: true` |
| کشف | sitemap/صفحه‌بندی؛ `zard.sitemap_url` طبق config |
| کیفیت gateway | `gateway_quality`: `4=720`, `3=480`, `5=1080` |
| داده تولید | ۱۰٬۱۱۵ ردیف `sources` روی ۹٬۹۲۸ عنوان |

## ساختار صفحه و پارسر (`parsers/zard.py`)

توابع (`VERIFIED` از AST): `parse_listing`, `parse_next_page`, `parse_detail`, `_collect_links`,
`_group_versions`, `_player_payload`, `_split_person`, `_crew`, `_dedupe_people`,
`_value_after`, `_money`, `_external_id`.

- ساختار سلکتورها در `SELECTORS.md` (۲۰۲۶-۱۲-۱۴): کلاس‌های `.zh`/`.zn` و برچسب‌های متنی.
- اصلاح فاز ۱: پارسر به ساختار واقعی `.zn-*` و خطوط برچسب‌دار (مثل «کارگردان»، «بازیگران»،
  «خلاصه داستان») مقاوم شد؛ تست‌های `test_zard_parse.py::test_detail_basics` و
  `test_cast_dedupe` (در خط پایه قبلی شکست خورده بودند) اصلاح شدند.
- فصل/قسمت و نسخه‌ها: `_collect_links` و `_group_versions` لینک‌ها را بر اساس کیفیت/gateway و
  فصل/قسمت گروه می‌کنند؛ فقط کیفیت‌های ۴۸۰/۷۲۰ ذخیره می‌شوند و ۱۰۸۰ فقط `has_1080`.
- افراد: `_split_person`, `_crew`, `_dedupe_people` از برچسب‌های صفحه؛ افراد تکراری ادغام می‌شوند.
- متادیتا: خلاصه، سال، ژانر، کشور، زبان، IMDb (در صورت وجود)، کارگردان/بازیگران، پوستر/بنر/تریلر.
- واژه‌های منو/فوتر نباید به ژانر/کشور تبدیل شوند؛ `metadata.derive_fields` و
  `extract_genres_from_text` فقط از ابتدای برچسب/شواهد مشخص استفاده می‌کنند.

## دسترسی و خطاها

- Zard از IP غیرایرانی **HTTP 451** برمی‌گرداند؛ `HttpClient`/`pipeline` این وضعیت را به
  `GeoBlocked` تبدیل و فقط worker همین منبع را متوقف می‌کند. تست:
  `test_451_pauses_only_affected_source_and_other_source_continues`.
- تست زنده روی IP ایران انجام نشد (`NOT VERIFIED`؛ محدودیت جغرافیایی محیط).
- `parse_health`/`qa.check_parse_health` سلامت پارس را پایش می‌کند تا خرابی ساختار صفحه به
  «صفر داده» تبدیل نشود.
- تست‌های موجود: `test_zard_parse.py`؛ fixtureها در `catalog_scraper/tests/fixtures/` (شامل
  نمونه‌های HTML Zard؛ یک fixture نسخه ۶۶/۹۹ با ۱۰۸۰ نیز در گزارش فاز ۱ ذکر شده است).

## یافته تاریخی Dexter

در گزارش فاز ۱/لپ‌تاپ یک اختلاف («Dexter 68 در برابر 99») ثبت شده بود که با fixture فعلی
بازتولید نشد (`REPORTED`/`NOT REPRODUCED`)؛ علت دقیق `UNKNOWN` و نیازمند داده زنده است.
جزئیات در [EXOBOX_PHASE_01_REPORT.md](../qa/EXOBOX_PHASE_01_REPORT.md).

## محدودیت‌ها

- بدون IP ایران تست زنده ممکن نیست؛ تغییرات سایت می‌تواند سلکتورها را بشکند.
- ۱۰۸۰ در لینک ذخیره نمی‌شود (سیاست محصول) و فقط پرچم می‌ماند.
- برخی صفحات Zard فاقد IMDb/داستان کامل هستند؛ `completeness`/گزارش پوشش این نقص‌ها را نشان می‌دهد.

========== END FILE: ZARDFILM.md ==========
