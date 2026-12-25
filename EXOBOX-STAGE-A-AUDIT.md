# EXOBOX — گزارش Stage A (ممیزی کار Agentهای قبلی)

تاریخ: ۲۰۲۶-۱۲-۲۵ · فقط بررسی؛ **هیچ کدی تغییر داده نشد**
شاخه واقعی بررسی‌شده: `origin/feature/storage-completion` در `b2590e7` (کامیت مستندات پس از build 27)
`main` روی ریموت: `b95e0de` (بدون تغییر)

> وضعیت چک‌اوت این محیط: شاخه کاری این نشست (`freebuff/7131ab6d3c2d092b5ac46969`) روی `b95e0de` / نسخه ۱٫۰٫۰ است و کد Organizer/Trash/TransferEngine جدید را ندارد. همه بررسی‌های این گزارش روی محتوای واقعی `origin/feature/storage-completion` انجام شد (فایل‌ها با `git archive` در پوشه موقت خوانده شدند). هیچ شاخه‌ای merge/جابه‌جا یا push نشد. `freebuff/a69008788661ab089de41dc6` (Transfer queue engine) هم خوانده نشد چون شاخه کاری این پروژه نیست.

---

## 1. قابلیت‌هایی که قبلاً پیاده‌سازی شده‌اند (در کد شاخه feature)

| حوزه | شاهد در کد | وضعیت واقعی |
|---|---|---|
| Central Data Manager + کاتالوگ + هویت Volume + Integrity + Backup | `commands/data_manager.rs`, `db/backup.rs` | پیاده‌شده؛ تست CI |
| Library Scanner افزایشی | `commands/library_scanner.rs` | پیاده‌شده؛ تست CI (فقط API؛ مصرف‌کننده UI ندارد) |
| TransferEngine پایدار | `src-tauri/transfer_engine/` (صف، Pause/Resume/Skip/Cancel/Retry، SHA-256، Manifest، Recovery، Finalizer، حجم‌سنجی/رزرو، هشدار مقصد) | پیاده‌شده؛ تست‌های سناریو در CI ویندوز |
| Move اتمیک همان Volume با هویت واقعی Volume | `transfer_engine` + `mover.rs` + `fsutil::same_volume` + `disk_identity.rs` | پیاده‌شده؛ تست‌های ۲۴–۲۷ سناریو پاس |
| Copy Only / بین Volumeها: Copy → تأیید اندازه و SHA-256 → Trash مبدأ → Finalizer | `transfer_engine/src/lib.rs`, `mover.rs` | پیاده‌شده؛ تست CI |
| Trash داخلی قابل بازیابی + Restore با بررسی هش/هویت + Permanent Delete با تأیید صریح | `commands/trash.rs`, `TrashWorkspace.tsx` | پیاده‌شده؛ تست CI |
| Journal انتقال (`transfer_journal`) و بکاپ پیش از Migration (`db::init`, `SCHEMA_VERSION=4`) | `db/mod.rs`, `db/backup.rs`, `mover.rs` | پیاده‌شده؛ تست CI |
| Organizer: اسکن فقط‌خواندنی منابع، شناسایی تک/دسته‌ای با کاتالوگ آفلاین، جستجوی کاتالوگ | `commands/organizer.rs`, `organizer/normalize.rs`, `ranking.rs` | پیاده‌شده؛ تست CI |
| Organizer: تصمیم دستی (تأیید/رد/نادیده‌گرفتن + انتخاب عنوان + فصل/قسمت دستی) با ذخیره پایدار فایل JSON | `organizer_save_state/load_state`, `CatalogDetailPanel.tsx`, `model.ts` | پیاده‌شده؛ تست TS/CI |
| Organizer: «تطبیق فایل‌های باقی‌مانده» (`isRemainingEntry`, کارت/فیلتر) | `model.ts`, `OrganizerWorkspace.tsx` | پیاده‌شده؛ تست TS/CI |
| Organizer: اعتبارسنجی واقعی مسیر (available/missing/offline/permission_denied) و دروازه گروهی انتقال | `model.ts::evaluateTransferGate`, `files.rs`, `OrganizerWorkspace.tsx` | پیاده‌شده؛ تست CI |
| Organizer: هویت سریال/قسمت، ادغام افزایشی فصل‌ها، عدم ادغام فایل‌های فیزیکی مختلف | `organizer/series.rs`, `media.rs::identity_matches/insert_item` | پیاده‌شده؛ تست Rust/CI |
| Organizer: آینه‌ی مسیر پیش‌نمایش TS/Rust + گیت مقصد در `enqueue_transfer_job` | `src/utils/destinationPlan.ts`, `organizer/series.rs`, `transfer_queue.rs` | پیاده‌شده؛ تست TS + Rust/CI |
| تشخیص الگوهای فصل/قسمت: `S01E02`, `S01.E02`, `1x02`, `Season 1 Episode 02`, `S01/E02`, `قسمت`, `فصل` + ارقام فارسی/عربی + `فصل اول`..`بیستم` + S001 | `normalize.rs`, `video_role.rs::parse_season_folder_number` | پیاده‌شده؛ تست CI (با شکاف‌های بخش ۶) |
| تفکیک پایه تریلر/نمونه/Extras از قسمت + اعتبارسنجی پخش تریلر + مسدودسازی پخش قسمت به‌جای تریلر | `video_role.rs`, `scanner.rs`, `local_assets.rs`, `playback.rs` | پیاده‌شده؛ تست CI |
| کش تشخیص FFprobe (کدک، `audio_languages`, `subtitle_languages`) | `probe_cache.rs` | پیاده‌شده؛ تست محدود |
| مسیر ذخیره‌سازی فعلی: `{type}/{subtype}/{country}/{title}` + کشور + `کودکان/` + `Season NN` | `drives.rs::build_relative_path`, `destinationPlan.ts::buildPlanForDrive` | پیاده‌شده؛ تست CI — **با معماری هدف Stage E متفاوت است** |

