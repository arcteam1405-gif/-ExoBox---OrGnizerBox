//! موتور پروکسی محلی از روی کانفیگ VLESS.
//!
//! کانفیگ VLESS (tcp/ws/grpc/httpupgrade/xhttp + tls) پارس می‌شود و برای
//! هستهٔ رسمی Xray به یک کانفیگ JSON تبدیل می‌شود. هسته به‌صورت مخفی (بدون
//! پنجره کنسول) اجرا و مدیریت می‌شود و دو شنوندهٔ محلی روی 127.0.0.1 باز
//! می‌کند: HTTP proxy و SOCKS5. سپس همهٔ درخواست‌های TMDb، پوستر و
//! دانلود تریلر از همین مسیر عبور می‌کنند.
//!
//! هسته در `app_data/bin/xray.exe` نگهداری می‌شود و در صورت نبود، با فرمان
//! صریح کاربر از انتشار رسمی GitHub دانلود می‌شود.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::commands::settings::{load_settings, save_settings};
use crate::state::AppState;

pub const DEFAULT_HTTP_PORT: u16 = 10809;
pub const DEFAULT_SOCKS_PORT: u16 = 10808;
const CORE_DOWNLOAD_URL: &str =
    "https://github.com/XTLS/Xray-core/releases/latest/download/Xray-windows-64.zip";
const CORE_MAX_BYTES: u64 = 120 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VlessConfig {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub encryption: String,
    pub flow: String,
    pub security: String,
    pub sni: String,
    pub fingerprint: String,
    pub alpn: Vec<String>,
    pub network: String,
    pub path: String,
    pub mode: String,
    pub extra: Option<Value>,
    pub remark: String,
}

pub struct ProxyRuntime {
    pub child: Option<Child>,
    pub http_port: u16,
    pub socks_port: u16,
    pub uri: Option<String>,
    pub client: Option<reqwest::Client>,
    pub started_at: Option<i64>,
    pub last_error: Option<String>,
}

impl Default for ProxyRuntime {
    fn default() -> Self {
        Self {
            child: None,
            http_port: DEFAULT_HTTP_PORT,
            socks_port: DEFAULT_SOCKS_PORT,
            uri: None,
            client: None,
            started_at: None,
            last_error: None,
        }
    }
}

impl ProxyRuntime {
    pub fn is_running(&self) -> bool {
        self.child.is_some() && self.client.is_some()
    }
}

static RUNNING: OnceLock<Mutex<()>> = OnceLock::new();

fn lock_guard() -> std::sync::MutexGuard<'static, ()> {
    RUNNING
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn decode(value: &str) -> String {
    percent_encoding_decode(value)
}

/// رمزگشایی ساده percent-encoding بدون افزودن وابستگی جدید.
fn percent_encoding_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok();
            if let Some(byte) = hex.and_then(|raw| u8::from_str_radix(raw, 16).ok()) {
                output.push(byte);
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).to_string()
}

fn query_value(pairs: &[(String, String)], key: &str) -> Option<String> {
    pairs
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, value)| value.clone())
}

fn alpn_list(value: Option<String>) -> Vec<String> {
    value
        .unwrap_or_default()
        .split(',')
        .map(|part| part.trim().to_string())
        .filter(|part| !part.is_empty())
        .collect()
}

