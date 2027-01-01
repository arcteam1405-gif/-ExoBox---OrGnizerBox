//! شناسایی هاردهای متصل (sysinfo) و مسیریابی چند-هارده با امتیازدهی دسته/کشور/فضا.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteRow;
use sqlx::Row;

use crate::fsutil::{sanitize_path_part, strip_trailing_separators};
use crate::models::*;
use crate::state::{db_error, AppState};

pub const BYTES_PER_GB: f64 = 1_073_741_824.0;
const DEFAULT_TEMPLATE: &str = "{type}/{subtype}/{country}/{title}";
/// شمارش هاردها در ویندوز اگر درایو شبکه‌ای قطع باشد می‌تواند کند باشد؛
/// نتایج را کوتاه‌مدت کش می‌کنیم تا باز کردن صفحه هاردها بلافاصله انجام شود.
const DRIVE_CACHE_TTL: Duration = Duration::from_secs(5);
/// حداقل حاشیه امن نوشتن: ۵ GiB یا ۱۰٪ حجم کار (هر کدام بزرگ‌تر).
pub const SAFETY_MIN_BYTES: u64 = 5 * 1_073_741_824;
/// تلورانس مقایسه درصد پُری (یک واحد درصد).
pub const FILL_TIE_TOLERANCE_PERCENT: f64 = 1.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemDrive {
    pub name: String,
    pub mount_point: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub is_removable: bool,
    pub file_system: String,
    pub kind: String,
}

fn row_to_drive(row: &SqliteRow) -> StorageDrive {
    let categories_raw: Vec<String> = row
        .try_get::<Option<String>, _>("allowed_categories_json")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    let countries: Vec<String> = row
        .try_get::<Option<String>, _>("preferred_countries_json")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    let template = row
        .try_get::<String, _>("path_template")
        .unwrap_or_else(|_| DEFAULT_TEMPLATE.to_string());

    StorageDrive {
        id: row.try_get::<String, _>("id").unwrap_or_default(),
        name: row.try_get::<String, _>("name").unwrap_or_default(),
        root_label: row.try_get::<String, _>("root_path").unwrap_or_default(),
        capacity_gb: row.try_get::<i64, _>("capacity_bytes").unwrap_or(0) as f64 / BYTES_PER_GB,
        used_gb: row.try_get::<i64, _>("used_bytes").unwrap_or(0) as f64 / BYTES_PER_GB,
        allowed_categories: categories_raw
            .iter()
            .filter_map(|raw| DriveCategoryKey::from_db(raw))
            .collect(),
        preferred_countries: countries,
        path_template: if template.trim().is_empty() {
            DEFAULT_TEMPLATE.to_string()
        } else {
            template
        },
        is_default: Some(row.try_get::<i64, _>("is_default").unwrap_or(0) != 0),
        created_at: row.try_get::<i64, _>("created_at").unwrap_or(0),
    }
}

pub async fn list_drives_inner(pool: &sqlx::SqlitePool) -> Result<Vec<StorageDrive>, String> {
    let rows = sqlx::query("SELECT * FROM storage_drives ORDER BY is_default DESC, created_at ASC")
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    Ok(rows.iter().map(row_to_drive).collect())
}

pub fn category_key_for(item: &MediaItem) -> DriveCategoryKey {
    match item.media_type {
        MediaType::Animation => {
            if item.animation_format == Some(AnimationFormat::Series) {
                DriveCategoryKey::AnimationSeries
            } else {
                DriveCategoryKey::AnimationMovie
            }
        }
        MediaType::Series => DriveCategoryKey::Series,
        MediaType::Movie => DriveCategoryKey::Movie,
    }
}

pub fn category_label_fa(key: DriveCategoryKey) -> &'static str {
    match key {
        DriveCategoryKey::Movie => "فیلم سینمایی",
        DriveCategoryKey::Series => "سریال",
        DriveCategoryKey::AnimationMovie => "انیمیشن سینمایی",
        DriveCategoryKey::AnimationSeries => "انیمیشن سریالی",
    }
}

type DiskSnapshot = Vec<(String, u64)>;

fn disk_cache() -> &'static Mutex<(Instant, DiskSnapshot)> {
    static CACHE: OnceLock<Mutex<(Instant, DiskSnapshot)>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new((Instant::now() - DRIVE_CACHE_TTL, Vec::new())))
}

/// یک فهرست از (mount point، فضای آزاد) با کش کوتاه‌مدت.
/// تمام محاسبه‌های مسیریابی از همین فهرست استفاده می‌کنند تا برای هر فیلم
/// چندبار `sysinfo` اجرا نشود (عامل کندی صفحه هاردها).
pub fn disk_snapshot() -> DiskSnapshot {
    let cache = disk_cache();
    if let Ok(guard) = cache.lock() {
        if guard.0.elapsed() < DRIVE_CACHE_TTL && !guard.1.is_empty() {
            return guard.1.clone();
        }
    }

    let disks = sysinfo::Disks::new_with_refreshed_list();
    let snapshot: DiskSnapshot = disks
        .list()
        .iter()
        .map(|disk| {
            (
                disk.mount_point().to_string_lossy().to_string(),
                disk.available_space(),
            )
        })
        .collect();

    if let Ok(mut guard) = cache.lock() {
        *guard = (Instant::now(), snapshot.clone());
    }
    snapshot
}

/// فضای آزاد هاردی که مسیر ریشه روی آن قرار دارد (بدون فراخوانی تازه sysinfo).
pub fn free_bytes_for(root: &Path, snapshot: &[(String, u64)]) -> Option<u64> {
    let root_str = root.to_string_lossy().to_lowercase();
    let mut best: Option<(usize, u64)> = None;

    for (mount_raw, free) in snapshot.iter() {
        let mount = mount_raw.to_lowercase();
        if mount.is_empty() {
            continue;
        }
        let matches = if cfg!(windows) {
            root_str.starts_with(&mount)
        } else {
            root_str == mount || root_str.starts_with(&format!("{}/", mount.trim_end_matches('/')))
        };
        if matches {
            let mount_len = mount.len();
            match best {
                Some((len, _)) if len >= mount_len => {}
                _ => best = Some((mount_len, *free)),
            }
        }
    }

    best.map(|(_, free)| free)
}

