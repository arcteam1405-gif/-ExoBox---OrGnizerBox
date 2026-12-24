# EXOBOX 1.2.0 — ممیزی فاز صفر (Phase 0 Audit)

تاریخ: ۲۰۲۶-۱۲-۲۴ · شاخه: `feature/storage-completion` · نسخه: `1.2.0` · `main` روی ریموت: `b95e0de` (`Create agent bug list` روی `9e490bf`؛ توسط این نشست تغییر یا merge نشد)

برچسب‌ها: **VERIFIED** = اجرا و مشاهده شد؛ **TESTED (خودکار)** = تست خودکار پاس شد؛ **IMPLEMENTED, NOT VERIFIED** = کد نوشته شد ولی رفتار واقعی ویندوز/UI تأیید نشد؛ **PARTIALLY IMPLEMENTED**؛ **NOT IMPLEMENTED**؛ **BLOCKED**.

## ۱. وضعیت اولیه GitHub و HEAD

- ریموت `feature/storage-completion` روی `0288e39` بود (کامیت‌های `749af04` اصلاح مسیرهای Organizer و `0288e39` گزارش آن از کامپیوتر دیگر). HEAD محلی روی `ec6f7e7` بود.
- Fast-forward امن (`git pull --ff-only`) به `0288e39`؛ بدون Reset/Merge/Force. `main` دست‌نخورده ماند.
- GitHub Actions: run #22 (`ec6f7e7`)، #23 (`749af04`) و #24 (`0288e39`) هر سه **completed / success — VERIFIED**.
- Release `windows-latest` (build 24، commit `0288e39`):
  - `EXOBOX-Setup-windows-x64.exe` — 9,919,244 بایت — SHA-256 `c487b8625113b62aecdf905034102c755f76f8fecc37d8a1f8f02f067a306517`
  - `EXOBOX-Setup-windows-x64.msi` — 11,386,880 بایت — SHA-256 `190be567449d6a5afebe7401e8e66725233223b5ffe54b4d96bf4d07940a222f`
- فایل‌های خوانده‌شده: `EXOBOX-ORGANIZER-PATH-INTEGRITY-REPORT.md`، `EXOBOX-TRASH-AND-ORGANIZER-REPORT.md`، `EXOBOX-PHASE1-DATA-MANAGER-REPORT.md`، `EXOBOX-PHASE2-LIBRARY-SCANNER-REPORT.md`، `MASTER_INDEX.md`، `CHANGELOG.md`، `STORAGE-1.2.0.md`، `docs/handover/NEXT_ACTIONS.md`.
- **`.vibe-changes/` و STATE/NEXT/LOG: BLOCKED** — این پوشه در مخزن خصوصی `arcteam1405-gif/exobox-vibe-changes` است و در این محیط دسترسی/توکن وجود ندارد (`git ls-remote` بدون احراز هویت شکست خورد). مانند گزارش‌های قبلی این پروژه، گزارش‌ها و Handoff در ریشه دنبال می‌شوند: `EXOBOX-MASTER-ROADMAP.md` (شامل STATE/NEXT/LOG جاری)، `EXOBOX-PHASE0-AUDIT.md`، `EXOBOX-PHASE2-TRANSFER-ENGINE-REPORT.md`، `EXOBOX-PHASE1-ADDENDUM.md`.

## ۲. ممیزی ۱۳ بخش برنامه (وضعیت واقعی کد)

