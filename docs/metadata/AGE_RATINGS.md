# رده‌بندی سنی (Age Ratings)

## مدل داده (اسکیمای ۵)

- خلاصه روی `titles`: `age_rating_raw`, `age_rating_norm`, `age_rating_system`, `age_rating_country`,
  `age_rating_min_age`, `age_rating_source`, `age_rating_status`, `age_rating_conflict`,
  `age_rating_manual`, `age_badge_site`, `mpaa_rating`.
- شواهد هر منبع: جدول `title_age_ratings` با `raw_value`, `normalized`, `system`, `country`,
  `min_age`, `status`, `source_site`, `source_url`, `evidence`, `manual`, `updated_at`
  (FK CASCADE به `titles`).
- **تولید فعلی اسکیمای ۴ است** و جدول `title_age_ratings`/ستون `age_rating_status` را ندارد؛
  این قابلیت در کد و تست‌ها هست اما روی تولید مهاجرت نشده است.

## توابع و قواعد (`age_rating.py`, `store.py` — `VERIFIED`)

- `parse_age_rating`: تبدیل متن رده (G/PG/PG-13/R/NC-17، TV-*، U/12/12A/15/16+/18+، برچسب‌های
  فارسی مثل «همه سنین»/«+۱۶») به نرمال/`min_age`/`system`/`country`.
- `resolve_age_rating`: انتخاب رده مؤثر با اولویت ردیف دستی (`manual=1`)، سپس شواهد معتبر؛
  تعارض بین منابع در `age_rating_conflict` و در خروجی مؤثر گزارش می‌شود.
- وضعیت‌ها: `rated`/`unrated`/`missing`/`unknown` (طبق `age_rating_status` و توابع مؤثر)؛
  `Not Rated`/`Unrated` → `unrated`؛ خالی → `missing`/`unknown`؛ ورودی دستی همیشه اولویت دارد.
- `Store.add_age_rating`: upsert شاهد منبع؛ داده `unknown` شاهد معتبر را پاک نمی‌کند؛
  `_refresh_age_rating` خلاصه `titles` را بازمحاسبه می‌کند.
- `Store.set_manual_age_rating`: ثبت رده دستی که با داده خودکار بازنویسی نمی‌شود.
- API خواندن: `get_age_ratings`، `effective_age_rating`/خلاصه `titles`، فیلتر `search_titles`
  و `missing_field`.

## تست‌ها

- `test_phase2_regressions.py`: نگاشت رده‌های مختلف، `unrated`/`missing`/`unknown`، اولویت دستی،
  تعارض، عدم پاک‌سازی شاهد معتبر.
- `test_phase3_*`: فیلتر جست‌وجو بر اساس رده/خلاصه و مهاجرت اسکیما.
- آزمون‌های تشخیص کودک و ردهٔ محدودکننده در [اجرای Rust](../qa/rust_after.log) پاس شدند.

## رفتار در داده تاریخی

- ممیزی فاز ۱ روی تولید داده قدیمی (بدون جدول شاهد) را از ستون‌های `titles`/سایت بررسی کرد.
- ۷۷۰ مورد نیازمند بازبینی مستند (شامل بخش رده) و ۷٬۰۴۸ اصلاح پیشنهادی در گزارش dry-run ثبت شد؛
  هیچ تغییری روی تولید اعمال نشد.
- پس از مهاجرت به اسکیمای ۵، داده موجود `titles` حفظ می‌شود و شواهد جدید در جدول شاهد اضافه می‌شوند؛
  `repair_ratings.py` برای بازبینی/اصلاح کنترل‌شده است.

## محدودیت‌ها

- قوانین سنی کشورها ناهمگون‌اند؛ `system`/`country` برای تفسیر صحیح لازم است.
- `age_badge_site`/`mpaa_rating` فیلدهای قدیمی سازگاری‌اند و ممکن است با خلاصه جدید هم‌خوان نباشند.
- بیلد و آزمون Rust انجام شد. نمایش و تعامل در WebView2 همچنان `NOT VERIFIED` است.


در دسکتاپ 1.1.7، `resolve_kids` ردهٔ صریح را بر پرچم پیشین مقدم می‌داند.
`looks_kids` تطابق کامل با فهرست مجاز را می‌سنجد. مقدار صریح unknown یا TV-MA و عبارت PG - 13 تأیید کودک نمی‌گیرند.
در نبود رده، پرچم قبلی برای سازگاری حفظ می‌شود. در انتخاب خودکار، اثری که کودک تشخیص داده نشود
به درایو اختصاصی کودک پیشنهاد نمی‌شود. دامنهٔ این تضمین شامل انتخاب دستی نیست.
