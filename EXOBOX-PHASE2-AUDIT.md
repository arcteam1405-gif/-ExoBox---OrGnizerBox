# EXOBOX — ممیزی فاز ۲ (Phase 2 Audit)

- **نسخه:** `1.2.0`
- **شاخه:** `feature/storage-completion`
- **کامیت پایه:** `6c4252ab93a78ce4b4666dc7d93ca536c7fdae50`
- **تاریخ:** ۲۳ دسامبر ۲۰۲۶
- **محیط:** ویندوز ۱۱ x64، Git Bash، Node v26.13.0، npm 11.20.0، Rust 1.100.1 GNU (`stable-x86_64-pc-windows-gnu`)، MinGW در `D:\tools\mingw64\bin`

برچسب‌ها: **IMPLEMENTED** = کد وجود دارد؛ **CONNECTED** = به سرویس واقعی برنامه وصل است؛ **TESTED** = در تست اجرا و موفق شد؛ **VERIFIED** = رفتار سرتاسری تأیید شد؛ **MISSING** = وجود ندارد؛ **BLOCKED** = در این محیط قابل تأیید نیست.

## ۱. وضعیت گیت در شروع

- شاخه فعال: `feature/storage-completion`
- HEAD محلی = `origin/feature/storage-completion` = `6c4252ab93a78ce4b4666dc7d93ca536c7fdae50`
- working tree تمیز بود.
- `main` دست‌نخورده روی `9e490bf` («ExoBox v.1.0.0»).
- کامیت‌های جدید پس از ممیزی Stage 14: بازطراحی پوسته سینمایی (`2a50c7c`)، خط لوله انتشار ویندوز، اتصال شناسایی کاتالوگ (`30142ad`)، رفع خطاهای کامپایل/لینک.

## ۲. جدول وضعیت قابلیت‌ها