| بخش | وضعیت | شواهد و شکاف‌ها |
|---|---|---|
| 1. Organizer | IMPLEMENTED / TESTED / CI VERIFIED؛ GUI NOT VERIFIED | اسکن فقط‌خواندنی، شناسایی دسته‌ای، جستجوی کاتالوگ، انتخاب دستی، نسخه‌ها، پیش‌نمایش/اجرا، اعتبارسنجی واقعی مسیرها (`files.rs`, 10 تست) و دروازه گروهی انتقال (`749af04`؛ CI run #24 موفق). شکاف: نگاشت دستی سریال‌های قدیمی ایرانی (فاز ۴) و پردازش پس‌زمینه پایدار (فاز ۱۰). |
| 2. Library | PARTIALLY IMPLEMENTED / NOT VERIFIED | `MediaGrid`، `LibraryToolbar` (فیلتر/مرتب‌سازی/جستجو)، `completeness.ts`، صفحه جزئیات وجود دارد. قاعده فاز ۸ («آثار بدون پوستر در نمای عادی نمایش داده نشوند ولی در موارد ناقص بمانند») به‌صورت مستقل پیاده/تأیید نشده؛ UI ویندوز دیده نشده. |
| 3. Catalog | IMPLEMENTED / TESTED؛ GUI NOT VERIFIED | کاتالوگ محلی فقط‌خواندنی (`catalog.rs`, `organizer.rs::catalog_search_at` با FTS فارسی/انگلیسی)، مدیریت داده مرکزی، `Film2MediaWorkspace` + `film2media.rs` + `catalog_scraper/`. دسترسی فقط‌خواندنی حفظ شده است. |
| 4. Library Scanner | TESTED (CI)؛ اتصال UI NOT IMPLEMENTED | `library_scanner.rs`: ۷ تست (اسکن اول، افزایشی، آفلاین/اتصال مجدد، لغو، بازیابی پس از Restart، چند Volume، ۱۰۰ فایل). توابع API فرانت‌اند اضافه شده ولی هیچ صفحه‌ای آن‌ها را صدا نمی‌زند (EXO-011b). |
| 5. Data Manager | TESTED (CI)؛ پنل UI NOT VERIFIED | `data_manager.rs`: ۱۶ تست (fail-closed، `volume_unverified`، remap با تغییر حرف، پشتیبان تأییدشده). پنل در Organizer پیاده شده؛ GUI دیده نشده. |
| 6. TransferEngine | TESTED (خودکار، ۲۹ سناریو)؛ بیلد ویندوز CI معلق تا push | موتور واحد SQLite-محور: `.part` + `sync_all` + اندازه/SHA-256، عدم بازنویسی، رزرو ظرفیت، Pause/Resume/Cancel/Skip، Retry، Recovery پس از قطع، Copy Only حفظ مبدأ، Move → Finalizer → Trash. **اصلاح این نشست:** Move روی همان Volume با هویت واقعی Volume → rename اتمیک بدون کپی/فضا/Trash (تست‌های ۲۴، ۲۵، ۲۷) و مسیر بین Volumeها همان کپی+تأیید+Trash (تست ۲۶). |
| 7. Capacity Manager | PARTIALLY IMPLEMENTED / TESTED بخشی | `drives.rs` (رزرو اتمیک، حاشیه امن، `reserved_by_volume`)، بررسی ظرفیت در `transfer_queue.rs`. **اصلاح این نشست:** Move همان‌Volume دیگر حجم کپی رزرو نمی‌کند (رزرو ۰ و عبور از بررسی فضای اضافه در enqueue/retry/recovery). Audit کامل همه مسیرهای ظرفیت انجام نشده (EXO-014). |
| 8. Trash | IMPLEMENTED / TESTED (CI)؛ GUI NOT VERIFIED | `trash.rs`: انتقال امن با SHA-256، درج رکورد فقط پس از موفقیت فیزیکی، بازیابی fail-closed با بررسی هویت درایو و عدم بازنویسی، حذف دائمی با `confirm=true` فردی و گروهی، بدون Purge خودکار، `state='purged'` برای تاریخچه؛ اسکیما ۴ افزایشی با بکاپ. صفحه `TrashWorkspace.tsx` build می‌شود؛ روی ویندوز دیده/کلیک نشده. |
| 9. Mover | IMPLEMENTED / TESTED (CI)؛ GUI NOT VERIFIED | `mover.rs`: Move قدیمی پس از ثبت DB مبدأ را به Trash می‌برد؛ Copy Only مبدأ را دست نمی‌زند. **اصلاح این نشست:** Move همان‌Volume در مسیر واقعی (defer) هم rename اتمیک می‌کند (تست جدید `mover::` در CI). |
| 10. Add New Episodes | IMPLEMENTED / TESTED (CI + سناریو ۱۷/۲۲/۲۳)؛ GUI NOT VERIFIED | `add_new_episodes_inner` → `enqueue_manifest_job` → همان موتور واحد → `finalize_add_episodes` → Trash handler محلی. |
| 11. Film2Media Workspace | IMPLEMENTED / NOT VERIFIED در این ممیزی | `Film2MediaWorkspace.tsx` (بزرگ) + `film2media.rs` + اسکرپر؛ مسیر انتخاب پوشه داده از اعتبارسنجی Data Manager عبور می‌کند. تست زنده/UI انجام نشد. |
| 12. UI Navigation | IMPLEMENTED؛ GUI NOT VERIFIED | `App.tsx` (workspaceMode)، `AppSidebar`، `navigation.ts`؛ ورودی Trash اضافه شده. صفحه‌ها build می‌شوند؛ ناوبری واقعی ویندوز دیده نشده. |
| 13. Banner / Poster / Trailer | PARTIALLY IMPLEMENTED / NOT VERIFIED | TMDB (`backdropUrl`, `poster`)، پرچم‌های `has_poster/has_banner/has_trailer` در کاتالوگ (اسکیما ۴ اسکرپر)، دانلود تریلر با `yt-dlp`، `enrichment.rs`، `PosterImage`/`CatalogPoster`. صف پس‌زمینه واحد با Retry و تشخیص تصویر خراب و «بنر افقی جدا از پوستر عمودی در همه کارت‌ها» نیازمند تکمیل/تأیید است (EXO-003). |

## ۳. نقشه وابستگی

```
Organizer UI ──> organizer.rs ──> data_manager (حل کاتالوگ fail-closed) ──> catalog.sqlite3 (فقط‌خواندنی)
     │
     ├─ اعتبارسنجی مسیر ──> files.rs::inspect_paths/reveal_path
     └─ اجرا ──> enqueue_transfer_job (transfer_queue.rs)
                    │  ظرفیت/رزرو: drives.rs + disk_identity.rs
                    ▼
             TransferEngine (SQLite صف) ── Copy یا rename اتمیک (همان Volume) ──> Finalizer (mover.rs)
                    │                                                            │
                    └─ Move بین Volumeها: پس از ثبت نهایی ───────────────────> Trash handler (trash.rs)
Add New Episodes ──> enqueue_manifest_job ──> همان TransferEngine ──> finalize_add_episodes ──> Trash
Manual Move (legacy) ──> mover.rs::transfer_entries ──> same_volume (disk_identity::probe_root)
                          ├─ همان Volume: rename اتمیک (بدون کپی/Trash)
                          └─ بین Volume: کپی+تأیید ──> DB transaction ──> Trash
Library Scanner ──> disk_identity.rs ──> جداول افزایشی library_scan_* در cinematec.db
Catalog assets ──> asset protocol scope در lib.rs::initialize
```

## ۴. فهرست مشکلات اولویت‌بندی‌شده

### P0 (امنیت داده و انتقال)
1. **ثبت‌شده/رفع‌شده (`749af04`):** نمایش/انتقال فایل‌های ناموجود، تشخیص آفلاین از مفقود، باز شدن Explorer با مسیر نقل‌قول‌شده و نمایش خطا. CI run #24 موفق؛ GUI ویندوز NOT VERIFIED.
2. **رفع‌شده این نشست:** نبود دکمه/جریان «تطبیق فایل‌های باقی‌مانده» (EXO-002) — پیاده‌سازی و تست ۱۷–۱۵ TS؛ GUI NOT VERIFIED.
3. **رفع‌شده این نشست:** تشخیص «همان Volume» فقط با حرف درایو و اجبار کپی کامل در Move واقعی (BUG-005/006) — هویت واقعی Volume + rename اتمیک + رزرو ۰؛ تست‌های موتور پاس؛ CI ویندوز معلق.
4. **باز:** تأیید دستی Trash/Move/Restore روی GUI ویندوز و نصاب نصب‌شده (BLOCKED در VM لینوکسی).
5. **باز:** بازبینی بصری UI (Trash، Organizer، دکمه جدید) روی ویندوز — NOT VERIFIED.

### P1 (کیفیت محصول)
6. مدیریت بنر/پوستر/تریلر یکپارچه با Retry و پس‌زمینه (EXO-003).
7. نگاشت دستی سریال‌های قدیمی ایرانی و سال شمسی بدون تبدیل حدسی (EXO-004b).
8. UX کتابخانه و قاعده آثار بدون پوستر (EXO-006).
9. ساده‌سازی ساختار «موارد ناقص» و Organizer (EXO-016).
10. پردازش پس‌زمینه پایدار Organizer با Resume (EXO-007).

### P2
11. تشخیص ترک‌های صوتی کامل (EXO-005)، دسته‌بندی محتوایی +۱۸ (EXO-008)، بهینه‌سازی با بنچمارک (EXO-017)، تست یکپارچگی جامع (EXO-018)، نصب ویندوز (EXO-019).

## ۵. نتیجه‌گیری فاز صفر

- ترتیب کار از قبل بخشی از P0 انجام شده است: فاز ۱ (بازیابی مسیرها) در `749af04`، فاز ۳ (Trash) در `d5d63d0`/`8fe2a1f`.
- شکاف اصلی P0 که در این نشست بسته شد: فاز ۲ (Move اتمیک همان Volume با هویت واقعی Volume + عدم رزرو فضای اضافه) و بخش «تطبیق فایل‌های باقی‌مانده» از فاز ۱.
- هیچ قابلیت موجودی حذف یا ساده‌سازی نشد. هیچ عملیاتی روی آرشیو/دیتابیس واقعی انجام نشد.
- **CI ویندوز run #25 روی `588756d`: completed / success — VERIFIED** (build 25 ساخته و منتشر شد: NSIS 9,922,272 بایت SHA-256 `8f0592e7…fc06f` و MSI 11,395,072 بایت SHA-256 `f95034dd…0e9b`). جزئیات در `EXOBOX-MASTER-ROADMAP.md` و `EXOBOX-PHASE2-TRANSFER-ENGINE-REPORT.md`.
- **Backlog مستقل `main`:** فایل `agent bug list` در کامیت `b95e0de` (روی `9e490bf`) شامل ۳۲ مورد UX/UI و محصول است؛ همه در `EXOBOX-UX-UI-BACKLOG.md` ممیزی و به تسک‌های EXO نگاشت شدند. `.vibe-changes/` همچنان BLOCKED است.
- گام بعدی در `EXOBOX-MASTER-ROADMAP.md` فهرست شده است.
