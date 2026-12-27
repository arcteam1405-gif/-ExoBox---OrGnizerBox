//! آزمایش‌های اجباری موتور صف انتقال روی فایل‌های ساختگی و پوشه موقت.
//!
//! هر آزمایش خط `METRIC` را چاپ می‌کند: اندازه، SHA-256، زمان، سرعت متوسط،
//! حافظه (VmHWM)، تعداد موفق/ناموفق، وضعیت مبدأ و مقصد.
//! اجرا: `cargo test -- --nocapture --test-threads=1`

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;
use transfer_engine::{
    validate_destination, EnqueueManifestRequest, EnqueueRequest, EngineConfig, FaultMode,
    FinalizeContext, FinalizeResult, ManifestEntry, TransferEngine,
};

// ---------------------------------------------------------------------------
// ابزار آزمایش
// ---------------------------------------------------------------------------

static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = DIR_COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "exobox-transfer-test-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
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

async fn pool_connect(path: &Path) -> SqlitePool {
    {
        let path = path.to_path_buf();
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(10));
        SqlitePoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(15))
            .connect_with(options)
            .await
            .expect("اتصال SQLite")
    }
}

async fn new_engine(tag: &str, config: EngineConfig) -> (TempDir, TransferEngine) {
    let dir = TempDir::new(tag);
    let pool = pool_connect(&dir.path().join("test.db")).await;
    let engine = TransferEngine::new(pool, config);
    engine.recover().await.expect("recover");
    (dir, engine)
}

/// ثبت‌کننده پیش‌فرض آزمایش: فقط موفق است و پیام می‌دهد.
fn ok_finalizer() -> transfer_engine::FinalizeFn {
    Arc::new(|ctx: FinalizeContext| {
        Box::pin(async move {
            Ok(FinalizeResult {
                message: format!("ثبت نهایی آزمایشی برای {}", ctx.title),
                warnings: Vec::new(),
            })
        })
    })
}

#[derive(Clone)]
struct TestFinalizer {
    calls: Arc<Mutex<Vec<String>>>,
    fail_remaining: Arc<Mutex<u32>>,
}

impl TestFinalizer {
    fn new() -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
            fail_remaining: Arc::new(Mutex::new(0)),
        }
    }
    fn fail_times(&self, times: u32) {
        *self.fail_remaining.lock().unwrap() = times;
    }
    fn into_fn(self) -> transfer_engine::FinalizeFn {
        let calls = self.calls.clone();
        let fail_remaining = self.fail_remaining.clone();
        Arc::new(move |ctx: FinalizeContext| {
            let calls = calls.clone();
            let fail_remaining = fail_remaining.clone();
            Box::pin(async move {
                calls.lock().unwrap().push(ctx.job_id.clone());
                let mut remaining = fail_remaining.lock().unwrap();
                if *remaining > 0 {
                    *remaining -= 1;
                    return Err("شبیه‌سازی شکست ثبت نهایی در پایگاه‌داده".to_string());
                }
                Ok(FinalizeResult {
                    message: format!("ثبت نهایی موفق برای {}", ctx.title),
                    warnings: Vec::new(),
                })
            })
        })
    }
}

fn make_file(path: &Path, size: usize, seed: u8) -> String {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let mut data = vec![0u8; size];
    let mut x = seed as u64 + 1;
    for (index, byte) in data.iter_mut().enumerate() {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(index as u64 + 1);
        *byte = (x >> 33) as u8;
    }
    std::fs::write(path, &data).unwrap();
    sha256_bytes(&data)
}

fn sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    format!("{:x}", hasher.finalize())
}

fn sha256_file(path: &Path) -> String {
    let data = std::fs::read(path).unwrap();
    sha256_bytes(&data)
}

fn proc_mem_kb() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let num: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
            return num.parse().unwrap_or(0);
        }
    }
    0
}

#[allow(clippy::too_many_arguments)]
fn print_metric(
    test: &str,
    file_bytes: u64,
    sha: &str,
    elapsed: Duration,
    ok: u64,
    failed: u64,
    source_state: &str,
    dest_state: &str,
) {
    let secs = elapsed.as_secs_f64().max(0.000_001);
    let speed = file_bytes as f64 / secs;
    println!(
        "METRIC test={test} file_bytes={file_bytes} sha256={sha} duration_ms={} speed_bps={:.0} proc_vmhwm_kb={} ok={ok} failed={failed} source={source_state} dest={dest_state}",
        elapsed.as_millis(),
        speed,
        proc_mem_kb()
    );
}

fn request(
    source: &Path,
    destination: &Path,
    allowed: &Path,
    media_id: &str,
    mode: &str,
    disk_key: &str,
) -> EnqueueRequest {
    EnqueueRequest {
        media_id: media_id.to_string(),
        title: format!("آزمایش {media_id}"),
        drive_id: format!("drive-{disk_key}"),
        source_path: source.to_string_lossy().to_string(),
        destination_root: destination.to_string_lossy().to_string(),
        allowed_root: allowed.to_string_lossy().to_string(),
        volume_key: format!("vol-{disk_key}"),
        disk_key: disk_key.to_string(),
        source_disk_key: format!("src-{disk_key}"),
        mode: mode.to_string(),
        priority: 0,
        source_volume_id: String::new(),
        destination_volume_id: String::new(),
    }
}

fn fast_config() -> EngineConfig {
    EngineConfig::default()
}

fn constrained_parallel_config() -> EngineConfig {
    EngineConfig {
        max_parallel_jobs: 3,
        max_jobs_per_destination_disk: 1,
        max_jobs_per_source_disk: 1,
        ..EngineConfig::default()
    }
}

