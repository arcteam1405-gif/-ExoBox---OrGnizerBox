# تست‌های رگرسیون و نگاشت به باگ‌ها

شناسه‌ها به شکل `<فایل>::<تابع>` هستند. همه تست‌های زیر در اجرای فاز ۴
(`python -m pytest catalog_scraper/tests -q` → `216 passed in 24.76s`) پاس شده‌اند، مگر جایی که
«اجرا نشده» ذکر شده باشد.

## نگاشت باگ → تست

| باگ | تست(های) اصلی | فایل | نتیجه فعلی |
|---|---|---|---|
| EXO-BUG-0001 | `test_detail_basics`, `test_cast_dedupe`, `test_gateway_quality_mapping_and_1080_flag`, `test_zard_dexter_links_split_by_audio_and_season` | `test_zard_parse.py`, `test_phase1_regressions.py` | پاس (`VERIFIED`) |
| EXO-BUG-0002 | `test_non_documentary_page_is_not_marked_documentary`, `test_documentary_genre_marks_documentary`, `test_documentary_archive_url_marks_documentary`, `test_site_satisfaction_score_is_not_imdb_rating`, `test_explicit_imdb_label_is_accepted`, `test_out_of_range_imdb_value_is_rejected`, `test_non_title_page_is_rejected` | `test_phase1_hexdl_plugin.py` | پاس (`VERIFIED`) |
| EXO-BUG-0003 | `test_stats_reconcile_distinct_titles_and_sources`, `test_duplicate_source_associations_are_counted_as_rows_not_titles`, `test_orphan_source_is_reported_and_excluded_from_distinct_title_counts`, `test_stats_empty_database`, `test_stats_one_title_one_source` | `test_phase1_stats.py`, `test_phase1_regressions.py` | پاس (`VERIFIED`) |
| EXO-BUG-0004 | `test_http_200_cloudflare_challenge_raises_blocked`, `test_http_200_anubis_challenge_raises_blocked`, `test_http_200_cloudflare_challenge_is_not_accepted_as_content`, `test_http_200_anubis_challenge_is_not_accepted_as_content`, `test_http_403_challenge_page_is_blocked`, `test_http_451_is_geo_blocked_immediately` | `test_phase1_regressions.py`, `test_phase1_source_failures.py` | پاس (`VERIFIED`) |
| EXO-BUG-0005 | `test_migrates_v3_database_and_preserves_data`, `test_migrates_v4_database_and_preserves_data`, `test_newer_unsupported_schema_is_rejected_without_changes`, `test_failed_migration_rolls_back_and_can_retry` | `test_phase1_migration.py` | پاس (`VERIFIED`) |
| EXO-BUG-0006 | `test_f2m_parser_rating_requires_imdb_context`, `test_legacy_parser_ignores_generic_rating_classes` | `test_phase1_regressions.py` | پاس (`VERIFIED`) |
| EXO-BUG-0007 | `test_zard_nav_keyword_does_not_mark_documentary`, `test_plugin_documentary_uses_genres_not_page_text`, `test_site_menu_words_do_not_mark_title_as_animation` | `test_phase1_regressions.py`, `test_metadata_animation.py` | پاس (`VERIFIED`) |
| EXO-BUG-0008 | `test_invalid_numeric_fields_are_rejected_on_insert`, `test_invalid_refresh_never_replaces_valid_rating`, `test_valid_rating_boundaries_are_kept` | `test_phase2_metadata_quality.py` | پاس (`VERIFIED`) |
| EXO-BUG-0009 | `test_tmdb_score_is_not_mapped_to_imdb_rating` | `test_phase2_metadata_quality.py` | پاس (`VERIFIED`) |
| EXO-BUG-0010 | `test_empty_refresh_does_not_overwrite_and_repeat_is_stable`, `test_html_fragments_invalid_imdb_year_and_duplicates`, `test_title_refresh_queues_trailer_without_marking_ok` | `test_phase2_regressions.py` | پاس (`VERIFIED`) |
| EXO-BUG-0011 | `test_tiny_placeholder_image_is_rejected`, `test_invalid_artwork_is_rejected` | `test_phase2_metadata_quality.py`, `test_phase2_regressions.py` | پاس (`VERIFIED`) |
| EXO-BUG-0012 | `test_native_compress_keeps_720p_and_lowers_bitrate`, `test_native_fetch_trailer_keeps_720p_and_reduces_size`, `test_fetch_trailer_retry_keeps_resolution` | `test_phase2_native_media.py` | پاس (`VERIFIED` بومی) |
| EXO-BUG-0013 | `test_idempotent_ingestion_three_runs_with_updates_and_rollback` (در `test_phase3_extended.py`) | `test_phase3_extended.py` | پاس (`VERIFIED`) |
| EXO-BUG-0014 | `test_duplicate_audit_is_read_only_and_classifies_pairs` (و ممیزی واقعی تولید) | `test_phase3_regressions.py` | پاس (`VERIFIED`) |
| EXO-BUG-0015 | `test_media_states_version_identity_and_download_guards`, `test_locked_download_skips_valid_and_is_safe_on_failure`, `test_native_persistent_lock_blocks_replacement_until_release` | `test_phase3_regressions.py`, `test_phase2_native_media.py` | پاس (`VERIFIED`) |
| EXO-BUG-0016 (باز) | — (نیازمند تصمیم/اجرا روی کپی) | — | `OPEN/BLOCKED` |
| EXO-BUG-0017 (باز) | — | — | `OPEN` |
| EXO-BUG-0018 (باز) | `test_documentary_repair_dry_run_apply_backup_and_repeat`, `test_rating_repair_dry_run_apply_backup_and_repeat` (فقط صحت ابزار/اجرای ایزوله) | `test_phase1_repair_scripts.py` | ابزار `VERIFIED`؛ داده تولید اصلاح نشده (`OPEN/PLANNED`) |
| EXO-BUG-0019 (باز) | `test_audit_reports_consistency_problems_without_modifying_anything` و ممیزی تولید | `test_phase2_media_audit.py` | پاس؛ یافته‌های تولید `OPEN` |
| EXO-BUG-0020 (باز، امنیتی) | — | — | `OPEN` |
| EXO-BUG-0021 (باز) | — | — | `BLOCKED` |

