# فرهنگ کامل اسکیمای پایگاه‌داده (SCHEMA_VERSION = 5)

این سند از `sqlite_master`/`PRAGMA table_info` و `foreign_key_list` روی نمونه واقعی `Store`
(موقت و تازه، کد فعلی) استخراج شده است. `NULL` یعنی ستون nullable است؛ `pk1`/`pk2`/`pk3` ترتیب
ستون‌های کلید اصلی مرکب است. SQLite نوع‌ها را به‌صورت affinity اعمال می‌کند.

## نمای کلی جدول‌ها

- `meta` (کلید/مقدار نسخه اسکیما و تنظیمات)
- `titles` (عنوان کانونیکال)
- `sources` (صفحه منبع هر سایت)
- `versions` (نسخه دوبله/هاردساب/فصل)
- `links` (لینک دانلود ۴۸۰/۷۲۰)
- `assets` (پوستر/بنر/عکس بازیگر)
- `trailers` (تریلر داخلی/خارجی)
- `subtitles` (زیرنویس)
- `people` / `title_people` (افراد و نقش‌ها)
- `title_age_ratings` / `content_warnings` (شواهد ایمنی محتوا — اسکیمای ۵)
- `items_state` (صف کشف/کراول)
- `errors` (خطاهای عملیاتی)
- `review_queue` (موارد نیازمند بازبینی)
- `site_counters` (شمارنده بخش‌های سایت)
- `titles_fts` (FTS5 مجازی) + تریگرهای `titles_ai`/`titles_au`/`titles_ad`
- نمای `v_catalog`

---

## 1. `meta`

هدف: نگه‌داری متادیتای دیتابیس مانند `schema_version` و `scraper_version`.

| ستون | نوع | Nullable | Default | PK |
|---|---|---|---|---|
| `key` | TEXT | NULL (PK) | None | pk1 |
| `value` | TEXT | NULL | None | — |

قید/ایندکس: فقط PK. FK ندارد. ماژول: `store.py`. قواعد: فقط کد مهاجرت/راه‌اندازی می‌نویسد؛
ممیزی‌ها می‌خوانند. تغییر دستی مجاز نیست.

## 2. `titles`

هدف: یک ردیف برای هر عنوان کانونیکال (فیلم/سریال) با ادغام شواهد منابع.

قیدها: `type TEXT NOT NULL CHECK (type IN ('movie','series'))`. FK ندارد (والد سلسله‌مراتب).

