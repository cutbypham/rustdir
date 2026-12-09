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

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_hidden: bool,
    pub size: u64,
    pub modified: Option<DateTime<Local>>,
    pub extension: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Size,
    Modified,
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
pub fn list_drives() -> Vec<DriveInfo> {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Storage::FileSystem::{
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

        let kind = match unsafe { GetDriveTypeW(wide_root.as_ptr()) } {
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
                wide_root.as_ptr(),
                vol_name.as_mut_ptr(),
                vol_name.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
            )
        };

        let (volume_name, label) = if ok != 0 {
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
            GetDiskFreeSpaceExW(
                wide_root.as_ptr(),
                std::ptr::null_mut(),
                &mut total_bytes,
                &mut free_bytes,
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
            // Skip symlinks/junctions to avoid cycles and double-counting on Windows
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

pub fn search_dir_recursive(
    root: &Path,
    show_hidden: bool,
    query: &str,
    max_results: usize,
) -> Vec<FileEntry> {
    if query.trim().is_empty() {
        return Vec::new();
    }

    const MAX_VISITED: usize = 25_000;
    let mut queue = VecDeque::new();
    queue.push_back(root.to_path_buf());

    let mut visited = 0usize;
    struct Candidate {
        score: i32,
        is_dir: bool,
        display_name: String,
        path: PathBuf,
    }
    let mut matched: Vec<Candidate> = Vec::new();

    while let Some(dir) = queue.pop_front() {
        if visited >= MAX_VISITED {
            break;
        }
        let Ok(read_dir) = fs::read_dir(&dir) else {
            continue;
        };
        for item in read_dir.flatten() {
            visited += 1;
            if visited >= MAX_VISITED {
                break;
            }
            let Ok(ft) = item.file_type() else {
                continue;
            };
            let is_dir = ft.is_dir();
            let file_name = item.file_name().to_string_lossy().to_string();
            if !show_hidden && file_name.starts_with('.') {
                continue;
            }

            let entry_path = item.path();
            if is_dir {
                queue.push_back(entry_path.clone());
            }

            let display_name = entry_path
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|_| file_name.clone());

            let score = fuzzy_match(query, &file_name)
                .map(|s| s + 40)
                .or_else(|| fuzzy_match(query, &display_name));

            if let Some(s) = score {
                matched.push(Candidate {
                    score: s,
                    is_dir,
                    display_name,
                    path: entry_path,
                });
            }
        }
    }

    matched.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.is_dir.cmp(&a.is_dir))
            .then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
    });
    matched.truncate(max_results);

    let mut results = Vec::with_capacity(matched.len());
    for c in matched {
        let Ok(metadata) = fs::metadata(&c.path) else {
            continue;
        };
        let is_hidden = is_hidden_entry(&c.path, &metadata);
        if !show_hidden && is_hidden {
            continue;
        }
        let size = if c.is_dir { 0 } else { metadata.len() };
        let modified = metadata.modified().ok().map(DateTime::<Local>::from);
        let extension = if c.is_dir {
            String::new()
        } else {
            c.path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase()
        };
        results.push(FileEntry {
            name: c.display_name,
            path: c.path,
            is_dir: c.is_dir,
            is_hidden,
            size,
            modified,
            extension,
        });
    }
    results
}



#[cfg(windows)]
fn is_hidden_entry(path: &Path, metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
    let attrs = metadata.file_attributes();
    let dot_hidden = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.'));
    (attrs & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM)) != 0 || dot_hidden
}

#[cfg(not(windows))]
fn is_hidden_entry(path: &Path, _metadata: &fs::Metadata) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.'))
}

pub fn fuzzy_match_indices(query: &str, candidate: &str) -> Option<(i32, Vec<usize>)> {
    let q_trimmed = query.trim().to_lowercase();
    let q_chars: Vec<char> = q_trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if q_chars.is_empty() {
        return Some((0, Vec::new()));
    }

    let c_lower = candidate.to_lowercase();

    // Prefer contiguous substring match so whole words (e.g. "exe") highlight together.
    if let Some(byte_idx) = c_lower.find(&q_trimmed) {
        let char_start = c_lower[..byte_idx].chars().count();
        let len = q_trimmed.chars().count();
        let indices: Vec<usize> = (char_start..char_start + len).collect();
        let mut score = 60 + (len as i32 * 25);
        if char_start == 0 {
            score += 20;
        } else if let Some(prev) = c_lower[..byte_idx].chars().last() {
            if matches!(prev, ' ' | '_' | '-' | '.' | '\\' | '/') {
                score += 15;
            }
        }
        return Some((score, indices));
    }

    let c_chars: Vec<char> = c_lower.chars().collect();
    let mut qi = 0;
    let mut score: i32 = 0;
    let mut prev_match_idx: Option<usize> = None;
    let mut indices = Vec::with_capacity(q_chars.len());

    for (ci, &ch) in c_chars.iter().enumerate() {
        if qi < q_chars.len() && ch == q_chars[qi] {
            score += 10;
            if let Some(prev) = prev_match_idx {
                if ci == prev + 1 {
                    score += 15;
                }
            }
            if ci == 0
                || matches!(
                    c_chars[ci - 1],
                    ' ' | '_' | '-' | '.' | '\\' | '/'
                )
            {
                score += 12;
            }
            prev_match_idx = Some(ci);
            indices.push(ci);
            qi += 1;
        }
    }

    if qi == q_chars.len() {
        Some((score, indices))
    } else {
        None
    }
}

