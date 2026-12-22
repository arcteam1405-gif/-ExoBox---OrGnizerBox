# معماری بک‌اند دسکتاپ «سینماتک مک» با Tauri v2 و Rust

> این سند طراحی اولیه و مرجع معماری است. وضعیت پیاده‌سازی‌شده، فرمان‌های فعلی، جداول
> کامل و تغییرات بعدی در [DESKTOP.md](./DESKTOP.md) (به‌ویژه بخش‌های ۶، ۷، ۱۱، ۱۷ و ۱۸)
> و [ARCHITECTURE.md](./ARCHITECTURE.md) آمده است.

این سند ساختار فنی نسخه دسکتاپ مستقیم روی سیستم‌عامل (macOS / Windows / Linux) را با استفاده از **Tauri v2** و **Rust** شرح می‌دهد؛ به‌طوری‌که رابط کاربری React فعلی بدون تغییر ظاهری به سیستم فایل واقعی، هاردهای متعدد، اسکن پوشه سریال‌ها و انتقال اتمیک فایل‌های حجیم متصل شود.

---

## ۱. نمای کلی معماری (System Architecture)

```text
┌──────────────────────────────────────────────────────────────────────┐
│                    Frontend (React + TypeScript + Vite)              │
│  Library Grid │ Incomplete Organizer │ Actors Directory │ Drives UI  │
└───────────────┬──────────────────────────────────┬───────────────────┘
                │ invoke("command", args)          │ listen("transfer-progress")
┌───────────────▼──────────────────────────────────▼───────────────────┐
│                     Tauri v2 Core (src-tauri/src)                    │
│                                                                      │
│  ┌──────────────────┐  ┌─────────────────────┐  ┌─────────────────┐  │
│  │  Media Scanner   │  │ Multi-Drive Router  │  │  HTML & TMDB    │  │
│  │ (jwalk + regex)  │  │  & Atomic Mover     │  │ (scraper/reqwest│  │
│  └────────┬─────────┘  └──────────┬──────────┘  └────────┬────────┘  │
│           │                       │                      │           │
│  ┌────────▼───────────────────────▼──────────────────────▼────────┐  │
│  │         Persistence Layer (SQLite via sqlx + WAL Mode)         │  │
│  └────────────────────────────────────────────────────────────────┘  │
└──────────────────────────────────────────────────────────────────────┘
                                    │
          ┌─────────────────────────┼─────────────────────────┐
          ▼                         ▼                         ▼
   [Drive D: Movies]      [Drive E: Series/Anim]     [External USB HDD]
```

---

## ۲. ساختار پوشه‌های پروژه دسکتاپ (`src-tauri/`)

```text
src-tauri/
├── Cargo.toml
├── tauri.conf.json
├── capabilities/
│   └── default.json          # مجوزهای dialog، fs، shell
└── src/
    ├── main.rs               # نقطه ورود باینری
    ├── lib.rs                # ثبت Stateها، پلاگین‌ها و Commandها
    ├── db/
    │   ├── mod.rs            # راه‌اندازی SQLite Pool، WAL و اجرای Migrationها
    │   └── migrations/
    │       ├── 001_init.sql        # جداول آثار، فصل‌ها، بازیگران، هاردها و الگوهای سایت
    │       └── 002_film2media.sql  # جداول کاتالوگ: f2m_items، f2m_assets، f2m_runs
    ├── commands/
    │   ├── media.rs          # CRUD آرشیو و جستجوی فیلترشده
    │   ├── scanner.rs        # اسکن فایل فیلم و پوشه سریال (زیرپوشه = فصل)
    │   ├── drives.rs         # شناسایی هاردهای سیستم (sysinfo) و محاسبه مسیر
    │   ├── mover.rs          # جابجایی واقعی بین هاردها با گزارش پیشرفت
    │   ├── actors.rs         # مدیریت پروفایل بازیگران، ترتیب و فیلتر فیلموگرافی
    │   ├── html_parser.rs    # استخراج داده از HTML ذخیره‌شده با CSS Selector
    │   ├── tmdb.rs           # کلاینت امن TMDB (فیلم، سریال و بازیگر)
    │   ├── settings.rs، site_profiles.rs، snapshot.rs، inbox.rs، files.rs
    │   ├── proxy.rs، trailers.rs، playback.rs، local_assets.rs، enrichment.rs
    │   ├── background.rs، extension_bridge.rs
    │   ├── film2media.rs     # پل اسکرپر قدیمی f2m، کپچا و ورود JSON به SQLite
    │   ├── catalog.rs        # موتور کاتالوگ کامل دو سایت: run/status/sync
    │   └── mod.rs            # ثبت ماژول‌ها
    └── models.rs             # Structهای مشترک Serde سازگار با TypeScript
```

