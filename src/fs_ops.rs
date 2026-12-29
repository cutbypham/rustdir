use chrono::{DateTime, Local};
use std::collections::VecDeque;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    CdRom,
    RamDisk,
    Unknown,
}

impl DriveKind {
    pub fn icon(self) -> &'static str {
        match self {
            DriveKind::Fixed => "💾",
            DriveKind::Removable => "🔌",
            DriveKind::Network => "🌐",
            DriveKind::CdRom => "💿",
            DriveKind::RamDisk => "⚡",
            DriveKind::Unknown => "💽",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DriveInfo {
    pub letter: char,
    pub root: PathBuf,
    pub label: String,
    pub volume_name: String,
    pub kind: DriveKind,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudSyncStatus {
    None,
    Synced,
    Syncing,
    CloudOnly,
}

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub name: String,
    pub name_lower: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_hidden: bool,
    pub size: u64,
    pub size_str: String,
    pub created: Option<DateTime<Local>>,
    pub modified: Option<DateTime<Local>>,
    pub modified_str: String,
    pub extension: String,
    pub sync_status: CloudSyncStatus,
}

fn format_modified(modified: Option<DateTime<Local>>) -> String {
    let Some(m) = modified else {
        return "—".to_string();
    };
    use chrono::{Datelike, Timelike};
    let (is_pm, hour12) = m.hour12();
    let ampm = if is_pm { "PM" } else { "AM" };
    format!(
        "{:04}-{:02}-{:02}  {:02}:{:02} {}",
        m.year(),
        m.month(),
        m.day(),
        hour12,
        m.minute(),
        ampm
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Size,
    Modified,
    Created,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    Asc,
    Desc,
}

impl SortOrder {
    pub fn toggle(self) -> Self {
        match self {
            SortOrder::Asc => SortOrder::Desc,
            SortOrder::Desc => SortOrder::Asc,
        }
    }
}

pub fn format_drive_free_total_gb(free_bytes: u64, total_bytes: u64) -> String {
    let fmt_num = |n: u64| -> String {
        let s = n.to_string();
        let mut out = String::with_capacity(s.len() + 2);
        for (i, ch) in s.chars().rev().enumerate() {
            if i > 0 && i % 3 == 0 {
                out.push(',');
            }
            out.push(ch);
        }
        out.chars().rev().collect()
    };
    let free_gb = (free_bytes as f64 / 1_000_000_000.0).round() as u64;
    let total_gb = (total_bytes as f64 / 1_000_000_000.0).round() as u64;
    format!("{} / {} GB", fmt_num(free_gb), fmt_num(total_gb))
}

pub fn format_drive_free_gb(bytes: u64) -> String {
    if bytes < 1_000_000_000 {
        let mb = (bytes as f64 / 1_000_000.0).round() as u64;
        return format!("{mb} MB");
    }
    let gb = (bytes as f64 / 1_000_000_000.0).round() as u64;
    let s = gb.to_string();
    let mut out = String::with_capacity(s.len() + 2);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    let formatted: String = out.chars().rev().collect();
    format!("{formatted} GB")
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut size = bytes as f64;
    let mut unit_idx = 0;
    while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }
    format!("{size:.1} {}", UNITS[unit_idx])
}

#[cfg(windows)]
pub fn drives_bitmask() -> u32 {
    unsafe { windows::Win32::Storage::FileSystem::GetLogicalDrives() }
}

#[cfg(not(windows))]
pub fn drives_bitmask() -> u32 {
    0
}

#[cfg(windows)]
pub fn list_drives() -> Vec<DriveInfo> {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    };

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;
    const DRIVE_CDROM: u32 = 5;
    const DRIVE_RAMDISK: u32 = 6;

    let mut drives = Vec::new();
    let mask = unsafe { GetLogicalDrives() };

    for i in 0..26 {
        if (mask & (1 << i)) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root_str = format!("{letter}:\\");
        let root = PathBuf::from(&root_str);
        let wide_root: Vec<u16> = OsString::from(&root_str)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let kind = match unsafe { GetDriveTypeW(PCWSTR(wide_root.as_ptr())) } {
            DRIVE_REMOVABLE => DriveKind::Removable,
            DRIVE_FIXED => DriveKind::Fixed,
            DRIVE_REMOTE => DriveKind::Network,
            DRIVE_CDROM => DriveKind::CdRom,
            DRIVE_RAMDISK => DriveKind::RamDisk,
            _ => DriveKind::Unknown,
        };

        let mut vol_name = [0u16; 260];
        let ok = unsafe {
            GetVolumeInformationW(
                PCWSTR(wide_root.as_ptr()),
                Some(&mut vol_name),
                None,
                None,
                None,
                None,
            )
            .is_ok()
        };

        let (volume_name, label) = if ok {
            let len = vol_name.iter().position(|&c| c == 0).unwrap_or(0);
            let name = OsString::from_wide(&vol_name[..len])
                .to_string_lossy()
                .trim()
                .to_string();
            if name.is_empty() {
                (String::new(), format!("Local Disk ({letter}:)"))
            } else {
                (name.clone(), format!("{name} ({letter}:)"))
            }
        } else {
            (String::new(), format!("Drive ({letter}:)"))
        };

        let mut free_bytes: u64 = 0;
        let mut total_bytes: u64 = 0;
        unsafe {
            let _ = GetDiskFreeSpaceExW(
                PCWSTR(wide_root.as_ptr()),
                None,
                Some(&mut total_bytes),
                Some(&mut free_bytes),
            );
        }

        drives.push(DriveInfo {
            letter,
            root,
            label,
            volume_name,
            kind,
            free_bytes,
            total_bytes,
        });
    }

    drives
}

#[cfg(not(windows))]
pub fn list_drives() -> Vec<DriveInfo> {
    vec![DriveInfo {
        letter: '/',
        root: PathBuf::from("/"),
        label: "Root (/)".to_string(),
        volume_name: String::new(),
        kind: DriveKind::Fixed,
        free_bytes: 0,
        total_bytes: 0,
    }]
}

#[cfg(windows)]
mod win_find {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_ATTRIBUTE_SYSTEM, FIND_FIRST_EX_LARGE_FETCH, FindClose, FindExInfoBasic,
        FindExSearchNameMatch, FindFirstFileExW, FindNextFileW, WIN32_FIND_DATAW,
    };

    pub struct RawEntry {
        pub name: String,
        pub attrs: u32,
        pub size: u64,
        pub created: Option<SystemTime>,
        pub modified: Option<SystemTime>,
    }

    impl RawEntry {
        #[inline]
        pub fn is_dir(&self) -> bool {
            (self.attrs & FILE_ATTRIBUTE_DIRECTORY.0) != 0
        }

        #[inline]
        pub fn is_reparse_point(&self) -> bool {
            (self.attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0
        }

        #[inline]
        pub fn is_hidden(&self) -> bool {
            (self.attrs & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0)) != 0
                || self.name.starts_with('.')
        }
    }

    #[inline]
    pub fn filetime_to_system_time(ft: FILETIME) -> Option<SystemTime> {
        const WINDOWS_TICK: u64 = 10_000_000;
        const SEC_TO_UNIX_EPOCH: u64 = 11_644_473_600;
        const EPOCH_OFFSET_TICKS: u64 = SEC_TO_UNIX_EPOCH * WINDOWS_TICK;
        let ticks = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
        if ticks < EPOCH_OFFSET_TICKS {
            return None;
        }
        let rel = ticks - EPOCH_OFFSET_TICKS;
        let secs = rel / WINDOWS_TICK;
        let nanos = ((rel % WINDOWS_TICK) * 100) as u32;
        Some(UNIX_EPOCH + Duration::new(secs, nanos))
    }

    fn make_pattern(dir: &Path) -> Vec<u16> {
        let mut s = OsString::from(dir.as_os_str());
        let raw = dir.as_os_str().encode_wide().collect::<Vec<u16>>();
        if !raw.ends_with(&[b'\\' as u16]) && !raw.ends_with(&[b'/' as u16]) {
            s.push("\\");
        }
        s.push("*");
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn for_each_entry(dir: &Path, mut f: impl FnMut(RawEntry) -> bool) -> Result<(), String> {
        let pattern = make_pattern(dir);
        let mut data = WIN32_FIND_DATAW::default();
        let handle = unsafe {
            FindFirstFileExW(
                PCWSTR(pattern.as_ptr()),
                FindExInfoBasic,
                (&mut data as *mut WIN32_FIND_DATAW).cast(),
                FindExSearchNameMatch,
                None,
                FIND_FIRST_EX_LARGE_FETCH,
            )
        }
        .map_err(|e| format!("Cannot open {}: {e}", dir.display()))?;

        loop {
            let name_len = data
                .cFileName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(data.cFileName.len());
            let name_slice = &data.cFileName[..name_len];
            let is_dot = name_slice == [b'.' as u16]
                || name_slice == [b'.' as u16, b'.' as u16];
            if !is_dot {
                let name = OsString::from_wide(name_slice)
                    .to_string_lossy()
                    .into_owned();
                let size = ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);
                let entry = RawEntry {
                    name,
                    attrs: data.dwFileAttributes,
                    size,
                    created: filetime_to_system_time(data.ftCreationTime),
                    modified: filetime_to_system_time(data.ftLastWriteTime),
                };
                if !f(entry) {
                    break;
                }
            }
            if unsafe { FindNextFileW(handle, &mut data) }.is_err() {
                break;
            }
        }
        let _ = unsafe { FindClose(handle) };
        Ok(())
    }
}

#[cfg(windows)]
pub fn compute_dir_size(root: &Path) -> u64 {
    let mut total: u64 = 0;
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let _ = win_find::for_each_entry(&dir, |entry| {
            // Skip symlinks/junctions to avoid cycles and double-counting on Windows
            if entry.is_reparse_point() {
                return true;
            }
            if entry.is_dir() {
                stack.push(dir.join(&entry.name));
            } else {
                total = total.saturating_add(entry.size);
            }
            true
        });
    }
    total
}

#[cfg(not(windows))]
pub fn compute_dir_size(root: &Path) -> u64 {
    let mut total: u64 = 0;
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(read_dir) = fs::read_dir(&dir) else {
            continue;
        };
        for item in read_dir.flatten() {
            let Ok(ft) = item.file_type() else {
                continue;
            };
            // Skip symlinks/junctions to avoid cycles and double-counting
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(item.path());
            } else if ft.is_file() {
                if let Ok(meta) = item.metadata() {
                    total = total.saturating_add(meta.len());
                }
            }
        }
    }
    total
}

#[cfg(test)]
pub fn search_dir_recursive(
    root: &Path,
    show_hidden: bool,
    query: &str,
    max_results: usize,
) -> Vec<FileEntry> {
    search_dir_recursive_cancel(root, show_hidden, query, max_results, || false)
}

pub fn search_dir_recursive_cancel<F: Fn() -> bool>(
    root: &Path,
    show_hidden: bool,
    query: &str,
    max_results: usize,
    is_cancelled: F,
) -> Vec<FileEntry> {
    let pq = PreparedQuery::new(query);
    if pq.is_empty() {
        return Vec::new();
    }

    const MAX_VISITED: usize = 25_000;
    let mut queue = VecDeque::new();
    queue.push_back(root.to_path_buf());

    let mut visited = 0usize;
    struct Candidate {
        score: i32,
        is_dir: bool,
        is_hidden: bool,
        display_name: String,
        display_name_lower: String,
        path: PathBuf,
        size: u64,
        attrs: u32,
        created: Option<std::time::SystemTime>,
        modified: Option<std::time::SystemTime>,
        order: usize,
    }
    let mut matched: Vec<Candidate> = Vec::new();

    #[cfg(windows)]
    {
        while let Some(dir) = queue.pop_front() {
            if visited >= MAX_VISITED || is_cancelled() {
                break;
            }
            let is_root = dir == root;
            let _ = win_find::for_each_entry(&dir, |entry| {
                visited += 1;
                if (visited & 63) == 0 && is_cancelled() {
                    return false;
                }
                if visited >= MAX_VISITED {
                    return false;
                }
                let is_hidden = entry.is_hidden();
                if !show_hidden && is_hidden {
                    return true;
                }
                let is_dir = entry.is_dir();
                let entry_path = dir.join(&entry.name);
                if is_dir && !entry.is_reparse_point() {
                    queue.push_back(entry_path.clone());
                }

                let fn_score = pq.score_str(&entry.name).map(|s| s + 40);
                let (score, display_name) = if let Some(s) = fn_score {
                    let dn = if is_root {
                        entry.name
                    } else {
                        entry_path
                            .strip_prefix(root)
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or(entry.name)
                    };
                    (Some(s), dn)
                } else if is_root {
                    (None, String::new())
                } else {
                    let dn = entry_path
                        .strip_prefix(root)
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or(entry.name);
                    let s = pq.score_str(&dn);
                    (s, dn)
                };

                if let Some(s) = score {
                    let display_name_lower = display_name.to_lowercase();
                    matched.push(Candidate {
                        score: s,
                        is_dir,
                        is_hidden,
                        display_name,
                        display_name_lower,
                        path: entry_path,
                        size: if is_dir { 0 } else { entry.size },
                        attrs: entry.attrs,
                        created: entry.created,
                        modified: entry.modified,
                        order: visited,
                    });
                }
                true
            });
        }
    }

    #[cfg(not(windows))]
    {
        while let Some(dir) = queue.pop_front() {
            if visited >= MAX_VISITED || is_cancelled() {
                break;
            }
            let Ok(read_dir) = fs::read_dir(&dir) else {
                continue;
            };
            let is_root = dir == root;
            for item in read_dir.flatten() {
                visited += 1;
                if (visited & 63) == 0 && is_cancelled() {
                    return Vec::new();
                }
                if visited >= MAX_VISITED {
                    break;
                }
                let Ok(ft) = item.file_type() else {
                    continue;
                };
                let is_symlink = ft.is_symlink();
                let is_dir = ft.is_dir();
                let file_name = item.file_name().to_string_lossy().to_string();
                if !show_hidden && file_name.starts_with('.') {
                    continue;
                }

                let entry_path = item.path();
                if is_dir && !is_symlink {
                    queue.push_back(entry_path.clone());
                }

                let fn_score = pq.score_str(&file_name).map(|s| s + 40);
                let (score, display_name) = if let Some(s) = fn_score {
                    let dn = if is_root {
                        file_name
                    } else {
                        entry_path
                            .strip_prefix(root)
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or(file_name)
                    };
                    (Some(s), dn)
                } else if is_root {
                    (None, String::new())
                } else {
                    let dn = entry_path
                        .strip_prefix(root)
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or(file_name);
                    let s = pq.score_str(&dn);
                    (s, dn)
                };

                if let Some(s) = score {
                    let display_name_lower = display_name.to_lowercase();
                    let metadata = item.metadata().ok();
                    let (size, modified, created) = match metadata {
                        Some(m) => (
                            if is_dir { 0 } else { m.len() },
                            m.modified().ok(),
                            m.created().ok(),
                        ),
                        None => (0, None, None),
                    };
                    matched.push(Candidate {
                        score: s,
                        is_dir,
                        is_hidden: false,
                        display_name,
                        display_name_lower,
                        path: entry_path,
                        size,
                        attrs: 0,
                        created,
                        modified,
                        order: visited,
                    });
                }
            }
        }
    }

    if is_cancelled() {
        return Vec::new();
    }

    let compare_candidates = |a: &Candidate, b: &Candidate| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.is_dir.cmp(&a.is_dir))
            .then_with(|| a.display_name_lower.cmp(&b.display_name_lower))
            // Preserve the old stable-sort order when all visible sort keys tie.
            .then_with(|| a.order.cmp(&b.order))
    };
    if matched.len() > max_results {
        // Partition around the result limit so large searches only sort the
        // matches that will actually be shown.
        matched.select_nth_unstable_by(max_results, compare_candidates);
        matched.truncate(max_results);
    }
    matched.sort_unstable_by(compare_candidates);

    let root_is_gdrive = is_google_drive_path(root);
    let mut results = Vec::with_capacity(matched.len());
    for c in matched {
        let size_str = if c.is_dir {
            String::new()
        } else {
            format_size(c.size)
        };
        let modified = c.modified.map(DateTime::<Local>::from);
        let created = c.created.map(DateTime::<Local>::from);
        let modified_str = format_modified(modified);
        let extension = if c.is_dir {
            String::new()
        } else {
            c.path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase()
        };
        let is_gdrive = root_is_gdrive || is_google_drive_path(&c.path);
        let sync_status =
            detect_cloud_sync_attrs(is_gdrive, &extension, c.attrs, c.modified, c.created);
        results.push(FileEntry {
            name: c.display_name,
            name_lower: c.display_name_lower,
            path: c.path,
            is_dir: c.is_dir,
            is_hidden: c.is_hidden,
            size: c.size,
            size_str,
            created,
            modified,
            modified_str,
            extension,
            sync_status,
        });
    }
    results
}



