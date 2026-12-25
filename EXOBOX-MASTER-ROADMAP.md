# EXOBOX 1.2.0 — نقشه راه مادر (Master Roadmap)

آخرین به‌روزرسانی: ۲۰۲۶-۱۲-۲۵ · شاخه کاری: `feature/storage-completion` · `main` روی ریموت: `b95e0de` (یک کامیت `Create agent bug list` روی `9e490bf` از اکانت دیگری؛ این نشست `main` را تغییر نداد و merge نکرد)

وضعیت‌ها: `NOT_STARTED` / `IN_PROGRESS` / `IMPLEMENTED` / `TESTED` / `VERIFIED` / `BLOCKED` / `PARTIALLY IMPLEMENTED`

> IMPLEMENTED، TESTED و VERIFIED سه وضعیت جدا هستند. VERIFIED فقط وقتی ثبت می‌شود که خروجی واقعی اجرا دیده شده باشد. تست خودکار سبز ≠ تأیید UI ویندوز.

## قوانین ثابت (خلاصه)

- Windows Desktop فقط (Tauri v2 + Rust + React/TS + SQLite).
- موتور انتقال واحد: گسترش `TransferEngine` موجود؛ موتور دوم ساخته نمی‌شود.
- ممنوع: حذف مستقیم آرشیو، Purge خودکار، بازنویسی مقصد، حذف رکورد به دلیل مسیر نامعتبر، تغییر `main`، Force-push/Reset/History rewrite.
- مهاجرت DB فقط افزایشی + بکاپ پیش از مهاجرت (`db::init`).
- تست‌ها فقط روی پوشه موقت/داده ساختگی.

## وضعیت فازهای ۰ تا ۱۴ (پرامپت مادر)

