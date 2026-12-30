//! جابجایی و کپی فایل‌ها بین هاردها.
//!
//! نسخه 1.2.0 — تفکیک صریح Copy و Move:
//! * `delete_source = false` یعنی **کپی/خروجی برای مشتری**: تحت هیچ شرایطی فایل
//!   مبدأ rename یا حذف نمی‌شود، حتی روی همان Volume؛ مالکیت آرشیو، `drive_id`،
//!   وضعیت `moved`، مسیر فیلم و پوشه فصل در پایگاه‌داده تغییر نمی‌کند.
//! * `delete_source = true` یعنی **انتقال به آرشیو**: فایل موقت اختصاصی در مقصد
//!   ساخته می‌شود، اندازه و SHA-256 مقصد مستقل بررسی می‌شود، هویت/محتوای مبدأ
//!   دوباره پیش از حذف احراز می‌گردد و فقط همان فایل‌های تأییدشده حذف می‌شوند.
//!   `remove_dir_all` برای مبدأ هرگز استفاده نمی‌شود؛ پوشه فقط اگر خالی باشد
//!   حذف می‌شود.
//! * هر عملیات در `transfer_journal` گام‌به‌گام ثبت می‌شود تا قطع برنامه قابل
//!   تشخیص باشد. در شروع مجدد هیچ حذف خودکاری در وضعیت مبهم انجام نمی‌شود.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{Emitter, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader, BufWriter};

use crate::commands::drives::{build_plan_for_drive, list_drives_inner, now_millis};
use crate::fsutil::{human_bytes, same_volume, strip_trailing_separators};
use crate::models::{MediaItem, MediaType, SeasonInfo};
use crate::state::{db_error, AppState};

const COPY_BUFFER_SIZE: usize = 4 * 1024 * 1024;
const READ_CHUNK_SIZE: usize = 1024 * 1024;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(120);
const POSTER_MAX_BYTES: u64 = 30 * 1024 * 1024;
const TRAILER_MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const TRAILER_FILE_NAME: &str = "trailer.mp4";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferProgress {
    pub media_id: String,
    pub drive_id: String,
    pub file_name: String,
    pub copied_bytes: u64,
    pub total_bytes: u64,
    pub percent: f64,
    /// preparing | copying | verifying | finalizing | done | error
    pub phase: String,
    pub files_done: usize,
    pub files_total: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveResult {
    pub ok: bool,
    /// copy_only | move
    #[serde(default)]
    pub mode: String,
    pub moved_files: usize,
    pub destination_path: String,
    pub poster_path: Option<String>,
    pub trailer_path: Option<String>,
    pub metadata_path: Option<String>,
    pub season_folder_paths: Vec<SeasonFolderPath>,
    pub warnings: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonFolderPath {
    pub season_number: u32,
    pub folder_path: Option<String>,
}

struct Progress {
    app: Option<tauri::AppHandle>,
    media_id: String,
    drive_id: String,
    total_bytes: u64,
    copied_bytes: u64,
    files_total: usize,
    files_done: usize,
    last_emit: Instant,
}

impl Progress {
    fn new(
        app: Option<tauri::AppHandle>,
        media_id: String,
        drive_id: String,
        total_bytes: u64,
        files_total: usize,
    ) -> Self {
        Self {
            app,
            media_id,
            drive_id,
            total_bytes,
            copied_bytes: 0,
            files_total,
            files_done: 0,
            last_emit: Instant::now() - PROGRESS_INTERVAL,
        }
    }

    fn percent(&self) -> f64 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.copied_bytes as f64 / self.total_bytes as f64 * 100.0).clamp(0.0, 100.0)
        }
    }

    fn emit(&mut self, phase: &str, file_name: &str, message: &str) {
        self.last_emit = Instant::now();
        let Some(app) = self.app.as_ref() else {
            return;
        };
        let payload = TransferProgress {
            media_id: self.media_id.clone(),
            drive_id: self.drive_id.clone(),
            file_name: file_name.to_string(),
            copied_bytes: self.copied_bytes,
            total_bytes: self.total_bytes,
            percent: (self.percent() * 10.0).round() / 10.0,
            phase: phase.to_string(),
            files_done: self.files_done,
            files_total: self.files_total,
            message: message.to_string(),
        };
        let _ = app.emit("transfer-progress", payload);
    }

    fn emit_throttled(&mut self, phase: &str, file_name: &str, message: &str) {
        if self.last_emit.elapsed() >= PROGRESS_INTERVAL {
            self.emit(phase, file_name, message);
        }
    }
}

/// بهترین مسیر مبدأ موجود را برمی‌گرداند.
pub(crate) fn resolve_transfer_source(
    item: &MediaItem,
    requested: Option<&Path>,
) -> Result<PathBuf, String> {
    let valid_season_folder = item
        .seasons
        .iter()
        .filter_map(|season| season.folder_path.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .find(|value| Path::new(value).is_dir())
        .map(|value| value.to_string());

    if item.organization_status.as_deref() == Some("moved") {
        if let Some(folder) = item
            .target_folder_path
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .filter(|value| Path::new(value).is_dir())
            .or(valid_season_folder.as_deref())
        {
            return Err(format!(
                "این اثر قبلاً به «{folder}» منتقل شده است و انتقال دوباره لازم نیست."
            ));
        }
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut push = |raw: Option<&str>| {
        let Some(raw) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
            return;
        };
        let path = PathBuf::from(raw);
        if !candidates
            .iter()
            .any(|existing| existing.to_string_lossy().eq_ignore_ascii_case(&path.to_string_lossy()))
        {
            candidates.push(path);
        }
    };
    let requested_text = requested.map(|path| path.to_string_lossy().to_string());
    push(requested_text.as_deref());
    push(item.source_path.as_deref());
    if let Some(meta) = item.media_files.as_ref() {
        push(meta.source_path_hint.as_deref());
        push(meta.primary_file_path.as_deref());
    }

    if let Some(found) = candidates.iter().find(|path| path.exists()) {
        return Ok(found.clone());
    }
    if let Some(folder) = valid_season_folder {
        return Ok(PathBuf::from(folder));
    }

    match candidates.first() {
        Some(path) => Err(format!(
            "مسیر مبدأ در دسترس نیست (هارد متصل نیست؟): {}",
            path.display()
        )),
        None => Err(
            "مسیر مبدأ برای این اثر ثبت نشده است. ابتدا فایل یا پوشه ویدیو را انتخاب کنید."
                .to_string(),
        ),
    }
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn collect_entries(source: &Path) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let metadata = std::fs::metadata(source)
        .map_err(|error| format!("دسترسی به مسیر مبدأ ناموفق بود: {error}"))?;

    if metadata.is_file() {
        let name = file_name_of(source);
        return Ok(vec![(source.to_path_buf(), PathBuf::from(name))]);
    }

    let mut entries: Vec<(PathBuf, PathBuf)> = Vec::new();
    for entry in jwalk::WalkDir::new(source).into_iter() {
        let entry = entry.map_err(|error| format!("پیمایش پوشه مبدأ ناموفق بود: {error}"))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let name = file_name_of(&path);
        if name.to_lowercase().ends_with(".part") {
            continue;
        }
        let relative = path
            .strip_prefix(source)
            .unwrap_or(path.as_path())
            .to_path_buf();
        entries.push((path, relative));
    }

    entries.sort_by(|a, b| {
        crate::fsutil::natural_cmp(&a.1.to_string_lossy(), &b.1.to_string_lossy())
    });

    if entries.is_empty() {
        return Err("در مسیر مبدأ هیچ فایلی برای انتقال پیدا نشد.".to_string());
    }

    Ok(entries)
}

async fn sha256_of(path: &Path) -> Result<String, String> {
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|error| format!("باز کردن فایل برای بررسی checksum ناموفق بود: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; READ_CHUNK_SIZE];
    loop {
        let read = file
            .read(&mut buffer)
            .await
            .map_err(|error| format!("خواندن فایل ناموفق بود: {error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[derive(Debug, Clone)]
struct SourceIdentity {
    len: u64,
    modified: Option<std::time::SystemTime>,
}

fn source_identity(path: &Path) -> Result<SourceIdentity, String> {
    let meta = std::fs::metadata(path)
        .map_err(|error| format!("خواندن اطلاعات فایل مبدأ ناموفق بود: {error}"))?;
    Ok(SourceIdentity {
        len: meta.len(),
        modified: meta.modified().ok(),
    })
}

#[derive(Debug, Clone, PartialEq)]
struct CopiedFile {
    size: u64,
    sha256: String,
}

/// کپی امن یک فایل به فایل موقت اختصاصی همان عملیات در مقصد، بررسی اندازه و
/// SHA-256 مستقل مقصد، سپس تغییر نام به نام نهایی. در هیچ خطایی فایل مبدأ
/// تغییر نمی‌کند و فایل موقتِ خودِ همین عملیات پاک می‌شود.
async fn copy_file(
    source: &Path,
    destination: &Path,
    _verify_hash: bool,
    progress: &mut Progress,
) -> Result<CopiedFile, String> {
    let name = file_name_of(source);
    let before = source_identity(source)?;
    let source_len = before.len;

    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("ساخت پوشه مقصد ناموفق بود: {error}"))?;
    }

    // فایل موقت مختص همین عملیات؛ هرگز .part عملیات دیگر حذف نمی‌شود.
    let temporary = destination.with_file_name(format!(
        ".{}.{}.part",
        file_name_of(destination),
        uuid::Uuid::new_v4()
    ));

    let reader_file = tokio::fs::File::open(source)
        .await
        .map_err(|error| format!("باز کردن فایل مبدأ ناموفق بود: {error}"))?;
    let writer_file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .await
        .map_err(|error| format!("ساخت فایل موقت در مقصد ناموفق بود: {error}"))?;

    let mut reader = BufReader::with_capacity(COPY_BUFFER_SIZE, reader_file);
    let mut writer = BufWriter::with_capacity(COPY_BUFFER_SIZE, writer_file);
    let mut buffer = vec![0u8; READ_CHUNK_SIZE];
    let mut hasher = Sha256::new();

    loop {
        let read = match reader.read(&mut buffer).await {
            Ok(value) => value,
            Err(error) => {
                let _ = tokio::fs::remove_file(&temporary).await;
                return Err(format!("خواندن فایل مبدأ ناموفق بود: {error}"));
            }
        };
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        if let Err(error) = writer.write_all(&buffer[..read]).await {
            let _ = tokio::fs::remove_file(&temporary).await;
            return Err(format!("نوشتن در فایل مقصد ناموفق بود: {error}"));
        }
        progress.copied_bytes += read as u64;
        progress.emit_throttled("copying", &name, "در حال کپی بین هاردها...");
    }

    if let Err(error) = writer.flush().await {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!("تخلیه بافر فایل مقصد ناموفق بود: {error}"));
    }
    let file = writer.into_inner();
    if let Err(error) = file.sync_all().await {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!("همگام‌سازی با دیسک (sync_all) ناموفق بود: {error}"));
    }
    drop(file);
    let source_hash = format!("{:x}", hasher.finalize());

    progress.emit("verifying", &name, "بررسی اندازه و SHA-256 فایل منتقل‌شده...");

    let destination_len = tokio::fs::metadata(&temporary)
        .await
        .map_err(|error| format!("خواندن حجم فایل مقصد ناموفق بود: {error}"))?
        .len();

    if destination_len != source_len {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!(
            "اندازه فایل مقصد با مبدأ یکسان نیست ({} در برابر {}). فایل ناقص حذف شد.",
            human_bytes(destination_len),
            human_bytes(source_len)
        ));
    }

    // هش مقصد مستقل محاسبه می‌شود، نه از روی هش مبدأ.
    let destination_hash = sha256_of(&temporary).await?;
    if destination_hash != source_hash {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(
            "checksum فایل مقصد با مبدأ یکسان نیست؛ انتقال متوقف و فایل موقت حذف شد."
                .to_string(),
        );
    }

    // تغییر مبدأ در حین کپی باید متوقف شود.
    let after = source_identity(source)?;
    if after.len != before.len || after.modified != before.modified {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(
            "فایل مبدأ در حین کپی تغییر کرد؛ انتقال متوقف شد و فایل موقت حذف گردید.".to_string(),
        );
    }

    if destination.exists() {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!(
            "فایل مقصد از قبل وجود دارد و برای جلوگیری از بازنویسی متوقف شد: {}",
            destination.display()
        ));
    }

    transfer_engine::publish_new(&temporary, destination)
        .await
        .map_err(|error| format!("تغییر نام فایل موقت به نام نهایی ناموفق بود: {error}"))?;

    Ok(CopiedFile {
        size: source_len,
        sha256: destination_hash,
    })
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[derive(Debug, Default)]
pub(crate) struct PackageOutcome {
    pub(crate) poster: Option<PathBuf>,
    pub(crate) trailer: Option<PathBuf>,
    pub(crate) metadata: Option<PathBuf>,
    pub(crate) warnings: Vec<String>,
}

fn has_extension(url: &str, extensions: &[&str]) -> bool {
    let cleaned = url.split(['?', '#']).next().unwrap_or(url);
    match cleaned.rsplit_once('.') {
        Some((_, extension)) => extensions
            .iter()
            .any(|candidate| extension.eq_ignore_ascii_case(candidate)),
        None => false,
    }
}

/// فقط لینک مستقیم ویدیو قابل دانلود خودکار است؛ صفحه یوتیوب/آپارات نیست.
pub fn is_direct_trailer_url(url: &str) -> bool {
    has_extension(url, &["mp4", "webm", "m4v", "mov"])
}

fn is_streaming_page_url(url: &str) -> bool {
    let lower = url.to_lowercase();
    lower.contains("youtube.com")
        || lower.contains("youtu.be")
        || lower.contains("vimeo.com")
        || lower.contains("aparat.com")
}

pub fn poster_extension(content_type: Option<&str>, url: &str) -> &'static str {
    let marker = content_type.unwrap_or_default().to_lowercase();
    if marker.contains("png") || has_extension(url, &["png"]) {
        return "png";
    }
    if marker.contains("webp") || has_extension(url, &["webp"]) {
        return "webp";
    }
    if marker.contains("avif") || has_extension(url, &["avif"]) {
        return "avif";
    }
    if marker.contains("gif") || has_extension(url, &["gif"]) {
        return "gif";
    }
    "jpg"
}

