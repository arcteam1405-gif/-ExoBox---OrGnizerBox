# EXOBOX 1.2.0 — Handoff (پایان Stage B — شناسایی هوشمند + UI Organizer)

تاریخ: ۲۰۲۶-۱۲-۲۵ · شاخه کاری: `feature/storage-completion` · مخزن: `arcteam1405-gif/-ExoBox---OrGnizerBox`

## ۱. HEAD اولیه و نهایی
- HEAD اولیه این ادامه: `b2590e7` (هم‌تراز با Remote در شروع؛ تغییرات Stage B قبلی uncommitted در working tree بودند و حفظ شدند).
- `main` اولیه و نهایی: `b95e0de` — دست‌نخورده.
- کامیت‌های کد: `ea1a0e7` (موتور شناسایی Stage B) و `22b6499` (UI درخت/کنترل‌ها/Preview).
- Remote `feature/storage-completion`: `22b6499` + کامیت مستندات `[skip ci]` روی آن. HEAD نهایی محلی/remote = آخرین کامیت مستندات؛ hash دقیق را با `git log -1 --oneline` ببینید.

## ۲. وضعیت GitHub
- Remote در شروع: `feature/storage-completion = b2590e7`، `main = b95e0de`؛ اختلاف محلی/remote صفر بود.
- پس از کد: push fast-forward `b2590e7..22b6499` از طریق GitHub connector (git push مستقیم در VM credential نداشت).
- CI ویندوز: **run #28 روی `22b6499` — completed / success**.
  - https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/runs/51765030379
  - Release build 28 منتشر شد با Commit `22b6499c9a63ad57e538fbf7314b7bbd297fb11b`؛ NSIS SHA-256 `8eeedede48824640b9e0506b619bc3bfe98e66c0deb4f1dd48f3339c0637c6b8` (طبق صفحه release).
- `main` هیچ‌گاه تغییر نکرد و merge نشد.

## ۳. تغییرات Agent قبلی که حفظ شدند
- تغییرات Stage B قبلی در `organizer.rs`/`normalize.rs`/`series.rs`/`video_role.rs`/`fsutil.rs`/`model.ts`/`types.ts`/workflow و تست/گزارش Stage B همه حفظ و تکمیل شدند؛ هیچ `reset`/`clean`/force-push انجام نشد.
- فایل‌های قبلی موجود پروژه (گزارش‌های معماری/Phase/Storage/UX backlog/CHANGELOG و کدهای TransferEngine/Trash/DB/Mover) حفظ شدند و تغییر نکردند.

## ۴. فایل‌های تغییرکرده/جدید
Backend/Rust:
- `src-tauri/src/commands/organizer.rs`
- `src-tauri/src/commands/organizer/normalize.rs`
- `src-tauri/src/commands/organizer/series.rs`
- `src-tauri/src/commands/video_role.rs`
- `src-tauri/src/fsutil.rs`

Frontend/TypeScript:
- `src/lib/desktop/types.ts`
- `src/components/organizer/model.ts`
- `src/components/organizer/SeriesOrganizationPanel.tsx` (جدید)
- `src/components/OrganizerWorkspace.tsx`

تست/CI:
- `scripts/organizer-stage-b-identification-test.ts` (جدید)
- `scripts/organizer-stage-b-organizer-test.ts` (جدید)
- `.github/workflows/windows-release.yml`

مستندات:
- `EXOBOX-STAGE-A-AUDIT.md` (از Agent قبلی، ثبت‌شده در کامیت مستندات)
- `EXOBOX-STAGE-B-IDENTIFICATION-REPORT.md` (به‌روزرسانی نهایی)
- `EXOBOX-MASTER-ROADMAP.md` (به‌روزرسانی)
- `EXOBOX-HANDOFF.md`، `EXOBOX-STATE.md`، `EXOBOX-NEXT.md`، `EXOBOX-LOG.md` (جدید)

