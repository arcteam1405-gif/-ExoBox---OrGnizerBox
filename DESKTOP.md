# مستندات نسخه دسکتاپ — Tauri v2 + Rust

این سند پیاده‌سازی واقعی معماری `TAURI_RUST_BACKEND.md` را شرح می‌دهد: چه چیزی ساخته شد،
چگونه اجرا و بسته‌بندی می‌شود، قرارداد IPC، اسکیمای پایگاه‌داده، الگوریتم‌های اسکن/مسیریابی/انتقال
و مسیر عیب‌یابی خطاهای رایج.

---

## ۱. تفاوت با نسخه وب

| موضوع | نسخه وب قبلی | نسخه دسکتاپ فعلی |
|---|---|---|
| ذخیره‌سازی | `localStorage` | SQLite با WAL در `app_data_dir` |
| دسترسی به دیسک | File System Access API (ناپایدار) | Rust + دیالوگ سیستم، مسیر مطلق |
| انتقال فایل | کپی مرورگری و اسکریپت دستی | `rename` / کپی بافری ۴MB با `.part` و راستی‌آزمایی |
| TMDB | پروکسی Express (نیازمند سرور) | `reqwest` در Rust؛ کلید هرگز به UI نمی‌رسد |
| اسکن سریال | `webkitRelativePath` | `jwalk` + Regex با تشخیص فصل و مرتب‌سازی طبیعی |
| آیکون/نصب | — | آیکون ویندوز + نصب‌کننده NSIS/MSI |

رابط کاربری از نظر ظاهری تغییر نکرده است؛ فقط لایه داده و شبکه از مسیر Rust عبور می‌کند.

---

## ۲. پیش‌نیازها

1. **Node.js 20+** (در این پروژه با npm 11 و Node 26 تست شد).
2. **Rust پایدار 1.77.2+**:
   ```bash
   winget install --id Rustlang.Rustup -e
   rustup default stable
   ```
3. **Microsoft C++ Build Tools** (برای لینک شدن باینری ویندوز):
   نصب «Desktop development with C++» از Visual Studio Build Tools.
4. **WebView2 Runtime** روی ویندوز ۱۰/۱۱ معمولاً از قبل نصب است؛ در غیر این صورت
   نصب‌کننده Tauri آن را دانلود می‌کند (تنظیم `downloadBootstrapper`).
5. برای بستهٔ MSI، WiX Toolset توسط Tauri به‌صورت خودکار فراهم می‌شود.

> نکته: نصب وابستگی‌های npm به‌خاطر تضاد peer از پیش موجود بین `vite@8` و `esbuild` داخلی
> `tsx` نیاز به `--legacy-peer-deps` دارد. این پرچم فقط روش حل وابستگی را تغییر می‌دهد و
> `package.json` را دست‌کاری نمی‌کند.

---

## ۳. اجرا و ساخت

```bash
npm install --legacy-peer-deps

# توسعه دسکتاپ (Vite روی 127.0.0.1:1420 + پنجره Tauri)
npm run desktop:dev

# ساخت نصب‌کننده ویندوز
npm run desktop:build

# فقط رابط کاربری وب (بدون Tauri)
npm run dev

# بررسی نوع‌های TypeScript
npm run lint
```

اسکریپت‌های مرتبط در `package.json`:

| اسکریپت | کار |
|---|---|
| `desktop:dev` | `tauri dev` (پیش‌دستور: `vite:dev`) |
| `desktop:build` | `tauri build` (پیش‌دستور: `build:web`) |
| `vite:dev` | سرور Vite فقط روی loopback برای WebView |
| `desktop:icons` | تولید مجدد آیکون‌ها با `scripts/generate-icons.mjs` |

خروجی‌ها:

```text
src-tauri/target/release/bundle/nsis/Cinematec Mac_1.0.0_x64-setup.exe
src-tauri/target/release/bundle/msi/Cinematec Mac_1.0.0_x64_en-US.msi
```

---

## ۴. محل داده‌ها

مسیر `app_data_dir()` در ویندوز:

```text
%APPDATA%\com.cinematec.organizer\
├── cinematec.db        # SQLite (WAL) — آرشیو، هاردها، بازیگران، الگوهای سایت و کاتالوگ
├── cinematec.db-wal
├── cinematec.db-shm
├── settings.json       # کلید TMDB (اختیاری)
├── f2m/                # خروجی اسکرپر قدیمی + کپچای قدیمی (library.json، media، captcha)
├── catalog/            # خروجی موتور کاتالوگ کامل (catalog.sqlite3، media/posters|banners|trailers، لاگ‌ها)
├── state/              # کوکی‌ها، کپچا، وضعیت زنده موتور کاتالوگ (catalog_status.json)
├── scrapers/           # افزونه‌های اسکرپر که کاربر دستی وارد می‌کند (.py/.yaml/.json)
├── bin/                # xray و هسته‌های جانبی پروکسی
├── poster-cache/       # پوسترهای کش‌شده TMDb
└── proxy/              # تنظیمات/فایل‌های موتور پروکسی
```

این مسیرها با فرمان `get_app_paths` هم قابل خواندن هستند. هیچ داده‌ای به بیرون ارسال نمی‌شود.

### مهاجرت خودکار از نسخه وب

اولین اجرای دسکتاپ: اگر پایگاه‌داده خالی باشد، کتابخانه/هاردها/بازیگران/الگوهای سایت از
`localStorage` خوانده و در SQLite ذخیره می‌شوند. پس از آن SQLite تنها منبع حقیقت است.

---

## ۵. کلید TMDB

دو روش (بدون نیاز به تغییر کد):

1. **متغیر محیطی** (برای توسعه):
   ```bash
   set TMDB_API_KEY=...
   npm run desktop:dev
   ```
2. **فایل تنظیمات محلی**: فرمان `set_tmdb_api_key` مقدار را در `settings.json` می‌نویسد.

هر دو شکل کلید TMDB v3 (`api_key`) و v4 Read Access Token (Bearer، اگر با `eyJ` شروع شود)
پشتیبانی می‌شوند. درخواست‌ها فقط در Rust ساخته می‌شوند؛ کلید در پاسخ‌های IPC ظاهر نمی‌شود.

---

## ۶. ساختار بک‌اند

