//! بهینه‌سازی تریلر تازه‌وارد (مرحله ۷ نسخه 1.2.0).
//!
//! * تریلر معتبر کوچک‌تر از ۲۰٬۰۰۰٬۰۰۰ بایت بدون هیچ تغییری حفظ می‌شود (حتی 1080p).
//! * تریلر برابر یا بزرگ‌تر از حد: FFmpeg خروجی MP4 سریع (H.264، yuv420p، AAC،
//!   faststart) با ارتفاع حداکثر ۴۸۰ پیکسل و بدون بزرگ‌نمایی می‌سازد. بودجه کل بیت
//!   از `8 × target / duration` منهای سهم صوت و سربار محاسبه می‌شود.
//! * خروجی در فایل موقت اختصاصی همان پوشه ساخته و با ffprobe (جریان ویدئو، ابعاد،
//!   مدت با اختلاف حداکثر ۱ ثانیه، حجم) اعتبارسنجی می‌شود. در صورت بزرگ‌تر ماندن،
//!   فقط یک تلاش دوباره با بودجه کمتر انجام می‌شود.
//! * خطا یا کمبود فضا فایل اصلی را تغییر نمی‌دهد. این تابع فقط برای تریلرهای
//!   تازه تحت مدیریت برنامه استفاده می‌شود؛ روی آرشیو قدیمی خودکار اجرا نمی‌شود.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::commands::video_role::ProbeSummary;
use crate::fsutil::human_bytes;

/// حد دقیق خروجی تریلر تحت مدیریت برنامه: باید کمتر از این باشد.
pub const TRAILER_OUTPUT_LIMIT_BYTES: u64 = 20_000_000;
/// حجم هدف تلاش اول.
pub const TRAILER_TARGET_BYTES: u64 = 19_000_000;
/// حجم هدف تلاش دوم در صورت رد شدن تلاش اول.
pub const TRAILER_RETRY_TARGET_BYTES: u64 = 18_000_000;
pub const TRAILER_MAX_HEIGHT: u32 = 480;
pub const TRAILER_AUDIO_BITRATE_BPS: u64 = 96_000;

fn tool_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