## 2. قابلیت‌هایی که فقط در مستندات هستند (یا در کد نیستند)

- نگاشت دستی سریال‌های قدیمی ایرانی + سال شمسی (EXO-004b) — فقط در Roadmap/گزارش‌ها.
- تشخیص گروهی سریال از روی مجموعه فایل‌ها (تعداد فایل، فرمت‌ها، حجم، الگو، تکرار در پوشه‌های مجاور) — وجود ندارد.
- نگهداری صریح فایل‌های بدون شماره قسمت به‌عنوان «گروه سریالی با شماره نامشخص» در سطح داده/موتور — وجود ندارد (فعلاً `needs_review` می‌شوند).
- ساختار ذخیره‌سازی هدف: `CinemaArchive/Movies|Series/Iranian|Foreign/Genre/Title (Year)`، پوشه `S01`، حذف پوشه فصل برای سریال تک‌فصل، ژانر در مسیر — وجود ندارد؛ کد فعلی کشورمحور و `Season NN` است.
- وضعیت مستقل Poster / Banner / Trailer + `Missing Artwork` + Retry — پراکنده/ناقص است؛ ستون مستقل بنر برای کتابخانه و بخش Missing وجود ندارد.
- صف پایدار پس‌زمینه Organizer + Resume پس از Restart — وجود ندارد.
- تشخیص تکراری با SHA-256 در Organizer — وجود ندارد (فقط heuristic کیفیت/زبان).
- دسته‌بندی محتوایی +۱۸ و علامت‌گذاری دستی/فیلتر/مخفی‌سازی — وجود ندارد (فقط ستون `age_rating`/`is_kids` و `adult` از TMDB).
- فیلدهای متادیتای هر ترک صوتی/زیرنویس (کانال/عنوان/default/زبان هر ترک) — وجود ندارد؛ فقط زبان/کدک در سطح فایل.
- فایل‌های Handoff مستقل: `EXOBOX-HANDOFF.md`، `EXOBOX-STATE.md`، `EXOBOX-NEXT.md`، `EXOBOX-LOG.md` وجود ندارند؛ STATE/NEXT/LOG فقط بخش‌هایی داخل `EXOBOX-MASTER-ROADMAP.md` هستند. `.vibe-changes/` وجود ندارد (در گزارش‌ها «BLOCKED» ثبت شده). `STORAGE-1.2.0.md` و `CHANGELOG.md` روی شاخه هستند.

## 3. قابلیت‌هایی که واقعاً تست شده‌اند

