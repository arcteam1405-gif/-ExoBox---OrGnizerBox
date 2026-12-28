# EXOBOX 1.2.0 — Stage B (فاز ۱) گزارش تکمیل موتور شناسایی هوشمند و اتصال به Organizer UI

تاریخ: ۲۰۲۶-۱۲-۲۵ · شاخه: `feature/storage-completion` · HEAD پایه (شروع این ادامه): `b2590e7`

> وضعیت: کد و تست‌ها commit و push شدند (`ea1a0e7`، `22b6499`)؛ `main` دست‌نخورده (`b95e0de`). CI ویندوز run #28 روی `22b6499` **completed / success** و release build 28 منتشر شد. هیچ انتقال/تغییر نام/حذف فایل واقعی و هیچ تغییر Schema/Migration/TransferEngine/Trash انجام نشد. GUI ویندوز **NOT VERIFIED** است.

## ۱. وضعیت واقعی GitHub در شروع این ادامه

- مخزن: `arcteam1405-gif/-ExoBox---OrGnizerBox`
- Remote `feature/storage-completion` در شروع: `b2590e7`؛ HEAD محلی: `b2590e7`؛ اختلاف: `0 0`.
- `main` روی ریموت: `b95e0de` — فقط fetch/خوانده شد و تغییر نکرد.
- CI قبلی: run #27 روی `88aef5e` موفق؛ تغییرات Stage B قبلی در working tree بودند (commit نشده) و حفظ شدند.
- فایل‌های Handoff قبلی (`EXOBOX-HANDOFF.md`، `EXOBOX-STATE.md`، `EXOBOX-NEXT.md`، `EXOBOX-LOG.md`، `.vibe-changes/`) وجود نداشتند؛ `.vibe-changes/` همچنان BLOCKED است (مخزن خصوصی بدون دسترسی). نسخه‌های ریشه در این نشست ساخته شدند.

## ۲. باگ‌های کشف‌شده در بررسی Diff Agent قبلی و ریشه/اصلاح

| # | مشکل | ریشه | اصلاح |
|---|---|---|---|
| 1 | `Series Name/Season 1/episode.mkv` عنوان/فصل پوشه را از دست می‌داد | نام عمومی `episode` عنوان معتبر شمرده می‌شد؛ فصل پوشه فقط با وجود شاهد قسمت چسبانده می‌شد | `series::is_generic_title`؛ در `identify_with_pool` نام عمومی با عنوان پوشه جایگزین می‌شود؛ پوشه فصل صریح فصل را ثبت می‌کند اما قسمت `None` می‌ماند |
| 2 | جست‌وجوی پوشه والد بی‌نهایت بود | حلقه روی همه والدها بدون سقف | `MAX_PARENT_FOLDERS = 4` (نزدیک‌ترین والد اول؛ ریشه اسکن بالاتر نمی‌رود) + تست پوشه‌های تکنیکال تودرتو |
| 3 | دو پوشه با نام یکسان در دو Root در batch ادغام می‌شدند | کلید گروه فقط مسیر نسبی بود | کلید batch و `folder_key_of_request` شامل Root؛ کلید TS شامل `normalizePath(root)::parent` |
| 4 | پوشه‌های technical می‌توانستند در batch عنوان گروه شوند | `folder_titles` فقط `folder_title_candidate` را صدا می‌زد | رد پوشه‌های تکنیکال در `series::folder_title_candidate`/`is_technical_folder_name` + بررسی `is_irrelevant_folder_name` در batch |
| 5 | `parseTech` مقدار دستی `null` را اعمال نمی‌کرد و «بدون شماره» را نمی‌شناخت | شرط `!== null` باعث نادیده‌گرفته‌شدن پاک‌سازی دستی می‌شد | اعمال `season`/`episode` وقتی فیلد تعریف شده (حتی `null`)؛ افزودن `keepUnnumbered` |

## ۳. تغییرات افزایشی Stage B (Backend + Frontend + UI)

### Backend / Rust
- `src-tauri/src/commands/organizer/normalize.rs`: نام‌های عددی/ترتیبی انگلیسی (`Season One`، `one`..`twenty`، `first`..`twentieth`) در کنار فارسی/عربی.
- `src-tauri/src/commands/video_role.rs`: همان نام‌ها در `parse_season_folder_number`؛ رد پوشه‌های تکنیکال؛ تست‌های S001/Season One/فصل ۰۱/فصل ٠٢.
- `src-tauri/src/commands/organizer/series.rs`: `LegacyFileInput`، `LegacyFolderGroup`، `analyze_legacy_folder`، `split_jalali_year`، `bare_file_number`، `natural_compare`، `is_technical_folder_name`، `is_generic_title`، `missing_original_numbers`؛ گروه‌بندی چندفرمتی، عدم ساخت فصل/قسمت جعلی، حفظ سال شمسی بدون تبدیل میلادی، پیشنهاد نکردن شماره قسمت.
- `src-tauri/src/fsutil.rs`: `natural_cmp` با تبدیل ارقام فارسی/عربی فقط برای مقایسه (نام اصلی تغییر نمی‌کند)؛ هم‌ترازی `VIDEO_EXTENSIONS`.
- `src-tauri/src/commands/organizer.rs`:
  - B1: عنوان از پوشه برای نام خالی/عددی/عمومی؛ پوشه فصل صریح؛ سقف ۴ والد؛ سال شمسی فقط در `jalaliYear` و هرگز سال میلادی/رتبه‌بندی نمی‌شود.
  - B2/B3/B4/B5: batch group توسط پوشه (با کلید Root-aware)، فیلدهای افزایشی `folderGroup` و `jalaliYear`؛ پروپوزال `proposedEpisodes` برای شماره‌های قدیمی همیشه `None`؛ شماره اصلی در `originalNumbers`.
  - تست‌های جدید Rust در `organizer.rs` برای B1 (از جمله `Season 1/episode.mkv` و سقف والد)، B2، B3/B5، پوشه‌های تکراری Root جدا، گروه فیلم‌ها.