```text
src-tauri/
├── Cargo.toml
├── tauri.conf.json
├── build.rs
├── capabilities/default.json
├── icons/                      # 32/128/256/512 + icon.ico
└── src/
    ├── main.rs                 # باینری ویندوز (بدون کنسول در release)
    ├── lib.rs                  # State، پلاگین‌ها، ثبت همه Commandها
    ├── models.rs               # Structهای Serde با camelCase
    ├── state.rs                # AppState: pool, app_dir, http, tmdb_key
    ├── fsutil.rs               # sanitize/natural sort/همان درایو/حجم خوانا
    ├── db/
    │   ├── mod.rs              # اتصال SQLite، WAL، Migration و افزودن ستون‌های جدید
    │   └── migrations/
    │       ├── 001_init.sql    # جداول آرشیو، هارد، بازیگر، الگوی سایت
    │       └── 002_film2media.sql  # جداول کاتالوگ: f2m_items/f2m_assets/f2m_runs
    └── commands/
        ├── media.rs            # CRUD + جستجوی فیلترشده
        ├── scanner.rs          # اسکن فیلم/سریال + دیالوگ انتخاب
        ├── drives.rs           # sysinfo + CRUD هارد + مسیریابی
        ├── mover.rs            # انتقال اتمیک + رویداد پیشرفت
        ├── actors.rs           # پروفایل بازیگر + فیلموگرافی
        ├── html_parser.rs      # استخراج با CSS Selector
        ├── tmdb.rs             # کلاینت TMDB
        ├── settings.rs         # settings.json و مسیرها
        ├── site_profiles.rs    # الگوهای سایت
        ├── snapshot.rs         # بارگذاری یک‌جای وضعیت
        ├── local_assets.rs     # دارایی‌های محلی، پوستر/تریلر
        ├── files.rs            # بررسی وجود/نوع مسیر و نمایش در پوشه
        ├── inbox.rs            # پوشه‌های خام: اسکن و انتقال تأییدشده
        ├── playback.rs         # منابع پخش تمام‌صفحه
        ├── proxy.rs            # پروکسی محلی VLESS
        ├── trailers.rs         # yt-dlp برای تریلر
        ├── enrichment.rs       # جستجوی سریع TMDb
        ├── background.rs       # اجرای خودکار با ویندوز
        ├── extension_bridge.rs # پل افزونه مرورگر روی 127.0.0.1
        ├── film2media.rs       # پل اسکرپر قدیمی + کپچا + ورود JSON به SQLite
        └── catalog.rs          # موتور کاتالوگ کامل دو سایت: run/status/sync
```

### قواعد مهم کد

* همه Commandها `Result<T, String>` برمی‌گردانند تا خطاهای فارسی بدون panic به UI برسند.
* نام پارامترهای Rust به‌صورت `snake_case` است و Tauri آن‌ها را از `camelCase` جاوااسکریپت
  می‌خواند (مثلاً `mediaId` → `media_id`).
* `PRAGMA foreign_keys = ON` و `journal_mode = WAL` هنگام اتصال تنظیم می‌شوند.

---

## ۷. اسکیمای SQLite

| جدول | نقش |
|---|---|
| `storage_drives` | هاردها: مسیر ریشه، ظرفیت/اشغال، دسته‌های مجاز، کشورهای اولویت‌دار، الگوی مسیر |
| `media_items` | آثار: نوع، عنوان، سال، امتیاز، ژانر/کشور (JSON)، وضعیت سازمان‌دهی، مسیر مبدأ/مقصد |
| `seasons` | فصل‌ها: شماره فصل، تعداد قسمت، نام پوشه، لیست فایل‌ها (JSON) |
| `actors` | پروفایل بازیگر: عکس، بیو، ملیت، TMDB Person ID، ترتیب دلخواه |
| `media_cast` | اتصال اثر↔بازیگر با نام نقش و ترتیب تیتراژ |
| `site_profiles` | الگوهای آموزش‌دیده: `url_signature` و `selectors_json` |

ستون‌های افزوده نسبت به سند اولیه (برای حفظ تمام فیلدهای رابط کاربری):
`backdrop_url`, `folder_name`, `source_html_name`, `media_format`, `primary_file_name`, `notes`.
جدول `site_profiles` به‌جای `domain` از `url_signature` استفاده می‌کند تا با تایپ فعلی
`SiteProfile` هم‌خوان باشد.

### جدول‌های کاتالوگ (در همان `cinematec.db`)

| جدول | نقش |
|---|---|
| `f2m_items` | کاتالوگ ایندکس‌شده هر دو سایت: یک ردیف برای هر اثر با `site` (`f2m`/`zard`/`both`)، `poster_path`، `poster_url`، `links_count` و JSONهای ژانر/کشور/بازیگر/کارگردان/زبان |
| `f2m_assets` | دارایی‌های تصویر/تریلر موتور قدیمی (مسیر مطلق، وضعیت، حجم) |
| `f2m_runs` | تاریخچه هر اجرا: `status`، `new_items`، `found`، `processed`، `skipped` (تکراری)، `failed`، `message` |

ایندکس‌ها: `year`، `kind`، `status`، `updated_at`، `source_url`، `(site, year)`،
`imdb_rating`، `title COLLATE NOCASE`.

نکته مهم migration: فایل `002_film2media.sql` **قبل از** `migrate_path_indexes` اجرا
می‌شود تا روی پایگاه‌داده تازه هم جدول `f2m_items` برای `ALTER TABLE` وجود داشته باشد؛
ستون‌های `site`، `poster_url` و `links_count` برای نصب‌های قدیمی هم اضافه می‌شوند.

ذخیره آرشیو با `save_library` در یک تراکنش انجام می‌شود: حذف و درج مجدد آثار، در حالی که
پروفایل بازیگران (عکس/بیو/ترتیب) حفظ می‌شود و `media_cast` از نو ساخته می‌شود.

---

## ۸. موتور اسکن

### فایل فیلم
* پسوندهای مجاز: `mp4, mkv, avi, mov, webm, m4v, ts, wmv, flv, mpg, mpeg`.
* نام از برچسب‌های کیفی (`1080p`, `x265`, `WEB-DL`, `BluRay`, `Farsi`, ...) و پسوند پاک می‌شود.
* سال از نام استخراج می‌شود (میلادی و شمسی).
* حجم واقعی با `metadata().len()` خوانده می‌شود.
* کلیدواژه‌های `anime|animation|انیمیشن|انیمه|کارتون` نوع را به `animation` تغییر می‌دهند.

### پوشه سریال
* هر **زیرپوشه مستقیم** = یک فصل؛ فایل‌های ریشه به فصل ۱ نسبت داده می‌شوند.
* شماره فصل از `Season 01`, `S02`, `فصل ۳` (با ارقام فارسی) پارس می‌شود؛ در نبود شماره،
  ترتیب طبیعی پوشه‌ها مبنا است.
* فایل‌های هر فصل با **مرتب‌سازی طبیعی** مرتب می‌شوند (`Episode 2` قبل از `Episode 10`).
* اگر تنها یک فایل ویدیویی در پوشه باشد، نتیجه به‌صورت `movie_file` برگردانده می‌شود.
* خروجی شامل `sourcePath` مطلق، حجم کل، فرمت و لیست فایل‌هاست.

فرمان `pick_media_folder` دیالوگ سیستم را باز می‌کند و بلافاصله همان اسکن را انجام می‌دهد؛
بنابراین رابط کاربری برای انتقال واقعی، مسیر مطلق را در اختیار دارد.

---

## ۹. مسیریابی چند-هارده

امتیاز هر هارد برای یک اثر:

| شرط | امتیاز |
|---|---|
| تطابق `allowed_categories` با دسته اثر (`movie`, `series`, `animation_movie`, `animation_series`) | +۱۰۰ |
| تطابق یکی از کشورهای اثر با `preferredCountries` | +۶۰ |
| `isDefault` | +۵ |
| فضای آزاد کافی | **شرط اجباری** (نه امتیاز) |

* فضای آزاد واقعی از `sysinfo` و طولانی‌ترین mount point منطبق با مسیر ریشه خوانده می‌شود.
* در تساوی امتیاز، هاردی با فضای آزاد بیشتر انتخاب می‌شود.
* اگر هیچ هاردی واجد شرایط نباشد، `drive = null` و دلیل فارسی برگردانده می‌شود.
* ساخت مسیر از قالب `{type}/{subtype}/{country}/{title}` با پاک‌سازی کاراکترهای ممنوع ویندوز
  (`<>:"/\|?*`) انجام می‌شود؛ عنوان با سال به شکل `Title (2024)` ذخیره می‌شود.