/// پارس کانفیگ VLESS؛ خطاها با پیشوند `VLESS_` برای نمایش دقیق در UI برمی‌گردند.
pub fn parse_vless(uri: &str) -> Result<VlessConfig, String> {
    let trimmed = uri.trim();
    let lower = trimmed.to_lowercase();
    if !lower.starts_with("vless://") {
        return Err("VLESS_INVALID_SCHEME: کانفیگ باید با vless:// شروع شود.".to_string());
    }

    let without_scheme = &trimmed["vless://".len()..];
    let (body, remark) = match without_scheme.split_once('#') {
        Some((body, fragment)) => (body, decode(fragment)),
        None => (without_scheme, String::new()),
    };
    let (without_query, raw_query) = match body.split_once('?') {
        Some((left, right)) => (left, right),
        None => (body, ""),
    };

    let (userinfo, host_port) = without_query
        .rsplit_once('@')
        .ok_or_else(|| "VLESS_INVALID_URI: شناسه کاربر یا میزبان پیدا نشد.".to_string())?;

    if userinfo.trim().is_empty() {
        return Err("VLESS_INVALID_URI: UUID کاربر خالی است.".to_string());
    }
    let uuid = uuid::Uuid::parse_str(userinfo.trim())
        .map_err(|_| "VLESS_INVALID_UUID: UUID کانفیگ معتبر نیست.".to_string())?;

    let host_port = host_port.trim_end_matches('/');
    let (host, port_raw) = if host_port.starts_with('[') {
        let close = host_port
            .find(']')
            .ok_or_else(|| "VLESS_INVALID_HOST: آدرس IPv6 بسته نشده است.".to_string())?;
        let host = &host_port[1..close];
        let rest = &host_port[close + 1..];
        (host, rest.strip_prefix(':').unwrap_or(""))
    } else {
        host_port
            .rsplit_once(':')
            .ok_or_else(|| "VLESS_INVALID_PORT: پورت میزبان پیدا نشد.".to_string())?
    };

    let port: u16 = port_raw
        .trim()
        .parse()
        .map_err(|_| "VLESS_INVALID_PORT: پورت کانفیگ معتبر نیست.".to_string())?;

    let pairs: Vec<(String, String)> = raw_query
        .split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            (decode(key), decode(value))
        })
        .collect();

    let security = query_value(&pairs, "security")
        .unwrap_or_else(|| "none".to_string())
        .to_lowercase();
    if security != "tls" && security != "none" && security != "reality" {
        return Err(format!(
            "VLESS_UNSUPPORTED_SECURITY: امنیت «{security}» پشتیبانی نمی‌شود."
        ));
    }

    let network = query_value(&pairs, "type")
        .unwrap_or_else(|| "tcp".to_string())
        .to_lowercase();

    let extra = query_value(&pairs, "extra").and_then(|raw| {
        serde_json::from_str::<Value>(&raw)
            .ok()
            .filter(Value::is_object)
    });

    Ok(VlessConfig {
        id: uuid.to_string(),
        host: host.to_string(),
        port,
        encryption: query_value(&pairs, "encryption").unwrap_or_else(|| "none".to_string()),
        flow: query_value(&pairs, "flow").unwrap_or_default(),
        security,
        sni: query_value(&pairs, "sni").unwrap_or_else(|| host.to_string()),
        fingerprint: query_value(&pairs, "fp").unwrap_or_else(|| "chrome".to_string()),
        alpn: alpn_list(query_value(&pairs, "alpn")),
        network,
        path: query_value(&pairs, "path").unwrap_or_else(|| "/".to_string()),
        mode: query_value(&pairs, "mode").unwrap_or_else(|| "auto".to_string()),
        extra,
        remark,
    })
}