| ستون | نوع | Null | Default | توضیح |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | شناسه پایدار `stable_id("title", ...)` |
| `type` | TEXT | NOTNULL | None | `movie` یا `series` (CHECK) |
| `is_animation` | INTEGER | NULL | 0 | پرچم انیمیشن |
| `animation_kind` | TEXT | NULL | None | نوع/زیرنوع انیمیشن |
| `animation_type` | TEXT | NULL | None | نوع انیمیشن (سازگاری) |
| `is_anime` | INTEGER | NULL | 0 | پرچم انیمه |
| `anime_type` | TEXT | NULL | None | نوع انیمه |
| `is_iranian` | INTEGER | NULL | 0 | پرچم ایرانی |
| `plot_fa` | TEXT | NULL | None | خلاصه فارسی |
| `is_documentary` | INTEGER | NULL | 0 | پرچم مستند |
| `title_fa` | TEXT | NULL | None | عنوان فارسی |
| `title_en` | TEXT | NULL | None | عنوان انگلیسی |
| `title_en_norm` | TEXT | NOTNULL | None | عنوان نرمال‌شده انگلیسی |
| `aka` | TEXT | NULL | None | عنوان‌های دیگر (متن/JSON) |
| `year` | INTEGER | NULL | None | سال |
| `countries` | TEXT | NULL | None | کشورها (JSON/لیست) |
| `country_inferred` | INTEGER | NULL | 0 | کشور استنباطی |
| `languages` | TEXT | NULL | None | زبان‌ها |
| `genres` | TEXT | NULL | None | ژانرها |
| `genres_slug` | TEXT | NULL | None | ژانرهای اسلاگ |
| `imdb_rating` | REAL | NULL | None | امتیاز IMDb (اعتبارسنجی‌شده) |
| `imdb_id` | TEXT | NULL | None | شناسه IMDb |
| `tmdb_id` | TEXT | NULL | None | شناسه TMDB |
| `runtime_min` | INTEGER | NULL | None | مدت (دقیقه) |
| `age_rating_raw` | TEXT | NULL | `''` | مقدار خام رده سنی |
| `age_rating_norm` | TEXT | NULL | None | رده نرمال‌شده |
| `age_rating_system` | TEXT | NULL | `''` | نظام رده‌بندی |
| `age_rating_country` | TEXT | NULL | `''` | کشور رده |
| `age_rating_min_age` | INTEGER | NULL | None | حداقل سن |
| `age_rating_source` | TEXT | NULL | `''` | منبع رده |
| `age_rating_status` | TEXT | NULL | `''` | وضعیت رده (اسکیمای ۵) |
| `age_rating_conflict` | INTEGER | NULL | 0 | تعارض رده |
| `age_rating_manual` | INTEGER | NULL | 0 | رده دستی |
| `age_badge_site` | TEXT | NULL | None | برچسب سنی سایت |
| `mpaa_rating` | TEXT | NULL | None | رده MPAA |
| `synopsis_short` | TEXT | NULL | None | خلاصه کوتاه |
| `synopsis_full` | TEXT | NULL | None | خلاصه کامل |
| `directors` | TEXT | NULL | None | کارگردان‌ها |
| `writers` | TEXT | NULL | None | نویسندگان |
| `studios` | TEXT | NULL | None | استودیوها |
| `budget_usd` | INTEGER | NULL | None | بودجه |
| `box_office_usd` | INTEGER | NULL | None | فروش |
| `like_pct` | REAL | NULL | None | درصد پسند |
| `likes` | INTEGER | NULL | None | تعداد پسند |
| `dislikes` | INTEGER | NULL | None | تعداد نپسند |
| `user_rating_pct` | REAL | NULL | None | امتیاز کاربران سایت |
| `votes` | INTEGER | NULL | None | تعداد رأی |
| `status` | TEXT | NULL | `'completed'` | وضعیت سریال/عنوان |
| `latest_season` | INTEGER | NULL | None | آخرین فصل |
| `latest_episode` | INTEGER | NULL | None | آخرین قسمت |
| `has_dub` | INTEGER | NULL | 0 | دوبله دارد |
| `has_hardsub` | INTEGER | NULL | 0 | هاردساب دارد |
| `has_sub` | INTEGER | NULL | 0 | زیرنویس دارد |
| `dual_audio` | INTEGER | NULL | 0 | دوصدایی |
| `uncut` | INTEGER | NULL | 0 | نسخه کامل/کات‌نشده |
| `has_1080` | INTEGER | NULL | 0 | ۱۰۸۰ موجود (فقط پرچم) |
| `audio_langs` | TEXT | NULL | None | زبان‌های صدا |
| `subtitle_langs` | TEXT | NULL | None | زبان‌های زیرنویس |
| `meta_json` | TEXT | NULL | None | متادیتای اضافی (از جمله `tmdb`) |
| `release_dates` | TEXT | NULL | None | تاریخ‌های انتشار |
| `site_published_at` | TEXT | NULL | None | زمان انتشار در منبع |
| `site_updated_note` | TEXT | NULL | None | یادداشت به‌روزرسانی سایت |
| `merge_confidence` | REAL | NULL | 1.0 | اطمینان ادغام |
| `completeness` | REAL | NULL | 0 | درصد کامل بودن (حداکثر حفظ می‌شود) |
| `first_seen` | TEXT | NULL | None | زمان اولین مشاهده |
| `updated_at` | TEXT | NULL | None | زمان آخرین به‌روزرسانی |
| `media_type` | TEXT | NULL | None | نوع رسانه/طبقه‌بندی |

ایندکس‌ها (۱۱): `idx_titles_imdb`, `idx_titles_tmdb`, `idx_titles_documentary`,
`idx_titles_age_status`, `idx_titles_norm_year`, `idx_titles_rating`, `idx_titles_type`,
`idx_titles_type_year`, `idx_titles_year`, `idx_titles_animation`, `idx_titles_anime`,
`idx_titles_iranian`, `idx_titles_dub` (۱۳ ایندکس؛ فهرست کامل در بخش پایانی).
ماژول: `store.py` (upsert/جست‌وجو/آمار)، `metadata.py` (پرچم‌ها). قواعد: هیچ‌گاه مقدار معتبر با
خالی بازنویسی نمی‌شود؛ `completeness` با max؛ رده دستی اولویت دارد؛ حذف والد فرزندان CASCADE را
فقط روی جدول‌های دارای FK دارد.

