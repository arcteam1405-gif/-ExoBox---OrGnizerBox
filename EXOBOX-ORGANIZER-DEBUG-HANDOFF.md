# EXOBOX 1.2.0 — Organizer Debugging & Root Cause Handoff

تاریخ: ۲۰۲۶-۱۲-۲۵ · شاخه: `feature/storage-completion` · مخزن: `arcteam1405-gif/-ExoBox---OrGnizerBox`
`main` تغییر نکرد. هیچ فایل واقعی کاربر، دیتابیس واقعی، `transfer_engine`، `mover`، `trash` یا Migration تغییر نکرد و هیچ انتقال/تغییرنام واقعی انجام نشد.

## ۱. علت دقیق باگ‌ها (نتیجه ممیزی Phase 1)

### باگ اول — نام گروه `Season 01` به‌جای نام سریال
- زنجیره داده: اسکنر → `OrganizerBatchFile` → `identify_batch_at` → `batch_file_parent` → `analyze_legacy_folder` → `OrganizerBatchIdentifyItem.result.folder_group` → مدل TS `legacyFolderGroups` → `SeriesOrganizationPanel`.
- **Backend — دو ایراد:**
  1. `build_folder_context` (در `organizer.rs`) درست چند والد را می‌گشت و پوشه فصل را جدا می‌کرد؛ اما سال میلادی پوشه والد (`Sevdigim-Sensin-2026`) در `parsed_year` نتیجه استفاده نمی‌شد.
  2. `batch_file_parent` (در `organizer.rs`) فقط **آخرین پوشه والد** را به‌عنوان `display` برمی‌گرداند؛ برای `Sevdigim-Sensin-2026\Season 01\file.mkv` مقدار `Season 01` می‌شد و همان به `analyze_legacy_folder` به‌عنوان `folder_title` می‌رسید.
- **Frontend — یک ایراد:**
  3. `parentFolderOf` / `parentFolderOfEntry` در `model.ts` فقط آخرین پوشه والد را برمی‌گرداند؛ پس در مدل TS نیز گروه با نام `Season 01` ساخته می‌شد و نام سریال از والد بالاتر خوانده نمی‌شد.
- **ایرادهای مرتبط در همان زنجیره:**
  4. `folder_title_candidate` پوشه‌های عمومی مانند `Series`، `Folder`، `New folder`، `Collection` را رد نمی‌کرد.
  5. `is_generic_title` نام‌هایی مثل `episode1.mkv` را عمومی نمی‌شناخت (فقط `episode` دقیق را می‌شناخت).

### باگ دوم — تشخیص قطعی سریال از روی شماره فایل
- **Backend:** در `analyze_legacy_folder` (`series.rs`) شرط `pattern == "numbered"` بدون هیچ شاهد دیگری `series_likely = true` می‌داد. یعنی `Folder/01.mp4, 02.mp4, 03.mp4` سریال قطعی حساب می‌شد.
- `large_file_hint` فقط محاسبه و ذخیره می‌شد و در تصمیم نهایی استفاده نمی‌شد.
- **Frontend:** محاسبه جایگزین `seriesLikely` در `legacyFolderGroups` هم همین‌طور هر گروه شماره‌دار را سریال احتمالی می‌گرفت و الگوی `S01E01` بدون شاهد backend تشخیص داده نمی‌شد.

## ۲. فایل‌ها و توابع اصلاح‌شده
- `src-tauri/src/commands/organizer/series.rs`: `is_generic_title`، `folder_title_candidate`، `analyze_legacy_folder` + تست‌ها
- `src-tauri/src/commands/organizer.rs`: `batch_folder_title` (جدید)، `batch_file_parent`، `identify_batch_with_pool`، `identify_with_pool` (سال پوشه والد) + تست‌ها
- `src/components/organizer/model.ts`: `isTechnicalFolderName`، `isGenericFolderTitle`، `parseFolderDisplay`، `embeddedSeasonFolderTitle`، `resolveTitleFolder`، `parentFolderOfEntry`، `hasExplicitEpisodeMarker`، `legacyFolderGroups`
- `scripts/organizer-debug-regression-test.ts` (جدید)
- `.github/workflows/windows-release.yml` (مرحله تست رگرسیون جدید)