pub fn is_google_drive_path(path: &Path) -> bool {
    let path_str = path.to_string_lossy().to_lowercase();
    path_str.contains("google drive")
        || path_str.contains("goog_drive")
        || path_str.contains("google_drive")
        || path_str.contains("gdrive")
        || path_str.contains("\\my drive")
        || path_str.contains("\\shared drives")
}

fn is_gdrive_entry_name(name_lower: &str) -> bool {
    name_lower.contains("google drive")
        || name_lower.contains("goog_drive")
        || name_lower.contains("google_drive")
        || name_lower.contains("gdrive")
        || name_lower.starts_with("my drive")
        || name_lower.starts_with("shared drives")
}

#[cfg(windows)]
fn detect_cloud_sync_attrs(
    is_gdrive: bool,
    ext_lower: &str,
    attrs: u32,
    modified: Option<std::time::SystemTime>,
    created: Option<std::time::SystemTime>,
) -> CloudSyncStatus {
    const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
    const FILE_ATTRIBUTE_PINNED: u32 = 0x0008_0000;
    const FILE_ATTRIBUTE_UNPINNED: u32 = 0x0010_0000;
    const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
    const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

    if !is_gdrive {
        return CloudSyncStatus::None;
    }

    if matches!(
        ext_lower,
        "gdoc" | "gsheet" | "gslides" | "gdraw" | "gmap"
    ) {
        return CloudSyncStatus::CloudOnly;
    }

    if (attrs
        & (FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_OFFLINE))
        != 0
    {
        return CloudSyncStatus::CloudOnly;
    }
    if (attrs & FILE_ATTRIBUTE_PINNED) != 0 {
        return CloudSyncStatus::Synced;
    }

    if (attrs & FILE_ATTRIBUTE_UNPINNED) == 0 {
        let recent = |t: Option<std::time::SystemTime>| {
            t.and_then(|st| st.elapsed().ok())
                .is_some_and(|d| d < std::time::Duration::from_secs(5))
        };
        if recent(modified) || recent(created) {
            return CloudSyncStatus::Syncing;
        }
        return CloudSyncStatus::Synced;
    }
    CloudSyncStatus::None
}

#[cfg(not(windows))]
fn detect_cloud_sync_attrs(
    _is_gdrive: bool,
    _ext_lower: &str,
    _attrs: u32,
    _modified: Option<std::time::SystemTime>,
    _created: Option<std::time::SystemTime>,
) -> CloudSyncStatus {
    CloudSyncStatus::None
}

#[cfg(not(windows))]
fn is_hidden_entry(file_name: &str, _metadata: &fs::Metadata) -> bool {
    file_name.starts_with('.')
}

pub struct PreparedQuery {
    trimmed_lower: String,
    trimmed_char_len: usize,
    chars: Vec<char>,
    ascii_bytes: Vec<u8>,
    is_ascii: bool,
}

impl PreparedQuery {
    pub fn new(query: &str) -> Self {
        let trimmed_lower = query.trim().to_lowercase();
        let trimmed_char_len = trimmed_lower.chars().count();
        let chars: Vec<char> = trimmed_lower.chars().filter(|c| !c.is_whitespace()).collect();
        let is_ascii = trimmed_lower.is_ascii() && chars.iter().all(|c| c.is_ascii());
        let ascii_bytes = if is_ascii {
            chars.iter().map(|&c| c as u8).collect()
        } else {
            Vec::new()
        };
        Self {
            trimmed_lower,
            trimmed_char_len,
            chars,
            ascii_bytes,
            is_ascii,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    pub fn score_lower(&self, c_lower: &str) -> Option<i32> {
        if self.chars.is_empty() {
            return Some(0);
        }

        if let Some(byte_idx) = c_lower.find(&self.trimmed_lower) {
            let mut score = 60 + (self.trimmed_char_len as i32 * 25);
            if byte_idx == 0 {
                score += 20;
            } else if let Some(prev) = c_lower[..byte_idx].chars().next_back() {
                if matches!(prev, ' ' | '_' | '-' | '.' | '\\' | '/') {
                    score += 15;
                }
            }
            return Some(score);
        }

        if self.is_ascii && c_lower.is_ascii() {
            let bytes = c_lower.as_bytes();
            let qb = &self.ascii_bytes;
            let mut qi = 0usize;
            let mut score: i32 = 0;
            let mut prev_match_idx: Option<usize> = None;
            for (ci, &b) in bytes.iter().enumerate() {
                if b == qb[qi] {
                    score += 10;
                    if prev_match_idx == Some(ci.wrapping_sub(1)) && ci > 0 {
                        score += 15;
                    }
                    if ci == 0 || matches!(bytes[ci - 1], b' ' | b'_' | b'-' | b'.' | b'\\' | b'/') {
                        score += 12;
                    }
                    prev_match_idx = Some(ci);
                    qi += 1;
                    if qi == qb.len() {
                        return Some(score);
                    }
                }
            }
            return None;
        }

        let mut qi = 0usize;
        let mut score: i32 = 0;
        let mut prev_match_idx: Option<usize> = None;
        let mut prev_ch = '\0';
        for (ci, ch) in c_lower.chars().enumerate() {
            if ch == self.chars[qi] {
                score += 10;
                if let Some(prev) = prev_match_idx {
                    if ci == prev + 1 {
                        score += 15;
                    }
                }
                if ci == 0 || matches!(prev_ch, ' ' | '_' | '-' | '.' | '\\' | '/') {
                    score += 12;
                }
                prev_match_idx = Some(ci);
                qi += 1;
                if qi == self.chars.len() {
                    return Some(score);
                }
            }
            prev_ch = ch;
        }
        None
    }

    pub fn score_str(&self, candidate: &str) -> Option<i32> {
        if self.chars.is_empty() {
            return Some(0);
        }
        if candidate.len() <= 128 && candidate.is_ascii() {
            let mut buf = [0u8; 128];
            let src = candidate.as_bytes();
            for (dst, &b) in buf[..src.len()].iter_mut().zip(src.iter()) {
                *dst = b.to_ascii_lowercase();
            }
            let lower = std::str::from_utf8(&buf[..src.len()]).unwrap_or("");
            self.score_lower(lower)
        } else {
            let lower = candidate.to_lowercase();
            self.score_lower(&lower)
        }
    }
}

pub fn fuzzy_match_indices(query: &str, candidate: &str) -> Option<(i32, Vec<usize>)> {
    let q_trimmed = query.trim().to_lowercase();
    let q_trimmed_chars: Vec<char> = q_trimmed.chars().collect();
    let q_chars: Vec<char> = q_trimmed_chars
        .iter()
        .copied()
        .filter(|c| !c.is_whitespace())
        .collect();
    if q_chars.is_empty() {
        return Some((0, Vec::new()));
    }

    // Lowercase character-by-character so returned indices always align 1:1 with `candidate.chars()`.
    let c_chars: Vec<char> = candidate
        .chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect();

    // Prefer contiguous substring match so whole words (e.g. "exe") highlight together.
    if q_trimmed_chars.len() <= c_chars.len() {
        if let Some(char_start) = c_chars
            .windows(q_trimmed_chars.len())
            .position(|w| w == q_trimmed_chars.as_slice())
        {
            let len = q_trimmed_chars.len();
            let indices: Vec<usize> = (char_start..char_start + len).collect();
            let mut score = 60 + (len as i32 * 25);
            if char_start == 0 {
                score += 20;
            } else if matches!(c_chars[char_start - 1], ' ' | '_' | '-' | '.' | '\\' | '/') {
                score += 15;
            }
            return Some((score, indices));
        }
    }

    let mut qi = 0;
    let mut score: i32 = 0;
    let mut prev_match_idx: Option<usize> = None;
    let mut indices = Vec::with_capacity(q_chars.len());
    let mut prev_ch = '\0';

    for (ci, &ch) in c_chars.iter().enumerate() {
        if ch == q_chars[qi] {
            score += 10;
            if let Some(prev) = prev_match_idx {
                if ci == prev + 1 {
                    score += 15;
                }
            }
            if ci == 0 || matches!(prev_ch, ' ' | '_' | '-' | '.' | '\\' | '/') {
                score += 12;
            }
            prev_match_idx = Some(ci);
            indices.push(ci);
            qi += 1;
            if qi == q_chars.len() {
                return Some((score, indices));
            }
        }
        prev_ch = ch;
    }

    None
}

#[cfg(test)]
pub fn fuzzy_match(query: &str, candidate: &str) -> Option<i32> {
    PreparedQuery::new(query).score_str(candidate)
}

#[cfg(windows)]
pub fn read_dir_entries(
    path: &Path,
    show_hidden: bool,
    filter: &str,
    sort_by: SortBy,
    sort_order: SortOrder,
) -> Result<Vec<FileEntry>, String> {
    let pq = PreparedQuery::new(filter);
    let has_filter = !pq.is_empty();
    let parent_is_gdrive = is_google_drive_path(path);
    let mut scored_entries: Vec<(i32, FileEntry)> = Vec::new();

    win_find::for_each_entry(path, |raw| {
        if !show_hidden && raw.is_hidden() {
            return true;
        }
        let name = raw.name;
        let name_lower = name.to_lowercase();
        let score = if has_filter {
            match pq.score_lower(&name_lower) {
                Some(s) => s,
                None => return true,
            }
        } else {
            0
        };

        let is_hidden = (raw.attrs & 0x6) != 0 || name.starts_with('.');
        let is_dir = (raw.attrs & 0x10) != 0;
        let entry_path = path.join(&name);
        let size = if is_dir { 0 } else { raw.size };
        let size_str = if is_dir {
            String::new()
        } else {
            format_size(size)
        };
        let modified = raw.modified.map(DateTime::<Local>::from);
        let created = raw.created.map(DateTime::<Local>::from);
        let modified_str = format_modified(modified);
        let extension = if is_dir {
            String::new()
        } else {
            entry_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase()
        };
        let is_gdrive = parent_is_gdrive || is_gdrive_entry_name(&name_lower);
        let sync_status =
            detect_cloud_sync_attrs(is_gdrive, &extension, raw.attrs, raw.modified, raw.created);
        scored_entries.push((
            score,
            FileEntry {
                name,
                name_lower,
                path: entry_path,
                is_dir,
                is_hidden,
                size,
                size_str,
                created,
                modified,
                modified_str,
                extension,
                sync_status,
            },
        ));
        true
    })?;

    scored_entries.sort_by(|(sa, a), (sb, b)| {
        compare_entries(a, b, *sa, *sb, has_filter, sort_by, sort_order, None)
    });

    Ok(scored_entries.into_iter().map(|(_, e)| e).collect())
}

#[cfg(not(windows))]
pub fn read_dir_entries(
    path: &Path,
    show_hidden: bool,
    filter: &str,
    sort_by: SortBy,
    sort_order: SortOrder,
) -> Result<Vec<FileEntry>, String> {
    let read_dir = fs::read_dir(path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    let pq = PreparedQuery::new(filter);
    let has_filter = !pq.is_empty();
    let parent_is_gdrive = is_google_drive_path(path);
    let mut scored_entries: Vec<(i32, FileEntry)> = Vec::new();

    for item in read_dir.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        let name_lower = name.to_lowercase();
        let score = if has_filter {
            match pq.score_lower(&name_lower) {
                Some(s) => s,
                None => continue,
            }
        } else {
            0
        };

        let metadata = match item.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };

        let is_hidden = is_hidden_entry(&name, &metadata);
        if !show_hidden && is_hidden {
            continue;
        }

        let entry_path = item.path();
        let is_dir = metadata.is_dir();
        let size = if is_dir { 0 } else { metadata.len() };
        let size_str = if is_dir {
            String::new()
        } else {
            format_size(size)
        };
        let mod_sys = metadata.modified().ok();
        let cre_sys = metadata.created().ok();
        let modified = mod_sys.map(DateTime::<Local>::from);
        let created = cre_sys.map(DateTime::<Local>::from);
        let modified_str = format_modified(modified);
        let extension = if is_dir {
            String::new()
        } else {
            entry_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase()
        };
        let is_gdrive = parent_is_gdrive || is_gdrive_entry_name(&name_lower);
        let sync_status = detect_cloud_sync_attrs(is_gdrive, &extension, 0, mod_sys, cre_sys);
        scored_entries.push((
            score,
            FileEntry {
                name,
                name_lower,
                path: entry_path,
                is_dir,
                is_hidden,
                size,
                size_str,
                created,
                modified,
                modified_str,
                extension,
                sync_status,
            },
        ));
    }

    scored_entries.sort_by(|(sa, a), (sb, b)| {
        compare_entries(a, b, *sa, *sb, has_filter, sort_by, sort_order, None)
    });

    Ok(scored_entries.into_iter().map(|(_, e)| e).collect())
}

#[allow(clippy::too_many_arguments)]
fn compare_entries(
    a: &FileEntry,
    b: &FileEntry,
    score_a: i32,
    score_b: i32,
    has_filter: bool,
    sort_by: SortBy,
    sort_order: SortOrder,
    folder_sizes: Option<&std::collections::HashMap<PathBuf, u64>>,
) -> std::cmp::Ordering {
    // Folders always come first
    match b.is_dir.cmp(&a.is_dir) {
        std::cmp::Ordering::Equal => {}
        other => return other,
    }
    if has_filter {
        match score_b.cmp(&score_a) {
            std::cmp::Ordering::Equal => {}
            other => return other,
        }
    }
    let entry_size = |e: &FileEntry| -> u64 {
        if e.is_dir {
            folder_sizes
                .and_then(|m| m.get(&e.path).copied())
                .unwrap_or(e.size)
        } else {
            e.size
        }
    };
    let ord = match sort_by {
        SortBy::Name => a.name_lower.cmp(&b.name_lower),
        SortBy::Size => entry_size(a).cmp(&entry_size(b)),
        SortBy::Modified => a.modified.cmp(&b.modified),
        SortBy::Created => a.created.cmp(&b.created),
    };
    let ord = match sort_order {
        SortOrder::Asc => ord,
        SortOrder::Desc => ord.reverse(),
    };
    ord.then_with(|| a.name_lower.cmp(&b.name_lower))
}

/// Sorts `entries` in-place using the active filter, sort column/order,
/// optional cached `folder_sizes`, and `favorites` (favorited items first).
pub fn sort_entries(
    entries: &mut Vec<FileEntry>,
    filter: &str,
    sort_by: SortBy,
    sort_order: SortOrder,
    folder_sizes: Option<&std::collections::HashMap<PathBuf, u64>>,
    favorites: &std::collections::HashSet<PathBuf>,
) {
    let pq = PreparedQuery::new(filter);
    let has_filter = !pq.is_empty();
    if has_filter {
        let mut scored: Vec<(i32, FileEntry)> = entries
            .drain(..)
            .map(|e| {
                let s = pq.score_lower(&e.name_lower).unwrap_or(0);
                (s, e)
            })
            .collect();
        scored.sort_by(|(sa, a), (sb, b)| {
            compare_entries(a, b, *sa, *sb, true, sort_by, sort_order, folder_sizes)
        });
        entries.extend(scored.into_iter().map(|(_, e)| e));
    } else {
        entries.sort_by(|a, b| {
            compare_entries(a, b, 0, 0, false, sort_by, sort_order, folder_sizes)
        });
    }
    sort_entries_by_favorites(entries, favorites);
}

/// Stable-sorts `entries` so that favorited items always appear at the very top
/// (above all non-favorited folders and files), regardless of the active sort.
pub fn sort_entries_by_favorites(
    entries: &mut [FileEntry],
    favorites: &std::collections::HashSet<PathBuf>,
) {
    if favorites.is_empty() {
        return;
    }
    entries.sort_by_key(|e| !favorites.contains(&e.path));
}



pub fn path_breadcrumbs(path: &Path) -> Vec<(String, PathBuf)> {
    let mut crumbs = Vec::new();
    let mut acc = PathBuf::new();

    for comp in path.components() {
        match comp {
            Component::Prefix(prefix) => {
                acc.push(prefix.as_os_str());
            }
            Component::RootDir => {
                acc.push(comp.as_os_str());
                let label = acc.to_string_lossy().to_string();
                crumbs.push((label, acc.clone()));
            }
            Component::Normal(part) => {
                acc.push(part);
                crumbs.push((part.to_string_lossy().to_string(), acc.clone()));
            }
            _ => {}
        }
    }

    if crumbs.is_empty() {
        crumbs.push((path.to_string_lossy().to_string(), path.to_path_buf()));
    }
    crumbs
}

fn unique_dest_path(dest_dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dest_dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }

    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);
    let ext = path.extension().and_then(|e| e.to_str());

    for idx in 1..1000 {
        let new_name = match (idx, ext) {
            (1, Some(e)) => format!("{stem} - Copy.{e}"),
            (1, None) => format!("{stem} - Copy"),
            (n, Some(e)) => format!("{stem} - Copy ({n}).{e}"),
            (n, None) => format!("{stem} - Copy ({n})"),
        };
        let next = dest_dir.join(new_name);
        if !next.exists() {
            return next;
        }
    }
    dest_dir.join(format!("{file_name}_copy"))
}