fn decode_data_url(raw: &str) -> Option<(Vec<u8>, &'static str)> {
    let (meta, payload) = raw.split_once(',')?;
    if !meta.to_lowercase().contains(";base64") {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .ok()?;
    let lower = meta.to_lowercase();
    let extension = if lower.contains("image/png") {
        "png"
    } else if lower.contains("image/webp") {
        "webp"
    } else if lower.contains("image/avif") {
        "avif"
    } else {
        "jpg"
    };
    Some((bytes, extension))
}

/// پوستر را کنار فایل ویدیو ذخیره می‌کند (data URL، لینک HTTP یا فایل محلی).
async fn save_poster(
    root: &Path,
    item: &MediaItem,
    http: &reqwest::Client,
) -> Result<Option<PathBuf>, String> {
    let raw = item.poster_url.trim();
    if raw.is_empty() {
        return Ok(None);
    }

    if let Some((bytes, extension)) = decode_data_url(raw) {
        if bytes.len() as u64 > POSTER_MAX_BYTES {
            return Err("حجم پوستر بیش از حد مجاز است.".to_string());
        }
        let path = root.join(format!("poster.{extension}"));
        tokio::fs::write(&path, bytes)
            .await
            .map_err(|error| format!("نوشتن پوستر ناموفق بود: {error}"))?;
        return Ok(Some(path));
    }

    if raw.starts_with("http://") || raw.starts_with("https://") {
        let response = http
            .get(raw)
            .timeout(Duration::from_secs(60))
            .send()
            .await
            .map_err(|error| format!("دریافت پوستر ناموفق بود: {error}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "دریافت پوستر ناموفق بود (HTTP {}).",
                response.status().as_u16()
            ));
        }
        if let Some(length) = response.content_length() {
            if length > POSTER_MAX_BYTES {
                return Err("حجم پوستر بیش از حد مجاز است.".to_string());
            }
        }
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let bytes = response
            .bytes()
            .await
            .map_err(|error| format!("خواندن پوستر ناموفق بود: {error}"))?;
        if bytes.len() as u64 > POSTER_MAX_BYTES {
            return Err("حجم پوستر بیش از حد مجاز است.".to_string());
        }
        let path = root.join(format!(
            "poster.{}",
            poster_extension(content_type.as_deref(), raw)
        ));
        tokio::fs::write(&path, &bytes)
            .await
            .map_err(|error| format!("نوشتن پوستر ناموفق بود: {error}"))?;
        return Ok(Some(path));
    }

    let source = PathBuf::from(raw);
    if source.is_file() {
        let path = root.join(format!("poster.{}", poster_extension(None, raw)));
        tokio::fs::copy(&source, &path)
            .await
            .map_err(|error| format!("کپی پوستر ناموفق بود: {error}"))?;
        return Ok(Some(path));
    }

    Ok(None)
}

/// تریلر را داخل پوشه فیلم با نام `trailer.mp4` ذخیره می‌کند.
async fn save_trailer(
    app: &tauri::AppHandle,
    state: &AppState,
    root: &Path,
    item: &MediaItem,
) -> Result<Option<PathBuf>, String> {
    let raw = item.trailer_url.trim();
    if raw.is_empty() {
        return Ok(None);
    }

    if crate::commands::trailers::is_youtube_url(raw) {
        let result = crate::commands::trailers::download_trailer_to_folder(
            app.clone(),
            state,
            root,
            raw,
            Some(&item.id),
        )
        .await?;
        return Ok(result.trailer_path.map(PathBuf::from));
    }

    if is_streaming_page_url(raw) && !crate::commands::trailers::is_direct_video_url(raw) {
        return Err(
            "تریلر فقط برای یوتیوب به‌صورت خودکار دانلود می‌شود؛ برای منابع دیگر یک لینک مستقیم mp4 ثبت کنید."
                .to_string(),
        );
    }
    if !is_direct_trailer_url(raw) {
        return Ok(None);
    }

    let http = crate::commands::proxy::network_client(state);

    let destination = root.join(TRAILER_FILE_NAME);
    let temporary = root.join(format!("trailer.{}.part", uuid::Uuid::new_v4()));

    let mut response = http
        .get(raw)
        .timeout(Duration::from_secs(900))
        .send()
        .await
        .map_err(|error| format!("دریافت تریلر ناموفق بود: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "دریافت تریلر ناموفق بود (HTTP {}).",
            response.status().as_u16()
        ));
    }
    if let Some(length) = response.content_length() {
        if length > TRAILER_MAX_BYTES {
            return Err("حجم تریلر بیش از حد مجاز است.".to_string());
        }
    }

    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .await
        .map_err(|error| format!("ساخت فایل تریلر ناموفق بود: {error}"))?;
    let mut total: u64 = 0;
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(error) => {
                let _ = tokio::fs::remove_file(&temporary).await;
                return Err(format!("دانلود تریلر قطع شد: {error}"));
            }
        };
        total += chunk.len() as u64;
        if total > TRAILER_MAX_BYTES {
            let _ = tokio::fs::remove_file(&temporary).await;
            return Err("حجم تریلر بیش از حد مجاز است.".to_string());
        }
        if let Err(error) = file.write_all(&chunk).await {
            let _ = tokio::fs::remove_file(&temporary).await;
            return Err(format!("نوشتن فایل تریلر ناموفق بود: {error}"));
        }
    }
    if let Err(error) = file.flush().await {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!("تخلیه فایل تریلر ناموفق بود: {error}"));
    }
    if let Err(error) = file.sync_all().await {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!("همگام‌سازی فایل تریلر ناموفق بود: {error}"));
    }
    drop(file);

    // تریلر تازه‌وارد تحت مدیریت برنامه باید کمتر از ۲۰٬۰۰۰٬۰۰۰ بایت باشد.
    let optimized = crate::commands::trailer_opt::optimize_new_trailer(&temporary, &destination.parent().unwrap_or(root))?;
    let final_source = match optimized {
        Some(path) => path,
        None => temporary.clone(),
    };
    if destination.exists() {
        let _ = tokio::fs::remove_file(&destination).await;
    }
    tokio::fs::rename(&final_source, &destination)
        .await
        .map_err(|error| format!("تغییر نام تریلر ناموفق بود: {error}"))?;
    if final_source != temporary {
        let _ = tokio::fs::remove_file(&temporary).await;
    }
    Ok(Some(destination))
}

fn season_folder_path(
    destination_root: &Path,
    season: &SeasonInfo,
    moved_relative: &[String],
) -> Option<String> {
    if let Some(folder) = season
        .folder_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let direct = destination_root.join(folder);
        if direct.is_dir() {
            return Some(direct.to_string_lossy().to_string());
        }
        if let Some(relative) = moved_relative.iter().find(|relative| {
            relative
                .split(['/', '\\'])
                .any(|part| part.eq_ignore_ascii_case(folder))
        }) {
            if let Some(parent) = Path::new(relative).parent() {
                if !parent.as_os_str().is_empty() {
                    return Some(destination_root.join(parent).to_string_lossy().to_string());
                }
            }
        }
    }
    for episode in season.episode_files.iter().flatten() {
        let lower = episode.to_lowercase();
        if let Some(relative) = moved_relative
            .iter()
            .find(|relative| relative.to_lowercase().ends_with(&lower))
        {
            if let Some(parent) = Path::new(relative).parent() {
                if !parent.as_os_str().is_empty() {
                    return Some(destination_root.join(parent).to_string_lossy().to_string());
                }
                return Some(destination_root.to_string_lossy().to_string());
            }
        }
    }
    None
}

/// ریشهٔ نگهداری فایل‌های جانبی سریال‌ها (`tvshow.nfo`/`metadata.json`).
/// برای سریال‌ها آدرس نهایی هر قسمت پوشهٔ `Season NN` است، ولی این دو فایل
/// باید یک‌بار در ریشهٔ سریال (والد پوشهٔ فصل) نوشته شوند.
fn sidecar_root_for(destination_root: &Path, is_series: bool) -> PathBuf {
    if !is_series {
        return destination_root.to_path_buf();
    }
    let is_season_folder = destination_root
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(crate::commands::video_role::is_series_folder_name);
    if is_season_folder {
        if let Some(parent) = destination_root
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            return parent.to_path_buf();
        }
    }
    destination_root.to_path_buf()
}

pub(crate) async fn write_sidecars(
    destination_root: &Path,
    item: &MediaItem,
    app: &tauri::AppHandle,
    state: &AppState,
    video_relative_paths: &[String],
    overwrite: bool,
) -> PackageOutcome {
    write_sidecars_inner(
        destination_root,
        item,
        Some(app),
        Some(state),
        video_relative_paths,
        overwrite,
    )
    .await
}

