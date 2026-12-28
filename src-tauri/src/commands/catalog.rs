//! موتور ایندکس کامل کاتالوگ فیلم‌۲مدیا و زردفیلم (`catalog_scraper`).
//!
//! * اجرای کامل و قابل‌ادامه‌ی کاتالوگ هر دو سایت در پس‌زمینه (صف در SQLite).
//! * پل کپچا با همان پوشه‌ی `state/captcha` که موتور کاتالوگ می‌خواند.
//! * همگام‌سازی خروجی `catalog/catalog.sqlite3` در پایگاه‌داده‌ی برنامه
//!   (`f2m_items`) تا رابط کاربری و پیشنهاددهنده با یک کوئری سریع بخوانند.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqlitePoolOptions};
use sqlx::{Connection, Row, SqlitePool};
use tauri::{Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

use super::film2media::{find_python, find_scraper_dir, pump_lines, F2mRunStart, RUN_EVENT};
use crate::state::AppState;

pub(crate) const CATALOG_DB: &str = "catalog.sqlite3";

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs() as i64)
        .unwrap_or(0)
}

fn is_catalog_root(path: &Path) -> bool {
    path.join("catalog_scraper").join("__main__.py").is_file()
}

/// ریشه‌ای که هم `catalog_scraper` و هم `scraper` در آن است.
pub fn find_catalog_root(app_dir: &Path) -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("CATALOG_ROOT") {
        let path = PathBuf::from(raw.trim());
        if is_catalog_root(&path) {
            return Some(path);
        }
    }
    if let Ok(raw) = std::env::var("F2M_SCRAPER_DIR") {
        let path = PathBuf::from(raw.trim());
        if let Some(parent) = path.parent() {
            if is_catalog_root(parent) {
                return Some(parent.to_path_buf());
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent().filter(|dir| is_catalog_root(dir)) {
            return Some(dir.to_path_buf());
        }
    }
    if let Some(scraper) = find_scraper_dir(app_dir) {
        if let Some(parent) = scraper.parent() {
            if is_catalog_root(parent) {
                return Some(parent.to_path_buf());
            }
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.clone());
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.to_path_buf());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe;
        for _ in 0..6 {
            if !dir.pop() {
                break;
            }
            candidates.push(dir.clone());
        }
    }
    candidates.into_iter().find(|path| is_catalog_root(path))
}

fn catalog_dir(state: &AppState) -> Result<PathBuf,String> {
    let settings = super::settings::load_settings(&state.app_dir);
    super::organizer::resolve_catalog_dir(&state.app_dir, &settings)
}

fn default_catalog_dir(state: &AppState) -> PathBuf {
    state.app_dir.join("catalog")
}

fn catalog_state_dir(state: &AppState) -> PathBuf {
    state.app_dir.join("state")
}

/// پوشه‌ی اسکرپرهای دستی (افزونه‌ها).
pub(crate) fn scraper_plugins_dir(state: &AppState) -> PathBuf {
    state.app_dir.join("scrapers")
}

/// آیا این شماره پروسه در سیستم‌عامل هنوز زنده است؟
/// فایل وضعیت ممکن است تازه باشد ولی پروسه مرده باشد (کرش/بسته‌شدن ناگهانی).
pub(crate) fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .creation_flags(0x0800_0000)
            .output();
        match output {
            Ok(out) => String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\"")),
            Err(_) => false,
        }
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
}

/// کشتن امن یک پروسه (با همه فرزندانش در ویندوز).
pub(crate) fn kill_pid(pid: u32, state_dir: &Path) {
    if !engine_process(pid, state_dir, true) {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let taskkill = std::env::var("SystemRoot")
            .map(|root| PathBuf::from(root).join("System32").join("taskkill.exe"))
            .unwrap_or_else(|_| PathBuf::from("taskkill.exe"));
        let _ = std::process::Command::new(&taskkill)
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// اگر موتور کاتالوگ هنوز در حال اجراست (حتی اگر برنامه بسته و باز شده باشد)،
/// شناسه پروسه‌ی آن را از فایل وضعیت برمی‌گرداند. فقط وقتی پروسه واقعاً زنده باشد.
pub(crate) fn active_catalog_pid(state_dir: &Path) -> Option<u32> {
    let path = state_dir.join("catalog_status.json");
    // Do not treat an old status file as "no engine": a long-running engine can
    // be busy in prepare/login/repair for a while. The PID is verified below by
    // its command line and private state directory, so PID reuse is still safe.
    let raw = std::fs::read_to_string(&path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let state = value.get("state").and_then(|item| item.as_str()).unwrap_or_default();
    if state == "idle" || state == "finished" || state == "stopped" {
        return None;
    }
    let pid = value
        .get("pid")
        .and_then(|item| item.as_u64())
        .and_then(|pid| u32::try_from(pid).ok())?;
    if !engine_process(pid, state_dir, false) {
        return None;
    }
    Some(pid)
}

/// شناسه پروسه ذخیره‌شده در فایل وضعیت (حتی اگر فایل تازه نباشد).
pub(crate) fn status_pid(state_dir: &Path) -> Option<u32> {
    let raw = std::fs::read_to_string(state_dir.join("catalog_status.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    value
        .get("pid")
        .and_then(|item| item.as_u64())
        .and_then(|pid| u32::try_from(pid).ok())
        .filter(|&pid| engine_process(pid, state_dir, false))
}

/// A PID can be reused. Match the module and the application's private work directory.
fn engine_process(pid: u32, state_dir: &Path, allow_legacy: bool) -> bool {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    if pid == 0 {
        return false;
    }
    let id = Pid::from_u32(pid);
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[id]),
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    let Some(process) = system.process(id) else { return false };
    let args = process.cmd();
    let module = |name: &str| args.windows(2).any(|p| p[0] == "-m" && p[1] == name);
    let option = |flag: &str, path: &Path| {
        args.windows(2).any(|p| p[0] == flag && Path::new(&p[1]) == path)
    };
    (module("catalog_scraper") && option("--state-dir", state_dir))
        || (allow_legacy && module("film2media")
            && state_dir.parent().is_some_and(|dir| option("--output-dir", &dir.join("f2m"))))
}

/// علامت‌زدن فایل وضعیت به‌عنوان «متوقف‌شده» بعد از درخواست توقف کاربر.
pub(crate) fn mark_stopped(state_dir: &Path) {
    let status_file = state_dir.join("catalog_status.json");
    if let Ok(raw) = std::fs::read_to_string(&status_file) {
        if let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(object) = value.as_object_mut() {
                object.insert(
                    "state".to_string(),
                    serde_json::Value::String("stopped".to_string()),
                );
                let _ = std::fs::write(&status_file, value.to_string());
            }
        }
    }
}

/// موتور کاتالوگی که از اجرای قبلی برنامه باقی مانده را هنگام راه‌اندازی متوقف کن
/// تا بدون درخواست کاربر ایندکس در پس‌زمینه اجرا نشود.
pub(crate) fn stop_orphan_engine(app_dir: &Path) {
    let state_dir = app_dir.join("state");
    let Some(pid) = active_catalog_pid(&state_dir) else {
        return;
    };
    kill_pid(pid, &state_dir);
    let status_file = state_dir.join("catalog_status.json");
    if let Ok(raw) = std::fs::read_to_string(&status_file) {
        if let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(object) = value.as_object_mut() {
                object.insert("state".to_string(), serde_json::Value::String("stopped".to_string()));
                let _ = std::fs::write(&status_file, value.to_string());
            }
        }
    }
}

pub(crate) async fn open_catalog_ro(db_path: &Path) -> Result<SqlitePool, String> {
    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .read_only(true)
        .busy_timeout(std::time::Duration::from_secs(5));
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|error| format!("اتصال به پایگاه‌داده کاتالوگ ناموفق بود: {error}"))
}

// ---------------------------------------------------------------------------
// status
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSiteStatus {
    pub key: String,
    pub label: String,
    pub active: bool,
    pub proxy_configured: bool,
    pub proxy_mode: String,
    pub login_required: bool,
    pub login_optional: bool,
    pub login_configured: bool,
    pub cookie_file: String,
    pub session_valid: bool,
    pub captcha_pending: bool,
    pub discovered: i64,
    pub parsed: i64,
    pub failed: i64,
    pub duplicate: i64,
    pub titles: i64,
    pub posters: i64,
    pub banners: i64,
    pub trailers: i64,
    pub links: i64,
    pub errors: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogStatus {
    pub available: bool,
    pub running: bool,
    pub state: String,
    pub site: String,
    pub message: String,
    pub catalog_dir: String,
    pub total_titles: i64,
    pub f2m_titles: i64,
    pub zard_titles: i64,
    pub both_titles: i64,
    pub links: i64,
    pub people: i64,
    pub f2m_discovered: i64,
    pub f2m_parsed: i64,
    pub f2m_failed: i64,
    pub f2m_duplicate: i64,
    pub zard_discovered: i64,
    pub zard_parsed: i64,
    pub zard_failed: i64,
    pub zard_duplicate: i64,
    pub progress_processed: i64,
    pub progress_failed: i64,
    pub progress_deduped: i64,
    pub complete_titles: i64,
    pub errors_open: i64,
    pub f2m_complete: i64,
    pub f2m_incomplete: i64,
    pub zard_complete: i64,
    pub zard_incomplete: i64,
    pub tmdb_complete: i64,
    pub tmdb_incomplete: i64,
    pub f2m_errors: i64,
    pub zard_errors: i64,
    pub tmdb_errors: i64,
    pub updated_at: String,
    pub site_statuses: Vec<CatalogSiteStatus>,
}

fn site_label_for(key: &str) -> &'static str {
    match key {
        "f2m" => "فیلم‌۲مدیا",
        "zard" => "زردفیلم",
        "zarfilm" => "زرفیلم",
        "hexdl" => "هکس‌دانلود",
        _ => "سایت",
    }
}

fn env_has_credentials(site: &str) -> bool {
    let prefix = site.to_uppercase();
    let user = std::env::var(format!("{prefix}_USERNAME")).unwrap_or_default();
    let pass = std::env::var(format!("{prefix}_PASSWORD")).unwrap_or_default();
    !user.trim().is_empty() && !pass.trim().is_empty()
}

async fn collect_site_statuses(
    state: &AppState,
    dir: &Path,
    db_path: &Path,
    running_site: &str,
    app_settings: &super::settings::SettingsFile,
) -> Vec<CatalogSiteStatus> {
    let state_dir = catalog_state_dir(state);
    let local_port = super::proxy::active_http_port(state);
    let captcha_file = state_dir.join("captcha").join("last.json");
    let captcha_info: serde_json::Value = std::fs::read_to_string(&captcha_file)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let captcha_site = captcha_info.get("site").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let captcha_fresh = std::fs::metadata(&captcha_file)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| now_secs() - (duration.as_secs() as i64) < 900)
        .unwrap_or(false)
        && !state_dir.join("captcha").join("code.txt").is_file();
    let keys = ["f2m", "zard", "zarfilm", "hexdl"];
    let mut statuses: Vec<CatalogSiteStatus> = keys
        .iter()
        .map(|key| {
            let cookie_path = state_dir.join(format!("cookies_{key}.json"));
            let session_valid = std::fs::read_to_string(&cookie_path)
                .ok()
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                .and_then(|value| value.as_object().cloned())
                .map(|map| map.keys().any(|name| name.to_lowercase().contains("logged_in")))
                .unwrap_or(false);
            let explicit = app_settings.site_proxies.get(*key).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
            let local_for_site = *key == "zarfilm"
                && app_settings.zarfilm_proxy_enabled.unwrap_or(true)
                && local_port.is_some();
            let proxy_mode = if let Some(url) = explicit {
                format!("custom:{url}")
            } else if local_for_site {
                format!("local:127.0.0.1:{}", local_port.unwrap_or(0))
            } else {
                String::new()
            };
            CatalogSiteStatus {
                key: key.to_string(),
                label: site_label_for(key).to_string(),
                active: running_site == *key,
                proxy_configured: !proxy_mode.is_empty(),
                proxy_mode,
                login_required: matches!(*key, "f2m" | "zard"),
                login_optional: *key == "zarfilm",
                login_configured: env_has_credentials(key),
                cookie_file: cookie_path.to_string_lossy().to_string(),
                session_valid,
                captcha_pending: captcha_fresh && captcha_site == *key,
                ..Default::default()
            }
        })
        .collect();
    if db_path.is_file() {
        if let Ok(pool) = open_catalog_ro(db_path).await {
            for item in statuses.iter_mut() {
                let key = item.key.clone();
                item.titles = sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(DISTINCT title_id) FROM sources WHERE site = ?",
                )
                .bind(&key)
                .fetch_one(&pool)
                .await
                .unwrap_or(0);
                if let Ok(rows) = sqlx::query(
                    "SELECT status, COUNT(*) AS c FROM items_state WHERE site = ? GROUP BY status",
                )
                .bind(&key)
                .fetch_all(&pool)
                .await
                {
                    for row in rows {
                        let name: String = row.try_get("status").unwrap_or_default();
                        let count: i64 = row.try_get("c").unwrap_or(0);
                        match name.as_str() {
                            "discovered" => item.discovered = count,
                            "parsed" => item.parsed = count,
                            "failed" => item.failed = count,
                            "duplicate" => item.duplicate = count,
                            _ => {}
                        }
                    }
                }
                item.posters = sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM assets a WHERE a.kind = 'poster' AND a.status = 'ok' AND COALESCE(a.file_path,'') <> '' AND EXISTS (SELECT 1 FROM sources s WHERE s.title_id = a.title_id AND s.site = ?)",
                )
                .bind(&key)
                .fetch_one(&pool)
                .await
                .unwrap_or(0);
                item.banners = sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM assets a WHERE a.kind = 'banner' AND a.status = 'ok' AND COALESCE(a.file_path,'') <> '' AND EXISTS (SELECT 1 FROM sources s WHERE s.title_id = a.title_id AND s.site = ?)",
                )
                .bind(&key)
                .fetch_one(&pool)
                .await
                .unwrap_or(0);
                item.trailers = sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM trailers tr WHERE tr.status IN ('ok','oversize') AND COALESCE(tr.file_path,'') <> '' AND EXISTS (SELECT 1 FROM sources s WHERE s.title_id = tr.title_id AND s.site = ?)",
                )
                .bind(&key)
                .fetch_one(&pool)
                .await
                .unwrap_or(0);
                item.links = sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM links l WHERE EXISTS (SELECT 1 FROM sources s WHERE s.title_id = l.title_id AND s.site = ?)",
                )
                .bind(&key)
                .fetch_one(&pool)
                .await
                .unwrap_or(0);
                item.errors = sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM errors WHERE status = 'open' AND site = ?",
                )
                .bind(&key)
                .fetch_one(&pool)
                .await
                .unwrap_or(0);
            }
            pool.close().await;
        }
    }
    let _ = dir;
    statuses
}

async fn scalar(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(sql)
        .fetch_one(pool)
        .await
        .unwrap_or(0)
}