## 3. `sources`

هدف: یک ردیف برای هر صفحه منبع در هر سایت.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `site` | TEXT | NOTNULL | None | — |
| `title_id` | TEXT | NULL | None | — |
| `url` | TEXT | NOTNULL | None | — |
| `slug` | TEXT | NULL | None | — |
| `last_crawled` | TEXT | NULL | None | — |
| `etag` | TEXT | NULL | None | — |
| `last_modified` | TEXT | NULL | None | — |
| `parser_version` | TEXT | NULL | None | — |
| `item_status` | TEXT | NULL | None | — |

قید: `UNIQUE (site, url)`. FK: ندارد (رابطه منطقی با `titles.id`). ایندکس‌ها:
`idx_sources_slug`, `idx_sources_title (title_id, site)`, `idx_sources_url`. ماژول: `store.py`،
`runner.py`. قواعد: upsert بر اساس `(site, url)`؛ تغییر `title_id` با ادغام به‌روزرسانی می‌شود.

## 4. `versions`

هدف: نسخه‌های یک عنوان (صدا/فصل).

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_id` | TEXT | NOTNULL | None | — |
| `source_id` | TEXT | NULL | None | — |
| `audio` | TEXT | NOTNULL | None | — |
| `label_fa` | TEXT | NULL | None | — |
| `season` | INTEGER | NULL | None | — |
| `episodes_count` | INTEGER | NULL | None | — |
| `quality` | TEXT | NULL | None | — |
| `encoder` | TEXT | NULL | None | — |
| `avg_size` | TEXT | NULL | None | — |
| `airing` | INTEGER | NULL | 0 | — |
| `note` | TEXT | NULL | None | — |

قیدها: `CHECK (audio IN ('dubbed_dual','hardsub'))`، `UNIQUE (title_id, audio, season)`.
FK ندارد. ایندکس: `idx_versions_title (title_id, audio, season)`. ماژول: `store.py`، `media_state.version_identity`.
قواعد: یکتایی نسخه در ادغام حفظ می‌شود؛ کیفیت‌ها روی `links`اند.

## 5. `links`

هدف: لینک‌های دانلود هر نسخه/قسمت با کیفیت ۴۸۰/۷۲۰.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `version_id` | TEXT | NULL | None | — |
| `title_id` | TEXT | NOTNULL | None | — |
| `season` | INTEGER | NULL | None | — |
| `episode` | INTEGER | NULL | None | — |
| `quality` | INTEGER | NOTNULL | None | — |
| `url_raw` | TEXT | NOTNULL | None | — |
| `url_canonical` | TEXT | NULL | None | — |
| `resolved_url` | TEXT | NULL | None | — |
| `host` | TEXT | NULL | None | — |
| `host_scope` | TEXT | NULL | `'user_domain'` | — |
| `ext` | TEXT | NULL | None | — |
| `filename_norm` | TEXT | NULL | None | — |
| `size_bytes` | INTEGER | NULL | None | — |
| `status` | TEXT | NULL | `'unverified'` | — |
| `checked_at` | TEXT | NULL | None | — |

قید: `CHECK (quality IN (480,720))`. FK ندارد. ایندکس‌ها: `idx_links_title (title_id,status)`,
`idx_links_title_quality (title_id,quality)`, `idx_links_filename (filename_norm)`. ماژول: `store.py`,
`parsers`, `runner.py`. قواعد: ۱۰۸۰ در لینک ذخیره نمی‌شود (فقط `titles.has_1080`)؛ لینک‌های ناشناخته
با `status` مدیریت می‌شوند.

## 6. `assets`

هدف: پوستر، بنر و عکس افراد.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `kind` | TEXT | NOTNULL | None | — |
| `title_id` | TEXT | NULL | None | — |
| `person_id` | TEXT | NULL | None | — |
| `source_url` | TEXT | NULL | None | — |
| `file_path` | TEXT | NULL | None | — |
| `width` | INTEGER | NULL | None | — |
| `height` | INTEGER | NULL | None | — |
| `format` | TEXT | NULL | None | — |
| `bytes` | INTEGER | NULL | None | — |
| `sha256` | TEXT | NULL | None | — |
| `status` | TEXT | NULL | `'ok'` | — |
| `error` | TEXT | NULL | None | — |
| `error_kind` | TEXT | NULL | `''` | — |
| `updated_at` | TEXT | NULL | None | — |

قید: `CHECK (kind IN ('poster','banner','actor_photo'))`. FK ندارد. ایندکس: `idx_assets_title (title_id,kind)`.
ماژول: `media.py`, `store.py`, `runner.py`. قواعد: مسیر نسبی؛ فقط `status='ok'` با `file_path`
غیرخالی در `v_catalog`؛ شکست رسانه جایگزین ok را خراب نمی‌کند.

## 7. `trailers`

هدف: تریلر فشرده داخلی یا لینک خارجی.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_id` | TEXT | NULL | None | — |
| `source_page` | TEXT | NULL | None | — |
| `source_url` | TEXT | NULL | None | — |
| `kind` | TEXT | NULL | `'direct'` | — |
| `file_path` | TEXT | NULL | None | — |
| `duration_s` | REAL | NULL | None | — |
| `width` | INTEGER | NULL | None | — |
| `height` | INTEGER | NULL | None | — |
| `bytes_raw` | INTEGER | NULL | None | — |
| `bytes_compressed` | INTEGER | NULL | None | — |
| `crf` | INTEGER | NULL | None | — |
| `status` | TEXT | NULL | `'ok'` | — |
| `error` | TEXT | NULL | None | — |
| `error_kind` | TEXT | NULL | `''` | — |
| `updated_at` | TEXT | NULL | None | — |