/// پیدا کردن ffmpeg/ffprobe: متغیر محیطی، پوشه باینری برنامه، PATH و مسیرهای
/// رایج نصب ویندوز. بنابراین نسخه نصب‌شده به PATH توسعه‌دهنده وابسته نیست.
pub fn resolve_tool(base: &str) -> Option<PathBuf> {
    let name = tool_name(base);
    let env_key = format!("{}_PATH", base.to_uppercase());
    if let Ok(raw) = std::env::var(&env_key) {
        let candidate = PathBuf::from(raw.trim());
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Ok(dir) = std::env::var("CINEMATEC_FFMPEG_DIR") {
        let candidate = PathBuf::from(dir.trim()).join(&name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [dir.join(&name), dir.join("ffmpeg").join(&name)] {
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    if let Ok(path) = std::env::var("PATH") {
        for folder in std::env::split_paths(&path) {
            let candidate = folder.join(&name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let common: Vec<PathBuf> = if cfg!(windows) {
        vec![
            PathBuf::from(r"C:\ffmpeg\bin").join(&name),
            PathBuf::from(r"C:\Program Files\ffmpeg\bin").join(&name),
            PathBuf::from(r"C:\ProgramData\chocolatey\bin").join(&name),
        ]
    } else {
        vec![
            PathBuf::from("/usr/bin").join(&name),
            PathBuf::from("/usr/local/bin").join(&name),
        ]
    };
    common.into_iter().find(|candidate| candidate.is_file())
}

fn run_with_timeout(command: &mut Command, timeout: Duration) -> Result<std::process::Output, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("اجرای ابزار رسانه ناموفق بود: {error}"))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                return child
                    .wait_with_output()
                    .map_err(|error| format!("خواندن خروجی ابزار رسانه ناموفق بود: {error}"));
            }
            Ok(None) => {
                if started.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("ابزار رسانه بیش از حد مجاز طول کشید و متوقف شد.".to_string());
                }
                std::thread::sleep(Duration::from_millis(120));
            }
            Err(error) => return Err(format!("انتظار برای ابزار رسانه ناموفق بود: {error}")),
        }
    }
}

/// probe واقعی با ffprobe و خروجی JSON. نبود ffprobe خطای روشن می‌دهد.
pub fn probe_file(path: &Path) -> Result<ProbeSummary, String> {
    let ffprobe = resolve_tool("ffprobe")
        .ok_or_else(|| "ffprobe پیدا نشد؛ برای بررسی مدت و کیفیت ویدئو آن را نصب یا مسیر آن را تنظیم کنید.".to_string())?;
    let mut command = Command::new(ffprobe);
    command
        .arg("-v")
        .arg("error")
        .arg("-print_format")
        .arg("json")
        .arg("-show_format")
        .arg("-show_streams")
        .arg(path);
    let output = run_with_timeout(&mut command, Duration::from_secs(30))?;
    if !output.status.success() {
        return Ok(ProbeSummary {
            failed: true,
            ..Default::default()
        });
    }
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|error| {
        format!("خروجی ffprobe قابل خواندن نبود: {error}")
    })?;
    let streams = value
        .get("streams")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut has_video = false;
    let mut has_audio = false;
    let mut width = None;
    let mut height = None;
    let mut stream_duration: Option<f64> = None;
    let mut audio_languages: Vec<String> = Vec::new();
    let mut subtitle_languages: Vec<String> = Vec::new();
    for stream in streams.iter() {
        let kind = stream.get("codec_type").and_then(|v| v.as_str()).unwrap_or("");
        if kind == "video" {
            // تصویر جلد embedded (attached_pic) ویدئوی واقعی نیست.
            let is_cover = stream
                .get("disposition")
                .and_then(|d| d.get("attached_pic"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                == 1;
            if is_cover {
                continue;
            }
            has_video = true;
            width = stream.get("width").and_then(|v| v.as_u64()).map(|v| v as u32);
            height = stream.get("height").and_then(|v| v.as_u64()).map(|v| v as u32);
        } else if kind == "audio" {
            has_audio = true;
            if let Some(language) = crate::commands::probe_cache::stream_language(stream) {
                if !audio_languages.contains(&language) {
                    audio_languages.push(language);
                }
            }
        } else if kind == "subtitle" {
            if let Some(language) = crate::commands::probe_cache::stream_language(stream) {
                if !subtitle_languages.contains(&language) {
                    subtitle_languages.push(language);
                }
            }
        }
        if stream_duration.is_none() {
            if let Some(raw) = stream.get("duration").and_then(|v| v.as_str()) {
                if let Ok(value) = raw.trim().parse::<f64>() {
                    if value.is_finite() && value > 0.0 {
                        stream_duration = Some(value);
                    }
                }
            }
        }
    }
    let container_duration = value
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(|v| v.as_str())
        .and_then(|raw| raw.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0);
    Ok(ProbeSummary {
        duration_secs: container_duration.or(stream_duration),
        has_video_stream: has_video,
        has_audio_stream: has_audio,
        width,
        height,
        audio_languages,
        subtitle_languages,
        failed: false,
    })
}

/// محاسبه بودجه ویدئو (بیت بر ثانیه) برای رسیدن به حجم هدف بدون بریدن انتهای تریلر.
pub fn compute_video_bitrate(
    duration_secs: f64,
    audio_bps: u64,
    target_bytes: u64,
) -> Result<u64, String> {
    if !duration_secs.is_finite() || duration_secs <= 0.0 {
        return Err("مدت تریلر معتبر نیست؛ تبدیل بهینه ممکن نیست.".to_string());
    }
    let total_bps = (target_bytes as f64 * 8.0) / duration_secs;
    // ۲٪ سربار ظرف/متادیتا
    let usable = total_bps * 0.98;
    let video_bps = usable - (audio_bps as f64);
    if video_bps < 60_000.0 {
        return Err(format!(
            "نرخ بیت لازم برای رسیدن به {} در مدت {:.1} ثانیه غیرممکن است.",
            human_bytes(target_bytes),
            duration_secs
        ));
    }
    Ok(video_bps.round() as u64)
}

/// ارتفاع خروجی: حداکثر ۴۸۰، زوج، بدون بزرگ‌نمایی.
pub fn target_height(source_height: Option<u32>) -> u32 {
    let capped = source_height.unwrap_or(TRAILER_MAX_HEIGHT).min(TRAILER_MAX_HEIGHT);
    let even = (capped / 2) * 2;
    even.max(2)
}

fn run_ffmpeg_pass(
    ffmpeg: &Path,
    input: &Path,
    output: Option<&Path>,
    bitrate: u64,
    height: u32,
    has_audio: bool,
    pass: u8,
    pass_log: &Path,
) -> Result<(), String> {
    let mut command = Command::new(ffmpeg);
    command
        .arg("-y")
        .arg("-v")
        .arg("error")
        .arg("-i")
        .arg(input)
        .arg("-vf")
        .arg(format!(
            "scale=w=-2:h='min({h},ih)',scale=trunc(iw/2)*2:trunc(ih/2)*2",
            h = height
        ))
        .arg("-c:v")
        .arg("libx264")
        .arg("-preset")
        .arg("veryfast")
        .arg("-b:v")
        .arg(bitrate.to_string())
        .arg("-maxrate")
        .arg(bitrate.to_string())
        .arg("-bufsize")
        .arg((bitrate * 2).to_string())
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg("-pass")
        .arg(pass.to_string())
        .arg("-passlogfile")
        .arg(pass_log);
    if pass == 1 {
        command.arg("-an").arg("-f").arg("null");
        command.arg(if cfg!(windows) { "NUL" } else { "/dev/null" });
    } else {
        if has_audio {
            command
                .arg("-c:a")
                .arg("aac")
                .arg("-b:a")
                .arg(TRAILER_AUDIO_BITRATE_BPS.to_string());
        } else {
            command.arg("-an");
        }
        command
            .arg("-movflags")
            .arg("+faststart")
            .arg(output.ok_or_else(|| "مسیر خروجی مشخص نیست.".to_string())?);
    }
    let output = run_with_timeout(&mut command, Duration::from_secs(900))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let short: String = stderr.chars().take(400).collect();
        return Err(format!("FFmpeg ناموفق بود: {}", short.trim()));
    }
    Ok(())
}

fn cleanup_pass_log(pass_log: &Path) {
    for suffix in ["", "-0.log", "-0.log.mbtree"] {
        let mut raw = pass_log.as_os_str().to_os_string();
        raw.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(raw));
    }
}