| حوزه | وضعیت | توضیح |
|---|---|---|
| توکن‌های طراحی (`src/index.css`) | IMPLEMENTED + CONNECTED | `--bg #11151e`، `--surface #191f2a`، `--elevated #202938`، `--accent #2997d5`، متن اصلی/ثانویه، کلاس‌های `exo-surface`/`exo-input`/`exo-btn`/`exo-badge`. همه پوسته‌ها از همین توکن‌ها استفاده می‌کنند. |
| RTL | IMPLEMENTED + CONNECTED | چیدمان RTL با نوار کناری راست، `border-l`، آیکن‌های ChevronLeft در breadcrumb. |
| ناوبری اصلی و گروه‌بندی | IMPLEMENTED + CONNECTED | `AppSidebar` با گروه‌های اصلی، کتابخانه، سازمان‌دهی، ذخیره‌سازی، منابع داده، سامانه؛ فعال‌سازی، شمارنده و گروه بازشدنی. |
| جستجوی سراسری Ctrl+K | IMPLEMENTED + CONNECTED | `GlobalSearch` روی کتابخانه، هاردها، بازیگران و کارهای انتقال واقعی؛ میان‌بر در `App.tsx`. |
| داشبورد | IMPLEMENTED + CONNECTED | `Dashboard` آمار را از کتابخانه/هاردها/صف واقعی می‌خواند؛ لینک به بخش‌ها. |
| کتابخانه (نمایش/فیلتر/مرتب‌سازی/جستجو) | IMPLEMENTED + CONNECTED | `LibraryToolbar` + `MediaGrid` + `MovieDetailsDrawer`؛ فیلتر نوع/ژانر/کشور/سال/امتیاز/هارد/وضعیت آرشیو. |
| کتابخانه: انتخاب چندتایی و عملیات گروهی | MISSING | در این نشست پیاده نشد. |
| کتابخانه: کتابخانه نمونه `STARTER_LIBRARY` | IMPLEMENTED (فقط وب) | در دسکتاپ از SQLite بارگذاری می‌شود و داده نمایشی ذخیره نمی‌شود. |
| Organizer: شناسایی `organizer_identify_media` | IMPLEMENTED + TESTED | در `commands/organizer.rs`، فقط‌خواندنی روی `catalog.sqlite3`، رتبه‌بندی در `organizer/ranking.rs`. تست‌های واحد موفق. |
| Organizer: اطلاعات کاتالوگ `organizer_catalog_info` | IMPLEMENTED + TESTED | تست واحد موفق. |
| Organizer: اسکن منابع `organizer_scan_sources` | **جدید در این نشست** — IMPLEMENTED + CONNECTED + TESTED | اسکن فقط‌خواندنی با `jwalk`؛ حذف پوشه‌های استثنا، `.part`، تریلر/نمونه؛ سقف ۲۰٬۰۰۰ فایل؛ تست واحد موفق. |
| Organizer: شناسایی دسته‌ای `organizer_identify_batch` | **جدید در این نشست** — IMPLEMENTED + CONNECTED + TESTED | یک اتصال فقط‌خواندنی به کاتالوگ برای هر دسته؛ تست واحد موفق. |
| Organizer: فضای کاری رابط (`OrganizerWorkspace.tsx`) | **جدید در این نشست** — IMPLEMENTED + CONNECTED | سه بخش: اسکن و شناسایی، بازبینی تطبیق‌ها، پیش‌نمایش و اجرا؛ اتصال به فرمان‌های واقعی. تست UI اجرا نشد (BLOCKED). |
| Organizer: طبقه‌بندی (IDENTIFIED / MULTIPLE_MATCHES / NEEDS_REVIEW / UNKNOWN / TECHNICAL_ERROR / ALREADY_ORGANIZED) | **جدید در این نشست** — IMPLEMENTED | از `state`، `confidence` و `candidates` واقعی بک‌اند؛ درصد ساختگی ساخته نمی‌شود. |
| Organizer: تصمیم دستی پایدار | **جدید در این نشست** — IMPLEMENTED | تأیید/رد/نادیده‌گرفتن و انتخاب کاندیدا در `localStorage` با کلید مسیر فایل ذخیره می‌شود؛ بعد از باز شدن دوباره برنامه بازخوانی می‌شود. |
| Organizer: پیش‌نمایش (مبدأ، مقصد، هارد، حجم، هشدار فضا/آفلاین/وجود مقصد) | **جدید در این نشست** — IMPLEMENTED + CONNECTED | مسیریابی با `computeRoutingPlan` (همان موتور مسیریابی موجود)، فضای واقعی با `getStorageOverview`، بررسی وجود مقصد با `inspectPaths`. |
| Organizer: اجرا با TransferEngine | **جدید در این نشست** — IMPLEMENTED + CONNECTED | `upsert_media_item` سپس `enqueue_transfer_job` و `start_transfer_queue`؛ رزرو فضا، SHA-256، فایل موقت، بازیابی و Finalizer همان موتور موجود است. تأیید نهایی با پنجره تأیید و انتخاب کپی/انتقال. |
| Organizer: نام‌گذاری فایل مقصد و پوشه فصل سریال | MISSING | موتور موجود نام فایل را عوض نمی‌کند و قسمت‌های سریال را در پوشه `Season NN` جدا نمی‌کند؛ هر فایل شناسایی‌شده یک رکورد کتابخانه می‌شود. |
| Organizer: ادغام/تفکیک گروه‌ها در بازبینی | MISSING | گروه‌بندی نسخه‌های هم‌نام و Merge/Split پیاده نشد. |
| Organizer: بازبینی با TMDb آنلاین | MISSING | فعلاً فقط کاتالوگ آفلاین؛ جستجوی دستی روی کاتالوگ است. |
| بازبینی موارد ناقص (`IncompleteOrganizer`) | IMPLEMENTED + CONNECTED | ویرایش متادیتا و تکمیل کتابخانه؛ انتقال از طریق صف. |
| پوشه‌های خام (`InboxWorkspace`) | IMPLEMENTED + CONNECTED | تعریف پوشه، اسکن، تأیید انتقال از مسیر موتور انتقال. |
| صف انتقال (`TransferQueuePanel`) | IMPLEMENTED + CONNECTED + TESTED | خواندن کارهای واقعی، رویداد `transfer-queue`، Pause/Resume/Cancel/Retry. تست موتور انتقال در نشست قبل: ۲۶ پاس. |
| تاریخچه انتقال (`TransferHistory`) | IMPLEMENTED + CONNECTED | از کارهای پایدار موتور می‌خواند؛ جستجو/فیلتر سطح پایه. |
| هاردها (`DrivesWorkspace`) | IMPLEMENTED + CONNECTED | شناسه Volume GUID، دیسک فیزیکی، ظرفیت/آزاد/رزرو واقعی، مسیریابی و الگوی مسیر. |
| اسکرپر و کاتالوگ | IMPLEMENTED + CONNECTED | موتور کاتالوگ، پلاگین‌ها، خطاها، صف دانلود؛ کاتالوگ فقط‌خواندنی برای Organizer. |
| تنظیمات و پروکسی | IMPLEMENTED + CONNECTED | کلید TMDb، مسیر کاتالوگ، پروکسی VLESS، استارت‌آپ. |
| updater (`UPDATE-EXOBOX.cmd` / `scripts/update-exobox.ps1`) | IMPLEMENTED + CONNECTED + TESTED (فقط `-InfoOnly`) | دریافت HTTPS، بررسی URL، نسخه/SHA-256/حجم، تشخیص برنامه در حال اجرا و اجازه کاربر، پشتیبان‌گیری از نصب و بازگردانی در صورت شکست در کد موجود است. اجرای `-InfoOnly` موفق بود (نسخه ۱٫۲٫۰، ساخت ۷، کامیت `6c4252a`). تست نصب واقعی و بازگشت روی نصب آزمایشی انجام نشد (نیاز به Administrator / BLOCKED). |
| خط لوله ساخت ویندوز | IMPLEMENTED + TESTED | گردش‌کار GitHub Actions روی ویندوز؛ بیلد محلی ۱٫۲٫۰ (exe/NSIS/MSI) در نشست قبل ساخته شد. |

