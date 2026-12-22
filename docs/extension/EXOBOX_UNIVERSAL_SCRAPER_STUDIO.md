# EXOBOX Universal Scraper Studio — سند فنی

افزونهٔ یکپارچهٔ کروم (Manifest V3) برای انتخاب بصری عناصر، ساخت و نگهداری تنظیمات اسکرپر EXOBOX، اعتبارسنجی استخراج، ترمیم سلکتور و انتشار نسخه‌دار تنظیمات به موتور Python/Rust موجود. این افزونه جایگزین موتور اسکرپر نیست؛ رابط پیکربندی، بازرسی و ترمیم آن است.

- تاریخ آخرین بازبینی: 2026-12-21
- نسخهٔ افزونه: `1.0.0`
- ریشهٔ پروژه: `G:\ExoBox\exobox apps 2\orgnizerbox`
- پوشهٔ افزونه: `extension/`
- کانال یکپارچگی: پل محلی موجود `extension_bridge.rs` روی `127.0.0.1`

---

## ۱. خلاصهٔ بررسی اولیه (Phase 1)

| بخش | یافتهٔ واقعی از کد |
|---|---|
| `extension/selector-picker-main` | افزونهٔ MV3 ساده با `src/selector.js` (تولید CSS/XPath/اطلاعات عنصر، بدون وابستگی زمان اجرا)، `content/content.js` (انتخابگر با overlay و Shadow DOM) و تست‌های jsdom. مجوز MIT. |
| `extension/VectorTrace-main` | افزونهٔ WXT + React با انتخابگر، تشخیص خرابی سلکتور و ترمیم معنایی با embedding `all-MiniLM-L6-v2` روی ONNX/WASM در offscreen document. برای این پروژه سنگین است؛ فقط ایدهٔ امتیازدهی چندسیگنالی بررسی شد و کدی کپی نشد (AGPL-3.0). |
| افزونهٔ قبلی `extension/` | «Cinematec Site Extractor» با `background.js`، `content.js`، `popup.js` که با پل محلی (`/health`، `/scripts`، `/ingest`، `/queue`) کار می‌کرد. قابلیت‌های آن حفظ شد و در افزونهٔ واحد ادغام شد. |
| `catalog_scraper` | نقطهٔ ورود: `python -m catalog_scraper <phase> --plugins-dir <dir>`. ماژول `plugins.py` فایل‌های `.py`، `.yaml`، `.yml` و `.json` را از پوشه‌های افزونه بارگذاری می‌کند؛ فقط فایل‌های سطح اول پوشه اسکن می‌شوند (زیرپوشه‌ها نادیده گرفته می‌شوند). هر plugin به‌صورت `SiteConfig` + parser در `PARSERS` ثبت می‌شود. |
| پل Rust | `src-tauri/src/commands/extension_bridge.rs` سرور HTTP ساده روی `127.0.0.1` (پیش‌فرض پورت `47823`) با توکن `X-Cinematec-Token`، محدودیت بدنهٔ ۲MB و مسیرهای موجود `/health`, `/scripts`, `/ingest`, `/queue`, `/captures`. |
| پوشهٔ افزونه‌های اسکرپر | `state.app_dir/scrapers` که برنامه با `--plugins-dir` به `catalog_scraper` می‌دهد (`scraper_plugins_dir`). |
| ابزارها | Python 3.13 با `bs4`, `PyYAML`, `lxml`؛ Node 26؛ Rust با toolchain `stable-x86_64-pc-windows-gnu` و MinGW در `D:/tools/mingw64/bin`؛ FFmpeg/FFprobe برای مسیر تریلر (خارج از دامنهٔ افزونه). |

---

## ۲. معماری نهایی

```
┌──────────────────────────── Chrome Extension (extension/) ───────────────────────────┐
│ manifest.json (MV3: storage, activeTab, scripting; host: 127.0.0.1/localhost)        │
│                                                                                       │
│ popup.html + popup.js                                                                 │
│   ├─ برگهٔ «استودیو»: اطلاعات سایت، فیلدها، اعتبارسنجی، Staging، تأیید/انتشار          │
│   ├─ برگهٔ «پل و نسخه‌ها»: endpoint/token، لیست تنظیمات فعال، تاریخچه، بازگردانی        │
│   ├─ برگهٔ «مانیتور تغییرات»: بررسی دستی صفحه با تنظیمات تأییدشده + پیشنهاد ترمیم       │
│   └─ استخراج سریع قبلی (/ingest, /queue, /scripts)                                    │
│                                                                                       │
│ background.js (service worker، رویدادمحور)                                            │
│   ├─ ذخیرهٔ draft/validation/proposal در chrome.storage.local                         │
│   ├─ تزریق on-demand: lib/selector.js → lib/studio-schema.js → lib/recovery.js        │
│   │                    → content/studio.js                                             │
│   └─ apiFetch با هدر X-Cinematec-Token به پل                                          │
│                                                                                       │
│ content/studio.js (فقط پس از تزریق توسط کاربر)                                        │
│   ├─ انتخابگر بصری: overlay، پنل Shadow DOM، CSS/XPath، والد/فرزند، تکرار، معنی فیلد  │
│   ├─ EXO_RUN: validate | recover | monitor | extract-basic                             │
│   └─ بدون MutationObserver، بدون polling، بدون حلقهٔ پس‌زمینه                            │
└───────────────────────────────────────────────────────────────────────────────────────┘
              │ HTTP: 127.0.0.1 + X-Cinematec-Token
              ▼
┌──────────────────── Rust bridge (src-tauri/src/commands/extension_bridge.rs) ─────────┐
│ /studio/configs                 GET    لیست فعال‌ها + Staging                          │
│ /studio/configs/stage           POST   اعتبارسنجی ساختاری + ذخیرهٔ اتمی در Staging     │
│ /studio/configs/approve         POST   بایگانی نسخهٔ فعال + انتشار اتمی + نسخه‌گذاری    │
│ /studio/configs/rollback        POST   بازگردانی نسخهٔ آرشیو به فایل فعال               │
│ /studio/configs/history?key=    GET    لیست نسخه‌ها و نسخهٔ فعال                        │
│ /studio/proposals               GET/POST  پیشنهادهای ترمیم، جدا از تنظیمات فعال         │
│                                                                                       │
│ <app_dir>/scrapers/<key>.json                ← فقط این فایل توسط پایتون بارگذاری می‌شود │
│ <app_dir>/scrapers/_studio/staging/...       ← Staging، هرگز بارگذاری نمی‌شود           │
│ <app_dir>/scrapers/_studio/versions/<key>/vNNNN.json                                  │
│ <app_dir>/scrapers/_studio/proposals/...                                              │
└───────────────────────────────────────────────────────────────────────────────────────┘
              │ --plugins-dir <app_dir>/scrapers
              ▼
┌──────────────────── Existing Python engine (catalog_scraper) ─────────────────────────┐
│ plugins.py: _read_spec → _build_declarative_parser → SiteConfig + PARSERS[key]        │
│ parse_detail: CSS → XPath fallback (lxml) → metadata; custom fields → meta_json       │
│ parse_next_page: listing.next_page/pagination selector → متن قبلی                      │
└───────────────────────────────────────────────────────────────────────────────────────┘
```