- **تست‌های خودکار ویندوز CI run 27 روی `88aef5e`: موفق** (TypeScript check، organizer-path-integrity-test، organizer-series-architecture-test، Web build، TransferEngine tests، cargo check اصلی، Core Rust tests شامل `organizer::`, `scanner::`, `video_role::`, `trash::`, `mover::`, `files::`، بیلد NSIS/MSI، انتشار build 27).
- شمارش تست‌های موجود در کد: `organizer.rs` حدود ۲۹ تست، `organizer/normalize.rs` ۱۰، `ranking.rs` ۵، `series.rs` ۸، `sidecar.rs` ۲، `backend_tests.rs` ۵۹، `storage_tests.rs` ۴، `video_role.rs` حدود ۲۰، سناریوهای `transfer_engine/tests/scenarios.rs` ۲۹ سناریو، `organizer-path-integrity-test.ts` ۱۷ بررسی، `organizer-series-architecture-test.ts` ۱۰ بررسی.
- تست‌های Rust خالص `normalize`/`series` روی Linux VM توسط Agent قبلی اجرا و پاس شده‌اند.
- **اجرای کامل crate اصلی روی این Linux VM ممکن نیست** (glib/WebKitGTK نصب نیست)؛ مرجع کامپایل/تست همان CI ویندوز است. در این ممیزی هیچ تستی دوباره اجرا نشد (فقط خواندن کد و بررسی وضعیت GitHub API).
- تست واقعی FFprobe روی ویدیوی واقعی، تست آرشیو واقعی، و تست نصب/GUI ویندوز انجام نشده‌اند.

## 4. موارد تأییدشده در CI ویندوز

- آخرین Run (شماره 27) روی `88aef5e`: `completed / success` (از GitHub API در همین نشست بررسی شد).
- Run شماره 26 روی `214cf8f`: failure فقط در یک تست جدید (`Series.Name` → `Series`)؛ در `88aef5e` رفع و Run 27 موفق شد.
- Release tag `windows-latest`: `EXOBOX Windows development - 1.2.0 (build 27)` با `EXOBOX-Setup-windows-x64.exe` (9,925,692 بایت) و `.msi` (11,399,168 بایت). SHA-256 در Roadmap ثبت شده (`ecea2214…` و `7ff1f4f7…`).
- `main` دست‌نخورده روی `b95e0de`.
- **نکته:** کامیت آخر شاخه `b2590e7` فقط مستندات `[skip ci]` است؛ CI روی آن اجرا نشده، اما هیچ کد جدیدی بعد از `88aef5e` در شاخه نیست.

## 5. مواردی که هنوز در GUI واقعی بررسی نشده‌اند

تمام موارد زیر **NOT VERIFIED** هستند (فقط CI/تست خودکار یا شاهد کد):

- نصب نصاب build 27 روی ویندوز واقعی (و بکاپ DB نسخه ۱٫۱٫۹ قبل از آن).
- باز کردن Organizer و اسکن/شناسایی/پیش‌نمایش/اجرای واقعی روی کپی داده.
- نمایش درخت سریال/فصل/قسمت، بخش عناصر باقی‌مانده، فیلترها، مدیریت نسخه‌ها.
- انتقال واقعی همان Volume و بین دو Volume روی هارد واقعی؛ سرعت؛ عدم کپی اضافه.
- Trash → Restore → Permanent Delete در UI؛ بازیابی پس از قطع برنامه/برق؛ هارد آفلاین؛ تعارض نام.
- برابری واقعی «پیش‌نمایش با مقصد واقعی» روی فایل واقعی.
- دریافت/نمایش Poster/Banner/Trailer و صف پس‌زمینه آن؛ کارت‌های سیاه؛ RTL و تراکم UI.
- پخش واقعی تریلر/قسمت در پلیر ویندوز/Tauri.
- عملکرد روی آرشیو بزرگ واقعی (بنچمارک ۱۰٬۰۰۰ فایل انجام نشده).

## 6. باگ‌ها و شکاف‌های هنوز موجود (نسبت به پرامپت مادر جدید B تا O)

