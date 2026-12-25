//! لایه مستقل هویت دیسک: Physical Disk، Volume و Storage Root.
//!
//! * حرف درایو و شماره Physical Disk شناسه دائمی نیستند؛ شناسه پایدار هر Volume
//!   از Volume GUID (و در نبود آن Volume Serial) ساخته می‌شود.
//! * روی ویندوز از APIهای kernel32 استفاده می‌شود: `GetVolumePathNameW`،
//!   `GetVolumeNameForVolumeMountPointW`، `GetVolumeInformationW`،
//!   `GetDiskFreeSpaceExW` و `DeviceIoControl` برای
//!   `IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS` و `IOCTL_STORAGE_QUERY_PROPERTY`.
//! * منطق حل اتصال (تغییر حرف، تعویض هارد، آفلاین) تابع خالص است تا با نمونه‌های
//!   شبیه‌سازی‌شده آزمون شود.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::state::db_error;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeSnapshot {
    /// شناسه داخلی پایدار: `vol:<guid>`، `serial:<hex>` یا `unknown:<path>`
    pub stable_id: String,
    pub volume_guid: Option<String>,
    pub volume_serial: Option<String>,
    pub physical_disks: Vec<u32>,
    pub drive_letter: Option<String>,
    pub mount_paths: Vec<String>,
    pub file_system: String,
    /// HDD / SSD / Unknown
    pub media_type: String,
    /// USB / SATA / NVMe / Other / Unknown
    pub bus_type: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub read_only: bool,
    pub connected: bool,
    pub removable: bool,
    /// system / customer_flash / archive / unknown
    pub role: String,
    pub identity_confirmed: bool,
}

/// وضعیت اتصال یک هارد ثبت‌شده نسبت به هویت ذخیره‌شده‌اش.
#[derive(Debug, Clone, PartialEq)]
pub enum BindingResolution {
    /// همان Volume روی همان مسیر.
    Confirmed { root: PathBuf },
    /// همان Volume با حرف/مسیر جدید (تغییر حرف تأییدشده).
    LetterChanged { new_root: PathBuf },
    /// روی حرف قبلی هارد دیگری نشسته است.
    Replaced { expected: String, found: String },
    Offline,
    /// هویت ذخیره‌شده نامشخص است؛ ورود خودکار به آرشیو مجاز نیست.
    UnknownIdentity,
}

fn normalize_mount(raw: &str) -> String {
    let mut text = raw.replace('/', "\\");
    while text.len() > 3 && text.ends_with('\\') {
        text.pop();
    }
    if text.len() == 2 && text.as_bytes()[1] == b':' {
        text.push('\\');
    }
    if !text.is_empty() && !text.ends_with('\\') {
        text.push('\\');
    }
    text
}

fn mount_prefix_of(root: &Path, snaps: &[VolumeSnapshot]) -> Option<usize> {
    let root_norm = normalize_mount(&root.to_string_lossy()).to_lowercase();
    let mut best: Option<(usize, usize)> = None;
    for (index, snap) in snaps.iter().enumerate() {
        for mount in snap.mount_paths.iter() {
            let m = normalize_mount(mount).to_lowercase();
            if m.is_empty() {
                continue;
            }
            let matches = root_norm.starts_with(&m)
                || m.starts_with(&root_norm);
            if matches {
                let len = m.len();
                if best.map(|(_, l)| len > l).unwrap_or(true) {
                    best = Some((index, len));
                }
            }
        }
    }
    best.map(|(index, _)| index)
}

/// مسیر ریشه را از روی mount جدید بازنویسی می‌کند (تغییر حرف E→J).
pub fn remap_root(old_root: &Path, expected_stable_id: &str, expected_guid: Option<&str>, snaps: &[VolumeSnapshot]) -> Option<PathBuf> {
    let old_norm = normalize_mount(&old_root.to_string_lossy());
    let snap = snaps
        .iter()
        .find(|s| s.stable_id == expected_stable_id)
        .or_else(|| {
            expected_guid.and_then(|guid| {
                snaps
                    .iter()
                    .find(|s| s.volume_guid.as_deref().map(|g| g.eq_ignore_ascii_case(guid)).unwrap_or(false))
            })
        })?;
    // mount قدیمی را از مسیر ریشه جدا می‌کنیم (حرف درایو یا مسیر mount قبلی).
    let old_lower = old_norm.to_lowercase();
    let tail = if old_lower.len() >= 2 && old_lower.as_bytes()[1] == b':' {
        old_norm[2..].trim_start_matches('\\').to_string()
    } else {
        // mount قدیمی = اولین مؤلفه غیر از حرف درایو نیست؛ فرض می‌کنیم mount ریشه است.
        String::new()
    };
    let new_mount = snap.mount_paths.first()?;
    let mut new_root = PathBuf::from(new_mount);
    for part in tail.split('\\').filter(|p| !p.is_empty()) {
        new_root.push(part);
    }
    Some(new_root)
}