---

## ۳. فایل‌ها و مسئولیت‌ها

### ایجادشده

| مسیر | مسئولیت |
|---|---|
| `extension/lib/selector.js` | موتور تولید سلکتور CSS/XPath/اطلاعات عنصر؛ کپی مستقیم `selector-picker/src/selector.js` (MIT) بدون تغییر منطق. |
| `extension/lib/studio-schema.js` | مدل draft، نگاشت فیلدهای معنایی به کلیدهای declarative، `buildConfig`, `addFieldToDraft`, `removeFieldFromDraft`, `validateConfigShape`, `matchesUrlPattern`, `siteKeyFromUrl`. در Node و مرورگر (UMD) کار می‌کند. |
| `extension/lib/recovery.js` | اعتبارسنجی استخراج (`validateConfig`, `validateAgainstFixtures`)، تشخیص خرابی، تولید نامزد ترمیم با امتیازدهی ساختاری، `applyRepair`, `repeatedInfo`. بدون مدل/شبکه. |
| `extension/content/studio.js` | انتخابگر بصری و پنل درون‌صفحه؛ اجرای اعتبارسنجی/ترمیم/استخراج روی DOM صفحه؛ پاسخ به پیام‌های `EXO_*`. |
| `extension/package.json` | فقط برای تست Node (`type: commonjs` و نام بسته)؛ Chrome آن را نادیده می‌گیرد. |
| `extension/tests/package.json` | وابستگی توسعه‌ای `jsdom` برای تست‌ها؛ بخشی از زمان اجرای افزونه نیست. |
| `extension/tests/studio.test.js` | ۱۱ تست واحد/یکپارچهٔ منطق افزونه روی jsdom و fixtureها. |
| `extension/tests/background.test.js` | ۳ تست service worker واقعی در VM با chrome جعلی و سرور HTTP محلی که پروتکل پل را تقلید می‌کند. |
| `extension/tests/fixtures/*.html` | `movie-v1.html` (سالم با decoyها)، `movie-v2.html` (عنوان خراب)، `ambiguous.html` (نامزدهای مساوی)، `movie-no-title.html` (بدون نامزد معتبر)، `minimal.html` (فقط فیلدهای الزامی). |
| `extension/tests/third_party/selector-picker-LICENSE.txt` | متن مجوز MIT منبع کپی‌شده. |
| `catalog_scraper/tests/test_extension_studio_config.py` | ۳ تست یکپارچگی: بارگذاری پیکربندی تأییدشده توسط اسکرپر پایتون، XPath fallback، دو شناسهٔ صریح، فیلد سفارشی، نادیده‌گرفتن Staging/Proposal، پیکربندی بدون شناسه (عدم استنتاج IMDb). |
| `docs/extension/EXOBOX_UNIVERSAL_SCRAPER_STUDIO.md` | همین سند فنی. |
| `docs/qa/UNIVERSAL_SCRAPER_STUDIO_REVIEW.md` | گزارش بازبینی کلی، یافته‌ها و آزمون‌ها. |

### تغییرکرده

| مسیر | تغییر |
|---|---|
| `extension/manifest.json` | افزونهٔ واحد `EXOBOX Universal Scraper Studio`؛ حذف `<all_urls>` و content script دائمی و مجوز downloads؛ افزودن فرمان `Alt+Shift+E`؛ host_permissions فقط `http://127.0.0.1/*` و `http://localhost/*`. |
| `extension/background.js` | بازنویسی برای استودیو + حفظ مسیرهای قبلی؛ افزودن `STUDIO_*`؛ تزریق on-demand؛ draft محدود به سایت فعلی؛ فراخوانی پل با توکن. |
| `extension/content/studio.js` | جایگزین `extension/content.js` قبلی (استخراج پایه به‌عنوان `extract-basic` حفظ شد). |
| `extension/popup.html`, `extension/popup.js` | جایگزین رابط قبلی با سه برگهٔ استودیو/پل/مانیتور + استخراج سریع؛ کلید سایت فقط‌خواندنی. |
| `extension/README.md` | راهنمای کوتاه نصب و استفاده. |
| `src-tauri/src/commands/extension_bridge.rs` | افزودن توابع و مسیرهای `/studio/*`، نوشتن اتمی، نسخه‌گذاری/بازگردانی، بررسی Origin، رد کلیدهای رزرو `f2m`/`zard`، بایگانی فایل دستی موجود با نسخهٔ ۰، ۳ تست واحد جدید. |
| `catalog_scraper/plugins.py` | `_xpath_nodes`/`_xpath_value` برای fallback با lxml؛ `_extract` پشتیبانی از `xpath`/`xpaths`؛ `parse_next_page` پشتیبانی از `listing.next_page`/`listing.pagination`؛ استخراج صریح `imdb_id`/`tmdb_id`؛ استخراج فیلدهای سفارشی به `meta_json.extra_fields`. |
| `docs/README.md`, `MASTER_INDEX.md`, `docs/qa/TEST_RESULTS.md` | پیوندها، شمارش فایل‌ها و ثبت نتایج آزمون افزونه. |

### بدون تغییر
- `extension/selector-picker-main/**` و `extension/VectorTrace-main/**` (منابع بررسی‌شده؛ فقط مرجع).
- `catalog_scraper/parsers/f2m.py`, `catalog_scraper/parsers/zard.py`, `scripts/plugins/hexdl_documentary.py`, اسکیمای دیتابیس، UI اصلی EXOBOX، دیتابیس و رسانه‌های تولید.

---

## ۴. قالب پیکربندی

### ۴.۱ ساختار کلی (سازگار با `catalog_scraper/plugins.py`)

```json
{
  "key": "site_example",
  "label": "Example Site",
  "base_url": "https://example.com",
  "aliases": [],
  "requires_login": false,
  "requires_iran_ip": false,
  "listing_pages": ["/movies/"],
  "item_path_regex": "^/movie/[^/]+/?$",
  "detail": {
    "title_fa": { "selectors": ["h1.title"], "xpath": ["//h1[@class='title']"] },
    "year": { "selectors": [".year"], "regex": "((?:18|19|20)\\d{2})" },
    "poster": { "selectors": ["img.poster"], "attr": "src" },
    "trailers": { "selectors": ["a.trailer", "iframe"], "attr": "src", "multiple": true },
    "custom_note": { "selectors": [".info-extra"] }
  },
  "listing": { "next_page": "a.next" },
  "downloads": { "links": ".dl a[href]", "link_attr": "href" },
  "studio": {
    "schemaVersion": 1,
    "urlPattern": "example.com/movie/",
    "configVersion": 2,
    "approvedAt": 1700000000000,
    "requiredFields": ["title_fa", "year"],
    "fieldMeta": {
      "title_fa": {
        "semantic": "title", "tag": "h1",
        "attrs": { "class": "title", "itemprop": "name" },
        "classes": ["title"],
        "ancestorContext": ["article.movie-page", "main", "body"],
        "depth": 5, "isLeaf": true, "textLength": 15,
        "sampleText": "Example Movie", "attrName": "text",
        "selector": "h1.title", "xpath": "//h1"
      }
    },
    "repairHistory": [
      { "field": "title_fa", "oldSelector": ".title", "newSelector": "h1.heading",
        "score": 0.82, "confidence": "HIGH", "at": 1700000000000, "approved": true }
    ]
  }
}
```