1. **B1 — نام سریال از پوشه بدون پوشه فصل استخراج نمی‌شود.** در `organizer.rs::identify_with_pool`، انتقال عنوان پوشه به `effective_title` فقط وقتی انجام می‌شود که `folder_ctx.season`/`extra`/`parsed.season`/`parsed.episode` وجود داشته باشد. برای `Series Name/01.mkv` هیچ‌کدام نیست → عنوان از پوشه گرفته نمی‌شود و خروجی `needs_review` با «شماره تنها بدون پوشه فصل صریح» است. مثال صریح B1 رفع نمی‌شود.
2. **B3/B4/B5 — سریال‌های قدیمی ایرانی و گروه فایل‌ها:** `سریال قدیمی/1.mkv`, `2.mp4`, `4.avi` هر یک جداگانه `needs_review`/`unmatched` می‌شوند. هیچ تحلیل گروهی (تعداد فایل ویدیویی، پسوندها، حجم، فاصله حجم، الگوی نام، ترتیب طبیعی، شباهت ساختار، تکرار در پوشه‌های مجاور) وجود ندارد. نگاشت دستی سریال قدیمی ایرانی و سال شمسی پیاده نیست. ترتیب طبیعی نمایش از شماره قسمت مستقل نیست چون گروه‌بندی/مدل داده‌ای برای «گروه بدون شماره» وجود ندارد.
3. **B6 — Natural Sort با ارقام فارسی/عربی:** `fsutil::natural_cmp` فقط ارقام ASCII را در `tokenize` عددی می‌بیند و ورودی را از `to_latin_digits` عبور نمی‌دهد. در Organizer UI نیز مرتب‌سازی صریح natural برای ردیف‌ها/گروه‌ها وجود ندارد؛ `aggregateSeries` فقط بر اساس `episode` عددی مرتب می‌کند و قسمت‌های نامشخص ترتیب ورودی را نگه می‌دارند.
4. **B7/D — چند نسخه از یک فیلم/قسمت:** هر فایل Organizer یک `MediaItem` مستقل است (`id = org-<hash(path)>`). برای فیلم، چند کیفیت/نسخه دو رکورد کتابخانه‌ای جدا می‌شوند (نه نسخه‌های یک اثر). `identity_matches` عمداً فایل‌های فیزیکی مختلف را ادغام نمی‌کند (درست برای قسمت‌ها، ولی مدل «فیلم → نسخه‌ها» وجود ندارد).
5. **D — تشخیص صوت/زیرنویس:** تفکیک HardSub/دوبله/زبان اصلی فقط از توکن‌های نام فایل (`release.audio/subtitle`) و heuristic `parseTech` است؛ `probe_cache` به Organizer وصل نیست؛ فایل چندزبانه/چندترک ممکن است تک‌زبانه دیده شود؛ ترک‌های صوتی/زیرنویس به‌صورت داده ذخیره نمی‌شوند. تشخیص تکراری با Hash وجود ندارد.
6. **E — ساختار ذخیره‌سازی با هدف جدید نمی‌خواند:** default template `{type}/{subtype}/{country}/{title}` است با پوشه‌های فارسی «فیلم سینمایی/سریال/کشور»؛ `build_relative_path` (Rust) و `buildPlanForDrive` (TS) همیشه `Season {NN}` می‌سازند.
   - E2: نام فصل باید `S01` باشد؛ فعلاً `Season 01` است.
   - E3: سریال تک‌فصل باید بدون پوشه `S01` باشد؛ هیچ منطق تشخیص تک‌فصل/حذف پوشه وجود ندارد و هر قسمت با فصل شناخته‌شده `Season NN` می‌گیرد.
   - E: تفکیک `Movies/Series` و `Iranian/Foreign` و استفاده از ژانر در مسیر وجود ندارد.
   - E4: فصل نامشخص پوشه جعلی نمی‌سازد (خوب)، اما گیت انتقال `season=None` را مجاز می‌داند و تأیید جداگانه/بازداشت انتقال به ساختار چندفصلی ندارد.