> انتخاب دستی کاربر (`driveId` روی اثر) در رابط کاربری نگه داشته می‌شود؛ انتقال واقعی همیشه
> با همان هارد انتخاب‌شده انجام می‌شود و در صورت نبود فضا، خطا برمی‌گرداند.

---

## ۱۰. انتقال اتمیک (`move_media_to_drive`)

```text
ورودی: mediaId, driveId, deleteSource, sourcePath(اختیاری), verifyHash(اختیاری)
```

1. **جمع‌آوری**: فایل یا کل درخت پوشه با `jwalk` فهرست می‌شود و مسیرهای نسبی حفظ می‌شوند.
2. **همان پارتیشن**: `tokio::fs::rename` — آنی و بدون کپی.
3. **بین دو هارد**: کپی با `BufReader`/`BufWriter` و بافر ۴MB به `filename.part`.
4. **گزارش پیشرفت**: رویداد `transfer-progress` با درصد، فایل جاری، فاز و حجم (حداکثر هر ۱۲۰ms).
5. **راستی‌آزمایی**: اندازه فایل مقصد باید دقیقاً برابر مبدأ باشد؛ با `verifyHash: true`
   مقایسه SHA-256 هم انجام می‌شود.
6. **اتمیک‌سازی**: تغییر نام `.part` به نام نهایی، فقط پس از موفقیت کامل.
7. **حذف مبدأ**: تنها در صورت درخواست `deleteSource` و بعد از موفقیت همه فایل‌ها.
8. **متادیتا**: `metadata.json` و `movie.nfo` / `tvshow.nfo` در پوشه مقصد نوشته می‌شوند.
9. **پایگاه‌داده**: وضعیت به `moved`، هارد، مسیر مقصد و `source_path` جدید به‌روزرسانی می‌شود.

### محافظت‌ها

* اگر فایل مقصد از قبل وجود داشته باشد، انتقال **متوقف** می‌شود (بدون بازنویسی).
* اگر مقصد داخل مبدأ باشد، انتقال رد می‌شود (جلوگیری از بازگشت بی‌پایان).
* فایل ناقص هرگز با نام نهایی باقی نمی‌ماند.

### شنونده سمت رابط کاربری

```ts
import { listen } from '@tauri-apps/api/event';
await listen('transfer-progress', (event) => {
  // { mediaId, driveId, fileName, percent, phase, message, ... }
});
```

در `src/lib/desktop/media.ts` این کار داخل `moveMediaToDriveNative` انجام شده و نتیجه به
همان شکل قبلی `executeBrowserDriveTransfer` برگردانده می‌شود؛ بنابراین همه کامپوننت‌های
موجود بدون تغییر منطق از انتقال واقعی استفاده می‌کنند.

---

## ۱۱. مرجع فرمان‌های IPC

همه فرمان‌ها از `window.__TAURI_INTERNALS__` / `invoke` قابل فراخوانی‌اند. پارامترها در
جاوااسکریپت `camelCase` هستند.

| فرمان | پارامترها | خروجی |
|---|---|---|
| `load_app_snapshot` | — | `{ library, drives, actors, siteProfiles }` |
| `load_library` | — | `MediaItem[]` |
| `save_library` | `items` | تعداد ذخیره‌شده |
| `upsert_media_item` | `item` | — |
| `delete_media_item` | `mediaId` | — |
| `search_media` | `filter` | `MediaItem[]` |
| `reorder_media` | `ids` | — |
| `detect_system_drives` | — | `SystemDrive[]` (نام، mount، کل/آزاد، removable، فایل‌سیستم) |
| `list_drives` | — | `StorageDrive[]` |
| `save_drive_config` | `drive` | `StorageDrive` |
| `delete_drive` | `id` | — |
| `compute_routing_plan` | `mediaId` | `RoutingPlan` |
| `scan_movie_file` | `filePath` | `ScanResult` |
| `scan_series_folder` | `folderPath` | `ScanResult` |
| `scan_media_path` | `path` | `ScanResult` |
| `pick_media_folder` | — | `ScanResult \| null` |
| `pick_directory` | `title?` | `string \| null` |
| `move_media_to_drive` | `mediaId, driveId, deleteSource, sourcePath?, verifyHash?` | `MoveResult` (مسیر سازگاری قدیمی؛ مسیرهای واقعی UI از صف استفاده می‌کنند) |
| `enqueue_transfer_job` | `mediaId, driveId, deleteSource, sourcePath?, priority?` | `JobView`؛ اعتبارسنجی مسیر/مقصد، هویت هارد (Volume GUID)، فضای قابل تخصیص با رزرو قبلی و حاشیه امن، سپس ثبت کار در SQLite |
| `list_transfer_jobs` | — | `JobView[]` |
| `start_transfer_queue` / `pause_transfer_queue` | — | شروع/توقف سراسری صف |
| `pause_transfer_job`, `resume_transfer_job`, `skip_transfer_job`, `cancel_transfer_job`, `retry_transfer_job`, `set_transfer_job_priority` | `jobId` (و `priority`) | کنترل واقعی یک کار |
| `skip_transfer_current_file` | `jobId` | رد کردن فایل جاری |
| `retry_failed_transfer_files` / `clear_completed_transfer_jobs` | `jobId` / — | تعداد فایل یا کار تغییرکرده |
| `open_transfer_destination` | `jobId` | باز کردن پوشه مقصد واقعی کار (خطا اگر پوشه در دسترس نباشد) |
| `list_actors` | — | `ActorProfile[]` |
| `upsert_actor` | `actor` | `ActorProfile` |
| `delete_actor` | `actorId` | — |
| `reorder_actors` | `ids` | — |
| `filter_works_by_actor` | `actorId` | `MediaItem[]` |
| `sync_actors_from_library` | — | `ActorProfile[]` |
| `parse_saved_html` | `htmlPath, profileId?` | `ParsedHtmlPayload` |
| `tmdb_status` | — | `{ configured }` |
| `tmdb_search` | `query, mediaType?, year?, language?` | `{ results }` |
| `tmdb_details` | `mediaType, tmdbId` | جزئیات کامل |
| `tmdb_person_search` | `query, language?` | `{ results }` |
| `tmdb_person_details` | `personId` | پروفایل بازیگر |
| `tmdb_search_and_fetch` | `query, kind?` | جزئیات اولین نتیجه |
| `set_tmdb_api_key` | `apiKey` | `boolean` |
| `get_app_paths` | — | `{ appDir, databasePath, settingsPath }` |
| `list_site_profiles` | — | `SiteProfile[]` |
| `save_site_profiles` | `profiles` | تعداد |
| `delete_site_profile` | `profileId` | — |
| `f2m_status` | — | وضعیت اسکرپر قدیمی و آمار `f2m_items`؛ ردیف‌های `running` کهنه را `interrupted` می‌کند |
| `f2m_run_update` | `maxPages?, force?` | (قدیمی) اجرای اسکرپر f2m در پس‌زمینه + رویداد `f2m-progress` |
| `f2m_cancel` | — | کشتن پروسه فعال (از `f2m_pid` یا pid فایل وضعیت کاتالوگ) |
| `f2m_import` | — | وارد کردن `f2m/library.json` در `f2m_items/f2m_assets` |
| `f2m_list_items` | `limit?, query?, sort?, site?` | `F2mItemRow[]`؛ `sort`: `newest/year/rating/title`، `site`: `all/f2m/zard`؛ جستجو روی عنوان، خلاصه، بازیگر، کارگردان، ژانر، کشور و `payload_json` |
| `f2m_latest_captcha` | — | `F2mCaptcha` با `imageData` (data URL)؛ تازه‌ترین فایل از هر دو مسیر کپچا |
| `f2m_submit_captcha` | `code` | نوشتن کد ۴–۶ رقمی در `f2m/captcha/code.txt` و `state/captcha/code.txt` |
| `catalog_status` | — | وضعیت زنده موتور کاتالوگ: آمار هر سایت، صف (discovered/parsed/failed/duplicate)، لینک‌ها، افراد، مشترک‌ها، pid/heartbeat |
| `catalog_run` | — | اجرای کامل `catalog_scraper run-all --plugins-dir <app_dir>/scrapers --captcha-mode file` در پس‌زمینه (همه‌ی سایت‌های داخلی + افزونه‌ها؛ پوستر/بنر/تریلر هم دانلود می‌شوند) |
| `catalog_sync` | — | همگام‌سازی `catalog/catalog.sqlite3` به `f2m_items`؛ خروجی `CatalogSyncResult` |
| `scraper_plugins_list` | — | فهرست و اعتبارسنجی افزونه‌های پوشه `scrapers` (از طریق `python -m catalog_scraper plugins --json`) |
| `scraper_plugin_import` | — | دیالوگ انتخاب فایل، کپی به `scrapers`، اعتبارسنجی و حذف در صورت نامعتبر بودن |
| `scraper_plugin_delete` | `file` | حذف یک فایل افزونه |

