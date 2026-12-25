# EXOBOX 1.2.0 — Stage C (فاز ۲) گزارش هویت مستقل، جلوگیری از ادغام اشتباه و حفظ اطلاعات

تاریخ: ۲۰۲۶-۱۲-۲۵ · شاخه: `feature/storage-completion` · کامیت کد: `4adb289` · پایه: `c944225`

> هیچ تغییر Schema/Migration، TransferEngine، mover، Trash، دیتابیس واقعی یا آرشیو واقعی انجام نشد. `main` دست‌نخورده (`b95e0de`). GUI ویندوز **NOT VERIFIED** است.

## ۱. وضعیت شروع
- Remote `feature/storage-completion = c944225` (Stage B + رفع باگ‌ها + CI build 30 موفق). `main = b95e0de`.
- Stage B کامل بود؛ طبق `EXOBOX-NEXT.md` فقط تأیید ویندوز باز بود. این نشست طبق دستور صریح کاربر Stage C را شروع کرد.
- `.vibe-changes/` در این محیط وجود ندارد/BLOCKED (طبق AGENTS.md تلاش نشد ساخته شود).

## ۲. شکاف‌های Stage C که پیدا شد
1. `identity_matches` دو فایل با عنوان و سال یکسان را فقط با `primary_file_name` متفاوت ادغام می‌کرد (وقتی `source_path`/`primary_file_path` نداشتند) — خلاف C2.
2. دو فایل سریال بدون شماره قسمت در یک پوشه فصل (بدون مسیر فیزیکی، با `target_folder_path` یکسان) ادغام می‌شدند — خلاف C1/C2.
3. `seriesIdentityOf` در TS fallback بدون سال بود؛ دو سریال هم‌نام با سال متفاوت (بدون `seriesId`) ادغام می‌شدند.
4. `aggregateSeries` و `analyzeVersions` کلید قسمت را جدا می‌ساختند؛ کلید یکسان C1 تضمین نشده بود.
5. `insert_item` در UPSERT با payload ناقص (`media_role`/`series_id` خالی) فیلدهای `series_id/season_number/episode_number/episode_title/media_role` ذخیره‌شده را با NULL پاک می‌کرد — خلاف C3. (فصل‌ها قبلاً با UPSERT افزایشی حفظ می‌شدند.)

## ۳. تغییرات افزایشی
### Rust
- `src-tauri/src/commands/organizer/identity.rs` (جدید، std-only):
  - `series_identity_key` (شناسه کاتالوگ، در غیر آن عنوان + سال)، `season_identity_key` (فصل نامشخص صریح `unknown`، هرگز `1`)، `episode_identity_key` (فقط قسمت شماره‌دار با نقش `episode` بین نسخه‌ها مشترک؛ بدون شماره/extra کلید مستقل فایل)، `file_identity_key` (Hash محتوا → مسیر → نام فایل → شناسه داخلی)، `media_identity_keys`.
  - ۶ تست واحد.
- `src-tauri/src/commands/organizer.rs`: اعلام `pub mod identity;` + سه تست DB جدید:
  - `stage_c_incomplete_upsert_preserves_series_identity`
  - `stage_c_same_title_files_and_unknown_episodes_stay_separate`
  - `stage_c_two_versions_keep_file_identity_and_distinct_episodes_never_merge`
- `src-tauri/src/commands/media.rs`:
  - `identity_matches`: افزودن `primary_file_name` به شواهد فایل؛ مقایسه هویت سریال/فصل/قسمت با `identity` (سریال/قسمت متفاوت هرگز با تشابه عنوان/سال ادغام نمی‌شود؛ فایل بدون شماره کلید فایل می‌گیرد).
  - `StoredPaths`/`load_stored_paths`: خواندن ۵ ستون هویتی موجود (بدون Schema جدید).
  - `insert_item`: payload ناقص (بدون `series_id` و `media_role`) هویت سریال/فصل/قسمت/عنوان قسمت/نقش ذخیره‌شده را حفظ می‌کند؛ payload با `media_role` صریح اعمال می‌شود تا ویرایش/پاک‌سازی دستی واقعی کار کند.
  - `merge_media`: فیلدهای هویتی خالی از رکورد پایه پر می‌شوند.

### TypeScript
- `src/components/organizer/model.ts`:
  - `seriesIdentityOf` fallback با سال (`title:<title>|<year>`).
  - `mediaIdentityKeys` + `fileIdentityOfItem` (خروجی `seriesKey/seasonKey/episodeKey/fileKey`).
  - `aggregateSeries` و `analyzeVersions` از یک `episodeKey` مشترک استفاده می‌کنند؛ فایل‌های بدون شماره/extra هرگز در یک قسمت یا گروه نسخه جمع نمی‌شوند.