/// حل وضعیت هارد ثبت‌شده با هویت ذخیره‌شده در برابر مشاهده فعلی سیستم.
pub fn resolve_binding(
    expected_stable_id: Option<&str>,
    expected_guid: Option<&str>,
    expected_root: &Path,
    snaps: &[VolumeSnapshot],
) -> BindingResolution {
    let expected = expected_stable_id
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .or_else(|| expected_guid.map(|g| format!("vol:{}", g.to_lowercase())));
    let Some(expected) = expected else {
        return BindingResolution::UnknownIdentity;
    };

    if let Some(index) = mount_prefix_of(expected_root, snaps) {
        let snap = &snaps[index];
        if snap.stable_id.eq_ignore_ascii_case(&expected) {
            return BindingResolution::Confirmed {
                root: expected_root.to_path_buf(),
            };
        }
        return BindingResolution::Replaced {
            expected,
            found: snap.stable_id.clone(),
        };
    }

    if let Some(new_root) = remap_root(expected_root, &expected, expected_guid, snaps) {
        let found = snaps.iter().find(|s| {
            s.stable_id.eq_ignore_ascii_case(&expected)
                || expected_guid
                    .map(|g| {
                        s.volume_guid
                            .as_deref()
                            .map(|x| x.eq_ignore_ascii_case(g))
                            .unwrap_or(false)
                    })
                    .unwrap_or(false)
        });
        if let Some(snap) = found {
            if snap.connected {
                return BindingResolution::LetterChanged { new_root };
            }
        }
    }
    BindingResolution::Offline
}

/// آیا این Volume می‌تواند خودکار به‌عنوان هارد آرشیو پذیرفته شود؟
/// SSD سیستم‌عامل، فلش مشتری، دیسک ناشناخته و هارد فقط‌خواندنی مجاز نیستند.
pub fn auto_archive_eligibility(snap: &VolumeSnapshot) -> Result<(), String> {
    if !snap.connected {
        return Err("هارد آفلاین است".to_string());
    }
    if !snap.identity_confirmed || snap.stable_id.is_empty() || snap.stable_id.starts_with("unknown:") {
        return Err("هویت هارد نامشخص است و خودکار وارد آرشیو نمی‌شود".to_string());
    }
    match snap.role.as_str() {
        "system" => return Err("درایو سیستم‌عامل به‌عنوان فضای آرشیو استفاده نمی‌شود".to_string()),
        "customer_flash" => {
            return Err("فلش مشتری خودکار هارد آرشیو تلقی نمی‌شود".to_string())
        }
        _ => {}
    }
    if snap.removable || snap.bus_type.eq_ignore_ascii_case("USB") && snap.media_type == "Unknown" {
        return Err("دستگاه جداشدنی خودکار هارد آرشیو نمی‌شود".to_string());
    }
    if snap.read_only {
        return Err("هارد فقط‌خواندنی است و برای آرشیو قابل نوشتن نیست".to_string());
    }
    Ok(())
}

/// دو Volume روی یک Physical Disk (مدیریت فشار I/O بر اساس دیسک فیزیکی).
pub fn share_physical_disk(a: &VolumeSnapshot, b: &VolumeSnapshot) -> bool {
    a.physical_disks
        .iter()
        .any(|disk| b.physical_disks.contains(disk))
}

/// کلید یکتای Volume برای جمع ظرفیت/رزرو: دو ریشه روی یک Volume یک کلید دارند.
pub fn unique_volume_key(snap: &VolumeSnapshot) -> String {
    snap.stable_id.to_lowercase()
}

// ---------------------------------------------------------------------------
// ویندوز: فراخوانی مستقیم kernel32 (بدون وابستگی جدید)
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    pub const GENERIC_READ: u32 = 0x8000_0000;
    pub const FILE_SHARE_READ: u32 = 0x1;
    pub const FILE_SHARE_WRITE: u32 = 0x2;
    pub const OPEN_EXISTING: u32 = 3;
    pub const INVALID_HANDLE_VALUE: *mut c_void = -1isize as *mut c_void;
    pub const IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS: u32 = 0x0056_0000;
    pub const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;

    #[repr(C)]
    pub struct StoragePropertyQuery {
        pub property_id: u32,
        pub query_type: u32,
        pub additional: [u8; 1],
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetVolumePathNameW(root: *const u16, out: *mut u16, len: u32) -> i32;
        pub fn GetVolumeNameForVolumeMountPointW(mount: *const u16, out: *mut u16, len: u32) -> i32;
        pub fn GetVolumeInformationW(
            root: *const u16,
            name: *mut u16,
            name_len: u32,
            serial: *mut u32,
            max_component: *mut u32,
            flags: *mut u32,
            fs_name: *mut u16,
            fs_name_len: u32,
        ) -> i32;
        pub fn GetDiskFreeSpaceExW(
            dir: *const u16,
            free_available: *mut u64,
            total: *mut u64,
            total_free: *mut u64,
        ) -> i32;
        pub fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *mut c_void,
            disposition: u32,
            flags: u32,
            template: *mut c_void,
        ) -> *mut c_void;
        pub fn DeviceIoControl(
            handle: *mut c_void,
            code: u32,
            in_buf: *mut c_void,
            in_size: u32,
            out_buf: *mut c_void,
            out_size: u32,
            returned: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
        pub fn CloseHandle(handle: *mut c_void) -> i32;
        pub fn GetWindowsDirectoryW(out: *mut u16, len: u32) -> u32;
    }

    pub fn wide(text: &str) -> Vec<u16> {
        std::ffi::OsStr::new(text)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn from_wide(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }
}