راهنمای کامل نوشتن افزونه و محل ذخیره‌ی داده‌ها: `catalog_scraper/SCRAPER_PLUGIN_GUIDE.md`.

---

## ۱۲. لایه پل فرانت‌اند

```text
src/lib/desktop/
├── tauri.ts        # isDesktop(), invokeCommand(), listenDesktopEvent(), toDisplayError()
├── types.ts        # DTOهای پاسخ Rust
├── api.ts          # TMDB: در دسکتاپ invoke، در وب fetch('/api/tmdb/...')
├── persistence.ts  # snapshot، ذخیره کتابخانه/هارد/بازیگر/الگو، مهاجرت از localStorage
└── media.ts        # دیالوگ انتخاب، اسکن بومی، تشخیص درایو، انتقال با پیشرفت
```

* **تشخیص محیط**: `'__TAURI_INTERNALS__' in window`. هیچ import شرطی یا build جداگانه لازم نیست.
* **App.tsx**: پس از mount، `load_app_snapshot` را می‌خواند؛ تا پایان این مرحله
  `desktopHydratedRef` مانع نوشتن روی پایگاه‌داده می‌شود. ذخیره کتابخانه با ۳۵۰ms debounce
  انجام می‌شود تا تایپ در فرم‌ها باعث نوشتن مکرر نشود.
* **مسیر مطلق فایل**: در فیلد موجود `mediaFiles.sourcePathHint` نگهداری می‌شود و Rust آن را
  در ستون `source_path` ذخیره می‌کند. (فیلد جدید `sourcePath` روی `MediaItem` اضافه نشد.)
* **انتقال در رابط کاربری (به‌روزرسانی ۲۰۲۶-۱۲-۲۲):** انتقال واقعی در دسکتاپ از صف
  پایدار `transfer_engine` (`enqueueTransferJob` + `startTransferQueue`) انجام می‌شود:
  دکمه «انتقال به هارد» در `DrivesWorkspace` و `IncompleteOrganizer`، ثبت خودکار اثر در
  `App.tsx` (حالت copy_only) و پنل «صف واقعی انتقال». `move_media_to_drive` و
  `moveMediaToDriveNative` فقط مسیر سازگاری قدیمی هستند. در وب همان مسیر File System Access
  قبلی باقی می‌ماند. از مرحله ۱۲، «افزودن قسمت جدید» و «Inbox» هم با کار از نوع Manifest
  (`kind = add_episodes / inbox`) از همین موتور عبور می‌کنند؛ نوع کار و payload در
  `transfer_jobs` نگه‌داری می‌شود و ثبت نهایی افزایشی (قسمت‌ها/فایل‌های جانبی) در `finalize_queue_job`
  بر اساس `kind` انجام می‌شود. `move_media_to_drive` فقط مسیر سازگاری قدیمی و بدون فراخوان UI است.

> `dragDropEnabled` در `tauri.conf.json` عمداً `false` است تا رهاکردن پوشه/HTML با
> Drag & Drop استاندارد HTML5 داخل WebView کار کند (در حالت `true`، Tauri رویدادهای
> سیستم را می‌بلعد و ورودی‌های فعلی UI از کار می‌افتند). انتخاب مسیر بومی از طریق دیالوگ
> سیستم انجام می‌شود.

---

## ۱۳. مجوزها (`capabilities/default.json`)

```json
"permissions": [
  "core:default",
  "core:event:default",
  "dialog:allow-open",
  "dialog:allow-save",
  "fs:allow-read-dir",
  "fs:allow-stat"
]
```

عملیات دیسک (اسکن، انتقال، نوشتن متادیتا) در سمت Rust و با دسترسی مستقیم OS انجام می‌شود؛
فرانت‌اند فقط از طریق Commandها درخواست می‌دهد و به مسیرهای دلخواه دسترسی مستقیم ندارد.

---

## ۱۴. عیب‌یابی (Debugging)

### `cargo` / `rustc` پیدا نمی‌شود
```bash
winget install --id Rustlang.Rustup -e
rustup default stable
```
سپس ترمینال را ببندید و باز کنید و از داخل `src-tauri` اجرا کنید:
```bash
cargo check        # بررسی سریع کامپایل
cargo clippy       # هشدارهای کیفیت
```

### خطای لینک ویندوز (`link.exe not found`)
«Microsoft C++ Build Tools» را با workload «Desktop development with C++» نصب کنید و
ویندوز را restart کنید.

### پنجره باز می‌شود ولی صفحه سفید است
* مطمئن شوید `npm run vite:dev` روی `http://127.0.0.1:1420` بالا است.
* در حالت dev با `Ctrl+Shift+I` کنسول WebView را باز کنید.
* بررسی کنید `frontendDist` (`../dist`) پس از `npm run build:web` وجود دارد.

### TMDB خطای ۴۰۱ یا «کلید تنظیم نشده»
* `TMDB_API_KEY` را در محیط یا `settings.json` قرار دهید.
* کلید v4 باید طولانی و با `eyJ` شروع شود؛ در غیر این صورت به‌صورت `api_key` استفاده می‌شود.
* پشت پروکسی/فیلترشکن، خطای `TMDB_CONNECTION_FAILED` طبیعی است.

### انتقال انجام نمی‌شود
* پیام «مسیر مبدأ ثبت نشده» یعنی اثر با دیالوگ بومی اسکن نشده است؛ دکمه
  **«انتخاب با دیالوگ ویندوز»** را در تب «فایل و پوشه ویدیو» یا صفحه هاردها بزنید.