/// شناسایی فضای آزاد واقعی هاردی که مسیر ریشه روی آن قرار دارد.
#[allow(dead_code)]
pub fn real_free_bytes(root: &Path) -> Option<u64> {
    free_bytes_for(root, &disk_snapshot())
}

/// هارد اختصاصی کودکان از نام یا مسیر ریشه‌اش تشخیص داده می‌شود.
pub fn drive_is_kids(drive: &StorageDrive) -> bool {
    let markers = ["kid", "child", "کودک", "بچه", "خردسال"];
    let name = drive.name.to_lowercase();
    let root = drive.root_label.to_lowercase();
    markers
        .iter()
        .any(|marker| name.contains(marker) || root.contains(marker))
}

fn item_is_children(item: &MediaItem) -> bool {
    super::local_assets::resolve_kids(item.age_rating.as_deref(), item.is_kids)
}

fn country_matches(drive: &StorageDrive, item: &MediaItem) -> bool {
    drive.preferred_countries.iter().any(|preferred| {
        item.countries
            .iter()
            .any(|country| country.trim().eq_ignore_ascii_case(preferred.trim()))
    })
}

pub fn build_relative_path(item: &MediaItem, template: &str) -> String {
    let type_folder = match item.media_type {
        MediaType::Animation => "انیمیشن",
        MediaType::Series => "سریال",
        MediaType::Movie => "فیلم سینمایی",
    };

    // محتوای کودکان در پوشه جدا می‌شود تا با آثار بزرگسال قاطی نشود.
    let type_folder = if item_is_children(item) {
        format!("کودکان/{type_folder}")
    } else {
        type_folder.to_string()
    };

    let subtype_folder = match (item.media_type, item.animation_format) {
        (MediaType::Animation, Some(AnimationFormat::Series)) => "انیمیشن سریالی",
        (MediaType::Animation, _) => "انیمیشن سینمایی",
        _ => "",
    };

    let primary_country = item
        .countries
        .first()
        .map(|country| sanitize_path_part(country))
        .filter(|country| !country.is_empty())
        .unwrap_or_else(|| "سایر کشورها".to_string());

    let base_title = sanitize_path_part(
        item.original_title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or(&item.title),
    );
    let base_title = if base_title.is_empty() {
        "Untitled".to_string()
    } else {
        base_title
    };

    let title_folder = match item.year {
        Some(year) if year > 0 => format!("{base_title} ({year})"),
        _ => base_title,
    };

    let series_like = matches!(item.media_type, MediaType::Series)
        || matches!((item.media_type, item.animation_format), (MediaType::Animation, Some(AnimationFormat::Series)));
    let season_folder = if series_like {
        // Season 00 holds specials and must keep its folder. Negative and
        // out-of-range seasons stay unplaced instead of inventing a folder.
        item.season_number
            .filter(|value| (0..=99).contains(value))
            .map(|value| format!("Season {value:02}"))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let has_season_token = template.contains("{season}");

    let mut segments = template
        .replace("{type}", &type_folder)
        .replace("{subtype}", subtype_folder)
        .replace("{country}", &primary_country)
        .replace("{title}", &title_folder)
        .replace("{season}", &season_folder)
        .split(['/', '\\'])
        .map(sanitize_path_part)
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>();
    // Unknown season must not invent Season 01.
    if !has_season_token && !season_folder.is_empty() {
        segments.push(season_folder);
    }
    segments.join("/")
}

pub fn full_display_path(root_label: &str, relative: &str) -> String {
    let root = strip_trailing_separators(root_label);
    let separator = if root.contains('\\') { '\\' } else { '/' };
    let tail = relative
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>()
        .join(&separator.to_string());
    if tail.is_empty() {
        root
    } else {
        format!("{}{separator}{tail}", root.trim_end_matches(['\\', '/']))
    }
}

/// فضای واقعی (کل، آزاد) Volume میزبان یک مسیر با sysinfo تازه.
pub fn real_volume_space(root: &Path) -> Option<(u64, u64)> {
    let root_str = root.to_string_lossy().to_lowercase();
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut best: Option<(usize, u64, u64)> = None;
    for disk in disks.list() {
        let mount = disk.mount_point().to_string_lossy().to_lowercase();
        if mount.is_empty() {
            continue;
        }
        let matches = if cfg!(windows) {
            root_str.starts_with(&mount)
        } else {
            root_str == mount
                || root_str.starts_with(&format!("{}/", mount.trim_end_matches('/')))
        };
        if matches {
            let mount_len = mount.len();
            match best {
                Some((len, _, _)) if len >= mount_len => {}
                _ => best = Some((mount_len, disk.total_space(), disk.available_space())),
            }
        }
    }
    best.map(|(_, total, free)| (total, free))
}

/// کلید Volume برای جمع‌زدن یک‌باره رزرو و ظرفیت (دو ریشه روی یک Volume یک کلید
/// دارند). روی ویندوز حرف درایو/مسیر mount؛ برای شناسه پایدارتر، GUID در صورت
/// وجود می‌تواند جایگزین شود.
/// کلید Volume برای رزرو/ظرفیت: اگر هویت پایدار (Volume GUID/Serial) خوانده شود
/// همان کلید است؛ وگرنه حرف درایو/مسیر.
pub fn volume_key_for(root: &Path) -> String {
    crate::commands::disk_identity::stable_volume_id(root)
}

/// کلید قدیمی بر اساس حرف درایو/مسیر (پایه fallback).
pub fn legacy_volume_key_for(root: &Path) -> String {
    let raw = strip_trailing_separators(&root.to_string_lossy()).replace('/', "\\");
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        return raw[..2].to_lowercase();
    }
    let canonical = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let text = canonical.to_string_lossy().to_string();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    if text.len() >= 2 && text.as_bytes()[1] == b':' {
        return text[..2].to_lowercase();
    }
    text.to_lowercase()
}