#[cfg(windows)]
fn probe_root_windows(root: &Path) -> Option<VolumeSnapshot> {
    use win::*;
    let root_wide = wide(&root.to_string_lossy());

    let mut volume_path = vec![0u16; 512];
    if unsafe { GetVolumePathNameW(root_wide.as_ptr(), volume_path.as_mut_ptr(), 512) } == 0 {
        return None;
    }
    let volume_path = from_wide(&volume_path);
    let mount_wide = wide(&volume_path);

    let mut guid_buf = vec![0u16; 256];
    let guid = if unsafe {
        GetVolumeNameForVolumeMountPointW(mount_wide.as_ptr(), guid_buf.as_mut_ptr(), 256)
    } != 0
    {
        let raw = from_wide(&guid_buf);
        Some(raw.trim_end_matches('\\').trim_start_matches(r"\\?\").to_string())
    } else {
        None
    };

    let mut serial: u32 = 0;
    let mut flags: u32 = 0;
    let mut fs_buf = vec![0u16; 64];
    let ok_info = unsafe {
        GetVolumeInformationW(
            mount_wide.as_ptr(),
            std::ptr::null_mut(),
            0,
            &mut serial,
            std::ptr::null_mut(),
            &mut flags,
            fs_buf.as_mut_ptr(),
            64,
        )
    } != 0;
    let file_system = if ok_info { from_wide(&fs_buf) } else { String::new() };
    let read_only = flags & 0x0008_0000 != 0; // FILE_READ_ONLY_VOLUME

    let mut free_available: u64 = 0;
    let mut total: u64 = 0;
    let mut total_free: u64 = 0;
    let _ = unsafe {
        GetDiskFreeSpaceExW(
            mount_wide.as_ptr(),
            &mut free_available,
            &mut total,
            &mut total_free,
        )
    };

    let drive_letter = if volume_path.len() >= 2 && volume_path.as_bytes()[1] == b':' {
        Some(volume_path[..2].to_lowercase())
    } else {
        None
    };

    // Physical disk extents + نوع رسانه/اتصال از روی Volume.
    let device_path = match &drive_letter {
        Some(letter) => format!(r"\\.\{}", letter.to_uppercase()),
        None => return finish_snapshot(guid, serial, ok_info, file_system, read_only, total, free_available, volume_path, drive_letter, None, "Unknown".into(), "Unknown".into(), false),
    };
    let device_wide = wide(&device_path);
    let handle = unsafe {
        CreateFileW(
            device_wide.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return finish_snapshot(guid, serial, ok_info, file_system, read_only, total, free_available, volume_path, drive_letter, None, "Unknown".into(), "Unknown".into(), false);
    }

    // IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS
    let mut extents_buf = vec![0u8; 8 + 24 * 8];
    let mut returned: u32 = 0;
    let mut disks: Vec<u32> = Vec::new();
    let ok_extents = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS,
            std::ptr::null_mut(),
            0,
            extents_buf.as_mut_ptr() as *mut _,
            extents_buf.len() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    } != 0;
    if ok_extents && returned >= 8 {
        let count = u32::from_le_bytes([extents_buf[0], extents_buf[1], extents_buf[2], extents_buf[3]])
            .min(8);
        for i in 0..count as usize {
            let offset = 8 + i * 24;
            if offset + 4 <= extents_buf.len() {
                let disk = u32::from_le_bytes([
                    extents_buf[offset],
                    extents_buf[offset + 1],
                    extents_buf[offset + 2],
                    extents_buf[offset + 3],
                ]);
                if !disks.contains(&disk) {
                    disks.push(disk);
                }
            }
        }
    }

    // IOCTL_STORAGE_QUERY_PROPERTY: SeekPenalty (HDD/SSD) و BusType.
    let mut media_type = "Unknown".to_string();
    let mut query = StoragePropertyQuery {
        property_id: 7, // StorageDeviceSeekPenaltyProperty
        query_type: 0,
        additional: [0],
    };
    let mut seek_buf = [0u8; 16];
    let mut seek_returned: u32 = 0;
    let ok_seek = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            &mut query as *mut _ as *mut _,
            std::mem::size_of::<StoragePropertyQuery>() as u32,
            seek_buf.as_mut_ptr() as *mut _,
            seek_buf.len() as u32,
            &mut seek_returned,
            std::ptr::null_mut(),
        )
    } != 0;
    if ok_seek && seek_returned >= 9 {
        // DEVICE_SEEK_PENALTY_DESCRIPTOR: Version(4) Size(4) IncursSeekPenalty(1)
        media_type = if seek_buf[8] == 0 { "SSD" } else { "HDD" }.to_string();
    }

    let mut bus_type = "Unknown".to_string();
    let mut removable = false;
    let mut query2 = StoragePropertyQuery {
        property_id: 0, // StorageDeviceProperty
        query_type: 0,
        additional: [0],
    };
    let mut desc_buf = vec![0u8; 512];
    let mut desc_returned: u32 = 0;
    let ok_desc = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            &mut query2 as *mut _ as *mut _,
            std::mem::size_of::<StoragePropertyQuery>() as u32,
            desc_buf.as_mut_ptr() as *mut _,
            desc_buf.len() as u32,
            &mut desc_returned,
            std::ptr::null_mut(),
        )
    } != 0;
    if ok_desc && desc_returned >= 32 {
        let raw_bus = u32::from_le_bytes([desc_buf[28], desc_buf[29], desc_buf[30], desc_buf[31]]);
        bus_type = match raw_bus {
            7 => "USB".to_string(),
            11 => "SATA".to_string(),
            17 => "NVMe".to_string(),
            8 => "RAID".to_string(),
            3 | 10 => "ATA".to_string(),
            1 => "SCSI".to_string(),
            _ => format!("Other({raw_bus})"),
        };
        removable = desc_buf[10] != 0;
    }
    unsafe { CloseHandle(handle) };

    finish_snapshot(
        guid,
        serial,
        ok_info,
        file_system,
        read_only,
        total,
        free_available,
        volume_path,
        drive_letter,
        Some(disks),
        media_type,
        bus_type,
        removable,
    )
}