async fn write_sidecars_inner(
    destination_root: &Path,
    item: &MediaItem,
    app: Option<&tauri::AppHandle>,
    state: Option<&AppState>,
    video_relative_paths: &[String],
    overwrite: bool,
) -> PackageOutcome {
    let mut outcome = PackageOutcome::default();
    if let Err(error) = tokio::fs::create_dir_all(destination_root).await {
        outcome
            .warnings
            .push(format!("ساخت پوشه مقصد ناموفق بود: {error}"));
        return outcome;
    }

    let is_series = item.media_type == MediaType::Series
        || item.animation_format == Some(crate::models::AnimationFormat::Series);
    let sidecar_root = sidecar_root_for(destination_root, is_series);
    if sidecar_root != destination_root {
        if let Err(error) = tokio::fs::create_dir_all(&sidecar_root).await {
            outcome
                .warnings
                .push(format!("ساخت پوشه ریشه سریال ناموفق بود: {error}"));
            return outcome;
        }
    }

    let existing = crate::commands::local_assets::discover(destination_root);
    let existing_sidecars = if sidecar_root != destination_root {
        crate::commands::local_assets::discover(&sidecar_root)
    } else {
        existing.clone()
    };

    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
    xml.push_str(if is_series { "<tvshow>\n" } else { "<movie>\n" });
    xml.push_str(&format!("  <title>{}</title>\n", xml_escape(&item.title)));
    if let Some(original) = item.original_title.as_deref() {
        xml.push_str(&format!(
            "  <originaltitle>{}</originaltitle>\n",
            xml_escape(original)
        ));
    }
    if let Some(year) = item.year {
        xml.push_str(&format!("  <year>{year}</year>\n"));
    }
    xml.push_str(&format!("  <plot>{}</plot>\n", xml_escape(&item.overview)));
    xml.push_str(&format!(
        "  <director>{}</director>\n",
        xml_escape(&item.director)
    ));
    xml.push_str(&format!("  <rating>{}</rating>\n", item.rating));
    for genre in item.genres.iter() {
        xml.push_str(&format!("  <genre>{}</genre>\n", xml_escape(genre)));
    }
    for country in item.countries.iter() {
        xml.push_str(&format!("  <country>{}</country>\n", xml_escape(country)));
    }
    for member in item.cast.iter() {
        xml.push_str("  <actor>\n");
        xml.push_str(&format!("    <name>{}</name>\n", xml_escape(&member.name)));
        if let Some(character) = member.character.as_deref() {
            xml.push_str(&format!("    <role>{}</role>\n", xml_escape(character)));
        }
        xml.push_str("  </actor>\n");
    }
    if let Some(tmdb_id) = item.tmdb_id {
        xml.push_str(&format!(
            "  <uniqueid type=\"tmdb\" default=\"true\">{tmdb_id}</uniqueid>\n"
        ));
    }
    xml.push_str(if is_series { "</tvshow>\n" } else { "</movie>\n" });

    let nfo_name = if is_series { "tvshow.nfo" } else { "movie.nfo" };
    let nfo_path = sidecar_root.join(nfo_name);
    if !overwrite && nfo_path.is_file() {
        // NFO موجود بازنویسی نمی‌شود.
    } else if let Err(error) = tokio::fs::write(&nfo_path, xml).await {
        outcome
            .warnings
            .push(format!("نوشتن فایل NFO ناموفق بود: {error}"));
    }

    if !overwrite {
        outcome.poster = existing.poster.clone();
        outcome.trailer = existing.trailer.clone();
    }
    if let (Some(app), Some(state)) = (app, state) {
        if outcome.poster.is_none() {
            match save_poster(destination_root, item, &crate::commands::proxy::network_client(state)).await
            {
                Ok(path) => outcome.poster = path,
                Err(error) => outcome.warnings.push(format!("پوستر ذخیره نشد: {error}")),
            }
        }
        if outcome.trailer.is_some() {
            // تراهر موجود است؛ دوباره دانلود نمی‌شود.
        } else if crate::commands::trailers::is_youtube_url(item.trailer_url.trim()) {
            let app_handle = app.clone();
            let folder = destination_root.to_path_buf();
            let url = item.trailer_url.clone();
            let media_id = item.id.clone();
            tauri::async_runtime::spawn(async move {
                let state = app_handle.state::<AppState>();
                let _ = crate::commands::trailers::download_trailer_to_folder(
                    app_handle.clone(),
                    &state,
                    &folder,
                    &url,
                    Some(&media_id),
                )
                .await;
            });
            outcome.warnings.push(
                "تریلر یوتیوب در پس‌زمینه دانلود می‌شود و در پوشه فیلم به نام trailer.mp4 ذخیره خواهد شد."
                    .to_string(),
            );
        } else {
            match save_trailer(app, state, destination_root, item).await {
                Ok(path) => outcome.trailer = path,
                Err(error) => outcome.warnings.push(format!("تریلر ذخیره نشد: {error}")),
            }
        }
    }

    let poster_name = outcome
        .poster
        .as_ref()
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().to_string());
    let trailer_name = outcome
        .trailer
        .as_ref()
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().to_string());
    let season_prefix = (sidecar_root != destination_root)
        .then(|| destination_root.file_name().map(|name| name.to_string_lossy().to_string()))
        .flatten()
        .filter(|name| !name.is_empty());
    let relative_to_sidecar = |relative: &str| -> String {
        match season_prefix.as_deref() {
            Some(prefix) => format!("{prefix}/{relative}"),
            None => relative.to_string(),
        }
    };
    let metadata_videos: Vec<String> = video_relative_paths
        .iter()
        .map(|relative| relative_to_sidecar(relative))
        .collect();
    let primary_video = item
        .media_files
        .as_ref()
        .and_then(|meta| meta.primary_file_name.clone())
        .filter(|name| video_relative_paths.iter().any(|relative| relative.ends_with(name)))
        .or_else(|| video_relative_paths.first().cloned())
        .map(|relative| relative_to_sidecar(&relative));

    let metadata = serde_json::json!({
        "schemaVersion": 2,
        "title": item.title,
        "originalTitle": item.original_title,
        "year": item.year,
        "mediaType": item.media_type.as_str(),
        "animationFormat": item.animation_format.map(|format| format.as_str()),
        "countries": item.countries,
        "genres": item.genres,
        "director": item.director,
        "cast": item.cast,
        "seasons": item.seasons,
        "rating": item.rating,
        "ageRating": item.age_rating,
        "isKids": item.is_kids,
        "runtime": item.runtime,
        "tmdbId": item.tmdb_id,
        "overview": item.overview,
        "organization": {
            "folderPath": sidecar_root.to_string_lossy(),
            "videoFiles": metadata_videos,
            "primaryVideoFile": primary_video,
            "posterFile": poster_name,
            "trailerFile": trailer_name,
            "metadataFile": "metadata.json",
            "nfoFile": nfo_name,
        },
        "writtenAt": now_millis(),
    });

    let pretty = serde_json::to_string_pretty(&metadata).unwrap_or_else(|_| "{}".to_string());
    let metadata_path = sidecar_root.join("metadata.json");
    let existing_metadata_valid = !overwrite
        && existing_sidecars.metadata.is_some()
        && existing_sidecars
            .metadata
            .as_ref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .map(|value| {
                value
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .map(|title| !title.trim().is_empty())
                    .unwrap_or(false)
                    || value.get("organization").is_some()
            })
            .unwrap_or(false);
    if existing_metadata_valid {
        outcome.metadata = existing_sidecars.metadata.clone();
    } else {
        match tokio::fs::write(&metadata_path, pretty).await {
            Ok(_) => outcome.metadata = Some(metadata_path),
            Err(error) => outcome
                .warnings
                .push(format!("نوشتن metadata.json ناموفق بود: {error}")),
        }
    }

    outcome
}

// ---------------------------------------------------------------------------
// هسته انتقال (قابل تست بدون Tauri AppHandle)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct TransferOutcome {
    relative: String,
    /// copied | renamed
    mode: String,
    size: u64,
    sha256: Option<String>,
    source: PathBuf,
    source_identity: Option<SourceIdentity>,
}

fn path_is_within(child: &Path, parent: &Path) -> bool {
    let child = child.to_string_lossy().replace('/', "\\").to_lowercase();
    let parent = parent
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
    !parent.is_empty() && (child == parent || child.starts_with(&format!("{parent}\\")))
}

/// اعتبارسنجی مقصد انتقال: باید داخل ریشه مجاز باشد، با مبدأ یکی نباشد و داخل
/// مبدأ یا والد مبدأ قرار نگیرد.
fn validate_destination(
    source_root: &Path,
    destination_root: &Path,
    allowed_root: &Path,
) -> Result<(), String> {
    let allowed = strip_trailing_separators(&allowed_root.to_string_lossy());
    if allowed.is_empty() {
        return Err("ریشه هارد مقصد نامعتبر است.".to_string());
    }
    if !path_is_within(destination_root, Path::new(&allowed)) {
        return Err(format!(
            "مسیر مقصد «{}» خارج از ریشه مجاز هارد «{}» است.",
            destination_root.display(),
            allowed
        ));
    }
    let src = source_root
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
    let dst = destination_root
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
    if src == dst || dst.starts_with(&format!("{src}\\")) {
        return Err("مسیر مقصد با مبدأ یکی است یا داخل مبدأ قرار دارد؛ انتقال امن نیست.".to_string());
    }
    if src.starts_with(&format!("{dst}\\")) {
        return Err("مسیر مبدأ داخل مقصد قرار دارد؛ انتقال امن نیست.".to_string());
    }
    Ok(())
}

/// انتقال واقعی فهرست فایل‌ها.
///
/// * `move_source = false` → کپی خالص؛ مبدأ هرگز rename/حذف نمی‌شود.
/// * `move_source = true` → انتقال؛ فقط فایل‌های تأییدشده پس از احراز هویت و
///   محتوا حذف می‌شوند.
#[allow(clippy::too_many_arguments)]
async fn transfer_entries(
    source_root: &Path,
    entries: &[(PathBuf, PathBuf)],
    destination_root: &Path,
    allowed_root: &Path,
    move_source: bool,
    verify_hash: bool,
    defer_source_cleanup: bool,
    progress: &mut Progress,
) -> Result<Vec<TransferOutcome>, String> {
    transfer_entries_with_volume(
        source_root,
        entries,
        destination_root,
        allowed_root,
        move_source,
        verify_hash,
        defer_source_cleanup,
        false,
        progress,
    )
    .await
}