// ---------------------------------------------------------------------------
// ۱. انتقال یک فایل بزرگ
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test01_large_single_file() {
    let (_dir, engine) = new_engine("t01", fast_config()).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t01-files");
    let source = root.path().join("Big Movie (2024).mkv");
    let dest_root = root.path().join("dest");
    std::fs::create_dir_all(&dest_root).unwrap();
    let size = 48 * 1024 * 1024;
    let sha = make_file(&source, size, 11);

    let started = Instant::now();
    let job_id = engine
        .enqueue(request(&source, &dest_root.join("Movie"), &dest_root, "big", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let elapsed = started.elapsed();

    let view = engine.get_job(&job_id).await.unwrap();
    let dest = dest_root.join("Movie/Big Movie (2024).mkv");
    assert_eq!(view.state, "completed", "error={} message={}", view.error, view.message);
    assert_eq!(view.copied_bytes, view.total_bytes);
    assert!(source.exists());
    assert_eq!(sha256_file(&dest), sha);
    let leftovers: Vec<_> = std::fs::read_dir(dest.parent().unwrap())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert!(leftovers.is_empty());
    engine.clear_completed().await.unwrap();
    assert!(engine.list_jobs().await.unwrap().is_empty());

    print_metric(
        "01_large_file",
        size as u64,
        &sha,
        elapsed,
        engine.stats().files_copied,
        engine.stats().files_failed,
        "intact",
        "verified",
    );
}

// ---------------------------------------------------------------------------
// ۲. انتقال ۲۰ فایل کوچک
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test02_twenty_small_files() {
    let (_dir, engine) = new_engine("t02", fast_config()).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t02-files");
    let source_dir = root.path().join("incoming/small-pack");
    let dest_root = root.path().join("dest");
    std::fs::create_dir_all(&dest_root).unwrap();
    let mut total = 0u64;
    let mut combined = Sha256::new();
    for i in 0..20 {
        let path = source_dir.join(format!("clip-{i:02}.mp4"));
        let sha = make_file(&path, 128 * 1024 + i * 1000, i as u8);
        combined.update(sha.as_bytes());
        total += std::fs::metadata(&path).unwrap().len();
    }
    let expected = format!("{:x}", combined.finalize());

    let started = Instant::now();
    let job_id = engine
        .enqueue(request(&source_dir, &dest_root.join("pack"), &dest_root, "small20", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let elapsed = started.elapsed();

    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    assert_eq!(view.files_total, 20);
    assert_eq!(view.files_done, 20);
    let mut combined_dest = Sha256::new();
    for i in 0..20 {
        let dest = dest_root.join(format!("pack/clip-{i:02}.mp4"));
        assert!(dest.is_file(), "missing {}", dest.display());
        combined_dest.update(sha256_file(&dest).as_bytes());
    }
    assert_eq!(format!("{:x}", combined_dest.finalize()), expected);
    assert!(source_dir.is_dir());

    print_metric(
        "02_twenty_small_files",
        total,
        &expected,
        elapsed,
        engine.stats().files_copied,
        engine.stats().files_failed,
        "intact",
        "verified",
    );
}

// ---------------------------------------------------------------------------
// ۳. انتقال یک فصل کامل سریال
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test03_full_season() {
    let (_dir, engine) = new_engine("t03", fast_config()).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t03-files");
    let series_dir = root.path().join("incoming/My Series");
    let dest_root = root.path().join("dest");
    std::fs::create_dir_all(&dest_root).unwrap();
    let mut total = 0u64;
    let mut expected_files = Vec::new();
    for ep in 1..=12 {
        let path = series_dir.join(format!("Season 01/{ep:02}.mkv"));
        let sha = make_file(&path, 256 * 1024 + ep * 513, ep as u8);
        expected_files.push((format!("Season 01/{ep:02}.mkv"), sha));
        total += std::fs::metadata(&path).unwrap().len();
    }
    let trailer = series_dir.join("Season 01/trailer.mp4");
    make_file(&trailer, 32 * 1024, 99);

    let started = Instant::now();
    let job_id = engine
        .enqueue(request(&series_dir, &dest_root.join("Series"), &dest_root, "season1", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let elapsed = started.elapsed();

    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    assert_eq!(view.files_done, 13);
    let mut digest = Sha256::new();
    for (relative, sha) in expected_files.iter() {
        let dest = dest_root.join("Series").join(relative);
        assert!(dest.is_file(), "missing {}", dest.display());
        assert_eq!(sha256_file(&dest), *sha);
        digest.update(sha.as_bytes());
    }
    assert!(dest_root.join("Series/Season 01/trailer.mp4").is_file());
    let combined = format!("{:x}", digest.finalize());
    assert!(series_dir.is_dir(), "source must stay intact in copy mode");

    print_metric(
        "03_full_season_12_episodes",
        total,
        &combined,
        elapsed,
        engine.stats().files_copied,
        engine.stats().files_failed,
        "intact",
        "verified",
    );
}

// ---------------------------------------------------------------------------
// ۴ و ۵. توقف در ۳۰ درصد و ادامه انتقال
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test04_pause_at_30_percent_and_resume() {
    let config = EngineConfig {
        throttle_bytes_per_second: Some(8 * 1024 * 1024),
        progress_db_interval_ms: 40,
        progress_event_interval_ms: 40,
        ..fast_config()
    };
    let (_dir, engine) = new_engine("t04", config).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t04-files");
    let source = root.path().join("Pause Movie.mkv");
    let dest_root = root.path().join("dest");
    std::fs::create_dir_all(&dest_root).unwrap();
    let size = 32 * 1024 * 1024;
    let sha = make_file(&source, size, 21);

    let started = Instant::now();
    let job_id = engine
        .enqueue(request(&source, &dest_root.join("Paused"), &dest_root, "pause", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.start_queue().await.unwrap();
    engine.start();

    // انتظار تا رسیدن به ۳۰٪
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut paused_at = None;
    loop {
        let view = engine.get_job(&job_id).await.unwrap();
        if view.percent >= 30.0 {
            engine.pause_job(&job_id).await.unwrap();
            paused_at = Some(view.percent);
            break;
        }
        if Instant::now() > deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let paused_at = paused_at.expect("نرسیدن به ۳۰ درصد پیش از مهلت");

    // انتظار برای عبور کار به وضعیت paused
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let view = engine.get_job(&job_id).await.unwrap();
        if view.state == "paused" {
            break;
        }
        if Instant::now() > deadline {
            panic!("کار متوقف نشد: state={} message={}", view.state, view.message);
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    let paused_view = engine.get_job(&job_id).await.unwrap();
    assert!(paused_view.percent >= 30.0 && paused_view.percent < 100.0);
    // فایل موقت حفظ شده و مقصد نهایی ساخته نشده است
    let dest = dest_root.join("Paused/Pause Movie.mkv");
    assert!(!dest.exists());
    let part_files: Vec<_> = std::fs::read_dir(dest.parent().unwrap())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert_eq!(part_files.len(), 1, "فایل موقت باید حفظ شود");

    // ادامه: سرعت را برمی‌داریم تا سریع تمام شود
    engine.set_throttle(None);
    engine.resume_job(&job_id).await.unwrap();
    let resume_started = Instant::now();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let view = engine.get_job(&job_id).await.unwrap();
        if view.state == "completed" {
            break;
        }
        if view.state == "failed" {
            panic!("ادامه شکست خورد: {}", view.error);
        }
        if Instant::now() > deadline {
            panic!("ادامه تمام نشد: {} {}", view.state, view.message);
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    let total_elapsed = started.elapsed();
    assert_eq!(sha256_file(&dest), sha);
    assert!(source.exists());
    let leftovers: Vec<_> = std::fs::read_dir(dest.parent().unwrap())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert!(leftovers.is_empty());
    engine.shutdown();

    println!(
        "METRIC test=04_pause_resume paused_at_percent={paused_at:.1} resume_duration_ms={} total_duration_ms={}",
        resume_started.elapsed().as_millis(),
        total_elapsed.as_millis()
    );
    print_metric(
        "04_05_pause_at_30_and_resume",
        size as u64,
        &sha,
        total_elapsed,
        1,
        0,
        "intact",
        "verified",
    );
}

// ---------------------------------------------------------------------------
// ۶. Skip یک فایل
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test06_skip_current_file() {
    let config = EngineConfig {
        throttle_bytes_per_second: Some(16 * 1024 * 1024),
        ..fast_config()
    };
    let (_dir, engine) = new_engine("t06", config).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t06-files");
    let source_dir = root.path().join("incoming/skip-pack");
    let dest_root = root.path().join("dest");
    std::fs::create_dir_all(&dest_root).unwrap();
    make_file(&source_dir.join("01.mp4"), 20 * 1024 * 1024, 31);
    make_file(&source_dir.join("02.mp4"), 20 * 1024 * 1024, 32);
    let second_hash = sha256_file(&source_dir.join("02.mp4"));

    let job_id = engine
        .enqueue(request(&source_dir, &dest_root.join("Skip"), &dest_root, "skip", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.start_queue().await.unwrap();
    engine.start();

    // صبر تا شروع کپی فایل اول، سپس رد کردن همان فایل
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let view = engine.get_job(&job_id).await.unwrap();
        if view.state == "running" && view.current_file.ends_with("01.mp4") {
            engine.skip_current_file(&job_id).await.unwrap();
            break;
        }
        if Instant::now() > deadline {
            panic!("فایل اول شروع نشد");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    engine.set_throttle(None);

    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let view = engine.get_job(&job_id).await.unwrap();
        if matches!(view.state.as_str(), "completed" | "failed") {
            break;
        }
        if Instant::now() > deadline {
            panic!("کار تمام نشد: {}", view.message);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    assert_eq!(view.files_skipped, 1);
    assert_eq!(view.files_done, 1);
    assert!(!dest_root.join("Skip/01.mp4").exists());
    assert_eq!(sha256_file(&dest_root.join("Skip/02.mp4")), second_hash);
    assert!(source_dir.join("01.mp4").exists(), "فایل ردشده در مبدأ باید بماند");
    engine.shutdown();
    print_metric(
        "06_skip_current_file",
        view.total_bytes,
        &second_hash,
        Duration::from_millis(0),
        1,
        0,
        "intact (skipped file kept)",
        "partial (01 skipped, 02 verified)",
    );
}

// ---------------------------------------------------------------------------
// ۷. Cancel یک Job
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test07_cancel_job() {
    let config = EngineConfig {
        throttle_bytes_per_second: Some(16 * 1024 * 1024),
        ..fast_config()
    };
    let (_dir, engine) = new_engine("t07", config).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t07-files");
    let source = root.path().join("Cancel Movie.mkv");
    let dest_root = root.path().join("dest");
    std::fs::create_dir_all(&dest_root).unwrap();
    let size = 32 * 1024 * 1024;
    let sha = make_file(&source, size, 41);

    let job_id = engine
        .enqueue(request(&source, &dest_root.join("Cancel"), &dest_root, "cancel", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.start_queue().await.unwrap();
    engine.start();

    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let view = engine.get_job(&job_id).await.unwrap();
        if view.state == "running" && view.percent >= 10.0 {
            engine.cancel_job(&job_id).await.unwrap();
            break;
        }
        if Instant::now() > deadline {
            panic!("کار شروع نشد");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let view = engine.get_job(&job_id).await.unwrap();
        let active = engine.stats();
        // صبر تا خروج worker از حالت اجرا (حذف فایل موقت)
        if view.state == "cancelled" && active.files_copied == 0 {
            let parent = dest_root.join("Cancel");
            let leftovers: Vec<_> = std::fs::read_dir(&parent)
                .map(|it| {
                    it.flatten()
                        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
                        .collect()
                })
                .unwrap_or_default();
            if leftovers.is_empty() {
                break;
            }
        }
        if Instant::now() > deadline {
            panic!("لغو کامل نشد");
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "cancelled");
    assert!(!dest_root.join("Cancel/Cancel Movie.mkv").exists());
    assert!(source.exists());
    assert_eq!(sha256_file(&source), sha);
    engine.shutdown();
    print_metric(
        "07_cancel_job",
        size as u64,
        &sha,
        Duration::from_millis(0),
        0,
        0,
        "intact",
        "absent (temp removed)",
    );
}

// ---------------------------------------------------------------------------
// ۸. Retry فایل ناموفق
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test08_retry_failed_file() {
    let (_dir, engine) = new_engine("t08", fast_config()).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t08-files");
    let source = root.path().join("Retry Movie.mkv");
    let dest_root = root.path().join("dest");
    let dest_dir = dest_root.join("Retry");
    std::fs::create_dir_all(&dest_dir).unwrap();
    let size = 2 * 1024 * 1024;
    let sha = make_file(&source, size, 51);
    // فایل مقصد از قبل با محتوای متفاوت وجود دارد → ناموفق
    std::fs::write(dest_dir.join("Retry Movie.mkv"), b"conflicting existing content").unwrap();

    let job_id = engine
        .enqueue(request(&source, &dest_dir, &dest_root, "retry", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let failed_view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(failed_view.state, "failed");
    assert!(failed_view.error.contains("از قبل وجود دارد"), "error={}", failed_view.error);
    assert_eq!(failed_view.files_failed, 1);
    assert_eq!(std::fs::read(dest_dir.join("Retry Movie.mkv")).unwrap(), b"conflicting existing content");
    assert!(source.exists());

    // رفع علت: حذف فایل متضاد توسط کاربر، سپس Retry Failed Files
    std::fs::remove_file(dest_dir.join("Retry Movie.mkv")).unwrap();
    let affected = engine.retry_failed_files(&job_id).await.unwrap();
    assert_eq!(affected, 1);
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    assert_eq!(sha256_file(&dest_dir.join("Retry Movie.mkv")), sha);
    print_metric(
        "08_retry_failed_file",
        size as u64,
        &sha,
        Duration::from_millis(0),
        1,
        1,
        "intact",
        "verified after retry",
    );
}

// ---------------------------------------------------------------------------
// ۹. قطع مقصد وسط عملیات (شبیه‌سازی خطای نوشتن) + ایزوله بودن مقصد دیگر
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test09_destination_disconnect_isolated() {
    let config = EngineConfig {
        fault: Some(FaultMode {
            after_bytes: 1024 * 1024,
            message: "مقصد قطع شد (شبیه‌سازی قطع اتصال هارد)".to_string(),
        }),
        ..constrained_parallel_config()
    };
    let (_dir, engine) = new_engine("t09", config).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t09-files");
    let dest_root = root.path().join("dest");
    let source_fail = root.path().join("Disconnect Movie.mkv");
    let source_ok = root.path().join("Other Movie.mkv");
    let size = 4 * 1024 * 1024;
    let sha_fail = make_file(&source_fail, size, 61);
    let sha_ok = make_file(&source_ok, size, 62);

    let job_fail = engine
        .enqueue(request(&source_fail, &dest_root.join("A"), &dest_root, "disconnect", "copy_only", "disk-a"))
        .await
        .unwrap();
    // کلید مقصد دوم عمداً همان disk-a است تا کار اول قطعاً پیش از کار دوم
    // اجرا شود و خطای یک‌باره تزریقی به کار دوم نرسد؛ سپس موفقیت کار دوم
    // نشان می‌دهد خطای کار اول صف را متوقف نکرده است.
    let job_ok = engine
        .enqueue(request(&source_ok, &dest_root.join("B"), &dest_root, "other", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();

    let failed = engine.get_job(&job_fail).await.unwrap();
    let ok = engine.get_job(&job_ok).await.unwrap();
    // خطای تزریقی فقط یک‌بار رخ می‌دهد؛ کار اول باید ناموفق و کار دوم موفق باشد.
    assert_eq!(failed.state, "failed", "expected failed, got {} {}", failed.state, failed.message);
    assert!(failed.error.contains("قطع"), "error={}", failed.error);
    assert!(source_fail.exists(), "مبدأ نباید حذف شود");
    assert_eq!(sha256_file(&source_fail), sha_fail);
    assert!(!dest_root.join("A/Disconnect Movie.mkv").exists());
    assert_eq!(ok.state, "completed", "error={}", ok.error);
    assert_eq!(sha256_file(&dest_root.join("B/Other Movie.mkv")), sha_ok);
    // فایل موقت مشکوک نباید خودکار پاک شود
    let leftover_parts: Vec<_> = std::fs::read_dir(dest_root.join("A"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert_eq!(leftover_parts.len(), 1, "فایل موقت باید برای بازبینی/ادامه بماند");
    print_metric(
        "09_destination_disconnect_isolated",
        size as u64,
        &sha_ok,
        Duration::from_millis(0),
        1,
        1,
        "intact (failed job source kept)",
        "B verified; A partial temp kept",
    );
}

// ---------------------------------------------------------------------------
// ۱۰. پر شدن مقصد (شبیه‌سازی No space left on device)
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test10_destination_full() {
    let config = EngineConfig {
        fault: Some(FaultMode {
            after_bytes: 2 * 1024 * 1024,
            message: "فضای مقصد پر شد (No space left on device)".to_string(),
        }),
        ..fast_config()
    };
    let (_dir, engine) = new_engine("t10", config).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t10-files");
    let source = root.path().join("Full Disk Movie.mkv");
    let dest_root = root.path().join("dest");
    std::fs::create_dir_all(&dest_root).unwrap();
    let size = 6 * 1024 * 1024;
    let sha = make_file(&source, size, 71);

    let job_id = engine
        .enqueue(request(&source, &dest_root.join("Full"), &dest_root, "full", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "failed");
    assert!(view.error.contains("فضا") || view.error.contains("space"), "error={}", view.error);
    assert!(source.exists());
    assert_eq!(sha256_file(&source), sha);
    assert!(!dest_root.join("Full/Full Disk Movie.mkv").exists());
    // فایل موقت حفظ می‌شود (حذف خودکار ممنوع)
    let part_count = std::fs::read_dir(dest_root.join("Full"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .count();
    assert_eq!(part_count, 1);

    // رفع مشکل فضا (fault یک‌بار مصرف شده) و تلاش مجدد با ادامه از فایل موقت
    engine.retry_failed_files(&job_id).await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view2 = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view2.state, "completed", "error={}", view2.error);
    assert_eq!(sha256_file(&dest_root.join("Full/Full Disk Movie.mkv")), sha);
    print_metric(
        "10_destination_full_then_resume",
        size as u64,
        &sha,
        Duration::from_millis(0),
        1,
        1,
        "intact",
        "verified after retry from partial temp",
    );
}

// ---------------------------------------------------------------------------
// ۱۱ و ۱۲. بسته شدن اجباری برنامه، اجرای مجدد و بازیابی صف
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test11_12_force_close_and_recover() {
    let root = TempDir::new("t11-files");
    let db_dir = TempDir::new("t11-db");
    let db_path = db_dir.path().join("app.db");
    let source_dir = root.path().join("incoming/crash-pack");
    let dest_root = root.path().join("dest");
    std::fs::create_dir_all(&dest_root).unwrap();
    let sha1 = make_file(&source_dir.join("01.mp4"), 6 * 1024 * 1024, 81);
    let sha2 = make_file(&source_dir.join("02.mp4"), 12 * 1024 * 1024, 82);
    let sha3 = make_file(&source_dir.join("03.mp4"), 1 * 1024 * 1024, 83);
    // فایل موقت مشکوک بی‌صاحب از قبل
    let orphan = dest_root.join(".orphan.random.part");
    std::fs::write(&orphan, b"not ours").unwrap();

    let pool = pool_connect(&db_path).await;
    let engine = TransferEngine::new(
        pool.clone(),
        EngineConfig {
            throttle_bytes_per_second: Some(8 * 1024 * 1024),
            ..fast_config()
        },
    );
    engine.recover().await.unwrap();
    engine.set_finalizer(ok_finalizer());
    let job_id = engine
        .enqueue(request(&source_dir, &dest_root.join("Crash"), &dest_root, "crash", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.start_queue().await.unwrap();

    // «بسته شدن اجباری»: اجرای مستقیم کار در تسکی که در میانه فایل دوم abort می‌شود.
    let runner = engine.clone();
    let job_for_task = job_id.clone();
    let handle = tokio::spawn(async move {
        runner.run_job_now(&job_for_task).await;
    });
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let view = engine.get_job(&job_id).await.unwrap();
        if view.files_done >= 1 && view.current_file.ends_with("02.mp4") && view.percent > 45.0 {
            handle.abort();
            break;
        }
        if Instant::now() > deadline {
            panic!("به نقطه قطع نرسید: {} {}%", view.current_file, view.percent);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let _ = handle.await;
    tokio::time::sleep(Duration::from_millis(60)).await;

    // وضعیت پیش از بسته شدن: کار در حال اجرا، فایل دوم نیمه‌کاره و موقت باقی
    let before = engine.get_job(&job_id).await.unwrap();
    assert_eq!(before.state, "running");
    assert!(dest_root.join("Crash/01.mp4").is_file());
    assert!(!dest_root.join("Crash/02.mp4").exists());
    let first_mtime = std::fs::metadata(dest_root.join("Crash/01.mp4"))
        .unwrap()
        .modified()
        .unwrap();
    let partial_parts: Vec<_> = std::fs::read_dir(dest_root.join("Crash"))
        .unwrap()
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.starts_with(".02.mp4.") && name.ends_with(".part")
        })
        .collect();
    assert_eq!(partial_parts.len(), 1, "فایل موقت فایل دوم باید باقی بماند");
    drop(engine);
    pool.close().await;

    // «اجرای مجدد برنامه»: اتصال تازه به همان فایل SQLite
    let pool2 = pool_connect(&db_path).await;
    let engine2 = TransferEngine::new(pool2.clone(), fast_config());
    let report = engine2.recover().await.unwrap();
    assert_eq!(report.interrupted_jobs, 1, "کار نیمه‌تمام باید شناسایی شود");
    assert!(report.verified_files_kept >= 1);
    assert!(report.leftover_temp_files.iter().any(|p| p.ends_with(".orphan.random.part")));
    // هیچ فایل مشکوکی حذف نشده است
    assert!(orphan.exists());
    assert!(root.path().join("incoming/crash-pack/02.mp4").exists());

    let recovered_job = engine2.get_job(&job_id).await.unwrap();
    assert_eq!(recovered_job.state, "queued");

    engine2.set_finalizer(ok_finalizer());
    engine2.start_queue().await.unwrap();
    engine2.run_until_idle().await.unwrap();

    let done = engine2.get_job(&job_id).await.unwrap();
    assert_eq!(done.state, "completed", "error={}", done.error);
    assert_eq!(done.files_done, 3);
    // فایل تأییدشده قبلی دوباره منتقل نشده (mtime تغییر نکرده)
    let second_mtime = std::fs::metadata(dest_root.join("Crash/01.mp4"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(first_mtime, second_mtime, "فایل تأییدشده قبلی نباید دوباره کپی شود");
    let stats = engine2.stats();
    assert_eq!(stats.files_copied, 2, "فقط فایل‌های باقی‌مانده کپی شوند");
    assert!(stats.files_reused_verified >= 1);
    assert_eq!(sha256_file(&dest_root.join("Crash/01.mp4")), sha1);
    assert_eq!(sha256_file(&dest_root.join("Crash/02.mp4")), sha2);
    assert_eq!(sha256_file(&dest_root.join("Crash/03.mp4")), sha3);
    assert!(source_dir.join("01.mp4").exists());
    // فایل موقت مشکوک و بی‌صاحب هنوز سر جایش است
    assert!(orphan.exists(), "هیچ فایل مشکوکی نباید خودکار پاک شود");
    engine2.shutdown();
    print_metric(
        "11_12_force_close_and_recover",
        done.total_bytes,
        &sha2,
        Duration::from_millis(0),
        stats.files_copied + stats.files_reused_verified,
        0,
        "intact",
        "verified; prior verified file not re-copied; orphan temp kept",
    );
}

// ---------------------------------------------------------------------------
// ثبت نهایی ناموفق در پایگاه‌داده، سپس Retry (بدون کپی مجدد فایل‌ها)
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_final_db_failure_then_retry_move() {
    let (_dir, engine) = new_engine("tfinal", fast_config()).await;
    let finalizer = TestFinalizer::new();
    finalizer.fail_times(1);
    engine.set_finalizer(finalizer.into_fn());
    let root = TempDir::new("tfinal-files");
    let source_dir = root.path().join("incoming/move-pack");
    let dest_root = root.path().join("dest");
    std::fs::create_dir_all(&dest_root).unwrap();
    let sha1 = make_file(&source_dir.join("01.mp4"), 1024 * 1024, 91);
    let sha2 = make_file(&source_dir.join("02.mp4"), 512 * 1024, 92);

    let job_id = engine
        .enqueue(request(&source_dir, &dest_root.join("Move"), &dest_root, "final", "move", "disk-a"))
        .await
        .unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();

    let failed = engine.get_job(&job_id).await.unwrap();
    assert_eq!(failed.state, "failed");
    assert!(failed.error.contains("ثبت نهایی"), "error={}", failed.error);
    assert!(!failed.finalized);
    // فایل‌ها در مقصد تأیید شده‌اند اما مبدأ باید دست‌نخورده بماند
    assert_eq!(sha256_file(&dest_root.join("Move/01.mp4")), sha1);
    assert!(source_dir.join("01.mp4").exists());
    assert!(source_dir.join("02.mp4").exists());

    // Retry: فایل‌ها نباید دوباره کپی شوند؛ فقط ثبت نهایی و حذف مبدأ
    let first_mtime = std::fs::metadata(dest_root.join("Move/01.mp4")).unwrap().modified().unwrap();
    engine.retry_job(&job_id).await.unwrap();
    engine.run_until_idle().await.unwrap();
    let done = engine.get_job(&job_id).await.unwrap();
    assert_eq!(done.state, "completed", "error={}", done.error);
    assert!(done.finalized);
    assert_eq!(engine.stats().files_copied, 2, "در تلاش مجدد نباید کپی جدیدی انجام شود");
    assert_eq!(engine.stats().files_reused_verified, 2);
    let second_mtime = std::fs::metadata(dest_root.join("Move/01.mp4")).unwrap().modified().unwrap();
    assert_eq!(first_mtime, second_mtime);
    // حالا مبدأ حذف شده اما مقصد سالم است
    assert!(!source_dir.join("01.mp4").exists());
    assert!(!source_dir.join("02.mp4").exists());
    assert_eq!(sha256_file(&dest_root.join("Move/01.mp4")), sha1);
    assert_eq!(sha256_file(&dest_root.join("Move/02.mp4")), sha2);
    print_metric(
        "final_db_failure_then_retry_move",
        done.total_bytes,
        &sha2,
        Duration::from_millis(0),
        2,
        1,
        "deleted only after verified finalize",
        "verified",
    );
}

// ---------------------------------------------------------------------------
// ۱۳. انتقال هم‌زمان به سه مقصد (دیسک‌های مستقل)
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test13_three_destinations_parallel() {
    let config = EngineConfig {
        throttle_bytes_per_second: Some(12 * 1024 * 1024),
        ..constrained_parallel_config()
    };
    let (_dir, engine) = new_engine("t13", config).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t13-files");
    let dest_root = root.path().join("dest");
    let mut jobs = Vec::new();
    let mut hashes = Vec::new();
    for (index, disk) in ["disk-a", "disk-b", "disk-c"].iter().enumerate() {
        let source = root.path().join(format!("Parallel {index}.mkv"));
        let size = 12 * 1024 * 1024;
        let sha = make_file(&source, size, 100 + index as u8);
        hashes.push(sha);
        let job_id = engine
            .enqueue(request(
                &source,
                &dest_root.join(format!("P{index}")),
                &dest_root,
                &format!("par{index}"),
                "copy_only",
                disk,
            ))
            .await
            .unwrap();
        jobs.push(job_id);
    }
    // سرعت را کمی واقعی‌تر کنیم تا هم‌پوشانی بازه‌ها قابل اندازه‌گیری باشد
    engine.start_queue().await.unwrap();
    let started = Instant::now();
    let mut max_active_seen = 0usize;
    let mut active_overlap_seen = false;
    let deadline = Instant::now() + Duration::from_secs(40);
    loop {
        let list = engine.list_jobs().await.unwrap();
        let running = list.iter().filter(|j| j.state == "running").count();
        max_active_seen = max_active_seen.max(running);
        if running >= 2 {
            active_overlap_seen = true;
        }
        if list.iter().all(|j| j.state == "completed") {
            break;
        }
        if list.iter().any(|j| j.state == "failed") {
            panic!("یکی از کارهای موازی شکست خورد: {:?}", list.iter().map(|j| (&j.id, &j.error)).collect::<Vec<_>>());
        }
        if Instant::now() > deadline {
            panic!("کارهای موازی تمام نشدند");
        }
        // زمان‌بندی دستی تا شمارش هم‌پوشانی دقیق باشد
        engine.tick().await.unwrap();
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let elapsed = started.elapsed();
    assert!(active_overlap_seen, "کارها روی دیسک‌های مستقل باید هم‌پوشانی داشته باشند");
    assert!(max_active_seen >= 2, "حداکثر هم‌زمانی مشاهده‌شده: {max_active_seen}");
    let list = engine.list_jobs().await.unwrap();
    for (index, job) in list.iter().enumerate() {
        assert_eq!(job.state, "completed", "error={}", job.error);
        let _ = index;
        assert_eq!(sha256_file(&dest_root.join(format!("P{index}")).join(format!("Parallel {index}.mkv"))), hashes[index]);
    }
    let stats = engine.stats();
    print_metric(
        "13_three_destinations_parallel",
        stats.bytes_copied,
        "see per-job sha256",
        elapsed,
        stats.files_copied,
        stats.files_failed,
        "intact",
        "3 destinations verified",
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn same_disk_jobs_are_serialized_and_priority_wins() {
    let config = constrained_parallel_config();
    let (_dir, engine) = new_engine("tpriority", config).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("tpriority-files");
    let dest_root = root.path().join("dest");
    let s1 = root.path().join("low.mkv");
    let s2 = root.path().join("high.mkv");
    make_file(&s1, 4 * 1024 * 1024, 1);
    make_file(&s2, 4 * 1024 * 1024, 2);
    let low = engine
        .enqueue(request(&s1, &dest_root.join("low"), &dest_root, "low", "copy_only", "disk-same"))
        .await
        .unwrap();
    let mut high_req = request(&s2, &dest_root.join("high"), &dest_root, "high", "copy_only", "disk-same");
    high_req.priority = 10;
    let high = engine.enqueue(high_req).await.unwrap();
    engine.start_queue().await.unwrap();
    engine.start();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let list = engine.list_jobs().await.unwrap();
        if list.iter().all(|j| j.state == "completed") {
            break;
        }
        if Instant::now() > deadline {
            panic!("کارها تمام نشدند");
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    let high_view = engine.get_job(&high).await.unwrap();
    let low_view = engine.get_job(&low).await.unwrap();
    // با اولویت بالاتر، کار high باید اول شروع شده باشد (در نبود کار فعال قبلی).
    assert!(high_view.started_at.is_some());
    assert!(low_view.started_at.is_some());
    assert!(
        high_view.started_at <= low_view.started_at,
        "high={:?} low={:?}",
        high_view.started_at,
        low_view.started_at
    );
    engine.shutdown();
}

// ---------------------------------------------------------------------------
// ۱۴. تکرار عملیات پس از موفقیت قبلی (نباید دوباره کپی/بازنویسی کند)
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test14_repeat_after_success_is_idempotent() {
    let (_dir, engine) = new_engine("t14", fast_config()).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t14-files");
    let source = root.path().join("Repeat Movie.mkv");
    let dest_root = root.path().join("dest");
    std::fs::create_dir_all(&dest_root).unwrap();
    let size = 3 * 1024 * 1024;
    let sha = make_file(&source, size, 111);

    let job1 = engine
        .enqueue(request(&source, &dest_root.join("Repeat"), &dest_root, "repeat", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    assert_eq!(engine.get_job(&job1).await.unwrap().state, "completed");
    let dest = dest_root.join("Repeat/Repeat Movie.mkv");
    let first_mtime = std::fs::metadata(&dest).unwrap().modified().unwrap();
    let copied_first = engine.stats().files_copied;
    assert_eq!(copied_first, 1);

    // تکرار همان عملیات
    engine.reset_stats();
    let job2 = engine
        .enqueue(request(&source, &dest_root.join("Repeat"), &dest_root, "repeat", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.run_until_idle().await.unwrap();
    let view2 = engine.get_job(&job2).await.unwrap();
    assert_eq!(view2.state, "completed", "error={}", view2.error);
    let stats = engine.stats();
    assert_eq!(stats.files_copied, 0, "نباید کپی جدیدی انجام شود");
    assert_eq!(stats.files_reused_verified, 1);
    assert_eq!(sha256_file(&dest), sha);
    assert_eq!(std::fs::metadata(&dest).unwrap().modified().unwrap(), first_mtime);
    assert!(source.exists());
    print_metric(
        "14_repeat_after_success",
        size as u64,
        &sha,
        Duration::from_millis(0),
        1,
        0,
        "intact",
        "unchanged verified copy (no re-copy)",
    );
}

// ---------------------------------------------------------------------------
// اعتبارسنجی مقصد و صف‌بندی
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn enqueue_rejects_unsafe_destination() {
    let (_dir, engine) = new_engine("tsafe", fast_config()).await;
    let root = TempDir::new("tsafe-files");
    let source_dir = root.path().join("a");
    let source = source_dir.join("movie.mkv");
    make_file(&source, 1024, 1);
    let allowed = root.path().join("allowed");
    std::fs::create_dir_all(&allowed).unwrap();
    let inside_source = source_dir.join("sub");
    let err = engine
        .enqueue(request(&source_dir, &inside_source, root.path(), "unsafe", "copy_only", "disk-a"))
        .await
        .unwrap_err();
    assert!(err.contains("داخل مبدأ") || err.contains("یکی"), "err={err}");
    let err2 = engine
        .enqueue(request(&source_dir, &root.path().join("outside"), &allowed, "unsafe2", "copy_only", "disk-a"))
        .await
        .unwrap_err();
    assert!(err2.contains("خارج از ریشه"), "err={err2}");
    assert!(validate_destination(&source_dir, &allowed.join("ok"), &allowed).is_ok());
}

// ---------------------------------------------------------------------------
// ۱۵. آزادسازی رزرو در شکست/لغو و پاک‌سازی رزروهای پایانی در بازیابی
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test15_reservation_released_on_failure_and_recover_cleanup() {
    let config = EngineConfig {
        fault: Some(FaultMode {
            after_bytes: 512 * 1024,
            message: "قطع آزمایشی برای آزمون آزادسازی رزرو".to_string(),
        }),
        ..fast_config()
    };
    let (_dir, engine) = new_engine("t15", config).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t15-files");
    let source = root.path().join("Reserve Movie.mkv");
    let dest_root = root.path().join("dest");
    std::fs::create_dir_all(&dest_root).unwrap();
    make_file(&source, 2 * 1024 * 1024, 151);
    let job_id = engine
        .enqueue(request(&source, &dest_root.join("A"), &dest_root, "reserve", "copy_only", "disk-a"))
        .await
        .unwrap();
    let reserved: String = sqlx::query_scalar(
        "SELECT state FROM storage_reservations WHERE job_id=?",
    )
    .bind(&job_id)
    .fetch_one(&engine.pool().clone())
    .await
    .unwrap();
    assert_eq!(reserved, "reserved");
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "failed", "error={}", view.error);
    let released: String = sqlx::query_scalar(
        "SELECT state FROM storage_reservations WHERE job_id=?",
    )
    .bind(&job_id)
    .fetch_one(&engine.pool().clone())
    .await
    .unwrap();
    assert_eq!(released, "released", "رزرو کار ناموفق باید آزاد شود");

    // شبیه‌سازی رزرو جاافتاده پس از قطع: بازیابی باید رزرو کار پایانی را آزاد کند.
    sqlx::query("UPDATE storage_reservations SET state='reserved' WHERE job_id=?")
        .bind(&job_id)
        .execute(engine.pool())
        .await
        .unwrap();
    let report = engine.recover().await.unwrap();
    let _ = report;
    let cleaned: String = sqlx::query_scalar(
        "SELECT state FROM storage_reservations WHERE job_id=?",
    )
    .bind(&job_id)
    .fetch_one(&engine.pool().clone())
    .await
    .unwrap();
    assert_eq!(cleaned, "released", "رزرو کار پایانی باید در بازیابی آزاد شود");

    // لغو کار در انتظار هم رزرو را آزاد می‌کند.
    engine.start_queue().await.unwrap();
    let job2 = engine
        .enqueue(request(&source, &dest_root.join("B"), &dest_root, "cancel-res", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.pause_queue().await.unwrap();
    engine.cancel_job(&job2).await.unwrap();
    let cancel_state: String = sqlx::query_scalar(
        "SELECT state FROM storage_reservations WHERE job_id=?",
    )
    .bind(&job2)
    .fetch_one(&engine.pool().clone())
    .await
    .unwrap();
    assert_eq!(cancel_state, "released", "رزرو کار لغوشده باید آزاد شود");
}

// ---------------------------------------------------------------------------
// ۱۶. تغییر محتوای مبدأ در زمان توقف: ادامه نباید پیشوند قدیمی را با محتوای جدید بدوزد
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test16_resume_after_source_changed_keeps_old_temp_and_copies_fresh() {
    let config = EngineConfig {
        throttle_bytes_per_second: Some(4 * 1024 * 1024),
        progress_db_interval_ms: 30,
        ..fast_config()
    };
    let (_dir, engine) = new_engine("t16", config).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t16-files");
    let source = root.path().join("Changed Source.mkv");
    let dest_root = root.path().join("dest");
    std::fs::create_dir_all(&dest_root).unwrap();
    let size = 4 * 1024 * 1024;
    make_file(&source, size, 161);

    let job_id = engine
        .enqueue(request(&source, &dest_root.join("Changed"), &dest_root, "changed", "copy_only", "disk-a"))
        .await
        .unwrap();
    engine.start_queue().await.unwrap();
    engine.start();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let view = engine.get_job(&job_id).await.unwrap();
        if view.percent >= 20.0 {
            engine.pause_job(&job_id).await.unwrap();
            break;
        }
        if Instant::now() > deadline {
            panic!("نرسیدن به ۲۰ درصد");
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let view = engine.get_job(&job_id).await.unwrap();
        if view.state == "paused" {
            break;
        }
        if Instant::now() > deadline {
            panic!("کار متوقف نشد: {} {}", view.state, view.message);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let old_temp: String = sqlx::query_scalar(
        "SELECT temp_path FROM transfer_files WHERE job_id=? ORDER BY id ASC LIMIT 1",
    )
    .bind(&job_id)
    .fetch_one(&engine.pool().clone())
    .await
    .unwrap();
    assert!(!old_temp.is_empty() && Path::new(&old_temp).is_file());

    // محتوای مبدأ با همان اندازه ولی متفاوت می‌شود.
    let new_sha = make_file(&source, size, 199);
    engine.set_throttle(None);
    engine.resume_job(&job_id).await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    let dest = dest_root.join("Changed/Changed Source.mkv");
    assert_eq!(sha256_file(&dest), new_sha, "مقصد باید با محتوای تازه مبدأ یکی باشد");
    assert_eq!(sha256_file(&source), new_sha);
    assert!(Path::new(&old_temp).is_file(), "فایل موقت قدیمی مشکوک باید حفظ شود");
    let parts: Vec<_> = std::fs::read_dir(dest.parent().unwrap())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert_eq!(parts.len(), 1, "فقط فایل موقت قدیمی باید باقی بماند");
    engine.shutdown();
    print_metric(
        "16_source_changed_resume",
        size as u64,
        &new_sha,
        Duration::from_millis(0),
        1,
        0,
        "intact (new content)",
        "verified; old temp kept",
    );
}

// ---------------------------------------------------------------------------
// Fan-out: بنچمارک مقدماتی (طراحی پیش از پیاده‌سازی)
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fanout_benchmark_same_disk_vs_distinct_disks() {
    let root = TempDir::new("tfanout");
    let size = 16 * 1024 * 1024;
    let sources: Vec<PathBuf> = (0..3).map(|i| root.path().join(format!("src-{i}.bin"))).collect();
    for (i, path) in sources.iter().enumerate() {
        make_file(path, size, 130 + i as u8);
    }

    // حالت A: سه مقصد روی یک دیسک فیزیکی (سریال)
    let dest_a = root.path().join("same-disk");
    std::fs::create_dir_all(&dest_a).unwrap();
    let started_a = Instant::now();
    let mut handles = Vec::new();
    for (i, source) in sources.iter().enumerate() {
        let source = source.clone();
        let dest = dest_a.join(format!("copy-{i}.bin"));
        handles.push(tokio::spawn(async move {
            tokio::fs::copy(&source, &dest).await.unwrap();
        }));
    }
    for handle in handles {
        handle.await.unwrap();
    }
    let seq_elapsed = started_a.elapsed();

    // حالت B: سه مقصد هم‌زمان (بدون قید، مثل دیسک‌های مستقل)
    let dest_b = root.path().join("parallel");
    std::fs::create_dir_all(&dest_b).unwrap();
    let started_b = Instant::now();
    let mut handles = Vec::new();
    for (i, source) in sources.iter().enumerate() {
        let source = source.clone();
        let dest = dest_b.join(format!("copy-{i}.bin"));
        handles.push(tokio::spawn(async move {
            tokio::fs::copy(&source, &dest).await.unwrap();
        }));
    }
    for handle in handles {
        handle.await.unwrap();
    }
    let parallel_elapsed = started_b.elapsed();
    let seq_bps = (size as f64 * 3.0) / seq_elapsed.as_secs_f64().max(0.0001);
    let par_bps = (size as f64 * 3.0) / parallel_elapsed.as_secs_f64().max(0.0001);
    println!(
        "BENCH_FANOUT total_bytes={} same_filesystem_with_queue_limit_ms={} same_filesystem_all_parallel_ms={} serialized_bps={:.0} parallel_bps={:.0}",
        size * 3,
        seq_elapsed.as_millis(),
        parallel_elapsed.as_millis(),
        seq_bps,
        par_bps
    );
}

// ---------------------------------------------------------------------------
// ۱۷ تا ۲۱. کارهای Manifest: افزودن قسمت جدید، Inbox، تعارض/تکراری، Retry و Recovery
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct CapturedFinalize {
    calls: Arc<Mutex<Vec<(String, String, Vec<String>)>>>,
}

impl CapturedFinalize {
    fn new() -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }
    fn into_fn(&self) -> transfer_engine::FinalizeFn {
        let calls = self.calls.clone();
        Arc::new(move |ctx: FinalizeContext| {
            let calls = calls.clone();
            Box::pin(async move {
                calls.lock().unwrap().push((
                    ctx.kind.clone(),
                    ctx.payload.clone(),
                    ctx.relative_files.clone(),
                ));
                Ok(FinalizeResult {
                    message: format!("ثبت نهایی {}", ctx.kind),
                    warnings: Vec::new(),
                })
            })
        })
    }
}

fn manifest_request(
    source: &Path,
    destination: &Path,
    allowed: &Path,
    media_id: &str,
    mode: &str,
    kind: &str,
    disk_key: &str,
    entries: Vec<(&Path, &str)>,
) -> EnqueueManifestRequest {
    EnqueueManifestRequest {
        media_id: media_id.to_string(),
        title: format!("آزمایش {media_id}"),
        drive_id: format!("drive-{disk_key}"),
        source_path: source.to_string_lossy().to_string(),
        destination_root: destination.to_string_lossy().to_string(),
        allowed_root: allowed.to_string_lossy().to_string(),
        volume_key: format!("vol-{disk_key}"),
        disk_key: disk_key.to_string(),
        source_disk_key: format!("src-{disk_key}"),
        mode: mode.to_string(),
        priority: 0,
        source_volume_id: String::new(),
        destination_volume_id: String::new(),
        kind: kind.to_string(),
        payload: String::new(),
        entries: entries
            .into_iter()
            .map(|(path, relative)| ManifestEntry {
                source_path: path.to_string_lossy().to_string(),
                relative_path: relative.to_string(),
            })
            .collect(),
    }
}

/// افزودن یک قسمت جدید و یک فصل کامل به سریال منتقل‌شده: فقط فایل‌های Manifest
/// نوشته می‌شوند، قسمت‌های قدیمی و فایل‌های نامرتبط دست‌نخورده می‌مانند و مبدأ
/// فقط پس از ثبت نهایی موفق حذف می‌شود.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test17_add_episodes_manifest_new_episode_and_full_season() {
    let (_dir, engine) = new_engine("t17", fast_config()).await;
    let finalized = CapturedFinalize::new();
    engine.set_finalizer(finalized.clone().into_fn());
    let root = TempDir::new("t17-files");
    let dest_root = root.path().join("Series/Show (2024)");
    let old_episode = dest_root.join("Season 01/01.mp4");
    let old_hash = make_file(&old_episode, 64 * 1024, 17);
    let old_mtime = std::fs::metadata(&old_episode).unwrap().modified().unwrap();
    let unrelated = dest_root.join("Season 01/poster.jpg");
    let unrelated_hash = make_file(&unrelated, 512, 18);

    let source = root.path().join("incoming");
    let new_episode = source.join("Season 01/13.mp4");
    let new_hash = make_file(&new_episode, 96 * 1024, 19);
    let season_eps: Vec<(PathBuf, String)> = (1..=3)
        .map(|n| {
            let path = source.join(format!("Season 02/0{n}.mp4"));
            let hash = make_file(&path, 48 * 1024 + n * 1024, 20 + n as u8);
            (path, hash)
        })
        .collect();

    let mut entries: Vec<(&Path, String)> = vec![(&new_episode, "Season 01/13.mp4".to_string())];
    for (path, _) in season_eps.iter() {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        entries.push((path, format!("Season 02/{name}")));
    }
    let req = manifest_request(
        &source,
        &dest_root,
        &root.path().join("Series"),
        "series-1",
        "move",
        "add_episodes",
        "disk-a",
        entries.iter().map(|(p, r)| (*p, r.as_str())).collect(),
    );
    let job_id = engine.enqueue_manifest(req).await.unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();

    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    assert_eq!(view.kind, "add_episodes");
    assert_eq!(view.files_done, 4);
    assert_eq!(sha256_file(&dest_root.join("Season 01/13.mp4")), new_hash);
    for (path, hash) in season_eps.iter() {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(sha256_file(&dest_root.join("Season 02").join(&name)), *hash);
        assert!(!path.exists(), "مبدأ فقط پس از تأیید و ثبت نهایی حذف می‌شود");
    }
    // قسمت قدیمی و فایل نامرتبط نباید تغییر کنند.
    assert_eq!(sha256_file(&old_episode), old_hash);
    assert_eq!(
        std::fs::metadata(&old_episode).unwrap().modified().unwrap(),
        old_mtime
    );
    assert_eq!(sha256_file(&unrelated), unrelated_hash);
    assert!(!new_episode.exists());

    let calls = finalized.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "add_episodes");
    assert_eq!(calls[0].2.len(), 4);
    let reservation: String = sqlx::query_scalar("SELECT state FROM storage_reservations WHERE job_id=?")
        .bind(&job_id)
        .fetch_one(&engine.pool().clone())
        .await
        .unwrap();
    assert_eq!(reservation, "released");
    engine.shutdown();
    print_metric(
        "17_add_episodes_manifest",
        64 * 1024 + 96 * 1024 + 3 * (48 * 1024),
        &new_hash,
        Duration::from_millis(0),
        4,
        0,
        "new episodes removed after finalize; old intact",
        "season folders updated without overwrite",
    );
}

/// Inbox چند فایلی در حالت Copy Only: همه فایل‌ها از مسیرهای تو در توی Manifest
/// کپی می‌شوند، مبدأها دست‌نخورده می‌مانند و payload به ثبت‌کننده نهایی می‌رسد.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test18_inbox_manifest_copy_only_multi_file_keeps_source() {
    let (_dir, engine) = new_engine("t18", fast_config()).await;
    let finalized = CapturedFinalize::new();
    engine.set_finalizer(finalized.clone().into_fn());
    let root = TempDir::new("t18-files");
    let source = root.path().join("inbox/Show");
    let dest_root = root.path().join("Archive/Show");
    let files: Vec<(PathBuf, String, String)> = (1..=3)
        .map(|n| {
            let path = source.join(format!("raw-ep-{n}.mkv"));
            let hash = make_file(&path, 40 * 1024 + n * 1024, 30 + n as u8);
            let rel = format!("Season 01/0{n}.mkv");
            (path, rel, hash)
        })
        .collect();
    let mut req = manifest_request(
        &source,
        &dest_root,
        &root.path().join("Archive"),
        "inbox-1",
        "copy_only",
        "inbox",
        "disk-b",
        files
            .iter()
            .map(|(p, r, _)| (p.as_path(), r.as_str()))
            .collect(),
    );
    req.payload = "{\"title\":\"Show\",\"kind\":\"series\"}".to_string();
    let job_id = engine.enqueue_manifest(req).await.unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    assert_eq!(view.kind, "inbox");
    assert_eq!(view.files_done, 3);
    for (path, rel, hash) in files.iter() {
        assert_eq!(sha256_file(&dest_root.join(rel)), *hash);
        assert!(path.is_file(), "Copy Only هرگز مبدأ را حذف نمی‌کند");
        assert_eq!(sha256_file(path), *hash);
    }
    let calls = finalized.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "inbox");
    assert!(calls[0].1.contains("\"title\":\"Show\""));
    assert_eq!(calls[0].2.len(), 3);
    engine.shutdown();
    print_metric(
        "18_inbox_copy_only",
        3 * 40 * 1024,
        &files[0].2,
        Duration::from_millis(0),
        3,
        0,
        "all 3 source files intact",
        "3 nested targets verified",
    );
}

/// فایل تکراری معتبر (هم‌نام و هم‌محتوا) دوباره نوشته نمی‌شود و فایل هم‌نام با
/// محتوای متفاوت تعارض می‌کند، بازنویسی نمی‌شود و مبدأ را حذف نمی‌کند.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test19_manifest_duplicate_skip_and_conflict_never_overwrite() {
    let (_dir, engine) = new_engine("t19", fast_config()).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t19-files");
    let dest_root = root.path().join("dest");
    let existing = dest_root.join("Season 01/01.mp4");
    let existing_hash = make_file(&existing, 32 * 1024, 41);
    let source = root.path().join("incoming");
    let duplicate_src = source.join("dup.mp4");
    make_file(&duplicate_src, 32 * 1024, 41);
    assert_eq!(sha256_file(&duplicate_src), existing_hash);
    engine.reset_stats();
    let req = manifest_request(
        &source,
        &dest_root,
        &dest_root,
        "dup-job",
        "copy_only",
        "inbox",
        "disk-c",
        vec![(&duplicate_src, "Season 01/01.mp4")],
    );
    let job_id = engine.enqueue_manifest(req).await.unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    let stats = engine.stats();
    assert_eq!(stats.files_copied, 0, "فایل تکراری معتبر نباید دوباره نوشته شود");
    assert_eq!(stats.files_reused_verified, 1);
    assert_eq!(sha256_file(&existing), existing_hash);
    assert!(duplicate_src.is_file());

    // تعارض: همنام با محتوای متفاوت.
    let conflict_src = source.join("conflict.mp4");
    let conflict_hash = make_file(&conflict_src, 32 * 1024, 42);
    let req = manifest_request(
        &source,
        &dest_root,
        &dest_root,
        "conflict-job",
        "move",
        "add_episodes",
        "disk-c",
        vec![(&conflict_src, "Season 01/01.mp4")],
    );
    let job_id = engine.enqueue_manifest(req).await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "failed", "تعارض باید ناموفق شود");
    assert_eq!(sha256_file(&existing), existing_hash, "مقصد موجود بازنویسی نمی‌شود");
    assert!(conflict_src.is_file(), "در شکست، مبدأ حفظ می‌شود");
    assert_eq!(sha256_file(&conflict_src), conflict_hash);
    let reservation: String = sqlx::query_scalar("SELECT state FROM storage_reservations WHERE job_id=?")
        .bind(&job_id)
        .fetch_one(&engine.pool().clone())
        .await
        .unwrap();
    assert_eq!(reservation, "released");
    engine.shutdown();
    print_metric(
        "19_duplicate_and_conflict",
        32 * 1024,
        &existing_hash,
        Duration::from_millis(0),
        1,
        1,
        "conflict source intact",
        "existing destination never overwritten",
    );
}

/// در حالت Move، اگر ثبت نهایی شکست بخورد مبدأ حذف نمی‌شود؛ Retry فقط ثبت نهایی
/// را تکرار می‌کند، فایل‌ها را دوباره کپی نمی‌کند و سپس مبدأ را حذف می‌کند.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test20_manifest_finalize_failure_keeps_source_then_retry_deletes() {
    let (_dir, engine) = new_engine("t20", fast_config()).await;
    let finalizer = TestFinalizer::new();
    finalizer.fail_times(1);
    engine.set_finalizer(finalizer.clone().into_fn());
    let root = TempDir::new("t20-files");
    let source = root.path().join("incoming");
    let dest_root = root.path().join("dest");
    let a = source.join("a.mkv");
    let b = source.join("b.mkv");
    let hash_a = make_file(&a, 64 * 1024, 51);
    let hash_b = make_file(&b, 80 * 1024, 52);
    let req = manifest_request(
        &source,
        &dest_root,
        &dest_root,
        "episode-move",
        "move",
        "add_episodes",
        "disk-d",
        vec![(&a, "Season 01/02.mkv"), (&b, "Season 01/03.mkv")],
    );
    let job_id = engine.enqueue_manifest(req).await.unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "failed");
    assert!(!view.finalized);
    assert!(a.is_file() && b.is_file(), "پس از شکست ثبت نهایی، مبدأ نباید حذف شود");
    assert_eq!(sha256_file(&dest_root.join("Season 01/02.mkv")), hash_a);
    assert_eq!(sha256_file(&dest_root.join("Season 01/03.mkv")), hash_b);
    let reservation: String = sqlx::query_scalar("SELECT state FROM storage_reservations WHERE job_id=?")
        .bind(&job_id)
        .fetch_one(&engine.pool().clone())
        .await
        .unwrap();
    assert_eq!(reservation, "released");

    // Retry: فایل‌ها نباید دوباره کپی شوند (Retry از 2*kB حافظه جایگزین می‌شود).
    let before = engine.stats();
    engine.retry_job(&job_id).await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    assert!(view.finalized);
    assert!(!a.exists() && !b.exists(), "پس از ثبت نهایی موفق، مبدأ حذف می‌شود");
    assert_eq!(sha256_file(&dest_root.join("Season 01/02.mkv")), hash_a);
    assert_eq!(sha256_file(&dest_root.join("Season 01/03.mkv")), hash_b);
    let after = engine.stats();
    assert_eq!(after.files_copied, before.files_copied, "Retry نباید فایل را دوباره کپی کند");
    assert!(finalizer.calls.lock().unwrap().len() >= 2);
    engine.shutdown();
    print_metric(
        "20_manifest_retry_and_then_delete",
        64 * 1024 + 80 * 1024,
        &hash_a,
        Duration::from_millis(0),
        2,
        0,
        "source kept on finalize failure, deleted after retry success",
        "verified files reused without recopy",
    );
}

/// قطع برنامه هنگام انتقال Inbox: پس از Recovery کار ادامه می‌یابد، فایل موقت
/// حفظ می‌شود، مقصد کامل و تأییدشده می‌شود و مبدأ (Copy Only) دست‌نخورده می‌ماند.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test21_manifest_crash_recovery_copy_only() {
    let dir = TempDir::new("t21");
    let pool = pool_connect(&dir.path().join("test.db")).await;
    let config = EngineConfig {
        throttle_bytes_per_second: Some(2 * 1024 * 1024),
        ..EngineConfig::default()
    };
    let engine1 = TransferEngine::new(pool.clone(), config);
    engine1.recover().await.unwrap();
    let root = TempDir::new("t21-files");
    let source = root.path().join("inbox");
    let dest_root = root.path().join("dest");
    let big = source.join("big.mkv");
    let hash = make_file(&big, 6 * 1024 * 1024, 61);
    let req = manifest_request(
        &source,
        &dest_root,
        &dest_root,
        "inbox-crash",
        "copy_only",
        "inbox",
        "disk-e",
        vec![(&big, "Movie/big.mkv")],
    );
    let job_id = engine1.enqueue_manifest(req).await.unwrap();
    engine1.start_queue().await.unwrap();
    let engine_run = engine1.clone();
    let job_for_task = job_id.clone();
    let handle = tokio::spawn(async move {
        engine_run.run_job_now(&job_for_task).await;
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let view = engine1.get_job(&job_id).await.unwrap();
        if view.copied_bytes >= 512 * 1024 {
            break;
        }
        if Instant::now() > deadline {
            panic!("نرسیدن به پیشرفت کافی پیش از قطع");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    handle.abort();
    let _ = handle.await;
    engine1.shutdown();
    drop(engine1);

    let engine2 = TransferEngine::new(pool.clone(), EngineConfig::default());
    let report = engine2.recover().await.unwrap();
    assert!(report.interrupted_jobs >= 1, "کار نیمه‌تمام باید شناسایی شود");
    engine2.set_finalizer(ok_finalizer());
    engine2.start_queue().await.unwrap();
    engine2.run_until_idle().await.unwrap();
    let view = engine2.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    assert_eq!(sha256_file(&dest_root.join("Movie/big.mkv")), hash);
    assert!(big.is_file(), "Copy Only: مبدأ پس از Recovery هم حفظ می‌شود");
    assert_eq!(sha256_file(&big), hash);
    let leftovers: Vec<String> = sqlx::query_scalar(
        "SELECT temp_path FROM transfer_files WHERE job_id=? AND temp_path<>''",
    )
    .bind(&job_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(leftovers.is_empty(), "پس از تکمیل، فایل موقت نباید در رکورد بماند");
    engine2.shutdown();
    print_metric(
        "21_manifest_crash_recovery",
        6 * 1024 * 1024,
        &hash,
        Duration::from_millis(0),
        1,
        0,
        "source intact",
        "resumed and verified after recovery",
    );
}

/// Move با Trash handler: پس از ثبت نهایی، مبدأ به سطل بازیافت منتقل می‌شود و
/// handler زمینه تأییدشده (SHA/اندازه/مسیر) را دریافت می‌کند.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test22_move_calls_trash_handler_with_verified_context() {
    let (_dir, engine) = new_engine("t22", fast_config()).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t22-files");
    let source = root.path().join("incoming");
    let dest_root = root.path().join("dest");
    let trash_root = root.path().join("trash");
    let file = source.join("episode.mkv");
    let hash = make_file(&file, 128 * 1024, 71);
    let size = std::fs::metadata(&file).unwrap().len();
    let captured: Arc<Mutex<Vec<(transfer_engine::TrashContext, String)>>> =
        Arc::new(Mutex::new(Vec::new()));
    let captured_for_handler = captured.clone();
    let trash_for_handler = trash_root.clone();
    engine.set_trash_handler(Arc::new(move |ctx: transfer_engine::TrashContext| {
        let captured = captured_for_handler.clone();
        let trash_root = trash_for_handler.clone();
        Box::pin(async move {
            let source_path = PathBuf::from(&ctx.source_path);
            let trash_path = trash_root.join(&ctx.job_id).join(&ctx.relative_path);
            std::fs::create_dir_all(trash_path.parent().unwrap()).unwrap();
            std::fs::rename(&source_path, &trash_path).map_err(|e| e.to_string())?;
            captured.lock().unwrap().push((ctx, trash_path.to_string_lossy().to_string()));
            let last = captured.lock().unwrap().last().unwrap().0.clone();
            Ok(transfer_engine::TrashResult {
                trash_item_id: format!("trash-{}", last.job_id),
                trashed_path: trash_path.to_string_lossy().to_string(),
            })
        })
    }));
    let req = manifest_request(
        &source,
        &dest_root,
        &dest_root,
        "trash-job",
        "move",
        "add_episodes",
        "disk-f",
        vec![(&file, "Season 01/episode.mkv")],
    );
    let job_id = engine.enqueue_manifest(req).await.unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    assert_eq!(sha256_file(&dest_root.join("Season 01/episode.mkv")), hash);
    assert!(!file.exists(), "مبدأ باید به سطل منتقل شده باشد، نه سر جای خود");
    let entries = captured.lock().unwrap().clone();
    assert_eq!(entries.len(), 1);
    let (ctx, trashed) = &entries[0];
    assert_eq!(ctx.job_id, job_id);
    assert_eq!(ctx.relative_path, "Season 01/episode.mkv");
    assert_eq!(ctx.size_bytes, size);
    assert_eq!(ctx.sha256, hash);
    assert_eq!(ctx.source_path, file.to_string_lossy().to_string());
    assert_eq!(sha256_file(Path::new(trashed)), hash, "فایل داخل سطل سالم است");
    engine.shutdown();
    print_metric(
        "22_move_trash_handler",
        size,
        &hash,
        Duration::from_millis(0),
        1,
        0,
        "moved to verified trash",
        "verified",
    );
}

/// اگر انتقال به سطل شکست بخورد، کار Move ناموفق می‌شود و مبدأ دست‌نخورده می‌ماند.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test23_move_trash_handler_failure_keeps_source_intact() {
    let (_dir, engine) = new_engine("t23", fast_config()).await;
    engine.set_finalizer(ok_finalizer());
    engine.set_trash_handler(Arc::new(|_ctx: transfer_engine::TrashContext| {
        Box::pin(async move { Err("trash volume unavailable".to_string()) })
    }));
    let root = TempDir::new("t23-files");
    let source = root.path().join("incoming");
    let dest_root = root.path().join("dest");
    let file = source.join("episode.mkv");
    let hash = make_file(&file, 96 * 1024, 72);
    let req = manifest_request(
        &source,
        &dest_root,
        &dest_root,
        "trash-fail-job",
        "move",
        "add_episodes",
        "disk-g",
        vec![(&file, "Season 01/episode.mkv")],
    );
    let job_id = engine.enqueue_manifest(req).await.unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "failed");
    assert!(
        view.error.contains("trash volume unavailable") || view.error.contains("سطل بازیافت"),
        "error={}",
        view.error
    );
    assert!(file.is_file(), "در شکست انتقال به سطل، مبدأ باید دست‌نخورده بماند");
    assert_eq!(sha256_file(&file), hash);
    assert_eq!(sha256_file(&dest_root.join("Season 01/episode.mkv")), hash);
    engine.shutdown();
    print_metric(
        "23_move_trash_handler_failure",
        96 * 1024,
        &hash,
        Duration::from_millis(0),
        0,
        1,
        "source intact",
        "verified",
    );
}

fn manifest_request_on_volumes(
    source: &Path,
    destination: &Path,
    allowed: &Path,
    media_id: &str,
    mode: &str,
    kind: &str,
    disk_key: &str,
    source_volume_id: &str,
    destination_volume_id: &str,
    entries: Vec<(&Path, &str)>,
) -> EnqueueManifestRequest {
    let mut request = manifest_request(
        source,
        destination,
        allowed,
        media_id,
        mode,
        kind,
        disk_key,
        entries,
    );
    request.source_volume_id = source_volume_id.to_string();
    request.destination_volume_id = destination_volume_id.to_string();
    request
}

/// Move روی همان Volume (هویت واقعی Volume برابر): جابجایی اتمی با rename؛
/// بدون کپی دوم، بدون فضای اضافه، بدون سطل بازیافت و با حفظ محتوا.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test24_same_volume_move_renames_without_copy_or_trash() {
    let (_dir, engine) = new_engine("t24", fast_config()).await;
    engine.set_finalizer(ok_finalizer());
    let trash_calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let calls_for_handler = trash_calls.clone();
    engine.set_trash_handler(Arc::new(move |ctx: transfer_engine::TrashContext| {
        let calls = calls_for_handler.clone();
        Box::pin(async move {
            calls.lock().unwrap().push(ctx.source_path);
            Ok(transfer_engine::TrashResult {
                trash_item_id: "unexpected".to_string(),
                trashed_path: String::new(),
            })
        })
    }));
    let root = TempDir::new("t24-files");
    let source = root.path().join("incoming");
    let dest_root = root.path().join("dest");
    let file = source.join("episode.mkv");
    let hash = make_file(&file, 192 * 1024, 73);
    let size = std::fs::metadata(&file).unwrap().len();
    #[cfg(unix)]
    let source_inode = {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(&file).unwrap().ino()
    };
    let req = manifest_request_on_volumes(
        &source,
        &dest_root,
        &dest_root,
        "same-vol-job",
        "move",
        "add_episodes",
        "disk-h",
        "vol:same-volume-24",
        "vol:same-volume-24",
        vec![(&file, "Season 01/episode.mkv")],
    );
    let job_id = engine.enqueue_manifest(req).await.unwrap();
    let reserved: i64 = sqlx::query_scalar(
        "SELECT reserved_bytes FROM storage_reservations WHERE job_id=?",
    )
    .bind(&job_id)
    .fetch_one(&engine.pool().clone())
    .await
    .unwrap();
    assert_eq!(reserved, 0, "same-volume rename needs no extra space reservation");
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    let destination = dest_root.join("Season 01/episode.mkv");
    assert_eq!(sha256_file(&destination), hash);
    assert!(!file.exists(), "the old path must be gone after the atomic rename");
    assert!(trash_calls.lock().unwrap().is_empty(), "same-volume move must not use Trash");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let destination_inode = std::fs::metadata(&destination).unwrap().ino();
        assert_eq!(destination_inode, source_inode, "rename keeps the same file inode");
    }
    let leftovers: Vec<_> = std::fs::read_dir(dest_root.join("Season 01"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert!(leftovers.is_empty(), "no copied temp files are created for a rename");
    engine.shutdown();
    print_metric(
        "24_same_volume_move_rename",
        size,
        &hash,
        Duration::from_millis(0),
        1,
        0,
        "atomic rename, no copy, no trash",
        "verified",
    );
}

/// برخورد نام مقصد در Move همان‌Volume: بازنویسی ممنوع، مبدأ و مقصد سالم می‌مانند.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test25_same_volume_move_conflict_never_overwrites() {
    let (_dir, engine) = new_engine("t25", fast_config()).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t25-files");
    let source = root.path().join("incoming");
    let dest_root = root.path().join("dest");
    let file = source.join("episode.mkv");
    let hash = make_file(&file, 128 * 1024, 74);
    let destination = dest_root.join("Season 01/episode.mkv");
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    std::fs::write(&destination, b"existing-other-content").unwrap();
    let req = manifest_request_on_volumes(
        &source,
        &dest_root,
        &dest_root,
        "same-vol-conflict",
        "move",
        "add_episodes",
        "disk-i",
        "vol:same-volume-25",
        "vol:same-volume-25",
        vec![(&file, "Season 01/episode.mkv")],
    );
    let job_id = engine.enqueue_manifest(req).await.unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "failed");
    assert!(file.is_file(), "source must stay intact on a conflict");
    assert_eq!(sha256_file(&file), hash);
    assert_eq!(
        std::fs::read(&destination).unwrap(),
        b"existing-other-content",
        "the existing destination must never be overwritten"
    );
    engine.shutdown();
}

/// هویت Volume متفاوت: مسیر کپی تأییدشده + انتقال مبدأ به سطل بازیافت حفظ می‌شود.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test26_different_volumes_still_copy_and_trash_source() {
    let (_dir, engine) = new_engine("t26", fast_config()).await;
    engine.set_finalizer(ok_finalizer());
    let root = TempDir::new("t26-files");
    let source = root.path().join("incoming");
    let dest_root = root.path().join("dest");
    let trash_root = root.path().join("trash");
    let file = source.join("episode.mkv");
    let hash = make_file(&file, 160 * 1024, 75);
    let size = std::fs::metadata(&file).unwrap().len();
    let trash_calls = Arc::new(Mutex::new(0usize));
    let calls_for_handler = trash_calls.clone();
    let trash_root_for_handler = trash_root.clone();
    engine.set_trash_handler(Arc::new(move |ctx: transfer_engine::TrashContext| {
        let calls = calls_for_handler.clone();
        let trash_root = trash_root_for_handler.clone();
        Box::pin(async move {
            let source_path = PathBuf::from(&ctx.source_path);
            let trash_path = trash_root.join(&ctx.job_id).join(&ctx.relative_path);
            std::fs::create_dir_all(trash_path.parent().unwrap()).unwrap();
            std::fs::rename(&source_path, &trash_path).map_err(|e| e.to_string())?;
            *calls.lock().unwrap() += 1;
            Ok(transfer_engine::TrashResult {
                trash_item_id: format!("trash-{}", ctx.job_id),
                trashed_path: trash_path.to_string_lossy().to_string(),
            })
        })
    }));
    let req = manifest_request_on_volumes(
        &source,
        &dest_root,
        &dest_root,
        "cross-vol-job",
        "move",
        "add_episodes",
        "disk-j",
        "vol:source-26",
        "vol:dest-26",
        vec![(&file, "Season 01/episode.mkv")],
    );
    let job_id = engine.enqueue_manifest(req).await.unwrap();
    let reserved: i64 = sqlx::query_scalar(
        "SELECT reserved_bytes FROM storage_reservations WHERE job_id=?",
    )
    .bind(&job_id)
    .fetch_one(&engine.pool().clone())
    .await
    .unwrap();
    assert_eq!(reserved as u64, size, "cross-volume move reserves the full copy size");
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    assert_eq!(sha256_file(&dest_root.join("Season 01/episode.mkv")), hash);
    assert!(!file.exists(), "the source must be moved to Trash");
    assert_eq!(*trash_calls.lock().unwrap(), 1);
    assert_eq!(sha256_file(&trash_root.join(&job_id).join("Season 01/episode.mkv")), hash);
    engine.shutdown();
}

/// بازیابی پس از قطع بین rename اتمیک و ثبت پایگاه‌داده: فایل در مقصد است و
/// مبدأ قدیمی وجود ندارد؛ کار بدون بازنویسی و بدون سطل بازیافت کامل می‌شود.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test27_same_volume_move_recovers_when_destination_already_moved() {
    let (_dir, engine) = new_engine("t27", fast_config()).await;
    engine.set_finalizer(ok_finalizer());
    let trash_calls = Arc::new(Mutex::new(0usize));
    let calls_for_handler = trash_calls.clone();
    engine.set_trash_handler(Arc::new(move |_ctx: transfer_engine::TrashContext| {
        let calls = calls_for_handler.clone();
        Box::pin(async move {
            *calls.lock().unwrap() += 1;
            Ok(transfer_engine::TrashResult {
                trash_item_id: "unexpected".to_string(),
                trashed_path: String::new(),
            })
        })
    }));
    let root = TempDir::new("t27-files");
    let source = root.path().join("incoming");
    let dest_root = root.path().join("dest");
    let file = source.join("episode.mkv");
    let hash = make_file(&file, 144 * 1024, 76);
    let destination = dest_root.join("Season 01/episode.mkv");
    let req = manifest_request_on_volumes(
        &source,
        &dest_root,
        &dest_root,
        "same-vol-recover",
        "move",
        "add_episodes",
        "disk-k",
        "vol:same-volume-27",
        "vol:same-volume-27",
        vec![(&file, "Season 01/episode.mkv")],
    );
    let job_id = engine.enqueue_manifest(req).await.unwrap();
    // Simulate a crash right after the atomic rename but before the DB update.
    // The pre-rename digest is committed independently of the done state.
    sqlx::query("UPDATE transfer_files SET sha256=? WHERE job_id=?")
        .bind(&hash).bind(&job_id).execute(engine.pool()).await.unwrap();
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    std::fs::rename(&file, &destination).unwrap();
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    let view = engine.get_job(&job_id).await.unwrap();
    assert_eq!(view.state, "completed", "error={}", view.error);
    assert_eq!(sha256_file(&destination), hash);
    assert!(!file.exists());
    assert_eq!(*trash_calls.lock().unwrap(), 0);
    engine.shutdown();
}

#[tokio::test]
async fn recovery_rejects_unproven_same_size_destination() {
    let (_db,engine)=new_engine("no-proof",fast_config()).await;
    engine.set_finalizer(ok_finalizer());
    let dir = TempDir::new("unproven");
    let source=dir.path().join("input");
    let dest=dir.path().join("output");
    let file=source.join("Movie.mkv");
    make_file(&file,4096,22);
    let req=manifest_request_on_volumes(&source,&dest,&dest,"unknown","move","add_episodes",
        "disk-proof","vol:proof","vol:proof",vec![(&file,"Movie.mkv")]);
    let id=engine.enqueue_manifest(req.clone()).await.unwrap();
    assert!(engine.enqueue_manifest(req).await.is_err());
    std::fs::rename(&file,source.join("original.mkv")).unwrap();
    let other=make_file(&dest.join("Movie.mkv"),4096,23);
    engine.start_queue().await.unwrap();
    engine.run_until_idle().await.unwrap();
    assert_ne!(engine.get_job(&id).await.unwrap().state,"completed");
    assert_eq!(sha256_file(&dest.join("Movie.mkv")),other);
    engine.shutdown();
}