fn transfer_items_impl(
    sources: &[PathBuf],
    dest_dir: &Path,
    is_move: bool,
    silent: bool,
) -> Result<usize, String> {
    let same_folder_copy = !is_move
        && sources
            .iter()
            .all(|s| s.parent() == Some(dest_dir));
    #[cfg(windows)]
    {
        win_trash::shell_transfer_items(sources, dest_dir, is_move, same_folder_copy, silent)
    }
    #[cfg(not(windows))]
    {
        let _ = (sources, dest_dir, is_move, same_folder_copy, silent);
        Err("File Explorer copy/move is only supported on Windows".to_string())
    }
}

pub fn copy_items(sources: &[PathBuf], dest_dir: &Path) -> Result<usize, String> {
    transfer_items_impl(sources, dest_dir, false, false)
}

pub fn move_items(sources: &[PathBuf], dest_dir: &Path) -> Result<usize, String> {
    transfer_items_impl(sources, dest_dir, true, false)
}

#[cfg(windows)]
pub fn cache_current_ui_hwnd() {
    win_trash::cache_current_ui_hwnd();
}

#[cfg(not(windows))]
pub fn cache_current_ui_hwnd() {}

pub fn rename_item(path: &Path, new_name: &str) -> Result<PathBuf, String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() || trimmed.contains(['\\', '/']) {
        return Err("Invalid file or folder name".to_string());
    }
    let parent = path
        .parent()
        .ok_or_else(|| "Cannot rename root path".to_string())?;
    let target = parent.join(trimmed);
    if target == path {
        return Ok(target);
    }
    let is_case_only_rename = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|orig| orig.to_lowercase() == trimmed.to_lowercase());
    if !is_case_only_rename && target.exists() {
        return Err(format!("'{}' already exists", trimmed));
    }
    fs::rename(path, &target).map_err(|e| format!("Rename failed: {e}"))?;
    Ok(target)
}

