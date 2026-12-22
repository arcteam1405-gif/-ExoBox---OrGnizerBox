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
> برای تفکیک بررسی کد، آزمون و اجرا [گزارش تحویل](../qa/EXOBOX_FINAL_ENGINEERING_REPORT.md) را بخوانید.

## اجزای اجرایی

| جزء | مسیر | ورودی/خروجی | وضعیت |
|---|---|---|---|
| رابط کاربری | `src/` (React/Vite) | تعامل کاربر با فرمان‌های Tauri | `PARTIALLY VERIFIED` (`tsc` پاس؛ تست UI نشده) |
| بک‌اند دسکتاپ | `src-tauri/src/` | `#[tauri::command]`ها، SQLite/SQLx، فایل/درایو | `PARTIALLY VERIFIED` (پوشش آزمون محدود به سناریوهای ثبت‌شده) |
| موتور کاتالوگ | `catalog_scraper/` | CLI/کتابخانه؛ SQLite + فایل‌های رسانه + JSON/گزارش | `VERIFIED` در تست‌های ایزوله |
| اسکریپت‌های عملیاتی | `scripts/` | ممیزی/تعمیر/بنچمارک/مرج/کشف | `VERIFIED` در تست‌های مرتبط؛ dry-run روی تولید |
| اسکرپر قدیمی | `scraper/film2media/` | فقط دستی/قدیمی (طبق `ARCHITECTURE.md`) | `REPORTED`؛ موتور اصلی `catalog_scraper` است |
| افزونه مرورگر | `extension/` | پل مرورگر/فرمان‌های extension | `NOT VERIFIED` در این فازها |
| نصب‌کننده | `installer/`, `src-tauri/tauri.conf.json` | نصب ویندوز | [نتیجهٔ ساخت](../qa/EXOBOX_FINAL_ENGINEERING_REPORT.md) |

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

- بررسی تعاملی نصب و عملکرد در WebView2 روی پروفایل ایزوله.
- تست تعاملی UI مدیریتی و اتصال کامل `search_titles` پیشرفته به UI (`NOT VERIFIED`).
- موتور دانلود جدید و توزیع چند-هاردی کاتالوگ (`DEFERRED`).
- مهاجرت تولید به اسکیمای ۵ و تعمیر داده تاریخی (`PLANNED`، نیازمند تأیید).
