//! ابزارهای مشترک فایل‌سیستم: پاک‌سازی نام مسیر، مرتب‌سازی طبیعی و تشخیص همان درایو.

use std::cmp::Ordering;
use std::path::Path;

pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "webm", "m4v", "ts", "wmv", "flv", "mpg", "mpeg", "m2ts",
    "mts", "3gp", "ogv", "rmvb", "divx", "vob", "m2v", "asf",
];

const INVALID_PATH_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// نام پوشه/فایل را برای ویندوز امن می‌کند (کاراکترهای ممنوع، فاصله‌های تکراری و نقطه پایانی).
pub fn sanitize_path_part(raw: &str) -> String {
    // جداکننده‌ها به فاصله تبدیل می‌شوند تا «Part/Two» به «PartTwo» نچسبد.
    let replaced: String = raw
        .chars()
        .map(|c| {
            if INVALID_PATH_CHARS.contains(&c) || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let collapsed = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim().trim_end_matches('.').trim();
    // ویندوز نام‌های بلندتر از ۲۵۵ کاراکتر را رد می‌کند؛ با حاشیه امن کوتاه می‌کنیم.
    let limited: String = trimmed.chars().take(100).collect();
    limited.trim().trim_end_matches('.').trim().to_string()
}

pub fn to_latin_digits(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '\u{06F0}'..='\u{06F9}' => char::from_u32(c as u32 - 0x06F0 + 0x30).unwrap_or(c),
            '\u{0660}'..='\u{0669}' => char::from_u32(c as u32 - 0x0660 + 0x30).unwrap_or(c),
            other => other,
        })
        .collect()
}

pub fn is_video_file(name: &str) -> bool {
    match name.rsplit_once('.') {
        Some((_, ext)) => VIDEO_EXTENSIONS
            .iter()
            .any(|v| v.eq_ignore_ascii_case(ext)),
        None => false,
    }
}

pub fn guessed_format(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_uppercase())
        .unwrap_or_else(|| "VIDEO".to_string())
}

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Number(u128),
    Text(String),
}

fn tokenize(input: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut buffer = String::new();
    let mut buffer_is_digit: Option<bool> = None;

    for ch in input.chars() {
        let is_digit = ch.is_ascii_digit();
        match buffer_is_digit {
            Some(current) if current == is_digit => buffer.push(ch),
            Some(_) => {
                tokens.push(if buffer_is_digit == Some(true) {
                    Token::Number(buffer.parse::<u128>().unwrap_or(0))
                } else {
                    Token::Text(buffer.to_lowercase())
                });
                buffer = String::from(ch);
                buffer_is_digit = Some(is_digit);
            }
            None => {
                buffer.push(ch);
                buffer_is_digit = Some(is_digit);
            }
        }
    }

    if let Some(is_digit) = buffer_is_digit {
        tokens.push(if is_digit {
            Token::Number(buffer.parse::<u128>().unwrap_or(0))
        } else {
            Token::Text(buffer.to_lowercase())
        });
    }

    tokens
}

/// مرتب‌سازی طبیعی: `Episode 2` پیش از `Episode 10` می‌آید.
/// ارقام فارسی/عربی فقط برای مقایسه به ارقام لاتین تبدیل می‌شوند؛ نام اصلی تغییر نمی‌کند.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let left = tokenize(&to_latin_digits(a));
    let right = tokenize(&to_latin_digits(b));

    for (l, r) in left.iter().zip(right.iter()) {
        let ord = match (l, r) {
            (Token::Number(x), Token::Number(y)) => x.cmp(y),
            (Token::Text(x), Token::Text(y)) => x.cmp(y),
            (Token::Number(_), Token::Text(_)) => Ordering::Less,
            (Token::Text(_), Token::Number(_)) => Ordering::Greater,
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }

    left.len().cmp(&right.len())
}