#[cfg(windows)]
mod win_trash {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Path, PathBuf, Prefix};
    use std::sync::atomic::Ordering;

    use windows::core::{HRESULT, PCWSTR};
    use windows::Win32::Foundation::{ERROR_CANCELLED, E_ACCESSDENIED, HWND, RPC_E_CHANGED_MODE};
    use windows::Win32::System::Com::{
        BIND_OPTS, BIND_OPTS3, CLSCTX_ALL, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
        COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoGetObject, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    use windows::Win32::UI::Shell::{
        COPYENGINE_E_ACCESS_DENIED_DEST, COPYENGINE_E_ACCESS_DENIED_SRC, COPYENGINE_E_CANCELLED,
        COPYENGINE_E_REQUIRES_ELEVATION, COPYENGINE_E_USER_CANCELLED, FOFX_EARLYFAILURE,
        FOFX_RECYCLEONDELETE, FOFX_SHOWELEVATIONPROMPT, FOF_ALLOWUNDO, FOF_NOCONFIRMATION,
        FOF_NOCONFIRMMKDIR, FOF_NOERRORUI, FOF_RENAMEONCOLLISION, FOF_SILENT, FOF_WANTNUKEWARNING,
        FileOperation, IFileOperation, IShellItem, SHCreateItemFromParsingName,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    struct ComInitGuard {
        should_uninit: bool,
    }

    impl ComInitGuard {
        fn new() -> Result<Self, String> {
            let hr = unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
            };
            if hr.is_ok() {
                Ok(Self {
                    should_uninit: true,
                })
            } else if hr == RPC_E_CHANGED_MODE {
                Ok(Self {
                    should_uninit: false,
                })
            } else {
                Err(format!(
                    "Failed to initialize COM: {}",
                    windows::core::Error::from(hr).message()
                ))
            }
        }
    }

    impl Drop for ComInitGuard {
        fn drop(&mut self) {
            if self.should_uninit {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn current_ui_hwnd() -> HWND {
        let ui_tid = unsafe { GetCurrentThreadId() };
        let same_thread = |h: HWND| {
            !h.0.is_null() && unsafe { GetWindowThreadProcessId(h, None) } == ui_tid
        };
        let active = unsafe { GetActiveWindow() };
        if same_thread(active) {
            super::LAST_UI_HWND.store(active.0 as isize, Ordering::Relaxed);
            return active;
        }
        let fg = unsafe { GetForegroundWindow() };
        if same_thread(fg) {
            super::LAST_UI_HWND.store(fg.0 as isize, Ordering::Relaxed);
            return fg;
        }
        let cached = super::LAST_UI_HWND.load(Ordering::Relaxed);
        if cached == 0 {
            HWND(std::ptr::null_mut())
        } else {
            HWND(cached as *mut core::ffi::c_void)
        }
    }

    pub(super) fn to_shell_parsing_wide(path: &Path) -> Result<Vec<u16>, String> {
        if path.as_os_str().is_empty() {
            return Err("Empty path".to_string());
        }
        let target = if path.is_relative() {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        } else {
            path.to_path_buf()
        };
        let normalized = target
            .parent()
            .and_then(|parent| {
                parent.canonicalize().ok().map(|cp| match target.file_name() {
                    Some(name) => cp.join(name),
                    None => cp,
                })
            })
            .unwrap_or(target);

        let mut components = normalized.components();
        let mut out = OsString::new();
        let mut needs_separator = false;
        match components.next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::VerbatimDisk(letter) => out.push(format!("{}:", letter as char)),
                Prefix::VerbatimUNC(host, share_name) => {
                    out.push(r"\\");
                    out.push(host);
                    out.push(r"\");
                    out.push(share_name);
                }
                _ => out.push(prefix.as_os_str()),
            },
            Some(component) => {
                out.push(component.as_os_str());
                needs_separator = true;
            }
            None => {}
        }
        for component in components {
            match component {
                Component::RootDir => {
                    out.push(r"\");
                    needs_separator = false;
                }
                component => {
                    if needs_separator {
                        out.push(r"\");
                    }
                    out.push(component.as_os_str());
                    needs_separator = true;
                }
            }
        }
        Ok(out
            .encode_wide()
            .chain(std::iter::once(0))
            .collect())
    }

    pub(super) fn is_cancelled_hresult(hr: HRESULT) -> bool {
        hr == HRESULT::from_win32(ERROR_CANCELLED.0)
            || hr == COPYENGINE_E_USER_CANCELLED
            || hr == COPYENGINE_E_CANCELLED
    }

    pub(super) fn is_trash_elevation_error(err: &trash::Error, any_target_exists: bool) -> bool {
        match err {
            trash::Error::Os { code, .. } => {
                let hr = HRESULT(*code);
                matches!(
                    hr,
                    COPYENGINE_E_ACCESS_DENIED_SRC
                        | COPYENGINE_E_ACCESS_DENIED_DEST
                        | COPYENGINE_E_REQUIRES_ELEVATION
                        | E_ACCESSDENIED
                )
            }
            trash::Error::CouldNotAccess { .. } | trash::Error::CanonicalizePath { .. } => {
                any_target_exists
            }
            _ => false,
        }
    }

    pub(super) fn clean_trash_error(prefix: &str, err: &trash::Error) -> String {
        match err {
            trash::Error::Os { code, description } => {
                if is_cancelled_hresult(HRESULT(*code)) {
                    format!("{prefix} cancelled")
                } else {
                    let clean = description
                        .strip_prefix("windows error: ")
                        .unwrap_or(description);
                    format!("{prefix}: {clean}")
                }
            }
            trash::Error::TargetedRoot => {
                format!("{prefix}: cannot recycle a drive root")
            }
            trash::Error::CouldNotAccess { target } => {
                format!("{prefix}: cannot access {target}")
            }
            trash::Error::CanonicalizePath { original } => {
                format!("{prefix}: invalid or inaccessible path '{}'", original.display())
            }
            trash::Error::RestoreCollision { path, .. } => {
                format!("{prefix}: '{}' already exists", path.display())
            }
            trash::Error::RestoreTwins { path, .. } => {
                format!("{prefix}: multiple items share path '{}'", path.display())
            }
            trash::Error::ConvertOsString { .. } => {
                format!("{prefix}: path contains invalid characters")
            }
            trash::Error::Unknown { description } => {
                format!("{prefix}: {description}")
            }
        }
    }

    fn create_elevated_file_operation(
        hwnd: HWND,
        cancel_msg: &str,
        err_prefix: &str,
    ) -> Result<IFileOperation, String> {
        let mut bo = BIND_OPTS3::default();
        bo.Base.Base.cbStruct = std::mem::size_of::<BIND_OPTS3>() as u32;
        bo.Base.dwClassContext = CLSCTX_LOCAL_SERVER.0;
        bo.hwnd = hwnd;

        let pfo: IFileOperation = unsafe {
            CoGetObject(
                windows::core::w!("Elevation:Administrator!new:{3ad05575-8857-4850-9277-11b85bdb8e09}"),
                Some(&bo as *const BIND_OPTS3 as *const BIND_OPTS),
            )
        }
        .map_err(|e| {
            if is_cancelled_hresult(e.code()) {
                cancel_msg.to_string()
            } else {
                format!("{err_prefix}: {}", e.message())
            }
        })?;

        if !hwnd.0.is_null() {
            let _ = unsafe { pfo.SetOwnerWindow(hwnd) };
        }
        Ok(pfo)
    }

    pub(super) fn cache_current_ui_hwnd() {
        let _ = current_ui_hwnd();
    }

    pub(super) fn shell_transfer_items(
        sources: &[PathBuf],
        dest_dir: &Path,
        is_move: bool,
        same_folder_copy: bool,
        silent: bool,
    ) -> Result<usize, String> {
        let filtered: Vec<&PathBuf> = if is_move {
            sources
                .iter()
                .filter(|s| s.as_path() != dest_dir && s.parent() != Some(dest_dir))
                .collect()
        } else {
            sources.iter().collect()
        };
        if filtered.is_empty() {
            return Ok(0);
        }

        let _com = ComInitGuard::new()?;
        let hwnd = if silent {
            HWND(std::ptr::null_mut())
        } else {
            current_ui_hwnd()
        };
        let op_label = if is_move { "Move" } else { "Copy" };

        let pfo: IFileOperation = unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_ALL) }
            .map_err(|e| {
                format!(
                    "{op_label} failed to initialize File Explorer: {}",
                    e.message()
                )
            })?;

        if !hwnd.0.is_null() {
            let _ = unsafe { pfo.SetOwnerWindow(hwnd) };
        }

        let mut flags = FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR | FOFX_SHOWELEVATIONPROMPT;
        if same_folder_copy {
            flags |= FOF_RENAMEONCOLLISION;
        }
        if silent {
            flags |= FOF_SILENT | FOF_NOCONFIRMATION | FOF_NOERRORUI;
        }

        unsafe {
            pfo.SetOperationFlags(flags)
                .map_err(|e| format!("{op_label} failed: {}", e.message()))?;

            let dest_wide = to_shell_parsing_wide(dest_dir)?;
            let dest_shi: IShellItem =
                SHCreateItemFromParsingName(PCWSTR(dest_wide.as_ptr()), None).map_err(|e| {
                    format!(
                        "Failed to access destination '{}': {}",
                        dest_dir.display(),
                        e.message()
                    )
                })?;

            for src in &filtered {
                let src_wide = to_shell_parsing_wide(src)?;
                let src_shi: IShellItem =
                    SHCreateItemFromParsingName(PCWSTR(src_wide.as_ptr()), None).map_err(|e| {
                        format!("Failed to access '{}': {}", src.display(), e.message())
                    })?;
                if is_move {
                    pfo.MoveItem(&src_shi, &dest_shi, PCWSTR::null(), None)
                } else {
                    pfo.CopyItem(&src_shi, &dest_shi, PCWSTR::null(), None)
                }
                .map_err(|e| format!("Failed to queue '{}': {}", src.display(), e.message()))?;
            }

            pfo.PerformOperations().map_err(|e| {
                if is_cancelled_hresult(e.code()) {
                    format!("{op_label} cancelled")
                } else {
                    format!("{op_label} failed: {}", e.message())
                }
            })?;
        }

        let aborted = unsafe { pfo.GetAnyOperationsAborted() }
            .map(|b| b.as_bool())
            .unwrap_or(false);
        if aborted {
            return Err(format!("{op_label} cancelled"));
        }

        Ok(filtered.len())
    }

    pub(super) fn trash_items_elevated(paths: &[PathBuf]) -> Result<(), String> {
        let remaining: Vec<&PathBuf> = paths
            .iter()
            .filter(|p| p.symlink_metadata().is_ok())
            .collect();
        if remaining.is_empty() {
            return Ok(());
        }

        let _com = ComInitGuard::new()?;
        let hwnd = current_ui_hwnd();
        let pfo = create_elevated_file_operation(
            hwnd,
            "Move to Recycle Bin cancelled",
            "Failed to move to Recycle Bin",
        )?;

        unsafe {
            pfo.SetOperationFlags(
                FOF_ALLOWUNDO
                    | FOFX_RECYCLEONDELETE
                    | FOF_NOCONFIRMATION
                    | FOF_NOCONFIRMMKDIR
                    | FOF_WANTNUKEWARNING
                    | FOFX_SHOWELEVATIONPROMPT,
            )
            .map_err(|e| format!("Failed to move to Recycle Bin: {}", e.message()))?;

            for p in &remaining {
                let wide = to_shell_parsing_wide(p)?;
                let shi: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None)
                    .map_err(|e| format!("Failed to access '{}': {}", p.display(), e.message()))?;
                pfo.DeleteItem(&shi, None)
                    .map_err(|e| format!("Failed to queue '{}': {}", p.display(), e.message()))?;
            }

            pfo.PerformOperations().map_err(|e| {
                if is_cancelled_hresult(e.code()) {
                    "Move to Recycle Bin cancelled".to_string()
                } else {
                    format!("Failed to move to Recycle Bin: {}", e.message())
                }
            })?;
        }

        let aborted = unsafe { pfo.GetAnyOperationsAborted() }
            .map(|b| b.as_bool())
            .unwrap_or(false);
        let still_existing = remaining
            .iter()
            .copied()
            .find(|p| p.symlink_metadata().is_ok());

        if aborted && still_existing.is_some() {
            return Err("Move to Recycle Bin cancelled".to_string());
        }
        if let Some(p) = still_existing {
            return Err(format!(
                "Failed to move '{}' to Recycle Bin (access denied or file in use)",
                p.display()
            ));
        }
        Ok(())
    }

    pub(super) fn restore_items_elevated(items: &[trash::TrashItem]) -> Result<(), String> {
        let remaining: Vec<&trash::TrashItem> = items
            .iter()
            .filter(|it| !it.original_path().exists())
            .collect();
        if remaining.is_empty() {
            return Ok(());
        }

        let _com = ComInitGuard::new()?;
        let hwnd = current_ui_hwnd();
        let pfo = create_elevated_file_operation(
            hwnd,
            "Restore from Recycle Bin cancelled",
            "Failed to restore from Recycle Bin",
        )?;

        unsafe {
            pfo.SetOperationFlags(
                FOF_NOCONFIRMATION | FOF_NOCONFIRMMKDIR | FOFX_EARLYFAILURE | FOFX_SHOWELEVATIONPROMPT,
            )
            .map_err(|e| format!("Failed to restore from Recycle Bin: {}", e.message()))?;

            for item in &remaining {
                let id_wide: Vec<u16> = item
                    .id
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                let trash_shi: IShellItem =
                    SHCreateItemFromParsingName(PCWSTR(id_wide.as_ptr()), None)
                        .map_err(|e| format!("Failed to read Recycle Bin item: {}", e.message()))?;
                let parent_wide = to_shell_parsing_wide(&item.original_parent)?;
                let parent_shi: IShellItem =
                    SHCreateItemFromParsingName(PCWSTR(parent_wide.as_ptr()), None).map_err(
                        |e| {
                            format!(
                                "Failed to access destination '{}': {}",
                                item.original_parent.display(),
                                e.message()
                            )
                        },
                    )?;
                let name_wide: Vec<u16> = item
                    .name
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                pfo.MoveItem(&trash_shi, &parent_shi, PCWSTR(name_wide.as_ptr()), None)
                    .map_err(|e| {
                        format!(
                            "Failed to queue restore for '{}': {}",
                            item.original_path().display(),
                            e.message()
                        )
                    })?;
            }

            pfo.PerformOperations().map_err(|e| {
                if is_cancelled_hresult(e.code()) {
                    "Restore from Recycle Bin cancelled".to_string()
                } else {
                    format!("Failed to restore from Recycle Bin: {}", e.message())
                }
            })?;
        }

        let aborted = unsafe { pfo.GetAnyOperationsAborted() }
            .map(|b| b.as_bool())
            .unwrap_or(false);
        let missing = remaining
            .iter()
            .copied()
            .find(|it| !it.original_path().exists());

        if aborted && missing.is_some() {
            return Err("Restore from Recycle Bin cancelled".to_string());
        }
        if let Some(it) = missing {
            return Err(format!(
                "Failed to restore '{}' from Recycle Bin",
                it.original_path().display()
            ));
        }
        Ok(())
    }
}

pub fn trash_items(paths: &[PathBuf]) -> Result<usize, String> {
    if paths.is_empty() {
        return Ok(0);
    }
    let count = paths.len();
    match trash::delete_all(paths) {
        Ok(()) => Ok(count),
        Err(e) => {
            #[cfg(windows)]
            {
                let any_exists = paths.iter().any(|p| p.symlink_metadata().is_ok());
                if win_trash::is_trash_elevation_error(&e, any_exists) {
                    win_trash::trash_items_elevated(paths)?;
                    return Ok(count);
                }
                Err(win_trash::clean_trash_error(
                    "Failed to move to Recycle Bin",
                    &e,
                ))
            }
            #[cfg(not(windows))]
            {
                Err(format!("Failed to move to Recycle Bin: {e}"))
            }
        }
    }
}

#[cfg(windows)]
pub fn restore_from_trash(original_paths: &[PathBuf]) -> Result<usize, String> {
    if original_paths.is_empty() {
        return Ok(0);
    }
    let items = trash::os_limited::list()
        .map_err(|e| win_trash::clean_trash_error("Failed to read Recycle Bin", &e))?;
    let wanted: std::collections::HashSet<PathBuf> = original_paths.iter().cloned().collect();
    let mut to_restore = Vec::new();
    let mut seen = std::collections::HashSet::new();

    // Items are listed; pick the most recent match for each original path
    for item in items.into_iter().rev() {
        let orig = item.original_path();
        if wanted.contains(&orig) && seen.insert(orig) {
            to_restore.push(item);
        }
    }

    if to_restore.is_empty() {
        return Err("Item(s) not found in Recycle Bin".to_string());
    }
    let count = to_restore.len();
    match trash::os_limited::restore_all(to_restore.clone()) {
        Ok(()) => Ok(count),
        Err(e) => {
            if win_trash::is_trash_elevation_error(&e, true) {
                win_trash::restore_items_elevated(&to_restore)?;
                return Ok(count);
            }
            Err(win_trash::clean_trash_error(
                "Failed to restore from Recycle Bin",
                &e,
            ))
        }
    }
}

#[cfg(not(windows))]
pub fn restore_from_trash(_original_paths: &[PathBuf]) -> Result<usize, String> {
    Err("Undo Recycle Bin is only supported on Windows".to_string())
}

pub fn is_archive_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "zip" | "7z" | "tar" | "gz" | "tgz"
            )
        })
}

#[derive(Debug, Clone)]
pub struct TaskProgress {
    pub label: String,
    pub done: usize,
    pub total: usize,
    pub current_item: String,
}

fn count_entries_recursive(path: &Path) -> usize {
    if !path.is_dir() {
        return 1;
    }
    let mut count = 1;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            count += count_entries_recursive(&entry.path());
        }
    }
    count
}

fn find_7z_exe() -> Option<&'static Path> {
    static SEVEN_Z: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    SEVEN_Z
        .get_or_init(|| {
            let mut candidates: Vec<PathBuf> = Vec::new();
            #[cfg(windows)]
            {
                candidates.push(PathBuf::from(r"C:\Program Files\7-Zip\7z.exe"));
                candidates.push(PathBuf::from(r"C:\Program Files (x86)\7-Zip\7z.exe"));
                if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                    candidates.push(PathBuf::from(local).join("Programs").join("7-Zip").join("7z.exe"));
                }
            }
            if let Some(path_var) = std::env::var_os("PATH") {
                let exe_name = if cfg!(windows) { "7z.exe" } else { "7z" };
                for dir in std::env::split_paths(&path_var) {
                    candidates.push(dir.join(exe_name));
                }
            }
            candidates.into_iter().find(|p| p.is_file())
        })
        .as_deref()
}

fn run_7z_with_progress(
    mut cmd: std::process::Command,
    label: &str,
    total: usize,
    progress_tx: Option<&std::sync::mpsc::Sender<TaskProgress>>,
    fallback_err: &str,
) -> Result<(), String> {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to run 7-Zip: {e}"))?;

    let stderr_handle = child.stderr.take().map(|stderr| {
        std::thread::spawn(move || {
            let reader = BufReader::new(stderr);
            let mut lines = Vec::new();
            for line in reader.lines().map_while(Result::ok) {
                let trimmed = line.trim().to_string();
                if !trimmed.is_empty() {
                    if lines.len() >= 4 {
                        lines.remove(0);
                    }
                    lines.push(trimmed);
                }
            }
            lines
        })
    });

    let mut done = 0usize;
    let mut last_lines = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(item) = trimmed
                .strip_prefix("+ ")
                .or_else(|| trimmed.strip_prefix("- "))
            {
                done += 1;
                if let Some(tx) = progress_tx {
                    let _ = tx.send(TaskProgress {
                        label: label.to_string(),
                        done,
                        total: total.max(done),
                        current_item: item.to_string(),
                    });
                }
            } else {
                if last_lines.len() >= 4 {
                    last_lines.remove(0);
                }
                last_lines.push(trimmed.to_string());
            }
        }
    }

    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for 7-Zip: {e}"))?;
    let err_lines = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    if !status.success() {
        let err = if !err_lines.is_empty() {
            err_lines.join(" | ")
        } else {
            last_lines.join(" | ")
        };
        return Err(if err.is_empty() {
            fallback_err.to_string()
        } else {
            format!("{fallback_err}: {err}")
        });
    }
    Ok(())
}

#[cfg(test)]
pub fn compress_to_zip(sources: &[PathBuf]) -> Result<PathBuf, String> {
    compress_to_zip_with_progress(sources, None, None)
}