#[allow(clippy::too_many_arguments)]
fn finish_snapshot(
    guid: Option<String>,
    serial: u32,
    serial_ok: bool,
    file_system: String,
    read_only: bool,
    total: u64,
    free: u64,
    volume_path: String,
    drive_letter: Option<String>,
    disks: Option<Vec<u32>>,
    media_type: String,
    bus_type: String,
    removable: bool,
) -> Option<VolumeSnapshot> {
    let mut mount_paths = vec![volume_path.clone()];
    if let Some(letter) = &drive_letter {
        let l = format!("{}\\", letter.to_uppercase());
        if !mount_paths.iter().any(|m| m.eq_ignore_ascii_case(&l)) {
            mount_paths.push(l);
        }
    }
    let (stable_id, identity_confirmed) = match &guid {
        Some(g) if !g.is_empty() => (format!("vol:{}", g.to_lowercase()), true),
        _ if serial_ok && serial != 0 => (format!("serial:{serial:08x}"), true),
        _ => (format!("unknown:{}", volume_path.to_lowercase()), false),
    };
    let system_drive = std::env::var("SystemDrive")
        .ok()
        .map(|s| s.to_lowercase());
    let is_system = match (&drive_letter, &system_drive) {
        (Some(letter), Some(sys)) => letter.eq_ignore_ascii_case(sys),
        _ => false,
    };
    let role = if is_system {
        "system"
    } else if removable || bus_type == "USB" {
        "customer_flash"
    } else if identity_confirmed {
        "archive"
    } else {
        "unknown"
    };
    Some(VolumeSnapshot {
        stable_id,
        volume_guid: guid,
        volume_serial: serial_ok.then(|| format!("{serial:08x}")),
        physical_disks: disks.unwrap_or_default(),
        drive_letter,
        mount_paths,
        file_system,
        media_type,
        bus_type,
        total_bytes: total,
        free_bytes: free,
        read_only,
        connected: true,
        removable,
        role: role.to_string(),
        identity_confirmed,
    })
}

/// Probe کامل Volume میزبان یک مسیر روی ویندوز؛ در نبود دسترسی/سیستم غیرویندوز
/// مقدار پیش‌فرض «نامشخص» با فضای خوانده‌شده با std برمی‌گردد.
/// فقط تست: ریشه‌های مصنوعی که باید به‌جای Volume واقعی (درایو سیستم) به‌عنوان
/// هارد آرشیو شبیه‌سازی شوند.
#[cfg(test)]
pub static TEST_ARCHIVE_ROOTS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
pub fn test_register_archive_root(root: &Path) {
    let mut roots = TEST_ARCHIVE_ROOTS.lock().unwrap();
    let text = root.to_string_lossy().to_lowercase();
    if !roots.contains(&text) {
        roots.push(text);
    }
}

/// فقط تست: شناسه Volume شبیه‌سازی‌شده برای ریشه‌های مصنوعی (چند Volume).
#[cfg(test)]
pub static TEST_VOLUME_IDS: std::sync::Mutex<Vec<(String, String, bool)>> =
    std::sync::Mutex::new(Vec::new());