/// ساخت کانفیگ JSON هسته Xray از کانفیگ VLESS.
pub fn build_xray_config(
    config: &VlessConfig,
    http_port: u16,
    socks_port: u16,
) -> Result<Value, String> {
    let mut stream = Map::new();

    if config.security == "tls" || config.security == "reality" {
        stream.insert("security".into(), json!(config.security));
        if !config.alpn.is_empty() {
            stream.insert("tlsSettings".into(), json!({
                "serverName": config.sni,
                "allowInsecure": false,
                "fingerprint": config.fingerprint,
                "alpn": config.alpn,
            }));
        } else {
            stream.insert("tlsSettings".into(), json!({
                "serverName": config.sni,
                "allowInsecure": false,
                "fingerprint": config.fingerprint,
            }));
        }
    } else {
        stream.insert("security".into(), json!("none"));
    }

    match config.network.as_str() {
        "xhttp" => {
            stream.insert("network".into(), json!("xhttp"));
            let mut xhttp = json!({
                "path": config.path,
                "mode": if config.mode.is_empty() { "auto" } else { &config.mode },
                "host": config.sni,
            });
            if let Some(extra) = &config.extra {
                xhttp["extra"] = extra.clone();
            }
            stream.insert("xhttpSettings".into(), xhttp);
        }
        "ws" | "websocket" => {
            stream.insert("network".into(), json!("ws"));
            stream.insert(
                "wsSettings".into(),
                json!({ "path": config.path, "headers": { "Host": config.sni } }),
            );
        }
        "grpc" => {
            stream.insert("network".into(), json!("grpc"));
            stream.insert(
                "grpcSettings".into(),
                json!({ "serviceName": config.path.trim_start_matches('/') }),
            );
        }
        "httpupgrade" => {
            stream.insert("network".into(), json!("httpupgrade"));
            stream.insert(
                "httpupgradeSettings".into(),
                json!({ "path": config.path, "host": config.sni }),
            );
        }
        "tcp" | "raw" | "" => {
            stream.insert("network".into(), json!("tcp"));
        }
        other => {
            return Err(format!(
                "VLESS_UNSUPPORTED_TRANSPORT: ترنسپورت «{other}» پشتیبانی نمی‌شود."
            ));
        }
    }

    let mut user = json!({
        "id": config.id,
        "encryption": if config.encryption.is_empty() { "none" } else { &config.encryption },
        "level": 0,
    });
    if !config.flow.is_empty() {
        user["flow"] = json!(config.flow);
    }

    Ok(json!({
        "log": { "loglevel": "warning" },
        "inbounds": [
            {
                "listen": "127.0.0.1",
                "port": socks_port,
                "protocol": "socks",
                "settings": { "udp": true, "auth": "noauth" },
                "sniffing": { "enabled": true, "destOverride": ["http", "tls", "quic"] }
            },
            {
                "listen": "127.0.0.1",
                "port": http_port,
                "protocol": "http",
                "settings": { "allowTransparent": false }
            }
        ],
        "outbounds": [
            {
                "protocol": "vless",
                "settings": {
                    "vnext": [{
                        "address": config.host,
                        "port": config.port,
                        "users": [user]
                    }]
                },
                "streamSettings": Value::Object(stream)
            },
            { "protocol": "freedom", "tag": "direct" }
        ]
    }))
}

fn core_file_name() -> &'static str {
    if cfg!(windows) {
        "xray.exe"
    } else {
        "xray"
    }
}

pub fn bin_dir(app_dir: &Path) -> PathBuf {
    app_dir.join("bin")
}