7. **F — Poster/Banner/Trailer/Missing Artwork:** `MediaItem` فقط `posterUrl`/`backdropUrl`/`trailerUrl` دارد؛ DB ستون `poster_path`/`trailer_path`/`backdrop_url` دارد ولی مسیر مستقل محلی برای بنر/بک‌دراپ ندارد. `completeness.ts` بنر را در فیلدهای ناقص نمی‌آورد. بخش `Missing Artwork`، فیلتر «بدون پوستر/بدون بنر»، Retry یکپارچه بنر و قاعده «نمایش‌نشدن آثار بدون کاور در نمای عادی با حفظ در موارد ناقص» پیاده نشده. `local_assets.rs` نام‌های banner/backdrop را می‌شناسد ولی به مدل کتابخانه/DB متصل نیست. تریلر در Organizer/اسکنر از قسمت جدا می‌شود (این درست است و باید حفظ شود).
8. **G — UX/پس‌زمینه:** اسکن در `spawn_blocking` با Cancel و رویداد پیشرفت است، اما حلقه شناسایی دسته‌ای در Frontend (`OrganizerWorkspace.handleScan`) اجرا می‌شود؛ خروج/Unmount یعنی توقف شناسایی و از دست رفتن نتیجه در جریان. Job پایدار Organizer/Resume وجود ندارد. پیشرفت شمارش `scanned` را دارد ولی «تعداد کل/باقی‌مانده/شناسایی‌شده/نیازمند بررسی/خطاها/سرعت/پوشه در حال پردازش» به‌صورت کامل و واقعی نمایش داده نمی‌شود. `aggregateSeries` (درخت Series→Season→Episode→Versions) در `model.ts` هست ولی **هیچ مصرف‌کننده UI ندارد**؛ نمای سریال/فصل/قسمت و بخش Unassigned در UI پیاده نشده.
9. **I — هویت فایل:** شناسه رکوردهای Organizer `org-<hash(path)>` است؛ یعنی تغییر مسیر/نام، هویت را عوض می‌کند. ترکیب «مشخصات فایل + شناسه Volume + Hash محتوا + شناسه داخلی» برای تطبیق اسکن مجدد در کتابخانه پیاده نشده (Volume identity و SHA در موتور انتقال هست، ولی در هویت رکورد Organizer/library نیست).
10. **J — محتوای حساس/+۱۸:** فقط ستون `age_rating`/`is_kids` و `adult` از TMDB وجود دارد؛ برچسب دستی، فیلتر +۱۸، مخفی‌سازی پیش‌فرض و مدیریت دسته‌بندی وجود ندارد.
11. **ناهمگونی فهرست پسوندها:** `fsutil::VIDEO_EXTENSIONS` کوتاه‌تر از `series::MEDIA_EXTENSIONS` است؛ فرمت‌هایی مثل `m2ts`, `vob`, `rmvb`, `divx`, `ogv`, `asf`, `3gp` در یکی مدیا و در دیگری غیرمدیا محسوب می‌شوند (اسکن Organizer از `fsutil::is_video_file` استفاده می‌کند).
12. **K — پوشش تست:** تست‌هایی برای نگاشت سریال قدیمی ایرانی، گروه فایل بدون شماره، Natural Sort ارقام فارسی، ساختار `S01`/تک‌فصل، بنر/Missing Artwork، چند نسخه فیلم، AudioTrack واقعی و فیلتر +۱۸ وجود ندارد.
13. **مستندات/Handoff:** فایل‌های مستقل `EXOBOX-HANDOFF/STATE/NEXT/LOG` و `.vibe-changes/` وجود ندارند؛ فقط Roadmap بخش STATE/NEXT/LOG دارد.

## 7. کدام اصلاحات قبلی ممکن است با تغییرات جدید تداخل داشته باشند

- **قواعد مسیر آینه‌شده TS/Rust:** `drives.rs::build_relative_path` و `src/utils/destinationPlan.ts::buildPlanForDrive` عمداً یکی هستند و تست‌های `destination_plan_keeps_series_together_and_avoids_fake_season` و `organizer-series-architecture-test.ts` خروجی `Season 01` و ساختار «نوع/کشور/عنوان» را assert می‌کنند. تغییر Stage E باید هم‌زمان در Rust و TS و تست‌های هر دو انجام شود، وگرنه گیت `expectedDestination` در `enqueue_transfer_job` انتقال را رد می‌کند.
- **گیت سریال Organizer (`organizer_series_block_reason`):** فعلاً هر سریال Organizer بدون شماره قسمت را مسدود می‌کند. این با B5 (حفظ بدون شماره جعلی) سازگار است، ولی جریان نگاشت دستی/شماره‌گذاری آینده را تا طراحی تأیید/Override مسدود می‌کند؛ باید با احتیاط و همراه با تست تغییر کند.
- **`identity_matches` و ادغام افزایشی `seasons`:** اصلاحات تازه (BUG-011/012/013/014) نباید بازنویسی شوند؛ هر تغییر هویت فیلم→نسخه‌ها باید افزایشی باشد و رکوردهای قبلی را ادغام/حذف نکند.
- **پارسر پوشه `parse_folder_name`:** اصلاح `Series.Name` نباید با استخراج عنوان از پوشه‌های بدون فصل (B1) یا گروه‌بندی قدیمی ایرانی تداخل کند؛ باید تست‌های موجود `normalize.rs` حفظ شوند.
- **Template قابل‌تنظیم هاردها:** کاربر می‌تواند `pathTemplate` دلخواه (از جمله `{season}`) در `settings`/DB هاردها ذخیره کرده باشد؛ تغییر پیش‌فرض به ساختار Stage E نباید مسیرهای ذخیره‌شده قبلی را بی‌صدا عوض کند (نیاز به تصمیم/مهاجرت افزایشی).
- **تمپلیت `{type}/{country}` و `کودکان/`:** قاعده کودکان و کشور در مسیر فعلی با «Iranian/Foreign/Genre» جدید باید جایگزین/نگاشت شود؛ تست‌های `backend_tests` مربوط به `کودکان` تحت تأثیرند.

