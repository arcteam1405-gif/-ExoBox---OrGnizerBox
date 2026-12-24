# EXOBOX — Backlog مستقل UX/UI و نیازمندی‌های محصول (ثبت و ممیزی)

تاریخ ثبت: ۲۰۲۶-۱۲-۲۴ · شاخه کاری: `feature/storage-completion` · منبع: فایل `agent bug list` در `main` (کامیت `b95e0de` روی `9e490bf`، ساخته‌شده توسط `arcteam1405-gif`؛ این نشست `main` را تغییر نداده و آن را merge نکرده است).

این سند Backlog مستقل مالک محصول است؛ باگ‌های موجود در `EXOBOX-MASTER-ROADMAP.md` را جایگزین نمی‌کند. مسیر درخواستی `.vibe-changes/EXOBOX-UX-UI-BACKLOG.md` است که در این محیط **BLOCKED** است (مخزن خصوصی بدون دسترسی)؛ نسخه پایدار در ریشه مخزن نگه داشته می‌شود.

برچسب‌ها: **IMPLEMENTED / PARTIALLY IMPLEMENTED / NOT IMPLEMENTED / NOT VERIFIED**. هیچ موردی VERIFIED نیست مگر روی ویندوز واقعی آزمایش شده باشد.

## P0 — بحرانی