FK ندارد. ایندکس: `idx_trailers_title_status (title_id,status)`. ماژول: `media.py`, `store.py`.
قواعد: `kind='direct'` پردازش/فشرده می‌شود؛ `youtube`/`aparat`/embed فقط `external_only` (بدون دانلود)؛
`status='none'` یعنی تریلری نیست؛ `file_path` نسبی.

## 8. `subtitles`

هدف: ارجاع زیرنویس‌ها.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_id` | TEXT | NULL | None | — |
| `source_id` | TEXT | NULL | None | — |
| `lang` | TEXT | NULL | `'fa'` | — |
| `url` | TEXT | NOTNULL | None | — |
| `local_path` | TEXT | NULL | None | — |

FK ندارد. ایندکس: `idx_subtitles_title (title_id)`. ماژول: `store.py`, `runner.py`. قواعد: دانلود SRT
فقط با `fetch_srt`؛ `local_path` اختیاری.

## 9. `people`

هدف: افراد (بازیگر/کارگردان/نویسنده) با یکتایی نام نرمال انگلیسی.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `name_en` | TEXT | NULL | None | — |
| `name_en_norm` | TEXT | NULL | None | — |
| `name_fa` | TEXT | NULL | None | — |
| `aliases` | TEXT | NULL | None | — |
| `photo_asset_id` | TEXT | NULL | None | — |
| `imdb_id` | TEXT | NULL | None | — |
| `tmdb_id` | TEXT | NULL | None | — |
| `updated_at` | TEXT | NULL | None | — |

قید: `UNIQUE (name_en_norm)`. FK ندارد. ماژول: `people.py`, `store.py`. قواعد: upsert بر اساس
`name_en_norm`؛ `photo_asset_id` به `assets.id` منطقی است.

## 10. `title_people`

هدف: رابطه چندبه‌چند عنوان و فرد با نقش.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `title_id` | TEXT | NOTNULL | None | pk1 |
| `person_id` | TEXT | NOTNULL | None | pk2 |
| `role_type` | TEXT | NOTNULL | None | pk3 |
| `character_name` | TEXT | NULL | None | — |
| `billing_order` | INTEGER | NULL | None | — |

قیدها: PK مرکب `(title_id, person_id, role_type)`؛ `CHECK (role_type IN ('actor','director','writer'))`.
FKها: `title_id → titles.id ON DELETE CASCADE`؛ `person_id → people.id ON DELETE CASCADE`.
ایندکس: `idx_title_people_person (person_id)`. ماژول: `people.py`, `store.py`.

## 11. `title_age_ratings` (اسکیمای ۵)

هدف: شواهد رده‌بندی سنی به‌ازای هر منبع/کشور (بدون حذف رکورد دستی).

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_id` | TEXT | NOTNULL | None | — |
| `raw_value` | TEXT | NOTNULL | `''` | — |
| `normalized` | TEXT | NOTNULL | `''` | — |
| `system` | TEXT | NOTNULL | `''` | — |
| `country` | TEXT | NOTNULL | `''` | — |
| `min_age` | INTEGER | NULL | None | — |
| `status` | TEXT | NOTNULL | `'unknown'` | — |
| `source_site` | TEXT | NOTNULL | `''` | — |
| `source_url` | TEXT | NOTNULL | `''` | — |
| `evidence` | TEXT | NOTNULL | `''` | — |
| `manual` | INTEGER | NOTNULL | 0 | — |
| `updated_at` | TEXT | NULL | None | — |