## ۳. تغییرات Backend
1. `analyze_legacy_folder`:
   - `pattern == "numbered"` فقط با **هویت پوشه معتبر** (عنوان غیرعمومی) `series_likely = true` می‌شود.
   - بدون هویت: اگر `large_file_hint` باشد دلیل «حجم بزرگ، احتمال فیلم/کلیپ مستقل، نیاز به بازبینی» ثبت می‌شود؛ در غیر این صورت «شماره فایل به‌تنهایی کافی نیست، گروه نامشخص».
   - `proposed_episodes` همیشه `null` می‌ماند و `season` جعلی ساخته نمی‌شود.
   - الگوی `S01E01` (`explicit`) به‌تنهایی شاهد قوی سریال است.
   - `series.rs` جدید: `numbered_files_alone_are_not_certain_series_evidence` (سناریوهای A/B/C/D/E).
2. `batch_folder_title` (جدید): حداکثر ۴ والد را از نزدیک به بالا می‌گردد و پوشه فصل (`Season 01`، `Dark.S01`)، پوشه اضافی، پوشه فنی (`1080p`, `720P`, `WEB-DL`, `BluRay`, `x265`, `HDR`) و پوشه عمومی/عددی را رد می‌کند. سال میلادی پوشه را در عنوان نگه می‌دارد: `Sevdigim Sensin (2026)`.
3. `batch_file_parent`: کلید گروه همچنان `root::relative_parent` (مسیر کامل والد) است؛ پس دو سریال مستقل با `Season 01` هم‌نام و دو Root جدا هرگز ادغام نمی‌شوند. عنوان نمایش جدا از کلید برگردانده می‌شود.
4. `build_folder_context` + `identify_with_pool`: سال پوشه والد به‌عنوان شاهد مستقل در `parsed_year` استفاده می‌شود؛ سال شمسی همچنان تبدیل نمی‌شود (`parsed_year` برای ۱۳۷۵ همچنان `None` است).
5. `folder_title_candidate` و `is_generic_title`: پوشه/نام‌های عمومی و نام‌های دارای عدد انتهایی مثل `episode1` دیگر عنوان سریال نیستند.
6. تست‌های جدید `organizer.rs`: `nested_parent_folder_title_season_and_year_are_separated`، `nested_series_batch_uses_parent_title_and_keeps_seasons_apart`.

## ۴. تغییرات Frontend
1. `resolveTitleFolder`: تا ۴ والد را می‌گردد و `Season 01` / `Dark.S01` / پوشه‌های فنی / اضافی / عمومی را رد می‌کند. نام اصلی پوشه صاحب عنوان در `originalFolderName` نگه داشته می‌شود (برای `Sevdigim-Sensin-2026/Season 01` → `Sevdigim-Sensin-2026`).
2. اگر عنوان معتبر پیدا نشود، نام اصلی پوشه حفظ و گروه `needsReview` می‌شود؛ نامی جعل نمی‌شود.
3. کلید گروه همچنان Root-aware و شامل مسیر کامل والد است؛ فصل‌ها و سریال‌های هم‌نام ادغام نمی‌شوند.
4. الگوی `explicit` (S01E01 / 1x01) در TS تشخیص داده می‌شود؛ محاسبه `seriesLikely` با منطق Rust هم‌راستا شد (شماره‌دار نیازمند هویت پوشه، بدون‌شماره نیازمند نشانه سریال، شماره خالی هرگز قسمت قطعی نیست).
5. `parseTech` و پیش‌نمایش فقط‌خواندنی دست‌نخورده ماندند؛ مسیر فایل‌ها، شماره‌های اصلی و تصمیم‌های دستی تغییر نمی‌کنند.

## ۵. تست‌های جدید
- `scripts/organizer-debug-regression-test.ts` — ۷ بررسی TS (عنوان از والد، عدم ادغام دو سریال هم‌نام فصل، عدم تشخیص قطعی از شماره فایل، S01E01، فرمت‌های ترکیبی، نام فارسی/انگلیسی و اعداد فارسی/عربی، تصمیم دستی بعد از اسکن، عدم تغییر مسیر در Preview).
- تست‌های Rust جدید در `series.rs` و `organizer.rs` (بخش‌های ۳).
- مرحله CI جدید: `Organizer debugging regression checks`.