/// حاشیه امن H = بزرگ‌ترِ ۵ GiB و ۱۰٪ از B با گرد کردن رو به بالا.
pub fn safety_margin_bytes(required_bytes: u64) -> u64 {
    let ten_percent = required_bytes / 10 + if required_bytes % 10 == 0 { 0 } else { 1 };
    SAFETY_MIN_BYTES.max(ten_percent)
}

/// درصد پُری پس از کار: 100 × (C - F + R + B) / C
pub fn predicted_fill_percent(
    capacity_bytes: u64,
    free_bytes: u64,
    reserved_bytes: u64,
    required_bytes: u64,
) -> f64 {
    if capacity_bytes == 0 {
        return 0.0;
    }
    let used = capacity_bytes.saturating_sub(free_bytes) as f64;
    let numerator = used + reserved_bytes as f64 + required_bytes as f64;
    100.0 * numerator / capacity_bytes as f64
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DestinationEvaluation {
    pub drive_id: String,
    pub name: String,
    pub root_label: String,
    pub volume_key: String,
    pub online: bool,
    pub eligible: bool,
    pub reason: String,
    pub capacity_bytes: u64,
    pub free_bytes: u64,
    pub available_bytes: u64,
    pub reserved_bytes: u64,
    pub required_bytes: u64,
    pub safety_margin_bytes: u64,
    pub allocatable_bytes: u64,
    pub fill_percent_before: f64,
    pub fill_percent_after: f64,
    pub country_preferred: bool,
    pub is_default: bool,
    pub selected: bool,
}

/// اعتبارسنجی مشترک همه مسیرهای انتخاب مقصد (خودکار، دستی، گروهی، صف، اسکریپت).
/// مقدار `reserved_by_volume` مجموع رزروهای فعال هر Volume است.
pub fn evaluate_destinations(
    item: &MediaItem,
    drives: &[StorageDrive],
    reserved_by_volume: &HashMap<String, u64>,
    manual_drive_id: Option<&str>,
    required_override: Option<u64>,
) -> Vec<DestinationEvaluation> {
    let category = category_key_for(item);
    let required = required_override.unwrap_or_else(|| item.total_size_bytes());
    let safety = safety_margin_bytes(required);
    let children = item_is_children(item);
    let has_kids_drive = drives.iter().any(drive_is_kids);
    let mut evaluations: Vec<DestinationEvaluation> = Vec::new();

    for drive in drives {
        let root = Path::new(&drive.root_label);
        let online = root.exists();
        // هویت واقعی Volume: هارد ناشناخته/SSD سیستم/فلش مشتری خودکار وارد آرشیو نمی‌شود.
        let identity = if online {
            crate::commands::disk_identity::probe_root(root)
        } else {
            crate::commands::disk_identity::VolumeSnapshot::default()
        };
        let (capacity, free) = match real_volume_space(root) {
            Some((total, free)) => (total, free),
            None => (
                (drive.capacity_gb.max(0.0) * BYTES_PER_GB).round() as u64,
                ((drive.capacity_gb - drive.used_gb).max(0.0) * BYTES_PER_GB) as u64,
            ),
        };
        let volume_key = volume_key_for(root);
        let reserved = *reserved_by_volume.get(&volume_key).unwrap_or(&0);
        let allocatable = free.saturating_sub(reserved);
        let category_allowed = drive.allowed_categories.is_empty()
            || drive.allowed_categories.contains(&category);
        let kids_drive = drive_is_kids(drive);
        let kids_allowed = if children {
            !has_kids_drive || kids_drive
        } else {
            !kids_drive
        };
        let country_preferred = country_matches(drive, item);
        let is_default = drive.is_default.unwrap_or(false);

        let mut reasons: Vec<String> = Vec::new();
        let mut eligible = true;
        if manual_drive_id.is_some() && manual_drive_id != Some(drive.id.as_str()) {
            eligible = false;
            reasons.push("انتخاب دستی هارد دیگر".to_string());
        }
        if !online {
            eligible = false;
            reasons.push("هارد آفلاین یا مسیر ریشه در دسترس نیست".to_string());
        }
        // این محدودیت‌ها فقط انتخاب خودکار را محدود می‌کند؛ انتخاب دستی صریح کاربر
        // فقط باید هویت تأییدشده داشته باشد (تعویض هارد روی همان حرف در رزرو مسدود می‌شود).
        if online && manual_drive_id.is_none() {
            if let Err(identity_reason) =
                crate::commands::disk_identity::auto_archive_eligibility(&identity)
            {
                eligible = false;
                reasons.push(identity_reason);
            }
        }
        if !category_allowed {
            eligible = false;
            reasons.push(format!(
                "دسته «{}» روی این هارد مجاز نیست",
                category_label_fa(category)
            ));
        }
        if !kids_allowed {
            eligible = false;
            reasons.push("سیاست محتوای کودک با نقش این هارد سازگار نیست".to_string());
        }
        let available = free;
        let accepted_by_space = core_accepts(free, available, reserved, required, safety);
        if eligible && !accepted_by_space {
            eligible = false;
            reasons.push(format!(
                "فضای قابل تخصیص ({}) برای حجم کار ({}) به‌علاوه حاشیه امن ({}) کافی نیست",
                crate::fsutil::human_bytes(allocatable),
                crate::fsutil::human_bytes(required),
                crate::fsutil::human_bytes(safety)
            ));
        }
        let fill_before = predicted_fill_percent(capacity, free, reserved, 0);
        let fill_after = predicted_fill_percent(capacity, free, reserved, required);
        if eligible {
            reasons.push(format!(
                "قابل قبول؛ پُری پیش‌بینی‌شده {:.1}٪ با {} قابل تخصیص",
                fill_after,
                crate::fsutil::human_bytes(allocatable.saturating_sub(required + safety))
            ));
        }

        evaluations.push(DestinationEvaluation {
            drive_id: drive.id.clone(),
            name: drive.name.clone(),
            root_label: drive.root_label.clone(),
            volume_key,
            online,
            eligible,
            reason: reasons.join("؛ "),
            capacity_bytes: capacity,
            free_bytes: free,
            available_bytes: available,
            reserved_bytes: reserved,
            required_bytes: required,
            safety_margin_bytes: safety,
            allocatable_bytes: allocatable,
            fill_percent_before: (fill_before * 10.0).round() / 10.0,
            fill_percent_after: (fill_after * 10.0).round() / 10.0,
            country_preferred,
            is_default,
            selected: false,
        });
    }

    // انتخاب: کمترین درصد پُری پس از کار؛ در فاصله حداکثر یک واحد درصد، ترجیح
    // کشور، هارد پیش‌فرض و شناسه پایدار.
    let eligible_indexes: Vec<usize> = evaluations
        .iter()
        .enumerate()
        .filter(|(_, e)| e.eligible)
        .map(|(i, _)| i)
        .collect();
    let mut best_index: Option<usize> = None;
    for index in eligible_indexes.iter().copied() {
        let Some(best) = best_index else {
            best_index = Some(index);
            continue;
        };
        let a = &evaluations[index];
        let b = &evaluations[best];
        let better = if (a.fill_percent_after - b.fill_percent_after).abs() <= FILL_TIE_TOLERANCE_PERCENT {
            let score = |e: &DestinationEvaluation| {
                (if e.country_preferred { 4 } else { 0 })
                    + (if e.is_default { 2 } else { 0 })
            };
            let sa = score(a);
            let sb = score(b);
            sa > sb || (sa == sb && a.drive_id < b.drive_id)
        } else {
            a.fill_percent_after < b.fill_percent_after
        };
        if better {
            best_index = Some(index);
        }
    }
    if let Some(best) = best_index {
        evaluations[best].selected = true;
    }
    evaluations
}

/// شرط پذیرش: `min(F, A) >= R + B + H` با جمع کنترل‌شده.
pub fn core_accepts(
    free_bytes: u64,
    available_bytes: u64,
    reserved_bytes: u64,
    required_bytes: u64,
    safety_margin: u64,
) -> bool {
    let usable = free_bytes.min(available_bytes) as u128;
    let needed = reserved_bytes as u128 + required_bytes as u128 + safety_margin as u128;
    usable >= needed
}

/// الگوریتم مشترک انتخاب مقصد (پیش‌نمایش/خودکار).
pub fn compute_plan_for(item: &MediaItem, drives: &[StorageDrive]) -> RoutingPlan {
    let category = category_key_for(item);
    let size = item.total_size_bytes();
    if drives.is_empty() {
        return RoutingPlan {
            drive: None,
            category_key: category,
            relative_folder_path: String::new(),
            full_display_path: String::new(),
            reason: "هیچ هاردی تعریف نشده است".to_string(),
        };
    }

    let empty_reserved: HashMap<String, u64> = HashMap::new();
    let evaluations = evaluate_destinations(item, drives, &empty_reserved, None, None);
    let selected = evaluations.iter().find(|e| e.selected);

    if let Some(chosen) = selected {
        let Some(drive) = drives.iter().find(|drive| drive.id == chosen.drive_id) else {
            return RoutingPlan {
                drive: None,
                category_key: category,
                relative_folder_path: String::new(),
                full_display_path: String::new(),
                reason: "هارد مناسبی برای این اثر پیدا نشد.".to_string(),
            };
        };
        let relative = build_relative_path(item, &drive.path_template);
        let reason = if chosen.country_preferred {
            format!(
                "تطابق نوع ({})، ترجیح کشور ({}) و کمترین پُری پیش‌بینی‌شده ({:.1}٪)",
                category_label_fa(category),
                item.countries.first().cloned().unwrap_or_default(),
                chosen.fill_percent_after
            )
        } else {
            format!(
                "تطابق دسته «{}» و کمترین پُری پیش‌بینی‌شده ({:.1}٪)",
                category_label_fa(category),
                chosen.fill_percent_after
            )
        };
        return RoutingPlan {
            drive: Some(drive.clone()),
            category_key: category,
            relative_folder_path: relative.clone(),
            full_display_path: full_display_path(&drive.root_label, &relative),
            reason,
        };
    }

    let wrong_category = evaluations.iter().any(|e| e.reason.contains("دسته"));
    let insufficient_space = evaluations
        .iter()
        .any(|e| e.reason.contains("فضا") || e.reason.contains("فضای"));
    let reason = if insufficient_space {
        format!(
            "فضای آزاد هیچ هاردی برای «{}» ({}) کافی نیست.",
            item.title,
            crate::fsutil::human_bytes(size)
        )
    } else if wrong_category {
        format!(
            "هیچ هاردی دسته «{}» را مجاز نکرده است.",
            category_label_fa(category)
        )
    } else {
        "هارد مناسبی برای این اثر پیدا نشد.".to_string()
    };
    RoutingPlan {
        drive: None,
        category_key: category,
        relative_folder_path: String::new(),
        full_display_path: String::new(),
        reason,
    }
}

/// مسیر مقصد را با هارد مشخص‌شده کاربر می‌سازد (برای انتقال دستی).
pub fn build_plan_for_drive(item: &MediaItem, drive: &StorageDrive) -> RoutingPlan {
    let relative = build_relative_path(item, &drive.path_template);
    RoutingPlan {
        drive: Some(drive.clone()),
        category_key: category_key_for(item),
        full_display_path: full_display_path(&drive.root_label, &relative),
        relative_folder_path: relative,
        reason: "انتخاب دستی هارد".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Tauri Commands
// ---------------------------------------------------------------------------

fn detect_system_drives_blocking() -> Vec<SystemDrive> {
    static CACHE: OnceLock<Mutex<(Instant, Vec<SystemDrive>)>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new((Instant::now() - DRIVE_CACHE_TTL, Vec::new())));
    if let Ok(guard) = cache.lock() {
        if guard.0.elapsed() < DRIVE_CACHE_TTL && !guard.1.is_empty() {
            return guard.1.clone();
        }
    }

    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut result: Vec<SystemDrive> = disks
        .list()
        .iter()
        .map(|disk| SystemDrive {
            name: disk.name().to_string_lossy().to_string(),
            mount_point: disk.mount_point().to_string_lossy().to_string(),
            total_bytes: disk.total_space(),
            free_bytes: disk.available_space(),
            is_removable: disk.is_removable(),
            file_system: disk.file_system().to_string_lossy().to_string(),
            kind: format!("{:?}", disk.kind()),
        })
        .collect();

    result.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));
    if let Ok(mut guard) = cache.lock() {
        *guard = (Instant::now(), result.clone());
    }
    result
}