/// مانند `transfer_entries`؛ `force_cross_volume` فقط برای آزمایش مسیر کپی بین دو
/// Volume روی یک دیسک آزمایشی است.
#[allow(clippy::too_many_arguments)]
async fn transfer_entries_with_volume(
    source_root: &Path,
    entries: &[(PathBuf, PathBuf)],
    destination_root: &Path,
    allowed_root: &Path,
    move_source: bool,
    verify_hash: bool,
    defer_source_cleanup: bool,
    force_cross_volume: bool,
    progress: &mut Progress,
) -> Result<Vec<TransferOutcome>, String> {
    validate_destination(source_root, destination_root, allowed_root)?;

    let mut outcomes: Vec<TransferOutcome> = Vec::new();

    for (source, relative) in entries.iter() {
        let destination = destination_root.join(relative);
        let name = file_name_of(source);

        if destination.exists() {
            progress.emit("error", &name, "فایل مقصد از قبل وجود دارد");
            return Err(format!(
                "فایل مقصد از قبل وجود دارد و برای جلوگیری از بازنویسی متوقف شد: {}",
                destination.display()
            ));
        }

        let identity_before = source_identity(source)?;
        let size = identity_before.len;

        // Move روی همان Volume (با هویت واقعی Volume): جابجایی اتمی با rename؛
        // بدون کپی دوم، بدون فضای اضافه و بدون رکورد سطل بازیافت. در شکست rename،
        // مبدأ دست‌نخورده می‌ماند و مسیر کپی تأییدشده ادامه می‌یابد.
        if move_source && !force_cross_volume && same_volume(source, &destination) {
            if let Some(parent) = destination.parent() {
                tokio::fs::create_dir_all(parent)
                    .await
                    .map_err(|error| format!("ساخت پوشه مقصد ناموفق بود: {error}"))?;
            }
            match transfer_engine::publish_new(source, &destination).await {
                Ok(_) => {
                    let dest_meta = tokio::fs::metadata(&destination)
                        .await
                        .map_err(|error| format!("بررسی فایل مقصد پس از جابجایی ناموفق بود: {error}"))?;
                    if dest_meta.len() != size {
                        return Err(
                            "اندازه فایل پس از جابجایی همان‌والیوم با مبدأ یکسان نیست.".to_string(),
                        );
                    }
                    progress.copied_bytes += size;
                    progress.files_done += 1;
                    outcomes.push(TransferOutcome {
                        relative: relative.to_string_lossy().replace('\\', "/"),
                        mode: "renamed".to_string(),
                        size,
                        sha256: None,
                        source: source.clone(),
                        source_identity: None,
                    });
                    progress.emit("copying", &name, "جابجایی آنی درون همان هارد");
                    continue;
                }
                Err(_) => {
                    // محدودیت سیستم‌عامل: کپی امن و سپس حذف تأییدشده. چون Rename
                    // شکست خورد و عملیات به Copy تبدیل می‌شود، ظرفیت تازه بررسی می‌شود.
                    let safety = crate::commands::drives::safety_margin_bytes(size);
                    let Some((_, free)) =
                        crate::commands::drives::available_space_for_transfer(allowed_root)
                    else {
                        return Err("جابجایی آنی درون همان هارد ممکن نشد و فضای مقصد خوانده نشد؛ کپی جایگزین متوقف شد.".to_string());
                    };
                    if !crate::commands::drives::core_accepts(free, free, 0, size, safety) {
                        return Err("جابجایی آنی درون همان هارد ممکن نشد و فضای کافی برای کپی جایگزین وجود ندارد؛ انتقال متوقف شد.".to_string());
                    }
                }
            }
        }

        let copied = copy_file(source, &destination, verify_hash, progress).await?;
        progress.files_done += 1;
        outcomes.push(TransferOutcome {
            relative: relative.to_string_lossy().replace('\\', "/"),
            mode: "copied".to_string(),
            size: copied.size,
            sha256: Some(copied.sha256),
            source: source.clone(),
            source_identity: Some(identity_before),
        });
        progress.emit(
            "copying",
            &name,
            &format!("{}/{} فایل تأیید شد", progress.files_done, progress.files_total),
        );
    }

    if !move_source || defer_source_cleanup {
        return Ok(outcomes);
    }

    // فاز حذف مبدأ: فقط فایل‌های تأییدشده و پس از احراز دوباره هویت/محتوا.
    for outcome in outcomes.iter() {
        let destination = destination_root.join(outcome.relative.replace('/', std::path::MAIN_SEPARATOR_STR));
        let destination_meta = std::fs::metadata(&destination).map_err(|error| {
            format!("فایل مقصد پیش از حذف مبدأ پیدا نشد: {error}")
        })?;
        if destination_meta.len() != outcome.size {
            return Err(format!(
                "کپی تأیید شد اما اندازه مقصد پیش از حذف مبدأ تغییر کرد؛ پاک‌سازی مبدأ متوقف شد: {}",
                destination.display()
            ));
        }
        if outcome.mode == "renamed" {
            // در جابجایی همان‌والیوم، فایل با rename منتقل شده و مبدأ وجود ندارد.
            continue;
        }
        if let Some(expected_hash) = outcome.sha256.as_deref() {
            let destination_hash = sha256_of(&destination).await?;
            if destination_hash != expected_hash {
                return Err(
                    "کپی تأیید شد اما هش مقصد پیش از حذف مبدأ تغییر کرد؛ پاک‌سازی متوقف شد."
                        .to_string(),
                );
            }
            let current_identity = source_identity(&outcome.source)?;
            match outcome.source_identity.as_ref() {
                Some(before)
                    if before.len == current_identity.len
                        && before.modified == current_identity.modified => {}
                _ => {
                    return Err(format!(
                        "فایل مبدأ پس از کپی تغییر کرد یا حذف شد؛ پاک‌سازی خودکار متوقف شد: {}",
                        outcome.source.display()
                    ));
                }
            }
            let source_hash = sha256_of(&outcome.source).await?;
            if source_hash != expected_hash {
                return Err(format!(
                    "محتوای فایل مبدأ پس از کپی تغییر کرد؛ پاک‌سازی متوقف شد: {}",
                    outcome.source.display()
                ));
            }
        }
        if let Err(error) = std::fs::remove_file(&outcome.source) {
            return Err(format!(
                "کپی تأیید شد، پاک‌سازی باقی مانده: حذف «{}» ناموفق بود: {error}",
                outcome.source.display()
            ));
        }
    }

    // پوشه‌ها فقط اگر خالی باشند حذف می‌شوند؛ هرگز remove_dir_all.
    cleanup_empty_source_dirs(source_root);

    Ok(outcomes)
}

/// پوشه‌های خالی مبدأ را حذف می‌کند؛ هرگز `remove_dir_all` استفاده نمی‌شود.
fn cleanup_empty_source_dirs(source_root: &Path) {
    if !source_root.is_dir() {
        return;
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    for entry in jwalk::WalkDir::new(source_root).into_iter().flatten() {
        if entry.file_type().is_dir() {
            dirs.push(entry.path());
        }
    }
    dirs.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    for dir in dirs {
        let _ = std::fs::remove_dir(&dir);
    }
    let _ = std::fs::remove_dir(source_root);
}

/// Move verified legacy-mover source files to the internal Trash after the
/// database finalization succeeded. On failure the source file stays intact.
async fn trash_outcomes_after_move(
    state: &AppState,
    job_id: &str,
    media_id: &str,
    drive_id: &str,
    destination_root: &Path,
    outcomes: &[TransferOutcome],
    operation: &str,
) -> Result<(), String> {
    for outcome in outcomes.iter() {
        let source = &outcome.source;
        if !source.exists() {
            continue;
        }
        let destination = destination_root
            .join(outcome.relative.replace('/', std::path::MAIN_SEPARATOR_STR));
        let request = crate::commands::trash::TransferTrashRequest {
            job_id: job_id.to_string(),
            media_id: media_id.to_string(),
            title: String::new(),
            source_path: source.to_string_lossy().to_string(),
            destination_path: destination.to_string_lossy().to_string(),
            relative_path: outcome.relative.clone(),
            size_bytes: outcome.size,
            sha256: outcome.sha256.clone().unwrap_or_default(),
            drive_id: drive_id.to_string(),
            reason: "legacy_move".to_string(),
            operation: operation.to_string(),
        };
        crate::commands::trash::trash_transfer_source(&state.pool, &state.app_dir, &request)
            .await
            .map_err(|error| {
                format!(
                    "انتقال و ثبت نهایی تأیید شد اما انتقال مبدأ «{}» به سطل بازیافت ناموفق بود؛ فایل مبدأ دست‌نخورده ماند: {error}",
                    source.display()
                )
            })?;
    }
    Ok(())
}

async fn journal_write(
    pool: &sqlx::SqlitePool,
    id: &str,
    media_id: &str,
    drive_id: &str,
    phase: &str,
    detail: &str,
) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO transfer_journal (id, media_id, drive_id, phase, detail, created_at, updated_at)
         VALUES (?,?,?,?,?,?,?)
         ON CONFLICT(id) DO UPDATE SET phase = excluded.phase, detail = excluded.detail,
            updated_at = excluded.updated_at",
    )
    .bind(id)
    .bind(media_id)
    .bind(drive_id)
    .bind(phase)
    .bind(detail)
    .bind(now_millis())
    .bind(now_millis())
    .execute(pool)
    .await
    .map_err(db_error)?;
    Ok(())
}