pub async fn catalog_status_of(state: &AppState) -> CatalogStatus {
    let root = find_catalog_root(&state.app_dir);
    let python = find_python(&state.app_dir);
    let tracked = state
        .f2m_pid
        .lock()
        .map(|guard| guard.is_some())
        .unwrap_or(false);
    let running = tracked || active_catalog_pid(&catalog_state_dir(state)).is_some();
    let dir = match catalog_dir(state) {
        Ok(dir) => dir,
        Err(message) => return CatalogStatus { running, message, state:"unavailable".into(), ..Default::default() },
    };
    let db_path = dir.join(CATALOG_DB);

    let mut status = CatalogStatus {
        available: root.is_some() && python.is_some(),
        running,
        catalog_dir: dir.to_string_lossy().to_string(),
        ..Default::default()
    };

    // آخرین وضعیت زنده‌ی موتور (فایل catalog_status.json)
    let status_file = catalog_state_dir(state).join("catalog_status.json");
    if let Ok(raw) = std::fs::read_to_string(&status_file) {
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
        status.state = value
            .get("state")
            .and_then(|item| item.as_str())
            .unwrap_or_default()
            .to_string();
        status.site = value
            .get("site")
            .and_then(|item| item.as_str())
            .unwrap_or_default()
            .to_string();
        status.updated_at = value
            .get("updated_at")
            .and_then(|item| item.as_str())
            .unwrap_or_default()
            .to_string();
        if let Some(progress) = value.get("progress") {
            status.progress_processed = progress
                .get("processed")
                .and_then(|item| item.as_i64())
                .unwrap_or(0);
            status.progress_failed = progress
                .get("failed")
                .and_then(|item| item.as_i64())
                .unwrap_or(0);
            status.progress_deduped = progress
                .get("deduped")
                .and_then(|item| item.as_i64())
                .unwrap_or(0);
        }
    }

    if db_path.is_file() {
        if let Ok(pool) = open_catalog_ro(&db_path).await {
            status.total_titles = scalar(&pool, "SELECT COUNT(*) FROM titles").await;
            status.links = scalar(&pool, "SELECT COUNT(*) FROM links").await;
            status.people = scalar(&pool, "SELECT COUNT(*) FROM people").await;
            if let Ok(rows) = sqlx::query(
                "SELECT site, COUNT(DISTINCT title_id) AS c FROM sources GROUP BY site",
            )
            .fetch_all(&pool)
            .await
            {
                for row in rows {
                    let site: String = row.try_get("site").unwrap_or_default();
                    let count: i64 = row.try_get("c").unwrap_or(0);
                    match site.as_str() {
                        "f2m" => status.f2m_titles = count,
                        "zard" => status.zard_titles = count,
                        _ => {}
                    }
                }
            }
            if let Ok(rows) = sqlx::query(
                "SELECT site, status, COUNT(*) AS c FROM items_state GROUP BY site, status",
            )
            .fetch_all(&pool)
            .await
            {
                for row in rows {
                    let site: String = row.try_get("site").unwrap_or_default();
                    let state_name: String = row.try_get("status").unwrap_or_default();
                    let count: i64 = row.try_get("c").unwrap_or(0);
                    match (site.as_str(), state_name.as_str()) {
                        ("f2m", "discovered") => status.f2m_discovered = count,
                        ("f2m", "parsed") => status.f2m_parsed = count,
                        ("f2m", "failed") => status.f2m_failed = count,
                        ("f2m", "duplicate") => status.f2m_duplicate = count,
                        ("zard", "discovered") => status.zard_discovered = count,
                        ("zard", "parsed") => status.zard_parsed = count,
                        ("zard", "failed") => status.zard_failed = count,
                        ("zard", "duplicate") => status.zard_duplicate = count,
                        _ => {}
                    }
                }
            }
            status.both_titles = scalar(
                &pool,
                "SELECT COUNT(*) FROM (SELECT title_id FROM sources WHERE site = 'f2m' INTERSECT SELECT title_id FROM sources WHERE site = 'zard')",
            )
            .await;
            status.complete_titles = scalar(
                &pool,
                "SELECT COUNT(*) FROM v_catalog WHERE is_complete = 1",
            )
            .await;
            status.errors_open = scalar(
                &pool,
                "SELECT COUNT(*) FROM errors WHERE status = 'open'",
            )
            .await;
            status.f2m_complete = scalar(
                &pool,
                "SELECT COUNT(DISTINCT t.id) FROM v_catalog t JOIN sources s ON s.title_id = t.id WHERE s.site = 'f2m' AND t.is_complete = 1",
            )
            .await;
            status.f2m_incomplete = scalar(
                &pool,
                "SELECT COUNT(DISTINCT t.id) FROM v_catalog t JOIN sources s ON s.title_id = t.id WHERE s.site = 'f2m' AND t.is_complete = 0",
            )
            .await;
            status.zard_complete = scalar(
                &pool,
                "SELECT COUNT(DISTINCT t.id) FROM v_catalog t JOIN sources s ON s.title_id = t.id WHERE s.site = 'zard' AND t.is_complete = 1",
            )
            .await;
            status.zard_incomplete = scalar(
                &pool,
                "SELECT COUNT(DISTINCT t.id) FROM v_catalog t JOIN sources s ON s.title_id = t.id WHERE s.site = 'zard' AND t.is_complete = 0",
            )
            .await;
            status.tmdb_complete = scalar(
                &pool,
                "SELECT COUNT(*) FROM v_catalog v JOIN titles t ON t.id=v.id
                 WHERE v.is_complete=1 AND COALESCE(t.tmdb_id,'') <> ''
                 AND EXISTS (SELECT 1 FROM sources s WHERE s.title_id=t.id AND s.site='tmdb' AND s.item_status='parsed')",
            )
            .await;
            status.tmdb_incomplete = scalar(
                &pool,
                "SELECT COUNT(*) FROM v_catalog v JOIN titles t ON t.id=v.id
                 WHERE v.is_complete=0 AND COALESCE(t.tmdb_id,'') <> ''
                 AND EXISTS (SELECT 1 FROM sources s WHERE s.title_id=t.id AND s.site='tmdb' AND s.item_status='parsed')",
            )
            .await;
            status.f2m_errors = scalar(
                &pool,
                "SELECT COUNT(*) FROM errors WHERE status = 'open' AND site = 'f2m'",
            )
            .await;
            status.zard_errors = scalar(
                &pool,
                "SELECT COUNT(*) FROM errors WHERE status = 'open' AND site = 'zard'",
            )
            .await;
            status.tmdb_errors = scalar(
                &pool,
                "SELECT COUNT(*) FROM errors WHERE status = 'open' AND stage = 'tmdb'",
            )
            .await;
            pool.close().await;
        }
    }

    let app_settings = super::settings::load_settings(&state.app_dir);
    status.site_statuses =
        collect_site_statuses(state, &dir, &db_path, &status.site, &app_settings).await;

    status.message = match (status.available, running) {
        (false, _) => "موتور کاتالوگ یا پایتون پیدا نشد.".to_string(),
        (true, true) => "ایندکس کامل در حال اجراست...".to_string(),
        (true, false) => "موتور کاتالوگ آماده است.".to_string(),
    };
    if !running && !status.state.is_empty() && status.state != "idle" && status.state != "starting" {
        // اجرای قبلی نیمه‌کاره مانده؛ صف دست‌نخورده است و با اجرای بعدی ادامه می‌یابد.
        status.message = "اجرای قبلی متوقف شد؛ با زدن دکمه، از همان‌جا ادامه می‌دهد.".to_string();
    }
    status
}

#[tauri::command]
pub async fn catalog_status(state: tauri::State<'_, AppState>) -> Result<CatalogStatus, String> {
    Ok(catalog_status_of(&state).await)
}

// ---------------------------------------------------------------------------
// sync catalog.sqlite3 -> app database (f2m_items)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSyncResult {
    pub ok: bool,
    pub items: i64,
    pub f2m: i64,
    pub zard: i64,
    pub both: i64,
    pub new_items: i64,
    pub message: String,
}

fn json_text_list(raw: Option<String>) -> String {
    let values: Vec<String> = raw
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| value.as_array().cloned())
        .map(|items| {
            items
                .into_iter()
                .filter_map(|item| match item {
                    serde_json::Value::String(text) => Some(text),
                    serde_json::Value::Object(map) => map
                        .get("fa")
                        .or_else(|| map.get("name_en"))
                        .or_else(|| map.get("iso"))
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    serde_json::to_string(&values).unwrap_or_else(|_| "[]".to_string())
}

fn abs_catalog_path(catalog_dir: &Path, rel: Option<String>) -> Option<String> {
    let rel = rel?;
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = Path::new(trimmed);
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        catalog_dir.join(path)
    };
    Some(absolute.to_string_lossy().to_string())
}

fn opt_text(row: &sqlx::sqlite::SqliteRow, column: &str) -> Option<String> {
    row.try_get::<Option<String>, _>(column)
        .ok()
        .flatten()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// خواندن تغییرات کاتالوگ و نوشتن اتمیک در `f2m_items` (آینه‌ی کامل کاتالوگ).
pub async fn sync_catalog(
    pool: &SqlitePool,
    catalog_dir: &Path,
) -> Result<CatalogSyncResult, String> {
    let db_path = catalog_dir.join(CATALOG_DB);
    if !db_path.is_file() {
        return Ok(CatalogSyncResult {
            ok: false,
            message: "پایگاه‌داده کاتالوگ هنوز ساخته نشده است.".to_string(),
            ..Default::default()
        });
    }
    let catalog = open_catalog_ro(&db_path).await?;
    // کاتالوگ قدیمی (اسکیما ۱) ممکن است ستون‌های جدید دوبله/زیرنویس/خلاصه کامل را نداشته باشد.
    let catalog_columns: HashSet<String> = sqlx::query("PRAGMA table_info(titles)")
        .fetch_all(&catalog)
        .await
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row.try_get::<String, _>("name").ok())
                .collect()
        })
        .unwrap_or_default();
    let col = |name: &str| {
        if catalog_columns.contains(name) {
            format!("t.{name}")
        } else {
            "NULL".to_string()
        }
    };
    let title_sql = format!(
        "SELECT t.id, t.type, t.title_fa, t.title_en, t.year, t.imdb_rating, t.status,
                t.synopsis_short, {} AS synopsis_full, {} AS plot_fa, t.genres, t.countries,
                t.directors, {} AS writers, t.languages,
                {} AS has_dub, {} AS has_hardsub, {} AS has_sub,
                {} AS audio_langs, {} AS subtitle_langs,
                {} AS is_animation, {} AS animation_type,
                {} AS is_anime, {} AS anime_type, {} AS is_iranian, {} AS media_type,
                t.updated_at AS updated_at, t.first_seen,
                (SELECT s.site FROM sources s WHERE s.title_id = t.id AND s.site = 'f2m' LIMIT 1) AS on_f2m,
                (SELECT s.site FROM sources s WHERE s.title_id = t.id AND s.site = 'zard' LIMIT 1) AS on_zard,
                (SELECT group_concat(DISTINCT s.site) FROM sources s WHERE s.title_id = t.id) AS sites,
                (SELECT s.url FROM sources s WHERE s.title_id = t.id
                   ORDER BY CASE WHEN s.site = 'f2m' THEN 0 ELSE 1 END LIMIT 1) AS source_url,
                (SELECT a.file_path FROM assets a WHERE a.title_id = t.id AND a.kind = 'poster' AND a.status = 'ok' LIMIT 1) AS poster_file,
                (SELECT a.source_url FROM assets a WHERE a.title_id = t.id AND a.kind = 'poster' LIMIT 1) AS poster_url,
                (SELECT a.file_path FROM assets a WHERE a.title_id = t.id AND a.kind IN ('banner','backdrop')
                 AND a.status = 'ok' ORDER BY CASE a.kind WHEN 'banner' THEN 0 ELSE 1 END LIMIT 1) AS banner_file,
                (SELECT tr.file_path FROM trailers tr WHERE tr.title_id = t.id AND tr.status IN ('ok','oversize')
                    AND COALESCE(tr.file_path,'') <> '' LIMIT 1) AS trailer_file,
                (SELECT COUNT(*) FROM links l WHERE l.title_id = t.id) AS links_count
         FROM titles t",
        col("synopsis_full"),
        col("plot_fa"),
        col("writers"),
        col("has_dub"),
        col("has_hardsub"),
        col("has_sub"),
        col("audio_langs"),
        col("subtitle_langs"),
        col("is_animation"),
        col("animation_type"),
        col("is_anime"),
        col("anime_type"),
        col("is_iranian"),
        col("media_type"),
    );
    let title_rows = sqlx::query(&title_sql)
    .fetch_all(&catalog)
    .await
    .map_err(|error| format!("خواندن عنوان‌های کاتالوگ ناموفق بود: {error}"))?;

    // بازیگران از جدول رابطه‌ای; کارگردان‌ها از ستون JSON عنوان.
    let mut cast_map: HashMap<String, Vec<String>> = HashMap::new();
    if let Ok(rows) = sqlx::query(
        "SELECT tp.title_id, p.name_en FROM title_people tp
         JOIN people p ON p.id = tp.person_id
         WHERE tp.role_type = 'actor'
         ORDER BY tp.title_id, tp.billing_order",
    )
    .fetch_all(&catalog)
    .await
    {
        for row in rows {
            let title_id: String = row.try_get("title_id").unwrap_or_default();
            let name: String = row.try_get("name_en").unwrap_or_default();
            if !name.is_empty() {
                let list = cast_map.entry(title_id).or_default();
                if !list.iter().any(|item| item == &name) {
                    list.push(name);
                }
            }
        }
    }
    catalog.close().await;

    if title_rows.is_empty() {
        return Ok(CatalogSyncResult {
            ok: true,
            message: "کاتالوگ هنوز عنوانی ندارد.".to_string(),
            ..Default::default()
        });
    }

    let existing_ids: HashSet<String> =
        sqlx::query_scalar::<_, String>("SELECT id FROM f2m_items")
            .fetch_all(pool)
            .await
            .unwrap_or_default()
            .into_iter()
            .collect();

    let now = now_secs();
    let mut tx = pool
        .begin()
        .await
        .map_err(|error| format!("شروع تراکنش ناموفق بود: {error}"))?;

    let mut kept: HashSet<String> = HashSet::with_capacity(title_rows.len());
    let mut f2m = 0_i64;
    let mut zard = 0_i64;
    let mut both = 0_i64;
    let mut new_items = 0_i64;

    for row in &title_rows {
        let id: String = row.try_get("id").unwrap_or_default();
        if id.is_empty() {
            continue;
        }
        kept.insert(id.clone());
        let on_f2m = opt_text(row, "on_f2m").is_some();
        let on_zard = opt_text(row, "on_zard").is_some();
        let sites_raw = opt_text(row, "sites").unwrap_or_default();
        let site_keys: Vec<&str> = sites_raw
            .split(',')
            .map(|item| item.trim())
            .filter(|item| !item.is_empty())
            .collect();
        let site = match (on_f2m, on_zard) {
            (true, true) => {
                both += 1;
                "both".to_string()
            }
            (false, true) => {
                zard += 1;
                "zard".to_string()
            }
            (true, false) => {
                f2m += 1;
                "f2m".to_string()
            }
            _ => site_keys
                .first()
                .map(|item| item.to_string())
                .unwrap_or_else(|| "f2m".to_string()),
        };
        if !existing_ids.contains(&id) {
            new_items += 1;
        }

        let title_fa = opt_text(row, "title_fa");
        let title_en = opt_text(row, "title_en");
        let title = title_fa.clone().or(title_en.clone()).unwrap_or_default();
        let kind = opt_text(row, "type").unwrap_or_else(|| "movie".to_string());
        let status = opt_text(row, "status").unwrap_or_else(|| "completed".to_string());
        let synopsis = opt_text(row, "synopsis_short").unwrap_or_default();
        let poster_file = opt_text(row, "poster_file")
            .and_then(|path| super::organizer::resolve_asset_path(catalog_dir,&path));
        let poster_url = opt_text(row, "poster_url");
        let banner_file = opt_text(row, "banner_file")
            .and_then(|path| super::organizer::resolve_asset_path(catalog_dir,&path));
        let trailer_file = abs_catalog_path(catalog_dir, opt_text(row, "trailer_file"))
            .filter(|path| rel_file_on_disk(catalog_dir, path));
        let genres_json = json_text_list(opt_text(row, "genres"));
        let countries_json = json_text_list(opt_text(row, "countries"));
        let directors_json = json_text_list(opt_text(row, "directors"));
        let languages_json = json_text_list(opt_text(row, "languages"));
        let writers_json = json_text_list(opt_text(row, "writers"));
        let media_type = opt_text(row, "media_type").unwrap_or_else(|| kind.clone());
        let plot_fa = opt_text(row, "plot_fa").or_else(|| opt_text(row, "synopsis_full"));
        let animation_type = opt_text(row, "animation_type");
        let is_iranian = row.try_get::<Option<i64>, _>("is_iranian").ok().flatten().unwrap_or(0);
        let is_anime = row.try_get::<Option<i64>, _>("is_anime").ok().flatten().unwrap_or(0);
        let is_animation = row.try_get::<Option<i64>, _>("is_animation").ok().flatten().unwrap_or(0);
        let cast_list = cast_map.get(&id).cloned().unwrap_or_default();
        let cast_json = serde_json::to_string(&cast_list).unwrap_or_else(|_| "[]".to_string());
        let links_count: i64 = row.try_get("links_count").unwrap_or(0);
        let year: Option<i64> = row.try_get("year").ok().flatten();
        let imdb_rating: Option<f64> = row.try_get("imdb_rating").ok().flatten();
        let updated_at = opt_text(row, "updated_at").or_else(|| opt_text(row, "first_seen"));
        let source_url = opt_text(row, "source_url").unwrap_or_default();
        let images_count = (poster_file.is_some() as i64) + (banner_file.is_some() as i64);
        let trailers_count = trailer_file.is_some() as i64;
        let payload = serde_json::json!({
            "site": &site,
            "titleFa": title_fa,
            "titleEn": title_en,
            "linksCount": links_count,
            "has1080": false,
            "sourceUrl": source_url,
            "hasDub": row.try_get::<Option<i64>, _>("has_dub").ok().flatten().unwrap_or(0) != 0,
            "hasHardsub": row.try_get::<Option<i64>, _>("has_hardsub").ok().flatten().unwrap_or(0) != 0,
            "hasSub": row.try_get::<Option<i64>, _>("has_sub").ok().flatten().unwrap_or(0) != 0,
            "audioLangs": json_text_list(opt_text(row, "audio_langs")),
            "subtitleLangs": json_text_list(opt_text(row, "subtitle_langs")),
            "synopsisFull": opt_text(row, "synopsis_full"),
            "plotFa": plot_fa,
            "mediaType": media_type,
            "isAnimation": is_animation != 0,
            "animationType": animation_type,
            "isAnime": is_anime != 0,
            "animeType": opt_text(row, "anime_type"),
            "isIranian": is_iranian != 0,
            "writers": writers_json,
            "genres": genres_json,
            "countries": countries_json,
            "directors": directors_json,
            "sites": site_keys,
        });

        sqlx::query(
            "INSERT INTO f2m_items (
                id, source_url, title, original_title, kind, year, imdb_rating, duration, quality,
                status, overview, genres_json, countries_json, directors_json, cast_json,
                languages_json, poster_id, poster_path, backdrop_path, trailer_path,
                images_count, trailers_count, payload_json, updated_at, scraped_at, imported_at,
                site, poster_url, links_count, is_iranian, is_anime, animation_type, media_type
             ) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)
             ON CONFLICT(id) DO UPDATE SET
                source_url=excluded.source_url, title=excluded.title,
                original_title=excluded.original_title, kind=excluded.kind, year=excluded.year,
                imdb_rating=excluded.imdb_rating, status=excluded.status, overview=excluded.overview,
                genres_json=excluded.genres_json, countries_json=excluded.countries_json,
                directors_json=excluded.directors_json, cast_json=excluded.cast_json,
                languages_json=excluded.languages_json,
                poster_path=COALESCE(excluded.poster_path,f2m_items.poster_path),
                backdrop_path=COALESCE(excluded.backdrop_path,f2m_items.backdrop_path),
                trailer_path=excluded.trailer_path,
                images_count=(COALESCE(excluded.poster_path,f2m_items.poster_path) IS NOT NULL)
                    + (COALESCE(excluded.backdrop_path,f2m_items.backdrop_path) IS NOT NULL),
                trailers_count=excluded.trailers_count,
                payload_json=excluded.payload_json, updated_at=excluded.updated_at,
                scraped_at=excluded.scraped_at, imported_at=excluded.imported_at,
                site=excluded.site, poster_url=COALESCE(NULLIF(excluded.poster_url,''),f2m_items.poster_url),
                links_count=excluded.links_count, is_iranian=excluded.is_iranian,
                is_anime=excluded.is_anime, animation_type=excluded.animation_type,
                media_type=excluded.media_type",
        )
        .bind(&id)
        .bind(&source_url)
        .bind(&title)
        .bind(&title_en)
        .bind(&kind)
        .bind(year)
        .bind(imdb_rating)
        .bind("")
        .bind("")
        .bind(&status)
        .bind(&synopsis)
        .bind(&genres_json)
        .bind(&countries_json)
        .bind(&directors_json)
        .bind(&cast_json)
        .bind(&languages_json)
        .bind(Option::<String>::None)
        .bind(&poster_file)
        .bind(&banner_file)
        .bind(&trailer_file)
        .bind(images_count)
        .bind(trailers_count)
        .bind(payload.to_string())
        .bind(&updated_at)
        .bind(&updated_at)
        .bind(now)
        .bind(&site)
        .bind(&poster_url)
        .bind(links_count)
        .bind(if is_iranian != 0 { 1_i64 } else { 0_i64 })
        .bind(if is_anime != 0 { 1_i64 } else { 0_i64 })
        .bind(&animation_type)
        .bind(&media_type)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("ذخیره اثر کاتالوگ ناموفق بود: {error}"))?;
    }

    for old_id in existing_ids.iter().filter(|id| !kept.contains(*id)) {
        sqlx::query("DELETE FROM f2m_items WHERE id = ?")
            .bind(old_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| format!("حذف اثر قدیمی ناموفق بود: {error}"))?;
    }

    tx.commit()
        .await
        .map_err(|error| format!("ثبت نهایی همگام‌سازی ناموفق بود: {error}"))?;

    Ok(CatalogSyncResult {
        ok: true,
        items: kept.len() as i64,
        f2m,
        zard,
        both,
        new_items,
        message: format!(
            "کاتالوگ همگام شد: {} اثر ({} از فیلم‌۲مدیا، {} از زردفیلم، {} مشترک)",
            kept.len(),
            f2m,
            zard,
            both
        ),
    })
}