## ۵. باگ‌های کشف‌شده
1. عنوان/فصل `Series Name/Season 1/episode.mkv` از دست می‌رفت (نام عمومی `episode` + شرط چسباندن فصل).
2. جست‌وجوی والد بی‌سقف بود.
3. کلید گروه batch/TS شامل Root نبود → پوشه‌های هم‌نام در Rootهای مختلف ادغام می‌شدند.
4. پوشه‌های technical در batch می‌توانستند عنوان گروه شوند.
5. `parseTech` پاک‌سازی دستی `null` را اعمال نمی‌کرد و «بدون شماره» را نمی‌شناخت.
6. `isRemainingEntry` تصمیم `confirm` بدون عنوان را نهایی حساب می‌کرد.
7. خروجی Stage B به UI متصل نبود؛ `legacyFolderGroups` مصرف‌کننده واقعی نداشت.
8. گروه نادیده‌گرفته‌شده پس از فیلتر UI ناپدید می‌شد و امکان بازگردانی نداشت.
9. انتقال فایل به گروه موجود، گروه تکراری هم‌نام می‌ساخت.
10. شاهد batch برای ورودی تک‌ردیفی در TS کامل حفظ نمی‌شد (تست موجود شکست).

## ۶. علت ریشه‌ای و اصلاحات
- نام عمومی/فصل: `series::is_generic_title` + جایگزینی با عنوان پوشه + ثبت فصل پوشه صریح حتی بدون شماره قسمت (قسمت `None` می‌ماند).
- سقف والد: `MAX_PARENT_FOLDERS = 4` در `build_folder_context` و تست پوشه‌های تکنیکال تودرتو.
- Root-aware: کلید `root::relative_parent` در `batch_file_parent`، `folder_key_of_request` و `parentFolderOfEntry` TS.
- پوشه technical: `series::is_technical_folder_name`/`folder_title_candidate` + `is_irrelevant_folder_name` در batch.
- `parseTech`: اعمال `season`/`episode` حتی `null` در صورت وجود فیلد + `keepUnnumbered`.
- `Decision` توسعه یافت (`groupKey`، `groupTitle`، `removedFromGroup`، `keepUnnumbered`)، `ManualGroupOverride`/`ManualGroupMap` اضافه شد و در `organizer_state.json` ذخیره می‌شود.
- `legacyFolderGroups` اکنون Root-aware، گروه‌های دستی/انتقال/حذف/نام/تأیید/نادیده‌گرفتن/شماره‌های گمشده/اطمینان/منبع عنوان را مدیریت می‌کند؛ انتقال به گروه موجود با prepass ادغام می‌شود؛ شاهد batch با کنارگذاری نام‌های detached حفظ می‌شود.
- UI جدید: `SeriesOrganizationPanel` (درخت، کنترل‌های واقعی متصل به state پایدار، نمایش خطا) و `ReadOnlyPreviewPanel` (فقط‌خواندنی) در `OrganizerWorkspace` مصرف شدند.

## ۷. تست‌های موفق (مشاهده‌شده)
- Linux محلی:
  - `npx tsc --noEmit` → exit 0
  - `npm run build:web` → موفق (هشدار chunk)
  - Stage B identification → **۸ پاس**
  - Stage B Organizer UI/model → **۹ پاس**
  - Organizer series architecture → **۱۰ پاس**
  - Organizer path integrity → **۱۷ پاس**
  - Rust standalone: normalize **۱۱ پاس**، series **۱۱ پاس**، fsutil **۵ پاس**
  - `rustfmt --emit stdout` روی ۵ فایل Rust → parse موفق
  - `git diff --check` → exit 0
- CI ویندوز run #28 (`22b6499`): همه مراحل تست/بیلد از جمله Stage B identification، Stage B UI/persistence، Core Rust tests (شامل تست‌های جدید organizer/video_role)، Main Tauri Rust check، TransferEngine tests و NSIS/انتشار → **completed / success**.