---

## ۳. وابستگی‌های کلیدی (`Cargo.toml`)

```toml
[package]
name = "cinemamac-organizer"
version = "1.0.0"
edition = "2021"

[dependencies]
tauri = { version = "2.2", features = ["protocol-asset"] }
tauri-plugin-dialog = "2.2"
tauri-plugin-fs = "2.2"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
tokio = { version = "1", features = ["full"] }
sqlx = { version = "0.8", features = ["runtime-tokio", "sqlite", "macros"] }
jwalk = "0.8"             # اسکن موازی و بسیار سریع درخت پوشه‌ها
scraper = "0.21"          # پارس HTML با CSS Selectorهای آموزش‌داده‌شده
reqwest = { version = "0.12", features = ["json", "rustls-tls"] }
sysinfo = "0.33"          # خواندن لیست درایوها، ظرفیت کل و فضای آزاد واقعی
regex = "1.11"            # تمیزکاری نام فایل و تشخیص شماره فصل (S01 / فصل ۱)
sha2 = "0.10"             # راستی‌آزمایی اختیاری فایل پس از انتقال بین دو هارد
thiserror = "2.0"
```

---

## ۴. مدل داده‌ها و اسکیما SQLite (`001_init.sql`)

تمامی اطلاعات به‌جای `localStorage` در یک فایل SQLite محلی با حالت **WAL** ذخیره می‌شوند تا در آرشیوهای چند هزار تایی سرعت بالا حفظ شود.

```sql
PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;

CREATE TABLE IF NOT EXISTS storage_drives (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    root_path TEXT NOT NULL,
    capacity_bytes INTEGER NOT NULL,
    used_bytes INTEGER NOT NULL,
    allowed_categories_json TEXT NOT NULL, -- ["movie","series","animation_movie","animation_series"]
    preferred_countries_json TEXT NOT NULL,
    path_template TEXT NOT NULL DEFAULT '{type}/{subtype}/{country}/{title}',
    is_default INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS media_items (
    id TEXT PRIMARY KEY,
    media_type TEXT NOT NULL CHECK (media_type IN ('movie', 'series', 'animation')),
    animation_format TEXT CHECK (animation_format IN ('movie', 'series')),
    title TEXT NOT NULL,
    original_title TEXT,
    year INTEGER,
    rating REAL NOT NULL DEFAULT 0,
    runtime INTEGER,
    director TEXT NOT NULL DEFAULT '',
    genres_json TEXT NOT NULL DEFAULT '[]',
    countries_json TEXT NOT NULL DEFAULT '[]',
    overview TEXT NOT NULL DEFAULT '',
    poster_url TEXT NOT NULL DEFAULT '',
    trailer_url TEXT NOT NULL DEFAULT '',
    source_path TEXT,                 -- مسیر فایل یا پوشه اصلی روی دیسک
    drive_id TEXT REFERENCES storage_drives(id) ON DELETE SET NULL,
    target_folder_path TEXT,
    organization_status TEXT NOT NULL DEFAULT 'unassigned',
    total_size_bytes INTEGER DEFAULT 0,
    custom_order INTEGER NOT NULL,
    tmdb_id INTEGER,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS seasons (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    media_id TEXT NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    season_number INTEGER NOT NULL,
    episode_count INTEGER NOT NULL DEFAULT 0,
    folder_name TEXT,
    episode_files_json TEXT NOT NULL DEFAULT '[]',
    UNIQUE(media_id, season_number)
);

CREATE TABLE IF NOT EXISTS actors (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    original_name TEXT,
    photo_path_or_url TEXT NOT NULL DEFAULT '',
    bio TEXT NOT NULL DEFAULT '',
    nationality TEXT DEFAULT '',
    tmdb_person_id INTEGER,
    custom_order INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS media_cast (
    media_id TEXT NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    actor_id TEXT NOT NULL REFERENCES actors(id) ON DELETE CASCADE,
    character_name TEXT,
    cast_order INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (media_id, actor_id)
);

CREATE TABLE IF NOT EXISTS site_profiles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    domain TEXT NOT NULL,
    selectors_json TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
```

---

## ۵. موتور اسکن پوشه سریال و فایل فیلم (`commands/scanner.rs`)

قوانین اسکن در Rust دقیقاً مطابق نیاز سیستم طراحی می‌شود:

1. **فایل ویدیویی تکی (`.mkv`, `.mp4`, `.avi`, `.mov`, `.m4v`, `.ts`)**:
   - نام فایل با Regex از برچسب‌های کیفی (`1080p`, `x265`, `WEB-DL`, `BluRay`, `Farsi`) پاک‌سازی شده و عنوان و سال استخراج می‌شوند.
   - حجم فایل با `std::fs::metadata(&path)?.len()` خوانده می‌شود.
2. **پوشه اصلی سریال / انیمیشن سریالی**:
   - فقط زیرپوشه‌های مستقیم سطح اول (`depth == 1`) بررسی می‌شوند: **هر زیرپوشه = یک فصل**.
   - شماره فصل از نام زیرپوشه (`Season 01`, `S02`, `فصل ۳`) پارس و مرتب‌سازی عددی (`natural sort`) می‌شود.
   - فایل‌های ویدیویی داخل هر زیرپوشه شمرده شده و لیست نام فایل قسمت‌ها برای همان فصل ثبت می‌شود.
   - اگر کلمات کلیدی انیمیشن/انیمه تشخیص داده شوند، به‌صورت خودکار `media_type = "animation"` و `animation_format = "series"` (یا در صورت تک‌فایل بودن `animation_format = "movie"`) پیشنهاد داده می‌شود.

---

## ۶. مسیریابی چند-هارده و جابجایی امن بین درایوها (`commands/drives.rs` و `commands/mover.rs`)

### الف) شناسایی خودکار هاردهای متصل
با `sysinfo::Disks::new_with_refreshed_list()`، برنامه می‌تواند لیست درایوها و فضای آزاد واقعی (بر حسب بایت) را بخواند و با لیست هاردهای ثبت‌شده کاربر تطبیق دهد.

### ب) الگوریتم امتیازدهی انتخاب هارد مقصد
برای هر اثر، امتیاز هر هارد فعال به‌صورت زیر محاسبه می‌شود:
- **تطابق دسته (`allowed_categories`)**: `+100` امتیاز برای تفکیک دقیق ۴ دسته:
  - `movie` (فیلم سینمایی)
  - `series` (سریال)
  - `animation_movie` (انیمیشن سینمایی)
  - `animation_series` (انیمیشن سریالی)
- **تطابق کشور (`preferred_countries`)**: `+60` امتیاز در صورت تطابق یکی از کشورهای فیلم با لیست اولویت‌های هارد.
- **فضای آزاد کافی (`free_bytes > item_size_bytes`)**: بررسی اجباری پیش از انتقال؛ هارد پر انتخاب نمی‌شود و به کاربر هشدار داده می‌شود.

### ج) جابجایی اتمیک (Same-Drive vs Cross-Drive)
1. **درون یک پارتیشن / هارد مشترک**:
   - با `tokio::fs::rename(&src, &dst)` در کسری از ثانیه و بدون کپی اضافه پوشه یا فایل جابجا می‌شود.
2. **بین دو هارد مجزا (Cross-Device / Cross-Drive)**:
   - سیستم‌عامل اجازه `rename` مستقیم بین دو هارد را نمی‌دهد (`EXDEV`).
   - بک‌اند Rust فایل‌ها را با بافر ۴ مگابایتی (`BufReader` / `BufWriter`) به یک فایل موقت در مقصد کپی می‌کند (`filename.part`) و هم‌زمان درصد پیشرفت را با `app.emit("transfer-progress", TransferProgress { ... })` به رابط کاربری می‌فرستد.
   - پس از تطابق اندازه فایل (`src_len == dst_len`)، فایل موقت به نام نهایی تغییر نام می‌یابد و تنها در صورت موفقیت کامل، فایل مبدأ حذف می‌شود.
   - کنار فایل‌ها، یک فایل `metadata.json` یا `movie.nfo` استاندارد نیز ایجاد می‌شود.

---

## ۷. قرارداد دستورات Tauri IPC (`#[tauri::command]`)

تمام توابع زیر از سمت React با `invoke(...)` فراخوانی می‌شوند:

| نام دستور | ورودی اصلی | خروجی / عملکرد |
|---|---|---|
| `detect_system_drives` | — | لیست پارتیشن‌ها و هاردهای متصل به‌همراه فضای کل و آزاد واقعی |
| `save_drive_config` | `StorageDrive` | ثبت یا ویرایش قوانین هارد (دسته‌ها، کشورها، الگوی مسیر) |
| `scan_movie_file` | `file_path: String` | استخراج عنوان پاک‌شده، سال، فرمت و حجم واقعی فایل ویدیو |
| `scan_series_folder` | `folder_path: String` | اسکن زیرپوشه‌ها (هر زیرپوشه = ۱ فصل) و شمارش قسمت‌های هر فصل |
| `compute_routing_plan` | `media_id: String` | محاسبه هارد مقصد و مسیر نهایی استاندارد بر اساس نوع/زیرنوع/کشور |
| `move_media_to_drive` | `media_id, drive_id, delete_source` | مسیر سازگاری قدیمی انتقال + ارسال رویداد `transfer-progress`؛ مسیرهای واقعی رابط کاربری از صف استفاده می‌کنند |
| `enqueue_transfer_job` | `media_id, drive_id, delete_source, source_path?, priority?` | افزودن کار واقعی به صف پایدار `transfer_engine` پس از اعتبارسنجی مسیر/مقصد/هویت هارد/فضا و رزرو؛ خروجی `JobView` |
| `start_transfer_queue` / `pause_transfer_queue` | — | شروع/توقف سراسری صف (زمان‌بند پس‌زمینه، هم‌زمانی بر اساس دیسک فیزیکی) |
| `add_new_episodes` | `media_id, drive_id, source_folder, delete_source?, verify_hash?` | اسکن و تشخیص تکراری/تعارض، سپس ثبت کار Manifest (`kind=add_episodes`) در موتور واحد، انتظار تا پایان، ثبت افزایشی قسمت‌های تازه؛ قسمت‌های قبلی بازنویسی نمی‌شوند |
| `transfer_inbox_items` | `items` | برای هر مورد کار Manifest (`kind=inbox`) در موتور واحد: بررسی جلوگیری از بازنویسی، Copy Only یا Move، ثبت جانبی در پوشه مقصد و پاسخ با مسیرها |
| `list_transfer_jobs`, `pause_transfer_job`, `resume_transfer_job`, `skip_transfer_current_file`, `skip_transfer_job`, `cancel_transfer_job`, `retry_transfer_job`, `retry_failed_transfer_files`, `clear_completed_transfer_jobs`, `set_transfer_job_priority`, `open_transfer_destination` | `job_id` و پارامترهای مربوط | کنترل‌های واقعی صف؛ رویداد `transfer-queue` با `JobView`؛ حذف مبدأ فقط در حالت move و پس از تأیید اندازه/هش/ثبت نهایی |
| `parse_saved_html` | `html_path, profile_id` | استخراج فیلدها با `scraper` بر اساس CSS Selectorهای پروفایل سایت |
| `upsert_actor` / `reorder_actors` | `ActorProfile` / `Vec<String>` | ذخیره عکس/بیوگرافی بازیگر و ثبت ترتیب دلخواه |
| `filter_works_by_actor` | `actor_id: String` | بازگرداندن لیست آثار مرتبط از SQLite |
| `tmdb_search_and_fetch` | `query, kind` | جستجوی فیلم، سریال یا بازیگر (`person`) از API رسمی TMDB |
| `catalog_status` / `catalog_run` / `catalog_sync` | — | موتور کاتالوگ کامل دو سایت: وضعیت زنده، اجرای پس‌زمینه، همگام‌سازی با `f2m_items` |
| `f2m_list_items` | `limit, query, sort, site` | فهرست کاتالوگ با جستجو، مرتب‌سازی و فیلتر سایت |
| `f2m_status` / `f2m_cancel` / `f2m_import` | — | وضعیت اسکرپر قدیمی، توقف پروسه (حتی پس از بستن برنامه)، ورود JSON به DB |
| `f2m_latest_captcha` / `f2m_submit_captcha` | — / `code` | تبادل کپچا از هر دو مسیر `f2m/captcha` و `state/captcha` |

فهرست کامل و به‌روز همهٔ فرمان‌ها: `DESKTOP.md` بخش ۱۱. پایگاه‌داده علاوه بر جداول
`001_init.sql` جدول‌های کاتالوگ (`f2m_items` با ستون‌های `site`، `poster_url`، `links_count`،
`f2m_assets`، `f2m_runs`) را نیز دارد.

---

## ۸. تنظیمات امنیتی و مجوزها (`capabilities/default.json`)

برای دسترسی مستقیم دسکتاپ به پنجره انتخاب فایل/پوشه سیستم و عملیات دیسک در Tauri v2:

```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "default",
  "description": "CinemaMac Desktop Organizer Capabilities",
  "windows": ["main"],
  "permissions": [
    "core:default",
    "dialog:allow-open",
    "dialog:allow-save",
    "fs:allow-read-dir",
    "fs:allow-stat"
  ]
}
```

کلید `TMDB_API_KEY` در متغیر محیطی سیستم یا فایل تنظیمات محلی امن در `app_data_dir()` نگهداری می‌شود و درخواست‌های شبکه فقط از طریق ماژول `reqwest` در سمت Rust انجام می‌پذیرند.