/// مسیر هسته: تنظیمات کاربر ← متغیر محیطی ← پوشه برنامه ← PATH.
pub fn resolve_core(app_dir: &Path) -> Option<PathBuf> {
    let settings = load_settings(app_dir);
    if let Some(raw) = settings.proxy_core_path.as_deref() {
        let path = PathBuf::from(raw.trim());
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(raw) = std::env::var("XRAY_PATH") {
        let path = PathBuf::from(raw.trim());
        if path.is_file() {
            return Some(path);
        }
    }
    let bundled = bin_dir(app_dir).join(core_file_name());
    if bundled.is_file() {
        return Some(bundled);
    }
    if let Ok(path) = std::env::var("PATH") {
        for folder in std::env::split_paths(&path) {
            let candidate = folder.join(core_file_name());
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn port_is_open(port: u16) -> bool {
    std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(400),
    )
    .is_ok()
}

fn port_is_free(port: u16) -> bool {
    std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
}

fn hidden_command(path: &Path) -> Command {
    let mut command = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn tail_of(path: &Path, max_chars: usize) -> String {
    let Ok(mut file) = std::fs::File::open(path) else {
        return String::new();
    };
    let len = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    let start = len.saturating_sub(4096);
    let _ = file.seek(SeekFrom::Start(start));
    let mut buffer = String::new();
    let _ = file.read_to_string(&mut buffer);
    let trimmed = buffer.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    let from = chars.len().saturating_sub(max_chars);
    chars[from..].iter().collect()
}

fn stop_locked(runtime: &mut ProxyRuntime) {
    if let Some(mut child) = runtime.child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    runtime.client = None;
    runtime.started_at = None;
}

pub fn stop(state: &AppState) -> Result<(), String> {
    let _guard = lock_guard();
    let mut runtime = state
        .proxy
        .lock()
        .map_err(|_| "PROXY_LOCK: قفل موتور پروکسی در دسترس نیست.".to_string())?;
    stop_locked(&mut runtime);
    Ok(())
}

fn start_locked(state: &AppState) -> Result<(), String> {
    let settings = load_settings(&state.app_dir);
    let uri = settings
        .vless_uri
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "VLESS_URI_MISSING: ابتدا کانفیگ VLESS را در تنظیمات وارد کنید.".to_string())?
        .to_string();

    let config = parse_vless(&uri)?;
    let core = resolve_core(&state.app_dir).ok_or_else(|| {
        "XRAY_CORE_MISSING: هسته Xray پیدا نشد. دکمه «دانلود هسته» را بزنید یا مسیر xray.exe را ثبت کنید."
            .to_string()
    })?;

    let http_port = settings.proxy_http_port.unwrap_or(DEFAULT_HTTP_PORT);
    let socks_port = settings.proxy_socks_port.unwrap_or(DEFAULT_SOCKS_PORT);
    if http_port == socks_port {
        return Err("PROXY_PORT_CONFLICT: پورت HTTP و SOCKS باید متفاوت باشند.".to_string());
    }

    {
        let mut runtime = state
            .proxy
            .lock()
            .map_err(|_| "PROXY_LOCK: قفل موتور پروکسی در دسترس نیست.".to_string())?;
        stop_locked(&mut runtime);
        runtime.http_port = http_port;
        runtime.socks_port = socks_port;
        runtime.uri = Some(uri.clone());
        runtime.last_error = None;
    }

    for port in [http_port, socks_port] {
        if !port_is_free(port) {
            let message = format!(
                "PROXY_PORT_BUSY: پورت محلی {port} آزاد نیست؛ برنامه دیگری از آن استفاده می‌کند."
            );
            let mut runtime = state.proxy.lock().map_err(|_| message.clone())?;
            runtime.last_error = Some(message.clone());
            return Err(message);
        }
    }

    let config_dir = state.app_dir.join("proxy");
    std::fs::create_dir_all(&config_dir)
        .map_err(|error| format!("PROXY_CONFIG_DIR: ساخت پوشه پروکسی ناموفق بود: {error}"))?;
    let config_path = config_dir.join("config.json");
    let pretty = serde_json::to_string_pretty(&build_xray_config(&config, http_port, socks_port)?)
        .map_err(|error| format!("PROXY_CONFIG: ساخت کانفیگ ناموفق بود: {error}"))?;
    std::fs::write(&config_path, pretty)
        .map_err(|error| format!("PROXY_CONFIG: نوشتن کانفیگ ناموفق بود: {error}"))?;

    let log_path = config_dir.join("xray.log");
    let log = std::fs::File::create(&log_path)
        .map_err(|error| format!("PROXY_LOG: ساخت فایل لاگ ناموفق بود: {error}"))?;
    let log_err = log
        .try_clone()
        .map_err(|error| format!("PROXY_LOG: کلون فایل لاگ ناموفق بود: {error}"))?;

    let mut child = hidden_command(&core)
        .arg("run")
        .arg("-c")
        .arg(&config_path)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err))
        .spawn()
        .map_err(|error| format!("PROXY_START: اجرای هسته Xray ناموفق بود: {error}"))?;

    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if port_is_open(http_port) && port_is_open(socks_port) {
            break;
        }
        if let Ok(Some(status)) = child.try_wait() {
            let tail = tail_of(&log_path, 900);
            let message = format!(
                "PROXY_CORE_EXIT: هسته Xray بسته شد ({status}).{}",
                if tail.is_empty() {
                    String::new()
                } else {
                    format!(" جزئیات: {tail}")
                }
            );
            let mut runtime = state.proxy.lock().map_err(|_| message.clone())?;
            runtime.last_error = Some(message.clone());
            return Err(message);
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            let tail = tail_of(&log_path, 900);
            let message = format!(
                "PROXY_TIMEOUT: پورت محلی در ۲۰ ثانیه باز نشد.{}",
                if tail.is_empty() {
                    String::new()
                } else {
                    format!(" لاگ: {tail}")
                }
            );
            let mut runtime = state.proxy.lock().map_err(|_| message.clone())?;
            runtime.last_error = Some(message.clone());
            return Err(message);
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    let proxy_url = format!("http://127.0.0.1:{http_port}");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(40))
        .user_agent("CinematecMac/1.0 (+tauri)")
        .proxy(
            reqwest::Proxy::all(&proxy_url)
                .map_err(|error| format!("PROXY_CLIENT: ساخت کلاینت پروکسی ناموفق بود: {error}"))?,
        )
        .build()
        .map_err(|error| format!("PROXY_CLIENT: ساخت کلاینت پروکسی ناموفق بود: {error}"))?;

    let mut runtime = state
        .proxy
        .lock()
        .map_err(|_| "PROXY_LOCK: قفل موتور پروکسی در دسترس نیست.".to_string())?;
    runtime.child = Some(child);
    runtime.client = Some(client);
    runtime.started_at = Some(crate::commands::drives::now_millis());
    runtime.last_error = None;
    Ok(())
}

pub fn start(state: &AppState) -> Result<(), String> {
    let _guard = lock_guard();
    start_locked(state)
}

/// کلاینت شبکه‌ای فعال: در صورت اجرای پروکسی از آن، وگرنه اتصال مستقیم.
pub fn network_client(state: &AppState) -> reqwest::Client {
    if let Ok(runtime) = state.proxy.lock() {
        if let Some(client) = runtime.client.as_ref() {
            return client.clone();
        }
    }
    state.http.clone()
}

pub fn active_http_port(state: &AppState) -> Option<u16> {
    state
        .proxy
        .lock()
        .ok()
        .filter(|runtime| runtime.is_running())
        .map(|runtime| runtime.http_port)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyStatus {
    pub running: bool,
    pub uri_configured: bool,
    pub http_port: u16,
    pub socks_port: u16,
    pub core_available: bool,
    pub core_path: Option<String>,
    pub started_at: Option<i64>,
    pub last_error: Option<String>,
    pub enabled: bool,
    pub message: String,
}

fn status_of(state: &AppState) -> ProxyStatus {
    let settings = load_settings(&state.app_dir);
    let (running, started_at, runtime_http, runtime_socks, last_error) = match state.proxy.lock() {
        Ok(runtime) => (
            runtime.is_running(),
            runtime.started_at,
            runtime.http_port,
            runtime.socks_port,
            runtime.last_error.clone(),
        ),
        Err(_) => (false, None, DEFAULT_HTTP_PORT, DEFAULT_SOCKS_PORT, Some("PROXY_LOCK".into())),
    };
    let http_port = if running {
        runtime_http
    } else {
        settings.proxy_http_port.unwrap_or(runtime_http)
    };
    let socks_port = if running {
        runtime_socks
    } else {
        settings.proxy_socks_port.unwrap_or(runtime_socks)
    };
    let core = resolve_core(&state.app_dir);
    let core_path = core
        .as_ref()
        .map(|path| path.to_string_lossy().to_string());
    let core_available = core.is_some();
    ProxyStatus {
        running,
        uri_configured: settings
            .vless_uri
            .as_deref()
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false),
        http_port,
        socks_port,
        core_available,
        core_path,
        started_at,
        last_error,
        enabled: settings.proxy_enabled.unwrap_or(false),
        message: if running {
            format!("پروکسی محلی روی 127.0.0.1:{http_port} فعال است.")
        } else if core.is_none() {
            "هسته Xray نصب نشده است؛ ابتدا آن را دانلود کنید.".to_string()
        } else {
            "پروکسی غیرفعال است.".to_string()
        },
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxySettingsView {
    pub vless_uri: String,
    pub enabled: bool,
    pub http_port: u16,
    pub socks_port: u16,
    pub core_path: String,
}

#[tauri::command]
pub fn get_proxy_settings(state: tauri::State<'_, AppState>) -> Result<ProxySettingsView, String> {
    let settings = load_settings(&state.app_dir);
    Ok(ProxySettingsView {
        vless_uri: settings.vless_uri.unwrap_or_default(),
        enabled: settings.proxy_enabled.unwrap_or(false),
        http_port: settings.proxy_http_port.unwrap_or(DEFAULT_HTTP_PORT),
        socks_port: settings.proxy_socks_port.unwrap_or(DEFAULT_SOCKS_PORT),
        core_path: settings.proxy_core_path.unwrap_or_default(),
    })
}

#[tauri::command]
pub fn save_proxy_settings(
    state: tauri::State<'_, AppState>,
    vless_uri: String,
    enabled: bool,
    http_port: u16,
    socks_port: u16,
    core_path: String,
) -> Result<ProxyStatus, String> {
    let cleaned = vless_uri.trim().to_string();
    if !cleaned.is_empty() {
        parse_vless(&cleaned)?;
    }
    if http_port < 1024 || socks_port < 1024 {
        return Err("PROXY_PORT_RANGE: پورت‌های محلی باید بزرگ‌تر از ۱۰۲۳ باشند.".to_string());
    }
    if http_port == socks_port {
        return Err("PROXY_PORT_CONFLICT: پورت HTTP و SOCKS باید متفاوت باشند.".to_string());
    }

    let mut settings = load_settings(&state.app_dir);
    settings.vless_uri = if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    };
    settings.proxy_enabled = Some(enabled);
    settings.proxy_http_port = Some(http_port);
    settings.proxy_socks_port = Some(socks_port);
    settings.proxy_core_path = if core_path.trim().is_empty() {
        None
    } else {
        Some(core_path.trim().to_string())
    };
    save_settings(&state.app_dir, &settings)?;
    Ok(status_of(&state))
}

#[tauri::command]
pub fn proxy_status(state: tauri::State<'_, AppState>) -> Result<ProxyStatus, String> {
    Ok(status_of(&state))
}

#[tauri::command]
pub async fn proxy_start(state: tauri::State<'_, AppState>) -> Result<ProxyStatus, String> {
    start(&state)?;
    Ok(status_of(&state))
}

#[tauri::command]
pub async fn proxy_stop(state: tauri::State<'_, AppState>) -> Result<ProxyStatus, String> {
    stop(&state)?;
    Ok(status_of(&state))
}

/// دانلود هسته رسمی Xray (نسخه ویندوز ۶۴بیتی) و استخراج آن با tar ویندوز.
#[tauri::command]
pub async fn proxy_download_core(
    state: tauri::State<'_, AppState>,
) -> Result<ProxyStatus, String> {
    let folder = bin_dir(&state.app_dir);
    tokio::fs::create_dir_all(&folder)
        .await
        .map_err(|error| format!("CORE_DIR: ساخت پوشه هسته ناموفق بود: {error}"))?;

    let response = state
        .http
        .get(CORE_DOWNLOAD_URL)
        .timeout(Duration::from_secs(300))
        .send()
        .await
        .map_err(|error| {
            format!("CORE_DOWNLOAD: دانلود هسته ناموفق بود (شبکه/فیلتر؟): {error}")
        })?;
    if !response.status().is_success() {
        return Err(format!(
            "CORE_DOWNLOAD: دانلود هسته با کد HTTP {} ناموفق بود.",
            response.status().as_u16()
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("CORE_DOWNLOAD: خواندن فایل هسته ناموفق بود: {error}"))?;
    if bytes.len() as u64 > CORE_MAX_BYTES {
        return Err("CORE_DOWNLOAD: حجم فایل هسته غیرمنتظره است.".to_string());
    }

    let zip_path = folder.join("xray-core.zip");
    tokio::fs::write(&zip_path, &bytes)
        .await
        .map_err(|error| format!("CORE_WRITE: ذخیره فایل هسته ناموفق بود: {error}"))?;

    let zip_for_command = zip_path.clone();
    let folder_for_command = folder.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut command = Command::new("tar");
        command
            .arg("-xf")
            .arg(&zip_for_command)
            .arg("-C")
            .arg(&folder_for_command);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let output = command.output();
        let tar_ok = output
            .as_ref()
            .map(|result| result.status.success())
            .unwrap_or(false);

        #[cfg(windows)]
        if !tar_ok {
            // برخی نصب‌های ویندوز tar ندارند؛ PowerShell همیشه موجود است.
            let script = format!(
                "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                zip_for_command.display().to_string().replace('\'', "''"),
                folder_for_command.display().to_string().replace('\'', "''")
            );
            let mut fallback = Command::new("powershell.exe");
            fallback
                .arg("-NoProfile")
                .arg("-NonInteractive")
                .arg("-ExecutionPolicy")
                .arg("Bypass")
                .arg("-Command")
                .arg(script);
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            fallback.creation_flags(CREATE_NO_WINDOW);
            let fallback_output = fallback
                .output()
                .map_err(|error| format!("CORE_EXTRACT: اجرای PowerShell ناموفق بود: {error}"))?;
            if !fallback_output.status.success() {
                let message = String::from_utf8_lossy(&fallback_output.stderr);
                return Err(format!("CORE_EXTRACT: استخراج فایل زیپ ناموفق بود: {message}"));
            }
        }

        Ok::<(), String>(())
    })
    .await
    .map_err(|error| format!("CORE_EXTRACT: {error}"))??;

    let _ = std::fs::remove_file(&zip_path);

    let extracted = folder.join(core_file_name());
    if !extracted.is_file() {
        return Err(
            "CORE_EXTRACT: فایل xray.exe در بسته دانلودشده پیدا نشد. مسیر هسته را دستی ثبت کنید."
                .to_string(),
        );
    }

    Ok(status_of(&state))
}

/// اجرای خودکار پروکسی در استارتاپ (در صورت فعال بودن در تنظیمات).
pub fn auto_start(state: &AppState) {
    let settings = load_settings(&state.app_dir);
    if !settings.proxy_enabled.unwrap_or(false)
        || settings
            .vless_uri
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
    {
        return;
    }
    if let Err(error) = start(state) {
        eprintln!("[proxy] اجرای خودکار ناموفق بود: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "vless://c4b75e69-7cc0-4be9-8ed2-e0ec1398419a@136.148.67.120:14912?encryption=none&security=tls&sni=136.148.67.120&fp=chrome&alpn=h2%2Chttp%2F1.1&type=xhttp&path=%2F&mode=auto&extra=%7B%22mode%22%3A%22auto%22%2C%22xPaddingBytes%22%3A%22100-1000%22%7D#%F0%9F%87%A9%F0%9F%87%AA-tcp-Bik5j3jLdVZDX";

    #[test]
    fn parses_xhttp_vless_uri() {
        let config = parse_vless(SAMPLE).expect("valid uri");
        assert_eq!(config.id, "c4b75e69-7cc0-4be9-8ed2-e0ec1398419a");
        assert_eq!(config.host, "136.148.67.120");
        assert_eq!(config.port, 14912);
        assert_eq!(config.security, "tls");
        assert_eq!(config.network, "xhttp");
        assert_eq!(config.path, "/");
        assert_eq!(config.mode, "auto");
        assert_eq!(config.alpn, vec!["h2", "http/1.1"]);
        assert_eq!(
            config.extra.as_ref().and_then(|value| value.get("xPaddingBytes")),
            Some(&json!("100-1000"))
        );
        assert!(config.remark.contains("Bik5j3jLdVZDX"));
    }

    #[test]
    fn builds_xhttp_tls_outbound() {
        let config = parse_vless(SAMPLE).unwrap();
        let value = build_xray_config(&config, 10809, 10808).unwrap();
        let outbound = &value["outbounds"][0];
        assert_eq!(outbound["protocol"], json!("vless"));
        assert_eq!(
            outbound["streamSettings"]["network"], json!("xhttp"),
            "transport must be xhttp"
        );
        assert_eq!(
            outbound["streamSettings"]["xhttpSettings"]["path"],
            json!("/")
        );
        assert_eq!(
            outbound["streamSettings"]["tlsSettings"]["serverName"],
            json!("136.148.67.120")
        );
        assert_eq!(value["inbounds"][0]["port"], json!(10808));
        assert_eq!(value["inbounds"][1]["port"], json!(10809));
        assert_eq!(outbound["settings"]["vnext"][0]["users"][0]["id"], json!(config.id));
    }

    #[test]
    fn rejects_invalid_uuid() {
        let error = parse_vless("vless://not-a-uuid@host:443?security=tls&type=tcp")
            .expect_err("must fail");
        assert!(error.starts_with("VLESS_INVALID_UUID"), "{error}");
    }
}
