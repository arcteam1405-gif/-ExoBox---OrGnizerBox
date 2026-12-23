# EXOBOX — گزارش فاز ۲ (Phase 2 Report) — نسخه `1.2.0`

تاریخ: ۲۳ دسامبر ۲۰۲۶ — شاخه: `feature/storage-completion` — محیط: ویندوز ۱۱ محلی

برچسب‌ها: **IMPLEMENTED** = کد وجود دارد؛ **CONNECTED** = به سرویس واقعی وصل است؛ **TESTED** = در تست اجرا و موفق شد؛ **VERIFIED** = رفتار سرتاسری تأیید شد (اجرا نشد مگر جایی که صریح نوشته شده).

## ۱. وضعیت گیت در شروع

- مسیر: `G:\ExoBox\exobox apps 2\orgnizerbox`
- شاخه: `feature/storage-completion`
- HEAD محلی = `origin/feature/storage-completion` = `6c4252ab93a78ce4b4666dc7d93ca536c7fdae50` (کامیت پایه در تاریخچه موجود بود)
- working tree تمیز؛ `main` دست‌نخورده (`9e490bf`).

## ۲. ممیزی پروژه

در `EXOBOX-PHASE2-AUDIT.md` ثبت شد: جدول وضعیت همه حوزه‌ها (طراحی، ناوبری، کتابخانه، Organizer، بازبینی، هاردها، صف/تاریخچه، اسکرپر، updater، بیلد) + یافته‌های معماری + اولویت‌های باقی‌مانده.

## ۳. یافته‌های معماری

- `TransferEngine` تنها موتور انتقال است و Organizer جدید از همان مسیر `enqueue_transfer_job` استفاده می‌کند.
- `catalog.sqlite3` فقط‌خواندنی باز می‌شود؛ کاتالوگ دوم ساخته نشد.
- اسکیمای پایگاه‌داده برنامه تغییر نکرد؛ Migration جدیدی لازم نبود.
- تحویل نهایی به موتور انتقال سپرده می‌شود: رزرو فضا، SHA-256، فایل موقت، بازیابی و Finalizer موجود.

## ۴. فایل‌های ایجادشده

| فایل | توضیح |
|---|---|
| `EXOBOX-PHASE2-AUDIT.md` | ممیزی فاز ۲ و نقشه اولویت‌ها |
| `EXOBOX-PHASE2-REPORT.md` | همین گزارش |
| `src/components/OrganizerWorkspace.tsx` | فضای کاری کامل Organizer (اسکن/بازبینی/پیش‌نمایش و اجرا) |

## ۵. فایل‌های تغییرکرده

| فایل | تغییر |
|---|---|
| `src-tauri/src/commands/organizer.rs` | افزودن `organizer_scan_sources` (اسکن فقط‌خواندنی با استثنا، حذف `.part`/تریلر/نمونه، سقف ۲۰٬۰۰۰)، `organizer_identify_batch` (شناسایی دسته‌ای با یک اتصال)، `identify_batch_at` و `scan_sources_blocking` + ۲ تست واحد |
| `src-tauri/src/lib.rs` | ثبت دو فرمان جدید |
| `src/lib/desktop/types.ts` | نوع‌های اسکن و شناسایی دسته‌ای |
| `src/lib/desktop/api.ts` | `scanOrganizerSources`، `identifyOrganizerBatch`، `upsertLibraryItem` |
| `src/types/media.ts` | افزودن `'organizer'` به `WorkspaceMode` |
| `src/components/layout/navigation.ts` | برچسب `organizer` و پشتیبانی `section` در `NavTarget` |
| `src/components/layout/AppSidebar.tsx` | گروه سازمان‌دهی: اسکن و شناسایی، بازبینی تطبیق‌ها، پیش‌نمایش و اجرا، موارد ناقص، پوشه‌های خام، افزودن عنوان، بازیگران |
| `src/App.tsx` | اتصال OrganizerWorkspace، بخش فعال Organizer، breadcrumb دو سطحی و به‌روزرسانی کتابخانه |

## ۶. بهبود UX

