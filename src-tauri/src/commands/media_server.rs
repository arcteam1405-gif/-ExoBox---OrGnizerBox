//! سرو محلی فایل‌های ویدیویی با پشتیبانی کامل از HTTP Range (206).
//!
//! پخش مستقیم از asset protocol برای فایل‌های حجیم گاهی بدون پشتیبانی صحیح Range
//! انجام می‌شود و پرش/شروع پخش کند می‌شود. این سرور کوچک فقط روی 127.0.0.1 گوش
//! می‌دهد، هر مسیر با توکن تصادفی ثبت می‌شود و فقط همان فایل‌های ثبت‌شده را
//! سرو می‌کند؛ هیچ دسترسی دلخواهی به فایل‌سیستم ندارد.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::OnceCell;

static PORT: OnceCell<Option<u16>> = OnceCell::const_new();
static FILES: OnceLock<Mutex<HashMap<String, PathBuf>>> = OnceLock::new();

fn files() -> &'static Mutex<HashMap<String, PathBuf>> {
    FILES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_lowercase())
        .as_deref()
    {
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        Some("mov") => "video/quicktime",
        Some("m4v") => "video/x-m4v",
        _ => "video/mp4",
    }
}

/// ثبت یک فایل برای پخش و برگرداندن آدرس loopback با Range.
pub async fn stream_url_for(path: &Path) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    let cached = PORT
        .get_or_init(|| async {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.ok()?;
            let port = listener.local_addr().ok()?.port();
            tauri::async_runtime::spawn(accept_loop(listener));
            Some(port)
        })
        .await;
    let port = (*cached)?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    files()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(id.clone(), path.to_path_buf());
    Some(format!("http://127.0.0.1:{port}/media/{id}"))
}

async fn accept_loop(listener: TcpListener) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                tauri::async_runtime::spawn(handle_connection(stream));
            }
            Err(_) => break,
        }
    }
}

async fn handle_connection(mut stream: TcpStream) {
    let mut buffer: Vec<u8> = Vec::with_capacity(2048);
    let header_read = tokio::time::timeout(std::time::Duration::from_secs(30), async {
        let mut chunk = [0u8; 1024];
        loop {
            let read = match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(read) => read,
            };
            buffer.extend_from_slice(&chunk[..read]);
            if buffer.windows(4).any(|window| window == b"\r\n\r\n") || buffer.len() > 16_384 {
                break;
            }
        }
    })
    .await;
    if header_read.is_err() {
        return;
    }
    {
        let text = String::from_utf8_lossy(&buffer).to_string();
        let mut lines = text.split("\r\n");
        let Some(request_line) = lines.next() else {
            return;
        };
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or("");
        let target = parts.next().unwrap_or("");
        let mut range_header: Option<String> = None;
        for line in lines {
            if let Some((name, value)) = line.split_once(':') {
                if name.trim().eq_ignore_ascii_case("range") {
                    range_header = Some(value.trim().to_string());
                }
            }
        }

        let id = target
            .trim_start_matches('/')
            .strip_prefix("media/")
            .map(|rest| rest.split(['?', '#']).next().unwrap_or(rest))
            .unwrap_or("");
        let path = files()
            .lock()
            .ok()
            .and_then(|entries| entries.get(id).cloned());
        let Some(path) = path else {
            write_simple(&mut stream, "404 Not Found", "text/plain", b"not found").await;
            return;
        };
        let Ok(meta) = tokio::fs::metadata(&path).await else {
            write_simple(&mut stream, "404 Not Found", "text/plain", b"not found").await;
            return;
        };
        let total = meta.len();
        if method != "GET" && method != "HEAD" {
            write_simple(&mut stream, "405 Method Not Allowed", "text/plain", b"method not allowed").await;
            return;
        }

        let (start, end) = match range_header.as_deref().and_then(parse_range) {
            Some(RangeSpec::Suffix(length)) if total > 0 => {
                let length = length.min(total);
                (total - length, total - 1)
            }
            Some(RangeSpec::Suffix(_)) => (0, 0),
            Some(RangeSpec::FromTo(from, to)) if total > 0 => {
                let from = from.min(total - 1);
                let to = to.map(|value| value.min(total - 1)).unwrap_or(total - 1);
                if to < from {
                    write_simple(&mut stream, "416 Range Not Satisfiable", "text/plain", b"range").await;
                    return;
                }
                (from, to)
            }
            Some(_) => (0, 0),
            None => (0, total.saturating_sub(1)),
        };
        let length = if total == 0 { 0 } else { end - start + 1 };
        let partial = range_header.is_some();
        let status = if partial { "206 Partial Content" } else { "200 OK" };
        let mut headers = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nContent-Length: {length}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n",
            content_type(&path)
        );
        if partial {
            headers.push_str(&format!("Content-Range: bytes {start}-{end}/{total}\r\n"));
        }
        headers.push_str("\r\n");
        if stream.write_all(headers.as_bytes()).await.is_err() {
            return;
        }
        if method == "HEAD" || length == 0 {
            return;
        }
        let Ok(mut file) = tokio::fs::File::open(&path).await else {
            return;
        };
        if file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
            return;
        }
        let mut remaining = length;
        let mut buffer = vec![0u8; 64 * 1024];
        while remaining > 0 {
            let want = remaining.min(buffer.len() as u64) as usize;
            match file.read(&mut buffer[..want]).await {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    if stream.write_all(&buffer[..read]).await.is_err() {
                        break;
                    }
                    remaining -= read as u64;
                }
            }
        }
    }
}

async fn write_simple(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let headers = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(headers.as_bytes()).await;
    let _ = stream.write_all(body).await;
}

#[derive(Debug, PartialEq)]
enum RangeSpec {
    FromTo(u64, Option<u64>),
    Suffix(u64),
}

fn parse_range(value: &str) -> Option<RangeSpec> {
    let spec = value.trim().strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (start, end) = first.split_once('-')?;
    let start = start.trim();
    let end = end.trim();
    if start.is_empty() {
        // bytes=-N : N بایت آخر
        let suffix: u64 = end.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        return Some(RangeSpec::Suffix(suffix));
    }
    let from: u64 = start.parse().ok()?;
    let to = if end.is_empty() {
        None
    } else {
        Some(end.parse().ok()?)
    };
    Some(RangeSpec::FromTo(from, to))
}

#[cfg(test)]
mod tests {
    use super::{parse_range, RangeSpec};

    #[test]
    fn parses_byte_ranges() {
        assert_eq!(parse_range("bytes=0-99"), Some(RangeSpec::FromTo(0, Some(99))));
        assert_eq!(parse_range("bytes=100-"), Some(RangeSpec::FromTo(100, None)));
        assert_eq!(parse_range("bytes=-100"), Some(RangeSpec::Suffix(100)));
        assert_eq!(parse_range("items=0-1"), None);
        assert_eq!(parse_range("bytes=abc-"), None);
    }
}