- `studio`، `xpath` و کلیدهای سفارشی افزودنی‌اند؛ `catalog_scraper` فقط کلیدهای شناخته‌شده را می‌خواند و بقیه را بی‌خطر نادیده می‌گیرد.
- `studio.configVersion` و `studio.approvedAt` توسط پل هنگام تأیید نوشته می‌شوند.
- `studio.requiredFields` به‌صورت پیش‌فرض `["title_fa", "year"]` است؛ اگر پیکربندی فقط `title_en` داشته باشد اعتبارسنجی به‌جای `title_fa` همان `title_en` را الزامی می‌کند.

### ۴.۲ نگاشت فیلدهای معنایی انتخابگر به کلیدهای EXOBOX

| معنی در انتخابگر | کلید `detail` / مقصد | نوع استخراج | پیش‌فرض attr | چندمقداری | regex پیش‌فرض |
|---|---|---|---|---|---|
| `title` | `detail.title_fa` | متن | `text` | خیر | — |
| `original_title` | `detail.title_en` | متن | `text` | خیر | — |
| `release_year` | `detail.year` | سال ۴رقمی | `text` | خیر | `((?:18|19|20)\\d{2})` |
| `poster` | `detail.poster` | URL تصویر | `src` | خیر | — |
| `backdrop` | `detail.banner` | URL تصویر | `content` | خیر | — |
| `synopsis` | `detail.synopsis` | متن بلند | `text` | خیر | — |
| `rating` | `detail.imdb_rating` | عدد ۰..۱۰ | `text` | خیر | `(\\d+(?:\\.\\d+)?)` |
| `imdb_id` | `detail.imdb_id` | `tt` + ۷ تا ۱۰ رقم | `text` | خیر | `(tt\\d{7,10})` |
| `tmdb_id` | `detail.tmdb_id` | عدد | `text` | خیر | `(\\d+)` |
| `genres` | `detail.genres` | فهرست متن | `text` | بله | — |
| `countries` | `detail.countries` | فهرست متن | `text` | بله | — |
| `languages` | `detail.languages` | فهرست متن | `text` | بله | — |
| `runtime` | `detail.runtime_min` | دقیقه | `text` | خیر | `(\\d+)` |
| `director` | `detail.directors` | فهرست افراد | `text` | بله | — |
| `cast` | `detail.cast` | فهرست افراد | `text` | بله | — |
| `trailer` | `detail.trailers` | لینک ویدیو/embed | `src` (قابل تغییر) | بله | — |
| `download_links` | `downloads.links` + `downloads.link_attr` | لینک | `href` | — | — |
| `pagination` | `listing.pagination` | سلکتور صفحه‌بندی | — | — | — |
| `next_page` | `listing.next_page` | سلکتور صفحه بعد | — | — | — |
| فیلد سفارشی (`custom_name`) | `detail.<custom_name>` | متن/فهرست | `text` | قابل انتخاب | — |

### ۴.۳ اجزای هر قاعده (rule)

| کلید | نوع | توضیح |
|---|---|---|
| `selectors` | آرایهٔ رشته | سلکتورهای CSS به ترتیب اولویت. |
| `xpath` | آرایهٔ رشته | fallback وقتی هیچ CSS مقداری نداد؛ در Python با lxml و در مرورگر با `document.evaluate`. |
| `attr` | رشته | `text`، `html` یا نام attribute (`href`، `src`، `content`، ...). URLهای نسبی نسبت به آدرس صفحه مطلق می‌شوند. |
| `regex` | رشته | اختیاری؛ اولین گروه یا کل تطبیق استخراج می‌شود. |
| `multiple` | بولی | همهٔ مقادیر یکتا برگردانده می‌شوند. |

### ۴.۴ قواعد اعتبارسنجی ساختاری (`validateConfigShape` + Rust)

- `key`: `^[a-z][a-z0-9_]{1,30}$`؛ کلیدهای `f2m` و `zard` رزرو هستند و رد می‌شوند.
- `base_url` با `http://` یا `https://`.
- حداقل یک قاعده برای عنوان (`title_fa` یا `title_en`) و یک قاعدهٔ `year` با سلکتور/اکس‌پت غیرخالی.
- هر قاعدهٔ `detail` حداقل یک سلکتور یا XPath غیرخالی داشته باشد؛ رشتهٔ خالی، سلکتور بیش از ۱۰۰۰ کاراکتر و `<script` رد می‌شود.
- حجم JSON حداکثر ۲۰۰ کیلوبایت؛ بدنهٔ درخواست پل حداکثر ۲ مگابایت.
- Staging فقط با `validation.passed = true`، `samples >= 1`، `missingRequired` خالی و `errors` خالی پذیرفته می‌شود.

### ۴.۵ نگهداری نسخه‌ها روی دیسک

```
<app_dir>/scrapers/
  site_example.json                     ← فعال (فقط این فایل بارگذاری می‌شود)
  _studio/
    staging/site_example.json           ← {config, validation, stagedAt}
    versions/site_example/
      v0000.json                        ← اختیاری: فایل دستیِ قبلی با همین کلید
      v0001.json
      v0002.json
    proposals/site_example-<millis>.json
```

- **Staging**: نوشتن اتمی در فایل موقت `_tmp-...part` و rename؛ فایل فعال دست نمی‌خورد.
- **Approve**: اگر فایل فعال وجود داشته باشد ابتدا در `v<version>.json` آرشیو می‌شود (حتی فایل دستی با نسخهٔ ۰ به‌عنوان `v0000.json`). نسخهٔ بعدی `max(versions, active)+1` است. فایل نسخه و فایل فعال اتمی نوشته می‌شوند و Staging حذف می‌شود.
- **Rollback**: بدون `version` آخرین نسخهٔ آرشیو که با نسخهٔ فعال فرق دارد انتخاب می‌شود؛ با `version` همان نسخه. فایل فعال فعلی در صورت نبود در آرشیو بایگانی می‌شود. `rolledBackFrom` و `rolledBackAt` ثبت می‌شوند.
- **Proposals**: پس از «پیشنهاد ترمیم سلکتور» یا «مانیتور تغییرات»، افزونه یک نسخهٔ محلی در `chrome.storage.local` و یک کپی با `POST /studio/proposals` در `proposals/` ذخیره می‌کند (اگر پل در دسترس نباشد، نسخهٔ محلی می‌ماند). هیچ مسیر کدی این پیشنهادها را به فایل فعال منتقل نمی‌کند مگر با انتخاب انسانی و اعتبارسنجی مجدد.