| فاز | اولویت | موضوع | وضعیت | کامیت/شاهد | گزارش |
|---|---|---|---|---|---|
| 0 | P0 | ممیزی و حفظ وضعیت واقعی | VERIFIED (این نشست) | HEAD `0288e39`؛ CI runs #22–#24 موفق | `EXOBOX-PHASE0-AUDIT.md` |
| 1 | P0 | سلامت مسیرها + بازیابی Catalog + «تطبیق فایل‌های باقی‌مانده» | IMPLEMENTED / TESTED (CI)؛ GUI NOT VERIFIED | بخش مسیرها: `749af04` (CI run #24 موفق). دکمه «تطبیق فایل‌های باقی‌مانده»: `48ca091` (۱۷ تست TS + CI run #25 موفق) | `EXOBOX-ORGANIZER-PATH-INTEGRITY-REPORT.md`، `EXOBOX-PHASE1-ADDENDUM.md` |
| 2 | P0 | اصلاح TransferEngine (Move اتمیک همان Volume، هویت واقعی Volume، بین Volumeها) | IMPLEMENTED / TESTED (موتور محلی + CI ویندوز)؛ GUI NOT VERIFIED | `c8b53b1`: تست‌های ۲۴–۲۷ سناریو پاس (۳+۲۹ محلی)؛ CI run #25 موفق: TransferEngine tests + Core Rust tests شامل `mover::` جدید + بیلد NSIS/MSI | `EXOBOX-PHASE2-TRANSFER-ENGINE-REPORT.md` |
| 3 | P0 | Trash و حذف امن | IMPLEMENTED / TESTED (CI)؛ GUI NOT VERIFIED | `d5d63d0`، `8fe2a1f`؛ CI run #21/#24 موفق | `EXOBOX-TRASH-AND-ORGANIZER-REPORT.md` |
| 4 | P1 | شناسایی فیلم/سریال + نگاشت دستی سریال‌های قدیمی ایرانی | IMPLEMENTED / TESTED (CI)؛ GUI NOT VERIFIED | Stage B: `ea1a0e7` + `22b6499`؛ CI run #28 موفق. گروه چندفرمتی، سال شمسی، Natural Sort، شماره گمشده، کنترل‌های دستی پایدار و درخت سریال/Preview؛ نگاشت کامل جدول کاتالوگ برای سریال قدیمی هنوز نیست | `EXOBOX-STAGE-B-IDENTIFICATION-REPORT.md` |
| 5 | P1 | نسخه‌ها/HardSub/Duplicate | PARTIALLY IMPLEMENTED | گروه‌بندی نسخه در `model.ts::analyzeVersions` بر اساس کیفیت+زبان؛ HardSub (`audio='sub'`) از دوبله جداست؛ تشخیص تکراری فقط heuristic کیفیت/زبان و بدون Hash/AudioTrack | — |
| 6 | P2 | تحلیل صوت و زبان‌ها | PARTIALLY IMPLEMENTED | `probe_cache.rs`: codec صوتی/تصویری، `audio_languages`، `subtitle_languages` در سطح فایل + کش؛ فهرست کامل ترک‌ها (کانال/عنوان/default/codec هر ترک) و UI و انتخاب: NOT_STARTED. هیچ حذفی انجام نمی‌شود. | — |
| 7 | P1 | بنر/پوستر/Trailer | PARTIALLY IMPLEMENTED / NOT VERIFIED | TMDB `backdropUrl`/پوستر، پرچم‌های اسکرپر، `trailers.rs` (yt-dlp)، `enrichment.rs`، `PosterImage`؛ صف پس‌زمینه واحد با Retry/تشخیص خرابی/عدم توقف انتقال و UX یکنواخت بنر افقی: نیازمند تکمیل و تأیید | — |
| 8 | P1 | UX کتابخانه | PARTIALLY IMPLEMENTED / NOT VERIFIED | `MediaGrid`، `LibraryToolbar`، `MovieDetailsDrawer`، `completeness.ts`؛ قاعده پنهان‌کردن آثار بدون پوستر در نمای عادی (با حفظ در موارد ناقص) پیاده/تأیید نشده | — |
| 9 | P1 | ساده‌سازی ساختار موارد ناقص/Organizer | NOT_STARTED | `IncompleteOrganizer.tsx` (~۲۵۸۰ خط) و `OrganizerWorkspace.tsx` هر دو موجود؛ بررسی مصرف‌کننده‌ها پیش از تغییر لازم است | — |
| 10 | P1 | Organizer Background Processing | PARTIALLY IMPLEMENTED | اسکن در `spawn_blocking` با Cancel و رویداد پیشرفت ادامه دارد؛ ولی Job پایدار/Resume پس از Restart/صف: NOT_STARTED؛ UI state با unmount از دست می‌رود (نیازمند تأیید) | — |
| 11 | P2 | دسته‌بندی محتوایی +۱۸ | NOT_STARTED | فقط فیلد `adult` پاسخ TMDB وجود دارد؛ برچسب دستی/فیلتر/مخفی‌سازی/UI: NOT_STARTED | — |
| 12 | P2 | بهینه‌سازی عملکرد Rust | NOT_STARTED (بنیادها موجود) | کش probe، اسکن افزایشی، batch SQLite موجود است؛ بنچمارک قبل/بعد و بهینه‌سازی هدفمند انجام نشده | — |
| 13 | P2 | تست یکپارچگی | PARTIALLY IMPLEMENTED | سناریوهای موتور ۱–۲۷ (کپی/توقف/ادامه/قطع/Recovery/Manifest/Trash/همان‌Volume)، تست‌های Organizer/Trash/Mover، ۱۷ تست مسیر؛ مجموعه واحد E2E روی GUI ویندوز: NOT_STARTED | — |
| 14 | P2 | Build و نصب ویندوز | Build VERIFIED (CI)؛ نصب/اجرا NOT VERIFIED | run #24 روی `0288e39`: NSIS `c487b862…` (9,919,244 B) و MSI `190be567…` (11,386,880 B)؛ نصب و تست GUI انجام نشد | `EXOBOX-ORGANIZER-PATH-INTEGRITY-REPORT.md` |

## فهرست تسک‌ها (شناسه مستقل)

| شناسه | فاز | عنوان | وضعیت | کامیت/شاهد | تسک بعدی |
|---|---|---|---|---|---|
| EXO-001 | 2 | Same-volume atomic move با هویت واقعی Volume | IMPLEMENTED / TESTED (موتور + CI ویندوز)؛ GUI NOT VERIFIED | `c8b53b1`؛ `transfer_engine` tests 24, 25, 27؛ `mover::deferred_move_on_same_volume_uses_atomic_rename`؛ CI run #25 موفق | تست دستی ویندوز روی هارد واقعی (همان Volume و دو Volume) |
| EXO-002 | 1 | تطبیق فایل‌های باقی‌مانده | IMPLEMENTED / TESTED (TS + CI)؛ GUI NOT VERIFIED | `48ca091`؛ `isRemainingEntry` + دکمه/فیلتر/کارت داشبورد؛ تست‌های ۱۵–۱۷؛ CI run #25 موفق (Organizer path integrity checks) | تأیید بصری ویندوز و تست با کاتالوگ واقعی روی کپی داده |
| EXO-003 | 7 | مدیریت بنر/پوستر/Trailer | PARTIALLY IMPLEMENTED / NOT VERIFIED | — | یکپارچه‌سازی صف پس‌زمینه، Retry، تشخیص تصویر خراب، نمایش بنر افقی مستقل |
| EXO-004 | 4 | شناسایی سریال و الگوها | PARTIALLY IMPLEMENTED (الگوها تست‌شده) | `normalize.rs`, `organizer.rs`؛ تست‌های CI | تست بیشتر الگوهای مرزی + نگاشت دستی (EXO-004b) |
| EXO-004b | 4 | نگاشت دستی سریال‌های قدیمی ایرانی + سال شمسی | PARTIALLY IMPLEMENTED / TESTED (CI)؛ GUI NOT VERIFIED | `22b6499`: گروه‌بندی قدیمی، سال شمسی حفظ‌شده، نام/تأیید/نادیده‌گرفتن/انتقال فایل پایدار در `organizer_state.json`؛ CI run #28 موفق | تأیید ویندوز و تصمیم مالک درباره نگاشت مستقیم به کاتالوگ |
| EXO-005 | 6 | تشخیص ترک‌های صوتی | PARTIALLY IMPLEMENTED | `probe_cache.rs` (زبان/کدک در سطح فایل) | لیست کامل ترک‌ها از FFprobe + مدل داده + نمایش؛ اندازه‌گیری CPU |
| EXO-005b | 6 | انتخاب/نگهداری Audio Track | NOT_STARTED (Backlog) | — | فقط پس از تکمیل EXO-005 و با تأیید کاربر |
| EXO-006 | 8 | UX کتابخانه و قاعده آثار بدون پوستر | PARTIALLY IMPLEMENTED / NOT VERIFIED | `MediaGrid`, `LibraryToolbar`, `completeness.ts` | پیاده‌سازی پنهان‌سازی بدون‌پوستر در نمای عادی + بخش ناقص‌ها + اسکرین‌شات ویندوز |
| EXO-007 | 10 | Organizer پس‌زمینه پایدار | PARTIALLY IMPLEMENTED | `organizer_scan_sources` + Cancel + progress event | Job پایدار در DB، Resume، صف، کنترل Worker |
| EXO-008 | 11 | دسته‌بندی محتوایی +۱۸ | NOT_STARTED | — | مدل داده + برچسب دستی (اولویت بر تشخیص خودکار) + فیلتر/مخفی‌سازی |
| EXO-009 | 1 | سلامت مسیرها و Revalidate | IMPLEMENTED / TESTED / CI VERIFIED؛ GUI NOT VERIFIED | `749af04`؛ CI run #24 موفق؛ ۱۰ تست Rust + ۱۴ تست TS | تست دستی حذف/قطع/وصل روی ویندوز |
| EXO-010 | 3 | Central Data Manager | TESTED (CI)؛ GUI NOT VERIFIED | `500c52c` + hardening؛ ۱۶ تست | تست UI ویندوز |
| EXO-011 | 2 (قدیمی) | Incremental Library Scanner | TESTED (CI) | `library_scanner.rs`؛ ۷ تست | — |
| EXO-011b | 2 (قدیمی) | اتصال Library Scanner به UI | NOT_STARTED | API فرانت‌اند موجود؛ مصرف‌کننده ندارد | اتصال به صفحه اسکن کتابخانه |
| EXO-012 | 3 | Internal Trash (backend + UI) | TESTED (CI)؛ GUI NOT VERIFIED | `trash.rs` (۸ تست)، `TrashWorkspace.tsx`، CI run #21 موفق | تست دستی Move→Restore→Permanent delete، تعارض، هارد آفلاین |
| EXO-013 | 2 | TransferEngine: کپی/تأیید/Recovery/Copy Only/Manifest | TESTED (موتور + CI) | سناریوهای ۱–۲۷؛ تست‌های `mover::` | تست یکپارچگی با GUI |
| EXO-014 | 7 (ظرفیت) | Capacity Manager و رزروها | PARTIALLY IMPLEMENTED | `drives.rs`, `transfer_queue.rs`؛ رزرو ۰ برای Move همان‌Volume (این نشست) | Audit کامل مسیرهای رزرو/آزادسازی و تست ویندوز |
| EXO-015 | 5 | تشخیص Duplicate با Hash/مشخصات فنی | NOT_STARTED | فعلاً heuristic کیفیت+زبان با برچسب «نیازمند بررسی هش» | طراحی مقایسه Hash/اندازه/ترک‌ها بدون حذف خودکار |
| EXO-016 | 9 | ساده‌سازی ساختار Organizer/موارد ناقص | NOT_STARTED | — | بررسی مصرف‌کننده‌ها، سپس جریان واحد |
| EXO-017 | 12 | بهینه‌سازی با بنچمارک | NOT_STARTED | زیرساخت کش/اسکن افزایشی موجود | اندازه‌گیری قبل/بعد، حذف N+1، محدودیت هم‌زمانی |
| EXO-018 | 13 | مجموعه تست یکپارچگی ۲۲ سناریو | PARTIALLY IMPLEMENTED | موتور/Organizer/مسیرها | تکمیل سناریوهای GUI و هارد واقعی |
| EXO-019 | 14 | نصب ویندوز و تأیید دستی | BLOCKED (VM لینوکسی) / Build VERIFIED | CI run #24؛ نصاب‌ها ساخته و آپلود شد | نصب `EXOBOX-Setup-windows-x64.exe` روی ویندوز با بکاپ قبلی |
| EXO-020 | Backlog | تبلیغ اختصاصی ابتدای ویدئو | NOT_STARTED | — | فقط ثبت معماری/نیازمندی؛ اجرا با تأیید جداگانه |
| EXO-021 | Backlog | انتخاب زبان/صوت | NOT_STARTED | — | وابسته به EXO-005 |

## باگ‌های شناسایی‌شده

| شناسه | وضعیت | شرح | ریشه/اصلاح |
|---|---|---|---|
| BUG-001 | FIXED (`b005c03`) | `strip_extension` نام پوشه‌های `Dark.S01`/`Movie.2024` را می‌برید و بعد `01.mp4` را بد می‌شناخت | فقط پسوند حروفی یا ظرف‌های شناخته‌شده حذف می‌شود |
| BUG-002 | FIXED (`1cee2aa`) | فصل داخل پوشه `Dark.S01` به رکوردهای ریشه منتقل نمی‌شد | `build_folder_context` فصل/عنوان پوشه را بدون نشانه قسمت به ارث می‌دهد |
| BUG-003 | FIXED (`8fe2a1f`) | race تست‌های موازی Trash روی registry شبیه‌سازی Volume | حذف پاک‌سازی سراسری در تست |
| BUG-004 | FIXED (`749af04`) | فایل ناموجود/آفلاین بدون تشخیص واقعی و انتقال ممکن بود؛ Explorer خطا را مخفی می‌کرد | `PathStatus`، `reveal_path` اعتبارسنجی‌شده، دروازه انتقال گروهی |
| BUG-005 | FIXED (این نشست) | `same_volume` فقط حرف درایو را مقایسه می‌کرد؛ Move واقعی در برنامه همیشه کپی می‌کرد (نیاز به ۲ برابر فضا) | هویت واقعی Volume (`disk_identity::probe_root`) + rename اتمیک در موتور و mover؛ تست‌های ۲۴/۲۵/۲۷ |
| BUG-006 | FIXED (این نشست) | `release_terminal_reservations`/`reserve_again` حجم کل را رزرو می‌کردند حتی برای Move همان‌Volume | `CASE WHEN same_volume=1 THEN 0 ...` + رزرو ۰ در enqueue |
| BUG-007 | OPEN | تشخیص تکراری فقط heuristic کیفیت/زبان است | EXO-015 |
| BUG-008 | OPEN | قاعده پنهان‌کردن آثار بدون پوستر در نمای عادی اجرا/تأیید نشده | EXO-006 |
| BUG-009 | OPEN | نگاشت دستی سریال‌های قدیمی ایرانی وجود ندارد | EXO-004b |
| BUG-010 | OPEN | UI ویندوز/نصاب نصب‌شده روی این VM قابل اجرا نیست | EXO-019 |
| BUG-011 | FIXED (`acf6259`، `214cf8f`) | `identity_matches` قسمت‌های هم‌عنوان/هم‌سال یک سریال را ادغام می‌کرد، `id` قسمت‌های بعدی را حذف می‌کرد و آن‌ها را از صف می‌انداخت | هویت فایل فیزیکی/سریال/فصل/قسمت در `identity_matches`؛ برگرداندن شناسه ذخیره‌شده از `upsert_item` و بررسی آن در UI؛ تست DB `series_episodes_keep_identity_and_seasons_survive_reupsert` |
| BUG-012 | FIXED (`acf6259`) | `insert_item` با `DELETE FROM seasons` اطلاعات فصل/فایل‌های قبلی را در ثبت ناقص یا تکراری پاک می‌کرد | ادغام افزایشی فصل‌ها با UPSERT (اجتماع `episode_files`، `episode_count` بدون کاهش، حفظ `folder_path`/`folder_name`)؛ بدون تغییر Schema؛ تست DB |
| BUG-013 | FIXED (`acf6259`، `88aef5e`) | `is_file_leaf` هر پوشه نقطه‌دار را فایل می‌دانست؛ پوشه عددی نامزد عنوان می‌شد؛ `parse_release_name` پسوند `.Name` را از نام پوشه می‌برید | `organizer/series.rs` خالص (پسوند واقعی مدیا/نام فایل)، `parse_folder_name`، `folder_title_candidate`؛ تست‌های Rust + standalone |
| BUG-014 | FIXED (`214cf8f`) | مسیر پیش‌نمایش TS با `build_relative_path` Rust اختلاف داشت (پاک‌سازی/جداکننده/سال/کودکان) و صف مقصد واقعی را با پیش‌نمایش مقایسه نمی‌کرد | `destinationPlan.ts` خالص آینه‌ی Rust؛ `expectedDestination` در `enqueue_transfer_job` و توقف در اختلاف؛ گیت سریال نامطمئن؛ تست‌های TS/Rust |

## وابستگی‌های فنی

- Organizer → `data_manager` → کاتالوگ فقط‌خواندنی؛ تغییر مسیر کاتالوگ فقط از Data Manager.
- همه انتقال‌ها (Organizer، Add Episodes، Inbox، Manual Move) → TransferEngine واحد یا `mover::transfer_entries` (کپی/rename تأییدشده).
- Move بین Volumeها: کپی موقت → `sync_all` → اندازه+SHA-256 → rename نهایی → Finalizer (DB) → Trash handler. شکست در هر مرحله قبل از Finalizer مبدأ را دست‌نخورده می‌گذارد؛ شکست Trash پس از Finalizer فایل مبدأ را دست‌نخورده می‌گذارد و کار را `failed` می‌کند.
- Move همان Volume: rename اتمیک؛ شکست rename → مسیر کپی ایمن؛ بازیابی پس از قطع با تطبیق مقصد موجود و نبود مبدأ.
- Trash به هویت Volume (`original_volume_id`) برای Restore وابسته است؛ هویت تأییدنشده = fail-closed.

## Backlog مستقل مالک (از `main`)

فایل `agent bug list` در `main` (`b95e0de`، روی `9e490bf`) یک Backlog مستقل UX/UI و نیازمندی‌های محصول است. همه ۳۲ مورد آن با وضعیت واقعی کد، فایل‌ها، تست لازم و وابستگی در `EXOBOX-UX-UI-BACKLOG.md` (نسخه ریشه به‌دلیل BLOCKED بودن `.vibe-changes/`) ثبت شده و با شناسه‌های EXO-002/003/004/005/006/007/008/012/015/016/017/019 نگاشت شده است. این Backlog جای باگ‌های این نقشه راه را نمی‌گیرد.

## STATE / NEXT / LOG (Handoff)

### STATE (پایان این نشست)
- شاخه `feature/storage-completion`؛ `main` دست‌نخورده.
- در شروع نشست: HEAD محلی `ec6f7e7`، ریموت `0288e39` → fast-forward.
- کار این نشست (کد): فاز ۲ (Move اتمیک همان Volume + هویت واقعی Volume + رزرو ۰ + بازیابی پس از قطع rename) و EXO-002 (تطبیق فایل‌های باقی‌مانده در Organizer)؛ مستندات: ممیزی صفر، Roadmap، گزارش‌های فاز ۱/۲.
- تست‌های محلی پاس: `transfer_engine` → ۳ unit + ۲۹ سناریو (شامل ۲۴–۲۷)؛ `npx tsx scripts/organizer-path-integrity-test.ts` → ۱۷ پاس؛ `npx tsc --noEmit`؛ `npm run build:web`؛ `git diff --check`.
- تست‌های اصلی crate روی Linux VM ممکن نیست (GTK/WebKit نصب نیست) → CI ویندوز بررسی می‌کند.
- کامیت‌ها: `c8b53b1` (فاز ۲)، `48ca091` (فاز ۱ افزونه)، `588756d` (مستندات)؛ push فقط به `feature/storage-completion` (fast-forward، بدون Force).
- **CI ویندوز run #25 روی کامیت `588756d`: completed / success — VERIFIED.** همه مراحل موفق: TypeScript check، Organizer path integrity checks، Web production build، TransferEngine tests، Main Tauri Rust check، Core Rust tests (organizer, scanner, video_role, trash, mover, files)، Build Windows NSIS installer، Build Windows MSI installer، Collect/Upload artifacts، Publish rolling prerelease (build 25).
  - `EXOBOX-Setup-windows-x64.exe` — 9,922,272 بایت — SHA-256 `8f0592e71e568a8fffee3ba38e3e71295785baaef78670f302ce38fcc69fc06f`
  - `EXOBOX-Setup-windows-x64.msi` — 11,395,072 بایت — SHA-256 `f95034dd321ac739240799ba0a49cc9552c46ea3fa9d6ea30ac7690205cc0e9b`
  - صفحه اجرا: https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/runs/51680995685
- نصب واقعی نصاب و تست GUI/هارد واقعی ویندوز انجام نشد — NOT VERIFIED.
- `main` روی ریموت: `b95e0de` (`Create agent bug list` روی `9e490bf`)؛ در این نشست‌ها فقط fetch/خوانده شد و تغییر یا merge نشد. Backlog آن در `EXOBOX-UX-UI-BACKLOG.md` ثبت شد.
- `.vibe-changes/` در این محیط BLOCKED (مخزن خصوصی بدون دسترسی).

### STATE به‌روزرسانی ۲۰۲۶-۱۲-۲۵ — مأموریت Organizer & Series Intelligence
- شروع: HEAD `2cdd347` = ریموت؛ `main` دست‌نخورده (`b95e0de`).
- ریسک‌ها/باگ‌های رفع‌شده: BUG-011 (ادغام اشتباه قسمت‌ها)، BUG-012 (حذف ردیف‌های فصل)، BUG-013 (پوشه نقطه‌دار/نام پوشه)، BUG-014 (اختلاف مسیر پیش‌نمایش/مقصد).
- پیاده‌سازی: `organizer/series.rs` خالص؛ `parse_folder_name`؛ ادغام افزایشی `seasons` + `identity_matches` ایمن + شناسه برگشتی upsert؛ `aggregateSeries`/`seriesTransferBlockReason` در `model.ts`؛ `destinationPlan.ts` خالص (آینه‌ی Rust)؛ `expectedDestination` و گیت سریال Organizer در `enqueue_transfer_job`؛ UI: ردیف مسدود، بررسی شناسه، ارسال مقصد پیش‌نمایش.
- **بدون تغییر Schema/Migration، بدون تغییر موتور انتقال/`mover.rs`، بدون حذف داده.** همه رکوردهای قبلی و شناسه‌ها حفظ می‌شوند.
- تست‌های محلی: `rustc --test` (normalize+series) ۱۸ پاس؛ `npx tsx scripts/organizer-series-architecture-test.ts` ۱۰ بررسی؛ `scripts/organizer-path-integrity-test.ts` ۱۷ بررسی؛ `npx tsc --noEmit`؛ `npm run build:web`؛ `git diff --check`.
- **CI ویندوز run `51723260864` روی `88aef5e`: completed / success — TESTED (AUTOMATED) در CI.** همه مراحل موفق: TypeScript check، Organizer path integrity، Organizer series architecture، Web build، TransferEngine tests، Main Tauri Rust check، Core Rust tests (organizer شامل ۵ تست جدید، scanner، video_role، trash، mover، files)، بیلد NSIS/MSI، آپلود artifacts و انتشار build 27.
  - `EXOBOX-Setup-windows-x64.exe` — 9,925,692 بایت — SHA-256 `ecea2214ce32f60009d5acc8523d26ace4b9e00a6b0ecbd0348b586594a51f64`
  - `EXOBOX-Setup-windows-x64.msi` — 11,399,168 بایت — SHA-256 `7ff1f4f79fb3615e47b859bcd71bbb10e58ef191de7b16bf459da4e5b3d50f72`
  - Run اول `51722105128` روی `214cf8f` فقط یک تست جدید را شکست (`Series.Name`) و در `88aef5e` رفع شد.
- گزارش کامل: `EXOBOX-ORGANIZER-SERIES-ARCHITECTURE-REPORT.md`.
- کامیت‌ها: `acf6259`، `214cf8f`، `88aef5e` + مستندات `[skip ci]`.
- نصب/GUI/هارد واقعی ویندوز: **NOT VERIFIED / BLOCKED**.

### NEXT (به ترتیب)
1. ~~بررسی نتیجه CI ویندوز~~ انجام شد: run #25 موفق (build 25).
2. نصب نصاب build 25 روی ویندوز (با بکاپ DB/تنظیمات نسخه ۱.۱.۹) و تست دستی: Move همان Volume (سرعت/بدون فضای اضافه)، Move بین دو Volume، Trash → Restore، تعارض نام، هارد آفلاین، حذف دائمی فردی/گروهی، دکمه «تطبیق فایل‌های باقی‌مانده».
3. ادامه P1: EXO-003 (بنر/پوستر/تریلر)، EXO-004b (نگاشت دستی سریال‌های قدیمی ایرانی)، EXO-006، EXO-007، EXO-016.

### LOG (توالی این نشست)
1. `cloud_sandbox_create` + بررسی Git/Remote/CI → کشف `0288e39` و `749af04`؛ fast-forward.
2. خواندن گزارش‌ها و کد؛ ممیزی ۱۳ بخش؛ ثبت `EXOBOX-PHASE0-AUDIT.md`.
3. پیاده‌سازی EXO-001 (موتور + fsutil + mover + transfer_queue + ۴ تست موتور + ۱ تست mover).
4. پیاده‌سازی EXO-002 (model/UI/تست‌های ۱۵–۱۷).
5. اجرای بررسی‌ها؛ نوشتن `EXOBOX-MASTER-ROADMAP.md`، `EXOBOX-PHASE1-ADDENDUM.md`، `EXOBOX-PHASE2-TRANSFER-ENGINE-REPORT.md`؛ به‌روزرسانی CHANGELOG/STORAGE.
6. Commit/Push (`c8b53b1`، `48ca091`، `588756d`) و ثبت نتیجه CI: run #25 completed/success؛ release build 25 با نصاب‌های NSIS و MSI (SHA-256 در بخش STATE). مستندات نهایی در کامیت `[skip ci]` بعدی ثبت می‌شوند.

### LOG — مأموریت Organizer & Series Intelligence (۲۰۲۶-۱۲-۲۵)
1. بررسی Git/Remote (`2cdd347`، `main=b95e0de`)؛ خواندن Roadmap/گزارش‌ها و کد Organizer/media/drives/transfer_queue/model.
2. بازتولید ریشه‌ها: BUG-01 (ادغام `identity_matches` + حذف id)، BUG-02 (واگرایی TS/Rust + نبود مقایسه مقصد)، BUG-03 (`DELETE FROM seasons`)، BUG-04 (`value.contains('.')` + پوشه عددی + strip اشتباه).
3. پیاده‌سازی `organizer/series.rs` خالص + تست‌ها؛ اتصال `is_file_leaf`/`build_folder_context`.
4. رفع `media.rs`: `identity_matches`، ادغام افزایشی `seasons`، برگرداندن شناسه؛ تست‌های DB در `organizer::tests`.
5. رفع `transfer_queue.rs`: `expectedDestination` + گیت سریال Organizer.
6. Frontend: `aggregateSeries`/گیت/`analyzeVersions`، `destinationPlan.ts` خالص (آینه Rust)، `expectedDestination` و بررسی شناسه در UI؛ اسکریپت تست ۱۰ بررسی + مرحله CI.
7. Commit/Push (`acf6259`، `214cf8f`)؛ CI run `51722105128` فقط یک تست جدید را شکست (`Series.Name` → `Series`)؛ افزودن `parse_folder_name` + تست (`88aef5e`) و Push؛ CI run `51723260864` همه تست‌ها و Rust check موفق.
8. ثبت گزارش `EXOBOX-ORGANIZER-SERIES-ARCHITECTURE-REPORT.md`، Roadmap، CHANGELOG و STORAGE (کامیت `[skip ci]`).

### STATE به‌روزرسانی ۲۰۲۶-۱۲-۲۵ — Stage B (تکمیل موتور شناسایی + اتصال UI Organizer)
- شاخه `feature/storage-completion`؛ شروع `b2590e7`؛ `main` دست‌نخورده (`b95e0de`).
- کامیت‌های کد: `ea1a0e7` (Backend/شناسایی Stage B) و `22b6499` (UI درخت/کنترل‌های دستی/Preview فقط‌خواندنی)؛ push فقط به `feature/storage-completion` (fast-forward).
- **CI ویندوز run #28 روی `22b6499`: completed / success**؛ Release build 28 منتشر شد (Commit `22b6499`؛ NSIS SHA-256 `8eeedede48824640b9e0506b619bc3bfe98e66c0deb4f1dd48f3339c0637c6b8`). همه مراحل TS، Stage B identification/UI، Core Rust tests، Main Tauri Rust check، TransferEngine tests و بیلد/انتشار موفق.
- تکمیل B1–B6: سقف ۴ والد برای جست‌وجو؛ عنوان از پوشه برای نام خالی/عددی/عمومی (`Series Name/Season 1/episode.mkv` → عنوان + فصل ۱ + قسمت نامشخص)؛ رد پوشه‌های technical؛ گروه قدیمی چندفرمتی Root-aware با Natural Sort، سال شمسی حفظ‌شده، شماره اصلی/گمشده بدون شماره‌گذاری مجدد و بدون فصل/قسمت جعلی؛ عدم تحمیل سریال‌بودن به مجموعه فیلم/تریلر.
- اتصال UI واقعی: `SeriesOrganizationPanel` (درخت `Series → Season → Episode → Versions`، `Unassigned Episodes`، گروه‌های پوشه‌ای و اطلاعات کامل)، کنترل‌های پایدار (اصلاح نام، تأیید/نادیده‌گرفتن و بازگردانی، انتقال/خروج/بازگردانی فایل، ذخیره فصل/قسمت، بدون شماره) متصل به `organizer_state.json` (`decisions` + `manualGroups`)، و `ReadOnlyPreviewPanel` فقط‌خواندنی.
- تست‌های محلی پاس: `tsc --noEmit`، `build:web`، Stage B identification ۸، Stage B UI/model ۹ (SSR/persistence)، architecture ۱۰، path ۱۷، normalize ۱۱، series ۱۱، fsutil ۵، `rustfmt` parse، `git diff --check`.
- **تأییدنشده:** GUI/کلیک واقعی ویندوز، نصب build 28، آرشیو/هارد/کاتالوگ واقعی NOT VERIFIED؛ crate اصلی Tauri روی VM لینوکسی compile نشد (CI ویندوز مرجع است)؛ `.vibe-changes/` BLOCKED/موجود نیست.
- گزارش‌ها: `EXOBOX-STAGE-B-IDENTIFICATION-REPORT.md`، `EXOBOX-HANDOFF.md`، `EXOBOX-STATE.md`، `EXOBOX-NEXT.md`، `EXOBOX-LOG.md`.

## گام دقیق بعدی
تأیید کاربر روی ویندوز با build 28 طبق `EXOBOX-NEXT.md` (درخت/کنترل‌ها/ماندگاری تصمیم/Preview فقط‌خواندنی روی کپی داده، بدون تغییر آرشیو واقعی). پس از تأیید و دستور صریح کاربر، ادامه Stage بعد (Stage C/Storage/Artwork یا اولویت مالک طبق `EXOBOX-UX-UI-BACKLOG.md`) — در این مأموریت هیچ‌کدام شروع نشد. تست دستی P0-1/P0-2/O-1 و سناریوهای ویندوزی قبلی نیز همچنان باز است.

### STATE به‌روزرسانی ۲۰۲۶-۱۲-۲۵ — Stage C (فاز ۲: هویت مستقل و جلوگیری از ادغام اشتباه)
- شاخه `feature/storage-completion`؛ کامیت کد `4adb289` (پایه `c944225`)؛ `main` دست‌نخورده (`b95e0de`).
- `organizer/identity.rs`: کلیدهای مستقل Series (کاتالوگ یا عنوان+سال)، Season (نامشخص صریح)، Episode (فقط قسمت شماره‌دار بین نسخه‌ها؛ بدون شماره/extra کلید فایل)، File (Hash→مسیر→نام→id)؛ ۶ تست واحد.
- `media.rs`: `identity_matches` با `primary_file_name` و هویت سریال/فصل/قسمت؛ UPSERT/`merge_media` هویت ذخیره‌شده را در payload ناقص حفظ می‌کند؛ payload با `media_role` صریح اعمال می‌شود. Schema/SQL/Migration تغییر نکرد.
- TS: `mediaIdentityKeys`، `fileIdentityOfItem`، `seriesIdentityOf` با سال در fallback، کلید مشترک قسمت در `aggregateSeries`/`analyzeVersions`؛ تست `organizer-stage-c-identity-test.ts` ۶ پاس + مرحله CI.
- تست‌های محلی پاس: tsc=0، build:web=0، Stage C ۶، Stage B ID ۸، Stage B UI ۹، debug ۷، architecture ۱۰، path ۱۷، diff-check=0. تست‌های Rust جدید فقط CI ویندوز (کامپایلر محلی موجود نیست).
- NOT VERIFIED: CI `4adb289`، GUI/نصب/آرشیو واقعی ویندوز. Stage D/E شروع نشد.