#[tauri::command]
pub async fn catalog_sync(state: tauri::State<'_, AppState>) -> Result<CatalogSyncResult, String> {
    sync_catalog(&state.pool, &catalog_dir(&state)?).await
}

// ---------------------------------------------------------------------------
// manual scraper plugins (imported by the user)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScraperPluginInfo {
    pub file: String,
    pub key: String,
    pub label: String,
    pub format: String,
    pub ok: bool,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScraperPluginsResult {
    pub plugins: Vec<ScraperPluginInfo>,
    pub dir: String,
    pub message: String,
}

async fn list_plugins_impl(state: &AppState) -> Result<ScraperPluginsResult, String> {
    let root = find_catalog_root(&state.app_dir)
        .ok_or_else(|| "پوشه موتور کاتالوگ (catalog_scraper) پیدا نشد.".to_string())?;
    let python = find_python(&state.app_dir)
        .ok_or_else(|| "پایتون پیدا نشد؛ پایتون ۳ را نصب کنید.".to_string())?;
    let dir = scraper_plugins_dir(state);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|error| format!("ساخت پوشه افزونه‌ها ناموفق بود: {error}"))?;
    let separator = if cfg!(windows) { ";" } else { ":" };
    let python_path = match std::env::var("PYTHONPATH") {
        Ok(existing) if !existing.trim().is_empty() => {
            format!("{}{separator}{existing}", root.display())
        }
        _ => root.to_string_lossy().to_string(),
    };
    let mut command = tokio::process::Command::new(&python);
    command
        .current_dir(&root)
        .env("PYTHONPATH", &python_path)
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .arg("-m")
        .arg("catalog_scraper")
        .arg("plugins")
        .arg("--json")
        .arg("--plugins-dir")
        .arg(&dir)
        .arg("--catalog-dir")
        .arg(catalog_dir(state)?)
        .arg("--state-dir")
        .arg(catalog_state_dir(state));
    #[cfg(windows)]
    {
        command.creation_flags(0x0800_0000);
    }
    let output = command
        .output()
        .await
        .map_err(|error| format!("اجرای بررسی افزونه‌ها ناموفق بود: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let raw = stdout
        .lines()
        .rev()
        .find(|line| line.trim_start().starts_with('['))
        .ok_or_else(|| {
            let detail = stderr.trim();
            if detail.is_empty() {
                "خروجی بررسی افزونه‌ها خوانده نشد.".to_string()
            } else {
                detail.chars().take(400).collect()
            }
        })?;
    let items: Vec<serde_json::Value> = serde_json::from_str(raw)
        .map_err(|error| format!("خروجی بررسی افزونه‌ها نامعتبر بود: {error}"))?;
    let plugins = items
        .into_iter()
        .map(|item| {
            let path = item.get("path").and_then(|v| v.as_str()).unwrap_or_default();
            let file = path
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or_default()
                .to_string();
            ScraperPluginInfo {
                file,
                key: item.get("key").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
                label: item.get("label").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
                format: item.get("format").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
                ok: item.get("ok").and_then(|v| v.as_bool()).unwrap_or(false),
                error: item.get("error").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
            }
        })
        .collect::<Vec<_>>();
    let valid = plugins.iter().filter(|item| item.ok).count();
    let message = if plugins.is_empty() {
        "هنوز افزونه‌ای نصب نشده است.".to_string()
    } else {
        format!("{} افزونه نصب شده ({} معتبر).", plugins.len(), valid)
    };
    Ok(ScraperPluginsResult {
        plugins,
        dir: dir.to_string_lossy().to_string(),
        message,
    })
}

#[tauri::command]
pub async fn scraper_plugins_list(
    state: tauri::State<'_, AppState>,
) -> Result<ScraperPluginsResult, String> {
    list_plugins_impl(&state).await
}

#[tauri::command]
pub async fn scraper_plugin_import(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Option<ScraperPluginsResult>, String> {
    let picked = app
        .dialog()
        .file()
        .set_title("انتخاب فایل افزونه اسکرپر")
        .add_filter("افزونه اسکرپر", &["py", "yaml", "yml", "json"])
        .blocking_pick_file();
    let Some(file_path) = picked else {
        return Ok(None);
    };
    let source = file_path
        .into_path()
        .map_err(|error| format!("مسیر انتخاب‌شده معتبر نیست: {error}"))?;
    let file_name = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "نام فایل معتبر نیست.".to_string())?
        .to_string();
    let extension = source
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_lowercase();
    if !["py", "yaml", "yml", "json"].contains(&extension.as_str()) {
        return Err("فقط فایل‌های .py، .yaml، .yml و .json قبول می‌شوند.".to_string());
    }
    let dir = scraper_plugins_dir(&state);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|error| format!("ساخت پوشه افزونه‌ها ناموفق بود: {error}"))?;
    let target = dir.join(&file_name);
    tokio::fs::copy(&source, &target)
        .await
        .map_err(|error| format!("کپی فایل افزونه ناموفق بود: {error}"))?;
    let result = list_plugins_impl(&state).await?;
    let entry = result.plugins.iter().find(|item| item.file == file_name);
    match entry {
        Some(item) if item.ok => Ok(Some(ScraperPluginsResult {
            message: format!("افزونه «{}» با موفقیت اضافه شد.", item.label),
            ..result
        })),
        other => {
            let _ = tokio::fs::remove_file(&target).await;
            let reason = other
                .map(|item| item.error.clone())
                .filter(|text| !text.is_empty())
                .unwrap_or_else(|| "فایل افزونه معتبر نیست.".to_string());
            Err(format!("افزونه اضافه نشد: {reason}"))
        }
    }
}

#[tauri::command]
pub async fn scraper_plugin_delete(
    state: tauri::State<'_, AppState>,
    file: String,
) -> Result<ScraperPluginsResult, String> {
    let name = Path::new(&file)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_string();
    if name.is_empty() || name != file {
        return Err("نام فایل افزونه معتبر نیست.".to_string());
    }
    let extension = Path::new(&name)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_lowercase();
    if !["py", "yaml", "yml", "json"].contains(&extension.as_str()) {
        return Err("فقط فایل‌های افزونه قابل حذف هستند.".to_string());
    }
    let target = scraper_plugins_dir(&state).join(&name);
    if target.is_file() {
        tokio::fs::remove_file(&target)
            .await
            .map_err(|error| format!("حذف افزونه ناموفق بود: {error}"))?;
    }
    list_plugins_impl(&state).await
}

// ---------------------------------------------------------------------------
// running the full catalog index
// ---------------------------------------------------------------------------
fn read_progress(state_dir: &Path) -> (i64, i64, i64) {
    let status_file = state_dir.join("catalog_status.json");
    let Ok(raw) = std::fs::read_to_string(status_file) else {
        return (0, 0, 0);
    };
    let value: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
    let progress = value.get("progress").cloned().unwrap_or_default();
    let get = |key: &str| progress.get(key).and_then(|item| item.as_i64()).unwrap_or(0);
    (get("processed"), get("failed"), get("deduped"))
}