FK: `title_id → titles.id ON DELETE CASCADE`. ایندکس: `idx_age_ratings_title (title_id)`.
ماژول: `age_rating.py`, `store.py`. قواعد: رديابی منبع؛ رکورد دستی (`manual=1`) اولویت دارد؛
مقدار `unknown` داده معتبر را پاک نمی‌کند.

## 12. `content_warnings` (اسکیمای ۵)

هدف: شواهد هشدار محتوا به‌ازای دسته/منبع.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_id` | TEXT | NOTNULL | None | — |
| `category` | TEXT | NOTNULL | None | — |
| `status` | TEXT | NOTNULL | None | — |
| `severity` | TEXT | NOTNULL | `'unknown'` | — |
| `source_site` | TEXT | NOTNULL | `''` | — |
| `source_url` | TEXT | NOTNULL | `''` | — |
| `evidence` | TEXT | NOTNULL | `''` | — |
| `manual` | INTEGER | NOTNULL | 0 | — |
| `updated_at` | TEXT | NULL | None | — |

قیدها: `CHECK (status IN ('present','absent','unknown'))`؛
`CHECK (severity IN ('none','mild','moderate','severe','unknown'))`.
FK: `title_id → titles.id ON DELETE CASCADE`. ایندکس: `idx_warnings_title (title_id, category)`.
ماژول: `age_rating.py`, `store.py`. قواعد: `unknown` شاهد موجود را باطل نمی‌کند؛ تعارض حفظ و در
محاسبه مؤثر گزارش می‌شود.

## 13. `items_state`

هدف: صف پایدار کشف/کراول هر URL با lease و تلاش.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `site` | TEXT | NOTNULL | None | pk1 |
| `url` | TEXT | NOTNULL | None | pk2 |
| `kind` | TEXT | NULL | `'detail'` | — |
| `status` | TEXT | NULL | `'discovered'` | — |
| `reason` | TEXT | NULL | None | — |
| `attempts` | INTEGER | NULL | 0 | — |
| `lease_until` | TEXT | NULL | None | — |
| `updated_at` | TEXT | NULL | None | — |

قید: PK مرکب `(site, url)`. FK ندارد. ایندکس: `idx_items_state_status (site,status)`. ماژول:
`discovery.py`, `store.py`, `runner.py`, `pipeline.py`. قواعد: claim با lease؛ `parsed`/`failed`/
`duplicate` پس از پردازش؛ URL تکراری بی‌اثر است.

## 14. `errors`

هدف: ثبت خطاهای عملیاتی قابل بازبینی/تلاش مجدد.

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_id` | TEXT | NULL | None | — |
| `title_name` | TEXT | NULL | None | — |
| `stage` | TEXT | NOTNULL | None | — |
| `site` | TEXT | NULL | `''` | — |
| `url` | TEXT | NULL | `''` | — |
| `message` | TEXT | NULL | None | — |
| `attempts` | INTEGER | NULL | 1 | — |
| `kind` | TEXT | NULL | `'temporary'` | — |
| `status` | TEXT | NULL | `'open'` | — |
| `created_at` | TEXT | NULL | None | — |
| `updated_at` | TEXT | NULL | None | — |
| `last_attempt_at` | TEXT | NULL | None | — |

FK ندارد. ایندکس‌ها: `idx_errors_stage (stage)`, `idx_errors_status (status, kind, stage)`.
ماژول: `store.py` (`record_error`, `resolve_error`, `errors_list`), `runner.py`, `qa.py`.
قواعد: خطا با تلاش مجدد/حل، `status` را تغییر می‌دهد؛ `message` نباید داده حساس داشته باشد.

## 15. `review_queue`

هدف: صف بازبینی انسانی موارد مشکوک (تعارض هویت/ادغام/داده).

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `id` | TEXT | NULL (PK) | None | pk1 |
| `title_a` | TEXT | NULL | None | — |
| `title_b` | TEXT | NULL | None | — |
| `reason` | TEXT | NULL | None | — |
| `created_at` | TEXT | NULL | None | — |

FK ندارد. ماژول: `store.py` (`add_review`/خواندن). قواعد: فقط برنامه‌ریزی/بازبینی؛ در تولید فعلی ۰ ردیف.