## مجموعه‌های تست بر اساس فاز

### فاز ۱ (`test_phase1_*.py`) — ۴۱ تست
- `test_phase1_hexdl_plugin.py` (۹): مستند/IMDb/صفحه غیرعنوان در افزونه.
- `test_phase1_migration.py` (۴): مهاجرت v3/v4، رد نسخه جدیدتر، rollback.
- `test_phase1_regressions.py` (۱۰): آمار، Zard، مستند/ژانر، HTTP چالش‌ها، IMDb.
- `test_phase1_repair_scripts.py` (۲): dry-run/apply/backup/repeat.
- `test_phase1_source_failures.py` (۱۰): 200 معتبر/خالی/خراب، 4xx/403/451، retry محدود، timeout.
- `test_phase1_stats.py` (۶): آمار خالی/یک/چند منبع/یتیم/تکرار.

### فاز ۲ (`test_phase2_*.py`) — ۵۹ تست
- `test_phase2_metadata_quality.py` (۵): عدد نامعتبر، حفظ امتیاز معتبر، مرزها، TMDB، placeholder.
- `test_phase2_media_audit.py` (۵): ممیزی غیرمخرب/CLI/JSON/DB گمشده/ردیف‌های Store.
- `test_phase2_native_media.py` (۱۲): ویدیو واقعی/جعلی، تریلر معتبر/نامعتبر/طولانی، حفظ تریلر معتبر،
  پاک‌سازی موقت، ۷۲۰p و بیت‌ریت، retry، قفل دائمی/موقت.
- `test_phase2_regressions.py` (۳۵): رده‌های فیلم/سریال/فارسی/همه نظام‌ها/تعارض/دستی، هشدارها،
  رفرش خالی/تکرارپذیر، HTML نامعتبر، عدم اتصال سال اشتباه، رسانه/کش/قفل/اتمیک، اعتبارسنجی ویدیو،
  تریلر.
- `test_phase2_e2e.py` (۱) و `test_phase2_integration_dataset.py` (۱): E2E و مجموعه کنترل‌شده.

### فاز ۳ (`test_phase3_*.py`) — ۲۰ تست
- `test_phase3_regressions.py` (۱۱): هویت/remake/ID متعارض، persist اتمیک/rollback، ادغام dry-run،
  ممیزی تکراری فقط‌خواندنی، جست‌وجو/نرمال‌سازی/صفحه‌بندی، حالت‌های رسانه/قفل، redaction/خطا،
  451 فقط منبع، rate limit/خطای دائم.
- `test_phase3_extended.py` (۷): idempotency/completeness، جست‌وجوی پیشرفته/فیلترها، خروجی/گزارش،
  لاگ ساخت‌یافته، ذخیره‌سازی/خطاهای رسانه، هویت/ادغام تکمیلی.
- `test_phase3_e2e.py` (۱): E2E ۳۰ مرحله‌ای.
- `test_phase3_mission_scenario.py` (۱): ۳۲ مرحله با ffmpeg واقعی.

### تست‌های پایه/حوزه‌ای (قبل از فازها)
`test_auth.py`, `test_f2m_parse.py`, `test_guard.py`, `test_merge_catalog.py`,
`test_metadata_animation.py`, `test_parallel.py`, `test_plugins.py`, `test_store.py`,
`test_utils_match.py`, `test_zard_parse.py` (جمع ۵۳ تابع).

## وضعیت تاریخی اجرای اولیه (پیش از بازیابی Windows)

- Rust: `src-tauri/src/backend_tests.rs` و تست‌های ماژول‌ها — `BLOCKED` (نبود cargo/rustc).
- UI/مرورگر/E2E واقعی — `NOT VERIFIED`.
- تست زنده منابع/TMDB — `NOT VERIFIED`.
- تست‌های بومی در محیط بدون ffmpeg/ویندوز skip می‌شوند؛ در رایانه اصلی اجرا شدند.

## دستورهای اجرا

```bash
python -m pytest catalog_scraper/tests -q
python -m pytest catalog_scraper/tests/test_phase3_regressions.py -q
python -m pytest catalog_scraper/tests/test_phase2_native_media.py -q
```


## رگرسیون‌های نسخهٔ 1.1.7

[آزمون‌های بازیابی پایتون](../../catalog_scraper/tests/test_recovery.py) برای EXO-BUG-0020، 0022 تا 0024 و 0029
در [اجرای نهایی](final_python.log) ثبت شدند. آزمون‌های EXO-BUG-0025 تا 0028 در
[backend_tests.rs](../../src-tauri/src/backend_tests.rs) و [catalog.rs](../../src-tauri/src/commands/catalog.rs)
قرار دارند. [خروجی Rust](rust_after.log) نتیجهٔ هر تابع را نشان می‌دهد. ورودی، انتظار و مقایسهٔ قبل و بعد در
[ثبت باگ‌ها](BUG_REGISTER.md) آمده‌اند.
