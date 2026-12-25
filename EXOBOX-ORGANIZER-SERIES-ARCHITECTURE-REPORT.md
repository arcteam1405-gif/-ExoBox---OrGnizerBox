# EXOBOX — گزارش اصلاح معماری Organizer و هوش سریال‌ها

تاریخ: ۲۰۲۶-۱۲-۲۵ · شاخه: `feature/storage-completion` · پایه شروع: `2cdd347` · `main`: `b95e0de` (تغییرنکرده)

برچسب‌ها: **VERIFIED** (روی ویندوز واقعی دیده شده) · **TESTED (AUTOMATED)** (تست خودکار پاس) · **IMPLEMENTED, NOT VERIFIED** · **PARTIALLY IMPLEMENTED** · **NOT IMPLEMENTED** · **BLOCKED**

> نصب ویندوز و تست GUI در این VM لینوکسی ممکن نیست؛ هیچ موردی در این گزارش VERIFIED نیست مگر صریحاً نوشته شود.

---

## 1. وضعیت اولیه Git و Commit

| مورد | مقدار |
|---|---|
| شاخه کاری | `feature/storage-completion` |
| HEAD محلی/ریموت در شروع | `2cdd347` (همگام، worktree تمیز) |
| `main` روی ریموت | `b95e0de` (`Create agent bug list` روی `9e490bf`) — نه fetch/merge شد، نه تغییر |
| Remote | `https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox.git` |
| کامیت‌های کد این مأموریت | `acf6259` (بک‌اند: برگ فایل/فصل)، `214cf8f` (هویت سریال/مسیر/گیت انتقال)، `88aef5e` (رفع `parse_folder_name` پس از شکست CI اول) |
| کامیت مستندات | کامیت `[skip ci]` بعدی (همین گزارش + Roadmap + CHANGELOG) |

بدون Reset، Clean، Force-push، حذف شاخه یا بازنویسی تاریخچه. هیچ داده واقعی/آرشیو/هاردی لمس نشد؛ همه تست‌ها روی فایل‌های موقت ساختگی اجرا شدند.

---

## 2. Stage A — ممیزی و بازتولید مشکلات (ریشه‌ها)

### BUG-01 — تجمیع سریال و هویت قسمت‌ها — **ریشه اثبات شد؛ IMPLEMENTED / TESTED (AUTOMATED لایه TS)**
- `buildMediaItem` در `src/components/organizer/model.ts` برای **هر فایل** یک `MediaItem` مستقل با `id = mediaIdForPath(path)` می‌سازد (هویت پایدار بر اساس مسیر) و `seriesId = title.id`، `seasonNumber`، `episodeNumber`، `seasons=[یک فصل با episodeFiles=[همان فایل]]` می‌گذارد. پس هر قسمت شناسه مستقل و هویت سریال مشترک دارد.
- اما **ریشه اصلی از بین رفتن قسمت‌ها**: `identity_matches` در `src-tauri/src/commands/media.rs` دو رکورد را بر اساس `title + media_type + year` (و `target_folder_path` یکسان) «یک اثر» می‌دید. همه قسمت‌های یک سریال عنوان/نوع/سال یکسان داشتند و `targetFolderPath` پیش‌نمایش هم پوشه سریال بود → `upsert_item` قسمت دوم را با رکورد قسمت اول ادغام می‌کرد، `id` قسمت جدید را حذف می‌کرد و `enqueue_transfer_job` با همان `id`ِ حذف‌شده شکست می‌خورد. نتیجه: فقط قسمت اول ثبت می‌شد.
- لایه تجمیع منطقی نداشت: `MediaItem[]` فقط فهرست خطی بود.