## 16. `site_counters`

هدف: شمارنده تعداد آیتم هر بخش سایت (مثل `anime: 124` در manifest).

| ستون | نوع | Null | Default | PK |
|---|---|---|---|---|
| `site` | TEXT | NOTNULL | None | pk1 |
| `section` | TEXT | NOTNULL | None | pk2 |
| `count` | INTEGER | NULL | None | — |
| `checked_at` | TEXT | NULL | None | — |

قید: PK مرکب `(site, section)`. FK ندارد. ماژول: `store.py`, `discovery.py`. قواعد: فقط آمار؛
عدد `zard.anime=124` با اختلاف ۱۲۴ عنوانی ارتباطی ندارد.

## 17. جدول مجازی `titles_fts` و تریگرها

- `titles_fts` جدول مجازی FTS5 روی `title_fa`, `title_en`, `aka` (جزئیات SQL در `store.py`).
- تریگرها: `titles_ai` (AFTER INSERT)، `titles_au` (AFTER UPDATE با delete+insert)، `titles_ad`
  (AFTER DELETE). ماژول: `store.py`؛ قواعد: هر تغییر مستقیم `titles` باید از طریق SQLite انجام شود تا
  تریگرها اجرا شوند؛ rebuild در مهاجرت/آسیب دیدن FTS ممکن است.

## 18. نمای `v_catalog`

ستون‌های محاسبه‌شده: `id, type, is_animation, animation_kind, title_fa, title_en, year, status,
has_dub, has_hardsub, dual_audio, has_1080, imdb_rating, countries, genres, poster_path, banner_path,
trailer_path, qualities, has_poster, has_banner, has_trailer, no_trailer, is_complete`.
- `poster_path`/`banner_path`/`trailer_path`: اولین مسیر غیرخالی با `status='ok'` (پوستر/بنر/تریلر).
- `qualities`: `group_concat(DISTINCT l.quality)` از `links`.
- `is_complete`: نیازمند `title_en_norm` غیرخالی، `year`، خلاصه، امتیاز IMDb>0، ژانر و کشور غیرخالی،
  پوستر ok، بنر ok و (تریلر ok یا `status='none'`).
- ماژول: خواندن در گزارش/خروجی؛ `Rust catalog`/UI ممکن است از آن استفاده کند (`NOT VERIFIED` در بیلد).

## 19. فهرست کامل ایندکس‌ها (۲۹ ایندکس)

`idx_age_ratings_title`, `idx_assets_title`, `idx_errors_stage`, `idx_errors_status`,
`idx_items_state_status`, `idx_links_filename`, `idx_links_title`, `idx_links_title_quality`,
`idx_sources_slug`, `idx_sources_title`, `idx_sources_url`, `idx_subtitles_title`,
`idx_title_people_person`, `idx_titles_age_status`, `idx_titles_animation`, `idx_titles_anime`,
`idx_titles_documentary`, `idx_titles_dub`, `idx_titles_imdb`, `idx_titles_iranian`,
`idx_titles_norm_year`, `idx_titles_rating`, `idx_titles_tmdb`, `idx_titles_type`,
`idx_titles_type_year`, `idx_titles_year`, `idx_trailers_title_status`, `idx_versions_title`,
`idx_warnings_title` (۲۹ مورد؛ شمارش دقیق از `sqlite_master`).

## 20. قواعد عمومی خواندن/به‌روزرسانی

- فقط `store.py` و ماژول‌های runner/media/metadata از طریق Store می‌نویسند؛ ممیزی‌ها فقط می‌خوانند.
- `titles`: upsert با حفظ مقدار معتبر موجود، اجتماع لیست‌ها، max پرچم‌ها/`completeness`.
- `sources/versions/links/assets/trailers/subtitles`: upsert کلید منطقی/یکتا؛ حذف خودکار در ادغام
  با `merge_titles` کنترل می‌شود.
- `title_age_ratings`/`content_warnings`: شاهد هر منبع؛ ردیف دستی هرگز با داده خودکار بازنویسی نمی‌شود.
- `links.quality` فقط ۴۸۰/۷۲۰؛ `versions.audio` فقط `dubbed_dual`/`hardsub`.
- مقادیر عددی نامعتبر در `Store._clean_payload` حذف/رد می‌شوند و امتیاز TMDB هرگز جای `imdb_rating` نمی‌نشیند.