## ۶. تعداد تست‌های موفق و ناموفق (خروجی واقعی محلی)
- `npx tsc --noEmit` → exit 0
- `npm run build:web` → exit 0 (فقط هشدار chunk)
- `organizer-path-integrity-test.ts` → **۱۷ پاس**
- `organizer-series-architecture-test.ts` → **۱۰ پاس**
- `organizer-stage-b-identification-test.ts` → **۸ پاس**
- `organizer-stage-b-organizer-test.ts` → **۹ پاس**
- `organizer-debug-regression-test.ts` → **۷ پاس**
- `rustc --edition 2021 --test src-tauri/src/commands/organizer/series.rs` → **۱۲ پاس، ۰ ناموفق**
- `rustfmt --edition 2021 --emit stdout` روی `organizer.rs` و `series.rs` → parse موفق (exit 0)
- `git diff --check` → exit 0
- در حین کار دو انتظار تست جدید اصلاح شد (فصل گروه از پوشه صریح `Season 01` می‌آید؛ نام نمونه تست `Other` عمومی بود و به `Second` تغییر کرد). تست ناموفق باقی‌مانده‌ای نیست.
- **محدودیت محیط:** `cargo check/test` crate اصلی روی Linux VM ممکن نشد (`base64` در حالت offline موجود نیست)؛ کامپایل واقعی Rust از طریق Windows CI انجام شد.
- CI ویندوز run #29 روی `2b55910`: **FAILED** — یک تست موجود (`file_leaf_and_dotted_folder_context_are_correct`، انتظار عنوان `Movie` برای پوشه `Movie.2024`) شکست خورد چون `Movie` در لیست نام‌های عمومی پوشه بود. اصلاح شد: `is_generic_folder_name` جدا از `is_generic_title`؛ `Folder`/`Series`/`Collection` رد می‌شوند و `Movie` معتبر می‌ماند (`ba02939`).
- CI ویندوز run #30 روی `ba02939`: **COMPLETED / SUCCESS** (۱۴m ۴۷s) — همه مراحل از جمله TypeScript، path checks، architecture checks، Stage B identification/UI، **Organizer debugging regression checks**، Web build، TransferEngine tests، Main Tauri Rust check، Core Rust tests (شامل تست‌های جدید organizer) و ساخت/انتشار نصب‌کننده موفق.

## ۷. نتیجه Build ویندوز
- CI ویندوز **run #30** روی `ba02939` — **completed / success**.
  - https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/runs/51771698420
  - همه مراحل تست/بیلد از جمله تست رگرسیون جدید و Core Rust tests پاس شدند.
- Release: **EXOBOX Windows development 1.2.0 build 30**، Commit `ba029398be48a639effe1fca061d89e792443a16`.
  - https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/releases/tag/windows-latest
  - NSIS `EXOBOX-Setup-windows-x64.exe` SHA-256: `1b17028f88cd7cc9c9c2dd8f52abefe6467562ac2accc0ba9da692185c7fc62c`
- توجه: موفقیت CI/بیلد برابر با تأیید GUI یا فایل‌های واقعی ویندوز نیست؛ بخش ۹ را ببینید.

## ۸. سناریوهایی که واقعاً اجرا شده‌اند
با داده ساختگی و تست‌های خودکار:
- `Sevdigim-Sensin-2026/Season 01/Sevdigim.Sensin.S01E04..06.mkv` → عنوان `Sevdigim Sensin (2026)`، فصل ۱، قسمت ۴/۵/۶، بدون نام `Season 01`.
- `Dark/Season 01/Dark.S01E01.mkv`، `Dark.S01/...`، `Breaking Bad/Season 02/...`، `Turkish/Sevdigim Sensin/Season 01/episode1.mkv`، فایل مستقیم داخل پوشه سریال، `Series/Dark/Season 01/01.mkv`، `Series/Season 01/01.mkv` (بدون عنوان جعلی).
- دو سریال مستقل با `Season 01` هم‌نام در مسیرها/Rootهای مختلف → سه گروه جدا.
- سناریوهای A/B/C/D/E باگ دوم در Rust و TS.
- سریال قدیمی `سریال قدیمی ۱۳۷۵/1.mkv,2.mp4,4.avi,5.mkv` → یک گروه، فرمت ترکیبی، شماره گمشده ۳، سال شمسی ۱۳۷۵، بدون فصل/قسمت جعلی.
- Natural Sort، اعداد فارسی/عربی، ماندگاری تصمیم دستی بعد از اسکن، Preview فقط‌خواندنی بدون تغییر مسیر.