## ۸. تست‌های ناموفق
- در جریان کار سه شکست واقعی دیده و رفع شد: (الف) از دست رفتن شاهد batch تک‌ردیفی در TS، (ب) شمارش/نمایش گروه‌های تک‌فایل/فصل به‌عنوان legacy group، (ج) ناپدید شدن گروه نادیده‌گرفته‌شده از UI. پس از اصلاح، همه تست‌های محلی و CI پاس شدند. تست ناموفق باقی‌مانده‌ای گزارش نشده است.
- اجرای `cargo check/test` crate اصلی روی Linux VM **ممکن نشد** (محدودیت محیط، نه شکست تست)؛ CI ویندوز جایگزین شد.

## ۹. وضعیت CI ویندوز
- Run #28 روی `22b6499`: completed / success — VERIFIED از طریق GitHub run page و release page.
- Release: EXOBOX Windows development 1.2.0 build 28، Commit `22b6499`، NSIS `EXOBOX-Setup-windows-x64.exe` SHA-256 `8eeedede48824640b9e0506b619bc3bfe98e66c0deb4f1dd48f3339c0637c6b8`.
- بیلد وب/CI برابر با تأیید نصب یا اجرای GUI ویندوز نیست.

## ۱۰. وضعیت Commit و Push
- `ea1a0e7` — backend/identification Stage B
- `22b6499` — UI/کنترل‌ها/Preview Stage B
- Push فقط به `feature/storage-completion`؛ `main` دست‌نخورده.
- کامیت مستندات `[skip ci]` بعد از ثبت این Handoff روی `22b6499` push می‌شود؛ HEAD نهایی = آن کامیت.

## ۱۱. موارد تأییدنشده (NOT VERIFIED)
- GUI واقعی ویندوز: نمایش بصری درخت/گروه‌ها، کلیک باز/بسته کردن، کلیک تأیید/نادیده‌گرفتن/انتقال/حذف/ذخیره فصل/قسمت، نمایش خطای اعتبارسنجی در DOM، اسکن آرشیو واقعی، هارد واقعی، کاتالوگ واقعی.
- نصب build 28 (`EXOBOX-Setup-windows-x64.exe`) و اجرای برنامه روی ویندوز.
- تست UI این نشست SSR/model روی داده ساختگی است؛ automation کلیک مرورگر/ویندوز انجام نشد.
- `.vibe-changes/` وجود ندارد/BLOCKED؛ مستندات در ریشه ثبت شدند.
- هیچ انتقال/Rename/Move/Copy واقعی انجام نشد.

## ۱۲. مرحله بعدی (برای Agent بعدی / تأیید کاربر)
1. کاربر build 28 را روی ویندوز نصب و طبق چک‌لیست `EXOBOX-NEXT.md` بررسی کند: درخت سریال، Unassigned Episodes، سریال قدیمی چندفرمتی، Natural Sort، شماره‌های گمشده، کنترل‌های دستی و ماندگاری پس از اسکن مجدد، Preview فقط‌خواندنی.
2. فقط پس از تأیید ویندوز و دستور صریح کاربر، مرحله بعد (Stage C / Storage / Artwork یا اولویت مالک) شروع شود.
3. موارد باقی‌مانده UX/UI طبق `EXOBOX-UX-UI-BACKLOG.md` (بدون حذف/ساده‌سازی قابلیت‌های موجود) و افزودن تست DOM/مرورگر در صورت درخواست.

## ۱۳. نکات حفاظتی
- `transfer_engine`، `mover.rs`، `trash.rs`، `db/` و Migrationها تغییر نکردند.
- هیچ فایل/DB واقعی تغییر نکرد؛ همه تست‌ها synthetic/SSR/در حافظه بودند.
- `main` تغییر نکرد؛ force-push/reset/clean/merge ناخواسته انجام نشد.

---

# Handoff — پایان Stage C (فاز ۲)

تاریخ: ۲۰۲۶-۱۲-۲۵ · شاخه: `feature/storage-completion` · کامیت کد: `4adb289` · پایه: `c944225` · `main`: `b95e0de` (دست‌نخورده)