---

## ۵. API پل (HTTP روی 127.0.0.1)

### ۵.۱ قواعد مشترک
- همهٔ پاسخ‌ها JSON با `Cache-Control: no-store` هستند.
- `OPTIONS` بدون احراز هویت پاسخ ۲۰۴ می‌دهد (preflight).
- `/health` بدون توکن است؛ سایر مسیرها هدر `X-Cinematec-Token` را با توکن تنظیمات برنامه مقایسه می‌کنند (یا پارامتر `token=` در query، رفتار قبلی).
- مسیرهای `/studio/*`: اگر هدر `Origin` وجود داشته باشد باید با `chrome-extension://` شروع شود، وگرنه `403 ORIGIN_FORBIDDEN`.
- خواندن بدنه بیش از ۲MB یا هدر بیش از 128KB رد می‌شود (`400`).

### ۵.۲ مسیرهای استودیو

| متد و مسیر | بدنهٔ درخواست | پاسخ موفق | خطاهای شاخص |
|---|---|---|---|
| `GET /studio/configs` | — | `{ok, configs:[{key,label,version,updatedAt,file,versions,config}], staged:[{key,label,version,stagedAt}]}` | `401 TOKEN_INVALID` |
| `POST /studio/configs/stage` | `{config, validation}` | `{ok:true, key, staged:true, stagedAt}` | `400 STUDIO_INVALID` (کلید/ساختار/اعتبارسنجی)، `409` استفاده نمی‌شود |
| `POST /studio/configs/approve` | `{key, note?}` | `{ok:true, key, version}` | `409 STUDIO_NO_STAGE`، `400 STUDIO_INVALID` |
| `POST /studio/configs/rollback` | `{key, version?}` | `{ok:true, key, version, from, rolledBackAt}` | `404 STUDIO_NOT_FOUND`، `409 STUDIO_NO_HISTORY` |
| `GET /studio/configs/history?key=<key>` | — | `{ok:true, key, activeVersion, versions:[{version,approvedAt,rolledBackAt,label,size}]}` | `400 STUDIO_INVALID` |
| `POST /studio/proposals` | `{key, siteKey?, proposal}` | `{ok:true, key, file}` | `400 STUDIO_INVALID` |
| `GET /studio/proposals?key=<key>` | — | `{ok:true, proposals:[{file, proposal}]}` (حداکثر ۲۰ مورد آخر) | `400 STUDIO_INVALID` |

### ۵.۳ مسیرهای قبلی (حفظ‌شده)

| متد و مسیر | کاربرد |
|---|---|
| `GET /health` | بررسی زنده بودن پل (`{ok:true, app, version}`) |
| `GET /scripts`, `POST /scripts` | اسکریپت‌های استخراج قبلی در SQLite برنامه |
| `POST /ingest` | دریافت دادهٔ صفحه و اعمال روی رکورد موجود |
| `GET /queue`, `GET /captures` | صف تکمیل و داده‌های دریافتی |

---

## ۶. پروتکل پیام افزونه

### ۶.۱ پیام‌های popup ↔ background

| پیام | داده | پاسخ |
|---|---|---|
| `GET_SETTINGS` / `SAVE_SETTINGS` | `{endpoint, token}` | `{ok, settings}` |
| `TEST_CONNECTION` | — | `{ok, data}` از `/health` |
| `GET_STATE` | — | `{ok, state}` شامل `drafts, activeKey, lastValidation, lastProposals, repairHistory` |
| `STUDIO_SET_SITE` | `{url, patch:{siteName, baseUrl, urlPattern, itemPathRegex, listingPages?}}` | draft ذخیره‌شده؛ کلید سایت همیشه از host صفحه گرفته می‌شود و از patch پذیرفته نمی‌شود. |
| `STUDIO_ADD_FIELD` | `{siteUrl, picked:{sem, selector, xpath, attr, meta}}` | افزودن/به‌روزرسانی فیلد در پیش‌نویس همان سایت + پاک‌کردن اعتبارسنجی قبلی |
| `STUDIO_REMOVE_FIELD` | `{siteKey, field}` | حذف فیلد معنایی + پاک‌کردن اعتبارسنجی قبلی |
| `STUDIO_APPLY_REPAIR` | `{siteKey, field, candidate}` | اعمال نامزد انتخاب‌شدهٔ انسانی روی draft (selector/xpath/attr/regex/meta)، ثبت `repairHistory`، پاک‌کردن `lastValidation` |
| `STUDIO_STAGE` | `{siteKey, config, validation}` | بررسی شکل، الزام اعتبارسنجی موفق پس از آخرین تغییر، `POST /studio/configs/stage` |
| `STUDIO_APPROVE` | `{key, note?}` | `POST /studio/configs/approve` |
| `STUDIO_ROLLBACK` | `{key, version?}` | `POST /studio/configs/rollback` |
| `STUDIO_HISTORY` | `{key}` | `GET /studio/configs/history` |
| `STUDIO_PROPOSALS_SAVE` | `{siteKey, payload}` | ذخیرهٔ محلی پیشنهاد در `lastProposals` (بدون تماس با پل) |
| `GET_BRIDGE_CONFIGS` | — | `GET /studio/configs` |
| `STUDIO_START_PICK` | `{tabId}` | تزریق ۴ فایل و ارسال `EXO_START_PICK` |
| `STUDIO_RUN_ON_ACTIVE` | `{tabId, tabUrl, action: validate\|recover\|monitor}` | اجرای `EXO_RUN` روی تب؛ ذخیرهٔ validation/proposals برای همان سایت |
| `STUDIO_CAPTURE_BASIC` | `{tabId}` | اجرای `extract-basic` و `POST /ingest` |
| `GET_SCRIPTS`, `GET_QUEUE`, `SAVE_SCRIPT` | رفتار قبلی | حفظ‌شده |

### ۶.۲ پیام‌های content script

| پیام | کار |
|---|---|
| `EXO_START_PICK` | شروع حالت انتخاب (overlay + کلیک). |
| `EXO_STOP_PICK` | توقف حالت انتخاب. |
| `EXO_RUN` با `action='validate'` | `validateConfig` روی DOM صفحه با `baseUrl=location.href`. |
| `EXO_RUN` با `action='recover'` یا `'monitor'` | `detectAndPropose`: اعتبارسنجی + فهرست فیلدهای خراب + پیشنهادها. |
| `EXO_RUN` با `action='extract-basic'` | استخراج سریع Metadata/OG/JSON-LD/لینک‌های ویدیویی برای `/ingest`. |

### ۶.۳ ذخیره‌سازی محلی

`chrome.storage.local`:

```
endpoint: "http://127.0.0.1:47823"
token: "<user token>"
studioState: {
  drafts: { "<site_key>": { siteKey, siteName, baseUrl, urlPattern, itemPathRegex,
             listingPages, fields: { "<semantic>": { field, detailKey, kind, label, attr,
             selectors[], xpaths[], regex, multiple, meta, updatedAt } },
             configVersion, repairHistory[], updatedAt } },
  activeKey: "<last used site_key>",
  lastValidation: { "<site_key>": { passed, checkedAt, url, samples, requiredFields[],
                    missingRequired[], errors[], warnings[], fields{}, draftUpdatedAt, source } },
  lastProposals: { "<site_key>": { at, source, validation, proposals[] } },
  repairHistory: [ { siteKey, field, at } ]
}
```

- `drafts` پس از بسته‌شدن و بازشدن مرورگر/سرویس‌ورکر باقی می‌ماند (تست `Q`).
- اعتبارسنجی و ترمیم همیشه به کلید سایتِ صفحهٔ فعلی محدود است؛ draft سایت دیگر روی صفحهٔ جدید اجرا نمی‌شود.

---

## ۷. انتخابگر بصری و اعتبارسنجی

### ۷.۱ اطلاعات عنصر در پنل انتخابگر
- تگ، `id`، کلاس‌ها، attributeهای پایدار (`data-*`، `itemprop`، `aria-label`، `name`، `role`، `title`، `alt` و ...)، متن کوتاه.
- والدها (تا ۴ سطح با tag/id/class)، تعداد فرزندان، تعداد عناصر هم‌شکل (تکرار) و ساختار لیست والد.
- سلکتور CSS (اولویت: id پایدار → attribute پایدار → ترکیب کلاس معنادار → مسیر کوتاه یکتا؛ `nth-of-type`/`nth-child` فقط در ناچار)، XPath کوتاه و مطلق.
- انتخاب معنی فیلد از ۱۹ فیلد استاندارد + فیلد سفارشی، ویرایش نام attribute و گزینهٔ چندمقداری.
- افزودن انتخاب دوم برای همان فیلد، سلکتور را به‌عنوان fallback اضافه می‌کند (تا ۱۰ مورد).

### ۷.۲ قواعد اعتبارسنجی مقدار

| نوع | قاعده |
|---|---|
| عنوان (`title_fa`/`title_en`) | طول ۲ تا ۲۰۰ کاراکتر؛ سلکتوری که فقط به بلوک‌های `related/recommend/sidebar/actor/cast-list` یا `nav/header/footer/aside` اشاره کند نادیده گرفته می‌شود (حفظ `META` برای پوستر/og). |
| سال | عدد ۴رقمی ۱۸۸۰ تا ۲۱۰۰ |
| امتیاز | عدد ۰ تا ۱۰ |
| `imdb_id` | الگوی `tt` + ۷ تا ۱۰ رقم؛ بدون استنتاج از عنوان/سال |
| `tmdb_id` | عدد ۱ تا ۱۰ رقم |
| تصویر/تریلر/لینک/دانلود | URL مطلق `http(s)`؛ برای تصویر، آیکون/لوگو/اسپینر رد می‌شود |
| خلاصه | ۴۰ تا ۲۵۰۰ کاراکتر |
| مدت زمان | شامل رقم و حداکثر ۴۰ کاراکتر |
| فیلدهای الزامی | پیش‌فرض `title_fa` (یا `title_en` اگر `title_fa` تعریف نشده) و `year` |
| مقدار تکراری | مقدار یکسان بین دو فیلد غیرلیستی به‌عنوان هشدار گزارش می‌شود |

### ۷.۳ اعتبارسنجی روی چند fixture
`validateAgainstFixtures(fixtures, config)` همهٔ fixtureها را با یک پیکربندی اجرا می‌کند و فقط وقتی `passed=true` می‌دهد که همه موفق باشند؛ برای هر fixture URL جداگانه پاس داده می‌شود و URLهای نسبی با آن مطلق می‌شوند. (در UI فعلی دکمهٔ اعتبارسنجی روی صفحهٔ فعال است؛ تابع چندfixture در تست‌ها و مسیر توسعه آماده است.)

---

## ۸. ترمیم سلکتور (Self-healing)

### ۸.۱ الگوریتم
1. فیلدهای `detail` با `validateConfig` بررسی می‌شوند؛ فیلد با وضعیت `OK` رد می‌شود.
2. برای فیلد خراب، عناصر `body *` (حداکثر ۵۰۰۰) پیمایش می‌شوند؛ عناصر نویزی حذف می‌شوند: `nav/header/footer/aside/form/button/input/...`، `role=navigation/banner/contentinfo/complementary`، `aria-hidden=true` و containerهای `related/recommend/similar/advert/comment/sidebar/actor/cast/crew/...`. برای فیلد `cast/director`، بلوک cast مجاز است.
3. مقدار نامزد بر اساس نوع فیلد استخراج و با همان قواعد اعتبارسنجی مقدار فیلتر می‌شود. برای عنوان: رد عناصر container با بیش از ۲ فرزند یا حاوی بلوک cast/related/nav؛ متن‌های عددی/قیمت/URL و واژه‌های ناوبری رد می‌شوند؛ اگر شاهد عنوان (heading، itemprop/class/title/name) نباشد رد می‌شود.
4. امتیاز ساختاری (وزن‌ها در `recovery.js`): تگ 0.18، attributeهای پایدار 0.18، زمینهٔ والدها 0.18، شباهت توکن‌های سلکتور 0.10، عمق 0.04، برگ‌بودن 0.04، برچسب معنایی 0.16، شکل متن 0.12. اگر هیچ شاهد ساختاری/معنایی نباشد سقف امتیاز 0.35 است.
5. آستانهٔ اطمینان: `HIGH >= 0.70`، `MEDIUM >= 0.50`، بقیه `LOW`.
6. نامزدها بر اساس سلکتور یکتا می‌شوند و تا ۶ مورد برتر برگردانده می‌شوند.
7. نامزد «قابل اعتماد» (`requiresApproval: false`) فقط اگر نامزد اول `HIGH` باشد و حداقل `0.08` از نامزد دوم جلوتر باشد. در غیر این صورت `requiresApproval: true` با دلیل «ambiguous» (مساوی/نزدیک) یا «low confidence» یا «no valid replacement candidate found». در هر دو حالت، اعمال ترمیم و انتشار نیازمند انتخاب انسانی، اعتبارسنجی مجدد و تأیید است و هیچ تغییری خودکار روی پیش‌نویس یا فایل فعال انجام نمی‌شود.

### ۸.۲ اعمال ترمیم
`applyRepair(config, field, candidate)` یک کپی عمیق برمی‌گرداند (تغییر درجا ندارد)، سلکتور/XPath/attr/regex و `fieldMeta` را به‌روز می‌کند و رکورد `repairHistory` با امتیاز/اطمینان/زمان می‌افزاید. در افزونه، اعمال ترمیم فقط روی **پیش‌نویس** است و `lastValidation` را پاک می‌کند؛ بنابراین Staging و انتشار تا اعتبارسنجی مجدد ممکن نیست. ترمیم خودکار روی فایل فعال هرگز انجام نمی‌شود. پس از recover/monitor، پیشنهادها برای پیگیری در `_studio/proposals/<key>-<millis>.json` هم ذخیره می‌شوند.

