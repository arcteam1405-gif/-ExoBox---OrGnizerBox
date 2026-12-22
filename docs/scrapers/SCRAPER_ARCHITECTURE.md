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
  `completeness` با max حفظ می‌شود (`test_idempotent_ingestion_three_runs_with_updates_and_rollback`).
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