#[tauri::command]
pub async fn catalog_run(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<F2mRunStart, String> {
    {
        let guard = state
            .f2m_pid
            .lock()
            .map_err(|_| "قفل اجرا در دسترس نیست.".to_string())?;
        if guard.is_some() {
            return Err("یک به‌روزرسانی در حال اجراست.".to_string());
        }
    }

    let root = find_catalog_root(&state.app_dir)
        .ok_or_else(|| "پوشه موتور کاتالوگ (catalog_scraper) پیدا نشد.".to_string())?;
    let python = find_python(&state.app_dir)
        .ok_or_else(|| "پایتون پیدا نشد؛ پایتون ۳ را نصب کنید.".to_string())?;

    let out_dir = catalog_dir(&state)?;
    let state_dir = catalog_state_dir(&state);
    if let Some(pid) = active_catalog_pid(&state_dir) {
        return Err(format!(
            "یک ایندکس کامل از قبل در حال اجراست (پروسه {pid}). اول آن را متوقف کنید."
        ));
    }
    let captcha_dir = state_dir.join("captcha");
    let plugins_dir = scraper_plugins_dir(&state);
    tokio::fs::create_dir_all(&out_dir)
        .await
        .map_err(|error| format!("ساخت پوشه کاتالوگ ناموفق بود: {error}"))?;
    tokio::fs::create_dir_all(&captcha_dir)
        .await
        .map_err(|error| format!("ساخت پوشه وضعیت ناموفق بود: {error}"))?;
    tokio::fs::create_dir_all(&plugins_dir)
        .await
        .map_err(|error| format!("ساخت پوشه افزونه‌ها ناموفق بود: {error}"))?;

    for stale in [
        captcha_dir.join("code.txt"),
        captcha_dir.join("last.json"),
        out_dir.join("run_status.json"),
        state_dir.join("catalog_status.json"),
        state.app_dir.join("f2m").join("captcha").join("last_captcha.json"),
        state.app_dir.join("f2m").join("captcha").join("code.txt"),
    ] {
        let _ = tokio::fs::remove_file(&stale).await;
    }

    let separator = if cfg!(windows) { ";" } else { ":" };
    let python_path = match std::env::var("PYTHONPATH") {
        Ok(existing) if !existing.trim().is_empty() => {
            format!("{}{separator}{existing}", root.display())
        }
        _ => root.to_string_lossy().to_string(),
    };

    let mut command = tokio::process::Command::new(&python);
    command
        .current_dir(&root)
        .env("PYTHONPATH", &python_path)
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUNBUFFERED", "1")
        .arg("-m")
        .arg("catalog_scraper")
        .arg("run-all")
        .arg("--continuous")
        .arg("--catalog-dir")
        .arg(&out_dir)
        .arg("--state-dir")
        .arg(&state_dir)
        .arg("--plugins-dir")
        .arg(&plugins_dir)
        .arg("--captcha-mode")
        .arg("file");
    // TMDB از پروکسی لوکال برنامه استفاده می‌کند و yt-dlp برای تریلرهای embed پاس داده می‌شود.
    let app_settings = super::settings::load_settings(&state.app_dir);
    if let Some(key) = app_settings
        .tmdb_api_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        command.env("TMDB_API_KEY", key);
    }
    if let Some(port) = super::proxy::active_http_port(&state) {
        command
            .arg("--tmdb-proxy")
            .arg(format!("http://127.0.0.1:{port}"));
    }
    if let Some(ytdlp) = super::trailers::resolve_ytdlp(&state.app_dir) {
        command.arg("--ytdlp").arg(ytdlp);
    }
    for (site, proxy_url) in &app_settings.site_proxies {
        if !proxy_url.trim().is_empty() {
            command.env(format!("CATALOG_PROXY_{}", site.to_uppercase()), proxy_url.trim());
        }
    }
    if !app_settings.site_proxies.contains_key("zarfilm")
        && app_settings.zarfilm_proxy_enabled.unwrap_or(true)
    {
        if let Some(port) = super::proxy::active_http_port(&state) {
            command.env("CATALOG_PROXY_ZARFILM", format!("http://127.0.0.1:{port}"));
        }
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        command.creation_flags(0x0800_0000);
    }

    let started_at = now_secs();
    sqlx::query("INSERT INTO f2m_runs (started_at, status, message) VALUES (?, 'running', '')")
        .bind(started_at)
        .execute(&state.pool)
        .await
        .map_err(|error| format!("ثبت اجرای جدید ناموفق بود: {error}"))?;
    let run_id: i64 = sqlx::query_scalar("SELECT last_insert_rowid()")
        .fetch_one(&state.pool)
        .await
        .map_err(|error| format!("شناسه اجرا خوانده نشد: {error}"))?;

    let mut child = command
        .spawn()
        .map_err(|error| format!("اجرای موتور کاتالوگ ناموفق بود: {error}"))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    if let Some(pid) = child.id() {
        if let Ok(mut guard) = state.f2m_pid.lock() {
            *guard = Some(pid);
        }
    }

    emit_line(
        &app,
        "ایندکس کامل کاتالوگ (فیلم‌۲مدیا + زردفیلم) آغاز شد...",
        "starting",
        true,
    );

    let app_handle = app.clone();
    let pool = state.pool.clone();
    let log_path = out_dir.join("catalog_run.log");

    tokio::spawn(async move {
        let mut lines: Vec<String> = Vec::new();
        if let Some(out) = stdout {
            pump_lines(out, &app_handle, &mut lines).await;
        }
        if let Some(err) = stderr {
            pump_lines(err, &app_handle, &mut lines).await;
        }

        let status = child.wait().await.ok();
        if let Ok(mut guard) = app_handle.state::<AppState>().f2m_pid.lock() {
            *guard = None;
        }
        // دکمه توقف باید فوراً پاک شود؛ همگام‌سازی پایگاه‌داده ممکن است طول بکشد.
        emit_line(
            &app_handle,
            "اجرا تمام شد؛ همگام‌سازی پایگاه‌داده در حال انجام است...",
            "syncing",
            false,
        );

        let (processed, failed, deduped) = read_progress(&state_dir);
        let sync = sync_catalog(&pool, &out_dir).await;
        let (new_items, message) = match sync {
            Ok(result) => (result.new_items, result.message),
            Err(error) => (0, error),
        };
        let exit_ok = status.map(|value| value.success()).unwrap_or(false);
        let message = if exit_ok {
            message
        } else {
            format!("اجرا ناتمام ماند (ادامه با اجرای بعدی). {message}")
        };

        let _ = tokio::fs::write(&log_path, lines.join("\n")).await;
        let _ = sqlx::query(
            "UPDATE f2m_runs SET finished_at = ?, status = ?, new_items = ?, found = ?,
                 processed = ?, skipped = ?, failed = ?, message = ? WHERE id = ?",
        )
        .bind(now_secs())
        .bind(if exit_ok { "finished" } else { "interrupted" })
        .bind(new_items)
        .bind(processed + failed + deduped)
        .bind(processed)
        .bind(deduped)
        .bind(failed)
        .bind(&message)
        .bind(run_id)
        .execute(&pool)
        .await;

        emit_line(
            &app_handle,
            &format!(
                "پایان: {} | آثار جدید: {} | پردازش‌شده: {} | تکراری ردشده: {}",
                if exit_ok { "موفق" } else { "متوقف" },
                new_items,
                processed,
                deduped
            ),
            if exit_ok { "finished" } else { "stopped" },
            false,
        );
    });

    Ok(F2mRunStart {
        started: true,
        message: "ایندکس کامل کاتالوگ در پس‌زمینه آغاز شد.".to_string(),
    })
}

fn emit_line(app: &tauri::AppHandle, line: &str, state: &str, running: bool) {
    #[derive(Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    struct CatalogProgress {
        line: String,
        state: String,
        running: bool,
    }
    let _ = app.emit(
        RUN_EVENT,
        CatalogProgress {
            line: line.to_string(),
            state: state.to_string(),
            running,
        },
    );
}

// ---------------------------------------------------------------------------
// errors list (shown in the UI "errors" tab)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogErrorItem {
    pub id: String,
    pub title_id: String,
    pub title_name: String,
    pub stage: String,
    pub site: String,
    pub url: String,
    pub message: String,
    pub attempts: i64,
    pub kind: String,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogErrorsResult {
    pub items: Vec<CatalogErrorItem>,
    pub open: i64,
    pub temporary: i64,
    pub permanent: i64,
    pub resolved: i64,
    pub by_stage: HashMap<String, i64>,
}

#[tauri::command]
pub async fn catalog_errors(
    state: tauri::State<'_, AppState>,
    status: Option<String>,
    stage: Option<String>,
    kind: Option<String>,
    limit: Option<i64>,
) -> Result<CatalogErrorsResult, String> {
    let mut result = CatalogErrorsResult::default();
    let db_path = catalog_dir(&state)?.join(CATALOG_DB);
    if !db_path.is_file() {
        return Ok(result);
    }
    let pool = open_catalog_ro(&db_path).await?;
    if scalar(&pool, "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'errors'").await == 0 {
        pool.close().await;
        return Ok(result);
    }
    let status_filter = status.unwrap_or_default();
    let stage_filter = stage.unwrap_or_default();
    let kind_filter = kind.unwrap_or_default();
    let limit = limit.unwrap_or(300).clamp(1, 2000);
    result.open = scalar(&pool, "SELECT COUNT(*) FROM errors WHERE status = 'open'").await;
    result.resolved = scalar(&pool, "SELECT COUNT(*) FROM errors WHERE status = 'resolved'").await;
    result.temporary = scalar(
        &pool,
        "SELECT COUNT(*) FROM errors WHERE status = 'open' AND kind = 'temporary'",
    )
    .await;
    result.permanent = scalar(
        &pool,
        "SELECT COUNT(*) FROM errors WHERE status = 'open' AND kind = 'permanent'",
    )
    .await;
    if let Ok(rows) = sqlx::query(
        "SELECT stage, COUNT(*) AS c FROM errors WHERE status = 'open' GROUP BY stage",
    )
    .fetch_all(&pool)
    .await
    {
        for row in rows {
            let name: String = row.try_get("stage").unwrap_or_default();
            let count: i64 = row.try_get("c").unwrap_or(0);
            result.by_stage.insert(name, count);
        }
    }
    if let Ok(rows) = sqlx::query(
        "SELECT id, COALESCE(title_id,'') AS title_id, COALESCE(title_name,'') AS title_name, \
                COALESCE(stage,'') AS stage, COALESCE(site,'') AS site, COALESCE(url,'') AS url, \
                COALESCE(message,'') AS message, COALESCE(attempts,0) AS attempts, \
                COALESCE(kind,'temporary') AS kind, COALESCE(status,'open') AS status, \
                COALESCE(created_at,'') AS created_at, COALESCE(updated_at,'') AS updated_at \
         FROM errors \
         WHERE (? = '' OR status = ?) AND (? = '' OR stage = ?) AND (? = '' OR kind = ?) \
         ORDER BY CASE status WHEN 'open' THEN 0 ELSE 1 END, updated_at DESC LIMIT ?",
    )
    .bind(&status_filter)
    .bind(&status_filter)
    .bind(&stage_filter)
    .bind(&stage_filter)
    .bind(&kind_filter)
    .bind(&kind_filter)
    .bind(limit)
    .fetch_all(&pool)
    .await
    {
        result.items = rows
            .into_iter()
            .map(|row| CatalogErrorItem {
                id: row.try_get("id").unwrap_or_default(),
                title_id: row.try_get("title_id").unwrap_or_default(),
                title_name: row.try_get("title_name").unwrap_or_default(),
                stage: row.try_get("stage").unwrap_or_default(),
                site: row.try_get("site").unwrap_or_default(),
                url: row.try_get("url").unwrap_or_default(),
                message: row.try_get("message").unwrap_or_default(),
                attempts: row.try_get("attempts").unwrap_or(0),
                kind: row.try_get("kind").unwrap_or_default(),
                status: row.try_get("status").unwrap_or_default(),
                created_at: row.try_get("created_at").unwrap_or_default(),
                updated_at: row.try_get("updated_at").unwrap_or_default(),
            })
            .collect();
    }
    pool.close().await;
    Ok(result)
}

#[tauri::command]
pub async fn catalog_errors_retry(
    state: tauri::State<'_, AppState>,
) -> Result<CatalogErrorsResult, String> {
    let db_path = catalog_dir(&state)?.join(CATALOG_DB);
    if !db_path.is_file() {
        return Err("پایگاه‌داده کاتالوگ پیدا نشد.".to_string());
    }
    let options = SqliteConnectOptions::new()
        .filename(&db_path)
        .busy_timeout(std::time::Duration::from_secs(30));
    let mut conn = SqliteConnection::connect_with(&options)
        .await
        .map_err(|error| format!("اتصال به پایگاه‌داده کاتالوگ ناموفق بود: {error}"))?;
    let has_errors = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'errors'",
    )
    .fetch_one(&mut conn)
    .await
    .unwrap_or(0);
    let now = "strftime('%Y-%m-%dT%H:%M:%S+00:00','now')";
    if has_errors > 0 {
        let _ = sqlx::query(&format!(
            "UPDATE errors SET status = 'open', kind = 'temporary', attempts = 0, updated_at = {now} WHERE status <> 'resolved'"
        ))
        .execute(&mut conn)
        .await;
    }
    let _ = sqlx::query(&format!(
        "UPDATE items_state SET status = 'discovered', attempts = 0, lease_until = NULL, updated_at = {now} WHERE status = 'failed' OR (status = 'discovered' AND attempts > 0)"
    ))
    .execute(&mut conn)
    .await;
    let _ = sqlx::query(&format!(
        "UPDATE trailers SET status = 'pending', error_kind = '', updated_at = {now} WHERE status IN ('failed','unverified','missing') AND COALESCE(error_kind,'') <> 'permanent'"
    ))
    .execute(&mut conn)
    .await;
    let _ = sqlx::query(&format!(
        "UPDATE assets SET status = 'pending', error_kind = '', updated_at = {now} WHERE status = 'failed'"
    ))
    .execute(&mut conn)
    .await;
    let _ = sqlx::query("DELETE FROM sources WHERE site = 'tmdb' AND url LIKE '%not-found%'")
        .execute(&mut conn)
        .await;
    let _ = conn.close().await;
    catalog_errors(state, None, None, None, Some(300)).await
}

// ---------------------------------------------------------------------------
// storage directory (portable, user configurable)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogStorageReport {
    pub storage_dir: String,
    pub default_dir: String,
    pub is_default: bool,
    pub legacy_dir: String,
    pub legacy_exists: bool,
    pub db_path: String,
    pub db_exists: bool,
    pub titles: i64,
    pub movies: i64,
    pub series: i64,
    pub iranian_titles: i64,
    pub posters_ok: i64,
    pub posters_on_disk: i64,
    pub posters_pending: i64,
    pub posters_failed: i64,
    pub trailers_ok: i64,
    pub trailers_on_disk: i64,
    pub trailers_pending: i64,
    pub trailers_failed: i64,
    pub missing_files: i64,
    pub needing_repair: i64,
    pub titles_complete: i64,
    pub errors_open: i64,
    pub errors_temporary: i64,
    pub errors_permanent: i64,
    pub moved_files: i64,
    pub moved_bytes: i64,
    pub message: String,
}

fn rel_file_on_disk(catalog_dir: &Path, rel: &str) -> bool {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return false;
    }
    let path = Path::new(trimmed);
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        catalog_dir.join(path)
    };
    std::fs::metadata(&absolute)
        .map(|meta| meta.is_file() && meta.len() > 0)
        .unwrap_or(false)
}