### ۸.۳ محدودهٔ فعلی
- ترمیم فقط روی فیلدهای `detail` اجرا می‌شود؛ برای `downloads` و `listing` در صورت خرابی باید با انتخابگر دستی تعیین شوند.
- «مانیتور تغییرات» فقط با کلیک کاربر روی صفحه اجرا می‌شود؛ هیچ زمان‌بندی، polling یا MutationObserver دائمی وجود ندارد.

---

## ۹. یکپارچگی با اسکرپر پایتون

### ۹.۱ بارگذاری
`catalog_scraper/plugins.py: load_plugins(settings)` پوشه‌ها را به ترتیب `CATALOG_PLUGINS_DIR`، `catalog_scraper/plugins`، `--plugins-dir` (همان `scrapers` برنامه) و `<root>/plugins` اسکن می‌کند. هر فایل `.json`/`.yaml`/`.yml` سطح اول به `_build_declarative_parser` می‌رود و به `PARSERS` و `settings.sites` ثبت می‌شود.

- فایل‌های زیر `_studio/` زیرپوشه‌اند و اسکن نمی‌شوند.
- فایل موقت اتمی با نام `_tmp-...part` است (نه `.json`) و نادیده گرفته می‌شود.
- فایل افزونهٔ `.py` قدیمی (مثل `scripts/plugins/hexdl_documentary.py`) دست‌نخورده باقی است و همچنان کار می‌کند.

### ۹.۲ قابلیت‌های اضافه‌شدهٔ پارسر declarative
| قابلیت | جزئیات |
|---|---|
| XPath fallback | `_extract` ابتدا `selectors` را با BeautifulSoup اجرا می‌کند؛ اگر هیچ مقداری نداد، `xpath`/`xpaths` را با `lxml.html.fromstring(str(soup)).xpath(...)` می‌گیرد. اگر lxml نصب نباشد fallback بی‌صدا نادیده گرفته می‌شود (CSS اولویت دارد). |
| `imdb_id` | فقط اگر قاعدهٔ `detail.imdb_id` وجود داشته باشد؛ تطبیق `tt\d{7,10}`. بدون قاعده، مقدار `None` است (بدون استنتاج). |
| `tmdb_id` | فقط اگر قاعدهٔ `detail.tmdb_id` وجود داشته باشد؛ اولین عدد ۱ تا ۱۰ رقمی. |
| فیلد سفارشی | کلیدهای ناشناختهٔ `detail` (dict یا str) استخراج و در `meta_json.extra_fields` ذخیره می‌شوند. |
| صفحهٔ بعد | `listing.next_page` یا `listing.pagination` به‌عنوان سلکتور CSS در `parse_next_page` اولویت دارد؛ در غیر این صورت رفتار قبلی. |
| پوستر/بنر | در صورت نبود مقدار، fallback به `og:image` مثل قبل. |

### ۹.۳ نمونهٔ اثبات‌شده
تست `catalog_scraper/tests/test_extension_studio_config.py` پیکربندی‌ای دقیقاً با قالب خروجی افزونه می‌سازد (شامل Staging و Proposal مزاحم در `_studio/`)، فایل فعال را در پوشهٔ موقت می‌نویسد و با `load_plugins` و `PARSERS[key].parse_detail` بررسی می‌کند: عنوان فارسی، عنوان انگلیسی از طریق XPath fallback با CSS خراب، سال، امتیاز، `imdb_id`، `tmdb_id`، پوستر مطلق، ژانرها، تریلر مستقیم، لینک ۷۲۰p، فیلد سفارشی و صفحهٔ بعد. پیکربندی بدون سلکتور شناسه، `imdb_id`/`tmdb_id` را `None` نگه می‌دارد.

---

## ۱۰. نصب، استفاده و عیب‌یابی

### ۱۰.۱ نصب
1. `chrome://extensions` → فعال‌کردن Developer mode → **Load unpacked** → انتخاب پوشهٔ `extension/`.
2. باز بودن EXOBOX؛ کپی آدرس پل و توکن از «شبکه و افزونه».
3. در افزونه برگهٔ «پل و نسخه‌ها» → وارد کردن آدرس (`http://127.0.0.1:47823`) و توکن → ذخیره → «تست ارتباط».

### ۱۰.۲ ساخت یک پیکربندی
1. باز کردن یک صفحهٔ فیلم/سریال در سایت مقصد.
2. آیکن افزونه → «انتخاب بصری عنصر» (یا `Alt+Shift+E`) → کلیک روی عنصر.
3. در پنل درون‌صفحه: انتخاب معنی فیلد، بررسی/ویرایش attribute → «افزودن به پیش‌نویس سایت». برای هر فیلد تکرار کنید. حداقل فیلدهای لازم: عنوان (`title` یا `original_title`) و `release_year`.
4. در popup: تکمیل نام سایت/آدرس پایه/الگوی URL (کلید سایت از دامنه ساخته می‌شود و قابل تغییر نیست) → «ذخیره اطلاعات».
5. «اعتبارسنجی روی صفحه»: نتیجهٔ هر فیلد (OK/MISSING/EMPTY/INVALID) و مقدار استخراج‌شده دیده می‌شود.
6. «ارسال به پل (Staging)» → «تأیید و انتشار». اسکرپر پایتون در اجرای بعدی، `<key>.json` را به‌صورت خودکار بارگذاری می‌کند. نیازی به ویرایش کد نیست.
7. در صورت تغییر سایت: «پیشنهاد ترمیم سلکتور» یا برگهٔ «مانیتور تغییرات» → بررسی نامزدها → «اعمال روی پیش‌نویس» → اعتبارسنجی مجدد → Staging → انتشار (نسخهٔ جدید). در صورت نیاز «بازگردانی به نسخه قبلی» در برگهٔ «پل و نسخه‌ها».

### ۱۰.۳ عیب‌یابی

| نشانه | علت احتمالی | راه‌حل |
|---|---|---|
| «توکن افزونه تنظیم نشده است» | توکن در popup وارد نشده | کپی از «شبکه و افزونه» → برگهٔ «پل و نسخه‌ها» → ذخیره |
| `TOKEN_INVALID` | توکن اشتباه/برنامه ری‌استارت شده | «تست ارتباط» و به‌روزرسانی توکن |
| «ارتباط با برنامه برقرار نشد» | EXOBOX بسته است یا پورت عوض شده | برنامه را باز کنید و آدرس/پورت را در popup بررسی کنید |
| «قبل از ارسال، تنظیمات باید با موفقیت اعتبارسنجی شود» | Staging قبل از اعتبارسنجی یا بعد از تغییر draft | «اعتبارسنجی روی صفحه» را دوباره اجرا کنید |
| «پس از آخرین تغییر، اعتبارسنجی دوباره اجرا نشده است» | فیلد یا ترمیم بعد از اعتبارسنجی تغییر کرده | اعتبارسنجی مجدد |
| «این صفحه اجازه تزریق اسکریپت نمی‌دهد» | صفحهٔ `chrome://` یا Web Store | صفحهٔ سایت عادی را باز کنید |
| «برای این سایت پیش‌نویس/تنظیمات وجود ندارد» | ابتدا باید فیلد اضافه کنید یا تنظیمات تأییدشده داشته باشید | «انتخاب بصری عنصر» |
| `STUDIO_NO_HISTORY` | هنوز نسخهٔ قبلی آرشیو نشده | فقط پس از حداقل دو بار انتشار یا وجود فایل دستی قبلی ممکن است |
| افزونه در `chrome://extensions` خطا می‌دهد | فایل گم‌شده یا manifest نامعتبر | تست‌ها را اجرا کنید؛ همهٔ فایل‌های ارجاع‌شده باید موجود باشند |
| در پایتون فیلد خالی است ولی در مرورگر OK | تفاوت DOM زنده با صفحهٔ ذخیره‌شده یا نیاز به `--plugins-dir` درست | صفحه را دوباره در Chrome بررسی و Staging را تکرار کنید؛ اجرای اسکرپر باید همان پوشهٔ `scrapers` را بگیرد |