* «فایل مقصد از قبل وجود دارد» محافظت عمدی در برابر بازنویسی است؛ مقصد را خالی کنید.
* اگر هارد در `sysinfo` دیده نمی‌شود، مسیر ریشه را با دکمه **«شناسایی هاردهای سیستم»**
  انتخاب کنید.
* در فایل‌سیستم‌های شبکه‌ای (SMB) `rename` ممکن است پشتیبانی نشود؛ کد به‌صورت خودکار به
  کپی بافری و سپس `.part → نهایی` سقوط می‌کند.

### `database is locked`
اتصال‌ها با `busy_timeout=10s` و WAL تنظیم شده‌اند. اگر فایل `cinematec.db` را با ابزار
دیگری باز کرده‌اید، آن را ببندید.

### بررسی سریع رابط کاربری بدون Rust
```bash
npm run lint
npm run dev
```
در حالت وب هیچ Command ای فراخوانی نمی‌شود؛ `isDesktop()` برابر false است و همه مسیرها به
پیاده‌سازی قبلی برمی‌گردند.

---

## ۱۵. محدودیت‌های شناخته‌شده

* `parse_saved_html` در Rust با CSS Selectorهای پروفایل، JSON-LD، OpenGraph و Microdata کار
  می‌کند؛ برخی heuristicهای خاص سایت‌ها (مثل شمارش فصل از تب‌های DOM) فقط در پارسر مرورگر
  وجود دارند. مسیر اصلی وارد کردن پوشه HTML همچنان در WebView انجام می‌شود.
* ظرفیت/اشغال هارد پس از انتقال با Rust به‌روزرسانی می‌شود، اما آزادسازی فضا پس از حذف
  فایل‌ها با دست کاربر، فقط با ویرایش دستی یا «شناسایی هاردهای سیستم» بازتاب می‌یابد.
* انتقال فایل‌های در حال پخش توسط برنامه دیگری ممکن است در ویندوز با خطای sharing violation
  متوقف شود؛ پیام خطا در UI نمایش داده می‌شود و فایل مبدأ دست‌نخورده می‌ماند.
* بیلد ویندوز با تارگت GNU (بدون MSVC) ساخته و نصب‌کننده NSIS تأیید شد؛ جزئیات در بخش ۱۶.
* موتور کاتالوگ به پایتون ۳ و پوشه پروژه (`catalog_scraper/`) نیاز دارد؛ نصب‌کننده پایتون را
  همراه ندارد. مسیر با `CATALOG_ROOT` یا `F2M_SCRAPER_DIR` قابل تنظیم است.
* در حالت دسکتاپ، ایندکس دیگر `--metadata-only` اجرا نمی‌شود: پوستر و بنر در
  `catalog/media/posters|banners` ذخیره می‌شوند و تریلرها در مرحله‌ی رسانه فشرده و در
  `catalog/media/trailers` ذخیره می‌شوند (نیاز به ffmpeg/ffprobe).
* زردفیلم از IP غیرایرانی HTTP 451 می‌دهد؛ موتور فقط همان سایت را کنار می‌گذارد و f2m
  را ادامه می‌دهد. صف zard برای اجرای بعدی با IP ایران سالم می‌ماند.

## ۱۶. ساخت نصب‌کننده ویندوز (تأییدشده)

نصب‌کننده‌ها روی همین ماشین ساخته شده‌اند:

| فایل | اندازه | SHA-256 | توضیح |
|---|---|---|---|
| `installer/Cinematec-Mac_1.1.0_x64-setup-catalog-upgrade.exe` | 9٬320٬214 بایت | `f17e2661824ec815ef03bcc0840b8cab0caeb2f1687dc341235eaa723073eb22` | (۲۰۲۶‑۱۲‑۱۶): ذخیره‌سازی قابل جابه‌جایی، گزارش سلامت و ترمیم رسانه با اولویت ایرانی، متادیتای توصیه‌گر (انیمیشن/انیمه/ایرانی)، ادغام بازیگران، تطبیق آنی لینک |
| `installer/Cinematec-Mac_1.0.0_x64-setup-scraper-plugins.exe` | ۹٬۲۸۶٬۴۳۸ بایت | `62ca3019539ba40a6b15e8c45d02ba514e3eec8b9845957b23442121d4f455b2` | **فعلی** (۲۰۲۶‑۱۲‑۱۶): افزونه‌ی اسکرپر (وارد کردن دستی)، دوبله/زیرنویس دقیق، داده متنی کامل، دانلود پوستر/بنر/تریلر |
| `installer/Cinematec-Mac_1.0.0_x64-setup-no-orphan-index.exe` | ۹٬۲۷۳٬۶۴۳ بایت | `6ce1ff6085f9d54dd5a6ebe89de659018455fb4e6b18caaf8b9105077f8010b2` | توقف موتور باقی‌مانده و بررسی واقعی زنده بودن PID (رفع «ایندکس در حال اجراست» بدون شروع کاربر) |
| `installer/Cinematec-Mac_1.0.0_x64-setup-catalog-search.exe` | ۹٬۲۷۲٬۳۴۱ بایت | `a8bc01ca38d633f4bc488e46746c72c5aa4ab4ea6c43b6be2430211a10ae323e` | عکس خودکار بازیگران از TMDB + جستجوی آرشیو روی کاتالوگ |
| `installer/Cinematec-Mac_1.0.0_x64-setup-full-catalog-fixed.exe` | ۹٬۲۷۱٬۷۹۱ بایت | `29c68854b78e5df31c934260ddba6e0279394681de18681a37763a350e1e9a31` | رفع کرش راه‌اندازی روی DB قدیمی (`no such column: site`) |
| `installer/Cinematec-Mac_1.0.0_x64-setup-full-catalog.exe` | ۹٬۲۷۱٬۳۳۳ بایت | `03fa2b8304f631cbdc6da5bd9df36e4d65e33592740b9a57f79214a3bf9ba166` | ایندکس کامل f2m + zard، کپچا، UTF‑8، مرتب‌سازی کاتالوگ — **کرش راه‌اندازی روی DB قدیمی دارد** |
| `installer/Cinematec-Mac_1.0.0_x64-setup-new.exe` | ۹٬۲۴۹٬۰۱۹ بایت | `b2ef41707586301cce73792229b6866ae933a9ae3d2035bca8608d41dd20df3d` | رفع کپچا/UTF‑8/تکرارنشدن (۲۰۲۶‑۱۲‑۱۵ صبح) |
| `installer/Cinematec-Mac_1.0.0_x64-setup.exe` | ۹٬۱۸۷٬۰۹۱ بایت | `8a69b5613330609ebcc3f8d15bd0a770f58247f123490c958f3bfc546a7ab539` | نسخه اول |

نوع همه: NSIS، نصب per-user، معماری x64.

### زنجیره ساخت (بدون MSVC)

| بخش | مقدار |
| --- | --- |
| Rust | 1.100.1، تولچین/تارگت `x86_64-pc-windows-gnu` |
| کامپایلر C | MinGW-w64 (winlibs، GCC 16.2.0) در `D:\tools\mingw64` |
| رجیستری crates | آینه `rsproxy.cn` در `~/.cargo/config.toml` |
| NSIS / nsis-tauri-utils | خودکار توسط Tauri CLI دانلود شد |
| پوشه build | `D:/tauri-target-gnu` (با `CARGO_TARGET_DIR`) |