pub fn compress_to_zip_with_progress(
    sources: &[PathBuf],
    dest_dir: Option<&Path>,
    progress_tx: Option<&std::sync::mpsc::Sender<TaskProgress>>,
) -> Result<PathBuf, String> {
    let first = sources
        .first()
        .ok_or_else(|| "No items selected to compress".to_string())?;
    let parent = first
        .parent()
        .ok_or_else(|| "Cannot determine destination folder".to_string())?;

    let stem = if sources.len() == 1 {
        let s = if first.is_dir() {
            first.file_name()
        } else {
            first.file_stem()
        };
        s.and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Archive")
    } else {
        parent
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Archive")
    };

    let total: usize = if progress_tx.is_some() {
        sources.iter().map(|s| count_entries_recursive(s)).sum()
    } else {
        0
    };
    if let Some(tx) = progress_tx {
        let _ = tx.send(TaskProgress {
            label: "Zipping".to_string(),
            done: 0,
            total,
            current_item: format!("{stem}.zip"),
        });
    }

    let out_dir = dest_dir.unwrap_or(parent);
    let dest_zip = unique_dest_path(out_dir, &format!("{stem}.zip"));
    let seven_z = find_7z_exe()
        .ok_or_else(|| "7-Zip (7z.exe) was not found. Please install 7-Zip.".to_string())?;
    let mut cmd = std::process::Command::new(seven_z);
    cmd.args(["a", "-tzip", "-mx=0", "-y", "-mmt=on", "-bb1"])
        .arg(&dest_zip);
    for src in sources {
        cmd.arg(src);
    }
    run_7z_with_progress(cmd, "Zipping", total, progress_tx, "Failed to compress to ZIP")?;
    Ok(dest_zip)
}

pub fn create_shortcuts(sources: &[PathBuf], dest_dir: &Path) -> Result<Vec<PathBuf>, String> {
    if sources.is_empty() {
        return Err("No items selected".to_string());
    }
    let mut created = Vec::with_capacity(sources.len());

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::{Interface, PCWSTR};
        use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
        use windows::Win32::System::Com::{
            CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
            CoInitializeEx, CoUninitialize, IPersistFile,
        };
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        let should_uninit = if hr.is_ok() {
            true
        } else if hr == RPC_E_CHANGED_MODE {
            false
        } else {
            return Err(format!(
                "Failed to initialize COM: {}",
                windows::core::Error::from(hr).message()
            ));
        };

        let result = (|| -> Result<Vec<PathBuf>, String> {
            for src in sources {
                let stem = if src.is_dir() {
                    src.file_name()
                } else {
                    src.file_stem().or_else(|| src.file_name())
                }
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Shortcut");
                let lnk_path = unique_dest_path(dest_dir, &format!("{stem} - Shortcut.lnk"));

                let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_ALL) }
                    .map_err(|e| format!("Failed to create ShellLink: {}", e.message()))?;
                let target_wide: Vec<u16> = src
                    .as_os_str()
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                unsafe { link.SetPath(PCWSTR(target_wide.as_ptr())) }
                    .map_err(|e| format!("Failed to set shortcut target: {}", e.message()))?;

                if let Some(parent) = src.parent() {
                    let workdir_wide: Vec<u16> = parent
                        .as_os_str()
                        .encode_wide()
                        .chain(std::iter::once(0))
                        .collect();
                    let _ = unsafe { link.SetWorkingDirectory(PCWSTR(workdir_wide.as_ptr())) };
                }

                let persist: IPersistFile = link
                    .cast()
                    .map_err(|e| format!("Failed to query IPersistFile: {}", e.message()))?;
                let lnk_wide: Vec<u16> = lnk_path
                    .as_os_str()
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                unsafe { persist.Save(PCWSTR(lnk_wide.as_ptr()), true) }
                    .map_err(|e| format!("Failed to save shortcut '{}': {}", lnk_path.display(), e.message()))?;
                created.push(lnk_path);
            }
            Ok(created)
        })();

        if should_uninit {
            unsafe { CoUninitialize() };
        }
        result
    }
    #[cfg(not(windows))]
    {
        let _ = (dest_dir, &mut created);
        Err("Shortcuts (.lnk) are only supported on Windows".to_string())
    }
}

pub struct ExtractOutcome {
    pub dest_dir: PathBuf,
    pub created_paths: Vec<PathBuf>,
}

fn parse_7z_slt_entries(stdout: &[u8]) -> Vec<(String, bool)> {
    let mut entries = Vec::new();
    let mut cur_path: Option<String> = None;
    let mut cur_is_dir = false;
    let flush = |entries: &mut Vec<(String, bool)>, path: &mut Option<String>, is_dir: &mut bool| {
        if let Some(p) = path.take() {
            let trimmed = p.trim();
            if !trimmed.is_empty() {
                entries.push((trimmed.to_string(), *is_dir));
            }
        }
        *is_dir = false;
    };

    for raw_line in String::from_utf8_lossy(stdout).lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            flush(&mut entries, &mut cur_path, &mut cur_is_dir);
            continue;
        }
        if let Some(p) = line.strip_prefix("Path = ") {
            cur_path = Some(p.to_string());
        } else if line == "Folder = +" {
            cur_is_dir = true;
        } else if let Some(attrs) = line.strip_prefix("Attributes = ") {
            if attrs.starts_with('D') {
                cur_is_dir = true;
            }
        }
    }
    flush(&mut entries, &mut cur_path, &mut cur_is_dir);
    entries
}

fn list_archive_raw(archive: &Path) -> Vec<String> {
    let Some(seven_z) = find_7z_exe() else {
        return Vec::new();
    };
    let mut cmd = std::process::Command::new(seven_z);
    cmd.args(["l", "-slt", "-ba"]).arg(archive);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_7z_slt_entries(&out.stdout)
        .into_iter()
        .map(|(p, _)| p)
        .collect()
}

fn run_7z_extract(
    archive: &Path,
    dest_dir: &Path,
    total: usize,
    progress_tx: Option<&std::sync::mpsc::Sender<TaskProgress>>,
) -> Result<(), String> {
    let seven_z = find_7z_exe()
        .ok_or_else(|| "7-Zip (7z.exe) was not found. Please install 7-Zip.".to_string())?;
    let mut out_arg = std::ffi::OsString::from("-o");
    out_arg.push(dest_dir.as_os_str());
    let mut cmd = std::process::Command::new(seven_z);
    cmd.args(["x", "-y", "-bb1", "-aoa"])
        .arg(out_arg)
        .arg(archive);
    run_7z_with_progress(
        cmd,
        "Unzipping",
        total,
        progress_tx,
        "Failed to extract archive",
    )
}

pub fn find_extract_conflicts(archive: &Path, into_subfolder: bool) -> Result<Vec<String>, String> {
    let parent = archive
        .parent()
        .ok_or_else(|| "Cannot determine destination folder".to_string())?;
    if into_subfolder {
        let stem = archive
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Extracted");
        if parent.join(stem).exists() {
            return Ok(vec![stem.to_string()]);
        }
        return Ok(Vec::new());
    }

    let seven_z = find_7z_exe()
        .ok_or_else(|| "7-Zip (7z.exe) was not found. Please install 7-Zip.".to_string())?;
    let mut cmd = std::process::Command::new(seven_z);
    cmd.args(["l", "-slt", "-ba"]).arg(archive);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to inspect archive: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Failed to inspect archive".to_string()
        } else {
            err
        });
    }
    let raw_lines: Vec<String> = parse_7z_slt_entries(&out.stdout)
        .into_iter()
        .filter_map(|(p, is_dir)| if is_dir { None } else { Some(p) })
        .collect();

    let mut seen = std::collections::HashSet::new();
    let mut conflicts = Vec::new();
    for line in raw_lines {
        let trimmed = line
            .trim()
            .trim_start_matches("./")
            .trim_start_matches(".\\");
        if trimmed.is_empty() || trimmed.ends_with('/') || trimmed.ends_with('\\') {
            continue;
        }
        let normalized = trimmed.replace('\\', "/");
        if !seen.insert(normalized.clone()) {
            continue;
        }
        let rel = normalized.split('/').collect::<PathBuf>();
        if parent.join(&rel).exists() {
            conflicts.push(normalized);
        }
    }
    Ok(conflicts)
}

#[cfg(test)]
pub fn extract_archive(
    archive: &Path,
    into_subfolder: bool,
    replace: bool,
) -> Result<ExtractOutcome, String> {
    extract_archive_with_progress(archive, into_subfolder, replace, None)
}

pub fn extract_archive_with_progress(
    archive: &Path,
    into_subfolder: bool,
    replace: bool,
    progress_tx: Option<&std::sync::mpsc::Sender<TaskProgress>>,
) -> Result<ExtractOutcome, String> {
    let parent = archive
        .parent()
        .ok_or_else(|| "Cannot determine destination folder".to_string())?;
    let total = if progress_tx.is_some() {
        list_archive_raw(archive).len()
    } else {
        0
    };
    if let Some(tx) = progress_tx {
        let name = archive
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("archive")
            .to_string();
        let _ = tx.send(TaskProgress {
            label: "Unzipping".to_string(),
            done: 0,
            total,
            current_item: name,
        });
    }

    if into_subfolder {
        let stem = archive
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Extracted");
        let dest_dir = if replace {
            parent.join(stem)
        } else {
            unique_dest_path(parent, stem)
        };
        let existed = dest_dir.exists();
        fs::create_dir_all(&dest_dir)
            .map_err(|e| format!("Failed to create extraction folder: {e}"))?;
        run_7z_extract(archive, &dest_dir, total, progress_tx)?;
        let created_paths = if existed {
            Vec::new()
        } else {
            vec![dest_dir.clone()]
        };
        return Ok(ExtractOutcome {
            dest_dir,
            created_paths,
        });
    }

    if replace {
        let before: std::collections::HashSet<PathBuf> = fs::read_dir(parent)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        run_7z_extract(archive, parent, total, progress_tx)?;
        let created_paths = fs::read_dir(parent)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| !before.contains(p))
            .collect();
        return Ok(ExtractOutcome {
            dest_dir: parent.to_path_buf(),
            created_paths,
        });
    }

    // Keep Both for "Extract Here": extract to a temporary sibling folder, then move with unique names.
    let tmp_dir = unique_dest_path(parent, ".rustdir_extract_tmp");
    fs::create_dir_all(&tmp_dir)
        .map_err(|e| format!("Failed to create temporary extract folder: {e}"))?;
    if let Err(e) = run_7z_extract(archive, &tmp_dir, total, progress_tx) {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(e);
    }

    let extracted_items: Vec<PathBuf> = fs::read_dir(&tmp_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    let mut created_paths = Vec::new();
    for item in extracted_items {
        if let Some(name) = item.file_name().and_then(|n| n.to_str()) {
            let dst = unique_dest_path(parent, name);
            if let Err(e) = fs::rename(&item, &dst) {
                let _ = fs::remove_dir_all(&tmp_dir);
                return Err(format!("Failed to move extracted '{}': {e}", item.display()));
            }
            created_paths.push(dst);
        }
    }
    let _ = fs::remove_dir_all(&tmp_dir);

    Ok(ExtractOutcome {
        dest_dir: parent.to_path_buf(),
        created_paths,
    })
}

pub fn create_folder(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.contains(['\\', '/']) {
        return Err("Invalid folder name".to_string());
    }
    let target = parent.join(trimmed);
    if target.exists() {
        return Err(format!("Folder '{}' already exists", trimmed));
    }
    fs::create_dir(&target).map_err(|e| format!("Failed to create folder: {e}"))?;
    Ok(target)
}

pub fn create_file(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.contains(['\\', '/']) {
        return Err("Invalid file name".to_string());
    }
    let target = parent.join(trimmed);
    if target.exists() {
        return Err(format!("File '{}' already exists", trimmed));
    }
    fs::File::create(&target).map_err(|e| format!("Failed to create file: {e}"))?;
    Ok(target)
}

pub fn open_item(path: &Path) -> Result<(), String> {
    opener::open(path).map_err(|e| format!("Failed to open '{}': {e}", path.display()))
}

#[cfg(windows)]
pub fn invoke_shell_verb(path: &Path, verb_name: &str) {
    let target = path.to_path_buf();
    let verb = verb_name.to_string();

    std::thread::spawn(move || {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::{PCSTR, PCWSTR};
        use windows::Win32::Foundation::{HWND, RPC_E_CHANGED_MODE};
        use windows::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
            IBindCtx,
        };
        use windows::Win32::UI::Shell::{
            BHID_SFUIObject, CMINVOKECOMMANDINFO, IContextMenu, IShellItem,
            SHCreateItemFromParsingName,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            CreatePopupMenu, DestroyMenu, GetMenuItemCount, GetMenuItemID, GetMenuStringW,
            GetSubMenu, HMENU, MF_BYPOSITION, SW_SHOWNORMAL,
        };

        unsafe fn find_menu_cmd_id(hmenu: HMENU, target_verb: &str) -> Option<u32> {
            let count = unsafe { GetMenuItemCount(Some(hmenu)) };
            if count <= 0 {
                return None;
            }
            let mut buf = [0u16; 256];
            for pos in 0..count {
                let len = unsafe {
                    GetMenuStringW(hmenu, pos as u32, Some(&mut buf), MF_BYPOSITION)
                };
                if len > 0 {
                    let raw = String::from_utf16_lossy(&buf[..len as usize]);
                    let cleaned = raw.replace('&', "");
                    if cleaned.eq_ignore_ascii_case(target_verb) {
                        let id = unsafe { GetMenuItemID(hmenu, pos) };
                        if id != u32::MAX && id >= 1 {
                            return Some(id);
                        }
                    }
                }
                let sub = unsafe { GetSubMenu(hmenu, pos) };
                if !sub.0.is_null() {
                    if let Some(found) = unsafe { find_menu_cmd_id(sub, target_verb) } {
                        return Some(found);
                    }
                }
            }
            None
        }

        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        let should_uninit = if hr.is_ok() {
            true
        } else if hr == RPC_E_CHANGED_MODE {
            false
        } else {
            return;
        };

        let wide: Vec<u16> = target
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        if let Ok(item) =
            unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide.as_ptr()), None) }
        {
            if let Ok(ctx_menu) = unsafe {
                item.BindToHandler::<_, IContextMenu>(None::<&IBindCtx>, &BHID_SFUIObject)
            } {
                if let Ok(hmenu) = unsafe { CreatePopupMenu() } {
                    let q_hr = unsafe { ctx_menu.QueryContextMenu(hmenu, 0, 1, 0x7FFF, 0) };
                    if q_hr.is_ok() {
                        if let Some(cmd_id) = unsafe { find_menu_cmd_id(hmenu, &verb) } {
                            let ici = CMINVOKECOMMANDINFO {
                                cbSize: std::mem::size_of::<CMINVOKECOMMANDINFO>() as u32,
                                hwnd: HWND(std::ptr::null_mut()),
                                lpVerb: PCSTR((cmd_id - 1) as usize as *const u8),
                                nShow: SW_SHOWNORMAL.0,
                                ..Default::default()
                            };
                            let _ = unsafe { ctx_menu.InvokeCommand(&ici) };
                        }
                    }
                    let _ = unsafe { DestroyMenu(hmenu) };
                }
            }
        }

        if should_uninit {
            unsafe { CoUninitialize() };
        }
    });
}

