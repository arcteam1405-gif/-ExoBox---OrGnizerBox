//! تست‌های یکپارچه رزرو انتقال، تشخیص تکراری با هش و FFprobe واقعی با کش.

use std::path::{Path, PathBuf};

use sqlx::{Row, SqlitePool};

use crate::commands::{drives, media, mover, probe_cache, scanner, trailer_opt, video_role};
use crate::db;
use crate::models::{MediaItem, MediaType, SeasonInfo};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "cinematec-xfer-test-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&path).expect("ساخت پوشه موقت");
        Self(path)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn make_video(path: &Path, secs: u32) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("پوشه ویدئو");
    }
    let ffmpeg = trailer_opt::resolve_tool("ffmpeg").expect("ffmpeg در PATH موجود است");
    let status = std::process::Command::new(ffmpeg)
        .args([
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            &format!("color=c=black:s=160x120:r=1:d={secs}"),
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-preset",
            "ultrafast",
            "-movflags",
            "+faststart",
        ])
        .arg(path)
        .status()
        .expect("اجرای ffmpeg");
    assert!(status.success(), "ساخت ویدئوی آزمایشی ناموفق بود");
}

// ---------------------------------------------------------------------------
// مرحله ۳ — رزرو واقعی پیش از انتقال
// ---------------------------------------------------------------------------