| # | مورد | وضعیت واقعی کد | فایل‌ها | تست لازم | اولویت/وابستگی |
|---|---|---|---|---|---|
| P0-1 | بررسی ریشه‌ای ناپدید شدن فایل‌ها از مبدأ و مقصد | **PARTIALLY IMPLEMENTED / TESTED؛ Windows NOT VERIFIED**. موتور فقط پس از اثبات مقصد (اندازه+SHA-256) و Finalizer مبدأ را به Trash می‌برد؛ شکست در هر مرحله مبدأ را دست‌نخورده می‌گذارد. حرکت همان Volume اکنون rename اتمیک است. علت‌های ریشه‌ای در گزارش‌های `EXOBOX-ORGANIZER-PATH-INTEGRITY-REPORT.md`، `EXOBOX-TRASH-AND-ORGANIZER-REPORT.md` و فاز ۲ این نشست ثبت شده‌اند (مسیر نامعتبر، انتقال پیش از تأیید، حذف مستقیم بدون سطل، منبع Container/Rust). | `transfer_engine/src/lib.rs`، `mover.rs`، `trash.rs`، `files.rs`، `transfer_queue.rs` | تست دستی Windows با هارد واقعی: Move/Copy با قطع اتصال، قطع برق شبیه‌سازی‌شده، بررسی وجود فایل در مبدأ/مقصد/Trash | P0؛ وابسته به EXO-001/EXO-012/EXO-019 |
| P0-2 | تضمین حفظ داده واقعی و امکان بازیابی | **IMPLEMENTED / TESTED (CI)؛ GUI NOT VERIFIED**. Trash داخلی، Restore بدون بازنویسی با بررسی هش/اندازه/هویت درایو، رکورد فقط پس از موفقیت فیزیکی، بکاپ DB پیش از مهاجرت، بازیابی صف پس از Restart. | `trash.rs`، `TrashWorkspace.tsx`، `db/mod.rs`، `db/backup.rs`، `transfer_engine` | تست دستی Restore/تعارض/هارد آفلاین/حذف دائمی روی ویندوز + بررسی بکاپ | P0؛ وابسته به EXO-012/EXO-019 |
| P0-3 | جلوگیری از انتقال فایل ناموجود/مسیر تأییدنشده | **IMPLEMENTED / TESTED / CI VERIFIED (`749af04`، run #24)؛ GUI NOT VERIFIED**. وضعیت واقعی هر مسیر (available/missing/offline/permission_denied/unknown)، دروازه گروهی انتقال، بررسی مجدد در `handleExecute`، رد مسیرهای خارج از محدوده در موتور و `scan_source_entries`. | `files.rs`، `organizer/model.ts`، `OrganizerWorkspace.tsx`، `transfer_queue.rs`، `transfer_engine` | تست دستی حذف فایل بین اسکن و اجرا + قطع درایو روی ویندوز | P0؛ تکمیل شد (EXO-009) |

## P1 — Organizer

| # | مورد | وضعیت واقعی کد | فایل‌ها | تست لازم | اولویت/وابستگی |
|---|---|---|---|---|---|
| O-1 | قابلیت مستقل «تطبیق فایل‌های باقی‌مانده» | **IMPLEMENTED / TESTED (TS + CI run #25)؛ GUI NOT VERIFIED** (این نشست، `48ca091`). کارت داشبورد + فیلتر قابل‌تغییر «تطبیق فایل‌های باقی‌مانده» با `isRemainingEntry`. | `organizer/model.ts`، `OrganizerWorkspace.tsx`، `scripts/organizer-path-integrity-test.ts` | تست بصری/کلیک ویندوز + کاتالوگ واقعی روی کپی داده | P1؛ EXO-002 |
| O-2 | جستجوی مجدد فایل‌های Unmatched در Catalog | **PARTIALLY IMPLEMENTED**. برای هر ردیف، پنل جزئیات جستجوی کاتالوگ (فارسی/انگلیسی/سال) و انتخاب دستی دارد؛ جستجوی دسته‌ای/خودکار همه Unmatchedها و پیشنهاد Candidate وجود ندارد. | `CatalogDetailPanel.tsx`، `organizer.rs::catalog_search_at` | تست جستجوی دسته‌ای روی داده ساختگی + تست UI | P1؛ ادامه EXO-002 (پیشنهاد: EXO-002b) |
| O-3 | انتخاب دستی عنوان و نگهداری Manual Override | **IMPLEMENTED / TESTED (TS ۱۳ و ۱۶؛ CI)**. تصمیم `confirm` با `manual: true` ذخیره و در بارگذاری بعدی/آفلاین حفظ می‌شود. | `CatalogDetailPanel.tsx`، `organizer/model.ts`، `OrganizerWorkspace.tsx`، `organizer.rs::organizer_save_state/load_state` | تست دستی انتخاب دستی + Restart + Reconnect | P1 |
| O-4 | مدیریت و فیلتر موارد ناقص | **PARTIALLY IMPLEMENTED / NOT VERIFIED**. `IncompleteOrganizer.tsx` (~۲۵۸۰ خط)، فیلتر `archiveStatus` کامل/ناقص در `LibraryToolbar`، `completeness.ts`; ساده‌سازی/یکپارچگی جریان Organizer انجام نشده. | `IncompleteOrganizer.tsx`، `LibraryToolbar.tsx`، `completeness.ts`، `App.tsx` | تست UI + بررسی مصرف‌کننده‌ها پیش از تغییر ساختار | P1؛ EXO-016 |
| O-5 | نمایش علت ناقص بودن هر اثر | **PARTIALLY IMPLEMENTED**. `getMissingFields` دلایل ناقص‌بودن (پوستر، کارگردان، بازیگران، ژانر، کشور، تریلر، خلاصه، سال) را برمی‌گرداند؛ **بنر در این فهرست نیست** و نمایش آن در همه نماها تأیید نشده. | `completeness.ts`، `IncompleteOrganizer.tsx`، `MediaGrid.tsx` | تست UI + افزودن `banner` به فیلدهای ناقص (پس از تصمیم مالک) | P1؛ وابسته به B-2/B-4 |
| O-6 | تفکیک HardSub، دوبله و زیرنویس | **PARTIALLY IMPLEMENTED**. `video_role`/`normalize` توکن‌های hardsub/dubbed/sub را می‌شناسند؛ `parseTech` در `model.ts` HardSub (`sub`) را از دوبله (`dubbed`) جدا می‌کند و امضای نسخه متفاوت است. تشخیص واقعی Audio Track/زیرنویس Embed برای فایل انجام نمی‌شود (فقط زبان/کدک در `probe_cache`)؛ گروه‌بندی نسخه‌ها روی GUI تأیید نشده. | `video_role.rs`، `organizer/normalize.rs`، `model.ts`، `probe_cache.rs` | تست سناریوی HardSub/دوبله/SoftSub با فایل ساختگی + FFprobe | P1؛ وابسته به EXO-005/EXO-015 |
| O-7 | گروه‌بندی درست سریال، فصل و قسمت | **PARTIALLY IMPLEMENTED / TESTED**. الگوهای `S01E02`, `S01.E02`, `1x02`, `Season 1 Episode 02`, `S01`, `E02`, `قسمت ۰۲`, `فصل اول` و ارقام فارسی/عربی در `normalize.rs`؛ عنوان/فصل از پوشه والد؛ تست‌های organizer/scanner در CI موفق. نگاشت دستی سریال‌های قدیمی ایرانی (دهه‌های ۸۰/۹۰/۹۹ شمسی) وجود ندارد؛ سال شمسی خودکار تبدیل نمی‌شود. | `organizer/normalize.rs`، `organizer.rs`، `model.ts` (analyzeVersions) | تست UI روی نام‌گذاری واقعی + افزودن EXO-004b | P1؛ EXO-004/EXO-004b |
| O-8 | امکان Merge و Split تطبیق‌ها | **NOT IMPLEMENTED**. هیچ دستور/UI برای ادغام دو رکورد یا تفکیک تطبیق‌های یک نگاشت وجود ندارد. | — (نیازمند طراحی در `organizer.rs`، `OrganizerWorkspace.tsx`) | تست بازگشت‌پذیری/حفظ داده پیش از Merge | P1؛ وابسته به O-4/EXO-016 |

## P1 — بنر و رسانه‌های جانبی

| # | مورد | وضعیت واقعی کد | فایل‌ها | تست لازم | اولویت/وابستگی |
|---|---|---|---|---|---|
| B-1 | دریافت بنر معتبر برای فیلم و سریال | **PARTIALLY IMPLEMENTED / NOT VERIFIED**. TMDB `backdropUrl` (w1280) برمی‌گرداند؛ کاتالوگ/اسکرپر پرچم‌های `has_banner` را در `v_catalog` دارد؛ `local_assets.rs` نام‌های backdrop را داخل پوشه می‌شناسد. جریان واحد دریافت/تأیید معتبر و تست زنده شبکه انجام نشده. | `tmdb.rs`، `catalog_scraper/`، `local_assets.rs`، `organizer.rs` (bannerPath) | تست زنده Sources/TMDB روی ویندوز + بررسی تصویر سالم | P1؛ EXO-003 |
| B-2 | ذخیره مستقل poster، backdrop/banner و trailer | **PARTIALLY IMPLEMENTED**. `MediaItem` فیلد `backdropUrl` دارد؛ `CatalogDetailPanel` `bannerPath` دارد؛ مدل کتابخانه `poster_path`/`trailer_path` دارد؛ جدا بودن مستقل بنر در DB کتابخانه و ذخیره فایل banner verified نشده. | `types/media.ts`، `models.rs`، `media.rs`، `tmdb.rs`، `trailers.rs` | تست مسیر ذخیره/بازخوانی مستقل سه دارایی | P1؛ EXO-003 |
| B-3 | نمایش صحیح بنر در کارت و صفحه جزئیات | **PARTIALLY IMPLEMENTED / NOT VERIFIED**. `MovieTheater` از `backdropUrl` استفاده می‌کند؛ `MediaGrid`/`IncompleteOrganizer`/`MetadataVerification` فیلدها را نگه می‌دارند؛ کارت‌های سیاه/بارگذاری‌نشده تأیید نشده. | `MovieTheater.tsx`، `MediaGrid.tsx`، `PosterImage.tsx`، `MovieDetailsDrawer.tsx` | اسکرین‌شات کارت و جزئیات در ویندوز (Loading/Error/ بدون بنر) | P1؛ EXO-003/EXO-006 |
| B-4 | شناسایی بنرهای مفقود | **PARTIALLY IMPLEMENTED**. پرچم `has_banner` در کاتالوگ اسکرپری؛ `completeness.ts` فعلاً بنر را چک نمی‌کند؛ بخش «موارد ناقص» بنر را به‌عنوان نقص مستقل نشان نمی‌دهد. | `completeness.ts`، `catalog_scraper/`، `IncompleteOrganizer.tsx` | تست با آیتم بدون بنر (باید مستقل علامت بخورد) | P1؛ EXO-003 |
| B-5 | Retry برای دریافت بنر | **PARTIALLY IMPLEMENTED**. جدول خطای اسکرپر + `catalog_errors` و `catalog_errors_retry` برای فاز اسکرپ؛ Retry یکپارچه برای بنر فیلم در برنامه/صف پس‌زمینه وجود ندارد. | `catalog.rs`، `catalog_scraper/`، `tmdb.rs` | تست Retry روی بنر ناموفق و عدم تکرار موفق | P1؛ EXO-003 |
| B-6 | جلوگیری از دانلود تکراری رسانه سالم | **PARTIALLY IMPLEMENTED**. اسکرپر شرط تکمیل (`has_poster/has_banner/has_trailer`) و `items_state` دارد؛ `local_assets.rs` قبل از دانلود فایل معتبر پوشه را بازاستفاده می‌کند؛ هم‌پوشانی/تکرار در برنامه تأیید نشده. | `local_assets.rs`، `catalog_scraper/`، `trailers.rs` | تست دو بار اجرا بدون دانلود مجدد | P1؛ EXO-003 |
| B-7 | دریافت پس‌زمینه‌ای بدون توقف انتقال | **PARTIALLY IMPLEMENTED / NOT VERIFIED**. TransferEngine جدا از فرمان‌های TMDB/تریلر اجرا می‌شود و درخواست‌های شبکه در `spawn`/async هستند؛ صف پس‌زمینه پایداری برای دریافت تصاویر/تریلر با Resume وجود ندارد. | `tmdb.rs`، `trailers.rs`، `enrichment.rs`، `transfer_queue.rs` | تست انتقال هم‌زمان با دریافت تصویر و قطع برنامه | P1؛ EXO-003/EXO-007 |
| B-8 | عدم استفاده از پوستر به‌جای بنر بدون طراحی مشخص | **PARTIALLY IMPLEMENTED / NOT VERIFIED**. `PosterImage` در نبود تصویر محلی، پوستر آنلاین/جایگزین نشان می‌دهد (فاز ۱۶)؛ جایگزینی بنر با پوستر در کارت‌ها نیازمند ممیزی کد UI و تصمیم طراحی است. | `PosterImage.tsx`، `MediaGrid.tsx`، `MovieTheater.tsx` | بازبینی بصری همه نقاط نمایش + تست حالت «بنر ندارد» | P1؛ EXO-003/EXO-006 |

## P1 — Library UI

| # | مورد | وضعیت واقعی کد | فایل‌ها | تست لازم | اولویت/وابستگی |
|---|---|---|---|---|---|
| L-1 | رفع کارت‌های سیاه | **PARTIALLY IMPLEMENTED / NOT VERIFIED**. منطق placeholder/fallback در `PosterImage` و `MediaGrid` وجود دارد؛ ظاهر واقعی کارت روی ویندوز دیده نشده. | `MediaGrid.tsx`، `PosterImage.tsx` | اسکرین‌شات ویندوز در حالت‌های عادی/خطا/بارگذاری | P1؛ EXO-006 |
| L-2 | اصلاح تصاویر بارگذاری‌نشده | **PARTIALLY IMPLEMENTED / NOT VERIFIED**. پوشه‌های app_data و catalog به asset protocol باز می‌شوند؛ `convertFileSrc`/مسیرهای محلی استفاده می‌شود؛ بررسی علت واقعی خطای بارگذاری تصاویر انجام نشده. | `lib.rs`، `PosterImage.tsx`، `CatalogPoster.tsx`، `local_assets.rs` | تست واقعی نمایش پوستر/بنر از هر دو مسیر | P1؛ EXO-006 |
| L-3 | یکسان‌سازی نمایش پوستر و بنر | **PARTIALLY IMPLEMENTED / NOT VERIFIED**. چند کامپوننت مستقل (`PosterImage`, `CatalogPoster`, `MovieTheater`, `MediaGrid`) وجود دارد؛ یک طراحی واحد بنر افقی/پوستر عمودی تأیید نشده. | `PosterImage.tsx`، `CatalogPoster.tsx`، `MediaGrid.tsx`، `MovieTheater.tsx` | بازبینی بصری + ثبات اندازه کارت در Lazy Load | P1؛ EXO-003/EXO-006 |
| L-4 | اصلاح وضعیت‌های ناقص | **PARTIALLY IMPLEMENTED**. `completeness.ts` + فیلتر کامل/ناقص + `IncompleteOrganizer` موجود؛ قاعده «آثار بدون پوستر در نمای عادی نیستند ولی در موارد ناقص بمانند» پیاده نشده. | `completeness.ts`، `LibraryToolbar.tsx`، `App.tsx`، `IncompleteOrganizer.tsx` | تست فیلتر/نمایش با آیتم بدون پوستر | P1؛ EXO-006 |
| L-5 | فیلتر آثار بدون پوستر و بدون بنر | **PARTIALLY IMPLEMENTED**. فقط فیلتر کلی `complete/incomplete` وجود دارد؛ فیلتر صریح «بدون پوستر» و «بدون بنر» وجود ندارد (جستجوی کد در `LibraryToolbar.tsx` نشان نداد). | `LibraryToolbar.tsx`، `App.tsx` | تست فیلترهای جدید + شمارش صحیح | P1؛ EXO-006 |
| L-6 | بهبود تراکم و نظم کارت‌ها | **PARTIALLY IMPLEMENTED / NOT VERIFIED**. گرید و مرتب‌سازی موجود است؛ چیدمان/نام فارسی-انگلیسی/تراکم روی ویندوز بازبینی نشده. | `MediaGrid.tsx`، `LibraryToolbar.tsx` | اسکرین‌شات چند اندازه نمایش | P1؛ EXO-006 |

## P2 — سایر قابلیت‌ها

| # | مورد | وضعیت واقعی کد | فایل‌ها | تست لازم | اولویت/وابستگی |
|---|---|---|---|---|---|
| S-1 | تشخیص تکراری با Hash | **NOT IMPLEMENTED**. فقط heuristic کیفیت+زبان در `analyzeVersions` (با برچسب «نیازمند بررسی هش»)؛ محاسبه/مقایسه Hash برای تشخیص Duplicate وجود ندارد. | `model.ts`، `transfer_engine` (SHA موجود برای تأیید انتقال) | تست دو فایل هم‌نام/هم‌حجم با محتوای متفاوت و یکسان | P2؛ EXO-015 |
| S-2 | سطل زباله قابل بازیابی | **IMPLEMENTED / TESTED (CI)؛ GUI NOT VERIFIED**. | `trash.rs`، `TrashWorkspace.tsx` | تست دستی Move→Restore→Permanent delete | P2؛ EXO-012 |
| S-3 | پردازش پس‌زمینه با پیشرفت واقعی | **PARTIALLY IMPLEMENTED**. اسکن Organizer در `spawn_blocking` با Cancel و رویداد پیشرفت؛ صف انتقال پیشرفت بایتی واقعی دارد؛ Library Scanner پیشرفت دارد؛ Job پایدار/Resume/صف Organizer وجود ندارد. | `organizer.rs`، `library_scanner.rs`، `transfer_engine`، `OrganizerWorkspace.tsx` | تست تغییر صفحه و Restart وسط اسکن | P2؛ EXO-007 |
| S-4 | فیلتر سنی و محتوایی | **NOT IMPLEMENTED**. فقط فیلد `adult` پاسخ TMDB وجود دارد؛ برچسب دستی، فیلتر +۱۸ و مخفی‌سازی پیاده نشده. | — (طراحی در `models.rs`/`media.rs`/UI) | تست برچسب دستی/فیلتر/اولویت تصمیم کاربر | P2؛ EXO-008 |
| S-5 | علامت‌گذاری اختصاصی آثار | **NOT IMPLEMENTED**. | — | همان تست S-4 | P2؛ EXO-008 |
| S-6 | بهینه‌سازی پردازش دسته‌ای Organizer | **PARTIALLY IMPLEMENTED**. دسته‌بندی `CHUNK_SIZE` در UI، کش probe، اسکن افزایشی کتابخانه و batch SQLite موجود است؛ بنچمارک قبل/بعد و بهینه‌سازی هدفمند انجام نشده. | `OrganizerWorkspace.tsx`، `organizer.rs`، `library_scanner.rs`، `probe_cache.rs` | بنچمارک روی پوشه ساختگی بزرگ | P2؛ EXO-017 |
| S-7 | بهبود تجربه مدیریت نسخه‌های مختلف | **PARTIALLY IMPLEMENTED / NOT VERIFIED**. تب «مدیریت نسخه‌ها» گروه‌بندی می‌کند و تکراری‌ها را علامت می‌زند؛ بازبینی UI و تشخیص قطعی نسخه/ترک انجام نشده. | `OrganizerWorkspace.tsx`، `model.ts` | تست UI + مقایسه نسخه‌ها | P2؛ EXO-015 |

## اولویت بعدی پیشنهادی (بر اساس این Backlog)

1. **ویندوز واقعی (EXO-019):** نصب build 25 و تست P0-1/P0-2/O-1 تا هر مورد واقعاً VERIFIED شود.
2. **B-1..B-6 (EXO-003):** یکپارچه‌سازی بنر/پوستر/تریلر با ذخیره مستقل، تشخیص مفقود، Retry و صف پس‌زمینه.
3. **O-4/O-5/O-8 و L-4/L-5 (EXO-006/EXO-016):** جریان واحد موارد ناقص + دلیل ناقص‌بودن + فیلتر بدون پوستر/بنر.
4. **O-2:** جستجوی دسته‌ای Unmatchedها (ادامه O-1).
5. **S-1/S-7 (EXO-015):** تشخیص تکراری با Hash و جدا کردن HardSub/دوبله با شاهد فنی.