#[cfg(not(windows))]
pub fn invoke_shell_verb(_path: &Path, _verb_name: &str) {}

#[cfg(windows)]
pub fn open_in_explorer(path: &Path) {
    use std::os::windows::process::CommandExt;
    if path.is_dir() {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    } else {
        // Explorer expects /select,"<path>" rather than "/select,<path>" when the path has spaces.
        let mut cmd = std::process::Command::new("explorer");
        cmd.raw_arg(format!("/select,\"{}\"", path.display()));
        let _ = cmd.spawn();
    }
}

#[cfg(not(windows))]
pub fn open_in_explorer(path: &Path) {
    let _ = opener::open(path.parent().unwrap_or(path));
}

#[cfg(windows)]
pub fn open_recycle_bin() {
    let _ = std::process::Command::new("explorer")
        .arg("shell:RecycleBinFolder")
        .spawn();
}

#[cfg(not(windows))]
pub fn open_recycle_bin() {}

#[cfg(windows)]
pub fn open_in_terminal(path: &Path) {
    let dir = if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(path)
    };
    if std::process::Command::new("wt")
        .arg("-d")
        .arg(dir)
        .spawn()
        .is_err()
    {
        let escaped = dir.display().to_string().replace('\'', "''");
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "powershell", "-NoExit", "-Command"])
            .arg(format!("Set-Location -LiteralPath '{escaped}'"))
            .spawn();
    }
}

#[cfg(not(windows))]
pub fn open_in_terminal(_path: &Path) {}



#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub asset_name: String,
    pub download_url: String,
    pub asset_size: u64,
}

pub fn parse_semver(tag: &str) -> Option<(u64, u64, u64)> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next().unwrap_or(clean);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts
        .next()
        .and_then(|p| p.parse::<u64>().ok())
        .unwrap_or(0);
    Some((major, minor, patch))
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

fn parse_json_string(s: &str, start: usize) -> Option<(String, usize)> {
    let bytes = s.as_bytes();
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut out = String::new();
    let mut i = start + 1;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            return Some((out, i + 1));
        }
        if b == b'\\' {
            i += 1;
            let esc = *bytes.get(i)?;
            match esc {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'b' => out.push('\u{0008}'),
                b'f' => out.push('\u{000C}'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'u' => {
                    let hex = s.get(i + 1..i + 5)?;
                    let code = u16::from_str_radix(hex, 16).ok()?;
                    if let Some(ch) = char::from_u32(code as u32) {
                        out.push(ch);
                    }
                    i += 4;
                }
                _ => out.push(esc as char),
            }
            i += 1;
        } else {
            let ch = s[i..].chars().next()?;
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    None
}

fn find_json_key_value_start(s: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let mut offset = 0;
    while let Some(pos) = s[offset..].find(&needle) {
        let abs = offset + pos + needle.len();
        let rest = s[abs..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val_offset = abs + (s[abs..].len() - after_colon.len());
            let trimmed = s[val_offset..].trim_start();
            return Some(val_offset + (s[val_offset..].len() - trimmed.len()));
        }
        offset = abs;
    }
    None
}

fn parse_github_latest_release_json(json: &str) -> Option<(String, Vec<(String, String, u64)>)> {
    let tag_start = find_json_key_value_start(json, "tag_name")?;
    let (tag, _) = parse_json_string(json, tag_start)?;

    let mut assets = Vec::new();
    if let Some(assets_start) = find_json_key_value_start(json, "assets") {
        let bytes = json.as_bytes();
        if bytes.get(assets_start) == Some(&b'[') {
            let mut i = assets_start + 1;
            let mut depth = 0usize;
            let mut obj_start: Option<usize> = None;
            let mut in_str = false;
            let mut escape = false;
            while i < bytes.len() {
                let b = bytes[i];
                if in_str {
                    if escape {
                        escape = false;
                    } else if b == b'\\' {
                        escape = true;
                    } else if b == b'"' {
                        in_str = false;
                    }
                    i += 1;
                    continue;
                }
                match b {
                    b'"' => in_str = true,
                    b'{' => {
                        if depth == 0 {
                            obj_start = Some(i);
                        }
                        depth += 1;
                    }
                    b'}' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            if let Some(st) = obj_start.take() {
                                let obj = &json[st..=i];
                                let name = find_json_key_value_start(obj, "name")
                                    .and_then(|p| parse_json_string(obj, p))
                                    .map(|(v, _)| v);
                                let url = find_json_key_value_start(obj, "browser_download_url")
                                    .and_then(|p| parse_json_string(obj, p))
                                    .map(|(v, _)| v);
                                let size = find_json_key_value_start(obj, "size")
                                    .and_then(|p| {
                                        let num_end = obj[p..]
                                            .find(|c: char| !c.is_ascii_digit())
                                            .unwrap_or(obj.len() - p);
                                        obj[p..p + num_end].parse::<u64>().ok()
                                    })
                                    .unwrap_or(0);
                                if let (Some(n), Some(u)) = (name, url) {
                                    assets.push((n, u, size));
                                }
                            }
                        }
                    }
                    b']' if depth == 0 => break,
                    _ => {}
                }
                i += 1;
            }
        }
    }
    Some((tag, assets))
}

fn friendly_http_error(status: u32) -> String {
    match status {
        504 => "Update check timed out — try again later".to_string(),
        502 | 503 => "GitHub is temporarily unavailable — try again later".to_string(),
        403 => "GitHub API rate limit reached — try again later".to_string(),
        404 => "No published release found".to_string(),
        _ => format!("Update check failed (HTTP {status})"),
    }
}

#[cfg(windows)]
mod win_http {
    use std::ffi::c_void;
    use windows::core::{PCWSTR, w};
    use windows::Win32::Networking::WinHttp::{
        URL_COMPONENTS, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
        WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
        WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    };

    struct HandleGuard(*mut c_void);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    pub fn open_get(url: &str) -> Result<(u32, u64, impl FnMut(&mut [u8]) -> Result<usize, String>), String> {
        let url_wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        let mut host_buf = vec![0u16; 256];
        let mut path_buf = vec![0u16; 2048];
        let mut comps = URL_COMPONENTS {
            dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
            lpszHostName: windows::core::PWSTR(host_buf.as_mut_ptr()),
            dwHostNameLength: host_buf.len() as u32,
            lpszUrlPath: windows::core::PWSTR(path_buf.as_mut_ptr()),
            dwUrlPathLength: path_buf.len() as u32,
            ..Default::default()
        };
        unsafe { WinHttpCrackUrl(&url_wide[..url_wide.len() - 1], 0, &mut comps) }
            .map_err(|e| format!("Invalid URL: {}", e.message()))?;

        let host_wide: Vec<u16> = host_buf[..comps.dwHostNameLength as usize]
            .iter()
            .copied()
            .chain(std::iter::once(0))
            .collect();
        let path_wide: Vec<u16> = path_buf[..comps.dwUrlPathLength as usize]
            .iter()
            .copied()
            .chain(std::iter::once(0))
            .collect();
        let is_https = comps.nScheme.0 == 2; // INTERNET_SCHEME_HTTPS
        let port = comps.nPort;

        let session = HandleGuard(unsafe {
            WinHttpOpen(
                w!("rustdir-updater"),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        });
        if session.0.is_null() {
            return Err("Failed to initialize WinHTTP".to_string());
        }

        let conn = HandleGuard(unsafe {
            WinHttpConnect(session.0, PCWSTR(host_wide.as_ptr()), port, 0)
        });
        if conn.0.is_null() {
            return Err("Failed to connect to GitHub".to_string());
        }

        let flags = if is_https {
            WINHTTP_FLAG_SECURE
        } else {
            windows::Win32::Networking::WinHttp::WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let req = HandleGuard(unsafe {
            WinHttpOpenRequest(
                conn.0,
                w!("GET"),
                PCWSTR(path_wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                flags,
            )
        });
        if req.0.is_null() {
            return Err("Failed to create HTTP request".to_string());
        }

        unsafe { WinHttpSendRequest(req.0, None, None, 0, 0, 0) }
            .map_err(|e| format!("Failed to reach GitHub Releases: {}", e.message()))?;
        unsafe { WinHttpReceiveResponse(req.0, std::ptr::null_mut()) }
            .map_err(|e| format!("Failed waiting for GitHub Releases: {}", e.message()))?;

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        let mut idx: u32 = 0;
        unsafe {
            WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&mut status as *mut u32).cast()),
                &mut status_len,
                &mut idx,
            )
        }
        .map_err(|e| format!("Failed reading HTTP status: {}", e.message()))?;

        let mut content_len: u32 = 0;
        let mut cl_size = std::mem::size_of::<u32>() as u32;
        let mut cl_idx: u32 = 0;
        let total = if unsafe {
            WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&mut content_len as *mut u32).cast()),
                &mut cl_size,
                &mut cl_idx,
            )
        }
        .is_ok()
        {
            content_len as u64
        } else {
            0
        };

        let read_fn = move |buf: &mut [u8]| -> Result<usize, String> {
            let mut bytes_read: u32 = 0;
            unsafe {
                WinHttpReadData(
                    req.0,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut bytes_read,
                )
            }
            .map_err(|e| format!("HTTP read failed: {}", e.message()))?;
            // Keep session and connection alive for the lifetime of the request closure.
            let _ = (&session, &conn);
            Ok(bytes_read as usize)
        };

        Ok((status, total, read_fn))
    }
}

#[cfg(windows)]
pub fn check_github_update(current_version: &str) -> Result<Option<UpdateInfo>, String> {
    let url = "https://api.github.com/repos/cutbypham/rustdir/releases/latest";
    let (status, _, mut read_chunk) = match win_http::open_get(url) {
        Ok(res) => res,
        Err(_) => {
            std::thread::sleep(std::time::Duration::from_millis(1200));
            win_http::open_get(url)?
        }
    };
    if status != 200 {
        return Err(friendly_http_error(status));
    }

    let mut body = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = read_chunk(&mut buf)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&buf[..n]);
    }
    let json = String::from_utf8_lossy(&body);
    let (tag, assets) = parse_github_latest_release_json(&json)
        .ok_or_else(|| "Unexpected response from GitHub Releases".to_string())?;

    if !is_newer_version(&tag, current_version) {
        return Ok(None);
    }

    let picked = assets
        .iter()
        .find(|(n, _, _)| n.ends_with("-setup.exe"))
        .or_else(|| assets.iter().find(|(n, _, _)| n == "rustdir.exe"))
        .or_else(|| assets.iter().find(|(n, _, _)| n.ends_with(".zip")));

    let Some((asset_name, download_url, asset_size)) = picked else {
        return Err(format!("Release {tag} has no Windows installer asset"));
    };

    Ok(Some(UpdateInfo {
        version: tag,
        asset_name: asset_name.clone(),
        download_url: download_url.clone(),
        asset_size: *asset_size,
    }))
}

#[cfg(not(windows))]
pub fn check_github_update(_current_version: &str) -> Result<Option<UpdateInfo>, String> {
    Err("Update check is only supported on Windows".to_string())
}

#[cfg(windows)]
pub fn download_update_with_progress(
    info: &UpdateInfo,
    progress_tx: &std::sync::mpsc::Sender<TaskProgress>,
) -> Result<PathBuf, String> {
    use std::io::Write;

    let dest = std::env::temp_dir().join(&info.asset_name);
    let _ = progress_tx.send(TaskProgress {
        label: "Downloading update".to_string(),
        done: 0,
        total: (info.asset_size / 1024) as usize,
        current_item: info.asset_name.clone(),
    });

    let (status, content_len, mut read_chunk) = win_http::open_get(&info.download_url)?;
    if status != 200 {
        return Err(friendly_http_error(status));
    }
    let total_b = if content_len > 0 {
        content_len
    } else {
        info.asset_size
    };

    let mut file =
        fs::File::create(&dest).map_err(|e| format!("Failed to create update file: {e}"))?;
    let mut buf = vec![0u8; 65_536];
    let mut done_b: u64 = 0;
    let mut last_emit: u64 = 0;

    loop {
        let n = read_chunk(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("Failed to write update file: {e}"))?;
        done_b += n as u64;
        if done_b.saturating_sub(last_emit) >= 131_072 || (total_b > 0 && done_b >= total_b) {
            last_emit = done_b;
            let done_kb = (done_b / 1024) as usize;
            let total_kb = (total_b / 1024).max(done_b / 1024) as usize;
            let done_mb = done_b as f64 / (1024.0 * 1024.0);
            let total_mb = total_b as f64 / (1024.0 * 1024.0);
            let detail = if total_b > 0 {
                format!("{} ({done_mb:.1}/{total_mb:.1} MB)", info.asset_name)
            } else {
                format!("{} ({done_mb:.1} MB)", info.asset_name)
            };
            let _ = progress_tx.send(TaskProgress {
                label: "Downloading update".to_string(),
                done: done_kb,
                total: total_kb,
                current_item: detail,
            });
        }
    }
    file.flush()
        .map_err(|e| format!("Failed to finalize update file: {e}"))?;
    Ok(dest)
}

#[cfg(not(windows))]
pub fn download_update_with_progress(
    _info: &UpdateInfo,
    _progress_tx: &std::sync::mpsc::Sender<TaskProgress>,
) -> Result<PathBuf, String> {
    Err("Update download is only supported on Windows".to_string())
}