## چه چیزی بررسی شد
- Remote واقعی: `feature/storage-completion = c944225` (کامیت‌های Stage B و رفع باگ `2b55910`/`ba02939` + CI build 30 موفق). `main = b95e0de`.
- `media.rs` (`identity_matches`/`insert_item`/`merge_media`/`StoredPaths`)، `organizer.rs`، `organizer/series.rs`، `src/components/organizer/model.ts`، تست‌های موجود TS/Rust و workflow.

## چه چیزی تغییر کرد (فایل‌ها)
- `src-tauri/src/commands/organizer/identity.rs` (جدید)
- `src-tauri/src/commands/organizer.rs` (mod + ۳ تست DB)
- `src-tauri/src/commands/media.rs` (identity_matches، حفظ هویت در UPSERT/merge، StoredPaths)
- `src/components/organizer/model.ts` (mediaIdentityKeys، fallback سال‌دار، کلید مشترک درخت/نسخه‌ها)
- `scripts/organizer-stage-c-identity-test.ts` (جدید)
- `.github/workflows/windows-release.yml` (مرحله Stage C)

## باگ‌ها و ریشه
1. `identity_matches` نام فایل فیزیکی را شاهد نمی‌گرفت و دو فایل با نام متفاوت/عنوان-سال یکسان را ادغام می‌کرد.
2. سریال‌های بدون شماره قسمت در یک فصل با `target_folder_path` یکسان ادغام می‌شدند (کلید قسمت فایل‌محور نبود).
3. fallback هویت سریال در TS سال نداشت.
4. UPSERT ناقص فیلدهای سریال/فصل/قسمت/نقش را با NULL بازنویسی می‌کرد.

## تست‌ها
- محلی (Linux VM): `npx tsc --noEmit` 0؛ `npm run build:web` 0؛ Stage C identity **۶ پاس**؛ Stage B ID ۸؛ Stage B UI ۹؛ debug regression ۷؛ architecture ۱۰؛ path ۱۷؛ `git diff --check` 0.
- RED اولیه واقعاً دیده شد (`mediaIdentityKeys` export نبود).
- تست ناموفق: هیچ (پس از رفع خطای TS `episode` possibly undefined).
- **اجرا نشد:** `rustc`/`cargo` روی VM نیست؛ تست‌های Rust جدید (۶ identity + ۳ DB) فقط در CI ویندوز کامپایل/اجرا می‌شوند.

## Commit / Push / CI
- کامیت کد: `4adb289` (`feat(organizer): add Stage C series/season/episode/file identity and safe upsert`).
- Push/CI نتیجه واقعی در پیام نهایی همین نشست گزارش می‌شود؛ تا آن لحظه CI برای `4adb289` **NOT VERIFIED** است.
- `main` تغییر نکرد؛ force-push/reset/clean انجام نشد؛ DB/Schema/Migration/TransferEngine/Trash/mover/آرشیو واقعی تغییر نکردند.

## تأییدنشده
- CI ویندوز برای `4adb289`، نصب build جدید، GUI ویندوز، اسکن آرشیو/هارد/کاتالوگ واقعی.
- `.vibe-changes/` BLOCKED (وجود ندارد/دسترسی خصوصی نیست). مستندات ریشه به‌روزرسانی شد: `EXOBOX-STAGE-C-IDENTITY-REPORT.md`، `EXOBOX-STATE.md`، `EXOBOX-NEXT.md`، `EXOBOX-LOG.md`، `EXOBOX-MASTER-ROADMAP.md`، همین فایل.

## کار دقیق Agent بعدی
1. CI ویندوز `4adb289` را بررسی و هر failure واقعی Rust را رفع کن (تست موجود را حذف/ضعیف نکن).
2. پس از تأیید ویندوز و دستور صریح کاربر، Stage D یا Stage E طبق Roadmap را شروع کن؛ قبل از آن چیزی را تغییر نده.