- `scripts/organizer-stage-c-identity-test.ts` (جدید، ۶ بررسی): C1 کلیدهای مستقل + درخت Series→Season→Episode→Versions، C2 عدم ادغام سریال هم‌نام/هم‌سال، فایل بدون شماره، قسمت/سریال مشابه، C3 ماندگاری تصمیم دستی پس از اسکن مجدد و عدم ساخت شماره جعلی.
- `.github/workflows/windows-release.yml`: مرحله `Organizer Stage C identity checks`.

## ۴. تست RED → GREEN
- ابتدا تست Stage C نوشته شد و شکست Import (`mediaIdentityKeys` وجود نداشت) دیده شد.
- پس از پیاده‌سازی، همه تست‌ها سبز شدند.
- خروجی واقعی محلی (Linux VM):
  - `npx tsc --noEmit` → exit 0 (یک خطای اولیه `episode` possibly undefined دیده و رفع شد)
  - `npm run build:web` → exit 0 (فقط هشدار chunk)
  - Stage C identity → **۶ پاس**
  - Stage B identification → **۸ پاس**
  - Stage B UI/model → **۹ پاس**
  - Organizer debugging regression → **۷ پاس**
  - Series architecture → **۱۰ پاس**
  - Path integrity → **۱۷ پاس**
  - `git diff --check` → exit 0
- **محدودیت:** `rustc`/`cargo` روی این VM نصب نیست؛ تست‌های جدید Rust (`identity.rs` ۶ تست + ۳ تست DB organizer) فقط از طریق CI ویندوز کامپایل/اجرا می‌شوند. `cargo check` محلی انجام نشد.

## ۵. Commit / Push / CI
- کامیت کد: `4adb289` روی `feature/storage-completion`.
- `main` دست‌نخورده: `b95e0de`.
- Push و CI در پایان همین نشست انجام/بررسی می‌شود؛ نتیجه واقعی در پیام نهایی گزارش شده است (این فایل قبل از Push نوشته شده و ادعای CI موفق نمی‌کند).

## ۶. تأییدنشده / ریسک‌ها
- GUI ویندوز، نصب build، آرشیو/هارد/کاتالوگ واقعی **NOT VERIFIED**.
- کامپایل Rust crate اصلی و تست‌های جدید DB فقط در CI ویندوز بررسی می‌شوند.
- `media.mp4`/صدا/نسخه‌های چندتطبیقی (Stage D) عمداً شروع نشد؛ فقط هویت نسخه‌ها حفظ شد.
- `insert_item`: پاک‌سازی عامدانه `season_number/episode_number` با payload بدون `media_role` ممکن است حفظ شود؛ برای پاک‌سازی صریح باید `media_role` ارسال شود (مستند شد).
- `.vibe-changes/` BLOCKED.

## ۷. گام بعدی
1. تأیید نتیجه CI ویندوز برای `4adb289` (Core Rust tests + Stage C TS + build).
2. تأیید کاربر روی ویندوز با build جدید و کپی داده آزمایشی.
3. پس از تأیید و دستور صریح: Stage D (نسخه‌های چندتطبیقی/صوت/زیرنویس) یا Stage E (Storage) طبق Roadmap.

## ۸. نتیجه واقعی Push و CI (ثبت پس از اتمام)
- Push انجام شد: `c944225..db3658f..17e7392` روی `feature/storage-completion` (fast-forward، بدون Force)؛ `main` دست‌نخورده `b95e0de`.
- **CI ویندوز run #51806038514 روی `17e7392` (شامل کد `4adb289`): COMPLETED / SUCCESS.**
  - https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/runs/51806038514
  - مراحل موفق: TypeScript check، Organizer path integrity (۱۷)، series architecture (۱۰)، Stage B identification (۸)، Stage B UI/persistence (۹)، debugging regression (۷)، **Stage C identity (۶)**، Web build، TransferEngine tests، Main Tauri Rust check، **Core Rust tests (شامل `identity::tests` و `stage_c_*` جدید)**، ساخت NSIS/MSI و انتشار Release.
- Release: **EXOBOX Windows development — 1.2.0 (build 31)** روی commit `17e7392292585f9185f624e2ca76d1df9465b7bf`.
  - NSIS `EXOBOX-Setup-windows-x64.exe` SHA-256: `54177f253b1ed57f6f2382251c4735a114822c2b9485bbd766fef5e9cd065f23`
  - MSI `EXOBOX-Setup-windows-x64.msi` SHA-256: `db959db8cb4aee61d94a12218dfd0c17a713be0bd964b320c89ea70c6d79019e`
- موفقیت CI/بیلد برابر با تأیید GUI ویندوز یا آرشیو واقعی نیست؛ آن موارد همچنان **NOT VERIFIED** هستند.