async fn storage_report_impl(state: &AppState) -> CatalogStorageReport {
    let settings = super::settings::load_settings(&state.app_dir);
    let location = super::data_manager::resolve_catalog(&state.app_dir, &settings);
    let dir = location.dir;
    if location.state != "ok" {
        return CatalogStorageReport { storage_dir: dir.to_string_lossy().into_owned(), message:location.message,
            default_dir:default_catalog_dir(state).to_string_lossy().into_owned(), ..Default::default() };
    }
    let default_dir = default_catalog_dir(state);
    let db_path = dir.join(CATALOG_DB);
    let legacy_exists = dir != default_dir
        && default_dir.is_dir()
        && std::fs::read_dir(&default_dir)
            .map(|mut entries| entries.next().is_some())
            .unwrap_or(false);
    let mut report = CatalogStorageReport {
        storage_dir: dir.to_string_lossy().to_string(),
        default_dir: default_dir.to_string_lossy().to_string(),
        is_default: dir == default_dir,
        legacy_dir: if legacy_exists {
            default_dir.to_string_lossy().to_string()
        } else {
            String::new()
        },
        legacy_exists,
        db_path: db_path.to_string_lossy().to_string(),
        db_exists: db_path.is_file(),
        message: String::new(),
        ..Default::default()
    };
    let _ = &settings;
    if db_path.is_file() {
        if let Ok(pool) = open_catalog_ro(&db_path).await {
            report.titles = scalar(&pool, "SELECT COUNT(*) FROM titles").await;
            report.movies = scalar(&pool, "SELECT COUNT(*) FROM titles WHERE type = 'movie'").await;
            report.series = scalar(&pool, "SELECT COUNT(*) FROM titles WHERE type = 'series'").await;
            // ستون‌های جدید ممکن است در کاتالوگ قدیمی نباشند.
            let cols: HashSet<String> = sqlx::query("PRAGMA table_info(titles)")
                .fetch_all(&pool)
                .await
                .map(|rows| {
                    rows.iter()
                        .filter_map(|row| row.try_get::<String, _>("name").ok())
                        .collect()
                })
                .unwrap_or_default();
            if cols.contains("is_iranian") {
                report.iranian_titles = scalar(&pool, "SELECT COUNT(*) FROM titles WHERE is_iranian = 1").await;
            }
            let mut poster_titles = HashSet::new();
            let mut banner_titles = HashSet::new();
            let mut trailer_titles = HashSet::new();
            if let Ok(rows) = sqlx::query(
                "SELECT title_id, kind, status, file_path FROM assets",
            )
            .fetch_all(&pool)
            .await
            {
                for row in rows {
                    let kind: String = row.try_get("kind").unwrap_or_default();
                    let status: String = row.try_get("status").unwrap_or_default();
                    let file: String = row.try_get("file_path").ok().flatten().unwrap_or_default();
                    let id: String = row.try_get("title_id").unwrap_or_default();
                    if kind == "poster" {
                        match status.as_str() {
                            "ok" => {
                                report.posters_ok += 1;
                                if rel_file_on_disk(&dir, &file) {
                                    report.posters_on_disk += 1;
                                    poster_titles.insert(id);
                                } else {
                                    report.missing_files += 1;
                                }
                            }
                            "pending" => report.posters_pending += 1,
                            "failed" => report.posters_failed += 1,
                            _ => {}
                        }
                    } else if status == "ok" {
                        if !rel_file_on_disk(&dir, &file) {
                            report.missing_files += 1;
                        } else if kind == "banner" {
                            banner_titles.insert(id);
                        }
                    }
                }
            }
            if let Ok(rows) = sqlx::query("SELECT title_id, status, file_path FROM trailers")
                .fetch_all(&pool)
                .await
            {
                for row in rows {
                    let status: String = row.try_get("status").unwrap_or_default();
                    let file: String = row.try_get("file_path").ok().flatten().unwrap_or_default();
                    match status.as_str() {
                        "ok" | "oversize" => {
                            report.trailers_ok += 1;
                            if rel_file_on_disk(&dir, &file) {
                                report.trailers_on_disk += 1;
                                let id: String = row.try_get("title_id").unwrap_or_default();
                                trailer_titles.insert(id);
                            } else {
                                report.missing_files += 1;
                            }
                        }
                        "pending" => report.trailers_pending += 1,
                        "failed" | "unverified" | "missing" => report.trailers_failed += 1,
                        _ => {}
                    }
                }
            }
            if let Ok(row) = sqlx::query(
                "SELECT COUNT(*) AS c FROM (\
                    SELECT a.title_id FROM assets a WHERE a.title_id IS NOT NULL AND a.status IN ('pending','failed','missing','unverified','downloading')
                    AND NOT EXISTS (SELECT 1 FROM assets o WHERE o.title_id=a.title_id AND o.kind=a.kind
                    AND o.status='ok' AND COALESCE(o.file_path,'') <> '')
                    UNION SELECT tr.title_id FROM trailers tr WHERE tr.status IN ('pending','failed','missing','unverified','downloading')
                    AND NOT EXISTS (SELECT 1 FROM trailers o WHERE o.title_id=tr.title_id AND o.status IN ('ok','oversize')
                    AND COALESCE(o.file_path,'') <> ''))",
            )
            .fetch_one(&pool)
            .await
            {
                report.needing_repair = row.try_get("c").unwrap_or(0);
            }
            if let Ok(rows) = sqlx::query_as::<_, (String, i64)>(
                "SELECT id, no_trailer FROM v_catalog WHERE is_complete=1",
            )
            .fetch_all(&pool)
            .await
            {
                report.titles_complete = rows.into_iter().filter(|(id, absent)| {
                    poster_titles.contains(id) && banner_titles.contains(id)
                        && (*absent == 1 || trailer_titles.contains(id))
                }).count() as i64;
            }
            report.errors_open = scalar(&pool, "SELECT COUNT(*) FROM errors WHERE status = 'open'").await;
            report.errors_temporary = scalar(
                &pool,
                "SELECT COUNT(*) FROM errors WHERE status = 'open' AND kind = 'temporary'",
            )
            .await;
            report.errors_permanent = scalar(
                &pool,
                "SELECT COUNT(*) FROM errors WHERE status = 'open' AND kind = 'permanent'",
            )
            .await;
            pool.close().await;
        }
    }
    report.message = if report.titles == 0 {
        "پایگاه‌داده کاتالوگ در این مسیر پیدا نشد یا خالی است.".to_string()
    } else if report.titles_complete == report.titles && report.needing_repair == 0 && report.missing_files == 0 {
        "همه پوسترها، بنرها و تریلرها کامل هستند.".to_string()
    } else {
        format!(
            "{} اثر؛ {} پوستر روی دیسک، {} تریلر روی دیسک، {} مورد نیاز به ترمیم.",
            report.titles, report.posters_on_disk, report.trailers_on_disk, report.needing_repair
        )
    };
    report
}

#[tauri::command]
pub async fn catalog_storage_report(
    state: tauri::State<'_, AppState>,
) -> Result<CatalogStorageReport, String> {
    Ok(storage_report_impl(&state).await)
}

#[cfg(test)]
#[test]
fn catalog_copy_never_overwrites_existing_media() {
    let root = std::env::temp_dir().join(format!("exo-copy-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let src = root.join("src");
    let dst = root.join("dst");
    for dir in [&src, &dst] {
        std::fs::create_dir(dir).unwrap();
    }
    std::fs::write(src.join("poster.webp"), b"new").unwrap();
    std::fs::write(dst.join("poster.webp"), b"old").unwrap();
    let result = copy_catalog_tree(&src, &dst);
    let data = std::fs::read(dst.join("poster.webp")).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    assert!(result.is_err() && data == b"old");
}

fn copy_catalog_tree(src: &Path, dst: &Path) -> Result<(i64, i64), String> {
    let mut stack: Vec<PathBuf> = vec![src.to_path_buf()];
    let mut count: i64 = 0;
    let mut bytes: i64 = 0;
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir)
            .map_err(|error| format!("خواندن پوشه مبدأ ناموفق بود ({}): {error}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("خواندن فایل مبدأ ناموفق بود: {error}"))?;
            let path = entry.path();
            let rel = path
                .strip_prefix(src)
                .map_err(|error| format!("مسیر نسبی نامعتبر است: {error}"))?;
            let name = path.file_name().and_then(|item| item.to_str()).unwrap_or("");
            if name.ends_with("-wal") || name.ends_with("-shm") || name.ends_with(".part") {
                continue;
            }
            let out = dst.join(rel);
            if std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?.is_symlink()
                || out.is_symlink()
            {
                return Err("کپی از طریق پیوند نمادین مجاز نیست.".into());
            }
            if path.is_dir() {
                std::fs::create_dir_all(&out)
                    .map_err(|error| format!("ساخت پوشه مقصد ناموفق بود ({}): {error}", out.display()))?;
                stack.push(path);
            } else if path.is_file() {
                if let Some(parent) = out.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|error| format!("ساخت پوشه مقصد ناموفق بود: {error}"))?;
                }
                let mut input = std::fs::File::open(&path).map_err(|e| e.to_string())?;
                let expected = input.metadata().map_err(|e| e.to_string())?.len();
                let mut output = std::fs::File::create_new(&out)
                    .map_err(|e| format!("ساخت فایل مقصد ناموفق بود ({}): {e}", out.display()))?;
                let written = std::io::copy(&mut input, &mut output).map_err(|e| e.to_string())?;
                output.sync_all().map_err(|e| e.to_string())?;
                if written != expected || output.metadata().map_err(|e| e.to_string())?.len() != expected {
                    return Err(format!("اندازه فایل کپی‌شده مطابقت ندارد: {}", rel.display()));
                }
                count += 1;
                bytes += written as i64;
            }
        }
    }
    Ok((count, bytes))
}

/// Keep writers out while copying the checkpointed database. Never skip a live WAL.
async fn lock_catalog_for_copy(db_path: &Path) -> Result<Option<SqliteConnection>, String> {
    if !db_path.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .busy_timeout(std::time::Duration::from_secs(15));
    let mut conn = SqliteConnection::connect_with(&options).await.map_err(|e| e.to_string())?;
    let (busy, _, _): (i64, i64, i64) = sqlx::query_as("PRAGMA wal_checkpoint(TRUNCATE)")
        .fetch_one(&mut conn).await.map_err(|e| e.to_string())?;
    if busy != 0 {
        return Err("پایگاه‌داده مشغول است. انتقال انجام نشد.".into());
    }
    sqlx::query("BEGIN IMMEDIATE").execute(&mut conn).await.map_err(|e| e.to_string())?;
    let wal = db_path.with_file_name("catalog.sqlite3-wal");
    if wal.try_exists().map_err(|e| e.to_string())?
        && wal.metadata().map_err(|e| e.to_string())?.len() > 0
    {
        return Err("کاتالوگ هنگام انتقال تغییر کرد. دوباره تلاش کنید.".into());
    }
    Ok(Some(conn))
}

#[cfg(test)]
#[tokio::test]
async fn catalog_copy_includes_committed_wal_rows() {
    let root = std::env::temp_dir().join(format!("exo-wal-{}", uuid::Uuid::new_v4()));
    let src = root.join("src");
    let dst = root.join("dst");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir(&dst).unwrap();
    let path = src.join(CATALOG_DB);
    let options = SqliteConnectOptions::new().filename(&path).create_if_missing(true);
    let mut db = SqliteConnection::connect_with(&options).await.unwrap();
    sqlx::raw_sql("PRAGMA journal_mode=WAL; CREATE TABLE titles(id); INSERT INTO titles VALUES(42);")
        .execute(&mut db).await.unwrap();
    let lock = lock_catalog_for_copy(&path).await.unwrap().unwrap();
    copy_catalog_tree(&src, &dst).unwrap();
    lock.close().await.unwrap();
    db.close().await.unwrap();
    let mut copy = SqliteConnection::connect_with(&SqliteConnectOptions::new()
        .filename(dst.join(CATALOG_DB)).read_only(true)).await.unwrap();
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT id FROM titles")
        .fetch_one(&mut copy).await.unwrap(), 42);
    copy.close().await.unwrap();
    std::fs::remove_dir_all(&root).unwrap();
}