/// شناسایی هاردها روی یک ترد مسدودکننده انجام می‌شود تا رابط کاربری یا
/// زمان‌بند async قفل نشود (علت یخ‌زدن/سیاه شدن صفحه هاردها).
#[tauri::command]
pub async fn detect_system_drives() -> Result<Vec<SystemDrive>, String> {
    tauri::async_runtime::spawn_blocking(detect_system_drives_blocking)
        .await
        .map_err(|error| format!("شناسایی هاردهای سیستم ناموفق بود: {error}"))
}

#[tauri::command]
pub async fn list_drives(state: tauri::State<'_, AppState>) -> Result<Vec<StorageDrive>, String> {
    list_drives_inner(&state.pool).await
}

#[tauri::command]
pub async fn save_drive_config(
    state: tauri::State<'_, AppState>,
    drive: StorageDrive,
) -> Result<StorageDrive, String> {
    let id = if drive.id.trim().is_empty() {
        format!("drive-{}", uuid::Uuid::new_v4())
    } else {
        drive.id.clone()
    };
    let root = strip_trailing_separators(&drive.root_label);
    if root.is_empty() {
        return Err("مسیر ریشه هارد نمی‌تواند خالی باشد.".to_string());
    }

    let categories: Vec<String> = drive
        .allowed_categories
        .iter()
        .map(|category| category.as_str().to_string())
        .collect();
    let categories_json = serde_json::to_string(&categories).unwrap_or_else(|_| "[]".to_string());
    let countries_json =
        serde_json::to_string(&drive.preferred_countries).unwrap_or_else(|_| "[]".to_string());
    let template = if drive.path_template.trim().is_empty() {
        DEFAULT_TEMPLATE.to_string()
    } else {
        drive.path_template.clone()
    };
    let capacity_bytes = (drive.capacity_gb.max(0.0) * BYTES_PER_GB).round() as i64;
    let used_bytes = (drive.used_gb.max(0.0) * BYTES_PER_GB).round() as i64;
    let is_default = drive.is_default.unwrap_or(false);

    let mut tx = state.pool.begin().await.map_err(db_error)?;
    if is_default {
        sqlx::query("UPDATE storage_drives SET is_default = 0")
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
    }

    sqlx::query(
        "INSERT INTO storage_drives
            (id, name, root_path, capacity_bytes, used_bytes, allowed_categories_json,
             preferred_countries_json, path_template, is_default, created_at)
         VALUES (?,?,?,?,?,?,?,?,?,?)
         ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            root_path = excluded.root_path,
            capacity_bytes = excluded.capacity_bytes,
            used_bytes = excluded.used_bytes,
            allowed_categories_json = excluded.allowed_categories_json,
            preferred_countries_json = excluded.preferred_countries_json,
            path_template = excluded.path_template,
            is_default = excluded.is_default",
    )
    .bind(&id)
    .bind(&drive.name)
    .bind(&root)
    .bind(capacity_bytes)
    .bind(used_bytes)
    .bind(&categories_json)
    .bind(&countries_json)
    .bind(&template)
    .bind(if is_default { 1i64 } else { 0i64 })
    .bind(if drive.created_at > 0 {
        drive.created_at
    } else {
        now_millis()
    })
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;

    tx.commit().await.map_err(db_error)?;

    // ثبت هویت واقعی Volume در زمان ذخیره تنظیمات هارد.
    if Path::new(&root).exists() {
        let snap = crate::commands::disk_identity::probe_root(Path::new(&root));
        if snap.identity_confirmed {
            let _ = sqlx::query(
                "UPDATE storage_drives SET volume_guid = ?, volume_serial = ? WHERE id = ?",
            )
            .bind(snap.volume_guid.as_deref())
            .bind(snap.volume_serial.as_deref())
            .bind(&id)
            .execute(&state.pool)
            .await;
            let _ = crate::commands::disk_identity::record_volume(&state.pool, &snap).await;
        }
    }

    let saved = sqlx::query("SELECT * FROM storage_drives WHERE id = ?")
        .bind(&id)
        .fetch_one(&state.pool)
        .await
        .map_err(db_error)?;
    Ok(row_to_drive(&saved))
}