fn validate_output(
    input_path: &Path,
    input_duration: f64,
    output: &Path,
) -> Result<u64, String> {
    let size = std::fs::metadata(output)
        .map_err(|error| format!("خواندن حجم خروجی ناموفق بود: {error}"))?
        .len();
    if size == 0 || size >= TRAILER_OUTPUT_LIMIT_BYTES {
        return Err(format!(
            "حجم خروجی بهینه‌سازی‌شده {} است و کمتر از {} نشد.",
            human_bytes(size),
            human_bytes(TRAILER_OUTPUT_LIMIT_BYTES)
        ));
    }
    let probe = probe_file(output)?;
    if probe.failed || !probe.has_video_stream {
        return Err("خروجی بهینه‌سازی‌شده جریان ویدئوی معتبر ندارد.".to_string());
    }
    if let Some(height) = probe.height {
        if height > TRAILER_MAX_HEIGHT {
            return Err(format!(
                "ارتفاع خروجی {} از حد {} پیکسل بیشتر است.",
                height, TRAILER_MAX_HEIGHT
            ));
        }
    } else {
        return Err("ارتفاع خروجی قابل تشخیص نبود.".to_string());
    }
    match probe.duration_secs {
        Some(duration) if (duration - input_duration).abs() <= 1.0 => {}
        Some(duration) => {
            return Err(format!(
                "مدت خروجی ({:.1} ثانیه) با ورودی ({:.1} ثانیه) بیش از یک ثانیه اختلاف دارد.",
                duration, input_duration
            ));
        }
        None => return Err("مدت خروجی نامعلوم است.".to_string()),
    }
    let _ = input_path;
    Ok(size)
}