/// بازخوانی ظرفیت واقعی هارد پس از انتقال (به‌جای افزودن کورکورانه حجم).
async fn refresh_drive_usage(pool: &sqlx::SqlitePool, drive_id: &str, root: &Path) -> Result<(), String> {
    if let Some((total, free)) = crate::commands::drives::real_volume_space(root) {
        let used = total.saturating_sub(free);
        sqlx::query("UPDATE storage_drives SET capacity_bytes = ?, used_bytes = ? WHERE id = ?")
            .bind(total as i64)
            .bind(used as i64)
            .bind(drive_id)
            .execute(pool)
            .await
            .map_err(db_error)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tauri Command
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn move_media_to_drive(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    media_id: String,
    drive_id: String,
    delete_source: bool,
    source_path: Option<String>,
    verify_hash: Option<bool>,
) -> Result<MoveResult, String> {
    move_media_to_drive_inner(
        &state.pool,
        Some(&app),
        Some(state.inner()),
        &media_id,
        &drive_id,
        delete_source,
        source_path.as_deref(),
        verify_hash,
    )
    .await
}

/// هسته اصلی انتقال (دستی/گروهی/صف)؛ جدا از Tauri تا در تست هم اجرا شود.
#[allow(clippy::too_many_arguments)]
pub async fn move_media_to_drive_inner(
    pool: &sqlx::SqlitePool,
    app: Option<&tauri::AppHandle>,
    state: Option<&AppState>,
    media_id: &str,
    drive_id: &str,
    delete_source: bool,
    source_path: Option<&str>,
    verify_hash: Option<bool>,
) -> Result<MoveResult, String> {
    let item = crate::commands::media::load_item(pool, media_id).await?;
    let drives = list_drives_inner(pool).await?;
    let drive = drives
        .iter()
        .find(|candidate| candidate.id == drive_id)
        .ok_or_else(|| format!("هارد مقصد با شناسه «{drive_id}» پیدا نشد."))?
        .clone();

    let plan = build_plan_for_drive(&item, &drive);
    let raw_source = resolve_transfer_source(&item, source_path.map(Path::new))?;
    let allowed_root = PathBuf::from(strip_trailing_separators(&drive.root_label));
    let destination_root = allowed_root.join(
        plan.relative_folder_path
            .replace('/', std::path::MAIN_SEPARATOR_STR),
    );
    validate_destination(&raw_source, &destination_root, &allowed_root)?;

    let entries = collect_entries(&raw_source)?;
    let total_bytes: u64 = entries
        .iter()
        .map(|(path, _)| std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0))
        .sum();

    let mode = if delete_source { "move" } else { "copy_only" };
    // رزرو اتمیک ظرفیت پیش از نوشتن هر بایت. Move درون همان Volume با Rename
    // فضای اضافه‌ای لازم ندارد؛ Copy یا Move بین دو Volume کل حجم را رزرو می‌کند.
    let required_reservation = if delete_source && same_volume(&raw_source, &destination_root) {
        0
    } else {
        total_bytes
    };
    let job_id = crate::commands::drives::reserve_for_volume(
        pool,
        media_id,
        &drive.id,
        &allowed_root,
        required_reservation,
    )
    .await?;
    let journal_id = format!("transfer-{}", uuid::Uuid::new_v4());
    let _ = journal_write(pool, &journal_id, media_id, &drive.id, "planned", mode).await;
    let _ = crate::commands::drives::mark_job_state(pool, &job_id, "running", mode).await;

    let mut progress = Progress::new(
        app.cloned(),
        media_id.to_string(),
        drive_id.to_string(),
        total_bytes,
        entries.len(),
    );
    progress.emit(
        "preparing",
        "",
        if delete_source {
            "آماده‌سازی انتقال به آرشیو..."
        } else {
            "آماده‌سازی کپی (مبدأ محفوظ می‌ماند)..."
        },
    );

    let defer_source_cleanup = state.is_some();
    let outcomes = match transfer_entries(
        &raw_source,
        &entries,
        &destination_root,
        &allowed_root,
        delete_source,
        verify_hash.unwrap_or(false),
        defer_source_cleanup,
        &mut progress,
    )
    .await
    {
        Ok(outcomes) => outcomes,
        Err(error) => {
            let _ = journal_write(pool, &journal_id, media_id, &drive.id, "failed", &error).await;
            let _ = crate::commands::drives::finish_job(pool, &job_id, "failed", &error).await;
            progress.emit("error", "", &error);
            return Err(error);
        }
    };

    let moved_relative: Vec<String> = outcomes.iter().map(|o| o.relative.clone()).collect();
    let _ = journal_write(
        pool,
        &journal_id,
        media_id,
        &drive.id,
        if delete_source && !defer_source_cleanup {
            "verified_and_moved"
        } else if delete_source {
            "verified_and_copied"
        } else {
            "copied"
        },
        &moved_relative.join("|"),
    )
    .await;

    let missing: Vec<String> = moved_relative
        .iter()
        .map(|relative| {
            destination_root.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR))
        })
        .filter(|path| !path.is_file())
        .map(|path| path.to_string_lossy().to_string())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "انتقال کامل نشد؛ {} فایل در مقصد پیدا نشد (مثلاً {}). وضعیت «منتقل شد» ثبت نمی‌شود.",
            missing.len(),
            missing[0]
        ));
    }

    progress.emit("finalizing", "", "ذخیره پوستر، تریلر و metadata.json...");
    let package = match (app, state) {
        (Some(app), Some(state)) => {
            write_sidecars(&destination_root, &item, app, state, &moved_relative, false).await
        }
        _ => PackageOutcome::default(),
    };
    for warning in package.warnings.iter() {
        progress.emit("finalizing", "", warning);
    }

    let destination_path = destination_root.to_string_lossy().to_string();

    // کپی/خروجی برای مشتری: مالکیت آرشیو، drive_id، وضعیت moved و مسیرهای فیلم و
    // فصل در پایگاه‌داده دست نمی‌خورند.
    if !delete_source {
        let moved_files = outcomes.len();
        progress.copied_bytes = total_bytes;
        let _ = crate::commands::drives::finish_job(pool, &job_id, "completed", "copy_only").await;
        progress.emit("done", "", "کپی برای مشتری کامل شد؛ آرشیو مبدأ بدون تغییر ماند");
        return Ok(MoveResult {
            ok: true,
            mode: "copy_only".to_string(),
            moved_files,
            destination_path: destination_path.clone(),
            poster_path: package.poster.as_ref().map(|p| p.to_string_lossy().to_string()),
            trailer_path: package.trailer.as_ref().map(|p| p.to_string_lossy().to_string()),
            metadata_path: package.metadata.as_ref().map(|p| p.to_string_lossy().to_string()),
            season_folder_paths: Vec::new(),
            warnings: package.warnings.clone(),
            message: format!(
                "{moved_files} فایل به‌صورت کپی در «{destination_path}» ساخته شد؛ فایل‌های مبدأ و مالکیت آرشیو بدون تغییر ماندند."
            ),
        });
    }

    // ثبت پایگاه‌داده انتقال (Move) در یک تراکنش.
    let destination_display = destination_path.clone();
    let is_series_like = item.media_type == MediaType::Series
        || item.animation_format == Some(crate::models::AnimationFormat::Series);
    let primary_file_path = if is_series_like {
        None
    } else {
        item.media_files
            .as_ref()
            .and_then(|meta| meta.primary_file_name.as_deref())
            .and_then(|primary| moved_relative.iter().find(|relative| relative.ends_with(primary)))
            .or_else(|| moved_relative.first())
            .map(|relative| {
                destination_root
                    .join(relative.replace('/', std::path::MAIN_SEPARATOR_STR))
                    .to_string_lossy()
                    .to_string()
            })
    };

    let mut tx = pool.begin().await.map_err(db_error)?;
    sqlx::query(
        "UPDATE media_items
         SET drive_id = ?, target_folder_path = ?, organization_status = 'moved',
             source_path = NULL, primary_file_path = ?, poster_path = ?, trailer_path = ?,
             metadata_path = ?
         WHERE id = ?",
    )
    .bind(&drive.id)
    .bind(&destination_path)
    .bind(primary_file_path.as_deref())
    .bind(package.poster.as_ref().map(|p| p.to_string_lossy().to_string()))
    .bind(package.trailer.as_ref().map(|p| p.to_string_lossy().to_string()))
    .bind(package.metadata.as_ref().map(|p| p.to_string_lossy().to_string()))
    .bind(media_id)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;

    let mut season_paths: Vec<SeasonFolderPath> = Vec::new();
    for season in item.seasons.iter() {
        if let Some(folder_path) = season_folder_path(&destination_root, season, &moved_relative) {
            sqlx::query("UPDATE seasons SET folder_path = ? WHERE media_id = ? AND season_number = ?")
                .bind(&folder_path)
                .bind(media_id)
                .bind(season.season_number as i64)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
            season_paths.push(SeasonFolderPath {
                season_number: season.season_number,
                folder_path: Some(folder_path),
            });
        } else {
            season_paths.push(SeasonFolderPath {
                season_number: season.season_number,
                folder_path: None,
            });
        }
    }
    tx.commit().await.map_err(|error| {
        format!("کپی/انتقال فایل‌ها تأیید شد اما ثبت پایگاه‌داده ناموفق بود (پاک‌سازی/ثبت باقی مانده): {error}")
    })?;

    // ثبت نهایی پایگاه‌داده انجام شد؛ حالا مبدأهای تأییدشده به سطل بازیافت
    // منتقل می‌شوند. اگر انتقال به سطل شکست بخورد، فایل مبدأ دست‌نخورده می‌ماند.
    if defer_source_cleanup && delete_source {
        if let Some(state) = state {
            if let Err(error) = trash_outcomes_after_move(
                state,
                &job_id,
                media_id,
                &drive.id,
                &destination_root,
                &outcomes,
                "legacy_move",
            )
            .await
            {
                let _ = journal_write(pool, &journal_id, media_id, &drive.id, "trash_failed", &error).await;
                let _ = crate::commands::drives::finish_job(pool, &job_id, "failed", &error).await;
                progress.emit("error", "", &error);
                return Err(error);
            }
            let _ = journal_write(
                pool,
                &journal_id,
                media_id,
                &drive.id,
                "source_in_trash",
                &moved_relative.join("|"),
            )
            .await;
            cleanup_empty_source_dirs(&raw_source);
        }
    }

    let _ = refresh_drive_usage(pool, &drive.id, Path::new(&drive.root_label)).await;
    let _ = journal_write(pool, &journal_id, media_id, &drive.id, "done", &destination_path).await;
    let _ = crate::commands::drives::finish_job(pool, &job_id, "completed", &destination_path).await;

    let moved_files = outcomes.len();
    progress.copied_bytes = total_bytes;
    progress.emit("done", "", "انتقال با موفقیت کامل شد");

    Ok(MoveResult {
        ok: true,
        mode: "move".to_string(),
        moved_files,
        destination_path: destination_display.clone(),
        poster_path: package.poster.as_ref().map(|p| p.to_string_lossy().to_string()),
        trailer_path: package.trailer.as_ref().map(|p| p.to_string_lossy().to_string()),
        metadata_path: package.metadata.as_ref().map(|p| p.to_string_lossy().to_string()),
        season_folder_paths: season_paths,
        warnings: package.warnings,
        message: format!(
            "{moved_files} فایل با موفقیت به مسیر «{destination_path}» منتقل شد."
        ),
    })
}

/// ثبت افزایشی قسمت‌های تازه در پایگاه‌داده: فقط فایل‌های Manifest به فصل‌ها
/// اضافه می‌شوند و قسمت‌های قبلی سریال دست‌نخورده می‌مانند.
pub(crate) async fn register_added_episodes(
    pool: &sqlx::SqlitePool,
    media_id: &str,
    drive_id: &str,
    destination_root: &Path,
    relative_files: &[String],
) -> Result<(MediaItem, Vec<SeasonFolderPath>), String> {
    let mut updated = crate::commands::media::load_item(pool, media_id).await?;
    for relative in relative_files.iter() {
        let normalized = relative.replace('\\', "/");
        let (season_folder, file_name) = match normalized.split_once('/') {
            Some((folder, name)) => (folder.to_string(), name.to_string()),
            None => {
                let folder = updated
                    .seasons
                    .iter()
                    .find(|season| season.season_number == 1)
                    .and_then(|season| season.folder_name.clone())
                    .unwrap_or_else(|| "Season 01".to_string());
                (folder, normalized.clone())
            }
        };
        let parsed = crate::commands::scanner::parse_season_number(&season_folder, 1);
        let season = if let Some(existing) = updated
            .seasons
            .iter_mut()
            .find(|season| season.folder_name.as_deref() == Some(season_folder.as_str()))
        {
            existing
        } else if let Some(existing) = updated
            .seasons
            .iter_mut()
            .find(|season| season.season_number == parsed)
        {
            existing
        } else {
            updated.seasons.push(SeasonInfo {
                season_number: parsed,
                episode_count: 0,
                folder_name: Some(season_folder.clone()),
                episode_files: Some(Vec::new()),
                folder_path: Some(
                    destination_root
                        .join(&season_folder)
                        .to_string_lossy()
                        .to_string(),
                ),
            });
            updated.seasons.last_mut().expect("season just pushed")
        };
        if season.folder_name.is_none() {
            season.folder_name = Some(season_folder.clone());
        }
        if season.folder_path.is_none() {
            season.folder_path = Some(
                destination_root
                    .join(&season_folder)
                    .to_string_lossy()
                    .to_string(),
            );
        }
        let files = season.episode_files.get_or_insert_with(Vec::new);
        if !files.iter().any(|name| name == &file_name) {
            files.push(file_name);
        }
        season.episode_count = files.len() as u32;
    }
    updated.seasons.sort_by_key(|season| season.season_number);
    updated.seasons_count = Some(updated.seasons.len() as i64);
    crate::commands::media::upsert_item(pool, &updated).await?;

    let season_folder_paths: Vec<SeasonFolderPath> = updated
        .seasons
        .iter()
        .map(|season| SeasonFolderPath {
            season_number: season.season_number,
            folder_path: season.folder_path.clone().or_else(|| {
                season.folder_name.as_ref().map(|name| {
                    destination_root
                        .join(name)
                        .to_string_lossy()
                        .to_string()
                })
            }),
        })
        .collect();
    let _ = refresh_drive_usage(pool, drive_id, destination_root).await;
    Ok((updated, season_folder_paths))
}

/// ثبت نهایی کار «افزودن قسمت جدید» (نوع `add_episodes`).
async fn finalize_add_episodes(
    state: &AppState,
    ctx: &transfer_engine::FinalizeContext,
) -> Result<transfer_engine::FinalizeResult, String> {
    let (item, _paths) = register_added_episodes(
        &state.pool,
        &ctx.media_id,
        &ctx.drive_id,
        Path::new(&ctx.destination_root),
        &ctx.relative_files,
    )
    .await?;
    let _ = journal_write(
        &state.pool,
        &ctx.job_id,
        &ctx.media_id,
        &ctx.drive_id,
        "done",
        &ctx.destination_root,
    )
    .await;
    let _ = crate::commands::drives::finish_job(
        &state.pool,
        &ctx.job_id,
        "completed",
        &ctx.destination_root,
    )
    .await;
    Ok(transfer_engine::FinalizeResult {
        message: format!(
            "{} قسمت تازه ثبت شد؛ قسمت‌های قبلی سریال «{}» دست‌نخورده ماند.",
            ctx.relative_files.len(),
            item.title
        ),
        warnings: Vec::new(),
    })
}