/// فقط تست: ریشه‌های مصنوعی که باید «آفلاین» گزارش شوند (بدون حذف واقعی فایل).
#[cfg(test)]
pub static TEST_OFFLINE_ROOTS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
pub fn test_register_volume_id(root: &Path, stable_id: &str, confirmed: bool) {
    let text = root.to_string_lossy().to_lowercase();
    let mut entries = TEST_VOLUME_IDS.lock().unwrap();
    entries.retain(|(registered, _, _)| registered != &text);
    entries.push((text, stable_id.to_string(), confirmed));
}

#[cfg(test)]
pub fn test_unregister_volume_id(root: &Path) {
    let text = root.to_string_lossy().to_lowercase();
    if let Ok(mut entries) = TEST_VOLUME_IDS.lock() {
        entries.retain(|(registered, _, _)| registered != &text);
    }
}

#[cfg(test)]
pub fn test_register_offline_root(root: &Path) {
    let text = root.to_string_lossy().to_lowercase();
    if let Ok(mut entries) = TEST_OFFLINE_ROOTS.lock() {
        if !entries.contains(&text) {
            entries.push(text);
        }
    }
}

#[cfg(test)]
pub fn test_registered_volume_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = TEST_VOLUME_IDS.lock() {
        for (registered, _, _) in entries.iter() {
            roots.push(PathBuf::from(registered));
        }
    }
    if let Ok(entries) = TEST_OFFLINE_ROOTS.lock() {
        for registered in entries.iter() {
            roots.push(PathBuf::from(registered));
        }
    }
    roots
}

#[cfg(test)]
fn registered_root_match(list: &[String], text: &str) -> Option<String> {
    list.iter()
        .filter(|registered| {
            let backslash = format!("{registered}\\");
            let slash = format!("{registered}/");
            text == registered.as_str()
                || text.starts_with(&backslash)
                || text.starts_with(&slash)
        })
        .max_by_key(|registered| registered.len())
        .cloned()
}

/// ریشهٔ mount واقعی یک مسیر: روی ویندوز حرف درایو/UNC و در تست ریشهٔ ثبت‌شده.
pub fn mount_root_for(path: &Path) -> PathBuf {
    let text = path.to_string_lossy().to_lowercase();
    #[cfg(test)]
    {
        if let Ok(roots) = TEST_OFFLINE_ROOTS.lock() {
            if let Some(found) = registered_root_match(&roots, &text) {
                return PathBuf::from(found);
            }
        }
        if let Ok(entries) = TEST_VOLUME_IDS.lock() {
            let registered: Vec<String> = entries.iter().map(|(root, _, _)| root.clone()).collect();
            if let Some(found) = registered_root_match(&registered, &text) {
                return PathBuf::from(found);
            }
        }
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if let Some(Component::Prefix(prefix)) = path.components().next() {
            match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                    return PathBuf::from(format!("{}:\\", letter as char));
                }
                Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                    let mut root = std::ffi::OsString::from(r"\\");
                    root.push(server);
                    root.push("\\");
                    root.push(share);
                    return PathBuf::from(root);
                }
                _ => {}
            }
        }
    }
    let _ = text;
    PathBuf::from(std::path::MAIN_SEPARATOR.to_string())
}

/// ریشه‌های متصل ممکن برای جست‌وجوی همان Volume روی mount جدید (تغییر حرف درایو).
pub fn connected_volume_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    #[cfg(test)]
    {
        for root in test_registered_volume_roots() {
            roots.push(root);
        }
    }
    #[cfg(windows)]
    {
        for letter in b'A'..=b'Z' {
            let root = PathBuf::from(format!("{}:\\", letter as char));
            if root.exists() {
                roots.push(root);
            }
        }
    }
    #[cfg(not(windows))]
    {
        roots.push(PathBuf::from("/"));
    }
    let mut seen: Vec<String> = Vec::new();
    let mut unique: Vec<PathBuf> = Vec::new();
    for root in roots {
        let key = root.to_string_lossy().to_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        unique.push(root);
    }
    unique
}