async fn set_storage_dir_impl(
    app: &tauri::AppHandle,
    state: &AppState,
    dir: String,
) -> Result<CatalogStorageReport, String> {
    let trimmed = dir.trim();
    let mut settings = super::settings::load_settings(&state.app_dir);
    let previous_settings = settings.clone();
    let default_dir = default_catalog_dir(state);
    let location = super::data_manager::resolve_catalog(&state.app_dir, &settings);
    if location.state != "ok" && (location.configured || location.state != "missing") {
        return Err(location.message);
    }
    let current = location.dir;
    let target = if trimmed.is_empty() {
        default_dir.clone()
    } else {
        let raw = PathBuf::from(trimmed);
        if raw.is_absolute() {
            raw
        } else {
            state.app_dir.join(raw)
        }
    };
    if target == current {
        // Unified catalog location: validate the catalog and record the stable
        // volume identity before reporting success.
        let selected = super::data_manager::select_catalog_at(
            &state.app_dir,
            &target.to_string_lossy(),
        )
        .await?;
        let _ = selected;
        let mut report = storage_report_impl(state).await;
        report.message = "این همان مسیر ذخیره‌سازی فعلی است؛ چیزی جابه‌جا نشد.".to_string();
        return Ok(report);
    }

    // ۱) توقف تمیز موتور در حال اجرا قبل از هر جابه‌جایی
    let state_dir = catalog_state_dir(state);
    let mut pid = active_catalog_pid(&state_dir);
    if let Ok(guard) = state.f2m_pid.lock() {
        if let Some(tracked) = *guard {
            if pid.is_none() {
                pid = Some(tracked);
            }
        }
    }
    if let Some(active) = pid {
        let _ = tokio::fs::write(state_dir.join("stop.flag"), b"stop").await;
        for _ in 0..60 {
            if !pid_alive(active) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        if pid_alive(active) {
            kill_pid(active, &state_dir);
            if pid_alive(active) {
                return Err("توقف موتور تأیید نشد. انتقال کاتالوگ لغو شد.".to_string());
            }
        }
        if let Ok(mut guard) = state.f2m_pid.lock() {
            *guard = None;
        }
        mark_stopped(&state_dir);
    }

    // مسیر مقصد نباید داخل مبدأ یا والد آن باشد (جلوگیری از کپی بازگشتی)
    let cur_low = current.to_string_lossy().replace('\\', "/").to_lowercase();
    let tgt_low = target.to_string_lossy().replace('\\', "/").to_lowercase();
    if tgt_low.starts_with(&format!("{cur_low}/")) || cur_low.starts_with(&format!("{tgt_low}/")) {
        return Err("پوشه مقصد نمی‌تواند داخل پوشه ذخیره‌سازی فعلی یا والد آن باشد.".to_string());
    }

    tokio::fs::create_dir_all(&target)
        .await
        .map_err(|error| format!("ساخت پوشه ذخیره‌سازی ناموفق بود: {error}"))?;
    if current.is_dir() {
        let from = current.canonicalize().map_err(|e| e.to_string())?;
        let to = target.canonicalize().map_err(|e| e.to_string())?;
        if from.starts_with(&to) || to.starts_with(&from) {
            return Err("مبدأ و مقصد باید پوشه‌های جدا باشند.".into());
        }
    } else if current != default_dir {
        return Err("پوشهٔ فعلی کاتالوگ در دسترس نیست. اتصال درایو را بررسی کنید.".into());
    }
    if std::fs::read_dir(&target).map_err(|e| e.to_string())?.next().is_some() {
        return Err("برای جلوگیری از بازنویسی، پوشهٔ مقصد باید خالی باشد.".into());
    }
    for sub in ["media/posters", "media/banners", "media/people", "media/trailers"] {
        tokio::fs::create_dir_all(target.join(sub))
            .await
            .map_err(|error| format!("ساخت پوشه رسانه ناموفق بود: {error}"))?;
    }
    // ۲) اگر مقصد از قبل دیتابیس کاتالوگ دارد، هیچ چیزی بازنویسی نشود
    if target.join(CATALOG_DB).is_file() {
        return Err("در مسیر مقصد از قبل پایگاه‌داده کاتالوگ وجود دارد. برای جلوگیری از بازنویسی، پوشه خالی یا مسیر دیگری انتخاب کنید.".to_string());
    }

    // ۳) انتقال کامل دیتابیس + رسانه‌ها + فایل‌های json با بررسی اندازه و تعداد
    let mut moved_files = 0i64;
    let mut moved_bytes = 0i64;
    let copy_lock = lock_catalog_for_copy(&current.join(CATALOG_DB)).await?;
    if current.is_dir() {
        let src = current.clone();
        let dst = target.clone();
        let copied = tokio::task::spawn_blocking(move || copy_catalog_tree(&src, &dst))
            .await
            .map_err(|error| format!("انتقال فایل‌ها ناموفق بود: {error}"))?;
        let (files, bytes) = copied?;
        moved_files = files;
        moved_bytes = bytes;
    }
    drop(copy_lock);
    // Unified catalog location: every successful legacy selection must also
    // validate the catalog and record the stable volume identity. On failure
    // the previous location is restored.
    if let Err(error) = super::data_manager::select_catalog_at(
        &state.app_dir,
        &target.to_string_lossy(),
    )
    .await
    {
        let _ = super::settings::save_settings(&state.app_dir, &previous_settings);
        return Err(format!(
            "کاتالوگ مقصد اعتبارسنجی نشد؛ مسیر قبلی حفظ شد: {error}"
        ));
    }
    let mut report = storage_report_impl(state).await;
    let _ = app.asset_protocol_scope().allow_directory(&target, true);
    report.moved_files = moved_files;
    report.moved_bytes = moved_bytes;
    report.message = if moved_files > 0 {
        format!(
            "کپی کاتالوگ انجام شد و مسیر تغییر کرد. نسخهٔ مبدأ حفظ شد ({} فایل، {:.1} مگابایت).",
            moved_files,
            moved_bytes as f64 / (1024.0 * 1024.0)
        )
    } else if report.db_exists {
        "مسیر ذخیره‌سازی عوض شد.".to_string()
    } else {
        "مسیر ذخیره‌سازی ذخیره شد؛ در این مسیر دیتابیس کاتالوگ وجود ندارد.".to_string()
    };
    Ok(report)
}

#[tauri::command]
pub async fn catalog_set_storage_dir(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    dir: String,
) -> Result<CatalogStorageReport, String> {
    set_storage_dir_impl(&app, &state, dir).await
}

/// حذف کپی قدیمی کاتالوگ که در پوشه پیش‌فرض برنامه (درایو C) جا مانده است.
#[tauri::command]
pub async fn catalog_clean_legacy_storage(
    state: tauri::State<'_, AppState>,
) -> Result<CatalogStorageReport, String> {
    let current = catalog_dir(&state)?;
    let default_dir = default_catalog_dir(&state);
    if current == default_dir {
        return Err("مسیر ذخیره‌سازی فعلی همان پوشه پیش‌فرض است؛ چیزی برای پاک کردن نیست.".to_string());
    }
    if active_catalog_pid(&catalog_state_dir(&state)).is_some() {
        return Err("یک ایندکس کامل در حال اجراست. اول آن را متوقف کنید.".to_string());
    }
    if !current.join(CATALOG_DB).is_file() {
        return Err("دیتابیس مسیر جدید در دسترس نیست. نسخهٔ قبلی حفظ شد.".into());
    }
    let mut report = storage_report_impl(&state).await;
    if default_dir.is_dir() {
        let old = default_dir.canonicalize().map_err(|e| e.to_string())?;
        let active = current.canonicalize().map_err(|e| e.to_string())?;
        if active.starts_with(&old) || old.starts_with(&active) || report.titles == 0 {
            return Err("جدایی و سلامت مسیر فعلی تأیید نشد. نسخهٔ قبلی حفظ شد.".into());
        }
        let archive = state.app_dir.join(format!("catalog-backup-{}", uuid::Uuid::new_v4()));
        tokio::fs::rename(&default_dir, &archive).await.map_err(|e| e.to_string())?;
        report = storage_report_impl(&state).await;
        report.message = format!("نسخهٔ قبلی برای بازیابی در {} نگه‌داری شد.", archive.display());
    }
    Ok(report)
}

#[tauri::command]
pub async fn catalog_pick_storage_dir(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Option<CatalogStorageReport>, String> {
    let picked = app
        .dialog()
        .file()
        .set_title("انتخاب پوشه ذخیره‌سازی کاتالوگ")
        .blocking_pick_folder();
    let Some(folder) = picked else {
        return Ok(None);
    };
    let path = folder
        .into_path()
        .map_err(|error| format!("مسیر انتخاب‌شده معتبر نیست: {error}"))?;
    Ok(Some(
        set_storage_dir_impl(&app, &state, path.to_string_lossy().to_string()).await?,
    ))
}

// ---------------------------------------------------------------------------
// repair run (metadata backfill + media download + people merge)
// ---------------------------------------------------------------------------
#[tauri::command]
pub async fn catalog_repair_run(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<F2mRunStart, String> {
    {
        let guard = state
            .f2m_pid
            .lock()
            .map_err(|_| "قفل اجرا در دسترس نیست.".to_string())?;
        if guard.is_some() {
            return Err("یک عملیات در حال اجراست.".to_string());
        }
    }
    let root = find_catalog_root(&state.app_dir)
        .ok_or_else(|| "پوشه موتور کاتالوگ (catalog_scraper) پیدا نشد.".to_string())?;
    let python = find_python(&state.app_dir)
        .ok_or_else(|| "پایتون پیدا نشد؛ پایتون ۳ را نصب کنید.".to_string())?;
    let out_dir = catalog_dir(&state)?;
    let state_dir = catalog_state_dir(&state);
    if let Some(pid) = active_catalog_pid(&state_dir) {
        return Err(format!(
            "یک ایندکس کامل از قبل در حال اجراست (پروسه {pid}). اول آن را متوقف کنید."
        ));
    }
    let plugins_dir = scraper_plugins_dir(&state);
    tokio::fs::create_dir_all(&out_dir)
        .await
        .map_err(|error| format!("ساخت پوشه کاتالوگ ناموفق بود: {error}"))?;
    tokio::fs::create_dir_all(&plugins_dir)
        .await
        .map_err(|error| format!("ساخت پوشه افزونه‌ها ناموفق بود: {error}"))?;
    let separator = if cfg!(windows) { ";" } else { ":" };
    let python_path = match std::env::var("PYTHONPATH") {
        Ok(existing) if !existing.trim().is_empty() => {
            format!("{}{separator}{existing}", root.display())
        }
        _ => root.to_string_lossy().to_string(),
    };
    let mut command = tokio::process::Command::new(&python);
    command
        .current_dir(&root)
        .env("PYTHONPATH", &python_path)
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUNBUFFERED", "1")
        .arg("-m")
        .arg("catalog_scraper")
        .arg("repair")
        .arg("--continuous")
        .arg("--catalog-dir")
        .arg(&out_dir)
        .arg("--state-dir")
        .arg(&state_dir)
        .arg("--plugins-dir")
        .arg(&plugins_dir)
        .arg("--captcha-mode")
        .arg("file");
    // TMDB از پروکسی لوکال برنامه استفاده می‌کند و yt-dlp برای تریلرهای embed پاس داده می‌شود.
    let app_settings = super::settings::load_settings(&state.app_dir);
    if let Some(key) = app_settings
        .tmdb_api_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        command.env("TMDB_API_KEY", key);
    }
    if let Some(port) = super::proxy::active_http_port(&state) {
        command
            .arg("--tmdb-proxy")
            .arg(format!("http://127.0.0.1:{port}"));
    }
    if let Some(ytdlp) = super::trailers::resolve_ytdlp(&state.app_dir) {
        command.arg("--ytdlp").arg(ytdlp);
    }
    for (site, proxy_url) in &app_settings.site_proxies {
        if !proxy_url.trim().is_empty() {
            command.env(format!("CATALOG_PROXY_{}", site.to_uppercase()), proxy_url.trim());
        }
    }
    if !app_settings.site_proxies.contains_key("zarfilm")
        && app_settings.zarfilm_proxy_enabled.unwrap_or(true)
    {
        if let Some(port) = super::proxy::active_http_port(&state) {
            command.env("CATALOG_PROXY_ZARFILM", format!("http://127.0.0.1:{port}"));
        }
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        command.creation_flags(0x0800_0000);
    }
    let started_at = now_secs();
    sqlx::query("INSERT INTO f2m_runs (started_at, status, message) VALUES (?, 'running', '')")
        .bind(started_at)
        .execute(&state.pool)
        .await
        .map_err(|error| format!("ثبت اجرای جدید ناموفق بود: {error}"))?;
    let run_id: i64 = sqlx::query_scalar("SELECT last_insert_rowid()")
        .fetch_one(&state.pool)
        .await
        .map_err(|error| format!("شناسه اجرا خوانده نشد: {error}"))?;
    let mut child = command
        .spawn()
        .map_err(|error| format!("اجرای موتور کاتالوگ ناموفق بود: {error}"))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    if let Some(pid) = child.id() {
        if let Ok(mut guard) = state.f2m_pid.lock() {
            *guard = Some(pid);
        }
    }
    emit_line(&app, "ترمیم و دانلود موارد جاافتاده آغاز شد (اولویت آثار ایرانی)...", "starting", true);
    let app_handle = app.clone();
    let pool = state.pool.clone();
    let log_path = out_dir.join("catalog_repair.log");
    tokio::spawn(async move {
        let mut lines: Vec<String> = Vec::new();
        if let Some(out) = stdout {
            pump_lines(out, &app_handle, &mut lines).await;
        }
        if let Some(err) = stderr {
            pump_lines(err, &app_handle, &mut lines).await;
        }
        let status = child.wait().await.ok();
        if let Ok(mut guard) = app_handle.state::<AppState>().f2m_pid.lock() {
            *guard = None;
        }
        // دکمه توقف باید فوراً پاک شود؛ همگام‌سازی پایگاه‌داده ممکن است طول بکشد.
        emit_line(
            &app_handle,
            "ترمیم تمام شد؛ همگام‌سازی پایگاه‌داده در حال انجام است...",
            "syncing",
            false,
        );
        let (processed, failed, deduped) = read_progress(&state_dir);
        let sync = sync_catalog(&pool, &out_dir).await;
        let (new_items, message) = match sync {
            Ok(result) => (result.new_items, result.message),
            Err(error) => (0, error),
        };
        let exit_ok = status.map(|value| value.success()).unwrap_or(false);
        let message = if exit_ok {
            format!("ترمیم تمام شد. {message}")
        } else {
            format!("ترمیم ناتمام ماند (ادامه با اجرای بعدی). {message}")
        };
        let _ = tokio::fs::write(&log_path, lines.join("\n")).await;
        let _ = sqlx::query(
            "UPDATE f2m_runs SET finished_at = ?, status = ?, new_items = ?, found = ?,\n                 processed = ?, skipped = ?, failed = ?, message = ? WHERE id = ?",
        )
        .bind(now_secs())
        .bind(if exit_ok { "finished" } else { "interrupted" })
        .bind(new_items)
        .bind(processed + failed + deduped)
        .bind(processed)
        .bind(deduped)
        .bind(failed)
        .bind(&message)
        .bind(run_id)
        .execute(&pool)
        .await;
        emit_line(
            &app_handle,
            &format!("پایان ترمیم: {} | {}", if exit_ok { "موفق" } else { "متوقف" }, message),
            if exit_ok { "finished" } else { "stopped" },
            false,
        );
    });
    Ok(F2mRunStart {
        started: true,
        message: "ترمیم آرشیو در پس‌زمینه آغاز شد.".to_string(),
    })
}

// ---------------------------------------------------------------------------
// instant metadata fix (genres / anime / animation labels, offline)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogFixResult {
    pub ok: bool,
    pub updated: i64,
    pub total: i64,
    pub message: String,
}

#[tauri::command]
pub async fn catalog_fix_metadata(
    state: tauri::State<'_, AppState>,
) -> Result<CatalogFixResult, String> {
    {
        let guard = state
            .f2m_pid
            .lock()
            .map_err(|_| "قفل اجرا در دسترس نیست.".to_string())?;
        if guard.is_some() {
            return Err("یک عملیات در حال اجراست. اول آن را متوقف کنید.".to_string());
        }
    }
    let root = find_catalog_root(&state.app_dir)
        .ok_or_else(|| "پوشه موتور کاتالوگ (catalog_scraper) پیدا نشد.".to_string())?;
    let python = find_python(&state.app_dir)
        .ok_or_else(|| "پایتون پیدا نشد؛ پایتون ۳ را نصب کنید.".to_string())?;
    let out_dir = catalog_dir(&state)?;
    let state_dir = catalog_state_dir(&state);
    if let Some(pid) = active_catalog_pid(&state_dir) {
        return Err(format!(
            "یک ایندکس کامل از قبل در حال اجراست (پروسه {pid}). اول آن را متوقف کنید."
        ));
    }
    if !out_dir.join(CATALOG_DB).is_file() {
        return Err("پایگاه‌داده کاتالوگ هنوز ساخته نشده است.".to_string());
    }
    let separator = if cfg!(windows) { ";" } else { ":" };
    let python_path = match std::env::var("PYTHONPATH") {
        Ok(existing) if !existing.trim().is_empty() => {
            format!("{}{separator}{existing}", root.display())
        }
        _ => root.to_string_lossy().to_string(),
    };
    let mut command = tokio::process::Command::new(&python);
    command
        .current_dir(&root)
        .env("PYTHONPATH", &python_path)
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUNBUFFERED", "1")
        .arg("-m")
        .arg("catalog_scraper")
        .arg("repair-metadata")
        .arg("--catalog-dir")
        .arg(&out_dir)
        .arg("--state-dir")
        .arg(&state_dir)
        .arg("--captcha-mode")
        .arg("file")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        command.creation_flags(0x0800_0000);
    }
    let output = command
        .output()
        .await
        .map_err(|error| format!("اجرای اصلاح متادیتا ناموفق بود: {error}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let tail: String = err.chars().rev().take(400).collect::<String>().chars().rev().collect();
        return Err(format!("اصلاح ژانرها و برچسب‌ها ناموفق بود: {}", tail.trim()));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let report = stdout
        .lines()
        .rev()
        .find_map(|line| serde_json::from_str::<serde_json::Value>(line.trim()).ok())
        .unwrap_or(serde_json::Value::Null);
    let updated = report.get("updated").and_then(|v| v.as_i64()).unwrap_or(0);
    let total = report.get("total").and_then(|v| v.as_i64()).unwrap_or(0);

    let sync = sync_catalog(&state.pool, &out_dir).await?;
    let message = format!(
        "ژانر و برچسب‌های انیمه/انیمیشن بررسی شد: {} اثر از {} اثر اصلاح شد. {}",
        updated, total, sync.message
    );
    Ok(CatalogFixResult {
        ok: sync.ok,
        updated,
        total,
        message,
    })
}

// ---------------------------------------------------------------------------
// instant URL / filename lookup
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogMatch {
    pub matched: bool,
    pub matched_by: String,
    pub id: String,
    pub title: String,
    pub title_fa: String,
    pub title_en: String,
    pub year: Option<i64>,
    pub kind: String,
    pub site: String,
    pub source_url: String,
    pub overview: String,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub directors: Vec<String>,
    pub writers: Vec<String>,
    pub cast: Vec<String>,
    pub poster_path: Option<String>,
    pub poster_url: Option<String>,
    pub trailer_path: Option<String>,
    pub has_dub: bool,
    pub has_sub: bool,
    pub is_iranian: bool,
}

fn norm_release_name(name: &str) -> String {
    let lowered = name.to_lowercase();
    let mut stem = lowered.rsplit_once('.').map(|(head, ext)| {
        if ext.len() >= 2 && ext.len() <= 4 && ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            head.to_string()
        } else {
            lowered.clone()
        }
    }).unwrap_or_else(|| lowered.clone());
    for ch in ['[', ']', '(', ')', '{', '}', '_'] {
        stem = stem.replace(ch, ".");
    }
    for token in [
        "1080p", "720p", "480p", "2160p", "4k", "web-dl", "webdl", "webrip", "bluray",
        "bdrip", "brrip", "hdrip", "dvdrip", "x264", "x265", "h264", "h265", "hevc",
        "10bit", "aac", "ac3", "dts", "farsi", "dubbed", "dual", "sub", "subbed",
        "hardsub", "softsub", "film2media", "zardfilm", "zf", "abrtech", "byndr",
    ] {
        stem = stem.replace(&format!(".{token}."), ".");
        if stem.starts_with(&format!("{token}.")) {
            stem = stem[token.len() + 1..].to_string();
        }
        if stem.ends_with(&format!(".{token}")) {
            let cut = stem.len() - token.len() - 1;
            stem.truncate(cut);
        }
    }
    while stem.contains("..") {
        stem = stem.replace("..", ".");
    }
    while stem.contains("  ") {
        stem = stem.replace("  ", " ");
    }
    stem.trim_matches(|c: char| c == '.' || c == '-' || c == ' ')
        .replace(' ', ".")
}

fn lookup_keys(raw: &str) -> Vec<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<(String, String)> = Vec::new();
    if trimmed.contains("://") {
        let without_scheme = trimmed.split_once("://").map(|(_, rest)| rest).unwrap_or(trimmed);
        let no_query = without_scheme
            .split(['?', '#'])
            .next()
            .unwrap_or(without_scheme);
        let path = no_query.split_once('/').map(|(_, rest)| rest).unwrap_or("");
        let clean_path = path.trim_matches('/');
        if let Some(last) = clean_path.rsplit('/').next() {
            if !last.is_empty() {
                out.push(("filename".to_string(), norm_release_name(last)));
                let stem = last.rsplit_once('.').map(|(head, _)| head).unwrap_or(last);
                out.push(("slug".to_string(), stem.to_lowercase()));
            }
        }
        if !clean_path.is_empty() {
            out.push(("url".to_string(), clean_path.to_lowercase()));
        }
    } else {
        let name = trimmed.rsplit('/').next().unwrap_or(trimmed);
        out.push(("filename".to_string(), norm_release_name(name)));
        let stem = name.rsplit_once('.').map(|(head, _)| head).unwrap_or(name);
        out.push(("slug".to_string(), stem.to_lowercase()));
        let norm = stem.to_lowercase().replace(['-', '_'], " ");
        out.push(("norm".to_string(), norm.trim().to_string()));
    }
    let mut seen: HashSet<(String, String)> = HashSet::new();
    out.into_iter()
        .filter(|(_, value)| !value.is_empty() && seen.insert((value.clone(), value.clone())))
        .collect()
}