#[tauri::command]
pub async fn delete_drive(state: tauri::State<'_, AppState>, id: String) -> Result<(), String> {
    sqlx::query("DELETE FROM storage_drives WHERE id = ?")
        .bind(&id)
        .execute(&state.pool)
        .await
        .map_err(db_error)?;
    Ok(())
}

#[tauri::command]
pub async fn compute_routing_plan(
    state: tauri::State<'_, AppState>,
    media_id: String,
) -> Result<RoutingPlan, String> {
    let item = crate::commands::media::load_item(&state.pool, &media_id).await?;
    let drives = list_drives_inner(&state.pool).await?;
    // شمارش فضای آزاد ممکن است کند باشد؛ روی ترد مسدودکننده اجرا شود.
    tauri::async_runtime::spawn_blocking(move || compute_plan_for(&item, &drives))
        .await
        .map_err(|error| format!("محاسبه مسیر مقصد ناموفق بود: {error}"))
}

/// مجموع رزروهای فعال هر Volume.
pub async fn reserved_by_volume(pool: &sqlx::SqlitePool) -> Result<HashMap<String, u64>, String> {
    let rows = sqlx::query(
        "SELECT volume_key, COALESCE(SUM(reserved_bytes), 0) AS total
         FROM storage_reservations WHERE state = 'reserved' GROUP BY volume_key",
    )
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    let mut map = HashMap::new();
    for row in rows.iter() {
        let key: String = row.try_get("volume_key").unwrap_or_default();
        let total: i64 = row.try_get("total").unwrap_or(0);
        map.insert(key, total.max(0) as u64);
    }
    Ok(map)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveCapacityView {
    pub drive_id: String,
    pub name: String,
    pub root_label: String,
    pub volume_key: String,
    pub online: bool,
    pub capacity_bytes: u64,
    pub free_bytes: u64,
    pub reserved_bytes: u64,
    pub allocatable_bytes: u64,
    pub fill_percent: f64,
    pub title_count: u64,
    pub allowed_categories: Vec<String>,
    pub reason: String,
    /// نوع هارد: HDD / SSD / Unknown
    pub media_type: String,
    /// نوع اتصال: USB / SATA / NVMe / ...
    pub bus_type: String,
    /// نقش هارد: archive / system / customer_flash / unknown
    pub volume_role: String,
    /// confirmed / replaced / offline / unknown
    pub identity_status: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageOverview {
    pub drives: Vec<DriveCapacityView>,
    pub total_capacity_online_bytes: u64,
    pub total_free_online_bytes: u64,
}

/// نمای ظرفیت هاردها برای صفحه «هاردها و انتقال». جمع ظرفیت فقط Volumeهای
/// آنلاین یکتا حساب می‌شود (دو ریشه روی یک Volume دوبار جمع نمی‌شود).
#[tauri::command]
pub async fn get_storage_overview(state: tauri::State<'_, AppState>) -> Result<StorageOverview, String> {
    let drives = list_drives_inner(&state.pool).await?;
    let reserved = reserved_by_volume(&state.pool).await?;
    let title_rows = sqlx::query(
        "SELECT drive_id, COUNT(*) AS total FROM media_items
         WHERE drive_id IS NOT NULL GROUP BY drive_id",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(db_error)?;
    let mut title_counts: HashMap<String, u64> = HashMap::new();
    for row in title_rows.iter() {
        let id: String = row.try_get("drive_id").unwrap_or_default();
        let total: i64 = row.try_get("total").unwrap_or(0);
        title_counts.insert(id, total.max(0) as u64);
    }

    let mut views: Vec<DriveCapacityView> = Vec::new();
    let mut seen_volumes: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut total_capacity_online: u64 = 0;
    let mut total_free_online: u64 = 0;

    let recorded_guids: Vec<(String, Option<String>)> = sqlx::query(
        "SELECT id, volume_guid FROM storage_drives",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(db_error)?
    .iter()
    .map(|row| {
        (
            row.try_get::<String, _>("id").unwrap_or_default(),
            row.try_get::<Option<String>, _>("volume_guid")
                .ok()
                .flatten()
                .filter(|raw| !raw.trim().is_empty()),
        )
    })
    .collect();

    for drive in drives.iter() {
        let root = Path::new(&drive.root_label);
        let online = root.exists();
        let identity = if online {
            let snap = crate::commands::disk_identity::probe_root(root);
            let _ = crate::commands::disk_identity::record_volume(&state.pool, &snap).await;
            snap
        } else {
            crate::commands::disk_identity::VolumeSnapshot::default()
        };
        let recorded_guid = recorded_guids
            .iter()
            .find(|(id, _)| id == &drive.id)
            .and_then(|(_, guid)| guid.clone());
        let identity_status = if !online {
            "offline".to_string()
        } else if let (Some(recorded), Some(current)) =
            (recorded_guid.as_deref(), identity.volume_guid.as_deref())
        {
            if recorded
                .trim_start_matches("vol:")
                .trim_matches('\\')
                .eq_ignore_ascii_case(current.trim_matches('\\'))
            {
                "confirmed".to_string()
            } else {
                "replaced".to_string()
            }
        } else if identity.identity_confirmed {
            "confirmed".to_string()
        } else {
            "unknown".to_string()
        };
        let volume_key = volume_key_for(root);
        let (capacity, free) = match real_volume_space(root) {
            Some((c, f)) => (c, f),
            None => (
                (drive.capacity_gb.max(0.0) * BYTES_PER_GB).round() as u64,
                ((drive.capacity_gb - drive.used_gb).max(0.0) * BYTES_PER_GB) as u64,
            ),
        };
        let reserved = *reserved.get(&volume_key).unwrap_or(&0);
        let fill = if capacity > 0 {
            100.0 * (capacity.saturating_sub(free) + reserved) as f64 / capacity as f64
        } else {
            0.0
        };
        if online && seen_volumes.insert(volume_key.clone()) {
            total_capacity_online = total_capacity_online.saturating_add(capacity);
            total_free_online = total_free_online.saturating_add(free);
        }
        views.push(DriveCapacityView {
            drive_id: drive.id.clone(),
            name: drive.name.clone(),
            root_label: drive.root_label.clone(),
            volume_key: volume_key.clone(),
            online,
            capacity_bytes: capacity,
            free_bytes: free,
            reserved_bytes: reserved,
            allocatable_bytes: free.saturating_sub(reserved),
            fill_percent: (fill * 10.0).round() / 10.0,
            title_count: *title_counts.get(&drive.id).unwrap_or(&0),
            allowed_categories: drive.allowed_categories.iter().map(|c| c.as_str().to_string()).collect(),
            media_type: if online { identity.media_type.clone() } else { "Unknown".into() },
            bus_type: if online { identity.bus_type.clone() } else { "Unknown".into() },
            volume_role: if online { identity.role.clone() } else { "unknown".into() },
            identity_status: identity_status.clone(),
            reason: if !online {
                "هارد آفلاین است؛ مقادیر آخرین مقدار شناخته‌شده است".to_string()
            } else if identity_status == "replaced" {
                "هارد دیگری با همین حرف درایو جایگزین شده است؛ انتقال به این هارد مسدود است".to_string()
            } else {
                format!(
                    "ظرفیت {}، آزاد {}، رزرو {}، نوع {} ({})، نقش {}",
                    crate::fsutil::human_bytes(capacity),
                    crate::fsutil::human_bytes(free),
                    crate::fsutil::human_bytes(reserved),
                    identity.media_type,
                    identity.bus_type,
                    identity.role
                )
            },
        });
    }

    Ok(StorageOverview {
        drives: views,
        total_capacity_online_bytes: total_capacity_online,
        total_free_online_bytes: total_free_online,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoragePlanResult {
    pub media_id: String,
    pub mode: String,
    pub selected_drive_id: Option<String>,
    pub selected_reason: String,
    pub destinations: Vec<DestinationEvaluation>,
}

/// پیش‌نمایش/انتخاب مقصد با اعتبارسنجی مشترک. این فرمان فقط خواندنی است و
/// هیچ رزرو یا تغییری ایجاد نمی‌کند.
#[tauri::command]
pub async fn compute_storage_plan(
    state: tauri::State<'_, AppState>,
    media_id: String,
    size_bytes: Option<u64>,
    manual_drive_id: Option<String>,
) -> Result<StoragePlanResult, String> {
    let item = crate::commands::media::load_item(&state.pool, &media_id).await?;
    let drives = list_drives_inner(&state.pool).await?;
    let reserved = reserved_by_volume(&state.pool).await?;
    let manual = manual_drive_id.as_deref().filter(|value| !value.trim().is_empty());
    let evaluations = evaluate_destinations(
        &item,
        &drives,
        &reserved,
        manual,
        size_bytes,
    );
    let selected = evaluations.iter().find(|e| e.selected);
    let selected_reason = selected
        .map(|e| e.reason.clone())
        .unwrap_or_else(|| {
            evaluations
                .iter()
                .map(|e| format!("{}: {}", e.name, e.reason))
                .collect::<Vec<_>>()
                .join(" | ")
        });
    Ok(StoragePlanResult {
        media_id,
        mode: if manual.is_some() { "manual".to_string() } else { "auto".to_string() },
        selected_drive_id: selected.map(|e| e.drive_id.clone()),
        selected_reason,
        destinations: evaluations,
    })
}

/// فقط تست: ثبت ریشه مصنوعی به‌عنوان هارد آرشیو (درایو سیستم واقعی نباشد).
#[cfg(test)]
pub fn test_disk_identity_archive_root(root: &Path) {
    crate::commands::disk_identity::test_register_archive_root(root);
}

static RESERVE_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

/// در تست‌ها می‌توان فضای آزاد/کل Volume را برای سناریوی سقف ظرفیت جایگزین کرد.
#[cfg(test)]
pub static TEST_VOLUME_SPACE_OVERRIDE: Mutex<Option<(u64, u64)>> = Mutex::new(None);

/// فضای واقعی Volume برای تصمیم رزرو انتقال. در تست با override کنترل می‌شود.
pub fn available_space_for_transfer(root: &Path) -> Option<(u64, u64)> {
    #[cfg(test)]
    {
        if let Ok(guard) = TEST_VOLUME_SPACE_OVERRIDE.lock() {
            if let Some((capacity, free)) = *guard {
                return Some((capacity, free));
            }
        }
    }
    real_volume_space(root)
}

/// رزرو مشترک همه مسیرهای انتقال واقعی: هویت Volume، فضای تازه، رزروهای دیگر
/// و ثبت اتمیک Job + رزرو در SQLite. هر خطا یعنی عملیات باید پیش از نوشتن هر
/// بایت متوقف شود.
pub async fn reserve_for_volume(
    pool: &sqlx::SqlitePool,
    media_id: &str,
    drive_id: &str,
    drive_root: &Path,
    required_bytes: u64,
) -> Result<String, String> {
    // اگر هارد شناسایی‌شده قبلاً روی همین مسیر هارد دیگری بود، عملیات مسدود شود.
    if drive_root.exists() {
        let recorded: Option<String> = sqlx::query_scalar(
            "SELECT volume_guid FROM storage_drives WHERE id = ?",
        )
        .bind(drive_id)
        .fetch_optional(pool)
        .await
        .map_err(db_error)?
        .flatten()
        .map(|raw: String| raw.trim().to_string())
        .filter(|raw| !raw.is_empty());
        if let Some(recorded_guid) = recorded {
            let snap = crate::commands::disk_identity::probe_root(drive_root);
            if let Some(current_guid) = snap.volume_guid.as_deref() {
                let same = recorded_guid
                    .trim_start_matches("vol:")
                    .trim_matches('\\')
                    .eq_ignore_ascii_case(current_guid.trim_matches('\\'));
                if !same {
                    return Err(format!(
                        "هارد دیگری با حرف/مسیر همین هارد جایگزین شده است (هویت ثبت‌شده «{recorded_guid}» با هویت فعلی «{current_guid}» یکی نیست)؛ انتقال مسدود شد."
                    ));
                }
            }
        }
    }
    let (capacity, free) = available_space_for_transfer(drive_root).ok_or_else(|| {
        format!(
            "هارد مقصد «{}» در دسترس نیست یا فضای آن خوانده نشد؛ رزرو انجام نشد.",
            drive_root.display()
        )
    })?;
    let volume_key = volume_key_for(drive_root);
    reserve_job_inner(
        pool,
        media_id,
        drive_id,
        &volume_key,
        required_bytes,
        capacity,
        free,
        free,
    )
    .await
}

/// به‌روزرسانی وضعیت Job و آزاد/مصرف‌کردن رزرو آن در یک تراکنش کوتاه.
pub async fn finish_job(
    pool: &sqlx::SqlitePool,
    job_id: &str,
    final_state: &str,
    message: &str,
) -> Result<(), String> {
    let now = now_millis();
    let reservation_state = if final_state == "completed" {
        "consumed"
    } else {
        "released"
    };
    let mut tx = pool.begin().await.map_err(db_error)?;
    sqlx::query(
        "UPDATE storage_reservations SET state = ?, updated_at = ? WHERE job_id = ? AND state = 'reserved'",
    )
    .bind(reservation_state)
    .bind(now)
    .bind(job_id)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;
    sqlx::query("UPDATE storage_jobs SET state = ?, message = ?, updated_at = ? WHERE id = ?")
        .bind(final_state)
        .bind(message)
        .bind(now)
        .bind(job_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(db_error)?;
    Ok(())
}

/// تغییر فقط وضعیت Job (مثلاً running/preparing) بدون دست‌زدن به رزرو.
pub async fn mark_job_state(
    pool: &sqlx::SqlitePool,
    job_id: &str,
    state: &str,
    message: &str,
) -> Result<(), String> {
    sqlx::query("UPDATE storage_jobs SET state = ?, message = ?, updated_at = ? WHERE id = ?")
        .bind(state)
        .bind(message)
        .bind(now_millis())
        .bind(job_id)
        .execute(pool)
        .await
        .map_err(db_error)?;
    Ok(())
}

/// هسته رزرو با تراکنش SQLite و سریال‌سازی تصمیم‌گیری برای هر Volume.
/// مقدارهای C/F/A صریح‌اند تا هم فرمان واقعی و هم تست هم‌زمانی قابل اجرا باشد.
pub async fn reserve_job_inner(
    pool: &sqlx::SqlitePool,
    media_id: &str,
    drive_id: &str,
    volume_key: &str,
    size_bytes: u64,
    _capacity_bytes: u64,
    free_bytes: u64,
    available_bytes: u64,
) -> Result<String, String> {
    let lock = RESERVE_LOCK.get_or_init(|| tokio::sync::Mutex::new(()));
    let _guard = lock.lock().await;
    let safety = safety_margin_bytes(size_bytes);
    let job_id = format!("job-{}", uuid::Uuid::new_v4());
    let mut tx = pool.begin().await.map_err(db_error)?;
    let reserved: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(reserved_bytes), 0) FROM storage_reservations
         WHERE volume_key = ? AND state = 'reserved'",
    )
    .bind(volume_key)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_error)?;
    let reserved = reserved.max(0) as u64;
    if !core_accepts(free_bytes, available_bytes, reserved, size_bytes, safety) {
        let allocatable = available_bytes.saturating_sub(reserved);
        return Err(format!(
            "فضای قابل تخصیص ({}) برای حجم کار ({}) به‌علاوه حاشیه امن ({}) کافی نیست؛ رزرو ثبت نشد.",
            crate::fsutil::human_bytes(allocatable),
            crate::fsutil::human_bytes(size_bytes),
            crate::fsutil::human_bytes(safety)
        ));
    }
    let now = now_millis();
    sqlx::query(
        "INSERT INTO storage_jobs (id, media_id, drive_id, volume_key, size_bytes, mode, state, message, created_at, updated_at)
         VALUES (?,?,?,?,?,'move','queued','',?,?)",
    )
    .bind(&job_id)
    .bind(media_id)
    .bind(drive_id)
    .bind(volume_key)
    .bind(size_bytes as i64)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;
    sqlx::query(
        "INSERT INTO storage_reservations (job_id, volume_key, drive_id, media_id, reserved_bytes, state, created_at, updated_at)
         VALUES (?,?,?,?,?, 'reserved', ?, ?)",
    )
    .bind(&job_id)
    .bind(volume_key)
    .bind(drive_id)
    .bind(media_id)
    .bind(size_bytes as i64)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;
    tx.commit().await.map_err(db_error)?;
    Ok(job_id)
}

/// ثبت کار و رزرو ظرفیت (پس از اعتبارسنجی تازه). مقادیر پایه ظرفیت/فضا را می‌توان
/// برای آزمایش صریح داد؛ در غیر این صورت از Volume واقعی خوانده می‌شود.
#[tauri::command]
pub async fn reserve_storage_job(
    state: tauri::State<'_, AppState>,
    media_id: String,
    drive_id: String,
    size_bytes: u64,
    capacity_bytes: Option<u64>,
    free_bytes: Option<u64>,
    available_bytes: Option<u64>,
) -> Result<String, String> {
    let drives = list_drives_inner(&state.pool).await?;
    let drive = drives
        .iter()
        .find(|candidate| candidate.id == drive_id)
        .ok_or_else(|| format!("هارد مقصد با شناسه «{drive_id}» پیدا نشد."))?;
    let volume_key = volume_key_for(Path::new(&drive.root_label));
    let (real_capacity, real_free) = real_volume_space(Path::new(&drive.root_label))
        .unwrap_or((
            (drive.capacity_gb.max(0.0) * BYTES_PER_GB).round() as u64,
            ((drive.capacity_gb - drive.used_gb).max(0.0) * BYTES_PER_GB) as u64,
        ));
    let capacity = capacity_bytes.unwrap_or(real_capacity);
    let free = free_bytes.unwrap_or(real_free);
    let available = available_bytes.unwrap_or(free);
    reserve_job_inner(
        &state.pool,
        &media_id,
        &drive_id,
        &volume_key,
        size_bytes,
        capacity,
        free,
        available,
    )
    .await
}

#[tauri::command]
pub async fn cancel_storage_job(state: tauri::State<'_, AppState>, job_id: String) -> Result<(), String> {
    let mut tx = state.pool.begin().await.map_err(db_error)?;
    sqlx::query("UPDATE storage_reservations SET state = 'released', updated_at = ? WHERE job_id = ?")
        .bind(now_millis())
        .bind(&job_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
    sqlx::query("UPDATE storage_jobs SET state = 'cancelled', updated_at = ? WHERE id = ?")
        .bind(now_millis())
        .bind(&job_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(db_error)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageJobView {
    pub id: String,
    pub media_id: String,
    pub drive_id: String,
    pub volume_key: String,
    pub size_bytes: u64,
    pub state: String,
    pub message: String,
}

#[tauri::command]
pub async fn list_storage_jobs(state: tauri::State<'_, AppState>) -> Result<Vec<StorageJobView>, String> {
    let rows = sqlx::query(
        "SELECT id, media_id, drive_id, volume_key, size_bytes, state, message
         FROM storage_jobs ORDER BY created_at ASC",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(db_error)?;
    Ok(rows
        .iter()
        .map(|row| StorageJobView {
            id: row.try_get("id").unwrap_or_default(),
            media_id: row.try_get("media_id").unwrap_or_default(),
            drive_id: row.try_get("drive_id").unwrap_or_default(),
            volume_key: row.try_get("volume_key").unwrap_or_default(),
            size_bytes: row.try_get::<i64, _>("size_bytes").unwrap_or(0).max(0) as u64,
            state: row.try_get("state").unwrap_or_default(),
            message: row.try_get("message").unwrap_or_default(),
        })
        .collect())
}

pub(crate) fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