```bash
export PATH="/d/tools/mingw64/bin:/c/Users/HDDID/.cargo/bin:/c/Program Files/nodejs:$PATH"
export RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu
export CARGO_TARGET_DIR=/d/tauri-target-gnu
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="/d/tools/mingw64/bin/gcc.exe"
export CC_x86_64_pc_windows_gnu="/d/tools/mingw64/bin/gcc.exe"
export CXX_x86_64_pc_windows_gnu="/d/tools/mingw64/bin/g++.exe"
export AR_x86_64_pc_windows_gnu="/d/tools/mingw64/bin/ar.exe"
npx tauri build --target x86_64-pc-windows-gnu --bundles nsis
```

اسکریپت آماده این زنجیره: `/tmp/build_cine.sh` (خروجی نهایی در
`/d/tauri-target-gnu/x86_64-pc-windows-gnu/release/bundle/nsis/Cinematec Mac_1.0.0_x64-setup.exe`
و کپی آن در `installer/`).

### نکات مخصوص بیلد GNU

* `crate-type` فقط `staticlib` و `rlib` است (بدون `cdylib`)؛ لینکر GNU در ساخت DLL با خطای
  `export ordinal too large` شکست می‌خورد و برای اپ دسکتاپ هم DLL لازم نیست.
* `WebView2Loader.dll` به‌صورت خودکار کنار exe نصب می‌شود (باندلر Tauri آن را اضافه می‌کند).
* هشدار `multiple non-default manifests` در مرحله لینک بی‌خطر است.
* وابستگی‌های exe فقط DLLهای خود ویندوز + `WebView2Loader.dll` است؛ `libgcc`/`libwinpthread`
  وارد باینری نمی‌شوند، پس روی ویندوز ۱۰/۱۱ بدون نصب ابزار اضافه اجرا می‌شود.
* نصب‌کننده در صورت نبود WebView2 Runtime آن را با bootstrapper مایکروسافت نصب می‌کند.

### آنچه تست نشد

رفت‌وآمد کامل داخل پنجرهٔ WebView2 به‌صورت خودکار کلیک نشد (ابزار مرورگر به پنجرهٔ بومی دسترسی
ندارد)؛ اجرای واقعی برنامه فقط تا حد «بالا آمدن پنجره، ساخت SQLite و پاسخ‌گو بودن پردازه» تأیید شد.
برای ساخت MSI هم `--bundles msi` را اجرا کنید (به WiX نیاز دارد و در این محیط فقط NSIS ساخته شد).

## ۱۷. تست‌ها و باگ‌های رفع‌شده

### تست‌های بک‌اند (`cargo test`)

۷۲ تست در `src-tauri/src/backend_tests.rs` و ماژول‌های داخلی (از جمله تست‌های جدید
`catalog_sync_copies_titles_and_merges_both_sites` و `db_init_migrates_legacy_f2m_items_table`). با همان زنجیرهٔ ابزار GNU:

```bash
export PATH="/d/tools/mingw64/bin:/c/Users/HDDID/.cargo/bin:$PATH"
export RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu
export CARGO_TARGET_DIR=/d/tauri-target-gnu
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="/d/tools/mingw64/bin/gcc.exe"
export CC_x86_64_pc_windows_gnu="/d/tools/mingw64/bin/gcc.exe"
export AR_x86_64_pc_windows_gnu="/d/tools/mingw64/bin/ar.exe"
cargo test --target x86_64-pc-windows-gnu --lib
```

پوشش تست‌ها:

| حوزه | چه چیزی بررسی می‌شود |
| --- | --- |
| پایگاه‌داده | اجرای دوبارهٔ migration، حالت WAL، رفت‌وبرگشت کامل اثر با فصل/بازیگر/فایل، `backdrop_url` تهی، مسیر مبدأ بدون `mediaFiles`، حذف آبشاری، هارد نامعتبر |
| جستجو | پرس‌وجو، نوع رسانه، فیلتر بازیگر |
| بازیگران | یکتا بودن و فیلتر آثار هر بازیگر |
| مسیریابی | قالب مسیر، اولویت کشور/دسته، کمبود فضا، دستهٔ ناسازگار، جداکنندهٔ ویندوز/لینوکس |
| اسکنر | پاک‌سازی تگ‌های انتشار (فارسی/انگلیسی)، فصل‌ها، مرتب‌سازی طبیعی، تشخیص انیمیشن، تک‌فایل = فیلم، پوشهٔ بدون ویدیو |
| HTML | JSON-LD (فیلم/نمره/بازیگر) و OpenGraph |
| ابزارها | تنظیمات JSON، پاک‌سازی نام مسیر، اندازهٔ خوانا، پسوند ویدیو، مرتب‌سازی طبیعی |

### تست رابط کاربری (حالت وب)

با `npm run dev` و مرورگر محلی: بارگذاری بدون خطای کنسول، جستجو (۸ → ۱ نتیجه)، باز شدن
«مرتب‌سازی ناقص‌ها»، افزودن عنوان (۸ → ۹)، افزودن هارد (۲ → ۳) و مودال TMDB بدون کلید
(پیام راهنما، بدون کرش).

### باگ‌هایی که در تست پیدا و رفع شدند

1. **نام‌های خیلی بلند** در `sanitize_path_part` کوتاه نمی‌شدند و مسیر ویندوز می‌توانست از حد مجاز
   بگذرد؛ الان تا ۱۰۰ کاراکتر کوتاه می‌شود.
2. **جداکننده‌ها در نام پوشه** بدون فاصله حذف می‌شدند (`Part/Two` → `PartTwo`)؛ حالا به فاصله
   تبدیل می‌شوند (`Part Two`).
3. **نمرهٔ رشته‌ای در JSON-LD** (`"ratingValue": "8.1"`) نادیده گرفته می‌شد و امتیاز صفر می‌ماند؛
   حالا هم عدد و هم رشته (با ممیز فارسی/لاتین) خوانده می‌شود.
4. **اولین اجرای دسکتاپ**: افکت‌های `localStorage` پیش از hydration هارد/بازیگر/پروفایل پیش‌فرض را
   می‌نوشتند و همین باعث می‌شد «مهاجرت یک‌باره» اشتباهاً فعال شود؛ نتیجه، ۲۵ بازیگر بدون هیچ اثری
   در SQLite و نمایش گذرای کتابخانهٔ نمایشی بود. حالا در دسکتاپ حالت اولیه خالی است، نوشتن در
   `localStorage` انجام نمی‌شود و پروفایل پیش‌فرض پس از hydration در SQLite ثبت می‌شود.
5. **دکمه‌های فقط-بومی** («شناسایی هاردهای سیستم» و «انتخاب پوشه») در نسخهٔ وب هم دیده می‌شدند و
   بی‌صدا کار نمی‌کردند؛ حالا فقط در دسکتاپ رندر می‌شوند.
6. **کپچای فیلم‌۲مدیا بی‌صدا خالی می‌ماند:** تصویر با asset protocol و قفل فایل ویندوز بارگذاری
   نمی‌شد؛ حالا Rust تصویر را می‌خواند و به‌صورت data URL برمی‌گرداند (`imageData`).
7. **خطای UTF‑8 کنسول پایتون** (`UnicodeEncodeError` روی cp1252) اجرا را می‌کشت؛ حالا
   `PYTHONUTF8/PYTHONIOENCODING/PYTHONUNBUFFERED` تنظیم می‌شود، پایتون `reconfigure`
   می‌کند و Rust خروجی را خام/lossy می‌خواند.