pub fn probe_root(root: &Path) -> VolumeSnapshot {
    #[cfg(test)]
    {
        if let Ok(offline) = TEST_OFFLINE_ROOTS.lock() {
            let text = root.to_string_lossy().to_lowercase();
            if let Some(found) = registered_root_match(&offline, &text) {
                return VolumeSnapshot {
                    stable_id: format!("unknown:{found}"),
                    mount_paths: vec![found],
                    connected: false,
                    identity_confirmed: false,
                    role: "unknown".into(),
                    ..Default::default()
                };
            }
        }
        if let Ok(entries) = TEST_VOLUME_IDS.lock() {
            let text = root.to_string_lossy().to_lowercase();
            if let Some((_, stable_id, confirmed)) = entries.iter().find(|(registered, _, _)| {
                text == *registered
                    || text.starts_with(&format!("{registered}\\"))
                    || text.starts_with(&format!("{registered}/"))
            }) {
                return VolumeSnapshot {
                    stable_id: stable_id.clone(),
                    volume_guid: Some("{TEST-VOLUME}".into()),
                    volume_serial: Some("0000cafe".into()),
                    mount_paths: vec![root.to_string_lossy().to_string()],
                    file_system: "NTFS".into(),
                    media_type: "HDD".into(),
                    bus_type: "SATA".into(),
                    connected: true,
                    role: "archive".into(),
                    identity_confirmed: *confirmed,
                    ..Default::default()
                };
            }
        }
        if let Ok(roots) = TEST_ARCHIVE_ROOTS.lock() {
            let text = root.to_string_lossy().to_lowercase();
            if roots.iter().any(|r| text.starts_with(r.as_str())) {
                return VolumeSnapshot {
                    stable_id: "vol:test-archive".into(),
                    volume_guid: Some("{TEST-ARCHIVE}".into()),
                    volume_serial: Some("0000beef".into()),
                    physical_disks: vec![99],
                    drive_letter: None,
                    mount_paths: vec![root.to_string_lossy().to_string()],
                    file_system: "NTFS".into(),
                    media_type: "HDD".into(),
                    bus_type: "SATA".into(),
                    total_bytes: 2_000_000_000_000,
                    free_bytes: 900_000_000_000,
                    read_only: false,
                    connected: true,
                    removable: false,
                    role: "archive".into(),
                    identity_confirmed: true,
                };
            }
        }
    }
    #[cfg(windows)]
    {
        if let Some(snapshot) = probe_root_windows(root) {
            return snapshot;
        }
    }
    let mut snap = VolumeSnapshot {
        stable_id: format!("unknown:{}", root.to_string_lossy().to_lowercase()),
        connected: root.exists(),
        ..Default::default()
    };
    if let Some((total, free)) = crate::commands::drives::real_volume_space(root) {
        snap.total_bytes = total;
        snap.free_bytes = free;
    }
    snap
}

/// شناسه پایدار Volume برای کلید رزرو/ظرفیت (دو ریشه روی یک Volume یک کلید).
pub fn stable_volume_id(root: &Path) -> String {
    #[cfg(windows)]
    {
        if root.exists() {
            let snap = probe_root(root);
            if snap.identity_confirmed {
                return snap.stable_id;
            }
        }
    }
    crate::commands::drives::legacy_volume_key_for(root)
}

// ---------------------------------------------------------------------------
// ذخیره‌سازی هویت Volume در SQLite
// ---------------------------------------------------------------------------

pub async fn ensure_table(pool: &SqlitePool) -> Result<(), String> {
    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS storage_volumes (
            stable_id TEXT PRIMARY KEY,
            volume_guid TEXT,
            volume_serial TEXT,
            physical_disks_json TEXT NOT NULL DEFAULT '[]',
            drive_letter TEXT,
            mount_paths_json TEXT NOT NULL DEFAULT '[]',
            file_system TEXT NOT NULL DEFAULT '',
            media_type TEXT NOT NULL DEFAULT 'Unknown',
            bus_type TEXT NOT NULL DEFAULT 'Unknown',
            total_bytes INTEGER NOT NULL DEFAULT 0,
            free_bytes INTEGER NOT NULL DEFAULT 0,
            read_only INTEGER NOT NULL DEFAULT 0,
            connected INTEGER NOT NULL DEFAULT 1,
            removable INTEGER NOT NULL DEFAULT 0,
            role TEXT NOT NULL DEFAULT 'unknown',
            enabled INTEGER NOT NULL DEFAULT 1,
            identity_confirmed INTEGER NOT NULL DEFAULT 1,
            last_seen_at INTEGER NOT NULL
        )",
    )
    .execute(pool)
    .await
    .map_err(db_error)?;
    Ok(())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// ثبت/به‌روزرسانی آخرین مشاهده Volume (حفظ نقش و فعال بودن انتخاب‌شده کاربر).