## ۳. یافته‌های معماری

1. `TransferEngine` تنها موتور کپی/انتقال است. Organizer جدید مستقیماً از همان `enqueue_transfer_job` استفاده می‌کند و موتور دوم ساخته نشد.
2. `catalog.sqlite3` فقط با `open_catalog_ro` باز می‌شود. هیچ جدول یا کاتالوگ دومی ساخته نشد و اسکیمای پایگاه‌داده برنامه تغییر نکرد.
3. شناسایی دسته‌ای یک اتصال SQLite برای هر دسته از ۴۰ فایل باز می‌کند تا هزینه باز کردن مکرر حذف شود. برای کاتالوگ‌های بزرگ می‌توان آینده را با `tokio::JoinSet` موازی کرد.
4. `computeRoutingPlan` در فرانت‌اند و `build_plan_for_drive` در بک‌اند هر دو از الگوی `{type}/{subtype}/{country}/{title}` استفاده می‌کنند؛ پیش‌نمایش با همان الگو است و اعتبارسنجی نهایی مسیر و فضا در بک‌اند دوباره انجام می‌شود.
5. `enqueue_transfer_job` کار فعال تکراری برای یک `media_id` و مقصد نمی‌پذیرد. Organizer برای هر فایل شناسه `org-<hash path>` می‌سازد تا اجرای دوباره همان فایل کار تکراری نسازد.
6. `finalize_queue_job` در حالت `copy_only` فقط پیام تأیید برمی‌گرداند و رکورد کتابخانه را «منتقل‌شده» نمی‌کند؛ در حالت `move` فقط پس از تأیید موفق انتقال وضعیت `moved` ثبت می‌شود و `source_path` پاک می‌شود.
7. تصمیم‌های دستی Organizer در `localStorage` (پوشه داده WebView ویندوز) ذخیره می‌شوند؛ برای انتقال بین رایانه‌ها یا پشتیبان‌گیری، جدول پایدار لازم است که در آینده با طرح مهاجرت جدا انجام شود.

## ۴. اولویت‌های باقی‌مانده

1. اجرای دستی رابط Organizer روی ویندوز با پوشه آزمایشی (تست‌های ۱ تا ۷ و ۱۱).
2. گروه‌بندی نسخه‌های هم‌نام و Merge/Split در بازبینی.
3. نام‌گذاری فایل مقصد طبق استاندارد پوشه و پوشه `Season NN` برای سریال.
4. عملیات گروهی کتابخانه (انتخاب چندتایی، خروجی گرفتن، بررسی نسخه‌های تکراری).
5. تاریخچه انتقال: فیلتر بازه تاریخ و مبدأ/مقصد کامل‌تر.
6. تست updater و بازگشت روی نصب آزمایشی.
7. مجازی‌سازی فهرست‌های خیلی بزرگ و ذخیره نتایج اسکن برای ازسرگیری.
