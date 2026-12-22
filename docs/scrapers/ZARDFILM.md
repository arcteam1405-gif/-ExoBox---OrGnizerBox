# منبع ZardFilm (zard)

## هویت و پیکربندی (`VERIFIED` در `sites.yaml`)

| مورد | مقدار |
|---|---|
| کلید سایت | `zard` |
| Base URL | `https://zardfilm.in` |
| ورود | لازم نیست (`requires_login: false`) |
| محدودیت شبکه | `requires_iran_ip: true` |
| کشف | sitemap/صفحه‌بندی؛ `zard.sitemap_url` طبق config |
| کیفیت gateway | `gateway_quality`: `4=720`, `3=480`, `5=1080` |
| داده تولید | ۱۰٬۱۱۵ ردیف `sources` روی ۹٬۹۲۸ عنوان |

## ساختار صفحه و پارسر (`parsers/zard.py`)

توابع (`VERIFIED` از AST): `parse_listing`, `parse_next_page`, `parse_detail`, `_collect_links`,
`_group_versions`, `_player_payload`, `_split_person`, `_crew`, `_dedupe_people`,
`_value_after`, `_money`, `_external_id`.

- ساختار سلکتورها در `SELECTORS.md` (۲۰۲۶-۱۲-۱۴): کلاس‌های `.zh`/`.zn` و برچسب‌های متنی.
- اصلاح فاز ۱: پارسر به ساختار واقعی `.zn-*` و خطوط برچسب‌دار (مثل «کارگردان»، «بازیگران»،
  «خلاصه داستان») مقاوم شد؛ تست‌های `test_zard_parse.py::test_detail_basics` و
  `test_cast_dedupe` (در خط پایه قبلی شکست خورده بودند) اصلاح شدند.
- فصل/قسمت و نسخه‌ها: `_collect_links` و `_group_versions` لینک‌ها را بر اساس کیفیت/gateway و
  فصل/قسمت گروه می‌کنند؛ فقط کیفیت‌های ۴۸۰/۷۲۰ ذخیره می‌شوند و ۱۰۸۰ فقط `has_1080`.
- افراد: `_split_person`, `_crew`, `_dedupe_people` از برچسب‌های صفحه؛ افراد تکراری ادغام می‌شوند.
- متادیتا: خلاصه، سال، ژانر، کشور، زبان، IMDb (در صورت وجود)، کارگردان/بازیگران، پوستر/بنر/تریلر.
- واژه‌های منو/فوتر نباید به ژانر/کشور تبدیل شوند؛ `metadata.derive_fields` و
  `extract_genres_from_text` فقط از ابتدای برچسب/شواهد مشخص استفاده می‌کنند.

## دسترسی و خطاها

- Zard از IP غیرایرانی **HTTP 451** برمی‌گرداند؛ `HttpClient`/`pipeline` این وضعیت را به
  `GeoBlocked` تبدیل و فقط worker همین منبع را متوقف می‌کند. تست:
  `test_451_pauses_only_affected_source_and_other_source_continues`.
- تست زنده روی IP ایران انجام نشد (`NOT VERIFIED`؛ محدودیت جغرافیایی محیط).
- `parse_health`/`qa.check_parse_health` سلامت پارس را پایش می‌کند تا خرابی ساختار صفحه به
  «صفر داده» تبدیل نشود.
- تست‌های موجود: `test_zard_parse.py`؛ fixtureها در `catalog_scraper/tests/fixtures/` (شامل
  نمونه‌های HTML Zard؛ یک fixture نسخه ۶۶/۹۹ با ۱۰۸۰ نیز در گزارش فاز ۱ ذکر شده است).

## یافته تاریخی Dexter

در گزارش فاز ۱/لپ‌تاپ یک اختلاف («Dexter 68 در برابر 99») ثبت شده بود که با fixture فعلی
بازتولید نشد (`REPORTED`/`NOT REPRODUCED`)؛ علت دقیق `UNKNOWN` و نیازمند داده زنده است.
جزئیات در [EXOBOX_PHASE_01_REPORT.md](../qa/EXOBOX_PHASE_01_REPORT.md).

## محدودیت‌ها

- بدون IP ایران تست زنده ممکن نیست؛ تغییرات سایت می‌تواند سلکتورها را بشکند.
- ۱۰۸۰ در لینک ذخیره نمی‌شود (سیاست محصول) و فقط پرچم می‌ماند.
- برخی صفحات Zard فاقد IMDb/داستان کامل هستند؛ `completeness`/گزارش پوشش این نقص‌ها را نشان می‌دهد.