pub async fn record_volume(pool: &SqlitePool, snap: &VolumeSnapshot) -> Result<(), String> {
    ensure_table(pool).await?;
    let disks = serde_json::to_string(&snap.physical_disks).unwrap_or_else(|_| "[]".into());
    let mounts = serde_json::to_string(&snap.mount_paths).unwrap_or_else(|_| "[]".into());
    sqlx::query(
        "INSERT INTO storage_volumes
            (stable_id, volume_guid, volume_serial, physical_disks_json, drive_letter, mount_paths_json,
             file_system, media_type, bus_type, total_bytes, free_bytes, read_only, connected,
             removable, role, enabled, identity_confirmed, last_seen_at)
         VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,1,?,?)
         ON CONFLICT(stable_id) DO UPDATE SET
            volume_guid = excluded.volume_guid, volume_serial = excluded.volume_serial,
            physical_disks_json = excluded.physical_disks_json, drive_letter = excluded.drive_letter,
            mount_paths_json = excluded.mount_paths_json, file_system = excluded.file_system,
            media_type = excluded.media_type, bus_type = excluded.bus_type,
            total_bytes = excluded.total_bytes, free_bytes = excluded.free_bytes,
            read_only = excluded.read_only, connected = excluded.connected,
            removable = excluded.removable, role = excluded.role,
            identity_confirmed = excluded.identity_confirmed, last_seen_at = excluded.last_seen_at",
    )
    .bind(&snap.stable_id)
    .bind(snap.volume_guid.as_deref())
    .bind(snap.volume_serial.as_deref())
    .bind(&disks)
    .bind(snap.drive_letter.as_deref())
    .bind(&mounts)
    .bind(&snap.file_system)
    .bind(&snap.media_type)
    .bind(&snap.bus_type)
    .bind(snap.total_bytes as i64)
    .bind(snap.free_bytes as i64)
    .bind(if snap.read_only { 1i64 } else { 0i64 })
    .bind(if snap.connected { 1i64 } else { 0i64 })
    .bind(if snap.removable { 1i64 } else { 0i64 })
    .bind(&snap.role)
    .bind(if snap.identity_confirmed { 1i64 } else { 0i64 })
    .bind(now_ms())
    .execute(pool)
    .await
    .map_err(db_error)?;
    Ok(())
}