pub fn fuzzy_match(query: &str, candidate: &str) -> Option<i32> {
    fuzzy_match_indices(query, candidate).map(|(score, _)| score)
}

pub fn read_dir_entries(
    path: &Path,
    show_hidden: bool,
    filter: &str,
    sort_by: SortBy,
    sort_order: SortOrder,
) -> Result<Vec<FileEntry>, String> {
    let read_dir = fs::read_dir(path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    let has_filter = !filter.trim().is_empty();
    let mut scored_entries: Vec<(i32, FileEntry)> = Vec::new();

    for item in read_dir.flatten() {
        let entry_path = item.path();
        let name = item.file_name().to_string_lossy().to_string();
        let score = if has_filter {
            match fuzzy_match(filter, &name) {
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

        let is_hidden = is_hidden_entry(&entry_path, &metadata);
        if !show_hidden && is_hidden {
            continue;
        }

        let is_dir = metadata.is_dir();
        let size = if is_dir { 0 } else { metadata.len() };
        let modified = metadata.modified().ok().map(DateTime::<Local>::from);
        let extension = if is_dir {
            String::new()
        } else {
            entry_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase()
        };
        scored_entries.push((
            score,
            FileEntry {
                name,
                path: entry_path,
                is_dir,
                is_hidden,
                size,
                modified,
                extension,
            },
        ));
    }

    scored_entries.sort_by(|(sa, a), (sb, b)| {
        // Folders always come first
        match b.is_dir.cmp(&a.is_dir) {
            std::cmp::Ordering::Equal => {}
            other => return other,
        }
        if has_filter {
            match sb.cmp(sa) {
                std::cmp::Ordering::Equal => {}
                other => return other,
            }
        }
        let ord = match sort_by {
            SortBy::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortBy::Size => a.size.cmp(&b.size),
            SortBy::Modified => a.modified.cmp(&b.modified),
        };
        let ord = match sort_order {
            SortOrder::Asc => ord,
            SortOrder::Desc => ord.reverse(),
        };
        ord.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(scored_entries.into_iter().map(|(_, e)| e).collect())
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

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

pub fn copy_items(sources: &[PathBuf], dest_dir: &Path) -> Result<usize, String> {
    let mut count = 0;
    for src in sources {
        let name = src
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("Invalid path: {}", src.display()))?;
        let dst = unique_dest_path(dest_dir, name);
        if src.is_dir() {
            if dst.starts_with(src) {
                return Err(format!("Cannot copy folder '{}' into itself", name));
            }
            copy_dir_recursive(src, &dst)
                .map_err(|e| format!("Failed to copy '{}': {e}", src.display()))?;
        } else {
            fs::copy(src, &dst)
                .map_err(|e| format!("Failed to copy '{}': {e}", src.display()))?;
        }
        count += 1;
    }
    Ok(count)
}

pub fn move_items(sources: &[PathBuf], dest_dir: &Path) -> Result<usize, String> {
    let mut count = 0;
    for src in sources {
        if src.parent() == Some(dest_dir) {
            continue;
        }
        let name = src
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("Invalid path: {}", src.display()))?;
        let dst = unique_dest_path(dest_dir, name);
        if src.is_dir() && dst.starts_with(src) {
            return Err(format!("Cannot move folder '{}' into itself", name));
        }

        if fs::rename(src, &dst).is_err() {
            // Cross-drive move fallback: copy then delete original
            if src.is_dir() {
                copy_dir_recursive(src, &dst)
                    .map_err(|e| format!("Failed to move '{}': {e}", src.display()))?;
                fs::remove_dir_all(src)
                    .map_err(|e| format!("Copied '{}', but failed to remove original: {e}", src.display()))?;
            } else {
                fs::copy(src, &dst)
                    .map_err(|e| format!("Failed to move '{}': {e}", src.display()))?;
                fs::remove_file(src)
                    .map_err(|e| format!("Copied '{}', but failed to remove original: {e}", src.display()))?;
            }
        }
        count += 1;
    }
    Ok(count)
}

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
    if target.exists() {
        return Err(format!("'{}' already exists", trimmed));
    }
    fs::rename(path, &target).map_err(|e| format!("Rename failed: {e}"))?;
    Ok(target)
}

pub fn trash_items(paths: &[PathBuf]) -> Result<usize, String> {
    if paths.is_empty() {
        return Ok(0);
    }
    let count = paths.len();
    trash::delete_all(paths).map_err(|e| format!("Failed to move to Recycle Bin: {e}"))?;
    Ok(count)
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

        let copied = copy_items(&[file1.clone()], &folder_a).unwrap();
        assert_eq!(copied, 1);
        assert!(folder_a.join("hello - Copy.txt").exists());

        let renamed = rename_item(&file1, "world.txt").unwrap();
        assert!(renamed.exists());

        let moved = move_items(&[renamed.clone()], &folder_b).unwrap();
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
}