#[tauri::command]
pub async fn catalog_match_url(
    state: tauri::State<'_, AppState>,
    url: String,
) -> Result<Option<CatalogMatch>, String> {
    let dir = catalog_dir(&state)?;
    let db_path = dir.join(CATALOG_DB);
    if !db_path.is_file() {
        return Ok(None);
    }
    let keys = lookup_keys(&url);
    if keys.is_empty() {
        return Ok(None);
    }
    let catalog = open_catalog_ro(&db_path).await?;
    let mut found: Option<(String, String, String)> = None;
    for (kind, value) in &keys {
        let row = match kind.as_str() {
            "slug" => sqlx::query(
                "SELECT s.title_id AS title_id, s.site AS site FROM sources s \
                 WHERE lower(s.slug) = ? ORDER BY CASE s.site WHEN 'f2m' THEN 0 ELSE 1 END LIMIT 1",
            )
            .bind(value)
            .fetch_optional(&catalog)
            .await
            .ok()
            .flatten(),
            "url" => sqlx::query(
                "SELECT s.title_id AS title_id, s.site AS site FROM sources s \
                 WHERE lower(s.url) LIKE '%' || ? || '%' LIMIT 1",
            )
            .bind(value)
            .fetch_optional(&catalog)
            .await
            .ok()
            .flatten(),
            "filename" => sqlx::query(
                "SELECT l.title_id AS title_id, \
                   (SELECT site FROM sources WHERE title_id = l.title_id LIMIT 1) AS site \
                 FROM links l WHERE l.filename_norm = ? OR l.filename_norm LIKE ? LIMIT 1",
            )
            .bind(value)
            .bind(format!("{value}%"))
            .fetch_optional(&catalog)
            .await
            .ok()
            .flatten(),
            _ => sqlx::query(
                "SELECT id AS title_id, '' AS site FROM titles \
                 WHERE title_en_norm = ? OR lower(COALESCE(title_fa,'')) LIKE '%' || ? || '%' LIMIT 1",
            )
            .bind(value)
            .bind(value)
            .fetch_optional(&catalog)
            .await
            .ok()
            .flatten(),
        };
        if let Some(row) = row {
            let title_id: String = row.try_get("title_id").unwrap_or_default();
            let site: String = row.try_get("site").ok().flatten().unwrap_or_default();
            if !title_id.is_empty() {
                found = Some((title_id, site, kind.clone()));
                break;
            }
        }
    }
    let Some((title_id, site, matched_by)) = found else {
        catalog.close().await;
        return Ok(None);
    };
    let row = sqlx::query("SELECT * FROM titles WHERE id = ?")
        .bind(&title_id)
        .fetch_optional(&catalog)
        .await
        .ok()
        .flatten();
    let Some(row) = row else {
        catalog.close().await;
        return Ok(None);
    };
    let title_fa = opt_text(&row, "title_fa").unwrap_or_default();
    let title_en = opt_text(&row, "title_en").unwrap_or_default();
    let genres_vals: Vec<String> = serde_json::from_str(&json_text_list(opt_text(&row, "genres")))
        .unwrap_or_default();
    let countries_vals: Vec<String> = serde_json::from_str(&json_text_list(opt_text(&row, "countries")))
        .unwrap_or_default();
    let directors_vals: Vec<String> = serde_json::from_str(&json_text_list(opt_text(&row, "directors")))
        .unwrap_or_default();
    let writers_vals: Vec<String> = serde_json::from_str(&json_text_list(opt_text(&row, "writers")))
        .unwrap_or_default();
    let cast_vals: Vec<String> = {
        let mut list = Vec::new();
        if let Ok(rows) = sqlx::query(
            "SELECT p.name_en FROM title_people tp JOIN people p ON p.id = tp.person_id \
             WHERE tp.title_id = ? AND tp.role_type = 'actor' ORDER BY tp.billing_order",
        )
        .bind(&title_id)
        .fetch_all(&catalog)
        .await
        {
            for item in rows {
                if let Ok(name) = item.try_get::<String, _>("name_en") {
                    if !name.is_empty() && !list.contains(&name) {
                        list.push(name);
                    }
                }
            }
        }
        list
    };
    let poster_rel = opt_text(&row, "_none").or(None);
    let _ = poster_rel;
    let poster_row = sqlx::query(
        "SELECT a.file_path AS f, a.source_url AS u FROM assets a \
         WHERE a.title_id = ? AND a.kind = 'poster' AND a.status = 'ok' LIMIT 1",
    )
    .bind(&title_id)
    .fetch_optional(&catalog)
    .await
    .ok()
    .flatten();
    let poster_path = poster_row.as_ref().and_then(|r| abs_catalog_path(&dir, opt_text(r, "f")));
    let poster_url = poster_row.as_ref().and_then(|r| opt_text(r, "u"));
    let trailer_row = sqlx::query(
        "SELECT file_path FROM trailers WHERE title_id = ? AND status IN ('ok','oversize') LIMIT 1",
    )
    .bind(&title_id)
    .fetch_optional(&catalog)
    .await
    .ok()
    .flatten();
    let trailer_path = trailer_row
        .as_ref()
        .and_then(|r| abs_catalog_path(&dir, opt_text(r, "file_path")));
    let source_url = sqlx::query(
        "SELECT url FROM sources WHERE title_id = ? ORDER BY CASE site WHEN 'f2m' THEN 0 ELSE 1 END LIMIT 1",
    )
    .bind(&title_id)
    .fetch_optional(&catalog)
    .await
    .ok()
    .flatten()
    .and_then(|r| r.try_get::<String, _>("url").ok())
    .unwrap_or_default();
    catalog.close().await;
    Ok(Some(CatalogMatch {
        matched: true,
        matched_by,
        id: title_id,
        title: if !title_fa.is_empty() { title_fa.clone() } else { title_en.clone() },
        title_fa,
        title_en,
        year: row.try_get::<Option<i64>, _>("year").ok().flatten(),
        kind: opt_text(&row, "type").unwrap_or_else(|| "movie".to_string()),
        site,
        source_url,
        overview: opt_text(&row, "synopsis_short").unwrap_or_default(),
        genres: genres_vals,
        countries: countries_vals,
        directors: directors_vals,
        writers: writers_vals,
        cast: cast_vals,
        poster_path,
        poster_url,
        trailer_path,
        has_dub: row.try_get::<Option<i64>, _>("has_dub").ok().flatten().unwrap_or(0) != 0,
        has_sub: row.try_get::<Option<i64>, _>("has_sub").ok().flatten().unwrap_or(0) != 0
            || row.try_get::<Option<i64>, _>("has_hardsub").ok().flatten().unwrap_or(0) != 0,
        is_iranian: row.try_get::<Option<i64>, _>("is_iranian").ok().flatten().unwrap_or(0) != 0,
    }))
}