- `src-tauri/src/commands/organizer.rs` تست‌ها + تغییرات قبلی حفظ شد.

### Frontend / TypeScript
- `src/lib/desktop/types.ts`: `OrganizerFolderGroup` + فیلدهای اختیاری `jalaliYear`/`folderGroup`.
- `src/components/organizer/model.ts`:
  - `Decision` توسعه یافت: `groupKey`، `groupTitle`، `removedFromGroup`، `keepUnnumbered`.
  - `ManualGroupOverride`/`ManualGroupMap` + `mergeDecision` + `validateSeasonEpisode`.
  - `legacyFolderGroups(entries, manualGroups)`: گروه‌بندی Root-aware، انتقال به گروه موجود/جدید، خارج کردن/بازگردانی، نام دستی، تأیید/نادیده‌گرفتن، `originalFolderName`، مسیرها، حجم، فرمت‌ها، کیفیت‌ها، `numberedEpisodeCount`/`unnumberedEpisodeCount`، `missingNumbers`، `confidence`، `needsReview`، `titleSource`، دلیل؛ حفظ شاهد batch حتی وقتی یک ردیف ورودی است؛ حذف نام‌های detached از شاهد.
  - `shouldDisplayLegacyGroup` جلوگیری از نمایش پوشه فصل/تک‌فایل به‌عنوان گروه تکراری.
  - `seriesTreesFromEntries` از ورودی‌های واقعی identified سریال.
  - `buildReadOnlyPreview(entries, manualGroups)` فقط‌خواندنی.
- `src/components/organizer/SeriesOrganizationPanel.tsx` (جدید):
  - درخت `Series → Season → Episode → Versions`، `Unassigned Episodes` برای فصل نامشخص، بدون فصل جعلی، نسخه‌ها با کیفیت/زبان/فرمت/حجم/مسیر.
  - نمایش اطلاعات کامل گروه (نام استخراج‌شده، نام پوشه اصلی، مسیرها، تعداد فایل/فصل/قسمت شماره‌دار و بدون شماره، فرمت‌ها، حجم، ترتیب پیشنهادی، اطمینان، منبع/علت عنوان، سال شمسی، شماره‌های گمشده).
  - کنترل‌های واقعی: اصلاح نام سریال/گروه، تأیید/نادیده‌گرفتن موقت گروه با بازگردانی، انتقال فایل به گروه، خارج کردن/بازگردانی از گروه، ذخیره فصل/قسمت، «بدون شماره نگه دار»، بررسی تطبیق؛ خطای اعتبارسنجی نمایش داده می‌شود.
  - `ReadOnlyPreviewPanel`: نمایش فقط‌خواندنی فایل‌های پیدا‌شده، شناسایی‌شده/فیلم یا سریال متعلق به هر فایل، گروه‌ها، نامشخص/نیازمند تأیید، گروه‌های چندنسخه‌ای، نیازمند تأیید، اطلاعات استخراج‌شده از پوشه مادر، درخت سریال و گروه‌های پوشه‌ای با جزئیات؛ بدون هرگونه نوشتن.
- `src/components/OrganizerWorkspace.tsx`: مصرف واقعی `seriesTreesFromEntries`، `legacyFolderGroups`، `buildReadOnlyPreview`؛ ذخیره/بازیابی `manualGroups` در `organizer_state.json` (همان سازوکار پایدار موجود + localStorage backup)؛ تصمیم‌های دستی و نام گروه‌ها پس از اسکن مجدد حفظ می‌شوند.
- `scripts/organizer-stage-b-identification-test.ts` (۸ بررسی مدل B1–B6).
- `scripts/organizer-stage-b-organizer-test.ts` (۹ بررسی UI/Model/Persistence/SSR read-only؛ بدون مرورگر و بدون Tauri).
- `.github/workflows/windows-release.yml`: افزودن مرحله `Organizer Stage B UI and persistence checks` بعد از بررسی identification.

## ۴. تست‌های اجراشده و نتیجه واقعی