---

## ۱۱. امنیت، حریم خصوصی و کارایی

### امنیت
- حداقل مجوز Chrome: `storage`, `activeTab`, `scripting`؛ هیچ دسترسی به `<all_urls>` یا content script دائمی نیست.
- پل فقط `127.0.0.1`؛ همهٔ مسیرها جز `/health` توکن می‌خواهند؛ `/studio/*` فقط Origin از نوع `chrome-extension://` را می‌پذیرد.
- جلوگیری از path traversal: کلید فقط `^[a-z][a-z0-9_]{1,30}$`؛ نام فایل‌ها از کلید ساخته می‌شود؛ کلیدهای رزرو رد می‌شوند.
- سقف اندازه: بدنه ۲MB، پیکربندی/پیشنهاد ۲۰۰KB، سلکتور ۱۰۰۰ کاراکتر؛ رد `<script` در سلکتورها.
- نوشتن اتمی (فایل موقت + rename)؛ فایل فعال قبلی همیشه پیش از جایگزینی آرشیو می‌شود (شامل فایل دستی با نسخهٔ ۰).
- هیچ ارسال داده به سرویس بیرونی، هیچ telemetry، هیچ خواندن کوکی/توکن سایت، هیچ بای‌پس احراز هویت/CAPTCHA/DRM؛ پل فقط روی حلقهٔ محلی است.
- کد انتخاب‌شده از `selector-picker` تحت MIT با متن مجوز نگهداری شده؛ از VectorTrace کدی کپی نشده است.

### کارایی
- سرویس‌ورکر فقط در پاسخ به رویداد اجرا می‌شود؛ content script فقط با کلیک کاربر تزریق می‌شود؛ پس از بسته‌شدن popup/پنل یا اتمام انتخابگر، شنونده‌ها حذف می‌شوند.
- بدون MutationObserver، بدون setInterval، بدون بارگذاری مدل ONNX/WASM.
- پیمایش DOM در ترمیم حداکثر ۵۰۰۰ عنصر؛ اعتبارسنجی فقط سلکتورهای فیلدهای همان پیکربندی را اجرا می‌کند.
- اندازه‌گیری عملکرد (CPU/RAM) انجام نشده و ادعایی ثبت نشده است.

---

## ۱۲. ماتریس تست (A تا Q)

اجرا: `cd extension/tests && npm install && npm test` (Node 26 + jsdom 31)؛ پایتون: `python -m pytest catalog_scraper/tests`؛ Rust: `cargo test --lib commands::extension_bridge` با toolchain GNU و MinGW طبق `docs/development/WINDOWS_ENVIRONMENT.md`.

| کد | موضوع | پوشش تست | نتیجه |
|---|---|---|---|
| A | بارگذاری افزونه | `A`, `A2` در `studio.test.js`: ساختار manifest، مجوزهای حداقلی، وجود همهٔ فایل‌های ارجاع‌شده (popup scripts، importScripts، INJECT_FILES) و parse کل JS | PASS (بارگذاری واقعی در Chrome: NOT TESTED) |
| B | انتخاب بصری عنصر | `B/C/D`: انتخاب عنصر، `pick`، ذخیره در draft | PASS (کلیک واقعی در مرورگر: NOT TESTED) |
| C | تولید CSS | `B/C/D`: `#id`، attribute پایدار، کلاس معنادار، رد nth-child تنها | PASS |
| D | تولید XPath | `B/C/D` + تست پایتون با lxml | PASS |
| E | تشخیص تکرار | `E`: `repeatedInfo` (تعداد، هم‌شکل‌ها، والد لیست) | PASS |
| F | تشخیص خرابی سلکتور | `F/G/H/I`, `J/M`: MISSING/EMPTY/INVALID و رد decoy مرتبط/بازیگر | PASS |
| G | تولید نامزد جایگزین | `F/G/H/I`, `G/I`: جایگزین درست، حالت مبهم/بدون نامزد | PASS |
| H | محاسبهٔ اطمینان | `F/G/H/I`: HIGH/MEDIUM/LOW و margin | PASS |
| I | رد جایگزین اشتباه | `F/G/H/I`, `G/I`: عدم پیشنهاد actor/related/nav، containerها | PASS |
| J | سریال‌سازی پیکربندی | `J/K`, `D/P`: نگاشت همهٔ فیلدها، فیلد سفارشی، round-trip | PASS |
| K | اعتبارسنجی پیکربندی | `K`, `K2`, `J/M`, تست Python | PASS |
| L | احراز هویت پل | `L` در `background.test.js` (توکن غایب/غلط/درست، هدر ارسالی) + تست‌های Rust | PASS |
| M | بارگذاری در اسکرپر پایتون | `test_extension_studio_config.py` (۳ تست) | PASS |
| N | مدیریت نسخه | `background.test.js` full flow (v1→v2)، Rust `studio_stage_approve_rollback_and_history` | PASS |
| O | بازگردانی | `background.test.js` full flow، Rust `studio_stage_approve_rollback_and_history` و `studio_approve_archives_manual_plugin_and_rollback_restores_it` | PASS |
| P | چند پیکربندی سایت | `D/P`: کلید/سلکتور جدا و تطبیق URL | PASS |
| Q | بازیابی پس از restart | `Q` در `background.test.js`: draft و تنظیمات با VM جدید و همان storage | PASS |
| — | اعتبارسنجی ورودی Rust | `studio_rejects_invalid_key_and_failed_validation` (کلید بد، path traversal، اعتبارسنجی ناموفق، نبود year، کلید رزرو) | PASS |
| — | ذخیرهٔ پیشنهاد در پل | full flow: `POST /studio/proposals` با توکن، `lastProposals[key].source === 'approved'`، دست‌نخورده ماندن فایل فعال | PASS |

آزمون‌های واقعی که انجام نشدند به‌صراحت `NOT TESTED` هستند: بارگذاری افزونه و تعامل پنل در Chrome واقعی، اعتبارسنجی روی صفحات زندهٔ سایت‌ها، اندازه‌گیری CPU/RAM.