#[tokio::test]
async fn reservation_rejects_second_real_transfer_before_any_write() {
    const GIB: u64 = 1_073_741_824;
    let dir = TempDir::new("reserve-real");
    let pool = db::init(dir.path()).await.unwrap();
    let drive_root = dir.path().join("archive");
    std::fs::create_dir_all(&drive_root).unwrap();
    sqlx::query(
        "INSERT INTO storage_drives (id, name, root_path, capacity_bytes, used_bytes, created_at)
         VALUES ('d1', 'Archive', ?, ?, 0, 1)",
    )
    .bind(drive_root.to_string_lossy().to_string())
    .bind(100 * GIB as i64)
    .execute(&pool)
    .await
    .unwrap();

    let payload = vec![7u8; 64 * 1024];
    for i in 1..=2u32 {
        let src = dir.path().join(format!("incoming-{i}"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("movie.mkv"), &payload).unwrap();
        let item = MediaItem {
            id: format!("m{i}"),
            media_type: MediaType::Movie,
            title: format!("Movie {i}"),
            source_path: Some(src.to_string_lossy().to_string()),
            ..Default::default()
        };
        media::persist_library(&pool, &[item]).await.unwrap();
    }

    let volume_key = drives::volume_key_for(&drive_root);
    // سقف مصنوعی: 5 GiB + 128 KiB آزاد (حاشیه امن 5 GiB + دو فایل 64 KiB).
    let free = 5 * GIB + 128 * 1024;
    let capacity = 100 * GIB;
    *drives::TEST_VOLUME_SPACE_OVERRIDE.lock().unwrap() = Some((capacity, free));

    // یک رزرو فعال دیگر (عملیات در جریان) ۶۴ KiB از ظرفیت را گرفته است.
    let other = drives::reserve_job_inner(
        &pool, "other", "d1", &volume_key, 64 * 1024, capacity, free, free,
    )
    .await
    .expect("رزرو عملیات دیگر");

    let (first, second) = tokio::join!(
        mover::move_media_to_drive_inner(
            &pool, None, None, "m1", "d1", false, None, Some(true)
        ),
        mover::move_media_to_drive_inner(
            &pool, None, None, "m2", "d1", false, None, Some(true)
        ),
    );
    *drives::TEST_VOLUME_SPACE_OVERRIDE.lock().unwrap() = None;

    let ok_count = usize::from(first.is_ok()) + usize::from(second.is_ok());
    assert_eq!(ok_count, 1, "فقط یک انتقال باید مجاز شود: {first:?} / {second:?}");
    let (failed_id, failed_title) = if first.is_ok() {
        ("m2", "Movie 2")
    } else {
        ("m1", "Movie 1")
    };
    let error = if first.is_ok() { second.err() } else { first.err() };
    let error = error.expect("انتقال ردشده باید خطا بدهد");
    assert!(error.contains("فضای قابل تخصیص"), "پیام رزرو: {error}");

    // عملیات ردشده هیچ فایلی (حتی یک بایت) ننوشته است.
    let rejected_dest = drive_root
        .join("فیلم سینمایی")
        .join("سایر کشورها")
        .join(failed_title);
    let written: Vec<_> = jwalk::WalkDir::new(&rejected_dest)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .collect();
    assert!(written.is_empty(), "عملیات ردشده نباید فایلی بنویسد: {written:?}");

    // عملیات موفق فایل سالم نوشته و Job آن completed و رزروش consumed شده است.
    let success_title = if failed_id == "m2" { "Movie 1" } else { "Movie 2" };
    let ok_dest = drive_root
        .join("فیلم سینمایی")
        .join("سایر کشورها")
        .join(success_title);
    assert_eq!(std::fs::read(ok_dest.join("movie.mkv")).unwrap(), payload);

    let job_rows = sqlx::query("SELECT media_id, state FROM storage_jobs ORDER BY created_at")
        .fetch_all(&pool)
        .await
        .unwrap();
    let mut states: Vec<(String, String)> = job_rows
        .iter()
        .map(|row| {
            (
                row.try_get::<String, _>("media_id").unwrap_or_default(),
                row.try_get::<String, _>("state").unwrap_or_default(),
            )
        })
        .collect();
    states.sort();
    assert_eq!(
        states,
        vec![
            ("m1".to_string(), if failed_id == "m1" { "failed".into() } else { "completed".into() }),
            ("m2".to_string(), if failed_id == "m2" { "failed".into() } else { "completed".into() }),
            ("other".to_string(), "queued".to_string()),
        ]
        .into_iter()
        .filter(|(m, s)| m == "other" || s == "completed")
        .collect::<Vec<_>>()
    );
    let consumed: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM storage_reservations WHERE state = 'consumed' AND media_id <> 'other'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(consumed, 1, "فقط رزرو انتقال موفق مصرف شود");
    let other_state: String = sqlx::query_scalar(
        "SELECT state FROM storage_reservations WHERE job_id = ? AND media_id = 'other'",
    )
    .bind(&other)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(other_state, "reserved");
}

// ---------------------------------------------------------------------------
// مرحله ۷ — تشخیص تکراری با محتوا
// ---------------------------------------------------------------------------

#[tokio::test]
async fn add_new_episodes_compares_hash_for_same_name_and_size() {
    let dir = TempDir::new("dup-hash");
    let root = dir.path();
    let drive_root = root.join("archive");
    let series_dir = drive_root.join("Series").join("Show");
    let dest_season = series_dir.join("Season 01");
    std::fs::create_dir_all(&dest_season).unwrap();
    let pool = db::init(&root.join("db")).await.unwrap();

    sqlx::query(
        "INSERT INTO storage_drives (id, name, root_path, capacity_bytes, used_bytes, created_at)
         VALUES ('d1', 'Archive', ?, ?, 0, 1)",
    )
    .bind(drive_root.to_string_lossy().to_string())
    .bind(2_000_000_000_000i64)
    .execute(&pool)
    .await
    .unwrap();

    // 01.mp4 در مقصد: محتوای AAAA (۴ بایت)
    std::fs::write(dest_season.join("01.mp4"), b"AAAA").unwrap();
    // 03.mp4 در مقصد: محتوای یکسان با ورودی
    std::fs::write(dest_season.join("03.mp4"), b"same-content").unwrap();

    let item = MediaItem {
        id: "series-dup".to_string(),
        media_type: MediaType::Series,
        title: "Show".to_string(),
        target_folder_path: Some(series_dir.to_string_lossy().to_string()),
        drive_id: Some("d1".to_string()),
        organization_status: Some("moved".to_string()),
        seasons: vec![SeasonInfo {
            season_number: 1,
            episode_count: 2,
            folder_name: Some("Season 01".to_string()),
            folder_path: Some(dest_season.to_string_lossy().to_string()),
            episode_files: Some(vec!["01.mp4".to_string(), "03.mp4".to_string()]),
        }],
        seasons_count: Some(1),
        episodes_count: Some(2),
        ..Default::default()
    };
    media::persist_library(&pool, &[item]).await.unwrap();

    // ورودی: 01.mp4 با همان نام و اندازه (۴ بایت) اما محتوای BBBB، 02.mp4 تازه، 03.mp4 یکسان
    let input = root.join("incoming").join("Show");
    let input_season = input.join("Season 01");
    std::fs::create_dir_all(&input_season).unwrap();
    std::fs::write(input_season.join("01.mp4"), b"BBBB").unwrap();
    std::fs::write(input_season.join("02.mp4"), b"new-episode").unwrap();
    std::fs::write(input_season.join("03.mp4"), b"same-content").unwrap();

    let result = mover::add_new_episodes_inner(&pool, "series-dup", "d1", &input, true, true, None)
        .await
        .unwrap();

    assert_eq!(result.added_files, vec!["Season 01/02.mp4".to_string()]);
    assert_eq!(result.skipped_existing, 1, "03.mp4 یکسان باید skip شود");
    assert_eq!(result.conflicts.len(), 1, "01.mp4 متفاوت باید تعارض شود");
    assert!(result.conflicts[0].contains("محتوای متفاوت"));
    assert!(!result.ok);

    // فایل همنام هم‌اندازه اصلاً بازنویسی نشده و نسخه ورودی حفظ شده است.
    assert_eq!(std::fs::read(dest_season.join("01.mp4")).unwrap(), b"AAAA");
    assert_eq!(std::fs::read(input_season.join("01.mp4")).unwrap(), b"BBBB");
    assert_eq!(std::fs::read(dest_season.join("02.mp4")).unwrap(), b"new-episode");
    assert!(!dest_season.join("04.mp4").exists());

    // رزرو و Job ثبت و تکمیل شده است. موتور انتقال پس از موفقیت رزرو را released می‌کند
    // (قرارداد موتور؛ رزرو دیگر در ظرفیت رزروشده شمرده نمی‌شود).
    let finalized: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM storage_reservations WHERE media_id = 'series-dup' AND state = 'released'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(finalized, 1);
    let still_reserved: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM storage_reservations WHERE media_id = 'series-dup' AND state = 'reserved'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(still_reserved, 0, "رزرو نباید پس از پایان کار باز بماند");
}

// ---------------------------------------------------------------------------
// مرحله ۸ — FFprobe واقعی، کش پایدار و نقش تریلر
// ---------------------------------------------------------------------------

#[tokio::test]
async fn real_ffprobe_blocks_six_minute_trailer_and_caches_results() {
    let dir = TempDir::new("probe-trailer");
    let pool = db::init(dir.path()).await.unwrap();
    let show = dir.path().join("Show");
    let season = show.join("Season 01");
    std::fs::create_dir_all(&season).unwrap();
    make_video(&season.join("01.mp4"), 2);
    make_video(&season.join("02.mp4"), 2);
    // فایل ۶ دقیقه‌ای (۳۶۰ ثانیه) با نام trailer.mp4
    make_video(&season.join("trailer.mp4"), 360);

    probe_cache::reset_ffprobe_execution_count();
    let first = scanner::scan_folder_cached(&show, &pool).await.expect("اسکن اول");
    let runs_first = probe_cache::ffprobe_execution_count();
    assert_eq!(runs_first, 3, "اسکن اول برای هر ۳ فایل یک Probe اجرا می‌کند");

    let trailer_entry = first
        .files
        .iter()
        .find(|f| f.file_name == "trailer.mp4")
        .expect("فایل trailer.mp4 در نتیجه اسکن");
    assert_ne!(
        trailer_entry.role,
        video_role::VideoRole::Trailer.as_str(),
        "فایل ۶ دقیقه‌ای نباید خودکار تریلر شود"
    );
    assert!(trailer_entry.needs_review);
    assert!(trailer_entry.role_reasons.iter().any(|r| r.contains("مدت")));
    assert!(
        !first.trailer_files.iter().any(|name| name.contains("trailer.mp4")),
        "تریلر ۶ دقیقه‌ای نباید در فهرست تریلرها باشد"
    );
    assert_eq!(first.episodes_count, Some(2), "فقط دو قسمت واقعی");

    // اسکن مجدد بدون تغییر: هیچ اجرای تازه FFprobe.
    let second = scanner::scan_folder_cached(&show, &pool).await.expect("اسکن دوم");
    let runs_second = probe_cache::ffprobe_execution_count();
    assert_eq!(runs_second, runs_first, "اسکن دوم باید از کش بخواند");
    assert_eq!(second.trailer_files, first.trailer_files);
    let cached_rows = probe_cache::cache_row_count(&pool).await.unwrap();
    assert_eq!(cached_rows, 3, "سه ردیف کش Probe ذخیره شده است");

    // حالا تریلر واقعی ۹۰ ثانیه‌ای جای فایل قبلی قرار می‌گیرد.
    let trailer_path = season.join("trailer.mp4");
    std::fs::remove_file(&trailer_path).unwrap();
    make_video(&trailer_path, 90);
    let third = scanner::scan_folder_cached(&show, &pool).await.expect("اسکن سوم");
    let runs_third = probe_cache::ffprobe_execution_count();
    assert_eq!(runs_third, runs_first + 1, "فقط فایل تغییرکرده Probe شود");
    assert!(
        third.trailer_files.iter().any(|name| name.ends_with("trailer.mp4")),
        "تریلر ۹۰ ثانیه‌ای باید تریلر شناخته شود: {:?}",
        third.files.iter().map(|f| (f.file_name.clone(), f.role.clone())).collect::<Vec<_>>()
    );

    // اطلاعات کامل Probe ذخیره و از کش خوانده می‌شود.
    let (info, from_cache) = probe_cache::probe_cached(&pool, &trailer_path).await.unwrap();
    assert!(from_cache, "فایل بدون تغییر باید از کش بیاید");
    assert!(info.duration_secs.unwrap_or(0.0) >= 88.0 && info.duration_secs.unwrap_or(0.0) <= 92.0);
    assert_eq!(info.width, Some(160));
    assert_eq!(info.height, Some(120));
    assert_eq!(info.video_codec.as_deref(), Some("h264"));
    assert!(info.has_video_stream);
    assert!(info.container.is_some());
    assert!(info.file_size > 0);

    // ذخیره در DB، بازخوانی و مسیر پخش: تریلر معتبر انتخاب می‌شود.
    let mut item = MediaItem {
        id: "movie-probe".to_string(),
        media_type: MediaType::Movie,
        title: "Show".to_string(),
        target_folder_path: Some(show.to_string_lossy().to_string()),
        ..Default::default()
    };
    item.media_files = Some(crate::models::MediaFileMeta {
        primary_file_name: Some("01.mp4".to_string()),
        trailer_path: Some(trailer_path.to_string_lossy().to_string()),
        ..Default::default()
    });
    media::persist_library(&pool, &[item]).await.unwrap();
    let loaded = media::load_item(&pool, "movie-probe").await.unwrap();
    let sources = crate::commands::playback::collect_sources(&loaded);
    assert_eq!(
        sources.trailer_path.as_deref(),
        Some(trailer_path.to_string_lossy().as_ref())
    );
    assert!(!sources.trailer_blocked);
    assert!(sources.movie_path.is_some());

    // اسکن چهارم: هیچ اجرای تازه‌ای.
    let _ = scanner::scan_folder_cached(&show, &pool).await.unwrap();
    assert_eq!(probe_cache::ffprobe_execution_count(), runs_third);
}

#[tokio::test]
async fn movie_with_valid_probe_roles_and_db_roundtrip() {
    let dir = TempDir::new("probe-movie");
    let pool = db::init(dir.path()).await.unwrap();
    let movie_dir = dir.path().join("Movie (2024)");
    std::fs::create_dir_all(&movie_dir).unwrap();
    make_video(&movie_dir.join("Movie (2024).mp4"), 360);
    make_video(&movie_dir.join("trailer.mp4"), 90);

    probe_cache::reset_ffprobe_execution_count();
    let scan = scanner::scan_folder_cached(&movie_dir, &pool).await.unwrap();
    assert_eq!(probe_cache::ffprobe_execution_count(), 2);
    assert_eq!(scan.kind, "movie_file");
    assert_eq!(scan.primary_file_name, "Movie (2024).mp4");
    let trailer = scan.files.iter().find(|f| f.file_name == "trailer.mp4").unwrap();
    assert_eq!(trailer.role, video_role::VideoRole::Trailer.as_str());
    assert!(!trailer.needs_review);
    assert_eq!(scan.trailer_files, vec!["trailer.mp4".to_string()]);

    // اسکن دوم از کش: صفر اجرای تازه.
    let again = scanner::scan_folder_cached(&movie_dir, &pool).await.unwrap();
    assert_eq!(probe_cache::ffprobe_execution_count(), 2);
    assert_eq!(again.primary_file_name, "Movie (2024).mp4");
}