## 8. کدام بخش‌ها فقط باید اصلاح شوند و نباید بازنویسی شوند

- **TransferEngine (`src-tauri/transfer_engine/`) و `mover.rs`:** پایدار، تست‌شده در CI، شامل Move اتمیک/بازیابی/تأیید هش/Trash/Finalizer. فقط در صورت نیاز افزایشی扩展 (Extend) شود؛ بازنویسی نشود.
- **Trash (`trash.rs` + `TrashWorkspace.tsx`) و `db/backup.rs` / Migration افزایشی:** حفظ شوند.
- **ساختار آینه‌ی مقصد (Rust + TS):** معماری درست است؛ فقط قواعد داخل هر دو هم‌زمان اصلاح شود، نه جایگزینی با پیاده‌سازی جدا.
- **`organizer/series.rs`، `normalize.rs`، `video_role.rs`:** پایه‌ی خوب با تست‌های موجود؛ افزایشی扩展 و تست اضافه شود.
- **`identity_matches` / `insert_item` / `seasons` افزایشی در `media.rs`:** حفظ شود.
- **مسیرهای موجود Organizer (`OrganizerWorkspace.tsx`، `CatalogDetailPanel.tsx`، `model.ts`):** تکمیل شود (نمای درخت، پس‌زمینه، باقی‌مانده، بنر)؛ `IncompleteOrganizer.tsx` (~۲۵۸۰ خط) بازنویسی نشود تا مصرف‌کننده‌ها بررسی شوند.
- **رفع‌های BUG-011..014 اخیر** (`series.rs`, `destinationPlan.ts`, گیت `expectedDestination`, ادغام افزایشی فصل‌ها) پایه‌ی فازهای بعدی‌اند و نباید حذف شوند.

---

## جمع‌بندی Stage A

- آرشیو واقعی و هیچ کد/دیتابیسی در این ممیزی لمس نشد؛ همه شواهد از کد شاخه `feature/storage-completion` و GitHub API است.
- وضعیت قابل اتکا: موتور انتقال/Trash/Backup و هسته Organizer پایه با تست خودکار ویندوز (run 27، build 27) پاس هستند؛ اما **هیچ‌کدام در GUI/هارد واقعی VERIFIED نیستند**.
- شکاف‌های اصلی نسبت به پرامپت جدید (به ترتیب فاز): (۱) استخراج نام از پوشه برای فایل بدون شماره، (۲) تشخیص گروهی و سریال قدیمی ایرانی + نگاشت دستی + ترتیب طبیعی مستقل، (۳) هویت فیلم/نسخه‌ها و نسخه‌های چندگانه، (۴) ساختار ذخیره‌سازی Stage E (`S01`، تک‌فصل، Movies/Series، Iranian/Foreign، Genre)، (۵) پس‌زمینه پایدار Organizer و نمای درخت سریال، (۶) بنر مستقل/Missing Artwork/Retry، (۷) هویت مبتنی بر محتوا/Volume، (۸) فیلتر محتوایی +۱۸ و تست‌های K.
- گام بعدی پیشنهادی طبق Roadmap/پرامپت: شروع **فاز ۱ (Stage B)** به‌صورت افزایشی روی همان شاخه، اول با تست‌های RED برای B1/B2/B3/B4/B5/B6، بدون تغییر موتور انتقال/DB و با حفظ تست‌های موجود.