pub fn launch_downloaded_update(downloaded: &Path) -> Result<(), String> {
    let name = downloaded
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.ends_with(".exe") && name.contains("setup") {
        std::process::Command::new(downloaded)
            .arg("/SILENT")
            .spawn()
            .map_err(|e| format!("Failed to launch installer: {e}"))?;
        return Ok(());
    }
    if name.ends_with(".exe") {
        if let Ok(cur_exe) = std::env::current_exe() {
            let mut cmd = std::process::Command::new("cmd");
            cmd.args([
                "/C",
                "for /L %i in (1,1,15) do (move /y \"%RUSTDIR_UPD_SRC%\" \"%RUSTDIR_UPD_DST%\" >nul 2>nul && (start \"\" \"%RUSTDIR_UPD_DST%\" & exit /b 0) || ping 127.0.0.1 -n 2 >nul)",
            ])
            .env("RUSTDIR_UPD_SRC", downloaded)
            .env("RUSTDIR_UPD_DST", &cur_exe);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            cmd.spawn()
                .map_err(|e| format!("Failed to apply update: {e}"))?;
            return Ok(());
        }
    }
    opener::open(downloaded).map_err(|e| format!("Failed to open update: {e}"))
}

pub struct DirWatcher {
    state: std::sync::Arc<std::sync::Mutex<(Option<PathBuf>, bool)>>,
    #[cfg(windows)]
    ctrl_event: isize,
}

impl DirWatcher {
    pub fn new(on_change: impl Fn() + Send + Sync + 'static) -> Self {
        let state = std::sync::Arc::new(std::sync::Mutex::new((None::<PathBuf>, false)));
        #[cfg(windows)]
        let ctrl_event = unsafe {
            use windows::Win32::System::Threading::CreateEventW;
            CreateEventW(None, false, false, None)
                .map(|h| h.0 as isize)
                .unwrap_or(0)
        };

        #[cfg(windows)]
        {
            let st = std::sync::Arc::clone(&state);
            let evt_raw = ctrl_event;
            std::thread::spawn(move || {
                use std::os::windows::ffi::OsStrExt;
                use windows::core::PCWSTR;
                use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
                use windows::Win32::Storage::FileSystem::{
                    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED,
                    FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_ATTRIBUTES,
                    FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
                    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
                    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
                    ReadDirectoryChangesW,
                };
                use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
                use windows::Win32::System::Threading::{
                    CreateEventW, INFINITE, WaitForMultipleObjects, WaitForSingleObject,
                };

                let ctrl_evt = HANDLE(evt_raw as *mut core::ffi::c_void);
                let io_evt = match unsafe { CreateEventW(None, true, false, None) } {
                    Ok(h) => h,
                    Err(_) => return,
                };
                let mut buf = vec![0u8; 32 * 1024];

                loop {
                    let (target_opt, stop) = match st.lock() {
                        Ok(g) => (g.0.clone(), g.1),
                        Err(_) => break,
                    };
                    if stop {
                        break;
                    }
                    let Some(target) = target_opt else {
                        unsafe {
                            let _ = WaitForSingleObject(ctrl_evt, INFINITE);
                        }
                        continue;
                    };

                    let wide: Vec<u16> = target
                        .as_os_str()
                        .encode_wide()
                        .chain(std::iter::once(0))
                        .collect();
                    let dir_handle = unsafe {
                        CreateFileW(
                            PCWSTR(wide.as_ptr()),
                            FILE_LIST_DIRECTORY.0,
                            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                            None,
                            OPEN_EXISTING,
                            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                            None,
                        )
                    };
                    let Ok(dir_handle) = dir_handle else {
                        // Wait until path changes or stop is signaled
                        unsafe {
                            let _ = WaitForSingleObject(ctrl_evt, 2000);
                        }
                        continue;
                    };

                    let notify_flags = FILE_NOTIFY_CHANGE_FILE_NAME
                        | FILE_NOTIFY_CHANGE_DIR_NAME
                        | FILE_NOTIFY_CHANGE_ATTRIBUTES
                        | FILE_NOTIFY_CHANGE_SIZE
                        | FILE_NOTIFY_CHANGE_LAST_WRITE;

                    loop {
                        let mut ov = OVERLAPPED {
                            hEvent: io_evt,
                            ..Default::default()
                        };
                        let issued = unsafe {
                            ReadDirectoryChangesW(
                                dir_handle,
                                buf.as_mut_ptr().cast(),
                                buf.len() as u32,
                                false,
                                notify_flags,
                                None,
                                Some(&mut ov),
                                None,
                            )
                        };
                        if issued.is_err() {
                            break;
                        }
                        let wait =
                            unsafe { WaitForMultipleObjects(&[io_evt, ctrl_evt], false, INFINITE) };
                        if wait == WAIT_OBJECT_0 {
                            let mut bytes: u32 = 0;
                            let ok = unsafe {
                                GetOverlappedResult(dir_handle, &ov, &mut bytes, false)
                            }
                            .is_ok();
                            if !ok {
                                break;
                            }
                            // Debounce rapid bursts (e.g. extracting many files)
                            unsafe {
                                let _ = WaitForSingleObject(ctrl_evt, 60);
                            }
                            on_change();
                            let (cur, stop) = match st.lock() {
                                Ok(g) => (g.0.clone(), g.1),
                                Err(_) => break,
                            };
                            if stop || cur.as_ref() != Some(&target) {
                                break;
                            }
                        } else {
                            // Control event fired (path changed or stopping)
                            let _ = unsafe { CancelIoEx(dir_handle, Some(&ov)) };
                            let mut bytes: u32 = 0;
                            let _ =
                                unsafe { GetOverlappedResult(dir_handle, &ov, &mut bytes, true) };
                            break;
                        }
                    }

                    let _ = unsafe { CloseHandle(dir_handle) };
                }

                let _ = unsafe { CloseHandle(io_evt) };
                if evt_raw != 0 {
                    let _ = unsafe { CloseHandle(ctrl_evt) };
                }
            });
        }

        #[cfg(not(windows))]
        {
            let _ = on_change;
        }

        Self {
            state,
            #[cfg(windows)]
            ctrl_event,
        }
    }

    pub fn watch(&self, path: PathBuf) {
        let changed = if let Ok(mut g) = self.state.lock() {
            if g.1 || g.0.as_ref() == Some(&path) {
                false
            } else {
                g.0 = Some(path);
                true
            }
        } else {
            false
        };
        #[cfg(windows)]
        if changed && self.ctrl_event != 0 {
            unsafe {
                let _ = windows::Win32::System::Threading::SetEvent(
                    windows::Win32::Foundation::HANDLE(self.ctrl_event as *mut core::ffi::c_void),
                );
            }
        }
        #[cfg(not(windows))]
        let _ = changed;
    }

    pub fn stop(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.1 = true;
            g.0 = None;
        }
        #[cfg(windows)]
        if self.ctrl_event != 0 {
            unsafe {
                let _ = windows::Win32::System::Threading::SetEvent(
                    windows::Win32::Foundation::HANDLE(self.ctrl_event as *mut core::ffi::c_void),
                );
            }
        }
    }
}

impl Drop for DirWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

static EXTERNAL_DRAG_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static LAST_UI_HWND: std::sync::atomic::AtomicIsize =
    std::sync::atomic::AtomicIsize::new(0);

pub fn external_drag_handoff_target(focused: bool) -> Option<(isize, u32)> {
    #[cfg(windows)]
    {
        use std::sync::atomic::Ordering;
        use windows::Win32::Foundation::{HWND, POINT, RECT};
        use windows::Win32::Graphics::Gdi::ClientToScreen;
        use windows::Win32::System::Threading::GetCurrentThreadId;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            GetActiveWindow, GetAsyncKeyState, GetCapture, VK_LBUTTON,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId,
        };

        if EXTERNAL_DRAG_ACTIVE.load(Ordering::SeqCst) {
            return None;
        }
        let ui_tid = unsafe { GetCurrentThreadId() };
        let cap_hwnd = unsafe { GetCapture() };
        let active_hwnd = unsafe { GetActiveWindow() };
        let fg_hwnd = unsafe { GetForegroundWindow() };

        let same_thread = |h: HWND| {
            !h.0.is_null() && unsafe { GetWindowThreadProcessId(h, None) } == ui_tid
        };
        let hwnd = if same_thread(cap_hwnd) {
            LAST_UI_HWND.store(cap_hwnd.0 as isize, Ordering::Relaxed);
            cap_hwnd
        } else if same_thread(active_hwnd) {
            LAST_UI_HWND.store(active_hwnd.0 as isize, Ordering::Relaxed);
            active_hwnd
        } else if same_thread(fg_hwnd) {
            LAST_UI_HWND.store(fg_hwnd.0 as isize, Ordering::Relaxed);
            fg_hwnd
        } else {
            let cached = LAST_UI_HWND.load(Ordering::Relaxed);
            if cached == 0 {
                return None;
            }
            HWND(cached as *mut core::ffi::c_void)
        };

        let lbutton_down =
            unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
        if !lbutton_down {
            return None;
        }

        // Handoff when focus leaves our window (e.g., Alt+Tab while dragging)
        let fg_tid = if !fg_hwnd.0.is_null() {
            unsafe { GetWindowThreadProcessId(fg_hwnd, None) }
        } else {
            0
        };
        if !focused || (fg_tid != 0 && fg_tid != ui_tid) {
            return Some((hwnd.0 as isize, ui_tid));
        }

        if cap_hwnd != hwnd {
            return None;
        }
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return None;
        }
        let mut rc = RECT::default();
        if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
            return None;
        }
        let mut tl = POINT { x: rc.left, y: rc.top };
        let mut br = POINT {
            x: rc.right,
            y: rc.bottom,
        };
        if !unsafe { ClientToScreen(hwnd, &mut tl) }.as_bool()
            || !unsafe { ClientToScreen(hwnd, &mut br) }.as_bool()
        {
            return None;
        }
        if pt.x < tl.x || pt.y < tl.y || pt.x >= br.x || pt.y >= br.y {
            Some((hwnd.0 as isize, ui_tid))
        } else {
            None
        }
    }
    #[cfg(not(windows))]
    {
        let _ = focused;
        None
    }
}