// ---------------------------------------------------------------------------
// manual URL import (Zarfilm / HexDL / any registered site)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogImportLink {
    pub quality: i64,
    pub url: String,
    pub host: String,
    pub ext: String,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub audio: String,
    pub label: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogImportMedia {
    pub kind: String,
    pub file_path: String,
    pub source_url: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogImportResult {
    pub ok: bool,
    pub error: String,
    pub message: String,
    pub site: String,
    pub site_label: String,
    pub url: String,
    pub title_id: String,
    pub merged: bool,
    pub title_fa: String,
    pub title_en: String,
    pub kind: String,
    pub year: Option<i64>,
    pub links: Vec<CatalogImportLink>,
    pub assets: Vec<CatalogImportMedia>,
    pub trailers: Vec<CatalogImportMedia>,
}

fn apply_site_proxy_env(
    command: &mut tokio::process::Command,
    state: &AppState,
    app_settings: &super::settings::SettingsFile,
) {
    for (site, proxy_url) in &app_settings.site_proxies {
        if !proxy_url.trim().is_empty() {
            command.env(format!("CATALOG_PROXY_{}", site.to_uppercase()), proxy_url.trim());
        }
    }
    if !app_settings.site_proxies.contains_key("zarfilm")
        && app_settings.zarfilm_proxy_enabled.unwrap_or(true)
    {
        if let Some(port) = super::proxy::active_http_port(state) {
            command.env("CATALOG_PROXY_ZARFILM", format!("http://127.0.0.1:{port}"));
        }
    }
}

fn import_link_from_json(item: &serde_json::Value) -> CatalogImportLink {
    let text = |key: &str| item.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let number = |key: &str| item.get(key).and_then(|v| v.as_i64());
    CatalogImportLink {
        quality: number("quality").unwrap_or(0),
        url: {
            let canonical = text("url_canonical");
            if canonical.is_empty() { text("url") } else { canonical }
        },
        host: text("host"),
        ext: text("ext"),
        season: number("season"),
        episode: number("episode"),
        audio: text("audio"),
        label: {
            let label = text("label_fa");
            if label.is_empty() { text("label") } else { label }
        },
        status: text("status"),
    }
}

fn import_media_from_json(item: &serde_json::Value, trailer: bool) -> CatalogImportMedia {
    let text = |key: &str| item.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    CatalogImportMedia {
        kind: if trailer { text("kind") } else { text("kind") },
        file_path: text("file_path"),
        source_url: if trailer { text("source_url") } else { text("source_url") },
        status: text("status"),
    }
}

#[tauri::command]
pub async fn catalog_import_url(
    state: tauri::State<'_, AppState>,
    url: String,
) -> Result<CatalogImportResult, String> {
    let url = url.trim().to_string();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Ok(CatalogImportResult {
            ok: false,
            error: "لینک باید با http:// یا https:// شروع شود.".to_string(),
            ..Default::default()
        });
    }
    let root = find_catalog_root(&state.app_dir)
        .ok_or_else(|| "پوشه موتور کاتالوگ (catalog_scraper) پیدا نشد.".to_string())?;
    let python = find_python(&state.app_dir)
        .ok_or_else(|| "پایتون پیدا نشد؛ پایتون ۳ را نصب کنید.".to_string())?;
    let out_dir = catalog_dir(&state)?;
    let state_dir = catalog_state_dir(&state);
    let plugins_dir = scraper_plugins_dir(&state);
    let captcha_dir = state_dir.join("captcha");
    tokio::fs::create_dir_all(&out_dir).await.map_err(|e| e.to_string())?;
    tokio::fs::create_dir_all(&captcha_dir).await.map_err(|e| e.to_string())?;
    tokio::fs::create_dir_all(&plugins_dir).await.map_err(|e| e.to_string())?;
    let _ = tokio::fs::remove_file(captcha_dir.join("code.txt")).await;
    let _ = tokio::fs::remove_file(captcha_dir.join("last.json")).await;
    let separator = if cfg!(windows) { ";" } else { ":" };
    let python_path = match std::env::var("PYTHONPATH") {
        Ok(existing) if !existing.trim().is_empty() => format!("{}{separator}{existing}", root.display()),
        _ => root.to_string_lossy().to_string(),
    };
    let app_settings = super::settings::load_settings(&state.app_dir);
    let mut command = tokio::process::Command::new(&python);
    command
        .current_dir(&root)
        .env("PYTHONPATH", &python_path)
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUNBUFFERED", "1")
        .arg("-m")
        .arg("catalog_scraper")
        .arg("import-url")
        .arg("--url")
        .arg(&url)
        .arg("--json")
        .arg("--catalog-dir")
        .arg(&out_dir)
        .arg("--state-dir")
        .arg(&state_dir)
        .arg("--plugins-dir")
        .arg(&plugins_dir)
        .arg("--captcha-mode")
        .arg("file");
    if let Some(key) = app_settings.tmdb_api_key.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        command.env("TMDB_API_KEY", key);
    }
    if let Some(port) = super::proxy::active_http_port(&state) {
        command.arg("--tmdb-proxy").arg(format!("http://127.0.0.1:{port}"));
    }
    apply_site_proxy_env(&mut command, &state, &app_settings);
    #[cfg(windows)]
    {
        command.creation_flags(0x0800_0000);
    }
    let output = command
        .output()
        .await
        .map_err(|error| format!("اجرای ورود لینک ناموفق بود: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let parsed_line = stdout
        .lines()
        .rev()
        .find(|line| line.trim_start().starts_with("IMPORT_RESULT="))
        .map(|line| line.trim_start().trim_start_matches("IMPORT_RESULT=").to_string())
        .or_else(|| stdout.lines().rev().find(|line| line.trim_start().starts_with('{')).map(str::to_string));
    let Some(value) = parsed_line.and_then(|raw| serde_json::from_str::<serde_json::Value>(raw.trim()).ok()) else {
        let detail = stderr.trim();
        return Ok(CatalogImportResult {
            ok: false,
            error: if detail.is_empty() {
                "خروجی موتور برای ورود لینک خوانده نشد.".to_string()
            } else {
                detail.chars().take(500).collect()
            },
            ..Default::default()
        });
    };
    let text = |key: &str| value.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let links = value
        .get("links")
        .and_then(|v| v.as_array())
        .map(|rows| rows.iter().map(import_link_from_json).collect::<Vec<_>>())
        .unwrap_or_default();
    let assets = value
        .get("assets")
        .and_then(|v| v.as_array())
        .map(|rows| rows.iter().map(|item| import_media_from_json(item, false)).collect::<Vec<_>>())
        .unwrap_or_default();
    let trailers = value
        .get("trailers")
        .and_then(|v| v.as_array())
        .map(|rows| rows.iter().map(|item| import_media_from_json(item, true)).collect::<Vec<_>>())
        .unwrap_or_default();
    let ok = value.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    let mut result = CatalogImportResult {
        ok,
        error: text("error"),
        message: String::new(),
        site: text("site"),
        site_label: text("site_label"),
        url: if text("url").is_empty() { url } else { text("url") },
        title_id: text("title_id"),
        merged: value.get("merged").and_then(|v| v.as_bool()).unwrap_or(false),
        title_fa: text("title_fa"),
        title_en: text("title_en"),
        kind: text("type"),
        year: value.get("year").and_then(|v| v.as_i64()),
        links,
        assets,
        trailers,
    };
    if result.ok {
        let sync = sync_catalog(&state.pool, &out_dir).await;
        result.message = match sync {
            Ok(sync) => format!(
                "اطلاعات اثر ذخیره و با کاتالوگ همگام شد ({} لینک دانلود). {}",
                result.links.len(),
                sync.message
            ),
            Err(error) => format!("اثر ذخیره شد اما همگام‌سازی ناموفق بود: {error}"),
        };
    } else if result.error.is_empty() {
        result.error = "استخراج اطلاعات از این لینک ناموفق بود.".to_string();
    }
    Ok(result)
}

#[tauri::command]
pub async fn catalog_title_links(
    state: tauri::State<'_, AppState>,
    title_id: String,
) -> Result<Vec<CatalogImportLink>, String> {
    let db_path = catalog_dir(&state)?.join(CATALOG_DB);
    if title_id.trim().is_empty() || !db_path.is_file() {
        return Ok(Vec::new());
    }
    let pool = open_catalog_ro(&db_path).await?;
    let rows = sqlx::query(
        "SELECT l.quality AS quality, COALESCE(NULLIF(l.url_canonical,''), l.url_raw) AS url, \
                COALESCE(l.host,'') AS host, COALESCE(l.ext,'') AS ext, l.season AS season, \
                l.episode AS episode, COALESCE(v.audio,'') AS audio, \
                COALESCE(v.label_fa,'') AS label, COALESCE(l.status,'') AS status \
         FROM links l LEFT JOIN versions v ON v.id = l.version_id \
         WHERE l.title_id = ? ORDER BY l.quality DESC, l.rowid",
    )
    .bind(title_id.trim())
    .fetch_all(&pool)
    .await
    .unwrap_or_default();
    pool.close().await;
    Ok(rows
        .into_iter()
        .map(|row| CatalogImportLink {
            quality: row.try_get("quality").unwrap_or(0),
            url: row.try_get("url").unwrap_or_default(),
            host: row.try_get("host").unwrap_or_default(),
            ext: row.try_get("ext").unwrap_or_default(),
            season: row.try_get("season").ok().flatten(),
            episode: row.try_get("episode").ok().flatten(),
            audio: row.try_get("audio").unwrap_or_default(),
            label: row.try_get("label").unwrap_or_default(),
            status: row.try_get("status").unwrap_or_default(),
        })
        .collect())
}

// ---------------------------------------------------------------------------
// download queue contract (explicit user action only; no full-film auto-download)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DownloadQueueItem {
    pub id: String,
    pub title_id: String,
    pub title: String,
    pub site: String,
    pub quality: i64,
    pub version: String,
    pub url: String,
    pub host: String,
    pub ext: String,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub status: String,
    pub created_at: i64,
}

fn download_queue_path(state: &AppState) -> PathBuf {
    state.app_dir.join("downloads").join("queue.json")
}

fn read_download_queue(path: &Path) -> Vec<DownloadQueueItem> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<DownloadQueueItem>>(&raw).ok())
        .unwrap_or_default()
}

#[tauri::command]
pub async fn catalog_queue_download(
    state: tauri::State<'_, AppState>,
    title_id: String,
    title: String,
    site: String,
    quality: i64,
    version: String,
    url: String,
    host: String,
    ext: String,
    season: Option<i64>,
    episode: Option<i64>,
) -> Result<Vec<DownloadQueueItem>, String> {
    let url = url.trim().to_string();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("لینک دانلود معتبر نیست.".to_string());
    }
    let path = download_queue_path(&state);
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(|e| e.to_string())?;
    }
    let mut queue = read_download_queue(&path);
    if let Some(existing) = queue.iter().find(|item| item.url == url && item.quality == quality) {
        let _ = existing;
        return Ok(queue);
    }
    queue.push(DownloadQueueItem {
        id: uuid::Uuid::new_v4().to_string(),
        title_id,
        title,
        site,
        quality,
        version,
        url,
        host,
        ext,
        season,
        episode,
        status: "queued".to_string(),
        created_at: now_secs(),
    });
    let raw = serde_json::to_string_pretty(&queue).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    tokio::fs::write(&tmp, raw).await.map_err(|e| e.to_string())?;
    tokio::fs::rename(&tmp, &path).await.map_err(|e| e.to_string())?;
    Ok(queue)
}

#[tauri::command]
pub async fn catalog_download_queue_list(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<DownloadQueueItem>, String> {
    Ok(read_download_queue(&download_queue_path(&state)))
}

// ---------------------------------------------------------------------------
// per-site proxy settings
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SiteProxySettings {
    pub zarfilm_enabled: bool,
    pub site_proxies: HashMap<String, String>,
    pub local_proxy_port: Option<u16>,
}

#[tauri::command]
pub fn get_site_proxy_settings(state: tauri::State<'_, AppState>) -> SiteProxySettings {
    let settings = super::settings::load_settings(&state.app_dir);
    SiteProxySettings {
        zarfilm_enabled: settings.zarfilm_proxy_enabled.unwrap_or(true),
        site_proxies: settings.site_proxies,
        local_proxy_port: super::proxy::active_http_port(&state),
    }
}

#[tauri::command]
pub fn save_site_proxy_settings(
    state: tauri::State<'_, AppState>,
    zarfilm_enabled: bool,
    site_proxies: Option<HashMap<String, String>>,
) -> Result<SiteProxySettings, String> {
    let mut settings = super::settings::load_settings(&state.app_dir);
    settings.zarfilm_proxy_enabled = Some(zarfilm_enabled);
    settings.site_proxies = site_proxies
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, value)| !value.trim().is_empty())
        .collect();
    super::settings::save_settings(&state.app_dir, &settings)?;
    Ok(SiteProxySettings {
        zarfilm_enabled,
        site_proxies: settings.site_proxies,
        local_proxy_port: super::proxy::active_http_port(&state),
    })
}

// ---------------------------------------------------------------------------
// people (canonical entity merge)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPerson {
    pub id: String,
    pub name_en: String,
    pub name_fa: String,
    pub aliases: Vec<String>,
    pub titles_count: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPeopleMerge {
    pub ok: bool,
    pub moved_links: i64,
    pub message: String,
}

async fn open_catalog_rw(db_path: &Path) -> Result<SqlitePool, String> {
    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .busy_timeout(std::time::Duration::from_secs(5));
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|error| format!("اتصال به پایگاه‌داده کاتالوگ ناموفق بود: {error}"))
}

#[tauri::command]
pub async fn catalog_people_list(
    state: tauri::State<'_, AppState>,
    query: String,
    limit: Option<i64>,
) -> Result<Vec<CatalogPerson>, String> {
    let db_path = catalog_dir(&state)?.join(CATALOG_DB);
    if !db_path.is_file() {
        return Ok(Vec::new());
    }
    let limit = limit.unwrap_or(80).clamp(1, 500);
    let catalog = open_catalog_ro(&db_path).await?;
    let search = query.trim();
    let pattern = format!("%{search}%");
    let rows = if search.is_empty() {
        sqlx::query(
            "SELECT p.id, p.name_en, p.name_fa, p.aliases, \
             (SELECT COUNT(*) FROM title_people tp WHERE tp.person_id = p.id) AS titles_count \
             FROM people p ORDER BY titles_count DESC, p.name_en LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&catalog)
        .await
    } else {
        sqlx::query(
            "SELECT p.id, p.name_en, p.name_fa, p.aliases, \
             (SELECT COUNT(*) FROM title_people tp WHERE tp.person_id = p.id) AS titles_count \
             FROM people p WHERE COALESCE(p.name_en,'') LIKE ? OR COALESCE(p.name_fa,'') LIKE ? \
             OR COALESCE(p.aliases,'') LIKE ? \
             ORDER BY titles_count DESC, p.name_en LIMIT ?",
        )
        .bind(&pattern)
        .bind(&pattern)
        .bind(&pattern)
        .bind(limit)
        .fetch_all(&catalog)
        .await
    }
    .map_err(|error| format!("خواندن افراد ناموفق بود: {error}"))?;
    catalog.close().await;
    Ok(rows
        .into_iter()
        .map(|row| {
            let aliases: Vec<String> = row
                .try_get::<Option<String>, _>("aliases")
                .ok()
                .flatten()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
            CatalogPerson {
                id: row.try_get("id").unwrap_or_default(),
                name_en: row.try_get::<Option<String>, _>("name_en").ok().flatten().unwrap_or_default(),
                name_fa: row.try_get::<Option<String>, _>("name_fa").ok().flatten().unwrap_or_default(),
                aliases,
                titles_count: row.try_get("titles_count").unwrap_or(0),
            }
        })
        .collect())
}

#[tauri::command]
pub async fn catalog_people_merge(
    state: tauri::State<'_, AppState>,
    keep_id: String,
    merge_id: String,
) -> Result<CatalogPeopleMerge, String> {
    if keep_id.is_empty() || merge_id.is_empty() || keep_id == merge_id {
        return Err("برای ادغام، دو شخص متفاوت انتخاب کنید.".to_string());
    }
    let dir = catalog_dir(&state)?;
    let db_path = dir.join(CATALOG_DB);
    if !db_path.is_file() {
        return Err("پایگاه‌داده کاتالوگ پیدا نشد.".to_string());
    }
    let catalog = open_catalog_rw(&db_path).await?;
    let keep = sqlx::query("SELECT * FROM people WHERE id = ?")
        .bind(&keep_id)
        .fetch_optional(&catalog)
        .await
        .map_err(|error| error.to_string())?;
    let merged = sqlx::query("SELECT * FROM people WHERE id = ?")
        .bind(&merge_id)
        .fetch_optional(&catalog)
        .await
        .map_err(|error| error.to_string())?;
    let (Some(keep), Some(merged)) = (keep, merged) else {
        catalog.close().await;
        return Err("یکی از افراد پیدا نشد.".to_string());
    };
    let mut aliases: Vec<String> = keep
        .try_get::<Option<String>, _>("aliases")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let merge_aliases: Vec<String> = merged
        .try_get::<Option<String>, _>("aliases")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let merge_fa = merged.try_get::<Option<String>, _>("name_fa").ok().flatten().unwrap_or_default();
    let merge_en = merged.try_get::<Option<String>, _>("name_en").ok().flatten().unwrap_or_default();
    for item in [merge_fa.clone(), merge_en.clone()].into_iter().chain(merge_aliases) {
        if !item.trim().is_empty() && !aliases.contains(&item) {
            aliases.push(item);
        }
    }
    let mut tx = catalog.begin().await.map_err(|error| error.to_string())?;
    let rows = sqlx::query(
        "SELECT title_id, role_type, character_name, billing_order FROM title_people WHERE person_id = ?",
    )
    .bind(&merge_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|error| error.to_string())?;
    let mut moved = 0_i64;
    for row in rows {
        let title_id: String = row.try_get("title_id").unwrap_or_default();
        let role: String = row.try_get("role_type").unwrap_or_default();
        let character: String = row.try_get::<Option<String>, _>("character_name").ok().flatten().unwrap_or_default();
        let order: Option<i64> = row.try_get("billing_order").ok().flatten();
        sqlx::query(
            "INSERT INTO title_people(title_id, person_id, role_type, character_name, billing_order) \
             VALUES(?,?,?,?,?) ON CONFLICT(title_id, person_id, role_type) DO UPDATE SET \
             character_name = CASE WHEN COALESCE(title_people.character_name,'') = '' \
                 THEN excluded.character_name ELSE title_people.character_name END",
        )
        .bind(&title_id)
        .bind(&keep_id)
        .bind(&role)
        .bind(&character)
        .bind(order)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        moved += 1;
    }
    sqlx::query("DELETE FROM title_people WHERE person_id = ?")
        .bind(&merge_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
    let keep_fa = keep.try_get::<Option<String>, _>("name_fa").ok().flatten().unwrap_or_default();
    let keep_en = keep.try_get::<Option<String>, _>("name_en").ok().flatten().unwrap_or_default();
    let aliases_json = serde_json::to_string(&aliases).unwrap_or_else(|_| "[]".to_string());
    sqlx::query(
        "UPDATE people SET name_fa = ?, name_en = ?, aliases = ? WHERE id = ?",
    )
    .bind(if keep_fa.trim().is_empty() { merge_fa } else { keep_fa })
    .bind(if keep_en.trim().is_empty() { merge_en } else { keep_en })
    .bind(&aliases_json)
    .bind(&keep_id)
    .execute(&mut *tx)
    .await
    .map_err(|error| error.to_string())?;
    sqlx::query("DELETE FROM people WHERE id = ?")
        .bind(&merge_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
    tx.commit().await.map_err(|error| error.to_string())?;
    catalog.close().await;
    let sync = sync_catalog(&state.pool, &dir).await;
    let suffix = match sync {
        Ok(result) => result.message,
        Err(error) => format!("همگام‌سازی ناموفق: {error}"),
    };
    Ok(CatalogPeopleMerge {
        ok: true,
        moved_links: moved,
        message: format!("{} نقش منتقل شد. {suffix}", moved),
    })
}
