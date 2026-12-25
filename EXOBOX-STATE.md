# EXOBOX 1.2.0 — STATE (پایان Stage B)

- تاریخ: ۲۰۲۶-۱۲-۲۵
- شاخه: `feature/storage-completion`
- HEAD شروع این ادامه: `b2590e7` (Remote هم‌تراز)
- `main`: `b95e0de` — دست‌نخورده
- کامیت‌های کد: `ea1a0e7` (شناسایی Stage B)، `22b6499` (UI/کنترل‌ها/Preview)
- Remote `feature/storage-completion`: `22b6499` (+ کامیت مستندات `[skip ci]` روی آن)
- CI ویندوز: **run #28 روی `22b6499` موفق (completed/success)** — همه تست‌های TS/Stage B/Rust/TransferEngine/بیلد NSIS و انتشار.
- Release: EXOBOX Windows development 1.2.0 **build 28**، Commit `22b6499`؛ NSIS SHA-256 `8eeedede48824640b9e0506b619bc3bfe98e66c0deb4f1dd48f3339c0637c6b8`.
- تغییرات کلیدی: تکمیل B1–B6 در Rust/TS، سقف ۴ والد، عنوان پوشه برای `Series Name/Season 1/episode.mkv`، گروه قدیمی چندفرمتی با سال شمسی/شماره گمشده/بدون شماره جعلی، Root-aware grouping، `SeriesOrganizationPanel` با درخت و کنترل‌های پایدار، `ReadOnlyPreviewPanel` فقط‌خواندنی، ذخیره `manualGroups` در `organizer_state.json`.
- تست‌های محلی پاس: tsc، build:web، Stage B identification ۸، Stage B UI/model ۹، architecture ۱۰، path ۱۷، normalize ۱۱، series ۱۱، fsutil ۵، rustfmt parse، git diff --check.
- محدودیت: crate اصلی Tauri روی Linux VM compile نشد (وابستگی سیستمی/کریت آفلاین)؛ CI ویندوز مرجع است.
- NOT VERIFIED: GUI ویندوز، کلیک واقعی کنترل‌ها/درخت، اسکن آرشیو/هارد/کاتالوگ واقعی، نصب build 28.
- `.vibe-changes/` وجود ندارد/BLOCKED؛ مستندات ریشه (`EXOBOX-HANDOFF.md`، `EXOBOX-STATE.md`، `EXOBOX-NEXT.md`، `EXOBOX-LOG.md`) ساخته شدند.
- قواعد حفظ‌شده: TransferEngine، mover، Trash، DB/Migration، main و آرشیو واقعی تغییر نکردند؛ هیچ انتقال واقعی انجام نشد.

## به‌روزرسانی ۲۰۲۶-۱۲-۲۵ — رفع باگ‌های Organizer (نام سریال/فصل/شماره‌دار)
- گزارش کامل: `EXOBOX-ORGANIZER-DEBUG-HANDOFF.md`
- رفع: عنوان گروه از والد بالاتر (نه `Season 01`) در `batch_folder_title` (Rust) و `resolveTitleFolder` (TS)؛ سال میلادی والد به‌عنوان شاهد در `parsed_year`؛ رد پوشه‌های عمومی/فنی/فصل؛ کلید گروه Root-aware بدون تغییر.
- رفع: `analyze_legacy_folder` دیگر صرفاً با شماره فایل سریال قطعی اعلام نمی‌کند؛ بدون هویت پوشه معتبر (و با `large_file_hint` بزرگ) نیازمند بررسی است؛ TS هم‌راستا شد و الگوی `explicit` تشخیص داده می‌شود.
- تست‌ها: tsc=0، build:web=0، path=17، architecture=10، Stage B identification=8، Stage B organizer=9، regression جدید=7، Rust standalone series=12، rustfmt parse=0، diff-check=0.
- CI ویندوز کامیت جدید: بعد از push ثبت می‌شود (build 28 قبلی این اصلاحات را ندارد).