---

## ۱۳. یافته‌های بازبینی کلی و اصلاحات

| # | یافته | شدت | وضعیت | اصلاح و تست |
|---|---|---|---|---|
| R1 | popup/background می‌توانست draft سایت قبلی (`activeKey`) را روی صفحهٔ سایت دیگر اعتبارسنجی کند | بالا | FIXED AND TESTED | draft فقط با `siteKey` صفحهٔ فعلی انتخاب می‌شود؛ تست full flow «اجرا نشدن content روی سایت دیگر» را بررسی می‌کند. |
| R2 | فیلد «کلید سایت» در popup قابل ویرایش بود ولی مقدار آن نادیده گرفته می‌شد؛ patch ناسازگار بود | متوسط | FIXED AND TESTED | ورودی `readonly` شد؛ `STUDIO_SET_SITE` کلید را از patch نمی‌پذیرد و همیشه از host می‌سازد؛ تست full flow. |
| R3 | اعتبارسنجی مرورگر فقط `title_fa` را الزامی می‌کرد ولی Rust/Shape عنوان `title_en` را هم می‌پذیرفت؛ پیکربندی فقط‌انگلیسی در مرورگر رد می‌شد | متوسط | FIXED AND TESTED | در نبود `title_fa`، فیلد الزامی به `title_en` نگاشت می‌شود؛ تست `K2`. |
| R4 | `validateConfigShape` برای `year` و قاعده‌های خالی فقط وجود کلید را چک می‌کرد (سخت‌گیری کمتر از Rust) | متوسط | FIXED AND TESTED | الزام سلکتور/XPath غیرخالی برای همهٔ قواعد + آرایه‌بودن `selectors`/`xpath`؛ تست `K`. |
| R5 | فهرست نامزدهای پیشنهادی `attr`/`regex`/`meta` را برنمی‌گرداند؛ پس از ترمیم، `fieldMeta` به‌روز نمی‌شد و attr فیلدهای تصویر/تریلر حفظ نمی‌شد | متوسط | FIXED AND TESTED | این سه فیلد به نامزدها اضافه شدند؛ `applyRepair` و `STUDIO_APPLY_REPAIR` آن‌ها را ذخیره می‌کنند؛ تست `F/G/H/I` بدون meta دستی. |
| R6 | کلیدهای رزرو `f2m`/`zard` در پل پذیرفته می‌شدند و در Python plugin خطا می‌دادند | متوسط | FIXED AND TESTED | رد در `studio_validate_config`؛ تست Rust. |
| R7 | تأیید تنظیمات روی فایل افزونهٔ دستی موجود با همان کلید (نسخهٔ ۰) آن را بدون بایگانی بازنویسی می‌کرد | متوسط | FIXED AND TESTED | فایل فعال موجود همیشه به‌عنوان `v0000.json` بایگانی می‌شود و با rollback قابل بازگشت است؛ تست Rust. |
| R8 | تشخیص نویز اجازه می‌داد containerهای `cast`/`article` به‌عنوان نامزد عنوان بیایند | متوسط | FIXED AND TESTED | افزودن `cast/casts` به نویز، قاعدهٔ semantic سخت‌گیرانه‌تر برای عنوان، رد container با بیش از ۲ فرزند یا حاوی بلوک cast/related/nav؛ تست `G/I`. |
| R9 | انتخابگر/پنل در Chrome واقعی مشاهده نشده؛ بارگذاری zنده و سایت‌های واقعی تست نشده‌اند | اطلاع | NOT TESTED | در بخش محدودیت‌ها و تست‌ها ثبت شده است. |
| R10 | ترمیم `downloads`/`listing` خودکار نیست | محدودیت | مستند | در محدودیت‌ها ثبت شده است. |
| R11 | مسیر `POST /studio/proposals` پل توسط افزونه صدا زده نمی‌شد و پیشنهادها فقط در حافظهٔ محلی می‌ماندند | متوسط | FIXED AND TESTED | `runOnActiveTab` پس از recover/monitor کپی پیشنهاد را با توکن به پل می‌فرستد (خطای پل مانع جریان نمی‌شود)؛ مسیر در سرور تست شبیه‌سازی و در full flow بررسی شد. | |

---

## ۱۴. محدودیت‌ها و کارهای بعدی

1. **تست دستی در Chrome واقعی**: افزونه باید یک‌بار در Chrome بارگذاری شود و انتخابگر، پنل، اعتبارسنجی و Staging/Approve روی یک صفحهٔ آزمایشی بررسی شود (در این نشست فقط manifest و منطق در Node/jsdom/VM تست شد).
2. **اعتبارسنجی روی صفحات واقعی**: برای هر سایت (Film2Media، ZardFilm، HexDL) چند صفحهٔ نماینده در Staging تست شود؛ در صورت تغییر مارکاپ، ترمیم پیشنهادی را بررسی و نسخه جدید منتشر شود.
3. **پیکربندی چندصفحه‌ای (fixtures) در UI**: تابع `validateAgainstFixtures` آماده است ولی دکمهٔ UI برای انتخاب چند HTML ذخیره‌شده ندارد؛ می‌توان در فاز بعد «تست روی HTML ذخیره‌شده» اضافه کرد.
4. **ترمیم فیلدهای لینک/دانلود**: در صورت خرابی `downloads`/`listing` باید دستی انتخاب شوند.
5. **XPath در jsdom**: تست‌های Node مسیر CSS را پوشش می‌دهند؛ XPath با lxml در تست پایتون و در مرورگر واقعی (با `document.evaluate`) باید در تست دستی تأیید شود.
6. **اعلان خودکار تغییر سایت**: عمداً اضافه نشد تا مصرف CPU/RAM در پس‌زمینه صفر بماند؛ در صورت نیاز می‌توان بررسی زمان‌بندی‌شدهٔ سبک در سرویس‌ورکر (بدون DOM دائمی) طراحی کرد.
7. **مستندسازی در UI**: پیام‌های خطای popup فارسی‌اند؛ افزودن نمایش مستقیم نام فایل و نسخهٔ فعال در پنل مفید است.

## ۱۵. وضعیت نهایی

- **VERIFIED**: یکپارچگی واقعی پیکربندی تأییدشده با `catalog_scraper` (Pytest)، مسیرهای پل در Rust و نسخه‌گذاری/بازگردانی (cargo test)، ساختار manifest و مجوزهای حداقلی، نبود تغییر در دیتابیس تولید.
- **TESTED**: انتخابگر/سلکتور، اعتبارسنجی، ترمیم، رد نامزد اشتباه، حالت مبهم، سریال‌سازی، پیام‌رسانی service worker، جداسازی draft بین سایت‌ها، احراز هویت پل، پایداری پس از restart (Node/jsdom/VM).
- **NOT TESTED**: بارگذاری و تعامل واقعی در Chrome، سایت‌های زنده، اندازه‌گیری CPU/RAM.
- **BLOCKED**: ندارد.