### BUG-02 — اختلاف مسیر پیش‌نمایش و مقصد واقعی — **ریشه اثبات شد؛ IMPLEMENTED / TESTED (AUTOMATED)**
- دو پیاده‌سازی مستقل از یک قاعده وجود داشت: `buildPlanForDrive` در TS (`driveOrganizer.ts`) و `build_relative_path` در Rust (`drives.rs`).
- اختلاف‌های واقعی پیدا شده: `sanitizePathPart` در TS کاراکترهای غیرمجاز را **حذف** می‌کرد (`Part/Two` → `PartTwo`) ولی Rust آن‌ها را به فاصله تبدیل می‌کرد (`Part Two`)؛ TS سقف ۱۰۰ کاراکتر و حذف نقطه پایانی و پیشوند `کودکان/` را نداشت؛ TS فقط `/` را جداکننده می‌دانست، Rust `\` را هم؛ TS سال `0`/منفی را وارد مسیر می‌کرد.
- Frontend در `handleExecute` آیتم را `upsert` می‌کرد و Backend مسیر را از رکورد دوباره می‌خواند؛ هیچ مقایسه‌ای با پیش‌نمایش نبود و اگر upsert رکورد را با `id` دیگری ادغام می‌کرد، صف با `id` قدیمی ساخته می‌شد یا مقصد پنهانی تغییر می‌کرد.

### BUG-03 — بازنویسی/حذف اطلاعات فصل در دیتابیس — **ریشه اثبات شد؛ IMPLEMENTED / TESTED (AUTOMATED Rust CI — بخش ۹)**
- در `insert_item` (`media.rs`) عبارت `DELETE FROM seasons WHERE media_id = ?` و سپس درج مجدد با `INSERT OR REPLACE` وجود داشت. ورودی ناقص (بدون seasons یا با یک فصل) همه ردیف‌های فصل و `episode_files_json` و `folder_path` ذخیره‌شده را حذف می‌کرد.
- این رفتار همراه با ادغام اشتباه BUG-01 باعث حذف قسمت‌های قبلی می‌شد.

### BUG-04 — پوشه‌های دارای نقطه اشتباه «فایل» فرض می‌شدند — **ریشه اثبات شد؛ FIXED / TESTED (AUTOMATED)**
- `is_file_leaf` دقیقاً `!raw_name.is_empty() && value.eq_ignore_ascii_case(raw_name) || value.contains('.')` بود؛ هر جزء آخر مسیر با نقطه (مثل `Dark.2024` وقتی مسیر نسبی فقط پوشه باشد) به‌عنوان فایل حذف می‌شد و شواهد پوشه (عنوان/سال) از دست می‌رفت.
- `build_folder_context` هر عنوان پوشه‌ای را می‌پذیرفت؛ پوشه عددی مثل `01` می‌توانست نامزد عنوان سریال شود.
- TS `folderContextForPath` فقط `S01`/`Season 1`/`فصل` را در پوشه می‌شناخت و `Dark.S01` را نمی‌فهمید (واگرایی با Backend).

### یافته‌های تکمیلی
- `analyzeVersions` سریال‌های با قسمت نامشخص را همه در یک گروه `episode=null` می‌ریخت و فایل extra را هم می‌توانست وارد گروه قسمت کند.
- `upsert_media_item` شناسه ذخیره‌شده را برنمی‌گرداند؛ Frontend نمی‌فهمید رکوردش ادغام شده است.
- `enqueue_transfer_job` هیچ گیتی برای سریال ناقص/نامطمئن و هیچ بررسی مقصد پیش‌نمایشی نداشت.

---

## 3. معماری هدف و مدل منطقی (Stage B)

```
Catalog/Manual Title (series_id = هویت پایدار سریال)
  └── Season NN (SeasonInfo.season_number؛ نامشخص = بدون Season جعلی)
        └── Episode NN (episode_number)
              └── MediaItem per file (id = org-<hash(path)>، کیفیت/دوبله/زیرنویس)