## نتیجه نهایی CI و Release (افزوده پس از اتمام)
- CI ویندوز run `51806038514` روی `17e7392` (شامل کد `4adb289`): **completed / success** — Stage C identity (۶)، Stage B ID (۸)، Stage B UI (۹)، debug regression (۷)، architecture (۱۰)، path (۱۷)، TransferEngine tests، Main Tauri Rust check، Core Rust tests (شامل `identity::tests` و `stage_c_*`) و ساخت/انتشار نصب‌کننده موفق.
- Release: **EXOBOX Windows development 1.2.0 build 31**، commit `17e7392292585f9185f624e2ca76d1df9465b7bf`، NSIS SHA-256 `54177f253b1ed57f6f2382251c4735a114822c2b9485bbd766fef5e9cd065f23`، MSI SHA-256 `db959db8cb4aee61d94a12218dfd0c17a713be0bd964b320c89ea70c6d79019e`.
- Push نهایی: `feature/storage-completion = 17e7392` + همین کامیت مستندات `[skip ci]`. `main` دست‌نخورده `b95e0de`.
- NOT VERIFIED: نصب build 31، GUI ویندوز، اسکن آرشیو/هارد/کاتالوگ واقعی.

## ۲۰۲۶-۱۲-۲۵ — Library Health Check Phase 1
- گزارش کامل: `EXOBOX-LIBRARY-HEALTH-PHASE-1-REPORT.md`
- کامیت‌ها: `9f3c415`، `22be51d`؛ شاخه `feature/storage-completion`؛ `main = b95e0de`.
- فایل‌های جدید: `src-tauri/src/commands/library_health.rs`، `src/components/LibraryHealthWorkspace.tsx`، `src/components/libraryHealth/model.ts`، `scripts/library-health-ui-test.ts`، `EXOBOX-LIBRARY-HEALTH-PHASE-1-REPORT.md`.
- ویرایش‌ها: `windows-release.yml`، `disk_identity.rs`، `commands/mod.rs`، `db/mod.rs`، `lib.rs`، `App.tsx`، `AppSidebar.tsx`، `navigation.ts`، `desktop/api.ts`، `desktop/types.ts`، `types/media.ts`، مستندات ریشه.
- CI: run `51832814814` build 33 روی `22be51d` موفق. ۱۸ تست Rust جدید و ۷ تست UI پاس شدند. GUI ویندوز و آرشیو واقعی NOT VERIFIED.

## ۲۰۲۶-۱۲-25 — اصلاحات تکمیلی Library Health Phase 1
- گزارش کامل: بخش ۷ در `EXOBOX-LIBRARY-HEALTH-PHASE-1-REPORT.md`.
- کامیت‌های کد: `3aba4c3`, `df9ce4a`, `a2493a4`, `b3558a4`؛ شاخه `feature/storage-completion`؛ `main = b95e0de`.
- فایل‌های جدید: `src/components/RecoveryCenterWorkspace.tsx`.
- ویرایش‌ها: `src-tauri/src/commands/library_health.rs`، `src-tauri/src/commands/media.rs`، `src-tauri/src/lib.rs`، `src/App.tsx`، `src/components/LibraryHealthWorkspace.tsx`، `src/components/libraryHealth/model.ts`، `src/components/layout/AppSidebar.tsx`، `src/components/layout/navigation.ts`، `src/lib/desktop/api.ts`، `src/lib/desktop/types.ts`، `src/types/media.ts`، `scripts/library-health-ui-test.ts`، مستندات ریشه.
- CI ویندوز run `51847532938` روی `b3558a4`: **completed / success**؛ ۲۴ تست Rust `library_health::` و ۹ بررسی UI پاس؛ Release build 37 (NSIS SHA-256 `deb33e861735c1927e96ffd6f4ead52cfc99e605bb3111f0332a04e8769cbeaa`).
- کارهای بعدی: فقط تأیید ویندوز توسط کاربر؛ Phase 2/3 شروع نشده. GUI/ACL/Volume واقعی ویندوز NOT VERIFIED.