8. **ورود دوباره به حساب اشتباه:** نام کاربری و رمز از متغیرهای محیطی `FILM2MEDIA_USERNAME` و `FILM2MEDIA_PASSWORD` خوانده می‌شوند و هیچ مقدار پیش‌فرضی در کد نیست.
9. **پشتیبان‌گیری خراب:** `.bak` قبل از بازنویسی `library.json` از محتوای سالم قبلی ساخته
   می‌شود نه از فایل خراب.
10. **ردیف‌های حذف‌شده در DB** بعد از همگام‌سازی باقی می‌ماندند؛ حالا `import_library` آینهٔ JSON است.
11. **«۲۴ تا دونه»:** حالت `--update` قدیمی در اولین صفحهٔ بدون اثر جدید متوقف می‌شد؛ موتور
    کاتالوگ جدید کل صفحات را از sitemap/لیست می‌خواند (بخش ۱۸).
12. **Sitemap ناقص زردفیلم:** سقف ۴۰ نقشه فرزند از ۷۴ نقشه کم بود؛ سقف به ۳۰۰ رسید.
13. **Migration روی DB تازه:** فایل `002_film2media.sql` بعد از `migrate_path_indexes` اجرا
    می‌شد و ALTER روی جدول ناموجود خطا می‌داد؛ ترتیب عوض شد.
14. **پروسهٔ گیرکرده بعد از بستن برنامه:** `f2m_cancel` حالا از pid فایل وضعیت کاتالوگ هم
    استفاده می‌کند و `f2m_status` ردیف‌های `running` قدیمی را `interrupted` می‌کند.
15. **کرش خروج ناگهانی برنامه (نسخه full-catalog):** روی پایگاه‌داده‌های موجود، جدول
    قدیمی `f2m_items` ستون `site` را نداشت؛ چون `CREATE INDEX` روی `(site, year)` هنوز
    در `002_film2media.sql` بود و پیش از `ALTER TABLE` اجرا می‌شد، startup با خطای
    `no such column: site` شکست می‌خورد و با `panic=abort` کد `0xc0000409` می‌داد.
    سه ایندکس ستون‌های جدید از `002` حذف و به `migrate_path_indexes` (پس از افزودن
    ستون‌ها) منتقل شدند. تست جدید: `db_init_migrates_legacy_f2m_items_table`.

---

### دریافت خودکار عکس بازیگران از TMDB

در بخش «بازیگران» دکمهٔ «دریافت خودکار عکس از TMDB» در نوار جستجو/مرتب‌سازی هست.
برای هر بازیگر که `photoUrl` خالی دارد: اگر `tmdbPersonId` دارد مستقیم `tmdb_person_details`،
وگرنه `tmdb_person_search` با نام انگلیسی (یا فارسی) و انتخاب شخص هم‌نام (برای نام لاتین
اولین نتیجه) و ذخیرهٔ عکس در `actors.photo_path_or_url`؛ نام انگلیسی/بیو/ملیت خالی هم
پر می‌شود. پیشرفت و توقف دارد؛ عکس موجود بازنویسی نمی‌شود؛ بدون کلید TMDB غیرفعال است.

## ۱۸. موتور کاتالوگ کامل در دسکتاپ (فیلم‌۲مدیا + زردفیلم)

بخش UI «کاتالوگ فیلم‌۲مدیا و زردفیلم» از موتور `catalog_scraper/` استفاده می‌کند، نه
اسکرپر قدیمی. جریان کار:

```
دکمهٔ «ایندکس کامل / ادامه»
  → catalog_run  (بررسی پروسه زنده → اجرای پایتون در پس‌زمینه)
       args: -m catalog_scraper run-all --sites f2m,zard
             --catalog-dir <app_dir>/catalog --state-dir <app_dir>/state
             --captcha-mode file --metadata-only --skip-trailers
  → خروجی خط‌به‌خط به رویداد f2m-progress و لاگ catalog_run.log
  → UI هر ۲ ثانیه catalog_status (پارس state/catalog_status.json + آمار DB)
  → پایان / توقف تمیز → catalog_sync (فقط‌خواندنی از catalog.sqlite3 → f2m_items)
```

| فایل | نقش |
|---|---|
| `src-tauri/src/commands/catalog.rs` | `find_catalog_root`، `catalog_status`، `catalog_run`، `catalog_sync`، همگام‌سازی titles/assets/people |
| `src-tauri/src/commands/film2media.rs` | کپچای دو مسیره، `pump_lines` مشترک، `f2m_list_items` با فیلتر/مرتب‌سازی، `f2m_cancel` با fallback |
| `src/components/Film2MediaWorkspace.tsx` | صف دو سایت، آمار، فیلتر سایت، مرتب‌سازی، جستجو، پوستر محلی/آنلاین، کپچا |
| `src/lib/desktop/{api.ts,types.ts}` | `getCatalogStatus`، `startCatalogUpdate`، `syncCatalog`، `CatalogStatus`، `CatalogSyncResult` |

### نقشهٔ فیلد در `f2m_items`

- `site`: از روی `sources` در `catalog.sqlite3` → `f2m`، `zard` یا `both` (وقتی هر دو سایت
  یک اثر را داشته باشند).
- `poster_path`: اگر فایل محلی موجود باشد مسیر مطلق asset؛ وضعیت پویا با `convertFileSrc`.
- `poster_url`: اگر فایل محلی نباشد، URL آنلاین پوستر (حالت `--metadata-only`).
- `links_count`: تعداد لینک‌های قابل ذخیره (۴۸۰/۷۲۰) اثر.
- `payload_json`: همهٔ فیلدهای کامل رکورد برای بازگردانی.

### کپچا در دو موتور

| موتور | تصویر | کد |
|---|---|---|
| قدیمی `scraper/film2media` | `f2m/captcha/last_captcha.json` | `f2m/captcha/code.txt` |
| `catalog_scraper` | `state/captcha/last.json` | `state/captcha/code.txt` |

`f2m_latest_captcha` تازه‌ترین فایل موجود از هر دو مسیر را برمی‌گرداند و
`f2m_submit_captcha` کد ۴–۶ رقمی را در هر دو می‌نویسد. در پوشه کاتالوگ، تصویر هم
`state/captcha/captcha_N.png` ذخیره می‌شود.

### تشخیص زنده بودن پروسه

`catalog_status.json` شامل `state`، `site`، `pid`، `stats`، `queue` و `progress` است.
پنجرهٔ heartbeat ۶۰۰ ثانیه است؛ اگر pid زنده باشد یا heartbeat تازه‌تر باشد، `catalog_run`
اجرای دوم نمی‌سازد و UI دکمه را به «در حال اجرا» تغییر می‌دهد. اگر پروسه مرده باشد، صف
ادامه پیدا می‌کند (اجرای تازه روی همان صف)، و ردیف‌های `running` قدیمی `interrupted`
می‌شوند.

### Skip سایت مسدود

اگر `preflight` برای یک سایت Geo‑Block (451) تشخیص دهد، موتور همان سایت را در این اجرا
نادیده می‌گیرد و صفش دست‌نخورده می‌ماند؛ سایت دیگر ادامه می‌دهد.

### تست‌های این بخش

