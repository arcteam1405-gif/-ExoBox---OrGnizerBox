# اتصال کاتالوگ به نرم‌افزار دسکتاپ

نسخه اسکیما: `1` · نسخه اسکرپر: `1.0.0` · ساخته‌شده: 2026-12-14T10:44:55+00:00

پایگاه‌داده: `catalog.sqlite3` (SQLite, WAL). همه مسیرهای رسانه **نسبی** نسبت به `G:\ExoBox\exobox apps 2\orgnizerbox\catalog` هستند.

## آمار فعلی

| مورد | تعداد |
|---|---|
| titles | 5 |
| movies | 1 |
| series | 4 |
| people | 0 |
| assets | 10 |
| trailers | 5 |
| links | 16 |
| links_720 | 14 |
| links_480 | 2 |
| versions | 3 |
| sources | 4 |
| review | 0 |

## شمارنده‌های خود سایت‌ها (برای مقایسه پوشش)

**zard**

- انیمه انیمیشن ژاپنی: 124
- انیمیشن و کارتون برای همهٔ سن ها: 979
- تازه های سینمای ایران جدیدترین فیلم های ایرانی: 360
- دوبلهٔ فارسی فیلم خارجی با صدای فارسی: 3٬744
- سریال ایرانی شبکهٔ خانگی و تلویزیون: 147
- سریال ترکی قصه های بلند ترکیه: 93
- سریال خارجی با زیرنویس فارسی: 3٬932
- سریال دوبله با صدای فارسی: 961
- سریال چینی تاریخی و عاشقانه: 109
- سریال کره ای درام های کره ای: 433
- سینمای ایران فیلم های ایرانی: 1٬115
- فیلم خارجی با زیرنویس فارسی: 5٬003

## وضعیت صف

- f2m: discovered=11240, parsed=3

## ۱) استراتژی اول: تطبیق نام فایل (میلی‌ثانیه)

نام فایل آرشیو کاربر عیناً همان نام ریلیز سایت است. ستون `links.filename_norm` نام فایل را بدون توکن کیفیت/کدک/گروه ذخیره می‌کند تا فایل 1080p کاربر هم به ردیف 480/720 وصل شود.

```sql
-- نام فایل را با تابع filename_norm (همان قاعده‌ی پایتون) نرمال کن، سپس:
SELECT l.id, l.title_id, l.quality, l.season, l.episode, l.url_raw,
       t.title_fa, t.title_en, t.year, t.type, t.has_dub, t.has_hardsub
FROM links l JOIN titles t ON t.id = l.title_id
WHERE l.filename_norm = ?   -- idx_links_filename
LIMIT 1;
```

قاعده‌ی نرمال‌سازی (باید در Rust هم عیناً پیاده شود):

1. پسوند فایل حذف شود.
2. ارقام فارسی/عربی → ASCII، همه‌چیز lowercase.
3. `[ ] ( ) { } _` → نقطه.
4. توکن‌های ریلیز حذف شوند: `480p 720p 1080p 2160p 4k web-dl webrip bluray bdrip hdrip dvdrip x264 x265 h264 hevc 10bit aac ac3 dts farsi dubbed dual sub hardsub film2media zf zardfilm abrtech byndr`.
5. نقطه‌های تکراری جمع شوند؛ فاصله → نقطه.

نمونه‌های واقعی داخل همین DB:

| filename_norm | کیفیت | قسمت |
|---|---|---|
| `verity.2026` | 720 | - |
| `verity.2026` | 720 | - |
| `verity.2026` | 480 | - |
| `verity.2026.6ch` | 720 | - |
| `verity.2026.yify` | 720 | - |
| `verity.2026` | 480 | - |
| `falling.skies.s01e01` | 720 | 1 |
| `falling.skies.s01e02` | 720 | 2 |
| `falling.skies.s01e03` | 720 | 3 |
| `falling.skies.s01e04` | 720 | 4 |

## ۲) استراتژی دوم: پارس نام فایل

```text
Sword.and.Silence.S01E09.1080p.WEB-DL.Farsi.Sub.Film2Media.mkv
  -> title='Sword and Silence'  S01E09  year=null
  -> titles(title_en_norm='sword and silence', year±1)  -> امتیاز 0.9
```

```sql
SELECT * FROM titles WHERE title_en_norm = ? AND year BETWEEN ? AND ?;
SELECT id, title_fa, title_en, year FROM titles_fts WHERE titles_fts MATCH ? LIMIT 10;
```

امتیاز اطمینان پیشنهادی: exact=1.0، سال ±۱=0.9، fuzzy≥0.85=0.7، کمتر=unmatched.

## ۳) کوئری‌های آماده

```sql
-- گرید آماده (یک SELECT برای کل صفحه):
SELECT * FROM v_catalog WHERE type = 'movie' ORDER BY year DESC LIMIT 60;

-- جستجوی فارسی:
SELECT id, title_fa, title_en, year FROM titles_fts WHERE titles_fts MATCH ?;

-- لینک‌های یک سریال/قسمت:
SELECT season, episode, quality, url_raw, status FROM links
WHERE title_id = ? ORDER BY season, episode, quality DESC;

-- فیلموگرافی یک بازیگر:
SELECT t.title_fa, t.title_en, t.year, tp.role_type, tp.character_name
FROM title_people tp JOIN titles t ON t.id = tp.title_id
WHERE tp.person_id = ? ORDER BY t.year DESC;
```

## ۴) سیاست تازگی لینک

لینک‌ها snapshot هستند؛ هاست دانلود مخصوص اشتراک کاربر است (`host_scope=user_domain`) و ممکن است عوض شود. اگر برنامه هنگام دانلود 403/404/503 گرفت:

1. `sources.url` همان رکورد را باز کن (صفحه اصلی آیتم) و لینک تازه را بگیر.
2. یا دستور `python -m catalog_scraper refresh --title-id <id>` را صدا بزن.
3. `status` هر لینک: `unverified` (چک نشده)، `ok`، `dead`، `needs_login`.

نکته: اعتبارسنجی لینک از IP غیرایرانی ممکن است 503 بدهد؛ چنین لینکی `dead` نمی‌شود، `unverified` می‌ماند.

## ۵) دوبله و زیرنویس

`versions.audio` دو مقدار دارد: `dubbed_dual` (دوبله/دو زبانه) و `hardsub` (زیرنویس چسبیده). تعداد قسمت دوبله و زیرنویس می‌تواند فرق کند؛ `versions.episodes_count` را جدا بخوان. `titles.has_dub` / `has_hardsub` فقط خلاصه‌ی سریع برای فیلتر گرید است.

## ۶) بازکردن دیتابیس

```text
sqlite3 file:G:\ExoBox\exobox apps 2\orgnizerbox\catalog\catalog.sqlite3?mode=ro
PRAGMA query_only = ON;
SELECT value FROM meta WHERE key = 'schema_version';
```

مسیرها: `media/posters/{id}.webp`، `media/banners/{id}.webp`، `media/people/{id}.webp`، `media/trailers/{id}.mp4` — همیشه نسبت به پوشه `catalog/`.
