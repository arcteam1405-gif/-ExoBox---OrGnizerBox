# هشدارهای محتوایی (Content Warnings)

## مدل داده (اسکیمای ۵)

جدول `content_warnings`:
- `id` (PK)، `title_id` (FK CASCADE به `titles`)، `category` (دسته مانند violence/blood/gore/
  nudity/sex/language/drugs/alcohol/smoking/fear/flashing/suicide/self_harm/discrimination/
  animal_harm)، `status` (`present`/`absent`/`unknown` — CHECK)، `severity`
  (`none`/`mild`/`moderate`/`severe`/`unknown` — CHECK)، `source_site`, `source_url`, `evidence`,
  `manual` (0/1)، `updated_at`.
- ایندکس: `idx_warnings_title (title_id, category)`.
- تولید فعلی (اسکیمای ۴) این جدول را ندارد؛ مهاجرت انجام نشده است.

## قواعد (`age_rating.py`, `store.py` — `VERIFIED`)

- `parse_warning_item` / `extract_content_warnings`: استخراج شواهد از صفحه/ویژگی‌ها؛ ورودی نامعتبر
  　→ `unknown`، نه حدس از ژانر.
- `normalize_category` / `normalize_severity`: یکسان‌سازی دسته/شدت.
- `Store.add_content_warning` / `add_warnings`: upsert شاهد هر منبع؛ `manual=1` اولویت دارد.
- `Store.effective_warnings`: انتخاب شاهد مؤثر هر دسته با اولویت شاهد دستی/معتبر؛
  - `unknown` شاهد `present`/`absent` موجود را پاک نمی‌کند؛
  - شواهد متعارض (`present` در برابر `absent`) حفظ و به‌صورت تعارض/نیازمند بازبینی گزارش می‌شوند؛
  - شدت `unknown` به معنی «نامشخص» است، نه «بی‌خطر».
- هیچ استنتاج خودکار از ژانر/خلاصه برای هشدار انجام نمی‌شود؛ هشدار فقط از شواهد صفحه/ورودی
  دستی می‌آید.
- `get_content_warnings` برای نمایش/بازبینی؛ جست‌وجوی مدیریتی می‌تواند بر اساس دسته/وضعیت فیلتر کند.

## تست‌ها

- `test_phase2_regressions.py`: هشدارهای مستقل در برابر رده سنی، حفظ شاهد در ورودی `unknown`،
  تعارض present/absent، اولویت دستی، عدم استنتاج از ژانر.
- تست‌های فاز ۳: فیلتر/جست‌وجوی هشدارها و مؤثر بودن شواهد پس از upsert مکرر.

## نمونه رفتار مؤثر

| شاهد منبع A | شاهد منبع B | نتیجه مؤثر |
|---|---|---|
| violence: present / moderate | violence: absent | تعارض؛ هر دو حفظ؛ نمایش نیازمند بازبینی/اولویت دستی |
| violence: present / mild | violence: unknown | present/mild معتبر می‌ماند |
| دستی: absent | خودکار: present/severe | دستی اولویت دارد |
| بدون شاهد | — | بدون ردیف مؤثر/`unknown`، نه `absent` |

## محدودیت‌ها

- منابع فعلی (f2m/zard/HexDL) ممکن است داده ساخت‌یافته هشدار نداشته باشند؛ در این حالت فقط
  ورودی دستی/منابع آینده تأمین‌کننده است. وسعت پوشش هشدارها در تولید فعلی `NOT VERIFIED`
  (جدول وجود ندارد و مهاجرت نشده است).
- دامنه/دسته‌ها در کد تعریف شده‌اند؛ افزودن دسته جدید نیازمند به‌روزرسانی `normalize_category` و
  مستندات است.
- بیلد و آزمون Rust انجام شد. نمایش و تعامل در WebView2 همچنان `NOT VERIFIED` است.