- `catalog_sync_copies_titles_and_merges_both_sites` (Rust): ادغام دو سایت، `site=both`،
  پوستر محلی→مطلق، پوستر آنلاین→`poster_url`، بازیگران/کشور/ژانر، idempotent و حذف
  ردیف‌های حذف‌شده.
- تست پایتون (`/tmp/test_catalog_engine.py`): تشخیص duplicate بدون تماس شبکه، سه‌بار تلاش
  مجدد، بازگشت به صف با `requeue_items`.
- اجرای زنده f2m با ۳ آیتم: ۳ اثر، ۹ لینک، ۱۱٬۲۴۱ URL در صف.

> تست زنده زردفیلم از این اتصال ممکن نبود (HTTP 451؛ نیاز به IP ایران).

## نسخه ۱.۱.۰ — ذخیره‌سازی قابل جابه‌جایی، ترمیم آرشیو و متادیتای توصیه‌گر

- **ریشه مشکل ذخیره نشدن رسانه:** اجرای قبلی در حالت فقط‌متادیتا بود؛ ۱۴٬۴۳۲ پوستر،
  ۱۴٬۴۲۸ بنر و ۱۱٬۴۵۵ تریلر با وضعیت `pending` مانده بودند و مرحله‌ی ترمیم وجود نداشت.
- **مسیر ذخیره‌سازی:** کلید `storage_dir` در `settings.json` (خالی = `app_dir/catalog`).
  در کارت «مسیر ذخیره‌سازی و سلامت آرشیو» دکمه‌ی «تغییر مسیر ذخیره‌سازی» پوشه را عوض می‌کند و
  در asset protocol باز می‌کند. همه‌ی مسیرها در دیتابیس نسبی‌اند، پس انتقال پوشه کافی است.
- **گزارش سلامت:** تعداد آثار/ایرانی، پوستر و تریلر روی دیسک، در انتظار/خطا و فایل‌های گم‌شده.
- **ترمیم:** دکمه‌ی «ترمیم و دانلود موارد جاافتاده» (`catalog_repair_run` → فاز `repair`)
  فیلدهای مشتق‌شده را برای همه رکوردها می‌سازد، افراد تکراری را ادغام و رسانه‌های
  جاافتاده را با اولویت آثار ایرانی دانلود می‌کند؛ فایل‌ها قبل از `ok` شدن اعتبارسنجی می‌شوند.
- **تطبیق آنی لینک:** کارت «پیدا کردن آنی اثر از روی لینک یا نام فایل» (`catalog_match_url`).
- **ادغام بازیگران:** بخش «ادغام دستی بازیگران و عوامل تکرارشده» (`catalog_people_list`،
  `catalog_people_merge`).
- **متادیتای توصیه‌گر:** `media_type`، `animation_type`، `anime_type`، `is_anime`،
  `is_iranian`، `plot_fa` + ایندکس‌های ترکیبی و FTS5؛ اسکیمای ۳ با مهاجرت خودکار.
- مستندات: `SCRAPER_PLUGIN_LOCK.md` و بخش ۱۰ در `SCRAPER_PLUGIN_GUIDE.md`.

| `installer/Cinematec-Mac_1.1.1_x64-setup-repair-stop-fix.exe` | ۹٬۳۲۰٬۰۸۰ بایت | `62e9f70f30fb7a74ec16bf6da3a079ce4c8fe9d802a295cd84ee3145dfafe9fb` | (۲۰۲۶‑۱۲‑۱۶): اصلاح دکمه توقف، تشخیص بهتر تریلر `.t.mp4`، گزارش شفاف تعداد دانلود جدید |
| `installer/Cinematec-Mac_1.1.2_x64-setup-continuous-scrape.exe` | ۹,۳۲۰,۹۰۹ بایت | `08026846640a189a7c2b8b5ff6ea8e84d12578be66bac908b1ae1babce1c4226` | (۲۰۲۶‑۱۲‑۱۶): اسکرپ و دانلود بی‌وقفه تا دکمه توقف |
| `installer/Cinematec-Mac_1.1.3_x64-setup-parallel-tmdb-errors.exe` | ۹٬۳۳۵٬۳۰۹ بایت | `2ebda1fc4b40702857d6b103ed0f5944dd056bd5b9f9a11e9a57bcc836d593f6` | **فعلی** (۲۰۲۶‑۱۲‑۱۷): موتور موازی، TMDB، تریلر embed، لیست خطاها و انتقال کامل ذخیره‌سازی |

## نسخه ۱.۱.۳ — نمایش رسانه، انتقال کامل، موتور موازی، TMDB و خطاها

- **نمایش تصاویر:** پوشه‌ی `storage_dir` در `initialize` و بعد از هر تغییر مسیر به asset
  protocol اضافه می‌شود؛ بنابراین پوستر/بنر بعد از بازکردن دوباره‌ی برنامه هم نمایش داده
  می‌شوند. در UI اگر فایل محلی خطا داد، پوستر آنلاین و بعد جایگزین خالی استفاده می‌شود.
- **تغییر مسیر ذخیره‌سازی:** `catalog_set_storage_dir` موتور را متوقف می‌کند، WAL را
  checkpoint می‌زند، کل پوشه را کپی و بررسی می‌کند و فقط بعد از موفقیت پوشه‌ی قبلی را خالی
  می‌کند. مقصدی که `catalog.sqlite3` دارد رد می‌شود و پیام فارسی برمی‌گرداند.
- **موتور موازی:** `catalog_scraper/pipeline.py` — worker جدا برای `f2m`، `zard` و TMDB،
  استخر ۸ worker تصویر و ۴ worker تریلر، claim اتمی با lease، توقف تمیز با `stop.flag`.
  `catalog_run`/`catalog_repair_run` کلید TMDB، پراکسی HTTP لوکال و مسیر `yt-dlp` را پاس
  می‌دهند.
- **تریلر و تکمیل:** اسکیمای ۴ با جدول `errors`، ستون‌های `lease_until`/`error_kind` و نمای
  `v_catalog` با `is_complete`. شرط تکمیل شامل تریلر `ok` یا ردیف `none` است. تریلر embed
  با `yt-dlp` و پراکسی رفت می‌شود.
- **TMDB:** `catalog_scraper/tmdb.py` فقط فیلدهای خالی را پر می‌کند و منبع `tmdb` را ثبت
  می‌کند؛ فقط از `tmdb_proxy` می‌رود.
- **خطاها:** فرمان‌های `catalog_errors` و `catalog_errors_retry`، تب «خطاها» با فیلتر و
  شمارش و دکمه‌ی «تلاش دوباره»، و شمارنده‌های کامل/ناقص/خطا برای هر سه منبع
  (`f2mComplete`/`f2mIncomplete`/`f2mErrors`، `zard...`، `completeTitles`/`tmdbErrors`).
- **ادغام داده‌ها:** `scripts/merge_catalog_dbs.py` با بکاپ قبلی از هر دو دیتابیس و کپی
  فایل‌های رسانه بدون بازنویسی.
- **تست‌ها:** ۴۶ تست پایتون، `tsc --noEmit`، `npm run build:web` و `cargo check` پاس.
  یک اجرای محدود روی کپی دیتابیس برای مهاجرت ۳→۴ و `repair --metadata-only` انجام شد؛
  تست زنده‌ی شبکه به‌خاطر کپچا و HTTP 451 زردفیلم کامل نشد.