- یک فضای کاری واحد با سه گام شماره‌دار و شمارنده زنده.
- طراحی با همان توکن‌های سینمایی موجود (`exo-surface`، `exo-input`، `exo-btn`، `exo-badge`) و RTL.
- نمایش حجم، وضعیت، مسیر مبدأ/مقصد، هشدار فضا/آفلاین/وجود مقصد، نوار پیشرفت اسکن، توقف اسکن، پنجره تأیید نهایی.

## ۷. Organizer

- **منابع:** انتخاب یک یا چند پوشه، پوشه‌های استثنا، ذخیره منابع در `localStorage`، مرور مسیرها.
- **اسکن:** فقط‌خواندنی؛ کشف فایل ویدیویی، حجم، زمان تغییر؛ نادیده‌گرفتن `.part`، تریلر و نمونه؛ سقف ۲۰٬۰۰۰ فایل.
- **شناسایی:** از `organizer_identify_media` / `organizer_identify_batch` روی `catalog.sqlite3` آفلاین (اولویت‌بندی موجود در `ranking.rs` تکرار نشد).
- **طبقه‌بندی:** `identified`، `multiple_matches`، `needs_review`، `unknown`، `technical_error`، `already_organized`. امتیازها همان مقادیر بک‌اند هستند (`confidence` و `score`).
- **بازبینی:** کاندیداها با عنوان/سال/نوع/امتیاز/روش تطبیق، تأیید کاندیدا، رد، نادیده‌گرفتن، جستجوی دستی، تلاش دوباره، باز کردن پوشه؛ تصمیم‌ها در `localStorage` پایدار می‌مانند.
- **پیش‌نمایش:** مبدأ، پوشه مقصد، نام فایل، هارد، حجم، هشدارها؛ بررسی فضای واقعی با `getStorageOverview` و وجود مقصد با `inspectPaths`؛ انتخاب هارد خودکار یا دستی.
- **اجرا:** ثبت رکورد کتابخانه با `upsert_media_item`، افزودن به صف با `enqueue_transfer_job`، شروع با `start_transfer_queue`. گزینه کپی یا انتقال (حذف مبدأ فقط پس از تأیید موفق انتقال در موتور).
- **وضعیت:** اسکن/شناسایی/طبقه‌بندی/بازبینی/پیش‌نمایش **IMPLEMENTED + CONNECTED + TESTED (بک‌اند)**؛ رابط کاربری **اجرا نشده** (UI تست نشد).

## ۸. Incomplete

`IncompleteOrganizer` موجود دست‌نخورده و متصل است. گروه‌بندی خودکار نسخه‌های هم‌نام و Merge/Split پیاده نشد (MISSING).

## ۹. Drives

`DrivesWorkspace` موجود (Volume GUID، دیسک فیزیکی، ظرفیت/آزاد/رزرو، مرور پوشه) دست‌نخورده است. بازطراحی جدید انجام نشد.

## ۱۰. یکپارچگی TransferEngine

بدون موتور دوم؛ همه اجراها از `enqueue_transfer_job` می‌گذرند. اعتبارسنجی مسیر/هویت هارد/فضا/رزرو در بک‌اند همان‌جا انجام می‌شود. اگر افزودن به صف ناموفق باشد، فایل مبدأ دست‌نخورده می‌ماند و خطا کنار همان ردیف نمایش داده می‌شود.

## ۱۱. تغییرات پایگاه‌داده

هیچ Migration یا تغییر اسکیما انجام نشد. فقط از ستون‌ها و جدول‌های موجود استفاده شد (`media_items`، `storage_drives`، `transfer_jobs`).

## ۱۲. تست‌های موفق

| تست | نتیجه |
|---|---|
| `npx tsc --noEmit` | پاس (exit 0) |
| `npm run build:web` | پاس (exit 0؛ هشدار حجم chunk > 500kB) |
| `cargo check --manifest-path src-tauri/Cargo.toml` | پاس (exit 0) |
| `cargo test --manifest-path src-tauri/Cargo.toml organizer` | **۱۵ پاس، ۰ شکست** (شامل ۲ تست جدید: `scans_sources_read_only_and_skips_excluded_and_noise` و `identifies_batch_against_catalog`) |
| `scripts/update-exobox.ps1 -InfoOnly -NoLaunch` | پاس؛ نسخه ۱٫۲٫۰، ساخت ۷، کامیت `6c4252a`، تاریخ انتشار ۲۰۲۶-۱۲-۲۳T۱۷:۳۲:۴۱Z؛ دانلود/نصبی انجام نشد |