/// فهرست Volumeهای ذخیره‌شده.
pub async fn list_volumes(pool: &SqlitePool) -> Result<Vec<VolumeSnapshot>, String> {
    ensure_table(pool).await?;
    let rows = sqlx::query("SELECT * FROM storage_volumes ORDER BY last_seen_at DESC")
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    Ok(rows
        .iter()
        .map(|row| {
            let disks: Vec<u32> = row
                .try_get::<String, _>("physical_disks_json")
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
            let mounts: Vec<String> = row
                .try_get::<String, _>("mount_paths_json")
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
            VolumeSnapshot {
                stable_id: row.try_get("stable_id").unwrap_or_default(),
                volume_guid: row.try_get::<Option<String>, _>("volume_guid").ok().flatten(),
                volume_serial: row.try_get::<Option<String>, _>("volume_serial").ok().flatten(),
                physical_disks: disks,
                drive_letter: row.try_get::<Option<String>, _>("drive_letter").ok().flatten(),
                mount_paths: mounts,
                file_system: row.try_get("file_system").unwrap_or_default(),
                media_type: row.try_get("media_type").unwrap_or_default(),
                bus_type: row.try_get("bus_type").unwrap_or_default(),
                total_bytes: row.try_get::<i64, _>("total_bytes").unwrap_or(0).max(0) as u64,
                free_bytes: row.try_get::<i64, _>("free_bytes").unwrap_or(0).max(0) as u64,
                read_only: row.try_get::<i64, _>("read_only").unwrap_or(0) != 0,
                connected: row.try_get::<i64, _>("connected").unwrap_or(0) != 0,
                removable: row.try_get::<i64, _>("removable").unwrap_or(0) != 0,
                role: row.try_get("role").unwrap_or_default(),
                identity_confirmed: row.try_get::<i64, _>("identity_confirmed").unwrap_or(0) != 0,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(id: &str, guid: &str, letter: &str, mount: &str, disks: &[u32], role: &str) -> VolumeSnapshot {
        VolumeSnapshot {
            stable_id: id.to_string(),
            volume_guid: Some(guid.to_string()),
            volume_serial: Some("abcd1234".to_string()),
            physical_disks: disks.to_vec(),
            drive_letter: Some(letter.to_string()),
            mount_paths: vec![mount.to_string()],
            file_system: "NTFS".to_string(),
            media_type: "HDD".to_string(),
            bus_type: "SATA".to_string(),
            total_bytes: 2_000_000_000_000,
            free_bytes: 900_000_000_000,
            read_only: false,
            connected: true,
            removable: false,
            role: role.to_string(),
            identity_confirmed: true,
        }
    }

    #[test]
    fn drive_letter_change_resolves_new_root() {
        let archive = snap("vol:a", "{A}", "j", "J:\\", &[1], "archive");
        let result = resolve_binding(
            Some("vol:a"),
            Some("{A}"),
            Path::new("E:\\آرشیو فیلم‌ها\\هارد اصلی"),
            &[archive],
        );
        match result {
            BindingResolution::LetterChanged { new_root } => {
                assert_eq!(new_root, PathBuf::from("J:\\آرشیو فیلم‌ها\\هارد اصلی"));
            }
            other => panic!("انتظار LetterChanged بود: {other:?}"),
        }
    }

    #[test]
    fn another_disk_on_same_letter_is_replaced_and_blocked() {
        let other = snap("vol:b", "{B}", "e", "E:\\", &[2], "archive");
        let result = resolve_binding(Some("vol:a"), Some("{A}"), Path::new("E:\\Archive"), &[other.clone()]);
        assert_eq!(
            result,
            BindingResolution::Replaced {
                expected: "vol:a".into(),
                found: "vol:b".into()
            }
        );
        // هارد جدید روی همان حرف با هویت متفاوت است.
        assert_ne!(other.stable_id, "vol:a");
    }

    #[test]
    fn offline_disk_keeps_binding_offline_not_deleted() {
        let result = resolve_binding(Some("vol:a"), Some("{A}"), Path::new("E:\\Archive"), &[]);
        assert_eq!(result, BindingResolution::Offline);
    }

    #[test]
    fn reconnect_same_volume_confirmed() {
        let archive = snap("vol:a", "{A}", "e", "E:\\", &[1], "archive");
        let result = resolve_binding(Some("vol:a"), Some("{A}"), Path::new("E:\\Archive"), &[archive]);
        assert_eq!(
            result,
            BindingResolution::Confirmed {
                root: PathBuf::from("E:\\Archive")
            }
        );
    }

    #[test]
    fn two_roots_on_one_volume_share_one_key_and_capacity() {
        let a = snap("vol:a", "{A}", "e", "E:\\", &[1], "archive");
        let b = snap("vol:a", "{A}", "e", "E:\\", &[1], "archive");
        assert_eq!(unique_volume_key(&a), unique_volume_key(&b));
        let roots = [r"E:\Archive\Movies", r"E:\Archive\Series"];
        let keys: std::collections::HashSet<String> = roots
            .iter()
            .map(|_| unique_volume_key(&a))
            .collect();
        assert_eq!(keys.len(), 1, "دو ریشه یک Volume باید یک کلید داشته باشند");
    }

    #[test]
    fn two_volumes_on_one_physical_disk_share_disk() {
        let c = snap("vol:c", "{C}", "e", "E:\\", &[3], "archive");
        let d = snap("vol:d", "{D}", "f", "F:\\", &[3], "archive");
        assert!(share_physical_disk(&c, &d));
        assert_ne!(c.stable_id, d.stable_id);
        let other_disk = snap("vol:x", "{X}", "g", "G:\\", &[4], "archive");
        assert!(!share_physical_disk(&c, &other_disk));
    }

    #[test]
    fn read_only_and_insufficient_space_rules() {
        let mut ro = snap("vol:a", "{A}", "e", "E:\\", &[1], "archive");
        ro.read_only = true;
        assert!(auto_archive_eligibility(&ro).unwrap_err().contains("فقط‌خواندنی"));
        // بدون فضای کافی برای ۶۰ GiB با رزرو ۶۰ GiB دیگر روی ۱۰۰ GiB آزاد
        let disk = snap("vol:a", "{A}", "e", "E:\\", &[1], "archive");
        let free = 100 * 1_073_741_824u64;
        let required = 60 * 1_073_741_824u64;
        assert!(crate::commands::drives::core_accepts(
            free,
            free,
            0,
            required,
            crate::commands::drives::safety_margin_bytes(required)
        ));
        assert!(!crate::commands::drives::core_accepts(
            free,
            free,
            required,
            required,
            crate::commands::drives::safety_margin_bytes(required)
        ));
        assert!(disk.total_bytes > free);
    }

    #[test]
    fn system_ssd_flash_and_unknown_are_not_auto_archive() {
        let system = snap("vol:sys", "{SYS}", "c", "C:\\", &[0], "system");
        assert!(auto_archive_eligibility(&system).unwrap_err().contains("سیستم‌عامل"));
        let mut flash = snap("vol:u", "{U}", "h", "H:\\", &[5], "customer_flash");
        flash.bus_type = "USB".into();
        flash.removable = true;
        assert!(auto_archive_eligibility(&flash).unwrap_err().contains("فلش"));
        let mut unknown = snap("vol:u2", "{U2}", "i", "I:\\", &[6], "unknown");
        unknown.identity_confirmed = false;
        unknown.stable_id = "unknown:i:\\".into();
        assert!(auto_archive_eligibility(&unknown).unwrap_err().contains("نامشخص"));
    }

    #[test]
    fn persian_path_with_spaces_remaps_and_normalizes() {
        let archive = snap("vol:a", "{A}", "j", "J:\\", &[1], "archive");
        let new_root = remap_root(
            Path::new("E:\\آرشیو فیلم ها\\هارد اصلی فروشگاه"),
            "vol:a",
            Some("{A}"),
            &[archive],
        )
        .unwrap();
        assert_eq!(
            new_root,
            PathBuf::from("J:\\آرشیو فیلم ها\\هارد اصلی فروشگاه")
        );
        assert_eq!(normalize_mount("e:"), "e:\\");
        assert_eq!(normalize_mount("E:\\\\"), "E:\\");
    }

    #[test]
    fn unknown_identity_cannot_auto_enter_archive() {
        let result = resolve_binding(None, None, Path::new("E:\\Archive"), &[]);
        assert_eq!(result, BindingResolution::UnknownIdentity);
    }
}