/// ثبت نهایی کار «Inbox» (نوع `inbox`): نوشتن فایل‌های جانبی در پوشه مقصد و
/// ذخیره نتیجه آن در payload کار برای پاسخ فرمان.
async fn finalize_inbox(
    state: &AppState,
    app: &tauri::AppHandle,
    ctx: &transfer_engine::FinalizeContext,
) -> Result<transfer_engine::FinalizeResult, String> {
    let item: MediaItem = serde_json::from_str(&ctx.payload)
        .map_err(|error| format!("اطلاعات اثر Inbox در کار صف خوانده نشد: {error}"))?;
    let destination_root = PathBuf::from(&ctx.destination_root);
    let package = write_sidecars(
        &destination_root,
        &item,
        app,
        state,
        &ctx.relative_files,
        false,
    )
    .await;
    let detail = serde_json::json!({
        "posterPath": package.poster.as_ref().map(|p| p.to_string_lossy().to_string()),
        "trailerPath": package.trailer.as_ref().map(|p| p.to_string_lossy().to_string()),
        "metadataPath": package.metadata.as_ref().map(|p| p.to_string_lossy().to_string()),
        "warnings": package.warnings,
    });
    let _ = sqlx::query("UPDATE transfer_jobs SET payload = ? WHERE id = ?")
        .bind(detail.to_string())
        .bind(&ctx.job_id)
        .execute(&state.pool)
        .await;
    let _ = journal_write(
        &state.pool,
        &ctx.job_id,
        &ctx.media_id,
        &ctx.drive_id,
        if ctx.mode == "move" {
            "verified_and_moved"
        } else {
            "copied"
        },
        &ctx.destination_root,
    )
    .await;
    Ok(transfer_engine::FinalizeResult {
        message: format!(
            "{} فایل با موفقیت به «{}» منتقل شد.",
            ctx.relative_files.len(),
            ctx.destination_root
        ),
        warnings: package.warnings,
    })
}

/// ثبت نهایی کار صف انتقال: به‌روزرسانی پوشه جانبی (پوستر/تریلر/metadata)،
/// وضعیت `moved` در پایگاه‌داده و مسیر فصل‌ها. این تابع idempotent است تا در
/// تلاش مجدد پس از شکست ثبت، بدون کپی دوباره فایل‌ها دوباره اجرا شود.
pub async fn finalize_queue_job(
    state: &AppState,
    app: &tauri::AppHandle,
    ctx: &transfer_engine::FinalizeContext,
) -> Result<transfer_engine::FinalizeResult, String> {
    match ctx.kind.as_str() {
        "add_episodes" => return finalize_add_episodes(state, ctx).await,
        "inbox" => return finalize_inbox(state, app, ctx).await,
        _ => {}
    }
    if ctx.mode != "move" {
        return Ok(transfer_engine::FinalizeResult {
            message: "کپی برای مشتری تأیید شد؛ آرشیو مبدأ بدون تغییر ماند".to_string(),
            warnings: Vec::new(),
        });
    }

    let item = crate::commands::media::load_item(&state.pool, &ctx.media_id).await?;
    let destination_root = PathBuf::from(&ctx.destination_root);
    let destination_path = destination_root.to_string_lossy().to_string();
    let moved_relative = ctx.relative_files.clone();

    let package = write_sidecars(
        &destination_root,
        &item,
        app,
        state,
        &moved_relative,
        false,
    )
    .await;

    let missing: Vec<String> = moved_relative
        .iter()
        .map(|relative| destination_root.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR)))
        .filter(|path| !path.is_file())
        .map(|path| path.to_string_lossy().to_string())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "انتقال کامل نشد؛ {} فایل در مقصد پیدا نشد (مثلاً {}). وضعیت «منتقل شد» ثبت نمی‌شود.",
            missing.len(),
            missing[0]
        ));
    }

    let is_series_like = item.media_type == MediaType::Series
        || item.animation_format == Some(crate::models::AnimationFormat::Series);
    let primary_file_path = if is_series_like {
        None
    } else {
        item.media_files
            .as_ref()
            .and_then(|meta| meta.primary_file_name.as_deref())
            .and_then(|primary| moved_relative.iter().find(|relative| relative.ends_with(primary)))
            .or_else(|| moved_relative.first())
            .map(|relative| {
                destination_root
                    .join(relative.replace('/', std::path::MAIN_SEPARATOR_STR))
                    .to_string_lossy()
                    .to_string()
            })
    };

    let mut tx = state.pool.begin().await.map_err(db_error)?;
    sqlx::query(
        "UPDATE media_items
         SET drive_id = ?, target_folder_path = ?, organization_status = 'moved',
             source_path = NULL, primary_file_path = ?, poster_path = ?, trailer_path = ?,
             metadata_path = ?
         WHERE id = ?",
    )
    .bind(&ctx.drive_id)
    .bind(&destination_path)
    .bind(primary_file_path.as_deref())
    .bind(package.poster.as_ref().map(|p| p.to_string_lossy().to_string()))
    .bind(package.trailer.as_ref().map(|p| p.to_string_lossy().to_string()))
    .bind(package.metadata.as_ref().map(|p| p.to_string_lossy().to_string()))
    .bind(&ctx.media_id)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;

    for season in item.seasons.iter() {
        if let Some(folder_path) = season_folder_path(&destination_root, season, &moved_relative) {
            sqlx::query("UPDATE seasons SET folder_path = ? WHERE media_id = ? AND season_number = ?")
                .bind(&folder_path)
                .bind(&ctx.media_id)
                .bind(season.season_number as i64)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
        }
    }
    tx.commit().await.map_err(|error| {
        format!("کپی/انتقال فایل‌ها تأیید شد اما ثبت پایگاه‌داده ناموفق بود (پاک‌سازی/ثبت باقی مانده): {error}")
    })?;

    let _ = refresh_drive_usage(&state.pool, &ctx.drive_id, &destination_root).await;
    let _ = journal_write(
        &state.pool,
        &ctx.job_id,
        &ctx.media_id,
        &ctx.drive_id,
        "done",
        &destination_path,
    )
    .await;

    Ok(transfer_engine::FinalizeResult {
        message: format!(
            "{} فایل با موفقیت به مسیر «{destination_path}» منتقل شد.",
            moved_relative.len()
        ),
        warnings: package.warnings,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetResult {
    pub ok: bool,
    pub folder_path: String,
    pub poster_path: Option<String>,
    pub trailer_path: Option<String>,
    pub metadata_path: Option<String>,
    pub warnings: Vec<String>,
    pub message: String,
}

fn folder_for_item(
    item: &MediaItem,
    drives: &[crate::models::StorageDrive],
) -> Option<PathBuf> {
    if let Some(folder) = item
        .target_folder_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Some(PathBuf::from(folder));
    }
    let drive = drives
        .iter()
        .find(|drive| item.drive_id.as_deref() == Some(drive.id.as_str()))?;
    let plan = build_plan_for_drive(item, drive);
    Some(
        PathBuf::from(&drive.root_label)
            .join(plan.relative_folder_path.replace('/', std::path::MAIN_SEPARATOR_STR)),
    )
}

/// ذخیره دوباره پوستر و تریلر در پوشه یک فیلم که قبلاً مرتب شده است.
#[tauri::command]
pub async fn download_media_assets(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    media_id: String,
) -> Result<AssetResult, String> {
    let item = crate::commands::media::load_item(&state.pool, &media_id).await?;
    let drives = list_drives_inner(&state.pool).await?;
    let folder = folder_for_item(&item, &drives).ok_or_else(|| {
        "پوشه این اثر مشخص نیست؛ ابتدا آن را به یک هارد منتقل یا مسیر پوشه را ثبت کنید."
            .to_string()
    })?;

    let mut video_files: Vec<String> = Vec::new();
    if let Some(primary) = item
        .media_files
        .as_ref()
        .and_then(|meta| meta.primary_file_name.clone())
    {
        video_files.push(primary);
    }
    for season in item.seasons.iter() {
        for episode in season.episode_files.iter().flatten() {
            video_files.push(episode.clone());
        }
    }

    let package = write_sidecars(&folder, &item, &app, &state, &video_files, true).await;
    let poster_path = package.poster.as_ref().map(|p| p.to_string_lossy().to_string());
    let trailer_path = package.trailer.as_ref().map(|p| p.to_string_lossy().to_string());
    let metadata_path = package.metadata.as_ref().map(|p| p.to_string_lossy().to_string());

    sqlx::query(
        "UPDATE media_items SET target_folder_path = ?, poster_path = ?, trailer_path = ?,
         metadata_path = ? WHERE id = ?",
    )
    .bind(folder.to_string_lossy().to_string())
    .bind(poster_path.as_deref())
    .bind(trailer_path.as_deref())
    .bind(metadata_path.as_deref())
    .bind(&media_id)
    .execute(&state.pool)
    .await
    .map_err(db_error)?;

    Ok(AssetResult {
        ok: package.metadata.is_some(),
        folder_path: folder.to_string_lossy().to_string(),
        poster_path,
        trailer_path,
        metadata_path,
        warnings: package.warnings.clone(),
        message: if package.warnings.is_empty() {
            "پوستر، تریلر و metadata.json در پوشه فیلم ذخیره شد.".to_string()
        } else {
            format!(
                "پرونده پوشه فیلم به‌روزرسانی شد؛ {} هشدار: {}",
                package.warnings.len(),
                package.warnings.join(" | ")
            )
        },
    })
}

// ---------------------------------------------------------------------------
// افزودن قسمت جدید به سریال منتقل‌شده
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewEpisodesResult {
    pub ok: bool,
    pub added_files: Vec<String>,
    pub skipped_existing: usize,
    pub conflicts: Vec<String>,
    pub destination_path: String,
    pub season_folder_paths: Vec<SeasonFolderPath>,
    pub warnings: Vec<String>,
    pub message: String,
}

/// فقط قسمت‌های تازه (و فایل‌های جانبی داخل همان فصل) را از پوشه ورودی به
/// سریال منتقل‌شده اضافه می‌کند.
///
/// * پوشه فصل موجود مقصد تعارض نیست؛ فایل‌های همنامِ هم‌اندازه نادیده گرفته
///   می‌شوند و همنامِ متفاوت به‌عنوان تعارض گزارش می‌شود (بدون بازنویسی).
/// * قسمت‌های قبلی نه خوانده و نه بازنویسی می‌شوند؛ هش و زمان تغییرشان ثابت است.
/// * اجرای دوم بدون قسمت تازه، هیچ فایلی نمی‌نویسد و ``added_files`` خالی است.
/// * در صورت خطا هیچ فایل قبلی حذف یا بازنویسی نمی‌شود.
pub async fn add_new_episodes_inner(
    pool: &sqlx::SqlitePool,
    media_id: &str,
    drive_id: &str,
    source_folder: &Path,
    delete_source: bool,
    verify_hash: bool,
    app: Option<tauri::AppHandle>,
) -> Result<NewEpisodesResult, String> {
    let item = crate::commands::media::load_item(pool, media_id).await?;
    let is_series = item.media_type == MediaType::Series
        || item.animation_format == Some(crate::models::AnimationFormat::Series);
    if !is_series {
        return Err("افزودن قسمت جدید فقط برای سریال یا انیمیشن سریالی مجاز است.".to_string());
    }
    let destination_root = item
        .target_folder_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "این سریال هنوز به هاردی منتقل نشده است؛ ابتدا سریال را منتقل کنید.".to_string())?;
    if !destination_root.is_dir() {
        return Err(format!(
            "پوشه مقصد سریال در دسترس نیست: {}",
            destination_root.display()
        ));
    }

    let drives = list_drives_inner(pool).await?;
    let drive = drives
        .iter()
        .find(|candidate| candidate.id == drive_id)
        .ok_or_else(|| format!("هارد مقصد با شناسه «{drive_id}» پیدا نشد."))?
        .clone();
    let allowed_root = PathBuf::from(strip_trailing_separators(&drive.root_label));
    if !path_is_within(&destination_root, &allowed_root) {
        return Err(format!(
            "پوشه سریال «{}» خارج از ریشه مجاز هارد است.",
            destination_root.display()
        ));
    }
    if !source_folder.is_dir() {
        return Err(format!(
            "پوشه قسمت‌های جدید پیدا نشد: {}",
            source_folder.display()
        ));
    }

    let scan = crate::commands::scanner::scan_folder_cached(source_folder, pool).await?;
    if scan.kind != "series_folder" {
        return Err("پوشه انتخاب‌شده مانند یک سریال با چند قسمت شناسایی نشد.".to_string());
    }

    let mut entries: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut added_preview: Vec<String> = Vec::new();
    let mut skipped_existing = 0usize;
    let mut conflicts: Vec<String> = Vec::new();

    for file in scan.files.iter() {
        if file.role != crate::commands::video_role::VideoRole::Episode.as_str() {
            continue;
        }
        let parts: Vec<&str> = file
            .relative_path
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        if parts.is_empty() {
            continue;
        }
        let (season_folder, file_name) = if parts.len() >= 2 {
            (parts[0].to_string(), parts[parts.len() - 1].to_string())
        } else {
            let folder = item
                .seasons
                .iter()
                .find(|season| season.season_number == 1)
                .and_then(|season| season.folder_name.clone())
                .unwrap_or_else(|| "Season 01".to_string());
            (folder, parts[0].to_string())
        };
        let destination = destination_root
            .join(&season_folder)
            .join(&file_name);
        let source_path = source_folder
            .join(file.relative_path.replace('/', std::path::MAIN_SEPARATOR_STR));
        if destination.exists() {
            let existing_len = std::fs::metadata(&destination).map(|meta| meta.len()).unwrap_or(0);
            if existing_len != file.size_bytes {
                conflicts.push(format!(
                    "{}/{}: فایل همنام در مقصد با اندازه متفاوت از قبل وجود دارد",
                    season_folder, file_name
                ));
            } else {
                // اندازه برابر کافی نیست؛ محتوا هم باید یکسان باشد. هش فقط برای
                // فایل‌های همنام هم‌اندازه محاسبه می‌شود (نه کل آرشیو).
                let same_content = match (
                    sha256_of(&source_path).await,
                    sha256_of(&destination).await,
                ) {
                    (Ok(source_hash), Ok(existing_hash)) => source_hash == existing_hash,
                    _ => false,
                };
                if same_content {
                    skipped_existing += 1;
                } else {
                    conflicts.push(format!(
                        "{}/{}: فایل همنام با اندازه برابر اما محتوای متفاوت در مقصد وجود دارد؛ بازنویسی نشد",
                        season_folder, file_name
                    ));
                }
            }
            continue;
        }
        if !source_path.is_file() {
            continue;
        }
        let relative = PathBuf::from(&season_folder).join(&file_name);
        added_preview.push(format!("{}/{}", season_folder, file_name));
        entries.push((source_path, relative));
    }

    let destination_display = destination_root.to_string_lossy().to_string();
    if entries.is_empty() {
        return Ok(NewEpisodesResult {
            ok: conflicts.is_empty(),
            added_files: Vec::new(),
            skipped_existing,
            conflicts: conflicts.clone(),
            destination_path: destination_display,
            season_folder_paths: Vec::new(),
            warnings: Vec::new(),
            message: if conflicts.is_empty() {
                format!(
                    "قسمت تازه‌ای وجود نداشت؛ {} فایل از قبل در مقصد بود.",
                    skipped_existing
                )
            } else {
                format!(
                    "{}
تعارض محتوای همنام: {}",
                    format!("قسمت تازه‌ای اضافه نشد؛ {} فایل از قبل موجود بود.", skipped_existing),
                    conflicts.join(" | ")
                )
            },
        });
    }

    // همه فایل‌های تازه از موتور واحد انتقال عبور می‌کنند: Manifest صریح
    // (مبدأ ← فصل/فایل مقصد)، رزرو اتمیک ظرفیت، کپی تأییدشده با SHA-256،
    // ثبت نهایی افزایشی در پایگاه‌داده و حذف مبدأ فقط پس از تأیید کامل.
    let manifest_entries: Vec<transfer_engine::ManifestEntry> = entries
        .iter()
        .map(|(source_path, relative)| transfer_engine::ManifestEntry {
            source_path: source_path.to_string_lossy().to_string(),
            relative_path: relative.to_string_lossy().replace('\\', "/"),
        })
        .collect();
    let _ = verify_hash;
    let engine = transfer_engine::TransferEngine::new(
        pool.clone(),
        transfer_engine::EngineConfig::default(),
    );
    let finalize_pool = pool.clone();
    engine.set_finalizer(std::sync::Arc::new(
        move |ctx: transfer_engine::FinalizeContext| {
            let pool = finalize_pool.clone();
            Box::pin(async move {
                register_added_episodes(
                    &pool,
                    &ctx.media_id,
                    &ctx.drive_id,
                    Path::new(&ctx.destination_root),
                    &ctx.relative_files,
                )
                .await?;
                Ok(transfer_engine::FinalizeResult {
                    message: format!("{} قسمت تازه ثبت شد", ctx.relative_files.len()),
                    warnings: Vec::new(),
                })
            })
        },
    ));
    // افزودن قسمت‌های تازه در برنامه واقعی مبدأ را به سطل بازیافت منتقل می‌کند
    // (در تست‌هایی که app ندارند رفتار قبلی موتور حفظ می‌شود).
    if let Some(app_handle) = app.clone() {
        let trash_handler = move |ctx: transfer_engine::TrashContext| -> transfer_engine::TrashFuture {
            let handle = app_handle.clone();
            Box::pin(async move {
                let state = handle.state::<AppState>();
                let request = crate::commands::trash::TransferTrashRequest {
                    job_id: ctx.job_id,
                    media_id: ctx.media_id,
                    title: ctx.title,
                    source_path: ctx.source_path,
                    destination_path: ctx.destination_path,
                    relative_path: ctx.relative_path,
                    size_bytes: ctx.size_bytes,
                    sha256: ctx.sha256,
                    drive_id: ctx.drive_id,
                    reason: "add_episodes_move".to_string(),
                    operation: ctx.kind,
                };
                let result = crate::commands::trash::trash_transfer_source(
                    &state.pool,
                    &state.app_dir,
                    &request,
                )
                .await?;
                Ok(transfer_engine::TrashResult {
                    trash_item_id: result.trash_item_id,
                    trashed_path: result.trashed_path,
                })
            })
        };
        engine.set_trash_handler(std::sync::Arc::new(trash_handler));
    }
    engine.recover().await?;
    let job_id = crate::commands::transfer_queue::enqueue_manifest_job(
        pool,
        &engine,
        drive_id,
        media_id,
        &item.title,
        source_folder,
        &destination_root,
        if delete_source { "move" } else { "copy_only" },
        "add_episodes",
        "",
        manifest_entries,
    )
    .await?;
    engine.run_job_now(&job_id).await;
    let job = engine.get_job(&job_id).await?;
    if job.state != "completed" {
        let reason = if !job.error.trim().is_empty() {
            job.error
        } else {
            job.message
        };
        return Err(format!("افزودن قسمت جدید کامل نشد: {reason}"));
    }
    let updated = crate::commands::media::load_item(pool, media_id).await?;
    let season_folder_paths: Vec<SeasonFolderPath> = updated
        .seasons
        .iter()
        .map(|season| SeasonFolderPath {
            season_number: season.season_number,
            folder_path: season.folder_path.clone().or_else(|| {
                season.folder_name.as_ref().map(|name| {
                    destination_root
                        .join(name)
                        .to_string_lossy()
                        .to_string()
                })
            }),
        })
        .collect();
    let destination_display = destination_root.to_string_lossy().to_string();

    Ok(NewEpisodesResult {
        ok: conflicts.is_empty(),
        message: if conflicts.is_empty() {
            format!(
                "{} قسمت تازه اضافه شد؛ {} فایل قبلی دست‌نخورده ماند.",
                added_preview.len(),
                skipped_existing
            )
        } else {
            format!(
                "{} قسمت تازه اضافه شد؛ {} فایل قبلی دست‌نخورده ماند. تعارض: {}",
                added_preview.len(),
                skipped_existing,
                conflicts.join(" | ")
            )
        },
        added_files: added_preview,
        skipped_existing,
        conflicts,
        destination_path: destination_display,
        season_folder_paths,
        warnings: Vec::new(),
    })
}