## ۹. سناریوهایی که هنوز نیازمند تست واقعی هستند
- اجرای واقعی GUI ویندوز و کلیک روی درخت/کنترل‌ها (تست‌های UI فعلی SSR/مدل هستند، نه مرورگر واقعی).
- اسکن واقعی `D:\New folder\Turkey\Series\...` با فایل‌های واقعی کاربر.
- نصب و اجرای نصب‌کننده جدید ویندوز (build بعد از این کامیت) و بررسی نتیجه کاتالوگ واقعی.
- تأیید `cargo check/test` بومی ویندوز (در CI انجام می‌شود).

## ۱۰. ریسک‌ها و مشکلات باقی‌مانده
- تغییر عنوان گروه از مسیر شامل سال میلادی به‌صورت `Title (Year)` نمایش داده می‌شود؛ اگر منطق دیگری با نام خام پوشه تطبیق می‌داد باید در ویندوز بررسی شود (کلید گروه تغییر نکرده، فقط عنوان نمایش).
- `parentFolderOf` قدیمی حذف شد؛ کلید گروه همان `root::relative_parent` قبلی است، پس `manualGroups` ذخیره‌شده قبلی معتبر می‌ماند.
- پوشه‌های عمومی جدید (`Folder`, `New folder`, `Collection`, ...) رد می‌شوند؛ اگر کاربر پوشه‌ای با همین نام به‌عنوان نام سریال عمداً داشته باشد، گروه نیازمند بررسی می‌شود (رفتار مطلوب طبق درخواست).
- کامپایل Rust crate اصلی محلی تأیید نشد؛ فقط CI ویندوز مرجع است.
- `.vibe-changes/` در این محیط وجود ندارد/BLOCKED؛ مستندات در ریشه به‌روزرسانی شد.

## ۱۱. Commit و Branch
- شاخه: `feature/storage-completion` (فقط همین شاخه push شد؛ `main` دست‌نخورده `b95e0de`).
- کامیت‌ها:
  - `2b55910` — `fix(organizer): extract series title from parent folder and stop numbered-only series detection`
  - `ba02939` — `fix(organizer): keep Movie folder titles while rejecting generic folder names`
- Remote `feature/storage-completion` = `ba029398be48a639effe1fca061d89e792443a16` (+ کامیت مستندات `[skip ci]` بعد از آن).
- Release build 30 روی `ba02939` منتشر شد (بخش ۷).

## ۱۲. دستورالعمل تست دستی در نسخه نصب‌شده ویندوز
1. از آرشیو واقعی **بکاپ** بگیرید؛ برای تست اولیه فقط با کپی فایل‌ها در یک پوشه آزمایشی کار کنید.
2. ساختار تست را بسازید:
   - `Test\Sevdigim-Sensin-2026\Season 01\Sevdigim.Sensin.S01E04.mkv` (و E05/E06)
   - `Test\Dark\Season 01\Dark.S01E01.mkv`
   - `Test\Breaking Bad\Season 02\Breaking.Bad.S02E01.mkv`
   - `Test\Folder\01.mp4`, `02.mp4`, `03.mp4`
   - `Test\Show\1.mp4`, `2.mp4`, `3.mp4`
   - `Test\سریال قدیمی ۱۳۷۵\1.mkv`, `2.mp4`, `4.avi`, `5.mkv`
3. در Organizer اسکن کنید و انتظار ببینید:
   - گروه/سریال اول با عنوان `Sevdigim Sensin (2026)` و فصل ۰۱ و قسمت‌های ۰۴–۰۶ (نه گروه `Season 01`).
   - `Dark` فصل ۱، `Breaking Bad` فصل ۲.
   - `Folder/01..03` به‌عنوان گروه نامشخص/نیازمند بررسی (نه سریال قطعی)، بدون شماره قسمت جعلی.
   - `Show/1..3` گروه احتمالی با شماره‌های اصلی ۱/۲/۳ و نیازمند بررسی؛ بدون قسمت قطعی خودکار.
   - سریال قدیمی: سال ۱۳۷۵، شماره گمشده ۳، فرمت‌های mkv/mp4/avi در یک گروه، فصل/قسمت نامشخص.
4. تأیید کنید Preview فقط‌خواندنی است و هیچ فایل واقعی Rename/Move/Delete نشده است.
5. کنترل‌های دستی (اصلاح نام، تأیید گروه، ذخیره فصل/قسمت، بدون شماره) را امتحان کنید، سپس اسکن مجدد بزنید و ماندگاری را ببینید.