pub fn start_external_file_drag(
    paths: Vec<PathBuf>,
    hwnd_raw: isize,
    ui_tid: u32,
    on_done: impl FnOnce() + Send + 'static,
) {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use std::sync::atomic::Ordering;
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::System::Com::{IBindCtx, IDataObject};
        use windows::Win32::System::Ole::{
            DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, IDropSource, OleInitialize,
            OleUninitialize,
        };
        use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
        use windows::Win32::UI::Shell::Common::ITEMIDLIST;
        use windows::Win32::UI::Shell::{
            BHID_DataObject, ILFree, SHCreateShellItemArrayFromIDLists, SHDoDragDrop,
            SHParseDisplayName,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, WM_LBUTTONUP,
        };

        if paths.is_empty() {
            return;
        }
        if EXTERNAL_DRAG_ACTIVE
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }

        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(5));

            let still_down =
                unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
            if still_down && unsafe { OleInitialize(None) }.is_ok() {
                let mut pidls: Vec<*const ITEMIDLIST> = Vec::with_capacity(paths.len());
                for p in &paths {
                    let raw = p.as_os_str().to_string_lossy();
                    let clean = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
                    let wide: Vec<u16> = std::ffi::OsStr::new(clean)
                        .encode_wide()
                        .chain(std::iter::once(0))
                        .collect();
                    let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
                    if unsafe {
                        SHParseDisplayName(
                            PCWSTR(wide.as_ptr()),
                            None::<&IBindCtx>,
                            &mut pidl,
                            0,
                            None,
                        )
                    }
                    .is_ok()
                        && !pidl.is_null()
                    {
                        pidls.push(pidl as *const ITEMIDLIST);
                    }
                }

                if !pidls.is_empty() {
                    let array_res = unsafe { SHCreateShellItemArrayFromIDLists(&pidls) };
                    for &pidl in &pidls {
                        unsafe { ILFree(Some(pidl)) };
                    }
                    if let Ok(item_array) = array_res {
                        if let Ok(data_obj) = unsafe {
                            item_array.BindToHandler::<_, IDataObject>(
                                None::<&IBindCtx>,
                                &BHID_DataObject,
                            )
                        } {
                            let drag_tid = unsafe { GetCurrentThreadId() };
                            let attached_ui = if drag_tid != ui_tid {
                                unsafe { AttachThreadInput(drag_tid, ui_tid, true) }.as_bool()
                            } else {
                                false
                            };
                            let fg_hwnd = unsafe { GetForegroundWindow() };
                            let fg_tid = if !fg_hwnd.0.is_null() {
                                unsafe { GetWindowThreadProcessId(fg_hwnd, None) }
                            } else {
                                0
                            };
                            let attached_fg = if fg_tid != 0 && fg_tid != drag_tid && fg_tid != ui_tid
                            {
                                unsafe { AttachThreadInput(drag_tid, fg_tid, true) }.as_bool()
                            } else {
                                false
                            };

                            let _ = unsafe {
                                SHDoDragDrop(
                                    None,
                                    &data_obj,
                                    None::<&IDropSource>,
                                    DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK,
                                )
                            };

                            if attached_fg {
                                let _ = unsafe { AttachThreadInput(drag_tid, fg_tid, false) };
                            }
                            if attached_ui {
                                let _ = unsafe { AttachThreadInput(drag_tid, ui_tid, false) };
                            }

                            let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
                            let _ = unsafe {
                                PostMessageW(Some(hwnd), WM_LBUTTONUP, WPARAM(0), LPARAM(0))
                            };
                        }
                    }
                }

                unsafe { OleUninitialize() };
            }

            EXTERNAL_DRAG_ACTIVE.store(false, Ordering::SeqCst);
            on_done();
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (paths, hwnd_raw, ui_tid);
        on_done();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_test_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("rustdir_test_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_format_size() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1024), "1.0 KB");
        assert_eq!(format_size(1024 * 1024 * 5), "5.0 MB");
        assert_eq!(format_drive_free_gb(1_023_100_000_000), "1,023 GB");
        assert_eq!(format_drive_free_gb(657_100_000_000), "657 GB");
    }

    #[test]
    fn test_breadcrumbs() {
        let p = PathBuf::from(r"C:\Users\master\repos");
        let crumbs = path_breadcrumbs(&p);
        assert_eq!(crumbs[0].0, r"C:\");
        assert_eq!(crumbs[1].0, "Users");
        assert_eq!(crumbs[2].0, "master");
        assert_eq!(crumbs[3].0, "repos");
    }

    #[test]
    fn test_file_crud_and_copy_move() {
        let root = temp_test_dir("crud");
        let folder_a = create_folder(&root, "alpha").unwrap();
        let folder_b = create_folder(&root, "beta").unwrap();
        let file1 = create_file(&folder_a, "hello.txt").unwrap();
        fs::write(&file1, b"hello rustdir").unwrap();

        let copied = transfer_items_impl(&[file1.clone()], &folder_a, false, true).unwrap();
        assert_eq!(copied, 1);
        assert!(folder_a.join("hello - Copy.txt").exists());

        let renamed = rename_item(&file1, "world.txt").unwrap();
        assert!(renamed.exists());

        let moved = transfer_items_impl(&[renamed.clone()], &folder_b, true, true).unwrap();
        assert_eq!(moved, 1);
        assert!(!renamed.exists());
        assert!(folder_b.join("world.txt").exists());

        let entries = read_dir_entries(&folder_b, true, "", SortBy::Name, SortOrder::Asc).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "world.txt");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_fuzzy_match() {
        assert!(fuzzy_match("aprs", "app.rs").is_some());
        assert!(fuzzy_match("dvr", "DaVinci Resolve Media").is_some());
        assert!(fuzzy_match("xyz", "Cargo.toml").is_none());

        let (score, idxs) = fuzzy_match_indices("exe", r"target\debug\build.exe").unwrap();
        assert!(score > 0);
        // Should highlight ".exe" contiguously (indices 19, 20, 21), not 'e' in "target"
        assert_eq!(idxs, vec![19, 20, 21]);

        let exact = fuzzy_match("cargo", "Cargo.toml").unwrap();
        let scattered = fuzzy_match("ctm", "Cargo.toml").unwrap();
        assert!(exact > scattered);
    }

    #[test]
    fn test_recursive_search() {
        let root = temp_test_dir("rec_search");
        let sub = create_folder(&root, "nested_dir").unwrap();
        let deep_file = create_file(&sub, "secret_notes.txt").unwrap();
        assert!(deep_file.exists());

        let hits = search_dir_recursive(&root, true, "secnt", 50);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].name.contains("secret_notes.txt"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_compute_dir_size() {
        let root = temp_test_dir("dir_size");
        let sub = create_folder(&root, "sub").unwrap();
        let f1 = create_file(&root, "a.bin").unwrap();
        let f2 = create_file(&sub, "b.bin").unwrap();
        fs::write(&f1, vec![1u8; 100]).unwrap();
        fs::write(&f2, vec![2u8; 250]).unwrap();

        assert_eq!(compute_dir_size(&root), 350);
        assert_eq!(compute_dir_size(&sub), 250);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_replace_and_conflicts() {
        let root = temp_test_dir("replace_conflicts");
        let src_dir = create_folder(&root, "src").unwrap();
        let dst_dir = create_folder(&root, "dst").unwrap();

        let src_file = create_file(&src_dir, "dup.txt").unwrap();
        fs::write(&src_file, b"new content").unwrap();
        let dst_file = create_file(&dst_dir, "dup.txt").unwrap();
        fs::write(&dst_file, b"old content").unwrap();

        let copied = transfer_items_impl(std::slice::from_ref(&src_file), &dst_dir, false, true).unwrap();
        assert_eq!(copied, 1);
        assert_eq!(fs::read_to_string(&dst_file).unwrap(), "new content");

        fs::write(&src_file, b"moved content").unwrap();
        let moved = transfer_items_impl(std::slice::from_ref(&src_file), &dst_dir, true, true).unwrap();
        assert_eq!(moved, 1);
        assert!(!src_file.exists());
        assert_eq!(fs::read_to_string(&dst_file).unwrap(), "moved content");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_zip_and_unzip() {
        let root = temp_test_dir("zip_unzip");
        let f = create_file(&root, "hello.txt").unwrap();
        fs::write(&f, b"zip payload").unwrap();

        let zip_path = compress_to_zip(std::slice::from_ref(&f)).unwrap();
        assert!(zip_path.exists());
        assert!(is_archive_file(&zip_path));

        let outcome = extract_archive(&zip_path, true, false).unwrap();
        let extracted_file = outcome.dest_dir.join("hello.txt");
        assert!(extracted_file.exists());
        assert_eq!(fs::read_to_string(&extracted_file).unwrap(), "zip payload");
        assert_eq!(outcome.created_paths, vec![outcome.dest_dir.clone()]);

        // Conflict detection + Keep Both ("Extract Here" when hello.txt already exists)
        let conflicts = find_extract_conflicts(&zip_path, false).unwrap();
        assert_eq!(conflicts, vec!["hello.txt".to_string()]);
        let keep_both = extract_archive(&zip_path, false, false).unwrap();
        assert_eq!(keep_both.created_paths.len(), 1);
        assert!(keep_both.created_paths[0].exists());
        assert_ne!(keep_both.created_paths[0], f);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_version_comparison() {
        assert_eq!(parse_semver("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_semver("1.3.4-beta"), Some((1, 3, 4)));
        assert!(is_newer_version("v0.3.0", "0.2.0"));
        assert!(is_newer_version("v0.2.1", "0.2.0"));
        assert!(!is_newer_version("v0.2.0", "0.2.0"));
        assert!(!is_newer_version("v0.1.9", "0.2.0"));
    }

    #[test]
    fn test_sort_entries_by_favorites() {
        let root = temp_test_dir("favorites_sort");
        let dir_a = root.join("alpha_dir");
        let dir_z = root.join("zeta_dir");
        fs::create_dir_all(&dir_a).unwrap();
        fs::create_dir_all(&dir_z).unwrap();
        let _file_b = create_file(&root, "beta.txt").unwrap();
        let file_m = create_file(&root, "mid.txt").unwrap();

        let mut favs = std::collections::HashSet::new();
        favs.insert(dir_z.clone());
        favs.insert(file_m.clone());

        for (sort_by, sort_order) in [
            (SortBy::Name, SortOrder::Asc),
            (SortBy::Name, SortOrder::Desc),
            (SortBy::Modified, SortOrder::Asc),
            (SortBy::Modified, SortOrder::Desc),
            (SortBy::Size, SortOrder::Asc),
            (SortBy::Size, SortOrder::Desc),
        ] {
            let mut entries =
                read_dir_entries(&root, true, "", sort_by, sort_order).unwrap();
            sort_entries_by_favorites(&mut entries, &favs);
            let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
            // Favorited folder & file must both appear above non-favorited folder & file
            assert_eq!(names[0], "zeta_dir", "failed for {sort_by:?} {sort_order:?}");
            assert_eq!(names[1], "mid.txt", "failed for {sort_by:?} {sort_order:?}");
            assert_eq!(names[2], "alpha_dir", "failed for {sort_by:?} {sort_order:?}");
            assert_eq!(names[3], "beta.txt", "failed for {sort_by:?} {sort_order:?}");
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_sort_entries_folder_sizes() {
        let root = temp_test_dir("folder_sizes_sort");
        let dir_small = root.join("z_small");
        let dir_large = root.join("a_large");
        let dir_med = root.join("m_med");
        fs::create_dir_all(&dir_small).unwrap();
        fs::create_dir_all(&dir_large).unwrap();
        fs::create_dir_all(&dir_med).unwrap();
        let file_tiny = create_file(&root, "tiny.txt").unwrap();
        fs::write(&file_tiny, b"1").unwrap();

        let mut folder_sizes = std::collections::HashMap::new();
        folder_sizes.insert(dir_small.clone(), 100);
        folder_sizes.insert(dir_med.clone(), 500);
        folder_sizes.insert(dir_large.clone(), 1000);

        let favs = std::collections::HashSet::new();

        let mut entries = read_dir_entries(&root, true, "", SortBy::Name, SortOrder::Asc).unwrap();
        sort_entries(
            &mut entries,
            "",
            SortBy::Size,
            SortOrder::Asc,
            Some(&folder_sizes),
            &favs,
        );
        let names_asc: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names_asc, vec!["z_small", "m_med", "a_large", "tiny.txt"]);

        sort_entries(
            &mut entries,
            "",
            SortBy::Size,
            SortOrder::Desc,
            Some(&folder_sizes),
            &favs,
        );
        let names_desc: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names_desc, vec!["a_large", "m_med", "z_small", "tiny.txt"]);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_prepared_query_and_entry_caches() {
        let cases = [
            ("exe", "rustdir.exe"),
            ("  main ", "src\\main.rs"),
            ("rd", "rustdir"),
            ("f_b", "foo_bar-baz.txt"),
            ("xyz", "alpha.txt"),
            ("tài", "tài liệu_2026.pdf"),
            ("tl26", "tài liệu_2026.pdf"),
            ("   ", "anything.txt"),
        ];
        for (q, c) in cases {
            let pq = PreparedQuery::new(q);
            let expected = fuzzy_match_indices(q, c).map(|(s, _)| s);
            assert_eq!(pq.score_str(c), expected, "mismatch for q={q:?} c={c:?}");
            assert_eq!(pq.score_lower(&c.to_lowercase()), expected, "lower mismatch for q={q:?} c={c:?}");
        }

        let root = temp_test_dir("entry_caches");
        let sub = root.join("MySubDir");
        fs::create_dir_all(&sub).unwrap();
        let file = create_file(&root, "Report.TXT").unwrap();
        fs::write(&file, vec![b'a'; 2048]).unwrap();

        let entries = read_dir_entries(&root, true, "", SortBy::Name, SortOrder::Asc).unwrap();
        assert_eq!(entries.len(), 2);

        let dir_entry = &entries[0];
        assert!(dir_entry.is_dir);
        assert_eq!(dir_entry.name_lower, "mysubdir");
        assert_eq!(dir_entry.size_str, "");
        assert_eq!(dir_entry.modified_str.len(), 20);

        let file_entry = &entries[1];
        assert!(!file_entry.is_dir);
        assert_eq!(file_entry.name_lower, "report.txt");
        assert_eq!(file_entry.size_str, format_size(file_entry.size));
        assert_eq!(file_entry.modified_str.len(), 20);

        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn test_to_shell_parsing_wide_and_trash_error_helpers() {
        let decode_wide = |wide: Vec<u16>| -> String {
            String::from_utf16(&wide[..wide.len() - 1]).unwrap()
        };

        assert_eq!(
            decode_wide(
                win_trash::to_shell_parsing_wide(Path::new(
                    r"\\?\C:\Program Files (x86)\Grinding Gear Games"
                ))
                .unwrap()
            ),
            r"C:\Program Files (x86)\Grinding Gear Games"
        );
        assert_eq!(
            decode_wide(
                win_trash::to_shell_parsing_wide(Path::new(r"\\?\UNC\server\share\dir")).unwrap()
            ),
            r"\\server\share\dir"
        );

        let access_denied_src = trash::Error::Os {
            code: -2144927711,
            description:
                "windows error: C:\\Program Files (x86)\\Grinding Gear Games: access denied to the source (0x80270021)"
                    .to_string(),
        };
        assert!(win_trash::is_trash_elevation_error(&access_denied_src, true));
        assert_eq!(
            win_trash::clean_trash_error("Failed to move to Recycle Bin", &access_denied_src),
            "Failed to move to Recycle Bin: C:\\Program Files (x86)\\Grinding Gear Games: access denied to the source (0x80270021)"
        );

        let access_denied_dest = trash::Error::Os {
            code: 0x8027_0022_u32 as i32,
            description: "windows error: access denied to the destination".to_string(),
        };
        assert!(win_trash::is_trash_elevation_error(&access_denied_dest, true));

        let requires_elevation = trash::Error::Os {
            code: 0x8027_0002_u32 as i32,
            description: "windows error: the operation requires elevation".to_string(),
        };
        assert!(win_trash::is_trash_elevation_error(&requires_elevation, true));

        let e_access_denied = trash::Error::Os {
            code: 0x8007_0005_u32 as i32,
            description: "windows error: Access is denied.".to_string(),
        };
        assert!(win_trash::is_trash_elevation_error(&e_access_denied, true));

        let sharing_violation = trash::Error::Os {
            code: 0x8027_0027_u32 as i32,
            description: "windows error: the source is in use by another process".to_string(),
        };
        assert!(!win_trash::is_trash_elevation_error(&sharing_violation, true));
    }

    #[cfg(windows)]
    #[test]
    fn test_case_only_rename() {
        let root = temp_test_dir("case_rename");
        let file = create_file(&root, "hello.txt").unwrap();
        let renamed = rename_item(&file, "HELLO.TXT").unwrap();
        assert_eq!(renamed.file_name().and_then(|n| n.to_str()), Some("HELLO.TXT"));
        assert!(renamed.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn test_create_shortcuts_native() {
        let root = temp_test_dir("shortcut_native");
        let file = create_file(&root, "sample.txt").unwrap();
        fs::write(&file, b"hi").unwrap();
        let created = create_shortcuts(std::slice::from_ref(&file), &root).unwrap();
        assert_eq!(created.len(), 1);
        assert!(created[0].exists());
        assert!(fs::metadata(&created[0]).unwrap().len() > 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_parse_github_latest_release_json() {
        let json = r#"{
            "tag_name": "v0.3.64",
            "assets": [
                {
                    "name": "rustdir.exe",
                    "browser_download_url": "https://github.com/cutbypham/rustdir/releases/download/v0.3.64/rustdir.exe",
                    "size": 1234567
                },
                {
                    "name": "rustdir-v0.3.64-setup.exe",
                    "browser_download_url": "https://github.com/cutbypham/rustdir/releases/download/v0.3.64/rustdir-v0.3.64-setup.exe",
                    "size": 987654
                }
            ]
        }"#;
        let (tag, assets) = parse_github_latest_release_json(json).unwrap();
        assert_eq!(tag, "v0.3.64");
        assert_eq!(assets.len(), 2);
        assert_eq!(assets[0].0, "rustdir.exe");
        assert_eq!(assets[0].2, 1234567);
        assert_eq!(assets[1].0, "rustdir-v0.3.64-setup.exe");
        assert_eq!(assets[1].2, 987654);
    }
}