/// آیا دو مسیر روی یک پارتیشن/هارد قرار دارند؟ تعیین‌کننده‌ی انتخاب بین `rename` و کپی اتمیک.
///
/// روی ویندوز فقط به حرف درایو تکیه نمی‌شود: هویت واقعی Volume (Volume GUID یا
/// Serial) از `disk_identity::probe_root` مقایسه می‌شود. اگر هویت هر دو مسیر قابل
/// تأیید نباشد، نتیجه `false` است تا مسیر امن کپی + تأیید + سطل بازیافت اجرا شود.
#[cfg(windows)]
pub fn same_volume(a: &Path, b: &Path) -> bool {
    fn existing_ancestor(path: &Path) -> Option<std::path::PathBuf> {
        let mut current = path.to_path_buf();
        if current.is_file() {
            current.pop();
        }
        while !current.exists() {
            if !current.pop() {
                return None;
            }
        }
        Some(current)
    }
    let (Some(left), Some(right)) = (existing_ancestor(a), existing_ancestor(b)) else {
        return false;
    };
    let left_root = crate::commands::data_manager::volume_root_of(&left);
    let right_root = crate::commands::data_manager::volume_root_of(&right);
    let left_probe = crate::commands::disk_identity::probe_root(&left_root);
    let right_probe = crate::commands::disk_identity::probe_root(&right_root);
    if left_probe.identity_confirmed && right_probe.identity_confirmed {
        return left_probe
            .stable_id
            .eq_ignore_ascii_case(&right_probe.stable_id);
    }
    // هویت تأییدنشده هرگز «یک Volume» فرض نمی‌شود؛ حرف درایو به‌تنهایی کافی نیست.
    false
}

#[cfg(not(windows))]
pub fn same_volume(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let target = if b.exists() {
        b.to_path_buf()
    } else {
        b.parent().map(Path::to_path_buf).unwrap_or_else(|| b.to_path_buf())
    };
    match (std::fs::metadata(a), std::fs::metadata(target)) {
        (Ok(m1), Ok(m2)) => m1.dev() == m2.dev(),
        _ => false,
    }
}

/// نمایش خوانا از حجم فایل برای پیام‌های خطا و گزارش پیشرفت.
pub fn human_bytes(bytes: u64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    if gb >= 1.0 {
        return format!("{gb:.2} GB");
    }
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1.0 {
        return format!("{mb:.0} MB");
    }
    format!("{} KB", bytes / 1024)
}

/// ریشه مسیر را بدون اسلش پایانی برمی‌گرداند.
pub fn strip_trailing_separators(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = trimmed.trim_end_matches(['\\', '/']);
    if stripped.is_empty() {
        return trimmed.to_string();
    }
    // A bare drive root such as `J:` must keep a separator so Path::join stays
    // absolute instead of producing a drive-relative `J:folder` path.
    let bytes = stripped.as_bytes();
    if bytes.len() == 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return format!("{}\\", stripped);
    }
    stripped.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_sort_orders_numbers_numerically() {
        assert_eq!(natural_cmp("Episode 2", "Episode 10"), Ordering::Less);
        assert_eq!(natural_cmp("S01", "s2"), Ordering::Less);
    }

    #[test]
    fn sanitizes_windows_reserved_characters() {
        assert_eq!(sanitize_path_part("Dune: Part/Two?"), "Dune Part Two");
        assert_eq!(sanitize_path_part("  نام   فیلم  "), "نام فیلم");
    }

    #[test]
    fn converts_persian_digits() {
        assert_eq!(to_latin_digits("فصل ۳"), "فصل 3");
    }

    #[test]
    fn natural_sort_orders_persian_and_arabic_digits_when_comparing() {
        assert_eq!(natural_cmp("قسمت ۲", "قسمت ۱۰"), Ordering::Less);
        assert_eq!(natural_cmp("فایل ۱۰", "فایل ۲"), Ordering::Greater);
        assert_eq!(natural_cmp("قسمت ١٠", "قسمت ٢"), Ordering::Greater);
        assert_eq!(natural_cmp("Episode 2", "Episode 10"), Ordering::Less);
        let mut names = ["10.mkv", "2.mkv", "1.mkv", "11.mkv", "3.mkv"];
        names.sort_by(|left, right| natural_cmp(left, right));
        assert_eq!(names, ["1.mkv", "2.mkv", "3.mkv", "10.mkv", "11.mkv"]);
        // Comparison must not change the original names.
        let persian = ["قسمت ۱۰.mkv", "قسمت ۲.mkv", "قسمت ١.mkv"];
        let original: Vec<&str> = persian.to_vec();
        let mut sorted: Vec<&str> = persian.to_vec();
        sorted.sort_by(|left, right| natural_cmp(left, right));
        assert_eq!(sorted, ["قسمت ١.mkv", "قسمت ۲.mkv", "قسمت ۱۰.mkv"]);
        assert_eq!(original, ["قسمت ۱۰.mkv", "قسمت ۲.mkv", "قسمت ١.mkv"]);
    }

    #[test]
    fn legacy_series_formats_are_recognized_as_video_files() {
        for name in ["1.mkv", "2.mp4", "4.avi", "5.m2ts", "6.rmvb", "7.vob", "8.3gp"] {
            assert!(is_video_file(name), "{name}");
        }
    }
}