### محلی (Linux VM)
- `node`/`tsx`:
  - `npx tsc --noEmit` → exit 0
  - `npm run build:web` → موفق (فقط هشدار chunk >500KB)
  - `npx tsx scripts/organizer-stage-b-identification-test.ts` → **۸ پاس / ۰ شکست**
  - `npx tsx scripts/organizer-stage-b-organizer-test.ts` → **۹ پاس / ۰ شکست**
  - `npx tsx scripts/organizer-series-architecture-test.ts` → **۱۰ پاس / ۰ شکست** (موجود حفظ شد)
  - `npx tsx scripts/organizer-path-integrity-test.ts` → **۱۷ پاس / ۰ شکست** (موجود حفظ شد)
- Rust مستقل (std-only):
  - `rustc --test src-tauri/src/commands/organizer/normalize.rs` → **۱۱ پاس**
  - `rustc --test src-tauri/src/commands/organizer/series.rs` → **۱۱ پاس**
  - `rustc --test src-tauri/src/fsutil.rs` → **۵ پاس**
  - `rustfmt --edition 2021 --emit stdout` روی ۵ فایل تغییرکرده Rust → parse بدون خطا
- `git diff --check` → exit 0.
- `cargo check`/`cargo test` crate اصلی روی VM لینوکسی ممکن نیست (نبود وابستگی‌های سیستمی/کریت آفلاین base64)؛ CI ویندوز مرجع compile/test است.

### CI ویندوز (VERIFIED — اجرا و مشاهده شد)
- **run #28 روی `22b6499c9a63ad57e538fbf7314b7bbd297fb11b`: completed / success**
  - https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/runs/51765030379
  - مراحل موفق مشاهده‌شده: TypeScript check، Organizer path integrity، Organizer series architecture، **Organizer Stage B identification**، **Organizer Stage B UI and persistence**، Web production build، TransferEngine tests، Main Tauri Rust check، **Core Rust tests (organizer, scanner, video_role, trash, mover)**، Build Windows NSIS installer، MSI/انتشار/آپلود (workflow completed success).
- Release rolling `windows-latest` پس از run #28: **EXOBOX Windows development — 1.2.0 (build 28)** با Commit `22b6499c9a63ad57e538fbf7314b7bbd297fb11b`؛ NSIS `EXOBOX-Setup-windows-x64.exe` با SHA-256 `8eeedede48824640b9e0506b619bc3bfe98e66c0deb4f1dd48f3339c0637c6b8` (بر اساس صفحه release).
- این موفقیت CI/بیلد وب به معنی تأیید نصب/اجرای GUI ویندوز نیست.

## ۵. Commit / Push

- کامیت‌های کد روی `feature/storage-completion`:
  1. `ea1a0e7` — `feat(organizer): complete Stage B identification and folder grouping`
  2. `22b6499` — `feat(organizer): wire series tree, persistent manual controls and read-only preview`
- push فقط به `feature/storage-completion` (fast-forward `b2590e7..22b6499`)؛ `main` همچنان `b95e0de` و دست‌نخورده.
- کامیت مستندات `[skip ci]` روی `22b6499` بعد از این گزارش ثبت می‌شود؛ HEAD نهایی = همین کامیت مستندات (hash در `git log -1` و پیام نهایی).

## ۶. موارد تأییدنشده / NOT VERIFIED / BLOCKED

- GUI واقعی ویندوز: نمایش بصری، باز/بسته کردن درخت با کلیک، تایپ و کلیک کنترل‌های دستی، خطای اعتبارسنجی در DOM واقعی، اسکن آرشیو واقعی، هارد واقعی و کاتالوگ واقعی **NOT VERIFIED** (اجرا نشد). تست UI این نشست SSR/model روی داده ساختگی است، نه کلیک مرورگر/ویندوز.
- تست‌های مرحله ۷ برای «نمایش خطاها» در سطح helper اعتبارسنجی و رندر کنترل‌هاست؛ رفتار کلیک واقعی در ویندوز باید دستی تأیید شود.
- نصب نصاب build 28 و اجرای برنامه روی ویندوز **NOT VERIFIED**.
- `.vibe-changes/` در این محیط وجود ندارد/BLOCKED؛ نسخه‌های ریشه `EXOBOX-HANDOFF.md`، `EXOBOX-STATE.md`، `EXOBOX-NEXT.md`، `EXOBOX-LOG.md` ساخته شدند.
- هیچ انتقال واقعی، Rename/Move/Copy یا نوشتن DB انجام نشد؛ Preview جدید فقط‌خواندنی است. دکمه‌های انتقال موجود قبلی حذف نشدند و در این مأموریت اجرا نشدند.

## ۷. حفظ قواعد

- `src-tauri/transfer_engine/`، `mover.rs`، `trash.rs`، `db/` و Migrationها تغییر نکردند.
- هیچ فایل واقعی یا رکورد DB حذف/تغییر/بازنویسی نشد.
- تست‌ها فقط synthetic/در حافظه/SSR بودند.
- `main` تغییر نکرد؛ force-push/reset/clean انجام نشد؛ تغییرات قبلی Agent حفظ شد.
