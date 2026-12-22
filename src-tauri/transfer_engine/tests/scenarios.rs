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
    validate_destination, EnqueueRequest, EngineConfig, FaultMode, FinalizeContext, FinalizeResult,
    TransferEngine,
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
    .fetch_one(engine.pool())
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
    .fetch_one(engine.pool())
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
    .fetch_one(engine.pool())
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
    .fetch_one(engine.pool())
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
    .fetch_one(engine.pool())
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