## ۱۳. تست‌های ناموفق / انجام‌نشده

- تست UI واقعی Organizer و تست‌های ۱ تا ۱۲ درخواست: **اجرا نشد** (GUI روی داده واقعی ~۸۰MB بی‌خطر نیست و سخت‌افزار واقعی در دسترس نیست).
- تست نصب/بازگشت updater روی نصب یک‌بارمصرف: **انجام نشد** (نیاز به Administrator و نصب واقعی؛ فقط حالت `-InfoOnly` آزمایش شد).
- بیلد دسکتاپ محلی روی پوشه هدف پیش‌فرض شکست خورد (`The process cannot access the file because it is being used by another process. (os error 32)` در اسکریپت ساخت `tauri_build`؛ برنامه در حال اجرای `cinematec-organizer.exe` مسیر `target\x86_64-pc-windows-gnu\release` را در اختیار داشت)؛ تکرار هم همان خطا را داد. بیلد در پوشه هدف جداگانه (`CARGO_TARGET_DIR=src-tauri\target-p2`) موفق شد (خروجی ۰).
- CI گیت‌هاب پس از پوش باید توسط کاربر یا گردش‌کار بررسی شود.

## ۱۴. نتیجه بیلد ویندوز و نصاب

بیلد محلی ویندوزی (GNU، NSIS+MSI) در پوشه هدف جداگانه موفق شد: `DESKTOP_BUILD3_EXIT=0`، زمان کامپایل `release` ۱۲ دقیقه و ۴۷ ثانیه. خروجی‌ها:

| فایل | حجم (بایت) | SHA-256 |
|---|---|---|
| `src-tauri/target-p2/x86_64-pc-windows-gnu/release/cinematec-organizer.exe` | 16,765,440 | `ff7cb92b6911f7fddbffc24ee54947b2ce3b830c688f78a644ea006fe81a271b` |
| `.../release/bundle/nsis/Cinematec Mac_1.2.0_x64-setup.exe` | 9,814,735 | `19dcc893bf6ba431be017bad4f2ef155069062712caefc0e4c41cef99ac16951` |
| `.../release/bundle/msi/Cinematec Mac_1.2.0_x64_en-US.msi` | 11,235,328 | `19c32e28b464dbb276823ed1e2d1a702de4ecc41f4ed541737ee3475939641d2` |

هش جدید با هش نسخه قبلی (کامیت `6c4252a`) متفاوت است چون کد برنامه تغییر کرده است؛ شماره نسخه همان `1.2.0` ماند.
نصب واقعی نصاب انجام نشد. گردش‌کار `.github/workflows/windows-release.yml` برای انتشار خودکار وجود دارد.

## ۱۵. نتیجه تست updater

`-InfoOnly` موفق: نسخه ۱٫۲٫۰، ساخت ۷، کامیت `6c4252a`، انتشار `2026-12-23T17:32:41Z`. تست نصب واقعی و بازگشت انجام نشد.

## ۱۶. کامیت‌ها و پوش

- کامیت این نشست: `8542e11c8586dafdf9ed48059ac35d08bb48eb61` — `feat(organizer): add scan, batch identify, review and preview/execute workspace`
- پوش با fast-forward به `origin/feature/storage-completion` انجام شد (قبل `6c4252a`، بعد `8542e11`).
- `main` تغییر نکرد؛ force push انجام نشد.

## ۱۷. کارهای باقی‌مانده

1. اجرای دستی رابط Organizer روی ویندوز و طی تست‌های ۱–۱۲.
2. نام‌گذاری فایل مقصد طبق استاندارد پوشه و پوشه `Season NN` برای سریال.
3. گروه‌بندی نسخه‌های هم‌نام و Merge/Split در بازبینی.
4. عملیات گروهی کتابخانه (انتخاب چندتایی، خروجی، بررسی نسخه‌های تکراری).
5. تاریخچه انتقال با فیلتر بازه تاریخ/مقصد کامل.
6. تست نصب و بازگشت updater روی نصب آزمایشی.
7. مجازی‌سازی فهرست‌های بزرگ و ذخیره نتایج اسکن.