```

- **بدون تغییر Schema و بدون Migration جدید**: جدول `seasons` (با `UNIQUE(media_id, season_number)` و `episode_files_json`)، ستون‌های افزایشی قبلی `series_id/season_number/episode_number/episode_title/media_role` و `media_items` همان‌ها می‌مانند. Migrationهای قبلی تغییر نکردند؛ `SCHEMA_VERSION` تغییر نکرد (۴ باقی ماند).
- هر فایل Organizer رکورد مستقل خود را نگه می‌دارد (سازگاری کامل با رکوردهای قدیمی و شناسه‌ها). چند نسخه از یک قسمت (کیفیت/دوبله/زیرنویس) رکوردهای جدا با `series_id + season + episode` یکسان‌اند و در لایه منطقی زیر یک Episode جمع می‌شوند.
- `aggregateSeries(items)` در `model.ts` درخت منطقی `SeriesTree → Season → Episode → files[]` + `extras[]` می‌سازد: فصل/قسمت نامشخص در سبد `null` (آخر) می‌ماند؛ دو فایل با قسمت نامشخص هرگز یک قسمت جعلی نمی‌سازند؛ `mediaRole == extra` وارد قسمت‌ها نمی‌شود.
- `identity_matches` دیگر فایل‌های فیزیکی مختلف (`source_path` یا `primary_file_path` متفاوت) را ادغام نمی‌کند؛ حتی با `tmdb_id` یکسان، ابتدا تفاوت فایل بررسی می‌شود. سریال‌ها با `series_id` یا فصل/قسمت متفاوت ادغام نمی‌شوند. رکوردهای قدیمی بدون مسیر مبدأ رفتار قبلی را دارند.
- `seasons` در `insert_item` افزایشی و idempotent شد: ردیف‌های موجود خوانده می‌شوند، `episode_files_json` اجتماع می‌شود (حفظ ترتیب، حذف تکراری بدون حساسیت حروف)، `episode_count` هرگز کم نمی‌شود (`max`)، `folder_path`/`folder_name` معتبر حفظ می‌شوند، هیچ `DELETE FROM seasons` وجود ندارد. همه در همان تراکنش `insert_item`.
- `upsert_item`/`upsert_media_item` اکنون **شناسه ذخیره‌شده** را برمی‌گردانند؛ Frontend در Organizer اگر شناسه برگشتی با `item.id` یکی نباشد، صف نمی‌سازد و خطا نشان می‌دهد.

---

## 4. تغییرات بر اساس فایل (Stage C/D/E)

| فایل | دلیل تغییر |
|---|---|
| `src-tauri/src/commands/organizer/series.rs` (جدید، فقط `std`) | قواعد خالص و تست‌پذیر: `is_file_leaf` با پسوند واقعی مدیا و تطبیق نام فایل/بدون پسوند، `folder_title_candidate` (عنوان پوشه باید حرف داشته باشد)، `merge_episode_files`/`merge_episode_count`، `normalize_destination_text`/`same_destination_text`، `organizer_series_block_reason` (گیت انتقال سریال Organizer). |
| `src-tauri/src/commands/organizer/normalize.rs` | تابع خالص `parse_folder_name` (پوشه‌ها فقط پسوند واقعی مدیا را از دست می‌دهند؛ `Series.Name` → `Series Name`) و تست آن؛ رفتار `parse_release_name` برای نام فایل‌ها بدون تغییر. |
| `src-tauri/src/commands/organizer.rs` | `pub mod series`؛ `is_file_leaf` به ماژول خالص وصل شد؛ `build_folder_context` از `parse_folder_name` استفاده می‌کند و عنوان عددی/دارای نشانه قسمت را نامزد عنوان نمی‌داند؛ ۵ تست جدید Rust در `organizer::tests` (برگ فایل/پوشه نقطه‌دار، پوشه `Dark.2024`، ۵ قسمت Dark در DB، عدم ادغام دو فایل هم‌نام، مسیرهای مقصد سریال/فیلم). |
| `src-tauri/src/commands/media.rs` | `identity_matches` ایمن (فایل فیزیکی/episode/series)؛ `insert_item` حفظ و ادغام افزایشی فصل‌ها به‌جای DELETE؛ `merge_media` اجتماع `episode_files`؛ `upsert_item` و `upsert_media_item` برگرداندن شناسه. |
| `src-tauri/src/commands/transfer_queue.rs` | `enqueue_transfer_job` پارامتر اختیاری `expected_destination` (camelCase: `expectedDestination`)؛ محاسبه مقصد معتبر در Backend و توقف اگر با پیش‌نمایش یکی نیست؛ گیت سریال Organizer (هویت سریال/نقش قسمت/شماره قسمت/فصل نامعتبر)؛ آیتم‌های قدیمی غیر `org-` دست‌نخورده. |
| `src/components/organizer/model.ts` | `aggregateSeries`، `seriesIdentityOf`، `isSeriesMediaItem`، `seriesTransferBlockReason` (هم‌قاعده با Rust)، `embeddedSeasonFromFolderName` برای پوشه‌های `Dark.S01`/`Dark Season 2`، اصلاح `analyzeVersions` (قسمت نامشخص/extra گروه جعلی نمی‌سازد). |
| `src/utils/destinationPlan.ts` (جدید، خالص) | نسخه واحد TS قواعد مسیر: `sanitizePathPart` آینه‌ی `fsutil::sanitize_path_part`، `buildPlanForDrive` با جداکننده `\`/`/`، سال فقط `> 0`، پیشوند `کودکان/` مطابق `resolve_kids`، `sameDestinationPath`، `destinationFileFor`، `getDriveCategoryKey`/`getCategoryLabelFa`. بدون import تاوْری تا تست‌پذیر باشد. |
| `src/utils/driveOrganizer.ts` | همان توابع از `destinationPlan.ts` دوباره صادر/استفاده می‌شوند (سازگاری importهای موجود). |
| `src/lib/desktop/api.ts` | `enqueueTransferJob` پارامتر `expectedDestination`؛ `upsertLibraryItem` برمی‌گرداند `Promise<string>` (شناسه ذخیره‌شده). |
| `src/components/OrganizerWorkspace.tsx` | `previewRows` شامل `blockedReason` و `destinationFile` از تابع مشترک؛ هشدار/خطای نامطمئن بودن سریال؛ `handleExecute` ردیف مسدود را وارد صف نمی‌کند، شناسه برگشتی upsert را بررسی می‌کند و `expectedDestination: row.plan.fullDisplayPath` می‌فرستد. |
| `scripts/organizer-series-architecture-test.ts` (جدید) | ۱۰ بررسی معماری سریال/نسخه/مسیر/گیت (بخش ۵). |
| `.github/workflows/windows-release.yml` | مرحله جدید «Organizer series architecture checks» پس از بررسی‌های path integrity. |
| `src-tauri/transfer_engine/`, `mover.rs` | **بدون تغییر**؛ همه قابلیت‌های موتور (no-overwrite، فضای واقعی، هویت Volume، Copy/Move، Pause/Resume/Skip/Retry/Recovery، SHA-256، Trash، Journal، Finalizer) حفظ شدند. |

### تغییرات دیتابیس
- **هیچ تغییری در Schema یا Migration**: بدون ستون/جدول جدید، بدون تغییر `SCHEMA_VERSION`، بدون حذف رکورد. تنها رفتار نوشتن `seasons` افزایشی/ادغامی شد و `media_items` با همان ستون‌های قبلی ذخیره می‌شود.

---

## 5. تست‌های جدید

### Rust خالص (`organizer/series.rs` + `normalize.rs`) — روی همین Linux VM اجرا شد
`rustc --edition 2021 --test` با harness موقت: **۱۸ تست پاس** = ۱۰ تست `normalize` (شامل `folder_names_keep_trailing_words_and_dotted_seasons`) + ۸ تست `series`:
- `dotted_folders_are_not_files`، `real_file_leaves_are_recognized`، `leaf_detection_works_for_required_path_shapes` (شامل `Dark.S01/01.mkv`، `Dark.S02/01.mkv`، `Dark.2024`، `Movie.2024`، `My.Series.Release/episode.mkv`، `Breaking.Bad.S01E01.mkv`، `Series.Name/Season 01/01.mkv`)
- `folder_title_candidates_require_letters`، `episode_file_merge_is_additive_and_idempotent`، `episode_count_never_shrinks`، `destination_text_comparison_ignores_case_and_slashes`، `series_transfer_gate_blocks_only_uncertain_organizer_series`

### Rust داخل crate (`organizer::tests`، در CI ویندوز اجرا می‌شود)
- `file_leaf_and_dotted_folder_context_are_correct` — همه موارد بخش BUG-04 + مسیر مطلق بدون relativePath + پوشه نسبی نقطه‌دار + پوشه عددی `01`
- `dotted_year_folder_does_not_invent_season_or_lose_title` — `Dark.2024/01.mkv` → `needs_review`، بدون فصل جعلی، بدون قسمت حدسی
- `series_episodes_keep_identity_and_seasons_survive_reupsert` — ۵ قسمت Dark در DB: ۵ رکورد مستقل با `series_id` مشترک؛ re-upsert ناقص فصل‌ها را حفظ می‌کند؛ اجتماع فایل‌ها و `episode_count=2`؛ idempotent؛ قسمت‌های دیگر دست‌نخورده
- `different_source_files_with_same_title_year_are_not_merged` — دو فیلم هم‌عنوان/سال با مسیر متفاوت دو رکورد می‌مانند
- `destination_plan_keeps_series_together_and_avoids_fake_season` — Dark S01/S02 زیر یک پوشه، فصل نامشخص بدون `Season`، Kizilcik Serbeti (2023)/Season 05، فیلم بدون فصل، `سایر کشورها`، پاک‌سازی `Part/Two: Test...` → `Part Two Test`

### TypeScript (`scripts/organizer-series-architecture-test.ts`) — روی همین VM اجرا شد
**۱۰ بررسی پاس:**
1. Dark (۵ فایل، ۲ فصل) → ۵ شناسه پایدار، یک `seriesId`، ۵ قسمت منطقی، ۲ فصل، بدون قسمت تکراری
2. بازسازی با ترتیب دیگر → همان شناسه‌ها و شمارش‌ها
3. دو نسخه قسمت ۱ + یک نسخه قسمت ۲ → ۲ قسمت، ۳ فایل، دو نسخه با audio `dubbed`/`sub`، بدون تکراری
4. فصل نامشخص → سبد `null` جدا، مسیر بدون `Season 01`
5. دو فایل با قسمت نامشخص → دو قسمت/گروه جدا (نه یکی)
6. Extra/Trailer → در `extras`، نه قسمت
7. گیت انتقال سریال: نامطمئن/بدون قسمت/بدون هویت/extra مسدود؛ فصل نامشخص مجاز؛ فیلم آزاد
8. مسیر پیش‌نمایش = قواعد Backend برای سریال/فیلم/عنوان پاک‌سازی‌شده + `sameDestinationPath`
9. `Dark.S01/01.mkv` فصل ۱؛ `Dark.2024/01.mkv` فصل ندارد و قسمت حدس زده نمی‌شود
10. Override دستی فصل/قسمت بر پوشه و نام فایل مقدم است

---

## 6. نتایج واقعی تست‌ها (اجرا شده روی این VM)

| بررسی | نتیجه |
|---|---|
| `rustc --test` harness (`normalize` + `series`) | **PASS — 18 passed, 0 failed** |
| `npx tsx scripts/organizer-series-architecture-test.ts` | **PASS — 10 checks** |
| `npx tsx scripts/organizer-path-integrity-test.ts` | **PASS — 17 checks** |
| `npx tsc --noEmit` | **PASS (exit 0)** |
| `npm run build:web` | **PASS (Vite build)** |
| `git diff --check` | **PASS** |
| `rustfmt --emit stdout` (parse) روی ۴ فایل تغییرکرده Rust | **PASS** |
| `cargo check/test` crate اصلی روی Linux | **BLOCKED** — `glib-2.0`/WebKitGTK نصب نیست و crates وابسته offline در دسترس نیست؛ کامپایل/تست واقعی در CI ویندوز |
| CI ویندوز run `51723260864` روی `88aef5e` | **SUCCESS** در همه مراحل تست/بیلد/نصاب (جزئیات بخش ۱۰)؛ run اول `51722105128` فقط یک تست جدید را شکست داد و در `88aef5e` رفع شد |

---

## 7. Stage F — رگرسیون و CI ویندوز

CI ویندوز همان مراحل قبلی را اجرا می‌کند (TypeScript check، Organizer path integrity، Organizer series architecture، Web build، TransferEngine tests، Main Tauri Rust check، Core Rust tests شامل `organizer::tests` جدید، بیلد NSIS/MSI) و اکنون مرحله `npx tsx scripts/organizer-series-architecture-test.ts` هم اضافه شده است.

- **Run اول `51722105128` روی `214cf8f`: failure.** همه مراحل TypeScript/Organizer checks/Web build/TransferEngine/Main Tauri check و ۴ تست جدید Rust پاس شدند؛ فقط `file_leaf_and_dotted_folder_context_are_correct` شکست خورد: `parse_release_name("Series.Name")` پسوند `.Name` را پسوند فایل می‌دید و عنوان `Series` می‌شد.
- **اصلاح (`88aef5e`):** تابع خالص `normalize::parse_folder_name` اضافه شد که برای پوشه‌ها فقط پسوندهای واقعی مدیا را حذف می‌کند؛ `build_folder_context` از آن استفاده می‌کند؛ تست `folder_names_keep_trailing_words_and_dotted_seasons` اضافه شد. Run دوم CI روی `88aef5e` آغاز شد.

وضعیت نهایی CI و نصاب‌ها: **بخش ۱۰ — run `51723260864` موفق؛ build 27.**

---

## 8. وضعیت نصب و GUI ویندوز — **BLOCKED / NOT VERIFIED**
- نصب نصاب جدید، باز کردن Organizer و اجرای سناریوی سریال چندفصلی روی ویندوز واقعی در این VM ممکن نیست.
- هیچ فایلی از آرشیو واقعی خوانده، منتقل یا حذف نشد؛ هیچ انتقال واقعی انجام نشد.
- برای تأیید ویندوز: نصب نصاب پس از بکاپ DB/تنظیمات، اسکن یک کپی از داده، بررسی پیش‌نمایش `Dark/Season 01|02`، اجرای Copy Only روی هارد آزمایشی، مقایسه مسیر واقعی با پیش‌نمایش، و بررسی صف/Pause/Resume/Recovery.

---

## 9. مشکلات و محدودیت‌های باقی‌مانده
- **فصل نامشخص**: گیت انتقال برای قسمت با فصل نامشخص مجاز است (بدون ساخت `Season 01`)؛ اگر سیاست مالک محصول مسدودکردن کامل باشد، یک پرچم در `series.rs` و `model.ts` کافی است.
- **Conflict per-field Source/Confidence**: `title_source/season_source/episode_source` و `conflicts` موجودند و تضاد فصل/نوع/متادیتا `needs_review` می‌شود، اما هر فیلدCountry/Year به‌صورت جداگانه Source/Confidence ساختاریافته ندارد؛ نام پوشه فقط به‌عنوان شاهد اضافه به keys می‌رود (نه انتخاب کورکورانه).
- **Merge/Split تطبیق‌ها** (O-8 در Backlog) پیاده نشد.
- **تشخیص تکراری با Hash** (EXO-015) و **نسخه‌های چندگانه با شاهد FFprobe** هنوز کامل نیستند؛ تفکیک دوبله/زیرنویس بر پایه نام فایل و `release.audio/subtitle` است.
- بهبود in-place مسیرهای ذخیره‌شده قدیمی (رکوردهایی که قبلاً با BUG-01 ادغام شده‌اند): این اصلاح از ادغام‌های آینده جلوگیری می‌کند؛ رکوردهای قدیمی حذف/تغییر داده نمی‌شوند و در صورت نیاز باید با پیش‌نمایش و تصمیم کاربر بازیابی شوند.
- کامپایل crate اصلی و اجرای تست‌های `organizer::tests` جدید فقط در CI ویندوز ممکن است.

---

## 10. نتیجه CI ویندوز و Build (تکمیل‌شده پس از پایان run)

- **Run اول** https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/runs/51722105128 روی `214cf8f`: failure فقط در یک تست جدید (`Series.Name` → `Series`)؛ اصلاح در `88aef5e`.
- **Run دوم (نهایی)** https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/runs/51723260864 روی `88aef5e`: **completed / success — TESTED (AUTOMATED) در CI ویندوز.** مراحل موفق: TypeScript check، Organizer path integrity checks، Organizer series architecture checks، Web production build، TransferEngine tests، Main Tauri Rust check، Core Rust tests (organizer شامل ۵ تست جدید، scanner، video_role، trash، mover، files)، Build Windows NSIS installer، Build Windows MSI installer، Collect/Upload artifacts، Publish rolling prerelease.
- کامیت build: `88aef5e09b9470ad9f77ac9c1199a959fe26e899`؛ شماره build انتشار: **27** (`EXOBOX Windows development - 1.2.0 (build 27)`، tag `windows-latest`).
  - `EXOBOX-Setup-windows-x64.exe` — 9,925,692 بایت — SHA-256 `ecea2214ce32f60009d5acc8523d26ace4b9e00a6b0ecbd0348b586594a51f64`
  - `EXOBOX-Setup-windows-x64.msi` — 11,399,168 بایت — SHA-256 `7ff1f4f79fb3615e47b859bcd71bbb10e58ef191de7b16bf459da4e5b3d50f72`
- نصب این نصاب‌ها روی سیستم ویندوزی و تست GUI انجام **نشد** (BLOCKED در این VM)؛ موفقیت Build به معنی VERIFIED بودن قابلیت نیست.

---

## 11. Commitها و وضعیت نهایی شاخه
- `acf6259` — `fix(organizer): correct dotted-folder detection and merge seasons additively`
- `214cf8f` — `fix(organizer): aggregate series identity, mirror preview path and enforce destination before enqueue`
- `88aef5e` — `fix(organizer): parse folder names without stripping title words as extensions`
- مستندات: کامیت بعدی با `[skip ci]` (همین گزارش، Roadmap، CHANGELOG)
- Push فقط به `feature/storage-completion` (fast-forward)؛ `main` دست‌نخورده (`b95e0de`).

## 12. معیار پذیرش (وضعیت واقعی)
| معیار | وضعیت |
|---|---|
| هویت منطقی پایدار هر سریال | **TESTED (AUTOMATED لایه TS)**؛ Backend حفظ `series_id` در CI |
| اتصال فصل و قسمت به سریال/فصل صحیح | **TESTED (AUTOMATED)** |
| عدم گروه‌بندی اشتباه نسخه‌های یک قسمت | **TESTED (AUTOMATED)** |
| عدم از دست رفتن داده در ثبت مجدد | **TESTED (AUTOMATED در CI)** — `series_episodes_keep_identity_and_seasons_survive_reupsert` پاس |
| پوشه‌های نقطه‌دار اشتباه تفسیر نشوند | **TESTED (AUTOMATED Rust/TS)** |
| عنوان/سال/کشور بدون حدس وارد مسیر شوند | **PARTIALLY IMPLEMENTED** (کشور/سال/عنوان از کاتالوگ؛ نگاشت دستی سریال‌های قدیمی ایرانی EXO-004b باقی است) |
| Preview == Actual Destination | **IMPLEMENTED + TESTED (AUTOMATED)؛ گیت Backend در CI** |
| عدم بازنویسی مقصد | حفظ‌شده از موتور (تست‌های موتور در CI) |
| عدم از دست رفتن مبدأ در خطا | حفظ‌شده از موتور (بدون تغییر) |
| سالم ماندن قابلیت‌های TransferEngine | موتور/`mover.rs` تغییر نکردند؛ تست‌های CI |
| تست‌های جدید و رگرسیون | **TESTED (AUTOMATED)** — محلی + CI run `51723260864` |
| Build ویندوز | **VERIFIED در CI** — run `51723260864` موفق، build 27؛ نصاب‌های NSIS/MSI ساخته شدند |
| نصب و GUI ویندوز | **BLOCKED / NOT VERIFIED** |
| گزارش و Handoff | همین گزارش + Roadmap + CHANGELOG |