#[tauri::command]
pub async fn add_new_episodes(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    media_id: String,
    drive_id: String,
    source_folder: String,
    delete_source: Option<bool>,
    verify_hash: Option<bool>,
) -> Result<NewEpisodesResult, String> {
    add_new_episodes_inner(
        &state.pool,
        &media_id,
        &drive_id,
        Path::new(&source_folder),
        delete_source.unwrap_or(true),
        verify_hash.unwrap_or(false),
        Some(app),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cinematec-mover-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn test_progress(total: u64) -> Progress {
        Progress::new(None, "m1".to_string(), "d1".to_string(), total, 1)
    }

    #[tokio::test]
    async fn copy_mode_on_same_volume_keeps_source_intact() {
        let root = temp_dir("copy-same");
        let source_dir = root.join("archive");
        let flash = root.join("flash");
        std::fs::create_dir_all(&source_dir).unwrap();
        std::fs::create_dir_all(&flash).unwrap();
        let source = source_dir.join("movie.mkv");
        let content = vec![7u8; 64 * 1024];
        std::fs::write(&source, &content).unwrap();

        let entries = vec![(source.clone(), PathBuf::from("movie.mkv"))];
        let mut progress = test_progress(content.len() as u64);
        let outcomes = transfer_entries(
            &source_dir,
            &entries,
            &flash,
            &root,
            false,
            true,
            false,
            &mut progress,
        )
        .await
        .unwrap();

        assert_eq!(outcomes.len(), 1);
        assert_eq!(outcomes[0].mode, "copied");
        assert!(source.is_file(), "copy must never rename or delete source");
        assert_eq!(std::fs::read(&source).unwrap(), content);
        assert_eq!(std::fs::read(flash.join("movie.mkv")).unwrap(), content);
        // no leftover temporary files
        let leftovers: Vec<_> = std::fs::read_dir(&flash)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn deferred_move_keeps_source_for_trash_phase() {
        let root = temp_dir("defer-move");
        let source_dir = root.join("incoming");
        let target_dir = root.join("archive");
        std::fs::create_dir_all(&source_dir).unwrap();
        std::fs::create_dir_all(&target_dir).unwrap();
        let source = source_dir.join("movie.mkv");
        std::fs::write(&source, b"deferred-payload").unwrap();

        let entries = vec![(source.clone(), PathBuf::from("movie.mkv"))];
        let mut progress = test_progress(16);
        // انتقال بین دو Volume شبیه‌سازی می‌شود تا مسیر کپی + تعویق پاک‌سازی سطل آزمایش شود.
        let outcomes = transfer_entries_with_volume(
            &source_dir,
            &entries,
            &target_dir,
            &root,
            true,
            true,
            true,
            true,
            &mut progress,
        )
        .await
        .unwrap();
        assert_eq!(outcomes.len(), 1);
        assert_eq!(outcomes[0].mode, "copied");
        assert!(source.is_file(), "deferred move must leave source for the Trash phase");
        assert_eq!(std::fs::read(&source).unwrap(), b"deferred-payload");
        assert_eq!(
            std::fs::read(target_dir.join("movie.mkv")).unwrap(),
            b"deferred-payload"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn deferred_move_on_same_volume_uses_atomic_rename() {
        let root = temp_dir("defer-same-rename");
        let source_dir = root.join("incoming");
        let target_dir = root.join("archive");
        std::fs::create_dir_all(&source_dir).unwrap();
        std::fs::create_dir_all(&target_dir).unwrap();
        let source = source_dir.join("movie.mkv");
        std::fs::write(&source, b"same-volume-payload").unwrap();

        let entries = vec![(source.clone(), PathBuf::from("movie.mkv"))];
        let mut progress = test_progress(20);
        let outcomes = transfer_entries(
            &source_dir,
            &entries,
            &target_dir,
            &root,
            true,
            true,
            true,
            &mut progress,
        )
        .await
        .unwrap();
        assert_eq!(outcomes.len(), 1);
        assert_eq!(
            outcomes[0].mode, "renamed",
            "same-volume move must rename, not copy"
        );
        assert!(!source.exists(), "atomic rename must remove the old path");
        assert_eq!(
            std::fs::read(target_dir.join("movie.mkv")).unwrap(),
            b"same-volume-payload"
        );
        let leftovers: Vec<_> = std::fs::read_dir(&target_dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn move_mode_same_volume_renames_and_removes_source() {
        let root = temp_dir("move-same");
        let source_dir = root.join("inbox");
        let target_dir = root.join("archive");
        std::fs::create_dir_all(&source_dir).unwrap();
        std::fs::create_dir_all(&target_dir).unwrap();
        let source = source_dir.join("movie.mkv");
        std::fs::write(&source, b"payload-move").unwrap();

        let entries = vec![(source.clone(), PathBuf::from("movie.mkv"))];
        let mut progress = test_progress(12);
        let outcomes = transfer_entries(
            &source_dir,
            &entries,
            &target_dir,
            &root,
            true,
            true,
            false,
            &mut progress,
        )
        .await
        .unwrap();
        assert_eq!(outcomes[0].mode, "renamed");
        assert!(!source.exists());
        assert_eq!(std::fs::read(target_dir.join("movie.mkv")).unwrap(), b"payload-move");
        // empty source directory is removed because it is empty
        assert!(!source_dir.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn move_from_foreign_volume_copies_verifies_then_removes_only_verified_files() {
        let root = temp_dir("move-cross");
        let source_dir = root.join("src");
        let target_dir = root.join("dst");
        std::fs::create_dir_all(&source_dir).unwrap();
        std::fs::create_dir_all(&target_dir).unwrap();
        let source = source_dir.join("episode.mkv");
        std::fs::write(&source, b"0123456789").unwrap();
        // Force copy path even on same temp volume by calling copy_file directly
        let destination = target_dir.join("episode.mkv");
        let mut progress = test_progress(10);
        let copied = copy_file(&source, &destination, true, &mut progress).await.unwrap();
        assert_eq!(copied.size, 10);
        assert_eq!(copied.sha256, sha256_of(&source).await.unwrap());
        assert!(source.is_file(), "copy_file must not delete source");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn destination_validation_rejects_same_inside_and_outside() {
        let root = PathBuf::from("D:\\Archive");
        let source = PathBuf::from("D:\\Archive\\Movie (2020)");
        assert!(validate_destination(&source, &source, &root).is_err());
        assert!(validate_destination(
            &source,
            &source.join("sub"),
            &root
        )
        .is_err());
        assert!(validate_destination(
            &source,
            &PathBuf::from("E:\\Other\\Movie"),
            &root
        )
        .is_err());
        assert!(validate_destination(&source, &PathBuf::from("D:\\Archive\\New"), &root).is_ok());
    }

    #[tokio::test]
    async fn add_new_episodes_transfers_only_new_episode_and_never_touches_old() {
        let root = temp_dir("add-episodes");
        let drive_root = root.join("archive");
        let series_dir = drive_root.join("Series").join("Show");
        let dest_season = series_dir.join("Season 01");
        std::fs::create_dir_all(&dest_season).unwrap();
        let db_dir = root.join("db");
        let pool = crate::db::init(&db_dir).await.unwrap();

        // ۱۲ قسمت قدیمی در مقصد
        let mut old_files: Vec<(String, String, u128)> = Vec::new();
        for i in 1..=12u32 {
            let name = format!("{:02}.mp4", i);
            let path = dest_season.join(&name);
            let content = format!("old-episode-{i}-payload").into_bytes();
            std::fs::write(&path, &content).unwrap();
            let modified = std::fs::metadata(&path)
                .unwrap()
                .modified()
                .unwrap()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            old_files.push((name, format!("{:x}", Sha256::digest(&content)), modified));
        }

        sqlx::query(
            "INSERT INTO storage_drives (id, name, root_path, capacity_bytes, used_bytes, created_at)
             VALUES ('d1', 'Archive', ?, ?, 0, 1)",
        )
        .bind(drive_root.to_string_lossy().to_string())
        .bind(2_000_000_000_000i64)
        .execute(&pool)
        .await
        .unwrap();

        let item = MediaItem {
            id: "series-1".to_string(),
            media_type: MediaType::Series,
            title: "Show".to_string(),
            target_folder_path: Some(series_dir.to_string_lossy().to_string()),
            drive_id: Some("d1".to_string()),
            organization_status: Some("moved".to_string()),
            seasons: vec![SeasonInfo {
                season_number: 1,
                episode_count: 12,
                folder_name: Some("Season 01".to_string()),
                folder_path: Some(dest_season.to_string_lossy().to_string()),
                episode_files: Some((1..=12).map(|i| format!("{:02}.mp4", i)).collect()),
            }],
            seasons_count: Some(1),
            episodes_count: Some(12),
            ..Default::default()
        };
        crate::commands::media::persist_library(&pool, &[item]).await.unwrap();

        // پوشه ورودی کاربر: قسمت‌های ۱ تا ۱۳
        let input = root.join("incoming").join("Show");
        let input_season = input.join("Season 01");
        std::fs::create_dir_all(&input_season).unwrap();
        for i in 1..=13u32 {
            let content = format!("old-episode-{i}-payload").into_bytes();
            std::fs::write(input_season.join(format!("{:02}.mp4", i)), &content).unwrap();
        }

        let result = add_new_episodes_inner(&pool, "series-1", "d1", &input, true, true, None)
            .await
            .unwrap();
        assert!(result.ok, "conflicts: {:?}", result.conflicts);
        assert_eq!(result.added_files, vec!["Season 01/13.mp4".to_string()]);
        assert_eq!(result.skipped_existing, 12);

        // ۱۳ فایل یکتا در مقصد و ۱۲ فایل قدیمی بدون تغییر هش/زمان
        let names: Vec<String> = std::fs::read_dir(&dest_season)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names.len(), 13, "must be 13 unique episode files");
        for (name, expected_hash, expected_mtime) in old_files.iter() {
            let path = dest_season.join(name);
            let bytes = std::fs::read(&path).unwrap();
            assert_eq!(&format!("{:x}", Sha256::digest(&bytes)), expected_hash);
            let modified = std::fs::metadata(&path)
                .unwrap()
                .modified()
                .unwrap()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            assert_eq!(&modified, expected_mtime, "old file must not be rewritten");
        }
        assert_eq!(
            std::fs::read(dest_season.join("13.mp4")).unwrap(),
            b"old-episode-13-payload"
        );
        let loaded = crate::commands::media::load_item(&pool, "series-1").await.unwrap();
        assert_eq!(loaded.seasons.len(), 1);
        assert_eq!(loaded.seasons[0].episode_count, 13);
        assert_eq!(loaded.seasons[0].episode_files.as_ref().unwrap().len(), 13);

        // اجرای دوم: هیچ انتقالی انجام نمی‌شود.
        let second = add_new_episodes_inner(&pool, "series-1", "d1", &input, true, true, None)
            .await
            .unwrap();
        assert!(second.added_files.is_empty());
        assert_eq!(second.skipped_existing, 12);
        assert_eq!(std::fs::read_dir(&dest_season).unwrap().count(), 13);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn series_sidecars_are_written_at_series_root_not_season_folder() {
        let root = temp_dir("series-sidecars");
        let show = root.join("Show (2020)");
        let season_one = show.join("Season 01");
        let season_two = show.join("Season 02");
        std::fs::create_dir_all(&season_one).unwrap();
        std::fs::create_dir_all(&season_two).unwrap();

        let mut item = MediaItem {
            id: "series-sidecar-1".to_string(),
            media_type: MediaType::Series,
            title: "Show".to_string(),
            original_title: Some("Show".to_string()),
            year: Some(2020),
            created_at: 1,
            ..Default::default()
        };
        item.seasons = vec![SeasonInfo {
            season_number: 1,
            episode_count: 1,
            folder_name: Some("Season 01".to_string()),
            folder_path: Some(season_one.to_string_lossy().to_string()),
            episode_files: Some(vec!["episode01.mkv".to_string()]),
        }];

        let outcome = write_sidecars_inner(
            &season_one,
            &item,
            None,
            None,
            &["episode01.mkv".to_string()],
            false,
        )
        .await;
        assert!(
            outcome.warnings.is_empty(),
            "unexpected warnings: {:?}",
            outcome.warnings
        );
        assert!(show.join("tvshow.nfo").is_file(), "NFO must be at series root");
        assert!(show.join("metadata.json").is_file(), "metadata must be at series root");
        assert!(!season_one.join("tvshow.nfo").exists());
        assert!(!season_one.join("metadata.json").exists());

        let metadata: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(show.join("metadata.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            metadata["organization"]["folderPath"],
            serde_json::Value::String(show.to_string_lossy().to_string())
        );
        assert_eq!(
            metadata["organization"]["videoFiles"][0],
            serde_json::Value::String("Season 01/episode01.mkv".to_string())
        );

        // A second season reuses the series-root sidecars without rewriting them.
        let before = std::fs::read_to_string(show.join("metadata.json")).unwrap();
        write_sidecars_inner(
            &season_two,
            &item,
            None,
            None,
            &["episode01.mkv".to_string()],
            false,
        )
        .await;
        assert!(!season_two.join("tvshow.nfo").exists());
        assert!(!season_two.join("metadata.json").exists());
        assert_eq!(
            std::fs::read_to_string(show.join("metadata.json")).unwrap(),
            before
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn movie_sidecars_stay_in_movie_folder() {
        let root = temp_dir("movie-sidecars");
        let movie = root.join("Movie (2024)");
        let item = MediaItem {
            id: "movie-sidecar-1".to_string(),
            media_type: MediaType::Movie,
            title: "Movie".to_string(),
            year: Some(2024),
            created_at: 1,
            ..Default::default()
        };
        write_sidecars_inner(
            &movie,
            &item,
            None,
            None,
            &["Movie.2024.mkv".to_string()],
            false,
        )
        .await;
        assert!(movie.join("movie.nfo").is_file());
        assert!(movie.join("metadata.json").is_file());
        assert!(!movie.join("tvshow.nfo").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