/// بهینه‌سازی تریلر تازه تحت مدیریت برنامه.
///
/// خروجی:
/// * `Ok(None)` → فایل کوچک‌تر از حد بود و بدون تغییر ماند.
/// * `Ok(Some(path))` → فایل بهینه‌شده در مسیر موقت در همان پوشه ساخته شد؛
///   فراخواننده باید آن را جایگزین فایل اصلی کند.
pub fn optimize_new_trailer(input: &Path, work_dir: &Path) -> Result<Option<PathBuf>, String> {
    let size = std::fs::metadata(input)
        .map_err(|error| format!("خواندن اطلاعات تریلر ناموفق بود: {error}"))?
        .len();
    if size < TRAILER_OUTPUT_LIMIT_BYTES {
        // فایل معتبر کوچک‌تر بدون تغییر، حتی با کیفیت 1080p.
        return Ok(None);
    }

    let ffmpeg = resolve_tool("ffmpeg").ok_or_else(|| {
        "FFmpeg پیدا نشد؛ تریلر بزرگ‌تر از حد نیازمند بهینه‌سازی است. FFmpeg را نصب یا مسیر آن را تنظیم کنید."
            .to_string()
    })?;
    let input_probe = probe_file(input)?;
    if input_probe.failed || !input_probe.has_video_stream {
        return Err("فایل تریلر ورودی ویدئوی معتبر ندارد.".to_string());
    }
    let duration = input_probe
        .duration_secs
        .ok_or_else(|| "مدت تریلر ورودی نامعلوم است؛ بهینه‌سازی خودکار انجام نمی‌شود.".to_string())?;
    let height = target_height(input_probe.height);
    let audio_bps = if input_probe.has_audio_stream {
        TRAILER_AUDIO_BITRATE_BPS
    } else {
        0
    };

    let attempts = [
        TRAILER_TARGET_BYTES,
        TRAILER_RETRY_TARGET_BYTES,
    ];
    let mut last_error = String::new();
    for (index, target) in attempts.iter().enumerate() {
        let bitrate = match compute_video_bitrate(duration, audio_bps, *target) {
            Ok(value) => value,
            Err(error) => {
                last_error = error;
                continue;
            }
        };
        let output = work_dir.join(format!(".trailer-opt-{}.mp4", uuid::Uuid::new_v4()));
        let pass_log = work_dir.join(format!(".trailer-pass-{}", uuid::Uuid::new_v4()));
        let result = run_ffmpeg_pass(&ffmpeg, input, None, bitrate, height, input_probe.has_audio_stream, 1, &pass_log)
            .and_then(|_| {
                run_ffmpeg_pass(
                    &ffmpeg,
                    input,
                    Some(&output),
                    bitrate,
                    height,
                    input_probe.has_audio_stream,
                    2,
                    &pass_log,
                )
            })
            .and_then(|_| validate_output(input, duration, &output));
        cleanup_pass_log(&pass_log);
        match result {
            Ok(validated_size) => {
                let _ = validated_size;
                return Ok(Some(output));
            }
            Err(error) => {
                let _ = std::fs::remove_file(&output);
                last_error = format!("تلاش {}: {}", index + 1, error);
                if index == attempts.len() - 1 {
                    break;
                }
            }
        }
    }
    Err(format!(
        "بهینه‌سازی تریلر ناموفق بود؛ فایل اصلی تغییر نکرد. {}",
        last_error
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cinematec-trailer-opt-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn small_trailer_is_kept_unchanged_even_if_not_1080p_check() {
        let dir = temp_dir("small");
        let path = dir.join("trailer.mp4");
        std::fs::write(&path, vec![0u8; 1024]).unwrap();
        let result = optimize_new_trailer(&path, &dir).unwrap();
        assert!(result.is_none(), "small trailer must not be transcoded");
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 1024);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exact_limit_boundary_triggers_optimization() {
        let dir = temp_dir("boundary");
        let path = dir.join("trailer.mp4");
        // فایل نامعتبر دقیقاً در مرز؛ نباید بی‌تغییر رد شود و خطای روشن می‌دهد.
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(TRAILER_OUTPUT_LIMIT_BYTES).unwrap();
        drop(file);
        let result = optimize_new_trailer(&path, &dir);
        assert!(result.is_err(), "exact 20,000,000 bytes must not pass unchanged");
        assert_eq!(
            std::fs::metadata(&path).unwrap().len(),
            TRAILER_OUTPUT_LIMIT_BYTES,
            "original file must stay intact on failure"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn computes_bitrate_from_duration_and_audio() {
        let bps = compute_video_bitrate(60.0, 96_000, 19_000_000).unwrap();
        // 19,000,000*8/60 = 2,533,333 ; *0.98 = 2,482,666 ; - 96,000 = 2,386,666
        assert!(bps > 2_300_000 && bps < 2_500_000, "bps={bps}");
        assert!(compute_video_bitrate(0.0, 0, 19_000_000).is_err());
        assert!(compute_video_bitrate(100_000.0, 96_000, 19_000_000).is_err());
    }

    #[test]
    fn height_is_capped_even_and_never_upscaled() {
        assert_eq!(target_height(Some(1080)), 480);
        assert_eq!(target_height(Some(360)), 360);
        assert_eq!(target_height(Some(481)), 480);
        assert_eq!(target_height(Some(1)), 2);
        assert_eq!(target_height(None), 480);
    }

    #[test]
    fn real_ffmpeg_transcodes_large_trailer_below_limit() {
        // تست یکپارچه واقعی؛ در صورت نبود ffmpeg/ffprobe رد می‌شود (نه شکست).
        let (Some(ffmpeg), Some(_)) = (resolve_tool("ffmpeg"), resolve_tool("ffprobe")) else {
            eprintln!("SKIP: ffmpeg/ffprobe not available");
            return;
        };
        let dir = temp_dir("real");
        let input = dir.join("trailer.mp4");
        let status = Command::new(&ffmpeg)
            .args([
                "-y", "-v", "error",
                "-f", "lavfi", "-i", "testsrc2=size=1920x1080:rate=24",
                "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=44100",
                "-t", "6",
                "-c:v", "libx264", "-preset", "ultrafast", "-b:v", "30M",
                "-pix_fmt", "yuv420p",
                "-c:a", "aac", "-b:a", "128k",
            ])
            .arg(&input)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("ffmpeg spawn");
        assert!(status.success(), "fixture generation failed");
        let original_size = std::fs::metadata(&input).unwrap().len();
        if original_size < TRAILER_OUTPUT_LIMIT_BYTES {
            eprintln!("SKIP: generated fixture only {original_size} bytes");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let optimized = optimize_new_trailer(&input, &dir).expect("optimize should succeed");
        let optimized = optimized.expect("oversized trailer must be transcoded");
        let size = std::fs::metadata(&optimized).unwrap().len();
        assert!(size < TRAILER_OUTPUT_LIMIT_BYTES, "size={size}");
        let probe = probe_file(&optimized).unwrap();
        assert!(probe.has_video_stream);
        assert!(probe.height.unwrap_or(9999) <= TRAILER_MAX_HEIGHT);
        let input_probe = probe_file(&input).unwrap();
        assert!((probe.duration_secs.unwrap() - input_probe.duration_secs.unwrap()).abs() <= 1.0);
        // فایل اصلی هنوز دست‌نخورده است
        assert_eq!(std::fs::metadata(&input).unwrap().len(), original_size);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
