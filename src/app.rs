use crate::fs_ops::{
    self, CloudSyncStatus, DriveInfo, FileEntry, SortBy, SortOrder, TaskProgress, UpdateInfo,
    compute_dir_size, format_drive_free_gb, format_drive_free_total_gb, format_size,
    fuzzy_match_indices, is_google_drive_path, path_breadcrumbs, read_dir_entries,
    restore_from_trash,
};
use eframe::egui;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }
}

struct Palette {
    accent_blue: egui::Color32,
    blue_strong: egui::Color32,
    selected_bg: egui::Color32,
    selected_fg: egui::Color32,
    bg_main: egui::Color32,
    bg_tabs: egui::Color32,
    bg_surface: egui::Color32,
    bg_row_alt: egui::Color32,
    bg_hover: egui::Color32,
    bg_tab_hover: egui::Color32,
    bg_new_tab: egui::Color32,
    bg_new_tab_hover: egui::Color32,
    text_primary: egui::Color32,
    text_secondary: egui::Color32,
    text_tab_inactive: egui::Color32,
    outline_subtle: egui::Color32,
    splitter_line: egui::Color32,
    drop_target_stroke: egui::Color32,
    error_text: egui::Color32,
    star_gold: egui::Color32,
    match_bg_selected: egui::Color32,
    match_bg_normal: egui::Color32,
    match_fg: egui::Color32,
    drive_bar_active: egui::Color32,
    drive_bar_inactive: egui::Color32,
    marquee_fill: egui::Color32,
    sync_synced: egui::Color32,
    sync_syncing: egui::Color32,
    sync_cloud: egui::Color32,
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> egui::Color32 {
    egui::Color32::from_rgba_premultiplied(
        ((r as u16 * a as u16) / 255) as u8,
        ((g as u16 * a as u16) / 255) as u8,
        ((b as u16 * a as u16) / 255) as u8,
        a,
    )
}

// Chrome Material 3 Dark palette
const DARK_PALETTE: Palette = Palette {
    accent_blue: egui::Color32::from_rgb(138, 180, 248), // #8AB4F8
    blue_strong: egui::Color32::from_rgb(26, 115, 232),  // #1A73E8
    selected_bg: egui::Color32::from_rgb(0, 74, 119),    // #004A77
    selected_fg: egui::Color32::from_rgb(232, 240, 254), // #E8F0FE
    bg_main: egui::Color32::from_rgb(32, 33, 36),        // #202124
    bg_tabs: egui::Color32::from_rgb(27, 28, 31),        // #1B1C1F
    bg_surface: egui::Color32::from_rgb(40, 42, 46),     // #282A2E
    bg_row_alt: egui::Color32::from_rgb(36, 38, 42),     // #24262A
    bg_hover: egui::Color32::from_rgb(53, 55, 60),       // #35373C
    bg_tab_hover: egui::Color32::from_rgb(42, 44, 48),   // #2A2C30
    bg_new_tab: egui::Color32::from_rgb(44, 47, 53),     // #2C2F35
    bg_new_tab_hover: egui::Color32::from_rgb(58, 62, 70), // #3A3E46
    text_primary: egui::Color32::from_rgb(232, 234, 237), // #E8EAED
    text_secondary: egui::Color32::from_rgb(154, 160, 166), // #9AA0A6
    text_tab_inactive: egui::Color32::from_rgb(200, 203, 208), // #C8CBD0
    outline_subtle: egui::Color32::from_rgb(60, 64, 67), // #3C4043
    splitter_line: egui::Color32::from_rgb(55, 58, 65),  // #373A41
    drop_target_stroke: egui::Color32::WHITE,
    error_text: egui::Color32::LIGHT_RED,
    star_gold: egui::Color32::from_rgb(250, 204, 21),    // #FACC15
    match_bg_selected: egui::Color32::from_rgb(0, 82, 148),
    match_bg_normal: egui::Color32::from_rgb(74, 58, 16),
    match_fg: egui::Color32::from_rgb(255, 213, 79),
    drive_bar_active: rgba(138, 180, 248, 55),
    drive_bar_inactive: rgba(138, 180, 248, 30),
    marquee_fill: rgba(138, 180, 248, 45),
    sync_synced: egui::Color32::from_rgb(52, 168, 83),
    sync_syncing: egui::Color32::from_rgb(244, 180, 0),
    sync_cloud: egui::Color32::from_rgb(138, 180, 248),
};

// Chrome Material 3 Light palette
const LIGHT_PALETTE: Palette = Palette {
    accent_blue: egui::Color32::from_rgb(26, 115, 232),  // #1A73E8
    blue_strong: egui::Color32::from_rgb(26, 115, 232),  // #1A73E8
    selected_bg: egui::Color32::from_rgb(211, 227, 253), // #D3E3FD
    selected_fg: egui::Color32::from_rgb(4, 30, 73),     // #041E49
    bg_main: egui::Color32::from_rgb(255, 255, 255),     // #FFFFFF
    bg_tabs: egui::Color32::from_rgb(241, 243, 244),     // #F1F3F4
    bg_surface: egui::Color32::from_rgb(248, 249, 250),  // #F8F9FA
    bg_row_alt: egui::Color32::from_rgb(248, 249, 250),  // #F8F9FA
    bg_hover: egui::Color32::from_rgb(232, 234, 237),    // #E8EAED
    bg_tab_hover: egui::Color32::from_rgb(228, 230, 233), // #E4E6E9
    bg_new_tab: egui::Color32::from_rgb(232, 234, 237),  // #E8EAED
    bg_new_tab_hover: egui::Color32::from_rgb(218, 220, 224), // #DADCE0
    text_primary: egui::Color32::from_rgb(32, 33, 36),   // #202124
    text_secondary: egui::Color32::from_rgb(95, 99, 104), // #5F6368
    text_tab_inactive: egui::Color32::from_rgb(60, 64, 67), // #3C4043
    outline_subtle: egui::Color32::from_rgb(218, 220, 224), // #DADCE0
    splitter_line: egui::Color32::from_rgb(218, 220, 224), // #DADCE0
    drop_target_stroke: egui::Color32::from_rgb(26, 115, 232), // #1A73E8
    error_text: egui::Color32::from_rgb(217, 48, 37),    // #D93025
    star_gold: egui::Color32::from_rgb(217, 119, 6),     // #D97706
    match_bg_selected: egui::Color32::from_rgb(168, 199, 250),
    match_bg_normal: egui::Color32::from_rgb(254, 240, 138),
    match_fg: egui::Color32::from_rgb(32, 33, 36),
    drive_bar_active: rgba(26, 115, 232, 48),
    drive_bar_inactive: rgba(26, 115, 232, 24),
    marquee_fill: rgba(26, 115, 232, 35),
    sync_synced: egui::Color32::from_rgb(30, 142, 62),
    sync_syncing: egui::Color32::from_rgb(227, 116, 0),
    sync_cloud: egui::Color32::from_rgb(26, 115, 232),
};

impl Palette {
    const fn for_theme(theme: ThemeMode) -> &'static Self {
        match theme {
            ThemeMode::Dark => &DARK_PALETTE,
            ThemeMode::Light => &LIGHT_PALETTE,
        }
    }
}

fn apply_theme(ctx: &egui::Context, theme: ThemeMode) {
    let p = Palette::for_theme(theme);
    let mut visuals = match theme {
        ThemeMode::Dark => egui::Visuals::dark(),
        ThemeMode::Light => egui::Visuals::light(),
    };
    visuals.panel_fill = p.bg_main;
    visuals.window_fill = p.bg_surface;
    visuals.extreme_bg_color = p.bg_tabs;
    visuals.faint_bg_color = p.bg_row_alt;
    visuals.override_text_color = Some(p.text_primary);
    visuals.selection.bg_fill = p.selected_bg;
    visuals.selection.stroke = egui::Stroke::new(1.0, p.accent_blue);
    visuals.widgets.noninteractive.bg_fill = p.bg_main;
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, p.text_secondary);
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.outline_subtle);
    visuals.widgets.inactive.bg_fill = p.bg_surface;
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, p.text_primary);
    visuals.widgets.hovered.bg_fill = p.bg_hover;
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, p.text_primary);
    visuals.widgets.active.bg_fill = p.selected_bg;
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, p.selected_fg);
    visuals.window_corner_radius = egui::CornerRadius::same(10);
    ctx.set_visuals(visuals);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveViewMode {
    Details,
    Thumbnails,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClipboardOp {
    Copy,
    Cut,
}

#[derive(Debug, Clone)]
struct FileClipboard {
    op: ClipboardOp,
    paths: Vec<PathBuf>,
}

const PENDING_NEW_FOLDER_NAME: &str = "__rustdir_pending_new_folder__";

fn unique_new_folder_name(parent: &std::path::Path) -> String {
    let base = "New Folder";
    if !parent.join(base).exists() {
        return base.to_string();
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base} ({n})");
        if !parent.join(&candidate).exists() {
            return candidate;
        }
        n += 1;
    }
}

#[derive(Debug, Clone)]
struct InlineRenameState {
    target: PathBuf,
    input: String,
    just_started: bool,
    is_new_folder: bool,
}

fn stem_char_len(name: &str) -> usize {
    if let Some(dot_idx) = name.rfind('.') {
        if dot_idx > 0 {
            return name[..dot_idx].chars().count();
        }
    }
    name.chars().count()
}

fn show_inline_rename_edit(
    ui: &mut egui::Ui,
    rename: &mut InlineRenameState,
    is_dir: bool,
    width: f32,
    actions: &mut Vec<PendingAction>,
) {
    let id = ui.scope_id().with(("inline_rename", &rename.target));
    let edit = egui::TextEdit::singleline(&mut rename.input)
        .id(id)
        .desired_width(width.max(40.0))
        .margin(egui::Margin::symmetric(4, 1))
        .font(egui::FontId::proportional(13.0));
    let resp = ui.add(edit);

    if rename.just_started {
        resp.request_focus();
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), resp.id) {
            let sel_end = if is_dir {
                rename.input.chars().count()
            } else {
                stem_char_len(&rename.input)
            };
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(sel_end),
            )));
            state.store(ui.ctx(), resp.id);
        }
        rename.just_started = false;
    }

    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
    let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));

    if esc {
        actions.push(PendingAction::CancelRename);
    } else if enter || resp.lost_focus() {
        actions.push(PendingAction::CommitRename {
            target: rename.target.clone(),
            new_name: rename.input.clone(),
        });
    }
}

#[derive(Debug, Clone)]
enum ActiveModal {
    NewFile { input: String },
    ReplaceConfirm {
        archive: PathBuf,
        into_subfolder: bool,
        conflicts: Vec<String>,
    },
    ExtractPrompt {
        archive: PathBuf,
        pos: Option<egui::Pos2>,
    },
    MediaInfo(MediaInfoState),
    Shortcuts,
}

#[derive(Debug, Clone)]
struct MediaInfoState {
    file_name: String,
    sections: Arc<Mutex<Option<Vec<(String, Vec<(String, String)>)>>>>,
}

#[derive(Debug, Clone)]
enum UndoAction {
    Trash(Vec<PathBuf>),
    Move(Vec<(PathBuf, PathBuf)>),
    Rename { from: PathBuf, to: PathBuf },
    Extract(Vec<PathBuf>),
}

enum ArchiveJobResult {
    Compressed(String),
    Extracted {
        msg: String,
        created_paths: Vec<PathBuf>,
    },
}

enum ArchiveQueueJob {
    Extract {
        archive: PathBuf,
        into_subfolder: bool,
    },
    Compress {
        sources: Vec<PathBuf>,
        dest_dir: Option<PathBuf>,
    },
}

enum FsBgJob {
    Trash(Vec<PathBuf>),
    Undo(UndoEntry),
}

enum FsBgOutcome {
    Trashed {
        msg: String,
        targets: Vec<PathBuf>,
    },
    Undid(String),
}

struct RiverRow {
    start: usize,
    end: usize,
    height: f32,
    widths: Vec<f32>,
    y: f32,
}

#[derive(Default)]
struct RiverLayoutCache {
    entries_ptr: usize,
    entries_len: usize,
    pending_new_folder: Option<(PathBuf, String)>,
    row_inner_w_bits: u32,
    thumb_size_bits: u32,
    thumb_cache_gen: u64,
    rows: Vec<RiverRow>,
}

struct TransferJobResult {
    is_move: bool,
    clear_clipboard: bool,
    count: usize,
    dest_dir: PathBuf,
    expected_moves: Vec<(PathBuf, PathBuf)>,
}

#[derive(Debug, Clone)]
struct UndoEntry {
    label: String,
    action: UndoAction,
    created_at: std::time::Instant,
}

#[derive(Debug, Clone)]
enum PendingAction {
    Navigate(PathBuf),
    Open(PathBuf),
    OpenInNewTab(PathBuf),
    Copy(Vec<PathBuf>),
    Cut(Vec<PathBuf>),
    Paste(PathBuf),
    StartRename(PathBuf),
    CommitRename { target: PathBuf, new_name: String },
    CancelRename,
    StartNewFolder,
    StartNewFile,
    RequestTrash(Vec<PathBuf>),
    CopyPath(PathBuf),
    MoveTo(Vec<PathBuf>, PathBuf),
    CopyTo(Vec<PathBuf>, PathBuf),
    Undo,
    ShellVerb(PathBuf, &'static str),
    OpenInExplorer(PathBuf),
    OpenInTerminal(PathBuf),
    ShowMediaInfo(PathBuf),
    CompressToZip(Vec<PathBuf>, Option<PathBuf>),
    CreateShortcuts(Vec<PathBuf>, PathBuf),
    ExtractArchive {
        archive: PathBuf,
        into_subfolder: bool,
    },
    CheckForUpdates,
    DownloadUpdate(UpdateInfo),
    OpenRecycleBin,
    Refresh,
    SetFavorite(Vec<PathBuf>, bool),
}

#[derive(Debug, Clone)]
struct TabState {
    id: u64,
    pinned: bool,
    current_path: PathBuf,
    history: Vec<PathBuf>,
    history_index: usize,
    entries: std::sync::Arc<Vec<FileEntry>>,
    selected: HashSet<PathBuf>,
    last_clicked: Option<PathBuf>,
    filter: String,
    recursive_search: bool,
    ancestor_columns: std::sync::Arc<Vec<(PathBuf, Vec<FileEntry>)>>,
}

impl TabState {
    fn new(id: u64, path: PathBuf, pinned: bool) -> Self {
        Self {
            id,
            pinned,
            current_path: path.clone(),
            history: vec![path],
            history_index: 0,
            entries: std::sync::Arc::new(Vec::new()),
            selected: HashSet::new(),
            last_clicked: None,
            filter: String::new(),
            recursive_search: false,
            ancestor_columns: std::sync::Arc::new(Vec::new()),
        }
    }

    fn folder_name(&self) -> String {
        self.current_path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| self.current_path.to_string_lossy().to_string())
    }

    fn title(&self) -> String {
        let cur = self
            .current_path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty());
        let parent = self
            .current_path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty());

        match (parent, cur) {
            (Some(p), Some(c)) => format!("{p}/{c}"),
            (None, Some(c)) => {
                if let Some(root) = self.current_path.parent() {
                    let r = root.to_string_lossy();
                    let r = r.trim_end_matches('\\');
                    format!("{r}/{c}")
                } else {
                    c.to_string()
                }
            }
            _ => self.current_path.to_string_lossy().to_string(),
        }
    }
}

fn highlighted_name_job(
    icon: &str,
    name: &str,
    query: &str,
    base_color: egui::Color32,
    is_selected: bool,
    pal: &Palette,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let font_id = egui::FontId::proportional(12.5);
    let normal_fmt = egui::TextFormat {
        font_id: font_id.clone(),
        color: base_color,
        ..Default::default()
    };

    if query.trim().is_empty() {
        let mut full = String::with_capacity(icon.len() + 1 + name.len());
        if !icon.is_empty() {
            full.push_str(icon);
            full.push(' ');
        }
        full.push_str(name);
        job.append(&full, 0.0, normal_fmt);
        return job;
    }

    if !icon.is_empty() {
        job.append(icon, 0.0, normal_fmt.clone());
        job.append(" ", 0.0, normal_fmt.clone());
    } else {
        job.append(" ", 0.0, normal_fmt.clone());
    }

    let matched_indices: Vec<usize> = fuzzy_match_indices(query, name)
        .map(|(_, idxs)| idxs)
        .unwrap_or_default();

    if matched_indices.is_empty() {
        job.append(name, 0.0, normal_fmt);
        return job;
    }

    let match_bg = if is_selected {
        pal.match_bg_selected
    } else {
        pal.match_bg_normal
    };
    let match_fg = pal.match_fg;
    let match_fmt = egui::TextFormat {
        font_id,
        color: match_fg,
        background: match_bg,
        ..Default::default()
    };

    let mut run = String::new();
    let mut run_is_match = false;
    let mut match_cursor = 0usize;
    for (idx, ch) in name.chars().enumerate() {
        while match_cursor < matched_indices.len() && matched_indices[match_cursor] < idx {
            match_cursor += 1;
        }
        let is_m = match_cursor < matched_indices.len() && matched_indices[match_cursor] == idx;
        if idx == 0 {
            run_is_match = is_m;
            run.push(ch);
        } else if is_m == run_is_match {
            run.push(ch);
        } else {
            job.append(
                &run,
                0.0,
                if run_is_match {
                    match_fmt.clone()
                } else {
                    normal_fmt.clone()
                },
            );
            run.clear();
            run.push(ch);
            run_is_match = is_m;
        }
    }
    if !run.is_empty() {
        job.append(
            &run,
            0.0,
            if run_is_match { match_fmt } else { normal_fmt },
        );
    }

    job
}

fn sync_badge(
    status: CloudSyncStatus,
    pal: &Palette,
) -> Option<(&'static str, egui::Color32, &'static str)> {
    match status {
        CloudSyncStatus::None => None,
        CloudSyncStatus::Synced => Some((
            "✓",
            pal.sync_synced,
            "Google Drive / Cloud: Synced locally",
        )),
        CloudSyncStatus::Syncing => Some((
            "↻",
            pal.sync_syncing,
            "Google Drive / Cloud: Uploading / Syncing...",
        )),
        CloudSyncStatus::CloudOnly => Some((
            "☁",
            pal.sync_cloud,
            "Google Drive / Cloud: Online-only",
        )),
    }
}

fn entry_icon(entry: &FileEntry) -> &'static str {
    if entry.is_dir {
        return "📁";
    }
    match entry.extension.as_str() {
        "rs" | "py" | "js" | "ts" | "c" | "cpp" | "h" | "go" | "java" => "💻",
        "toml" | "json" | "yaml" | "yml" | "xml" | "ini" => "⚙",
        "md" | "txt" | "log" | "csv" => "📝",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" => "🖼",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" | "wma" => "🎵",
        "mp4" | "mkv" | "avi" | "mov" => "🎬",
        "zip" | "7z" | "rar" | "tar" | "gz" => "📦",
        "exe" | "msi" | "bat" | "ps1" => "⚡",
        "pdf" => "📕",
        _ => "📄",
    }
}

fn session_file_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("rustdir").join("session.txt"))
}

pub struct WindowPrefs {
    pub maximized: bool,
    pub size: [f32; 2],
    pub pos: Option<[f32; 2]>,
}

impl Default for WindowPrefs {
    fn default() -> Self {
        Self {
            maximized: true,
            size: [1240.0, 760.0],
            pos: None,
        }
    }
}

pub fn load_window_prefs() -> WindowPrefs {
    let Some(path) = session_file_path() else {
        return WindowPrefs::default();
    };
    let Ok(content) = std::fs::read_to_string(path) else {
        return WindowPrefs::default();
    };
    let mut prefs = WindowPrefs::default();
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("win_maximized=") {
            prefs.maximized = rest.trim() == "1" || rest.trim().eq_ignore_ascii_case("true");
        } else if let Some(rest) = line.strip_prefix("win_size=") {
            if let Some((w, h)) = rest.split_once(',') {
                if let (Ok(w), Ok(h)) = (w.trim().parse::<f32>(), h.trim().parse::<f32>()) {
                    prefs.size = [w.max(820.0), h.max(520.0)];
                }
            }
        } else if let Some(rest) = line.strip_prefix("win_pos=") {
            if let Some((x, y)) = rest.split_once(',') {
                if let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                    prefs.pos = Some([x, y]);
                }
            }
        }
    }
    prefs
}

struct SessionData {
    tabs: Vec<TabState>,
    active_tab: usize,
    tabs_width: f32,
    pinned_height: f32,
    name_col_width: f32,
    thumb_size: f32,
    theme: ThemeMode,
    window: WindowPrefs,
    path_sorts: HashMap<PathBuf, (SortBy, SortOrder)>,
    path_views: HashMap<PathBuf, ActiveViewMode>,
    favorites: HashSet<PathBuf>,
}

fn sort_to_str(by: SortBy, order: SortOrder) -> (&'static str, &'static str) {
    let b = match by {
        SortBy::Name => "name",
        SortBy::Size => "size",
        SortBy::Modified => "modified",
        SortBy::Created => "created",
    };
    let o = match order {
        SortOrder::Asc => "asc",
        SortOrder::Desc => "desc",
    };
    (b, o)
}

fn str_to_sort(by: &str, order: &str) -> Option<(SortBy, SortOrder)> {
    let b = match by.trim() {
        "name" => SortBy::Name,
        "size" => SortBy::Size,
        "modified" => SortBy::Modified,
        "created" => SortBy::Created,
        _ => return None,
    };
    let o = match order.trim() {
        "asc" => SortOrder::Asc,
        "desc" => SortOrder::Desc,
        _ => return None,
    };
    Some((b, o))
}

fn save_session_to(
    path: &Path,
    tabs: &[TabState],
    active_tab: usize,
    tabs_width: f32,
    pinned_height: f32,
    name_col_width: f32,
    thumb_size: f32,
    theme: ThemeMode,
    window: &WindowPrefs,
    path_sorts: &HashMap<PathBuf, (SortBy, SortOrder)>,
    path_views: &HashMap<PathBuf, ActiveViewMode>,
    favorites: &HashSet<PathBuf>,
) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let max_flag = if window.maximized { 1 } else { 0 };
    let theme_str = theme.as_str();
    let mut out = format!(
        "active={active_tab}\ntabs_width={tabs_width:.1}\npinned_height={pinned_height:.1}\nname_col_width={name_col_width:.1}\nthumb_size={thumb_size:.1}\ntheme={theme_str}\nwin_maximized={max_flag}\nwin_size={:.1},{:.1}\n",
        window.size[0], window.size[1]
    );
    if let Some([x, y]) = window.pos {
        out.push_str(&format!("win_pos={x:.1},{y:.1}\n"));
    }
    for tab in tabs {
        let pin = if tab.pinned { 1 } else { 0 };
        out.push_str(&format!("tab|{pin}|{}\n", tab.current_path.display()));
    }
    for (dir, (by, ord)) in path_sorts {
        let (b, o) = sort_to_str(*by, *ord);
        out.push_str(&format!("sort|{b}|{o}|{}\n", dir.display()));
    }
    for (dir, mode) in path_views {
        let v = match mode {
            ActiveViewMode::Details => "details",
            ActiveViewMode::Thumbnails => "thumbnails",
        };
        out.push_str(&format!("view|{v}|{}\n", dir.display()));
    }
    let mut sorted_favs: Vec<_> = favorites.iter().collect();
    sorted_favs.sort();
    for fav in sorted_favs {
        out.push_str(&format!("fav|{}\n", fav.display()));
    }
    let _ = std::fs::write(path, out);
}

fn load_session_from(path: &Path) -> Option<SessionData> {
    let content = std::fs::read_to_string(path).ok()?;
    let mut active_tab = 0usize;
    let mut tabs_width = 150.0f32;
    let mut pinned_height = 48.0f32;
    let mut name_col_width = 320.0f32;
    let mut thumb_size = 132.0f32;
    let mut theme = ThemeMode::Dark;
    let mut window = WindowPrefs::default();
    let mut tabs = Vec::new();
    let mut path_sorts = HashMap::new();
    let mut path_views = HashMap::new();
    let mut favorites = HashSet::new();
    let mut next_id = 1u64;

    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("active=") {
            if let Ok(idx) = rest.trim().parse::<usize>() {
                active_tab = idx;
            }
        } else if let Some(rest) = line.strip_prefix("tabs_width=") {
            if let Ok(w) = rest.trim().parse::<f32>() {
                tabs_width = w.clamp(100.0, 420.0);
            }
        } else if let Some(rest) = line.strip_prefix("pinned_height=") {
            if let Ok(h) = rest.trim().parse::<f32>() {
                pinned_height = h.clamp(28.0, 400.0);
            }
        } else if let Some(rest) = line.strip_prefix("name_col_width=") {
            if let Ok(w) = rest.trim().parse::<f32>() {
                name_col_width = w.clamp(140.0, 900.0);
            }
        } else if let Some(rest) = line.strip_prefix("thumb_size=") {
            if let Ok(s) = rest.trim().parse::<f32>() {
                thumb_size = s.clamp(80.0, 320.0);
            }
        } else if let Some(rest) = line.strip_prefix("theme=") {
            if let Some(t) = ThemeMode::from_str(rest) {
                theme = t;
            }
        } else if let Some(rest) = line.strip_prefix("view|") {
            if let Some((v_str, dir)) = rest.split_once('|') {
                let mode = if v_str.trim() == "thumbnails" {
                    ActiveViewMode::Thumbnails
                } else {
                    ActiveViewMode::Details
                };
                path_views.insert(PathBuf::from(dir.trim()), mode);
            }
        } else if let Some(rest) = line.strip_prefix("win_maximized=") {
            window.maximized = rest.trim() == "1" || rest.trim().eq_ignore_ascii_case("true");
        } else if let Some(rest) = line.strip_prefix("win_size=") {
            if let Some((w, h)) = rest.split_once(',') {
                if let (Ok(w), Ok(h)) = (w.trim().parse::<f32>(), h.trim().parse::<f32>()) {
                    window.size = [w.max(820.0), h.max(520.0)];
                }
            }
        } else if let Some(rest) = line.strip_prefix("win_pos=") {
            if let Some((x, y)) = rest.split_once(',') {
                if let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>()) {
                    window.pos = Some([x, y]);
                }
            }
        } else if let Some(rest) = line.strip_prefix("tab|") {
            if let Some((pin_str, dir_str)) = rest.split_once('|') {
                let pinned = pin_str.trim() == "1";
                let dir = PathBuf::from(dir_str.trim());
                if dir.is_dir() && !tabs.iter().any(|t: &TabState| t.current_path == dir) {
                    tabs.push(TabState::new(next_id, dir, pinned));
                    next_id += 1;
                }
            }
        } else if let Some(rest) = line.strip_prefix("sort|") {
            let mut parts = rest.splitn(3, '|');
            if let (Some(by), Some(ord), Some(dir)) = (parts.next(), parts.next(), parts.next()) {
                if let Some(pair) = str_to_sort(by, ord) {
                    path_sorts.insert(PathBuf::from(dir.trim()), pair);
                }
            }
        } else if let Some(rest) = line.strip_prefix("fav|") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                favorites.insert(PathBuf::from(trimmed));
            }
        }
    }

    if tabs.is_empty() {
        None
    } else {
        let clamped_active = active_tab.min(tabs.len() - 1);
        Some(SessionData {
            tabs,
            active_tab: clamped_active,
            tabs_width,
            pinned_height,
            name_col_width,
            thumb_size,
            theme,
            window,
            path_sorts,
            path_views,
            favorites,
        })
    }
}

fn default_user_dir() -> PathBuf {
    dirs::home_dir()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from(r"C:\"))
}

fn is_native_image_ext(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg")
}

fn is_ffmpeg_image_ext(ext: &str) -> bool {
    matches!(ext, "webp" | "gif" | "bmp" | "tiff" | "tif" | "avif" | "heic")
}

fn is_audio_cover_ext(ext: &str) -> bool {
    matches!(ext, "m4a" | "mp3" | "flac" | "ogg" | "opus" | "aac")
}

fn is_video_ext(ext: &str) -> bool {
    matches!(ext, "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v")
}

fn is_thumbnail_ext(ext: &str) -> bool {
    is_native_image_ext(ext)
        || is_ffmpeg_image_ext(ext)
        || is_audio_cover_ext(ext)
        || is_video_ext(ext)
}

fn run_ffmpeg_thumbnail(path: &Path, seek: Option<&str>) -> Option<image::DynamicImage> {
    static FFMPEG_MISSING: AtomicBool = AtomicBool::new(false);
    if FFMPEG_MISSING.load(Ordering::Relaxed) {
        return None;
    }
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-threads", "1"]);
    if let Some(s) = seek {
        cmd.args(["-noaccurate_seek", "-ss", s]);
    }
    cmd.arg("-i")
        .arg(path)
        .args([
            "-an",
            "-vframes",
            "1",
            "-vf",
            "scale=280:280:force_original_aspect_ratio=decrease",
            "-f",
            "image2pipe",
            "-vcodec",
            "png",
            "-compression_level",
            "0",
            "-",
        ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = match cmd.output() {
        Ok(o) => o,
        Err(e) => {
            if e.kind() == std::io::ErrorKind::NotFound {
                FFMPEG_MISSING.store(true, Ordering::Relaxed);
            }
            return None;
        }
    };
    if out.status.success() && !out.stdout.is_empty() {
        image::load_from_memory(&out.stdout).ok()
    } else {
        None
    }
}

fn extract_video_thumbnail(path: &Path) -> Option<image::DynamicImage> {
    run_ffmpeg_thumbnail(path, Some("00:00:01"))
        .or_else(|| run_ffmpeg_thumbnail(path, Some("00:00:00")))
}

fn extract_still_thumbnail(path: &Path) -> Option<image::DynamicImage> {
    run_ffmpeg_thumbnail(path, None)
}

fn decode_oriented_thumbnail(
    reader: image::ImageReader<std::io::BufReader<std::fs::File>>,
) -> Option<image::DynamicImage> {
    use image::ImageDecoder;
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let img = image::DynamicImage::from_decoder(decoder).ok()?;
    let mut thumb = img.thumbnail(280, 280);
    thumb.apply_orientation(orientation);
    Some(thumb)
}

fn oriented_image_dimensions(path: &Path) -> Option<(u32, u32)> {
    use image::ImageDecoder;
    use image::metadata::Orientation;

    let (w, h, orientation) = if let Ok(reader) = image::ImageReader::open(path)
        && let Ok(mut decoder) = reader.into_decoder()
    {
        let (w, h) = decoder.dimensions();
        let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        (w, h, orientation)
    } else if let Ok(reader) = image::ImageReader::open(path)
        && let Ok(reader) = reader.with_guessed_format()
        && let Ok(mut decoder) = reader.into_decoder()
    {
        let (w, h) = decoder.dimensions();
        let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        (w, h, orientation)
    } else {
        return None;
    };

    if matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    ) {
        Some((h, w))
    } else {
        Some((w, h))
    }
}

const THUMB_CACHE_MAGIC: &[u8; 4] = b"RDT1";
const MAX_MEM_THUMBS: usize = 512;
const MEM_THUMB_EVICT_TARGET: usize = 448;
const MAX_THUMBS_PER_FRAME: usize = 12;
const MAX_DISK_THUMB_BYTES: u64 = 256 * 1024 * 1024;
const DISK_THUMB_PRUNE_TARGET: u64 = 192 * 1024 * 1024;

fn prune_thumb_disk_cache(dir: &Path, max_bytes: u64, target_bytes: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
    let mut total: u64 = 0;
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("rgba") {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if !meta.is_file() {
                continue;
            }
            let len = meta.len();
            let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            total = total.saturating_add(len);
            files.push((path, len, modified));
        }
    }
    if total <= max_bytes {
        return;
    }
    files.sort_by_key(|(_, _, modified)| *modified);
    for (path, len, _) in files {
        if total <= target_bytes {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

fn evict_oldest_thumbs<V>(
    cache: &mut HashMap<PathBuf, V>,
    last_used: &mut HashMap<PathBuf, u64>,
    requested: &mut HashMap<PathBuf, (u64, Option<i64>)>,
    max_entries: usize,
    target_entries: usize,
) {
    if cache.len() <= max_entries {
        return;
    }
    let to_remove = cache.len().saturating_sub(target_entries);
    let mut entries: Vec<(PathBuf, u64)> = cache
        .keys()
        .map(|k| (k.clone(), last_used.get(k).copied().unwrap_or(0)))
        .collect();
    entries.sort_by_key(|(_, tick)| *tick);
    for (path, _) in entries.into_iter().take(to_remove) {
        cache.remove(&path);
        last_used.remove(&path);
        requested.remove(&path);
    }
}

fn read_thumb_cache(cache_path: &Path) -> Option<egui::ColorImage> {
    let bytes = std::fs::read(cache_path).ok()?;
    if bytes.len() < 12 || &bytes[0..4] != THUMB_CACHE_MAGIC {
        return None;
    }
    let w = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    let h = u32::from_le_bytes(bytes[8..12].try_into().ok()?) as usize;
    if w == 0 || h == 0 || w > 512 || h > 512 {
        return None;
    }
    let expected = 12usize.checked_add(w.checked_mul(h)?.checked_mul(4)?)?;
    if bytes.len() != expected {
        return None;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [w, h],
        &bytes[12..],
    ))
}

fn write_thumb_cache(cache_path: &Path, img: &egui::ColorImage) {
    let [w, h] = img.resolution();
    let w = w as u32;
    let h = h as u32;
    let raw = img.as_raw();
    let mut out = Vec::with_capacity(12 + raw.len());
    out.extend_from_slice(THUMB_CACHE_MAGIC);
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(raw);
    let _ = std::fs::write(cache_path, out);
}

#[cfg(windows)]
fn load_shell_thumbnail(path: &Path, max_dim: i32) -> Option<egui::ColorImage> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
        GetDIBits, GetObjectW, HGDIOBJ, ReleaseDC,
    };
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY,
    };
    use windows::core::PCWSTR;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let hbmp = factory
            .GetImage(
                SIZE {
                    cx: max_dim,
                    cy: max_dim,
                },
                SIIGBF_THUMBNAILONLY,
            )
            .ok()?;
        if hbmp.is_invalid() {
            return None;
        }

        let mut bm = BITMAP::default();
        let got_obj = GetObjectW(
            HGDIOBJ(hbmp.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some((&mut bm as *mut BITMAP).cast()),
        );
        let w = bm.bmWidth;
        let h = bm.bmHeight.abs();
        if got_obj == 0 || w <= 0 || h <= 0 || w > 1024 || h > 1024 {
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            return None;
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        let hdc = GetDC(None);
        let lines = GetDIBits(
            hdc,
            hbmp,
            0,
            h as u32,
            Some(buf.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        let _ = ReleaseDC(None, hdc);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));

        if lines == 0 {
            return None;
        }

        // Convert BGRA -> RGBA and guard against GDI returning all-zero alpha on opaque bitmaps.
        let mut any_nonzero_alpha = false;
        for px in buf.chunks_exact_mut(4) {
            px.swap(0, 2);
            if px[3] != 0 {
                any_nonzero_alpha = true;
            }
        }
        if !any_nonzero_alpha {
            for px in buf.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }

        Some(egui::ColorImage::from_rgba_unmultiplied(
            [w as usize, h as usize],
            &buf,
        ))
    }
}

fn load_thumbnail_image(path: &Path) -> Option<image::DynamicImage> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if is_video_ext(&ext) {
        return extract_video_thumbnail(path);
    }
    if is_ffmpeg_image_ext(&ext) || is_audio_cover_ext(&ext) {
        return extract_still_thumbnail(path);
    }
    let too_big = std::fs::metadata(path).is_ok_and(|m| m.len() > 50 * 1024 * 1024);
    if !too_big {
        if let Ok(reader) = image::ImageReader::open(path)
            && let Some(thumb) = decode_oriented_thumbnail(reader)
        {
            return Some(thumb);
        }
        if let Ok(reader) = image::ImageReader::open(path)
            && let Ok(reader) = reader.with_guessed_format()
            && let Some(thumb) = decode_oriented_thumbnail(reader)
        {
            return Some(thumb);
        }
    }
    extract_still_thumbnail(path)
}

fn format_duration_secs(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return String::new();
    }
    let total_ms = (secs * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_s = total_ms / 1000;
    let s = total_s % 60;
    let m = (total_s / 60) % 60;
    let h = total_s / 3600;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}.{ms:03}")
    } else {
        format!("{m:02}:{s:02}.{ms:03}")
    }
}

fn format_bitrate(bps_str: &str) -> Option<String> {
    let bps: f64 = bps_str.trim().parse().ok()?;
    if bps <= 0.0 {
        return None;
    }
    if bps >= 1_000_000.0 {
        Some(format!("{:.2} Mbps", bps / 1_000_000.0))
    } else {
        Some(format!("{:.0} kbps", bps / 1_000.0))
    }
}

fn format_fps(rate_str: &str) -> Option<String> {
    let (num_s, den_s) = rate_str.trim().split_once('/')?;
    let num: f64 = num_s.parse().ok()?;
    let den: f64 = den_s.parse().ok()?;
    if den <= 0.0 || num <= 0.0 {
        return None;
    }
    let fps = num / den;
    if (fps - fps.round()).abs() < 0.01 {
        Some(format!("{:.0} fps", fps.round()))
    } else {
        Some(format!("{fps:.3} fps"))
    }
}

fn parse_ffprobe_sections(stdout: &str, ext: &str) -> Vec<(String, Vec<(String, String)>)> {
    #[derive(Default)]
    struct Block {
        kind: String,
        kv: HashMap<String, String>,
    }

    let mut blocks: Vec<Block> = Vec::new();
    let mut cur: Option<Block> = None;
    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        if line == "[FORMAT]" || line == "[STREAM]" {
            cur = Some(Block {
                kind: line.to_string(),
                kv: HashMap::new(),
            });
        } else if line == "[/FORMAT]" || line == "[/STREAM]" {
            if let Some(b) = cur.take() {
                blocks.push(b);
            }
        } else if let Some(b) = cur.as_mut()
            && let Some((k, v)) = line.split_once('=')
        {
            let val = v.trim();
            if !val.is_empty() && val != "N/A" {
                b.kv.insert(k.trim().to_string(), val.to_string());
            }
        }
    }

    let mut sections = Vec::new();
    let is_still_img = is_native_image_ext(ext) || is_ffmpeg_image_ext(ext);
    let mut vid_idx = 0usize;
    let mut aud_idx = 0usize;

    for b in &blocks {
        if b.kind == "[FORMAT]" {
            let mut rows = Vec::new();
            if let Some(fmt) = b
                .kv
                .get("format_long_name")
                .or_else(|| b.kv.get("format_name"))
            {
                rows.push(("Container".to_string(), fmt.clone()));
            }
            if !is_still_img
                && let Some(dur) = b.kv.get("duration").and_then(|d| d.parse::<f64>().ok())
            {
                rows.push(("Duration".to_string(), format_duration_secs(dur)));
            }
            if let Some(br) = b.kv.get("bit_rate").and_then(|s| format_bitrate(s)) {
                rows.push(("Bitrate".to_string(), br));
            }
            if !rows.is_empty() {
                sections.push(("Format".to_string(), rows));
            }
        } else if b.kind == "[STREAM]" {
            let codec_type = b.kv.get("codec_type").map(String::as_str).unwrap_or("");
            let codec = b
                .kv
                .get("codec_long_name")
                .or_else(|| b.kv.get("codec_name"))
                .cloned();
            let mut rows = Vec::new();
            match codec_type {
                "video" => {
                    vid_idx += 1;
                    if let Some(c) = codec {
                        rows.push(("Codec".to_string(), c));
                    }
                    if let (Some(w), Some(h)) = (b.kv.get("width"), b.kv.get("height")) {
                        let rotated = b
                            .kv
                            .get("TAG:rotate")
                            .or_else(|| b.kv.get("rotation"))
                            .is_some_and(|r| {
                                matches!(r.trim(), "90" | "-90" | "270" | "-270")
                            });
                        let res = if rotated {
                            format!("{h} x {w}")
                        } else {
                            format!("{w} x {h}")
                        };
                        rows.push(("Resolution".to_string(), res));
                    }
                    if !is_still_img
                        && let Some(fps) = b.kv.get("r_frame_rate").and_then(|s| format_fps(s))
                    {
                        rows.push(("Frame rate".to_string(), fps));
                    }
                    if let Some(pix) = b.kv.get("pix_fmt") {
                        rows.push(("Pixel format".to_string(), pix.clone()));
                    }
                    if let Some(br) = b.kv.get("bit_rate").and_then(|s| format_bitrate(s)) {
                        rows.push(("Bitrate".to_string(), br));
                    }
                    let title = if is_still_img {
                        "Image".to_string()
                    } else if vid_idx > 1 {
                        format!("Video #{vid_idx}")
                    } else {
                        "Video".to_string()
                    };
                    if !rows.is_empty() {
                        sections.push((title, rows));
                    }
                }
                "audio" => {
                    aud_idx += 1;
                    if let Some(c) = codec {
                        rows.push(("Codec".to_string(), c));
                    }
                    if let Some(sr) = b.kv.get("sample_rate") {
                        rows.push(("Sample rate".to_string(), format!("{sr} Hz")));
                    }
                    if let Some(ch) = b.kv.get("channels") {
                        let ch_str = if let Some(layout) = b.kv.get("channel_layout") {
                            format!("{ch} ({layout})")
                        } else {
                            ch.clone()
                        };
                        rows.push(("Channels".to_string(), ch_str));
                    }
                    if let Some(br) = b.kv.get("bit_rate").and_then(|s| format_bitrate(s)) {
                        rows.push(("Bitrate".to_string(), br));
                    }
                    let title = if aud_idx > 1 {
                        format!("Audio #{aud_idx}")
                    } else {
                        "Audio".to_string()
                    };
                    if !rows.is_empty() {
                        sections.push((title, rows));
                    }
                }
                "subtitle" => {
                    if let Some(c) = codec {
                        rows.push(("Codec".to_string(), c));
                    }
                    if let Some(lang) = b.kv.get("TAG:language") {
                        rows.push(("Language".to_string(), lang.clone()));
                    }
                    if !rows.is_empty() {
                        sections.push(("Subtitle".to_string(), rows));
                    }
                }
                _ => {}
            }
        }
    }
    sections
}

fn probe_media_info(path: &Path) -> Vec<(String, Vec<(String, String)>)> {
    let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let mut file_rows = vec![
        ("Name".to_string(), name),
        ("Path".to_string(), path.to_string_lossy().to_string()),
    ];
    if !ext.is_empty() {
        file_rows.push(("Type".to_string(), ext.to_uppercase()));
    }
    if let Ok(meta) = std::fs::metadata(path) {
        file_rows.push((
            "Size".to_string(),
            format!("{} ({} bytes)", fs_ops::format_size(meta.len()), meta.len()),
        ));
        if let Ok(mod_t) = meta.modified() {
            let dt: chrono::DateTime<chrono::Local> = mod_t.into();
            file_rows.push(("Modified".to_string(), dt.format("%Y-%m-%d %H:%M:%S").to_string()));
        }
    }
    sections.push(("File".to_string(), file_rows));

    let mut cmd = std::process::Command::new("ffprobe");
    cmd.args(["-v", "error", "-show_format", "-show_streams", "-of", "default"])
        .arg(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let probed = cmd
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| parse_ffprobe_sections(&String::from_utf8_lossy(&o.stdout), &ext))
        .unwrap_or_default();

    let has_resolution = probed
        .iter()
        .any(|(_, rows)| rows.iter().any(|(k, _)| k == "Resolution"));
    sections.extend(probed);

    if is_native_image_ext(&ext) {
        if let Some((ow, oh)) = oriented_image_dimensions(path) {
            let res_str = format!("{ow} x {oh}");
            if let Some(val) = sections
                .iter_mut()
                .flat_map(|(_, rows)| rows.iter_mut())
                .find_map(|(k, v)| (k == "Resolution").then_some(v))
            {
                *val = res_str;
            } else {
                sections.push((
                    "Image".to_string(),
                    vec![("Resolution".to_string(), res_str)],
                ));
            }
        }
    } else if !has_resolution
        && is_ffmpeg_image_ext(&ext)
        && let Some((w, h)) = oriented_image_dimensions(path)
    {
        sections.push((
            "Image".to_string(),
            vec![("Resolution".to_string(), format!("{w} x {h}"))],
        ));
    }
    sections
}

struct WorkStack<T> {
    state: Mutex<(VecDeque<T>, bool)>,
    cvar: Condvar,
}

impl<T> WorkStack<T> {
    fn new() -> Self {
        Self {
            state: Mutex::new((VecDeque::new(), false)),
            cvar: Condvar::new(),
        }
    }

    fn push_batch_lifo(&self, items: Vec<T>) {
        if items.is_empty() {
            return;
        }
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        if guard.1 {
            return;
        }
        for item in items.into_iter().rev() {
            guard.0.push_back(item);
        }
        self.cvar.notify_all();
    }

    fn clear(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.0.clear();
        }
    }

    fn close(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.1 = true;
            guard.0.clear();
            self.cvar.notify_all();
        }
    }

    fn pop(&self) -> Option<T> {
        let mut guard = self.state.lock().ok()?;
        loop {
            if let Some(item) = guard.0.pop_back() {
                return Some(item);
            }
            if guard.1 {
                return None;
            }
            guard = self.cvar.wait(guard).ok()?;
        }
    }
}

struct DropMenuState {
    sources: Vec<PathBuf>,
    dest: PathBuf,
    pos: egui::Pos2,
}

pub struct FileManagerApp {
    tabs: Vec<TabState>,
    active_tab: usize,
    next_tab_id: u64,
    closed_tabs: Vec<(PathBuf, bool)>,

    drives: Vec<DriveInfo>,
    drives_rx: Receiver<Vec<DriveInfo>>,
    drive_watch_stop: Arc<AtomicBool>,
    show_hidden: bool,
    sort_by: SortBy,
    sort_order: SortOrder,

    editing_path: bool,
    path_input: String,
    focus_filter: bool,
    focus_path: bool,
    scroll_to_selected: bool,

    clipboard: Option<FileClipboard>,
    modal: Option<ActiveModal>,
    undo_stack: Vec<UndoEntry>,
    show_undo_toast: bool,
    status_message: String,
    status_is_error: bool,

    search_gen: Arc<AtomicU64>,
    search_rx: Option<Receiver<(u64, usize, Vec<FileEntry>)>>,

    folder_sizes: HashMap<PathBuf, u64>,
    folder_sizes_gen: u64,
    folder_size_requested: HashSet<PathBuf>,
    dir_size_queue: Arc<WorkStack<PathBuf>>,
    dir_size_rx: Receiver<(PathBuf, u64)>,

    thumb_cache: HashMap<PathBuf, egui::TextureHandle>,
    thumb_cache_gen: u64,
    thumb_last_used: HashMap<PathBuf, u64>,
    thumb_tick: u64,
    thumb_requested: HashMap<PathBuf, (u64, Option<i64>)>,
    thumb_retry: HashMap<PathBuf, (u8, Option<std::time::Instant>)>,
    thumb_queue: Arc<WorkStack<PathBuf>>,
    thumb_rx: Receiver<(PathBuf, Option<egui::ColorImage>)>,
    egui_ctx: egui::Context,
    session_save_due: std::cell::Cell<Option<std::time::Instant>>,
    view_mode: ActiveViewMode,

    river_cache: RiverLayoutCache,
    ancestor_dir_cache: HashMap<
        PathBuf,
        (
            Option<std::time::SystemTime>,
            bool,
            SortBy,
            SortOrder,
            Vec<FileEntry>,
        ),
    >,
    selection_summary_cache: Option<(u64, usize, u64, usize, u64)>,

    dir_watcher: fs_ops::DirWatcher,
    dir_dirty: Arc<AtomicBool>,

    tabs_width: f32,
    pinned_height: f32,
    name_col_width: f32,
    thumb_size: f32,
    theme: ThemeMode,
    window_prefs: WindowPrefs,
    path_sorts: HashMap<PathBuf, (SortBy, SortOrder)>,
    path_views: HashMap<PathBuf, ActiveViewMode>,
    favorites: HashSet<PathBuf>,

    drag_payload: Option<Vec<PathBuf>>,
    dragging_tab_id: Option<u64>,
    drop_menu: Option<DropMenuState>,
    inline_rename: Option<InlineRenameState>,
    marquee_start: Option<egui::Pos2>,
    marquee_button: Option<egui::PointerButton>,
    marquee_base_selected: HashSet<PathBuf>,

    last_auto_check: std::time::Instant,
    last_dir_mtime: Option<std::time::SystemTime>,
    archive_rx: Option<Receiver<Result<ArchiveJobResult, String>>>,
    archive_queue: VecDeque<ArchiveQueueJob>,
    transfer_rx: Option<Receiver<Result<TransferJobResult, String>>>,
    transfer_queue: VecDeque<(bool, bool, Vec<PathBuf>, PathBuf)>,
    fs_job_rx: Option<Receiver<Result<FsBgOutcome, String>>>,
    fs_job_queue: VecDeque<FsBgJob>,
    task_progress_rx: Option<Receiver<TaskProgress>>,
    task_progress: Option<TaskProgress>,
    update_available: Option<UpdateInfo>,
    update_check_rx: Option<Receiver<(bool, Result<Option<UpdateInfo>, String>)>>,
    update_download_rx: Option<Receiver<Result<PathBuf, String>>>,
    ctrl_w_hold_start: Option<std::time::Instant>,
    ctrl_w_hold_triggered: bool,
}

impl FileManagerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.global_style_mut(|s| {
            s.animation_time = 0.0;
            s.interaction.tooltip_delay = 0.0;
        });

        let session = session_file_path()
            .and_then(|p| load_session_from(&p))
            .unwrap_or_else(|| SessionData {
                tabs: vec![TabState::new(1, default_user_dir(), false)],
                active_tab: 0,
                tabs_width: 150.0,
                pinned_height: 48.0,
                name_col_width: 320.0,
                thumb_size: 132.0,
                theme: ThemeMode::Dark,
                window: WindowPrefs::default(),
                path_sorts: HashMap::new(),
                path_views: HashMap::new(),
                favorites: HashSet::new(),
            });
        apply_theme(&cc.egui_ctx, session.theme);
        let tabs = session.tabs;
        let active_tab = session.active_tab;
        let next_tab_id = tabs.iter().map(|t| t.id).max().unwrap_or(0) + 1;
        let initial_path = tabs[active_tab].current_path.clone();
        let initial_drive_mask = fs_ops::drives_bitmask();
        let initial_drives = fs_ops::list_drives();
        let drive_watch_stop = Arc::new(AtomicBool::new(false));
        let watcher_stop = Arc::clone(&drive_watch_stop);
        let watcher_ctx = cc.egui_ctx.clone();
        let (drive_tx, drives_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut last_mask = initial_drive_mask;
            while !watcher_stop.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(200));
                if watcher_stop.load(Ordering::Relaxed) {
                    break;
                }
                let mask = fs_ops::drives_bitmask();
                if mask != last_mask {
                    last_mask = mask;
                    if drive_tx.send(fs_ops::list_drives()).is_err() {
                        break;
                    }
                    watcher_ctx.request_repaint();
                }
            }
        });
        let (init_sort_by, init_sort_order) = session
            .path_sorts
            .get(&initial_path)
            .copied()
            .unwrap_or((SortBy::Name, SortOrder::Asc));
        let init_view_mode = session
            .path_views
            .get(&initial_path)
            .copied()
            .unwrap_or(ActiveViewMode::Details);

        let dir_size_queue = Arc::new(WorkStack::<PathBuf>::new());
        let (worker_tx, dir_size_rx) = mpsc::channel::<(PathBuf, u64)>();
        let dir_workers = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4))
            .unwrap_or(4);
        for _ in 0..dir_workers {
            let q = Arc::clone(&dir_size_queue);
            let tx = worker_tx.clone();
            let ctx_rep = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                while let Some(dir) = q.pop() {
                    let sz = compute_dir_size(&dir);
                    if tx.send((dir, sz)).is_err() {
                        break;
                    }
                    ctx_rep.request_repaint();
                }
            });
        }
        drop(worker_tx);

        let thumb_cache_dir = dirs::data_local_dir().map(|d| d.join("RustDir").join("thumbs"));
        if let Some(dir) = &thumb_cache_dir {
            let _ = std::fs::create_dir_all(dir);
            let prune_dir = dir.clone();
            std::thread::spawn(move || {
                prune_thumb_disk_cache(&prune_dir, MAX_DISK_THUMB_BYTES, DISK_THUMB_PRUNE_TARGET);
            });
        }

        let thumb_queue = Arc::new(WorkStack::<PathBuf>::new());
        let (thumb_worker_tx, thumb_rx) = mpsc::channel::<(PathBuf, Option<egui::ColorImage>)>();
        let thumb_workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(4, 8);
        for _ in 0..thumb_workers {
            let q = Arc::clone(&thumb_queue);
            let tx = thumb_worker_tx.clone();
            let cache_dir = thumb_cache_dir.clone();
            let ctx_rep = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                #[cfg(windows)]
                let com_ok = unsafe {
                    use windows::Win32::System::Com::{
                        COINIT_DISABLE_OLE1DDE, COINIT_MULTITHREADED, CoInitializeEx,
                    };
                    CoInitializeEx(None, COINIT_MULTITHREADED | COINIT_DISABLE_OLE1DDE).is_ok()
                };

                let cache_path_for = |p: &Path| -> Option<PathBuf> {
                    let dir = cache_dir.as_ref()?;
                    let meta = std::fs::metadata(p).ok()?;
                    let mtime = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let mut h: u64 = 0xcbf29ce484222325;
                    for &b in b"v3:" {
                        h ^= b as u64;
                        h = h.wrapping_mul(0x100000001b3);
                    }
                    for &b in p.to_string_lossy().as_bytes() {
                        h ^= b as u64;
                        h = h.wrapping_mul(0x100000001b3);
                    }
                    for b in meta.len().to_le_bytes() {
                        h ^= b as u64;
                        h = h.wrapping_mul(0x100000001b3);
                    }
                    for b in mtime.to_le_bytes() {
                        h ^= b as u64;
                        h = h.wrapping_mul(0x100000001b3);
                    }
                    Some(dir.join(format!("{h:016x}.rgba")))
                };

                while let Some(path) = q.pop() {
                    let cache_path = cache_path_for(&path);
                    let color_img = if let Some(cached) = cache_path.as_deref().and_then(read_thumb_cache) {
                        Some(cached)
                    } else {
                        #[cfg(windows)]
                        let loaded = load_shell_thumbnail(&path, 280).or_else(|| {
                            load_thumbnail_image(&path).map(|thumb| {
                                let rgba = thumb.into_rgba8();
                                let size = [rgba.width() as usize, rgba.height() as usize];
                                egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
                            })
                        });
                        #[cfg(not(windows))]
                        let loaded = load_thumbnail_image(&path).map(|thumb| {
                            let rgba = thumb.into_rgba8();
                            let size = [rgba.width() as usize, rgba.height() as usize];
                            egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
                        });
                        if let (Some(img), Some(cp)) = (&loaded, &cache_path) {
                            write_thumb_cache(cp, img);
                        }
                        loaded
                    };

                    if tx.send((path, color_img)).is_err() {
                        break;
                    }
                    ctx_rep.request_repaint();
                }

                #[cfg(windows)]
                if com_ok {
                    unsafe {
                        windows::Win32::System::Com::CoUninitialize();
                    }
                }
            });
        }
        drop(thumb_worker_tx);

        let dir_dirty = Arc::new(AtomicBool::new(false));
        let dir_dirty_cb = Arc::clone(&dir_dirty);
        let dir_watcher_ctx = cc.egui_ctx.clone();
        let dir_watcher = fs_ops::DirWatcher::new(move || {
            dir_dirty_cb.store(true, Ordering::Release);
            dir_watcher_ctx.request_repaint();
        });

        let mut app = Self {
            tabs,
            active_tab,
            next_tab_id,
            drives: initial_drives,
            drives_rx,
            drive_watch_stop,
            show_hidden: false,
            sort_by: init_sort_by,
            sort_order: init_sort_order,
            editing_path: false,
            path_input: initial_path.to_string_lossy().to_string(),
            focus_filter: false,
            focus_path: false,
            scroll_to_selected: false,
            clipboard: None,
            modal: None,
            undo_stack: Vec::new(),
            show_undo_toast: false,
            status_message: "Ready".to_string(),
            status_is_error: false,
            search_gen: Arc::new(AtomicU64::new(0)),
            search_rx: None,
            folder_sizes: HashMap::new(),
            folder_sizes_gen: 0,
            folder_size_requested: HashSet::new(),
            dir_size_queue,
            dir_size_rx,
            thumb_cache: HashMap::new(),
            thumb_cache_gen: 0,
            thumb_last_used: HashMap::new(),
            thumb_tick: 0,
            thumb_requested: HashMap::new(),
            thumb_retry: HashMap::new(),
            thumb_queue,
            thumb_rx,
            egui_ctx: cc.egui_ctx.clone(),
            session_save_due: std::cell::Cell::new(None),
            view_mode: init_view_mode,
            river_cache: RiverLayoutCache::default(),
            ancestor_dir_cache: HashMap::new(),
            selection_summary_cache: None,
            dir_watcher,
            dir_dirty,
            tabs_width: session.tabs_width,
            pinned_height: session.pinned_height,
            name_col_width: session.name_col_width,
            thumb_size: session.thumb_size,
            theme: session.theme,
            window_prefs: session.window,
            path_sorts: session.path_sorts,
            path_views: session.path_views,
            favorites: session.favorites,
            drag_payload: None,
            dragging_tab_id: None,
            drop_menu: None,
            inline_rename: None,
            marquee_start: None,
            marquee_button: None,
            marquee_base_selected: HashSet::new(),
            last_auto_check: std::time::Instant::now(),
            last_dir_mtime: None,
            closed_tabs: Vec::new(),
            archive_rx: None,
            archive_queue: VecDeque::new(),
            transfer_rx: None,
            transfer_queue: VecDeque::new(),
            fs_job_rx: None,
            fs_job_queue: VecDeque::new(),
            task_progress_rx: None,
            task_progress: None,
            update_available: None,
            update_check_rx: None,
            update_download_rx: None,
            ctrl_w_hold_start: None,
            ctrl_w_hold_triggered: false,
        };

        app.reload_active_tab();
        app.start_update_check(cc.egui_ctx.clone(), false);
        app
    }

    fn palette(&self) -> &'static Palette {
        Palette::for_theme(self.theme)
    }

    fn tab(&self) -> &TabState {
        &self.tabs[self.active_tab]
    }

    fn tab_mut(&mut self) -> &mut TabState {
        &mut self.tabs[self.active_tab]
    }

    fn write_session(&self) {
        if let Some(path) = session_file_path() {
            save_session_to(
                &path,
                &self.tabs,
                self.active_tab,
                self.tabs_width,
                self.pinned_height,
                self.name_col_width,
                self.thumb_size,
                self.theme,
                &self.window_prefs,
                &self.path_sorts,
                &self.path_views,
                &self.favorites,
            );
        }
    }

    fn save_session(&self) {
        self.session_save_due.set(Some(std::time::Instant::now() + std::time::Duration::from_millis(200)));
        self.egui_ctx.request_repaint_after(std::time::Duration::from_millis(200));
    }

    fn flush_session_if_due(&self) {
        if self.session_save_due.get().is_some_and(|due| std::time::Instant::now() >= due) {
            self.session_save_due.set(None);
            self.write_session();
        }
    }

    fn apply_sort_for_current_path(&mut self) {
        let cur = &self.tabs[self.active_tab].current_path;
        let (by, ord) = self
            .path_sorts
            .get(cur)
            .copied()
            .unwrap_or((SortBy::Name, SortOrder::Asc));
        let view = self
            .path_views
            .get(cur)
            .copied()
            .or_else(|| {
                cur.ancestors()
                    .skip(1)
                    .find_map(|ancestor| self.path_views.get(ancestor).copied())
            })
            .unwrap_or(ActiveViewMode::Details);
        self.sort_by = by;
        self.sort_order = ord;
        self.view_mode = view;
    }

    fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_message = msg.into();
        self.status_is_error = is_error;
    }

    fn new_tab(&mut self, path: PathBuf, pinned: bool) {
        if let Some(existing_idx) = self.tabs.iter().position(|t| t.current_path == path) {
            self.tabs[existing_idx].filter.clear();
            self.tabs[existing_idx].recursive_search = false;
            self.switch_to_tab(existing_idx);
            self.reload_active_tab();
            return;
        }
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let tab = TabState::new(id, path, pinned);
        if pinned {
            let insert_at = self.tabs.iter().filter(|t| t.pinned).count();
            self.tabs.insert(insert_at, tab);
            self.active_tab = insert_at;
        } else {
            self.tabs.push(tab);
            self.active_tab = self.tabs.len() - 1;
        }
        self.editing_path = false;
        self.path_input = self.tab().current_path.to_string_lossy().to_string();
        self.reload_active_tab();
        self.write_session();
    }

    fn close_tab(&mut self, idx: usize, allow_pinned: bool) {
        if idx >= self.tabs.len() || (!allow_pinned && self.tabs[idx].pinned) {
            return;
        }
        self.closed_tabs
            .push((self.tabs[idx].current_path.clone(), self.tabs[idx].pinned));
        if self.closed_tabs.len() > 50 {
            self.closed_tabs.remove(0);
        }
        if self.tabs.len() <= 1 {
            let id = self.tabs[0].id;
            self.tabs[0] = TabState::new(id, default_user_dir(), false);
            self.active_tab = 0;
            self.editing_path = false;
            self.path_input = self.tab().current_path.to_string_lossy().to_string();
            self.reload_active_tab();
            self.save_session();
            return;
        }
        self.tabs.remove(idx);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        } else if self.active_tab > idx {
            self.active_tab -= 1;
        }
        self.editing_path = false;
        self.path_input = self.tab().current_path.to_string_lossy().to_string();
        self.reload_active_tab();
        self.save_session();
    }

    fn toggle_pin_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        let active_id = self.tabs[self.active_tab].id;
        let mut tab = self.tabs.remove(idx);
        tab.pinned = !tab.pinned;

        let insert_at = self.tabs.iter().filter(|t| t.pinned).count();
        self.tabs.insert(insert_at, tab);

        if let Some(new_active) = self.tabs.iter().position(|t| t.id == active_id) {
            self.active_tab = new_active;
        }
        self.save_session();
    }

    fn reopen_closed_tab(&mut self) {
        if let Some((path, pinned)) = self.closed_tabs.pop() {
            self.new_tab(path, pinned);
        }
    }

    fn close_other_tabs(&mut self, keep_idx: usize) {
        if keep_idx >= self.tabs.len() {
            return;
        }
        let keep_id = self.tabs[keep_idx].id;
        for t in &self.tabs {
            if !t.pinned && t.id != keep_id {
                self.closed_tabs.push((t.current_path.clone(), t.pinned));
            }
        }
        if self.closed_tabs.len() > 50 {
            let excess = self.closed_tabs.len() - 50;
            self.closed_tabs.drain(0..excess);
        }
        self.tabs.retain(|t| t.pinned || t.id == keep_id);
        if let Some(pos) = self.tabs.iter().position(|t| t.id == keep_id) {
            self.active_tab = pos;
        } else {
            self.active_tab = 0;
        }
        self.reload_active_tab();
        self.save_session();
    }

    fn switch_to_tab(&mut self, idx: usize) {
        if idx < self.tabs.len() && idx != self.active_tab {
            self.active_tab = idx;
            self.editing_path = false;
            self.path_input = self.tab().current_path.to_string_lossy().to_string();
            self.reload_active_tab();
            self.save_session();
        }
    }

    fn move_tab_to_slot(&mut self, from_idx: usize, insert_before_idx: usize) {
        if reorder_tabs_to_slot(
            &mut self.tabs,
            &mut self.active_tab,
            from_idx,
            insert_before_idx,
        ) {
            self.save_session();
        }
    }

    fn move_tab_by_offset(&mut self, idx: usize, delta: isize) {
        if move_tab_in_section(&mut self.tabs, &mut self.active_tab, idx, delta) {
            self.save_session();
        }
    }

    fn navigate_to(&mut self, target: PathBuf) {
        self.inline_rename = None;
        if !target.exists() {
            self.set_status(format!("Path does not exist: {}", target.display()), true);
            return;
        }
        if target.is_file() {
            if let Err(e) = fs_ops::open_item(&target) {
                self.set_status(e, true);
            }
            return;
        }
        if let Some(existing_idx) = self
            .tabs
            .iter()
            .enumerate()
            .position(|(i, t)| i != self.active_tab && t.current_path == target)
        {
            self.switch_to_tab(existing_idx);
            return;
        }
        if self.tab().pinned {
            if target != self.tab().current_path {
                self.new_tab(target, false);
            }
            return;
        }
        {
            let tab = self.tab_mut();
            if target != tab.current_path {
                tab.history.truncate(tab.history_index + 1);
                tab.history.push(target.clone());
                tab.history_index = tab.history.len() - 1;
                tab.current_path = target;
                tab.selected.clear();
                tab.last_clicked = None;
                tab.filter.clear();
                tab.recursive_search = false;
            }
        }
        self.editing_path = false;
        self.path_input = self.tab().current_path.to_string_lossy().to_string();
        self.reload_active_tab();
        self.save_session();
    }

    fn go_back(&mut self) {
        if self.tab().pinned {
            return;
        }
        let changed = {
            let tab = self.tab_mut();
            if tab.history_index > 0 {
                tab.history_index -= 1;
                tab.current_path = tab.history[tab.history_index].clone();
                tab.selected.clear();
                true
            } else {
                false
            }
        };
        if changed {
            self.path_input = self.tab().current_path.to_string_lossy().to_string();
            self.reload_active_tab();
        }
    }

    fn go_forward(&mut self) {
        if self.tab().pinned {
            return;
        }
        let changed = {
            let tab = self.tab_mut();
            if tab.history_index + 1 < tab.history.len() {
                tab.history_index += 1;
                tab.current_path = tab.history[tab.history_index].clone();
                tab.selected.clear();
                true
            } else {
                false
            }
        };
        if changed {
            self.path_input = self.tab().current_path.to_string_lossy().to_string();
            self.reload_active_tab();
        }
    }

    fn enter_dir_select_first(&mut self, dir: PathBuf) {
        self.navigate_to(dir);
        let tab = &mut self.tabs[self.active_tab];
        if let Some(first) = tab.entries.first() {
            let p = first.path.clone();
            tab.selected.clear();
            tab.selected.insert(p.clone());
            tab.last_clicked = Some(p);
            self.scroll_to_selected = true;
        }
    }

    fn go_up(&mut self) {
        let child_path = self.tab().current_path.clone();
        if let Some(parent) = child_path.parent().map(|p| p.to_path_buf()) {
            let was_pinned = self.tab().pinned;
            self.navigate_to(parent);
            if !was_pinned {
                let tab = &mut self.tabs[self.active_tab];
                if tab.entries.iter().any(|e| e.path == child_path) {
                    tab.selected.clear();
                    tab.selected.insert(child_path.clone());
                    tab.last_clicked = Some(child_path);
                    self.scroll_to_selected = true;
                }
            }
        }
    }

    fn reload_active_tab(&mut self) {
        self.reload_active_tab_inner(true);
    }

    fn reload_active_tab_filter_only(&mut self) {
        self.reload_active_tab_inner(false);
    }

    fn reload_active_tab_inner(&mut self, rebuild_ancestors: bool) {
        self.apply_sort_for_current_path();
        self.dir_watcher.watch(self.tab().current_path.clone());
        self.last_dir_mtime = std::fs::metadata(&self.tab().current_path)
            .and_then(|m| m.modified())
            .ok();
        let show_hidden = self.show_hidden;
        let sort_by = self.sort_by;
        let sort_order = self.sort_order;

        let (is_recursive, has_filter, cur_path, filter_str) = {
            let tab = &self.tabs[self.active_tab];
            (
                tab.recursive_search,
                !tab.filter.trim().is_empty(),
                tab.current_path.clone(),
                tab.filter.clone(),
            )
        };

        if is_recursive && has_filter {
            let gen_id = self.search_gen.fetch_add(1, Ordering::Relaxed) + 1;
            let active_gen = Arc::clone(&self.search_gen);
            let ctx_rep = self.egui_ctx.clone();
            let tab_idx = self.active_tab;
            let (tx, rx) = mpsc::channel();
            self.search_rx = Some(rx);
            self.set_status("Searching subfolders...", false);

            std::thread::spawn(move || {
                let entries = fs_ops::search_dir_recursive_cancel(
                    &cur_path,
                    show_hidden,
                    &filter_str,
                    300,
                    || active_gen.load(Ordering::Relaxed) != gen_id,
                );
                if active_gen.load(Ordering::Relaxed) == gen_id {
                    let _ = tx.send((gen_id, tab_idx, entries));
                    ctx_rep.request_repaint();
                }
            });
        } else {
            self.search_gen.fetch_add(1, Ordering::Relaxed);
            self.search_rx = None;
            let res = read_dir_entries(&cur_path, show_hidden, &filter_str, sort_by, sort_order);
            match res {
                Ok(mut entries) => {
                    if sort_by == SortBy::Size {
                        fs_ops::sort_entries(
                            &mut entries,
                            &filter_str,
                            sort_by,
                            sort_order,
                            Some(&self.folder_sizes),
                            &self.favorites,
                        );
                    } else {
                        fs_ops::sort_entries_by_favorites(&mut entries, &self.favorites);
                    }
                    let count = entries.len();
                    let mut new_dirs = Vec::new();
                    for e in &entries {
                        if e.is_dir
                            && !self.folder_sizes.contains_key(&e.path)
                            && self.folder_size_requested.insert(e.path.clone())
                        {
                            new_dirs.push(e.path.clone());
                        }
                    }
                    if !new_dirs.is_empty() {
                        self.dir_size_queue.push_batch_lifo(new_dirs);
                    }
                    self.tabs[self.active_tab].entries = std::sync::Arc::new(entries);
                    self.set_status(format!("{count} items"), false);
                }
                Err(e) => {
                    self.tabs[self.active_tab].entries = std::sync::Arc::new(Vec::new());
                    self.set_status(e, true);
                }
            }
        }

        if rebuild_ancestors {
            self.rebuild_ancestor_columns();
        }
    }

    fn rebuild_ancestor_columns(&mut self) {
        let show_hidden = self.show_hidden;
        let crumbs = path_breadcrumbs(&self.tabs[self.active_tab].current_path);
        // All breadcrumbs except the last one (which is shown in the wide Details pane)
        let ancestor_count = crumbs.len().saturating_sub(1);
        let mut cols = Vec::with_capacity(ancestor_count);
        for (_, dir_path) in crumbs.into_iter().take(ancestor_count) {
            let (s_by, s_ord) = self
                .path_sorts
                .get(&dir_path)
                .copied()
                .unwrap_or((SortBy::Name, SortOrder::Asc));
            let mtime = std::fs::metadata(&dir_path)
                .and_then(|m| m.modified())
                .ok();
            let mut entries = if let Some((c_mtime, c_hidden, c_by, c_ord, c_entries)) =
                self.ancestor_dir_cache.get(&dir_path)
                && mtime.is_some()
                && *c_mtime == mtime
                && *c_hidden == show_hidden
                && *c_by == s_by
                && *c_ord == s_ord
            {
                c_entries.clone()
            } else {
                let mut loaded = read_dir_entries(&dir_path, show_hidden, "", s_by, s_ord)
                    .unwrap_or_default();
                if s_by == SortBy::Size {
                    fs_ops::sort_entries(
                        &mut loaded,
                        "",
                        s_by,
                        s_ord,
                        Some(&self.folder_sizes),
                        &self.favorites,
                    );
                } else {
                    fs_ops::sort_entries_by_favorites(&mut loaded, &self.favorites);
                }
                if self.ancestor_dir_cache.len() >= 64 {
                    self.ancestor_dir_cache.clear();
                }
                self.ancestor_dir_cache.insert(
                    dir_path.clone(),
                    (mtime, show_hidden, s_by, s_ord, loaded.clone()),
                );
                loaded
            };
            if s_by == SortBy::Size {
                fs_ops::sort_entries(
                    &mut entries,
                    "",
                    s_by,
                    s_ord,
                    Some(&self.folder_sizes),
                    &self.favorites,
                );
            }
            cols.push((dir_path, entries));
        }
        self.tabs[self.active_tab].ancestor_columns = std::sync::Arc::new(cols);
    }

    fn refresh_all(&mut self) {
        self.drives = fs_ops::list_drives();
        self.dir_size_queue.clear();
        self.folder_sizes.clear();
        self.folder_sizes_gen = self.folder_sizes_gen.wrapping_add(1);
        self.folder_size_requested.clear();
        self.ancestor_dir_cache.clear();
        self.selection_summary_cache = None;
        self.thumb_queue.clear();
        self.thumb_requested.clear();
        self.thumb_retry.clear();
        self.reload_active_tab();
    }

    fn select_entry(&mut self, entry: &FileEntry, modifiers: egui::Modifiers) {
        let tab = &mut self.tabs[self.active_tab];
        if modifiers.ctrl || modifiers.command {
            if tab.selected.contains(&entry.path) {
                tab.selected.remove(&entry.path);
            } else {
                tab.selected.insert(entry.path.clone());
            }
            tab.last_clicked = Some(entry.path.clone());
        } else if modifiers.shift {
            if let Some(anchor) = &tab.last_clicked {
                let start = tab.entries.iter().position(|e| &e.path == anchor);
                let end = tab.entries.iter().position(|e| e.path == entry.path);
                if let (Some(s), Some(e)) = (start, end) {
                    let (lo, hi) = if s <= e { (s, e) } else { (e, s) };
                    tab.selected.clear();
                    for item in &tab.entries[lo..=hi] {
                        tab.selected.insert(item.path.clone());
                    }
                }
            } else {
                tab.selected.clear();
                tab.selected.insert(entry.path.clone());
                tab.last_clicked = Some(entry.path.clone());
            }
        } else {
            tab.selected.clear();
            tab.selected.insert(entry.path.clone());
            tab.last_clicked = Some(entry.path.clone());
        }
    }

    fn current_selection_or(&self, fallback: &Path) -> Vec<PathBuf> {
        let tab = self.tab();
        if tab.selected.contains(fallback) && !tab.selected.is_empty() {
            let mut ordered: Vec<PathBuf> = tab
                .entries
                .iter()
                .filter(|e| tab.selected.contains(&e.path))
                .map(|e| e.path.clone())
                .collect();
            if ordered.len() < tab.selected.len() {
                for p in &tab.selected {
                    if !ordered.contains(p) {
                        ordered.push(p.clone());
                    }
                }
            }
            ordered
        } else {
            vec![fallback.to_path_buf()]
        }
    }

    fn start_update_check(&mut self, ctx: egui::Context, manual: bool) {
        if self.update_check_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.update_check_rx = Some(rx);
        if manual {
            self.set_status("Checking for updates...", false);
        }
        std::thread::spawn(move || {
            let res = fs_ops::check_github_update(env!("CARGO_PKG_VERSION"));
            let _ = tx.send((manual, res));
            ctx.request_repaint();
        });
    }

    fn start_extract(
        &mut self,
        ctx: &egui::Context,
        archive: PathBuf,
        into_subfolder: bool,
        replace: Option<bool>,
    ) {
        if replace.is_none() {
            match fs_ops::find_extract_conflicts(&archive, into_subfolder) {
                Ok(conflicts) if !conflicts.is_empty() => {
                    self.modal = Some(ActiveModal::ReplaceConfirm {
                        archive,
                        into_subfolder,
                        conflicts,
                    });
                    return;
                }
                Err(e) => {
                    self.set_status(e, true);
                    return;
                }
                _ => {}
            }
        }
        let do_replace = replace.unwrap_or(true);
        let (tx, rx) = mpsc::channel();
        let (ptx, prx) = mpsc::channel();
        self.archive_rx = Some(rx);
        self.task_progress_rx = Some(prx);
        self.task_progress = Some(TaskProgress {
            label: "Unzipping".to_string(),
            done: 0,
            total: 0,
            current_item: archive
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("archive")
                .to_string(),
        });
        self.set_status("Unzipping...", false);
        let ctx_rep = ctx.clone();
        std::thread::spawn(move || {
            let res =
                fs_ops::extract_archive_with_progress(&archive, into_subfolder, do_replace, Some(&ptx))
                    .map(|outcome| {
                        let msg = if into_subfolder {
                            let name = outcome
                                .dest_dir
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("folder");
                            format!("Extracted to '{name}'")
                        } else {
                            "Extracted archive".to_string()
                        };
                        ArchiveJobResult::Extracted {
                            msg,
                            created_paths: outcome.created_paths,
                        }
                    });
            let _ = tx.send(res);
            ctx_rep.request_repaint();
        });
    }

    fn start_compress(
        &mut self,
        ctx: &egui::Context,
        sources: Vec<PathBuf>,
        dest_dir: Option<PathBuf>,
    ) {
        let (tx, rx) = mpsc::channel();
        let (ptx, prx) = mpsc::channel();
        self.archive_rx = Some(rx);
        self.task_progress_rx = Some(prx);
        self.task_progress = Some(TaskProgress {
            label: "Zipping".to_string(),
            done: 0,
            total: 0,
            current_item: String::new(),
        });
        self.set_status("Zipping...", false);
        let ctx_rep = ctx.clone();
        std::thread::spawn(move || {
            let res = fs_ops::compress_to_zip_with_progress(
                &sources,
                dest_dir.as_deref(),
                Some(&ptx),
            )
            .map(|zip_path| {
                let name = zip_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("archive.zip");
                ArchiveJobResult::Compressed(format!("Created '{name}'"))
            });
            let _ = tx.send(res);
            ctx_rep.request_repaint();
        });
    }

    fn start_fs_job(&mut self, ctx: &egui::Context, job: FsBgJob) {
        if self.fs_job_rx.is_some() {
            self.fs_job_queue.push_back(job);
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.fs_job_rx = Some(rx);
        let ctx_rep = ctx.clone();
        match job {
            FsBgJob::Trash(targets) => {
                self.set_status("Moving to Recycle Bin...", false);
                std::thread::spawn(move || {
                    let res = fs_ops::trash_items(&targets).map(|n| FsBgOutcome::Trashed {
                        msg: format!("Moved {n} item(s) to Recycle Bin"),
                        targets,
                    });
                    let _ = tx.send(res);
                    ctx_rep.request_repaint();
                });
            }
            FsBgJob::Undo(entry) => {
                self.set_status("Undoing...", false);
                std::thread::spawn(move || {
                    let res: Result<String, String> = match entry.action {
                        UndoAction::Trash(paths) => restore_from_trash(&paths)
                            .map(|n| format!("Restored {n} item(s) from Recycle Bin")),
                        UndoAction::Move(pairs) => {
                            let mut count = 0;
                            let mut err = None;
                            for (orig, moved) in pairs {
                                if moved.exists() {
                                    if let Some(parent) = orig.parent() {
                                        if let Err(e) = fs_ops::move_items(&[moved], parent) {
                                            err = Some(e);
                                            break;
                                        }
                                        count += 1;
                                    }
                                }
                            }
                            if let Some(e) = err {
                                Err(e)
                            } else {
                                Ok(format!("Undid move ({count} item(s))"))
                            }
                        }
                        UndoAction::Rename { from, to } => {
                            if let Some(orig_name) = from.file_name().and_then(|n| n.to_str()) {
                                fs_ops::rename_item(&to, orig_name)
                                    .map(|_| format!("Restored name '{orig_name}'"))
                            } else {
                                Err("Cannot restore original name".to_string())
                            }
                        }
                        UndoAction::Extract(paths) => {
                            let existing: Vec<PathBuf> =
                                paths.into_iter().filter(|p| p.exists()).collect();
                            if existing.is_empty() {
                                Ok("Nothing to undo".to_string())
                            } else {
                                fs_ops::trash_items(&existing).map(|n| {
                                    format!("Undid extract (moved {n} item(s) to Recycle Bin)")
                                })
                            }
                        }
                    };
                    let _ = tx.send(res.map(FsBgOutcome::Undid));
                    ctx_rep.request_repaint();
                });
            }
        }
    }

    fn execute_transfer(
        &mut self,
        ctx: &egui::Context,
        is_move: bool,
        clear_clipboard: bool,
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
    ) {
        let sources: Vec<PathBuf> = if is_move {
            sources
                .into_iter()
                .filter(|s| s != &dest_dir && s.parent() != Some(dest_dir.as_path()))
                .collect()
        } else {
            sources
        };
        if sources.is_empty() {
            return;
        }
        if self.transfer_rx.is_some() {
            self.transfer_queue
                .push_back((is_move, clear_clipboard, sources, dest_dir));
            self.set_status("Queued transfer...", false);
            return;
        }

        let expected_moves: Vec<(PathBuf, PathBuf)> = if is_move {
            sources
                .iter()
                .filter_map(|s| {
                    s.file_name()
                        .map(|name| (s.clone(), dest_dir.join(name)))
                })
                .collect()
        } else {
            Vec::new()
        };

        fs_ops::cache_current_ui_hwnd();
        let (tx, rx) = mpsc::channel();
        self.transfer_rx = Some(rx);
        self.set_status(if is_move { "Moving..." } else { "Copying..." }, false);
        let ctx_rep = ctx.clone();
        std::thread::spawn(move || {
            let res = if is_move {
                fs_ops::move_items(&sources, &dest_dir)
            } else {
                fs_ops::copy_items(&sources, &dest_dir)
            };
            let actual_moves = if is_move && res.is_ok() {
                expected_moves
                    .into_iter()
                    .filter(|(orig, moved)| !orig.exists() && moved.exists())
                    .collect()
            } else {
                Vec::new()
            };
            let out = res.map(|count| TransferJobResult {
                is_move,
                clear_clipboard,
                count,
                dest_dir,
                expected_moves: actual_moves,
            });
            let _ = tx.send(out);
            ctx_rep.request_repaint();
        });
    }

    fn handle_action(&mut self, ctx: &egui::Context, action: PendingAction) {
        match action {
            PendingAction::Navigate(p) => self.navigate_to(p),
            PendingAction::Open(p) => {
                if p.is_dir() {
                    self.navigate_to(p);
                } else if fs_ops::is_archive_file(&p) {
                    let pos = ctx.pointer_interact_pos().or_else(|| ctx.pointer_latest_pos());
                    self.modal = Some(ActiveModal::ExtractPrompt { archive: p, pos });
                } else if let Err(e) = fs_ops::open_item(&p) {
                    self.set_status(e, true);
                }
            }
            PendingAction::OpenInNewTab(p) => {
                if p.is_dir() {
                    self.new_tab(p, false);
                }
            }
            PendingAction::Copy(paths) => {
                if !paths.is_empty() {
                    let count = paths.len();
                    let text = paths
                        .iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("\n");
                    ctx.copy_text(text);
                    self.clipboard = Some(FileClipboard {
                        op: ClipboardOp::Copy,
                        paths,
                    });
                    self.set_status(format!("Copied {count} item(s)"), false);
                }
            }
            PendingAction::Cut(paths) => {
                if !paths.is_empty() {
                    let count = paths.len();
                    let text = paths
                        .iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("\n");
                    ctx.copy_text(text);
                    self.clipboard = Some(FileClipboard {
                        op: ClipboardOp::Cut,
                        paths,
                    });
                    self.set_status(format!("Cut {count} item(s)"), false);
                }
            }
            PendingAction::Paste(dest_dir) => {
                if let Some(clip) = self.clipboard.clone() {
                    let is_move = clip.op == ClipboardOp::Cut;
                    self.execute_transfer(ctx, is_move, is_move, clip.paths, dest_dir);
                }
            }
            PendingAction::StartRename(target) => {
                let name = target
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string();
                self.inline_rename = Some(InlineRenameState {
                    target,
                    input: name,
                    just_started: true,
                    is_new_folder: false,
                });
            }
            PendingAction::CancelRename => {
                if let Some(prev) = self.inline_rename.take()
                    && prev.is_new_folder
                {
                    let tab = &mut self.tabs[self.active_tab];
                    tab.selected.remove(&prev.target);
                    if tab.last_clicked.as_ref() == Some(&prev.target) {
                        tab.last_clicked = None;
                    }
                }
            }
            PendingAction::CommitRename { target, new_name } => {
                let is_new_folder = self
                    .inline_rename
                    .as_ref()
                    .is_some_and(|r| r.is_new_folder && r.target == target);
                self.inline_rename = None;
                if is_new_folder {
                    let tab = &mut self.tabs[self.active_tab];
                    tab.selected.remove(&target);
                    if tab.last_clicked.as_ref() == Some(&target) {
                        tab.last_clicked = None;
                    }
                    let trimmed = new_name.trim();
                    if trimmed.is_empty() {
                        return;
                    }
                    let parent = target
                        .parent()
                        .unwrap_or(&self.tabs[self.active_tab].current_path);
                    match fs_ops::create_folder(parent, trimmed) {
                        Ok(created_path) => {
                            let tab = &mut self.tabs[self.active_tab];
                            tab.selected.clear();
                            tab.selected.insert(created_path.clone());
                            tab.last_clicked = Some(created_path);
                            self.scroll_to_selected = true;
                            self.reload_active_tab();
                            self.set_status(format!("Created folder '{trimmed}'"), false);
                        }
                        Err(e) => {
                            self.reload_active_tab();
                            self.set_status(e, true);
                        }
                    }
                    return;
                }
                let orig_name = target
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("");
                if new_name.trim() == orig_name {
                    return;
                }
                match fs_ops::rename_item(&target, &new_name) {
                    Ok(new_path) => {
                        let tab = &mut self.tabs[self.active_tab];
                        tab.selected.clear();
                        tab.selected.insert(new_path.clone());
                        if self.favorites.remove(&target) {
                            self.favorites.insert(new_path.clone());
                            self.save_session();
                        }
                        let msg = format!("Renamed to '{}'", new_name.trim());
                        self.undo_stack.push(UndoEntry {
                            label: msg.clone(),
                            action: UndoAction::Rename {
                                from: target,
                                to: new_path,
                            },
                            created_at: std::time::Instant::now(),
                        });
                        self.show_undo_toast = true;
                        self.reload_active_tab();
                        self.set_status(msg, false);
                    }
                    Err(e) => {
                        self.reload_active_tab();
                        self.set_status(e, true);
                    }
                }
            }
            PendingAction::StartNewFolder => {
                let cur_path = self.tab().current_path.clone();
                let default_name = unique_new_folder_name(&cur_path);
                let pending_path = cur_path.join(PENDING_NEW_FOLDER_NAME);
                let tab = &mut self.tabs[self.active_tab];
                tab.selected.clear();
                tab.selected.insert(pending_path.clone());
                tab.last_clicked = Some(pending_path.clone());
                self.scroll_to_selected = true;
                self.inline_rename = Some(InlineRenameState {
                    target: pending_path,
                    input: default_name,
                    just_started: true,
                    is_new_folder: true,
                });
            }
            PendingAction::StartNewFile => {
                self.modal = Some(ActiveModal::NewFile {
                    input: "new_file.txt".to_string(),
                });
            }
            PendingAction::RequestTrash(targets) => {
                if !targets.is_empty() {
                    self.tabs[self.active_tab].selected.clear();
                    self.start_fs_job(ctx, FsBgJob::Trash(targets));
                }
            }
            PendingAction::CopyPath(p) => {
                ctx.copy_text(p.to_string_lossy().to_string());
                self.set_status("Copied path to clipboard", false);
            }
            PendingAction::MoveTo(sources, dest_dir) => {
                self.execute_transfer(ctx, true, false, sources, dest_dir);
            }
            PendingAction::CopyTo(sources, dest_dir) => {
                self.execute_transfer(ctx, false, false, sources, dest_dir);
            }
            PendingAction::Undo => {
                if let Some(entry) = self.undo_stack.pop() {
                    self.show_undo_toast = false;
                    self.start_fs_job(ctx, FsBgJob::Undo(entry));
                }
            }
            PendingAction::Refresh => self.refresh_all(),
            PendingAction::SetFavorite(paths, add) => {
                let mut changed = 0usize;
                for p in paths {
                    let did = if add {
                        self.favorites.insert(p)
                    } else {
                        self.favorites.remove(&p)
                    };
                    if did {
                        changed += 1;
                    }
                }
                if changed > 0 {
                    self.ancestor_dir_cache.clear();
                    self.save_session();
                    self.reload_active_tab_inner(true);
                    let msg = match (add, changed) {
                        (true, 1) => "Added to favorites".to_string(),
                        (true, n) => format!("Added {n} items to favorites"),
                        (false, 1) => "Removed from favorites".to_string(),
                        (false, n) => format!("Removed {n} items from favorites"),
                    };
                    self.set_status(msg, false);
                }
            }
            PendingAction::ShellVerb(p, verb) => {
                fs_ops::invoke_shell_verb(&p, verb);
                self.set_status(format!("Running '{verb}'..."), false);
            }
            PendingAction::OpenInExplorer(p) => {
                fs_ops::open_in_explorer(&p);
            }
            PendingAction::OpenInTerminal(p) => {
                fs_ops::open_in_terminal(&p);
            }
            PendingAction::ShowMediaInfo(p) => {
                let file_name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.to_string_lossy().to_string());
                let sections = Arc::new(Mutex::new(None));
                let sections_bg = Arc::clone(&sections);
                let ctx_rep = ctx.clone();
                std::thread::spawn(move || {
                    let info = probe_media_info(&p);
                    if let Ok(mut guard) = sections_bg.lock() {
                        *guard = Some(info);
                    }
                    ctx_rep.request_repaint();
                });
                self.modal = Some(ActiveModal::MediaInfo(MediaInfoState {
                    file_name,
                    sections,
                }));
            }
            PendingAction::CompressToZip(sources, dest_dir) => {
                if self.archive_rx.is_some() || self.modal.is_some() {
                    self.archive_queue
                        .push_back(ArchiveQueueJob::Compress { sources, dest_dir });
                    self.set_status("Queued ZIP...", false);
                } else {
                    self.start_compress(ctx, sources, dest_dir);
                }
            }
            PendingAction::CreateShortcuts(sources, dest) => {
                match fs_ops::create_shortcuts(&sources, &dest) {
                    Ok(created) => {
                        let count = created.len();
                        self.reload_active_tab();
                        self.set_status(
                            if count == 1 {
                                "Created shortcut".to_string()
                            } else {
                                format!("Created {count} shortcuts")
                            },
                            false,
                        );
                    }
                    Err(e) => self.set_status(e, true),
                }
            }
            PendingAction::ExtractArchive {
                archive,
                into_subfolder,
            } => {
                if self.archive_rx.is_some() || self.modal.is_some() {
                    self.archive_queue.push_back(ArchiveQueueJob::Extract {
                        archive,
                        into_subfolder,
                    });
                } else {
                    self.start_extract(ctx, archive, into_subfolder, None);
                }
            }
            PendingAction::CheckForUpdates => {
                self.start_update_check(ctx.clone(), true);
            }
            PendingAction::OpenRecycleBin => {
                fs_ops::open_recycle_bin();
            }
            PendingAction::DownloadUpdate(info) => {
                if self.update_download_rx.is_some() {
                    return;
                }
                let (tx, rx) = mpsc::channel();
                let (ptx, prx) = mpsc::channel();
                self.update_download_rx = Some(rx);
                self.task_progress_rx = Some(prx);
                self.task_progress = Some(TaskProgress {
                    label: "Downloading update".to_string(),
                    done: 0,
                    total: (info.asset_size / 1024) as usize,
                    current_item: info.asset_name.clone(),
                });
                self.set_status(format!("Downloading {}...", info.version), false);
                let ctx_rep = ctx.clone();
                std::thread::spawn(move || {
                    let res = fs_ops::download_update_with_progress(&info, &ptx);
                    let _ = tx.send(res);
                    ctx_rep.request_repaint();
                });
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<PendingAction>) {
        if self.modal.is_some() {
            return;
        }
        if self.editing_path {
            ctx.input(|i| {
                let ctrl = i.modifiers.ctrl || i.modifiers.command;
                if ctrl && i.key_pressed(egui::Key::L) {
                    self.focus_path = true;
                }
            });
            return;
        }
        let typing_in_text = ctx.egui_wants_keyboard_input();

        let mut new_tab_dir = None;
        let mut reopen_closed = false;
        let mut close_active = false;
        let mut holding_ctrl_w = false;
        let mut cycle_tab = 0isize;
        let mut move_tab_delta = 0isize;
        let mut goto_tab_num: Option<usize> = None;
        let mut filter_modified = false;
        let mut thumb_zoom_delta = 0.0f32;

        ctx.input_mut(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            holding_ctrl_w = ctrl && !i.modifiers.alt && i.key_down(egui::Key::W);

            if i.key_pressed(egui::Key::F5) {
                actions.push(PendingAction::Refresh);
            }
            if ctrl && i.key_pressed(egui::Key::T) {
                i.consume_key(i.modifiers, egui::Key::T);
                if i.modifiers.shift {
                    reopen_closed = true;
                } else {
                    new_tab_dir = Some(default_user_dir());
                }
            }
            if ctrl && i.key_pressed(egui::Key::W) {
                i.consume_key(i.modifiers, egui::Key::W);
                close_active = true;
            }
            if !ctrl && i.modifiers.alt && i.key_pressed(egui::Key::S) {
                cycle_tab = 1;
            }
            if !ctrl && i.modifiers.alt && i.key_pressed(egui::Key::W) {
                cycle_tab = -1;
            }
            if ctrl && i.key_pressed(egui::Key::Tab) {
                cycle_tab = if i.modifiers.shift { -1 } else { 1 };
            }
            if ctrl && i.modifiers.shift && i.key_pressed(egui::Key::PageUp) {
                move_tab_delta = -1;
            }
            if ctrl && i.modifiers.shift && i.key_pressed(egui::Key::PageDown) {
                move_tab_delta = 1;
            }
            if ctrl && !i.modifiers.alt && !i.modifiers.shift {
                const NUM_KEYS: [egui::Key; 9] = [
                    egui::Key::Num1,
                    egui::Key::Num2,
                    egui::Key::Num3,
                    egui::Key::Num4,
                    egui::Key::Num5,
                    egui::Key::Num6,
                    egui::Key::Num7,
                    egui::Key::Num8,
                    egui::Key::Num9,
                ];
                for (idx, &key) in NUM_KEYS.iter().enumerate() {
                    if i.key_pressed(key) {
                        goto_tab_num = Some(idx + 1);
                        break;
                    }
                }
            }
            if ctrl && i.key_pressed(egui::Key::F) {
                self.focus_filter = true;
            }
            if ctrl && i.key_pressed(egui::Key::L) {
                self.editing_path = true;
                self.focus_path = true;
                self.path_input = self.tab().current_path.to_string_lossy().to_string();
            }
            if ctrl && i.key_pressed(egui::Key::H) {
                self.show_hidden = !self.show_hidden;
                actions.push(PendingAction::Refresh);
            }
            if ctrl && i.key_pressed(egui::Key::I) {
                if self.tab().selected.len() == 1
                    && let Some(p) = self.tab().selected.iter().next().cloned()
                    && !p.is_dir()
                {
                    actions.push(PendingAction::ShowMediaInfo(p));
                }
            }
            if ctrl && i.modifiers.shift && i.key_pressed(egui::Key::N) {
                actions.push(PendingAction::StartNewFolder);
            }
            if self.view_mode == ActiveViewMode::Thumbnails && ctrl {
                if i.key_pressed(egui::Key::Equals) || i.key_pressed(egui::Key::Plus) {
                    thumb_zoom_delta += 20.0;
                }
                if i.key_pressed(egui::Key::Minus) {
                    thumb_zoom_delta -= 20.0;
                }
                if i.smooth_scroll_delta.y > 0.0 || i.zoom_delta() > 1.01 {
                    thumb_zoom_delta += 16.0;
                } else if i.smooth_scroll_delta.y < 0.0 || i.zoom_delta() < 0.99 {
                    thumb_zoom_delta -= 16.0;
                }
            }

            if typing_in_text {
                return;
            }

            // Type-to-filter directly in the active panel (when no text box has focus).
            // Process Backspace and Text/IME commit events in arrival order so IMEs like
            // UniKey (which emit Backspace + replacement char in the same frame) decode
            // Vietnamese correctly instead of popping the newly inserted character.
            let (typed_modified, text_inserted, should_go_up) = apply_type_to_filter_events(
                &mut self.tabs[self.active_tab].filter,
                &i.events,
                !ctrl && !i.modifiers.alt,
            );
            if typed_modified {
                let tab = &mut self.tabs[self.active_tab];
                if text_inserted || tab.filter.trim().is_empty() {
                    tab.recursive_search = false;
                }
                filter_modified = true;
            }

            if i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft) {
                self.go_back();
            }
            if i.modifiers.alt && i.key_pressed(egui::Key::ArrowRight) {
                self.go_forward();
            }
            if i.key_pressed(egui::Key::Escape) && !self.tab().filter.is_empty() {
                let tab = &mut self.tabs[self.active_tab];
                tab.filter.clear();
                tab.recursive_search = false;
                filter_modified = true;
            }
            if should_go_up {
                self.go_up();
            }
            if ctrl && i.key_pressed(egui::Key::Z) && !self.undo_stack.is_empty() {
                actions.push(PendingAction::Undo);
            }
            let copy_pressed = (ctrl && i.key_pressed(egui::Key::C))
                || i.events.iter().any(|e| matches!(e, egui::Event::Copy));
            let cut_pressed = (ctrl && i.key_pressed(egui::Key::X))
                || i.events.iter().any(|e| matches!(e, egui::Event::Cut));
            let paste_pressed = (ctrl && i.key_pressed(egui::Key::V))
                || i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)));

            if copy_pressed && !self.tab().selected.is_empty() {
                actions.push(PendingAction::Copy(
                    self.tab().selected.iter().cloned().collect(),
                ));
            }
            if cut_pressed && !self.tab().selected.is_empty() {
                actions.push(PendingAction::Cut(
                    self.tab().selected.iter().cloned().collect(),
                ));
            }
            if paste_pressed && self.clipboard.is_some() {
                actions.push(PendingAction::Paste(self.tab().current_path.clone()));
            }
            if !i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft) {
                self.go_up();
            }
            if !i.modifiers.alt && i.key_pressed(egui::Key::ArrowRight) {
                let target_dir = if self.tab().selected.len() == 1 {
                    self.tab()
                        .selected
                        .iter()
                        .next()
                        .filter(|p| p.is_dir())
                        .cloned()
                } else {
                    self.tab()
                        .entries
                        .iter()
                        .find(|e| e.is_dir)
                        .map(|e| e.path.clone())
                };
                if let Some(dir) = target_dir {
                    self.enter_dir_select_first(dir);
                }
            }
            if !i.modifiers.alt && i.key_pressed(egui::Key::ArrowDown) {
                let tab = &mut self.tabs[self.active_tab];
                if !tab.entries.is_empty() {
                    let cur_idx = tab
                        .last_clicked
                        .as_ref()
                        .and_then(|p| tab.entries.iter().position(|e| &e.path == p))
                        .or_else(|| {
                            tab.entries
                                .iter()
                                .position(|e| tab.selected.contains(&e.path))
                        });
                    let next_idx = match cur_idx {
                        Some(idx) => (idx + 1).min(tab.entries.len() - 1),
                        None => 0,
                    };
                    let path = tab.entries[next_idx].path.clone();
                    tab.selected.clear();
                    tab.selected.insert(path.clone());
                    tab.last_clicked = Some(path);
                    self.scroll_to_selected = true;
                }
            }
            if !i.modifiers.alt && i.key_pressed(egui::Key::ArrowUp) {
                let tab = &mut self.tabs[self.active_tab];
                if !tab.entries.is_empty() {
                    let cur_idx = tab
                        .last_clicked
                        .as_ref()
                        .and_then(|p| tab.entries.iter().position(|e| &e.path == p))
                        .or_else(|| {
                            tab.entries
                                .iter()
                                .position(|e| tab.selected.contains(&e.path))
                        });
                    let next_idx = match cur_idx {
                        Some(idx) => idx.saturating_sub(1),
                        None => 0,
                    };
                    let path = tab.entries[next_idx].path.clone();
                    tab.selected.clear();
                    tab.selected.insert(path.clone());
                    tab.last_clicked = Some(path);
                    self.scroll_to_selected = true;
                }
            }
            if i.key_pressed(egui::Key::F2) && self.tab().selected.len() == 1 {
                if let Some(p) = self.tab().selected.iter().next().cloned() {
                    actions.push(PendingAction::StartRename(p));
                }
            }
            if i.key_pressed(egui::Key::Delete) && !self.tab().selected.is_empty() {
                actions.push(PendingAction::RequestTrash(
                    self.tab().selected.iter().cloned().collect(),
                ));
            }
            if i.key_pressed(egui::Key::Enter) {
                if self.tab().selected.len() == 1 {
                    if let Some(p) = self.tab().selected.iter().next().cloned() {
                        actions.push(PendingAction::Open(p));
                    }
                } else if !self.tab().filter.is_empty() {
                    if let Some(first) = self.tab().entries.first() {
                        actions.push(PendingAction::Open(first.path.clone()));
                    }
                }
            }
            if ctrl && i.key_pressed(egui::Key::A) {
                let tab = &mut self.tabs[self.active_tab];
                tab.selected.clear();
                for e in tab.entries.iter() {
                    tab.selected.insert(e.path.clone());
                }
            }
        });

        if thumb_zoom_delta != 0.0 {
            self.thumb_size = (self.thumb_size + thumb_zoom_delta).clamp(80.0, 320.0);
            self.save_session();
        }
        if filter_modified {
            self.reload_active_tab_filter_only();
        }
        if let Some(dir) = new_tab_dir {
            self.new_tab(dir, false);
        }
        if reopen_closed {
            self.reopen_closed_tab();
        }
        if close_active {
            self.close_tab(self.active_tab, false);
        }
        if holding_ctrl_w && self.tab().pinned {
            if self.ctrl_w_hold_start.is_none() && !self.ctrl_w_hold_triggered {
                self.ctrl_w_hold_start = Some(std::time::Instant::now());
            }
            if let Some(start) = self.ctrl_w_hold_start {
                let elapsed = start.elapsed().as_secs_f32();
                if elapsed >= 0.5 {
                    let unpinned_count = self.tabs.iter().filter(|t| !t.pinned).count();
                    self.close_other_tabs(self.active_tab);
                    self.ctrl_w_hold_start = None;
                    self.ctrl_w_hold_triggered = true;
                    let msg = if unpinned_count > 0 {
                        format!("Closed {unpinned_count} unpinned tab(s)")
                    } else {
                        "No unpinned tabs to close".to_string()
                    };
                    self.set_status(msg, false);
                } else {
                    let remaining = (0.5 - elapsed).max(0.0);
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                    self.set_status(
                        format!("Hold Ctrl+W ({remaining:.1}s) to close all unpinned tabs..."),
                        false,
                    );
                }
            }
        } else {
            if self.ctrl_w_hold_start.take().is_some() {
                self.set_status("Ready", false);
            }
            if !holding_ctrl_w {
                self.ctrl_w_hold_triggered = false;
            }
        }
        if cycle_tab != 0 && self.tabs.len() > 1 {
            let len = self.tabs.len() as isize;
            let next = ((self.active_tab as isize + cycle_tab).rem_euclid(len)) as usize;
            self.switch_to_tab(next);
        }
        if move_tab_delta != 0 {
            self.move_tab_by_offset(self.active_tab, move_tab_delta);
        }
        if let Some(num) = goto_tab_num {
            if let Some(target_idx) = chrome_tab_target_index(&self.tabs, num) {
                self.switch_to_tab(target_idx);
            }
        }
    }

    fn show_drives_card(
        &self,
        ui: &mut egui::Ui,
        drop_target: &mut Option<PathBuf>,
        actions: &mut Vec<PendingAction>,
    ) {
        let pal = self.palette();
        let cur_path = &self.tab().current_path;
        egui::Frame::NONE
            .fill(pal.bg_surface)
            .stroke(egui::Stroke::new(1.0, pal.outline_subtle))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                for drive in &self.drives {
                    let is_active = cur_path.starts_with(&drive.root);
                    let row_id = ui.scope_id().with(("card_drive", drive.letter));
                    let is_hovered = ui.ctx().read_response(row_id).is_some_and(|r| r.hovered());

                    let bg = if is_active {
                        pal.selected_bg
                    } else if is_hovered {
                        pal.bg_hover
                    } else {
                        egui::Color32::TRANSPARENT
                    };

                    let title = if drive.volume_name.is_empty() {
                        format!("{} {}:", drive.kind.icon(), drive.letter)
                    } else {
                        format!("{} {}: {}", drive.kind.icon(), drive.letter, drive.volume_name)
                    };
                    let space_str = if drive.total_bytes > 0 {
                        format_drive_free_gb(drive.free_bytes)
                    } else {
                        String::new()
                    };
                    let tooltip = if drive.total_bytes > 0 {
                        format!(
                            "{} — {} free",
                            drive.label,
                            format_drive_free_total_gb(drive.free_bytes, drive.total_bytes)
                        )
                    } else {
                        drive.label.clone()
                    };

                    let card_row = egui::Frame::NONE
                        .fill(bg)
                        .corner_radius(4.0)
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let mut left_rt = egui::RichText::new(title).size(11.5);
                                if is_active {
                                    left_rt = left_rt.color(pal.selected_fg);
                                }
                                ui.add(egui::Label::new(left_rt).truncate());

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let mut right_rt =
                                            egui::RichText::new(space_str).size(11.0);
                                        if is_active {
                                            right_rt = right_rt.color(pal.selected_fg);
                                        } else {
                                            right_rt = right_rt.color(pal.text_secondary);
                                        }
                                        ui.label(right_rt);
                                    },
                                );
                            });
                        });

                    if drive.total_bytes > 0 {
                        let used = drive.total_bytes.saturating_sub(drive.free_bytes);
                        let frac = (used as f32 / drive.total_bytes as f32).clamp(0.0, 1.0);
                        let r = card_row.response.rect;
                        let mut fill_rect = r;
                        fill_rect.set_width(r.width() * frac);
                        let fill_color = if is_active {
                            pal.drive_bar_active
                        } else {
                            pal.drive_bar_inactive
                        };
                        ui.painter().rect_filled(fill_rect, 4.0, fill_color);
                    }

                    let resp = ui
                        .interact(card_row.response.rect, row_id, egui::Sense::click())
                        .on_hover_text(tooltip);
                    if self.drag_payload.is_some()
                        && ui.rect_contains_pointer(card_row.response.rect)
                    {
                        ui.painter().rect_stroke(
                            card_row.response.rect,
                            4.0,
                            egui::Stroke::new(1.5, pal.drop_target_stroke),
                            egui::StrokeKind::Inside,
                        );
                        *drop_target = Some(drive.root.clone());
                    }
                    if resp.clicked() {
                        actions.push(PendingAction::Navigate(drive.root.clone()));
                    }
                    if resp.middle_clicked() {
                        actions.push(PendingAction::OpenInNewTab(drive.root.clone()));
                    }
                    ui.add_space(1.0);
                }
            });
    }

    fn show_vertical_tabs(
        &mut self,
        ui: &mut egui::Ui,
        drop_target: &mut Option<PathBuf>,
        actions: &mut Vec<PendingAction>,
    ) {
        self.show_drives_card(ui, drop_target, actions);
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(2.0);

        let mut switch_idx: Option<usize> = None;
        let mut close_idx: Option<usize> = None;
        let mut pin_idx: Option<usize> = None;
        let mut close_others_idx: Option<usize> = None;
        let mut move_tab_offset: Option<(usize, isize)> = None;
        let mut reorder_tab: Option<(usize, usize)> = None;

        if self.drag_payload.is_some() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.dragging_tab_id = None;
        }

        let total_tabs = self.tabs.len();
        let pinned_indices: Vec<usize> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| t.pinned)
            .map(|(i, _)| i)
            .collect();
        let unpinned_indices: Vec<usize> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.pinned)
            .map(|(i, _)| i)
            .collect();
        let has_any_pinned = !pinned_indices.is_empty();

        let pal = self.palette();
        let drag_payload_ref = &self.drag_payload;
        let mut dragging_tab_id = self.dragging_tab_id;
        let active_tab = self.active_tab;
        let draw_tab = |ui: &mut egui::Ui,
                        idx: usize,
                        section_pos: usize,
                        section_len: usize,
                        tab: &TabState,
                        switch_idx: &mut Option<usize>,
                        close_idx: &mut Option<usize>,
                        pin_idx: &mut Option<usize>,
                        close_others_idx: &mut Option<usize>,
                        move_tab_offset: &mut Option<(usize, isize)>,
                        dragging_tab_id: &mut Option<u64>,
                        drop_target: &mut Option<PathBuf>|
         -> egui::Rect {
            let is_active = idx == active_tab;
            let is_dragging = *dragging_tab_id == Some(tab.id);
            let title = tab.title();
            let tab_id = ui.scope_id().with(("vtab", tab.id));
            let is_hovered = ui.ctx().read_response(tab_id).is_some_and(|r| r.hovered());

            let bg = if is_dragging || is_active {
                pal.selected_bg
            } else if is_hovered {
                pal.bg_tab_hover
            } else {
                egui::Color32::TRANSPARENT
            };

            let stroke = if is_dragging || is_active {
                egui::Stroke::new(1.5, pal.accent_blue)
            } else if tab.pinned {
                egui::Stroke::new(1.0, pal.outline_subtle)
            } else {
                egui::Stroke::NONE
            };

            let frame_resp = egui::Frame::NONE
                .fill(bg)
                .stroke(stroke)
                .corner_radius(if tab.pinned { 8.0 } else { 6.0 })
                .inner_margin(egui::Margin::symmetric(6, if tab.pinned { 5 } else { 3 }))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if tab.pinned {
                        let base_color = if is_active {
                            pal.selected_fg
                        } else {
                            pal.text_tab_inactive
                        };
                        let name_job = highlighted_name_job(
                            "📁",
                            &title,
                            "",
                            base_color,
                            is_active,
                            pal,
                        );
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), 18.0),
                            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                            |ui| {
                                ui.add(egui::Label::new(name_job).truncate());
                            },
                        );
                    } else {
                        ui.horizontal(|ui| {
                            let base_color = if is_active {
                                pal.selected_fg
                            } else {
                                pal.text_tab_inactive
                            };
                            let name_job = highlighted_name_job(
                                "📁",
                                &title,
                                "",
                                base_color,
                                is_active,
                                pal,
                            );

                            let show_close = is_active || is_hovered;
                            let label_w = (ui.available_width() - 18.0).max(40.0);

                            ui.allocate_ui_with_layout(
                                egui::vec2(label_w, 16.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.set_min_width(label_w);
                                    ui.set_max_width(label_w);
                                    ui.add(egui::Label::new(name_job).truncate());
                                },
                            );

                            if show_close {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("×")
                                                        .size(13.0)
                                                        .color(pal.text_secondary),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text("Close Tab (Ctrl+W)")
                                            .clicked()
                                        {
                                            *close_idx = Some(idx);
                                        }
                                    },
                                );
                            }
                        });
                    }
                })
                .response;

            let tab_resp = ui.interact(frame_resp.rect, tab_id, egui::Sense::click_and_drag());
            if drag_payload_ref.is_none()
                && tab_resp.drag_started_by(egui::PointerButton::Primary)
            {
                *dragging_tab_id = Some(tab.id);
            }
            if is_dragging {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            if tab_resp.clicked() {
                *switch_idx = Some(idx);
            }
            if tab_resp.middle_clicked() {
                *close_idx = Some(idx);
            }
            tab_resp.context_menu(|ui| {
                let pin_label = if tab.pinned { "Unpin Tab" } else { "Pin Tab" };
                if ui.button(pin_label).clicked() {
                    *pin_idx = Some(idx);
                    ui.close();
                }
                if section_len > 1 {
                    ui.separator();
                    if section_pos > 0 && ui.button("Move Tab Up").clicked() {
                        *move_tab_offset = Some((idx, -1));
                        ui.close();
                    }
                    if section_pos + 1 < section_len && ui.button("Move Tab Down").clicked() {
                        *move_tab_offset = Some((idx, 1));
                        ui.close();
                    }
                }
                ui.separator();
                if !tab.pinned && ui.button("Close Tab").clicked() {
                    *close_idx = Some(idx);
                    ui.close();
                }
                if total_tabs > 1 && ui.button("Close Other Tabs").clicked() {
                    *close_others_idx = Some(idx);
                    ui.close();
                }
            });

            let is_drop_hover = drag_payload_ref.is_some()
                && ui.rect_contains_pointer(tab_resp.rect)
                && !drag_payload_ref
                    .as_ref()
                    .is_some_and(|srcs| srcs.contains(&tab.current_path));
            if is_drop_hover {
                ui.painter().rect_stroke(
                    tab_resp.rect,
                    10.0,
                    egui::Stroke::new(2.0, pal.drop_target_stroke),
                    egui::StrokeKind::Inside,
                );
                *drop_target = Some(tab.current_path.clone());
            }
            frame_resp.rect
        };

        let handle_section_drag = |ui: &egui::Ui,
                                   rects: &[(usize, egui::Rect)],
                                   tabs: &[TabState],
                                   dragging_tab_id: &mut Option<u64>,
                                   reorder_tab: &mut Option<(usize, usize)>| {
            let Some(drag_id) = *dragging_tab_id else {
                return;
            };
            let Some(group_pos) = rects.iter().position(|(idx, _)| tabs[*idx].id == drag_id)
            else {
                return;
            };
            let from_idx = rects[group_pos].0;
            let pointer_y = ui
                .ctx()
                .pointer_interact_pos()
                .or_else(|| ui.ctx().pointer_latest_pos())
                .map(|p| p.y);
            if let Some(py) = pointer_y {
                let (slot, line_y) = compute_tab_drop_slot(rects, py);
                let is_noop = slot == group_pos || slot == group_pos + 1;
                if !is_noop {
                    let clip = ui.clip_rect();
                    let clamped_y = line_y.clamp(clip.top() + 2.5, clip.bottom() - 2.5);
                    let x_min = rects[0].1.left() + 4.0;
                    let x_max = rects[0].1.right() - 4.0;
                    ui.painter().line_segment(
                        [egui::pos2(x_min, clamped_y), egui::pos2(x_max, clamped_y)],
                        egui::Stroke::new(2.0, pal.accent_blue),
                    );
                    ui.painter()
                        .circle_filled(egui::pos2(x_min, clamped_y), 2.5, pal.accent_blue);
                    ui.painter()
                        .circle_filled(egui::pos2(x_max, clamped_y), 2.5, pal.accent_blue);
                }
                if !ui.input(|i| i.pointer.primary_down()) {
                    if !is_noop {
                        let insert_before = if slot < rects.len() {
                            rects[slot].0
                        } else {
                            rects.last().map(|(i, _)| i + 1).unwrap_or(tabs.len())
                        };
                        *reorder_tab = Some((from_idx, insert_before));
                    }
                    *dragging_tab_id = None;
                }
            } else if !ui.input(|i| i.pointer.primary_down()) {
                *dragging_tab_id = None;
            }
        };

        if has_any_pinned {
            let avail_h = ui.available_height();
            let max_pin_h = (avail_h - 80.0).max(24.0);
            self.pinned_height = self.pinned_height.clamp(24.0, max_pin_h);

            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), self.pinned_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("pinned_tabs_scroll")
                        .animated(false)
                        .show(ui, |ui| {
                            ui.add_space(2.0);
                            let mut pinned_rects = Vec::with_capacity(pinned_indices.len());
                            let pinned_len = pinned_indices.len();
                            for (pos, &p_idx) in pinned_indices.iter().enumerate() {
                                let rect = draw_tab(
                                    ui,
                                    p_idx,
                                    pos,
                                    pinned_len,
                                    &self.tabs[p_idx],
                                    &mut switch_idx,
                                    &mut close_idx,
                                    &mut pin_idx,
                                    &mut close_others_idx,
                                    &mut move_tab_offset,
                                    &mut dragging_tab_id,
                                    drop_target,
                                );
                                pinned_rects.push((p_idx, rect));
                                ui.add_space(2.0);
                            }
                            handle_section_drag(
                                ui,
                                &pinned_rects,
                                &self.tabs,
                                &mut dragging_tab_id,
                                &mut reorder_tab,
                            );
                        });
                },
            );

            // Draggable horizontal splitter between pinned section and regular tabs
            let (split_rect, split_resp) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 4.0),
                egui::Sense::drag(),
            );
            let split_active = split_resp.hovered() || split_resp.dragged();
            if split_active {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            }
            let line_y = split_rect.center().y;
            let line_color = if split_active {
                pal.accent_blue
            } else {
                pal.splitter_line
            };
            ui.painter().line_segment(
                [
                    egui::pos2(split_rect.left(), line_y),
                    egui::pos2(split_rect.right(), line_y),
                ],
                egui::Stroke::new(if split_active { 2.0 } else { 1.0 }, line_color),
            );
            if split_resp.dragged() {
                self.pinned_height =
                    (self.pinned_height + split_resp.drag_delta().y).clamp(24.0, max_pin_h);
            }
            if split_resp.drag_stopped() {
                self.save_session();
            }
        }

        let mut open_new_tab = false;
        egui::ScrollArea::vertical()
            .id_salt("vertical_tabs_scroll")
            .animated(false)
            .show(ui, |ui| {
                ui.add_space(2.0);
                let mut unpinned_rects = Vec::with_capacity(unpinned_indices.len());
                let unpinned_len = unpinned_indices.len();
                for (pos, &idx) in unpinned_indices.iter().enumerate() {
                    let rect = draw_tab(
                        ui,
                        idx,
                        pos,
                        unpinned_len,
                        &self.tabs[idx],
                        &mut switch_idx,
                        &mut close_idx,
                        &mut pin_idx,
                        &mut close_others_idx,
                        &mut move_tab_offset,
                        &mut dragging_tab_id,
                        drop_target,
                    );
                    unpinned_rects.push((idx, rect));
                    ui.add_space(2.0);
                }
                handle_section_drag(
                    ui,
                    &unpinned_rects,
                    &self.tabs,
                    &mut dragging_tab_id,
                    &mut reorder_tab,
                );

                ui.add_space(3.0);
                let btn_w = ui.available_width();
                let btn_id = ui.scope_id().with("chrome_new_tab_btn");
                let is_hovered = ui.ctx().read_response(btn_id).is_some_and(|r| r.hovered());
                let fill = if is_hovered {
                    pal.bg_new_tab_hover
                } else {
                    pal.bg_new_tab
                };
                let frame_out = egui::Frame::NONE
                    .fill(fill)
                    .corner_radius(7.0)
                    .inner_margin(egui::Margin::symmetric(0, 2))
                    .show(ui, |ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(btn_w, 18.0),
                            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                            |ui| {
                                ui.label(
                                    egui::RichText::new("+")
                                        .size(14.0)
                                        .color(pal.text_primary),
                                );
                            },
                        );
                    });
                let new_tab_resp = ui
                    .interact(frame_out.response.rect, btn_id, egui::Sense::click())
                    .on_hover_text("New Tab (Ctrl+T)");
                if new_tab_resp.clicked() {
                    open_new_tab = true;
                }

                // Middle-click empty area below tabs opens a new tab
                let rem = ui.available_size();
                if rem.y > 4.0 {
                    let empty_resp = ui.allocate_response(rem, egui::Sense::click());
                    if empty_resp.middle_clicked() {
                        open_new_tab = true;
                    }
                }
            });

        self.dragging_tab_id = dragging_tab_id;

        if open_new_tab {
            self.new_tab(default_user_dir(), false);
        }

        if let Some((from_idx, insert_before)) = reorder_tab {
            self.move_tab_to_slot(from_idx, insert_before);
        }
        if let Some((idx, delta)) = move_tab_offset {
            self.move_tab_by_offset(idx, delta);
        }
        if let Some(idx) = switch_idx {
            self.switch_to_tab(idx);
        }
        if let Some(idx) = pin_idx {
            self.toggle_pin_tab(idx);
        }
        if let Some(idx) = close_idx {
            self.close_tab(idx, true);
        }
        if let Some(idx) = close_others_idx {
            self.close_other_tabs(idx);
        }
    }

    fn draw_blue_divider(
        ui: &mut egui::Ui,
        div_xs: &mut Vec<f32>,
        gate_rects: &[egui::Rect],
        pal: &Palette,
    ) {
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(1.0, ui.available_height()),
            egui::Sense::hover(),
        );
        let div_x = rect.center().x;
        div_xs.push(div_x);

        let matching_gate = gate_rects.iter().rev().find(|g| {
            g.right() <= div_x + 2.0
                && div_x - g.right() < 40.0
                && g.bottom() > rect.top()
                && g.top() < rect.bottom()
        });

        let painter = ui.painter();
        if let Some(gate) = matching_gate {
            let cut_top = (gate.top() + 0.75).clamp(rect.top(), rect.bottom());
            let cut_bottom = (gate.bottom() - 0.75).clamp(rect.top(), rect.bottom());
            if cut_top > rect.top() {
                painter.rect_filled(
                    egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x, cut_top)),
                    0.0,
                    pal.accent_blue,
                );
            }
            if rect.bottom() > cut_bottom {
                painter.rect_filled(
                    egui::Rect::from_min_max(egui::pos2(rect.min.x, cut_bottom), rect.max),
                    0.0,
                    pal.accent_blue,
                );
            }
        } else {
            painter.rect_filled(rect, 0.0, pal.accent_blue);
        }
    }

    fn draw_path_gate_bridge(ui: &egui::Ui, row_rect: egui::Rect, div_x: f32, pal: &Palette) {
        let left = row_rect.right() - 3.0;
        let right = div_x + 0.5;
        if right <= left {
            return;
        }
        let bridge_rect = egui::Rect::from_min_max(
            egui::pos2(left, row_rect.top()),
            egui::pos2(right, row_rect.bottom()),
        );
        let p = ui.painter();
        p.rect_filled(bridge_rect, 0.0, pal.selected_bg);
        let stroke = egui::Stroke::new(1.5, pal.accent_blue);
        p.line_segment(
            [
                egui::pos2(left, row_rect.top() + 0.75),
                egui::pos2(right, row_rect.top() + 0.75),
            ],
            stroke,
        );
        p.line_segment(
            [
                egui::pos2(left, row_rect.bottom() - 0.75),
                egui::pos2(right, row_rect.bottom() - 0.75),
            ],
            stroke,
        );
    }

    fn draw_collapsed_strip(
        ui: &mut egui::Ui,
        title: &str,
        tooltip: &str,
        pal: &Palette,
    ) -> egui::Response {
        let strip_w = 24.0;
        let strip_h = ui.available_height();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(strip_w, strip_h), egui::Sense::click());
        let is_hovered = resp.hovered();
        if is_hovered {
            ui.painter().rect_filled(rect, 4.0, pal.bg_hover);
        }

        let galley = ui.painter().layout_no_wrap(
            title.to_string(),
            egui::FontId::proportional(12.0),
            if is_hovered { pal.text_primary } else { pal.text_secondary },
        );
        // Rotate -90 deg so text reads bottom-to-top along the left strip
        let text_pos = egui::pos2(
            rect.center().x - galley.size().y * 0.5,
            rect.top() + 12.0 + galley.size().x,
        );
        let mut shape = egui::epaint::TextShape::new(text_pos, galley, pal.text_secondary);
        shape.angle = -std::f32::consts::FRAC_PI_2;
        ui.painter().add(shape);

        resp.on_hover_text(tooltip)
    }

    fn show_this_pc_column(
        &self,
        ui: &mut egui::Ui,
        col_w: f32,
        collapsed: bool,
        drop_target: &mut Option<PathBuf>,
        gate_rects: &mut Vec<egui::Rect>,
        actions: &mut Vec<PendingAction>,
    ) {
        let pal = self.palette();
        if collapsed {
            let cur_drive = self
                .drives
                .iter()
                .find(|d| self.tab().current_path.starts_with(&d.root))
                .map(|d| d.root.clone())
                .or_else(|| self.drives.first().map(|d| d.root.clone()));
            let resp = Self::draw_collapsed_strip(
                ui,
                "This PC",
                "This PC (click to open drive root)",
                pal,
            );
            if resp.clicked() {
                if let Some(root) = cur_drive {
                    actions.push(PendingAction::Navigate(root));
                }
            }
            return;
        }

        ui.allocate_ui_with_layout(
            egui::vec2(col_w, ui.available_height()),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 22.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.label(egui::RichText::new("💻 This PC").strong().size(13.0));
                    },
                );
                ui.separator();
                ui.add_space(24.0);

                let cur_path = &self.tab().current_path;
                egui::ScrollArea::vertical()
                    .id_salt("this_pc_scroll")
                    .animated(false)
                    .show(ui, |ui| {
                        for (d_idx, drive) in self.drives.iter().enumerate() {
                            let is_active = cur_path.starts_with(&drive.root);
                            let free_str = if drive.total_bytes > 0 {
                                format_drive_free_gb(drive.free_bytes)
                            } else {
                                String::new()
                            };

                            let row_id = ui.scope_id().with(("drive_row", drive.letter));
                            let is_hovered = ui
                                .ctx()
                                .read_response(row_id)
                                .is_some_and(|r| r.hovered());

                            let row_bg = if is_active {
                                pal.selected_bg
                            } else if is_hovered {
                                pal.bg_hover
                            } else if d_idx % 2 == 1 {
                                pal.bg_row_alt
                            } else {
                                egui::Color32::TRANSPARENT
                            };

                            let row_w = ui.available_width();
                            let frame_inner = egui::Frame::NONE
                                .fill(row_bg)
                                .stroke(if is_active {
                                    egui::Stroke::new(1.5, pal.accent_blue)
                                } else {
                                    egui::Stroke::NONE
                                })
                                .corner_radius(if is_active {
                                    egui::CornerRadius {
                                        nw: 5,
                                        ne: 0,
                                        sw: 5,
                                        se: 0,
                                    }
                                } else {
                                    egui::CornerRadius::same(5)
                                })
                                .inner_margin(egui::Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.set_min_width(row_w - 12.0);
                                    ui.set_max_width(row_w - 12.0);
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(row_w - 12.0, 20.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            let mut label_text = egui::RichText::new(format!(
                                                "{} {}:",
                                                drive.kind.icon(),
                                                drive.letter
                                            ))
                                            .size(12.5);
                                            if is_active {
                                                label_text =
                                                    label_text.color(pal.selected_fg);
                                            }
                                            ui.label(label_text);
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    let mut free_rt =
                                                        egui::RichText::new(free_str).size(11.5);
                                                    if is_active {
                                                        free_rt =
                                                            free_rt.color(pal.selected_fg);
                                                    } else {
                                                        free_rt = free_rt.color(pal.text_secondary);
                                                    }
                                                    ui.label(free_rt);
                                                },
                                            );
                                        },
                                    );
                                });

                            if drive.total_bytes > 0 {
                                let used = drive.total_bytes.saturating_sub(drive.free_bytes);
                                let frac = used as f32 / drive.total_bytes as f32;
                                let r = frame_inner.response.rect;
                                let bar_rect = egui::Rect::from_min_max(
                                    egui::pos2(r.left() + 4.0, r.bottom() - 2.0),
                                    egui::pos2(r.right() - 4.0, r.bottom()),
                                );
                                let fill_color = if is_active {
                                    pal.selected_fg
                                } else {
                                    pal.accent_blue
                                };
                                let mut fill_rect = bar_rect;
                                fill_rect.set_width(bar_rect.width() * frac);
                                ui.painter().rect_filled(fill_rect, 1.0, fill_color);
                            }

                            if is_active && ui.is_rect_visible(frame_inner.response.rect) {
                                gate_rects.push(frame_inner.response.rect);
                            }
                            let resp = ui
                                .interact(frame_inner.response.rect, row_id, egui::Sense::click())
                                .on_hover_text(&drive.label);

                            if self.drag_payload.is_some()
                                && ui.rect_contains_pointer(frame_inner.response.rect)
                            {
                                ui.painter().rect_stroke(
                                    frame_inner.response.rect,
                                    2.0,
                                    egui::Stroke::new(1.5, pal.drop_target_stroke),
                                    egui::StrokeKind::Inside,
                                );
                                *drop_target = Some(drive.root.clone());
                            }

                            if resp.clicked() {
                                actions.push(PendingAction::Navigate(drive.root.clone()));
                            }
                            if resp.middle_clicked() {
                                actions.push(PendingAction::OpenInNewTab(drive.root.clone()));
                            }
                        }
                    });
            },
        );
    }

    fn show_ancestor_columns(
        &mut self,
        ui: &mut egui::Ui,
        col_widths: &[f32],
        drop_target: &mut Option<PathBuf>,
        gate_rects: &mut Vec<egui::Rect>,
        div_xs: &mut Vec<f32>,
        actions: &mut Vec<PendingAction>,
    ) {
        let pal = self.palette();
        let cols = std::sync::Arc::clone(&self.tab().ancestor_columns);
        if cols.is_empty() {
            return;
        }

        let cur_path = self.tab().current_path.clone();
        let next_targets: Vec<PathBuf> = (0..cols.len())
            .map(|i| {
                cols.get(i + 1)
                    .map(|(p, _)| p.clone())
                    .unwrap_or_else(|| cur_path.clone())
            })
            .collect();

        for (idx, (dir_path, folders)) in cols.iter().enumerate() {
            Self::draw_blue_divider(ui, div_xs, gate_rects, pal);

            let col_title = dir_path
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| dir_path.to_string_lossy().to_string());

            let active_child = &next_targets[idx];
            let width = col_widths.get(idx).copied().unwrap_or(158.0);

            if width <= 30.0 {
                let resp = Self::draw_collapsed_strip(
                    ui,
                    &col_title,
                    &dir_path.to_string_lossy(),
                    pal,
                );
                if resp.clicked() {
                    actions.push(PendingAction::Navigate(dir_path.clone()));
                }
                if self.drag_payload.is_some() && ui.rect_contains_pointer(resp.rect) {
                    ui.painter().rect_stroke(
                        resp.rect,
                        2.0,
                        egui::Stroke::new(1.5, pal.drop_target_stroke),
                        egui::StrokeKind::Inside,
                    );
                    *drop_target = Some(dir_path.clone());
                }
                continue;
            }

            let col_avail_rect = ui.available_rect_before_wrap();
            let mut item_drop_hit = false;
            let col_out = ui.allocate_ui_with_layout(
                egui::vec2(width, col_avail_rect.height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);

                    // Clicking empty space in an ancestor column navigates to that column's folder.
                    let col_bg = ui.interact(
                        ui.max_rect(),
                        ui.scope_id().with(("ancestor_col_bg", idx)),
                        egui::Sense::click(),
                    );
                    if col_bg.clicked() {
                        actions.push(PendingAction::Navigate(dir_path.clone()));
                    }
                    let col_dir = dir_path.clone();
                    col_bg.context_menu(|ui| {
                        if self.clipboard.is_some()
                            && ui.button(format!("Paste into {col_title}")).clicked()
                        {
                            actions.push(PendingAction::Paste(col_dir.clone()));
                            ui.close();
                        }
                        if ui.button("Open in File Explorer").clicked() {
                            actions.push(PendingAction::OpenInExplorer(col_dir.clone()));
                            ui.close();
                        }
                        if ui.button("Open in Terminal").clicked() {
                            actions.push(PendingAction::OpenInTerminal(col_dir.clone()));
                            ui.close();
                        }
                        Self::show_gdrive_menu_items(ui, &col_dir, actions);
                        if ui.button("Refresh (F5)").clicked() {
                            actions.push(PendingAction::Refresh);
                            ui.close();
                        }
                    });

                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 22.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(&col_title).strong().size(13.0),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                actions.push(PendingAction::Navigate(dir_path.clone()));
                            }
                        },
                    );
                    ui.separator();
                    ui.add_space(24.0);

                    egui::ScrollArea::vertical()
                        .id_salt(("ancestor_col", idx, dir_path))
                        .animated(false)
                        .show(ui, |ui| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                            let row_w = (ui.available_width() - 2.0).max(60.0);
                            for (f_idx, item) in folders.iter().enumerate() {
                                let is_in_chain = item.is_dir && &item.path == active_child;
                                let row_id =
                                    ui.scope_id().with(("ancestor_row", idx, f_idx));
                                let is_hovered = ui
                                    .ctx()
                                    .read_response(row_id)
                                    .is_some_and(|r| r.hovered());

                                let row_bg = if is_in_chain {
                                    pal.selected_bg
                                } else if is_hovered {
                                    pal.bg_hover
                                } else {
                                    egui::Color32::TRANSPARENT
                                };

                                let base_color = if is_in_chain {
                                    pal.selected_fg
                                } else if item.is_hidden {
                                    pal.text_secondary
                                } else {
                                    pal.text_primary
                                };
                                let name_job = highlighted_name_job(
                                    entry_icon(item),
                                    &item.name,
                                    "",
                                    base_color,
                                    is_in_chain,
                                    pal,
                                );

                                let frame_inner = egui::Frame::NONE
                                    .fill(row_bg)
                                    .stroke(if is_in_chain {
                                        egui::Stroke::new(1.5, pal.accent_blue)
                                    } else {
                                        egui::Stroke::NONE
                                    })
                                    .corner_radius(if is_in_chain {
                                        egui::CornerRadius {
                                            nw: 6,
                                            ne: 0,
                                            sw: 6,
                                            se: 0,
                                        }
                                    } else {
                                        egui::CornerRadius::same(6)
                                    })
                                    .inner_margin(egui::Margin::symmetric(6, 3))
                                    .show(ui, |ui| {
                                        ui.set_min_width(row_w);
                                        ui.set_max_width(row_w);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 3.0;
                                            if let Some((badge, color, tip)) =
                                                sync_badge(item.sync_status, pal)
                                            {
                                                ui.label(
                                                    egui::RichText::new(badge)
                                                        .size(11.0)
                                                        .strong()
                                                        .color(color),
                                                )
                                                .on_hover_text(tip);
                                            }
                                            if self.favorites.contains(&item.path) {
                                                ui.label(
                                                    egui::RichText::new("★")
                                                        .size(11.0)
                                                        .color(pal.star_gold),
                                                )
                                                .on_hover_text("Favorite (pinned to top)");
                                            }
                                            let is_renaming_this = self
                                                .inline_rename
                                                .as_ref()
                                                .is_some_and(|r| r.target == item.path);
                                            if let Some(rename) = self
                                                .inline_rename
                                                .as_mut()
                                                .filter(|r| r.target == item.path)
                                            {
                                                ui.label(
                                                    egui::RichText::new(entry_icon(item)).size(13.0),
                                                );
                                                let avail = ui.available_width().max(50.0);
                                                show_inline_rename_edit(
                                                    ui,
                                                    rename,
                                                    item.is_dir,
                                                    avail,
                                                    actions,
                                                );
                                            } else {
                                                ui.add(egui::Label::new(name_job).truncate());
                                            }
                                            let _ = is_renaming_this;
                                        });
                                    });

                                if is_in_chain && ui.is_rect_visible(frame_inner.response.rect) {
                                    gate_rects.push(frame_inner.response.rect);
                                }

                                let is_renaming_this = self
                                    .inline_rename
                                    .as_ref()
                                    .is_some_and(|r| r.target == item.path);
                                let resp = ui
                                    .interact(
                                        frame_inner.response.rect,
                                        row_id,
                                        if is_renaming_this {
                                            egui::Sense::hover()
                                        } else {
                                            egui::Sense::click_and_drag()
                                        },
                                    )
                                    .on_hover_text(&item.name);

                                if resp.drag_started_by(egui::PointerButton::Primary) {
                                    self.drag_payload = Some(vec![item.path.clone()]);
                                }

                                let is_drop_hover = item.is_dir
                                    && self.drag_payload.is_some()
                                    && ui.rect_contains_pointer(frame_inner.response.rect)
                                    && !self
                                        .drag_payload
                                        .as_ref()
                                        .is_some_and(|srcs| srcs.contains(&item.path));
                                if is_drop_hover {
                                    ui.painter().rect_stroke(
                                        frame_inner.response.rect,
                                        2.0,
                                        egui::Stroke::new(1.5, pal.drop_target_stroke),
                                        egui::StrokeKind::Inside,
                                    );
                                    *drop_target = Some(item.path.clone());
                                    item_drop_hit = true;
                                }
                                if resp.clicked() {
                                    actions.push(PendingAction::Open(item.path.clone()));
                                }
                                if resp.middle_clicked() && item.is_dir {
                                    actions.push(PendingAction::OpenInNewTab(item.path.clone()));
                                }
                                resp.context_menu(|ui| {
                                    self.show_entry_context_menu(ui, item, actions);
                                });
                            }
                        });
                },
            );

            let col_full_rect = egui::Rect::from_min_max(
                egui::pos2(col_out.response.rect.left(), col_avail_rect.top()),
                egui::pos2(col_out.response.rect.right(), col_avail_rect.bottom()),
            );

            if self.drag_payload.is_some()
                && !item_drop_hit
                && ui.rect_contains_pointer(col_full_rect)
                && !self
                    .drag_payload
                    .as_ref()
                    .is_some_and(|srcs| srcs.iter().any(|s| s.parent() == Some(dir_path.as_path())))
            {
                ui.painter().rect_stroke(
                    col_full_rect,
                    4.0,
                    egui::Stroke::new(1.5, pal.accent_blue),
                    egui::StrokeKind::Inside,
                );
                *drop_target = Some(dir_path.clone());
            }
        }
    }

    fn show_gdrive_menu_items(
        ui: &mut egui::Ui,
        target: &Path,
        actions: &mut Vec<PendingAction>,
    ) {
        if !is_google_drive_path(target) {
            return;
        }
        ui.separator();
        if ui.button("Open with Google Drive").clicked() {
            actions.push(PendingAction::ShellVerb(
                target.to_path_buf(),
                "Open with Google Drive",
            ));
            ui.close();
        }
        if ui.button("Copy link to clipboard").clicked() {
            actions.push(PendingAction::ShellVerb(
                target.to_path_buf(),
                "Copy link to clipboard",
            ));
            ui.close();
        }
        if ui.button("Share with Google Drive").clicked() {
            actions.push(PendingAction::ShellVerb(
                target.to_path_buf(),
                "Share with Google Drive",
            ));
            ui.close();
        }
    }

    fn show_entry_context_menu(
        &self,
        ui: &mut egui::Ui,
        entry: &FileEntry,
        actions: &mut Vec<PendingAction>,
    ) {
        let targets = self.current_selection_or(&entry.path);
        if ui.button("Open").clicked() {
            actions.push(PendingAction::Open(entry.path.clone()));
            ui.close();
        }
        if ui.button("Open in File Explorer").clicked() {
            actions.push(PendingAction::OpenInExplorer(entry.path.clone()));
            ui.close();
        }
        if ui.button("Open in Terminal").clicked() {
            actions.push(PendingAction::OpenInTerminal(entry.path.clone()));
            ui.close();
        }
        if ui.button("Send with Quick Share").clicked() {
            actions.push(PendingAction::ShellVerb(
                entry.path.clone(),
                "Send with Quick Share",
            ));
            ui.close();
        }
        if entry.sync_status != CloudSyncStatus::None {
            Self::show_gdrive_menu_items(ui, &entry.path, actions);
        }
        let all_fav = targets.iter().all(|p| self.favorites.contains(p));
        let fav_label = if all_fav {
            "★ Remove from Favorites"
        } else {
            "☆ Add to Favorites"
        };
        if ui.button(fav_label).clicked() {
            actions.push(PendingAction::SetFavorite(targets.clone(), !all_fav));
            ui.close();
        }
        ui.separator();
        if ui.button("Copy (Ctrl+C)").clicked() {
            actions.push(PendingAction::Copy(targets.clone()));
            ui.close();
        }
        if ui.button("Cut (Ctrl+X)").clicked() {
            actions.push(PendingAction::Cut(targets.clone()));
            ui.close();
        }
        if entry.is_dir && self.clipboard.is_some() && ui.button("Paste into folder").clicked() {
            actions.push(PendingAction::Paste(entry.path.clone()));
            ui.close();
        }
        ui.separator();
        if ui.button("Rename (F2)").clicked() {
            actions.push(PendingAction::StartRename(entry.path.clone()));
            ui.close();
        }
        if ui.button("Copy Path").clicked() {
            actions.push(PendingAction::CopyPath(entry.path.clone()));
            ui.close();
        }
        if !entry.is_dir && ui.button("Media Info (Ctrl+I)").clicked() {
            actions.push(PendingAction::ShowMediaInfo(entry.path.clone()));
            ui.close();
        }
        ui.separator();
        if ui.button("Compress to ZIP").clicked() {
            actions.push(PendingAction::CompressToZip(targets.clone(), None));
            ui.close();
        }
        if !entry.is_dir && fs_ops::is_archive_file(&entry.path) {
            let mut archive_targets: Vec<PathBuf> = targets
                .iter()
                .filter(|p| !p.is_dir() && fs_ops::is_archive_file(p))
                .cloned()
                .collect();
            if archive_targets.is_empty() {
                archive_targets.push(entry.path.clone());
            }
            let here_label = if archive_targets.len() > 1 {
                format!("Extract {} archives Here", archive_targets.len())
            } else {
                "Extract Here".to_string()
            };
            if ui.button(here_label).clicked() {
                for arch in archive_targets.iter().cloned() {
                    actions.push(PendingAction::ExtractArchive {
                        archive: arch,
                        into_subfolder: false,
                    });
                }
                ui.close();
            }
            let sub_label = if archive_targets.len() > 1 {
                format!("Extract {} archives to subfolders", archive_targets.len())
            } else {
                let stem = entry
                    .path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Extracted");
                format!("Extract to {stem}\\")
            };
            if ui.button(sub_label).clicked() {
                for arch in archive_targets {
                    actions.push(PendingAction::ExtractArchive {
                        archive: arch,
                        into_subfolder: true,
                    });
                }
                ui.close();
            }
        }
        ui.separator();
        if ui
            .button(egui::RichText::new("Move to Recycle Bin (Del)").color(self.palette().error_text))
            .clicked()
        {
            actions.push(PendingAction::RequestTrash(targets));
            ui.close();
        }
    }

    fn show_active_details_pane(
        &mut self,
        ui: &mut egui::Ui,
        _details_w: f32,
        drop_target: &mut Option<PathBuf>,
        gate_rects: &[egui::Rect],
        div_xs: &mut Vec<f32>,
        actions: &mut Vec<PendingAction>,
    ) {
        let pal = self.palette();
        Self::draw_blue_divider(ui, div_xs, gate_rects, pal);

        let folder_title = self.tab().folder_name();

        let actual_details_w = (ui.available_width() - 8.0).max(220.0);
        let details_avail_rect = ui.available_rect_before_wrap();
        let mut details_subfolder_hit = false;
        let details_out = ui.allocate_ui_with_layout(
            egui::vec2(actual_details_w, ui.available_height()),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                // Double-clicking empty space in the current folder panel goes up to the parent folder.
                let details_bg = ui.interact(
                    ui.max_rect(),
                    ui.scope_id().with("details_bg_dblclick"),
                    egui::Sense::click(),
                );
                if details_bg.double_clicked() {
                    if let Some(parent) = self.tab().current_path.parent().map(|p| p.to_path_buf()) {
                        actions.push(PendingAction::Navigate(parent));
                    }
                }
                let active_dir = self.tab().current_path.clone();
                details_bg.context_menu(|ui| {
                    if self.clipboard.is_some() && ui.button("Paste here (Ctrl+V)").clicked() {
                        actions.push(PendingAction::Paste(active_dir.clone()));
                        ui.close();
                    }
                    if ui.button("New Folder (Ctrl+Shift+N)").clicked() {
                        actions.push(PendingAction::StartNewFolder);
                        ui.close();
                    }
                    if ui.button("New File").clicked() {
                        actions.push(PendingAction::StartNewFile);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Open in File Explorer").clicked() {
                        actions.push(PendingAction::OpenInExplorer(active_dir.clone()));
                        ui.close();
                    }
                    if ui.button("Open in Terminal").clicked() {
                        actions.push(PendingAction::OpenInTerminal(active_dir.clone()));
                        ui.close();
                    }
                    Self::show_gdrive_menu_items(ui, &active_dir, actions);
                    if ui.button("Refresh (F5)").clicked() {
                        actions.push(PendingAction::Refresh);
                        ui.close();
                    }
                });

                // Header: Folder name + view toggle + compact filter
                ui.horizontal(|ui| {
                    let title_max_w = (actual_details_w - 250.0).max(80.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(title_max_w, 22.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_max_width(title_max_w);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&folder_title).strong().size(15.0),
                                )
                                .truncate(),
                            );
                            ui.add_space(6.0);
                            let mut view_changed = false;
                            if ui
                                .selectable_label(self.view_mode == ActiveViewMode::Details, "≡")
                                .on_hover_text("Details list view")
                                .clicked()
                            {
                                self.view_mode = ActiveViewMode::Details;
                                view_changed = true;
                            }
                            if ui
                                .selectable_label(
                                    self.view_mode == ActiveViewMode::Thumbnails,
                                    "⊞",
                                )
                                .on_hover_text("Thumbnail grid view")
                                .clicked()
                            {
                                self.view_mode = ActiveViewMode::Thumbnails;
                                view_changed = true;
                            }
                            if view_changed {
                                let cur = self.tab().current_path.clone();
                                self.path_views.insert(cur, self.view_mode);
                                self.save_session();
                            }
                        },
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let filter_resp = ui.add(
                            egui::TextEdit::singleline(&mut self.tabs[self.active_tab].filter)
                                .hint_text("Search... (Ctrl+F)")
                                .desired_width(170.0),
                        );
                        if self.focus_filter {
                            filter_resp.request_focus();
                            let char_len = self.tabs[self.active_tab].filter.chars().count();
                            let mut state = egui::TextEdit::load_state(ui.ctx(), filter_resp.id)
                                .unwrap_or_default();
                            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(char_len),
                            )));
                            egui::TextEdit::store_state(ui.ctx(), filter_resp.id, state);
                            self.focus_filter = false;
                        }
                        if filter_resp.changed() {
                            let tab = &mut self.tabs[self.active_tab];
                            tab.recursive_search = !tab.filter.trim().is_empty();
                            self.reload_active_tab_filter_only();
                        }
                    });
                });

                if self.editing_path {
                    ui.horizontal(|ui| {
                        let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.path_input)
                                .desired_width(ui.available_width() - 45.0),
                        );
                        if self.focus_path {
                            resp.request_focus();
                            let char_len = self.path_input.chars().count();
                            let mut state = egui::TextEdit::load_state(ui.ctx(), resp.id)
                                .unwrap_or_default();
                            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(char_len),
                            )));
                            egui::TextEdit::store_state(ui.ctx(), resp.id, state);
                            self.focus_path = false;
                        }
                        if (resp.has_focus() || resp.lost_focus()) && enter_pressed {
                            let target = self.path_input.trim().trim_matches('"');
                            actions.push(PendingAction::Navigate(PathBuf::from(target)));
                        } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            self.editing_path = false;
                        }
                        if ui.button("Go").clicked() {
                            let target = self.path_input.trim().trim_matches('"');
                            actions.push(PendingAction::Navigate(PathBuf::from(target)));
                        }
                    });
                }

                ui.separator();

                // Blue type-to-filter banner like OneCommander
                if !self.tab().filter.is_empty() {
                    let mut clear_filter = false;
                    let query = self.tab().filter.clone();
                    let label_prefix = if self.tab().recursive_search {
                        "Search (subfolders):"
                    } else {
                        "Filter:"
                    };
                    egui::Frame::NONE
                        .fill(pal.selected_bg)
                        .stroke(egui::Stroke::new(1.0, pal.accent_blue))
                        .corner_radius(6.0)
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("{label_prefix} {query}"))
                                        .size(12.5)
                                        .color(pal.selected_fg),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("×")
                                                        .size(13.0)
                                                        .color(pal.selected_fg),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text("Clear filter (Esc)")
                                            .clicked()
                                        {
                                            clear_filter = true;
                                        }
                                    },
                                );
                            });
                        });
                    if clear_filter {
                        let tab = &mut self.tabs[self.active_tab];
                        tab.filter.clear();
                        tab.recursive_search = false;
                        self.reload_active_tab_filter_only();
                    }
                    ui.add_space(4.0);
                }

                // Column headers
                let mut sort_changed = false;
                let row_inner_w = (actual_details_w - 16.0).max(200.0);
                let mod_w = 145.0;
                let size_w = 80.0;
                let spacing = ui.spacing().item_spacing.x * 3.0;
                let max_name_w = (row_inner_w - mod_w - size_w - spacing - 8.0).max(140.0);
                let name_w = self.name_col_width.clamp(140.0, max_name_w);

                let sort_label = |sort_by: SortBy, sort_order: SortOrder, label: &str, col: SortBy| {
                    let arrow = if sort_by == col {
                        match sort_order {
                            SortOrder::Asc => " ▲",
                            SortOrder::Desc => " ▼",
                        }
                    } else {
                        ""
                    };
                    format!("{label}{arrow}")
                };

                let mut save_col_width = false;
                if self.view_mode == ActiveViewMode::Details {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    let mut sort_hdr = |ui: &mut egui::Ui,
                                        label: &str,
                                        col: SortBy,
                                        width: f32,
                                        right_align: bool| {
                        let text = sort_label(self.sort_by, self.sort_order, label, col);
                        let layout = if right_align {
                            egui::Layout::right_to_left(egui::Align::Center)
                        } else {
                            egui::Layout::left_to_right(egui::Align::Center)
                        };
                        ui.allocate_ui_with_layout(egui::vec2(width, 20.0), layout, |ui| {
                            ui.set_min_width(width);
                            ui.set_max_width(width);
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(text)
                                            .size(11.5)
                                            .weak(),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                if self.sort_by == col {
                                    self.sort_order = self.sort_order.toggle();
                                } else {
                                    self.sort_by = col;
                                    self.sort_order = SortOrder::Asc;
                                }
                                sort_changed = true;
                            }
                        });
                    };

                    sort_hdr(ui, "Name", SortBy::Name, name_w, false);

                    // Draggable divider between Name and Modified/Size
                    let (div_rect, div_resp) = ui.allocate_exact_size(
                        egui::vec2(6.0, 20.0),
                        egui::Sense::drag(),
                    );
                    let div_active = div_resp.hovered() || div_resp.dragged();
                    if div_active {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                    let line_x = div_rect.center().x;
                    ui.painter().line_segment(
                        [
                            egui::pos2(line_x, div_rect.top() + 3.0),
                            egui::pos2(line_x, div_rect.bottom() - 3.0),
                        ],
                        egui::Stroke::new(
                            if div_active { 2.0 } else { 1.0 },
                            if div_active { pal.accent_blue } else { pal.outline_subtle },
                        ),
                    );
                    if div_resp.dragged() {
                        self.name_col_width =
                            (self.name_col_width + div_resp.drag_delta().x).clamp(140.0, max_name_w);
                    }
                    if div_resp.drag_stopped() {
                        save_col_width = true;
                    }

                    sort_hdr(ui, "Modified", SortBy::Modified, mod_w, false);
                    sort_hdr(ui, "Size", SortBy::Size, size_w, true);
                });
                } else {
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Sort:").size(11.5).weak());
                        for (label, col) in [
                            ("Name", SortBy::Name),
                            ("Modified", SortBy::Modified),
                            ("Created", SortBy::Created),
                            ("Size", SortBy::Size),
                        ] {
                            let text = sort_label(self.sort_by, self.sort_order, label, col);
                            if ui
                                .selectable_label(
                                    self.sort_by == col,
                                    egui::RichText::new(text).size(11.5),
                                )
                                .clicked()
                            {
                                if self.sort_by == col {
                                    self.sort_order = self.sort_order.toggle();
                                } else {
                                    self.sort_by = col;
                                    self.sort_order = SortOrder::Asc;
                                }
                                sort_changed = true;
                            }
                        }
                    });
                }

                if save_col_width {
                    self.save_session();
                }

                if sort_changed {
                    let cur = self.tab().current_path.clone();
                    self.path_sorts
                        .insert(cur, (self.sort_by, self.sort_order));
                    let is_rec_search =
                        self.tab().recursive_search && !self.tab().filter.trim().is_empty();
                    if is_rec_search {
                        self.reload_active_tab_filter_only();
                    } else {
                        let sort_by = self.sort_by;
                        let sort_order = self.sort_order;
                        let tab = &mut self.tabs[self.active_tab];
                        let entries = std::sync::Arc::make_mut(&mut tab.entries);
                        fs_ops::sort_entries(
                            entries,
                            &tab.filter,
                            sort_by,
                            sort_order,
                            Some(&self.folder_sizes),
                            &self.favorites,
                        );
                    }
                    self.save_session();
                }
                ui.add_space(2.0);

                // Rows
                let mut entries = std::sync::Arc::clone(&self.tab().entries);
                if let Some(rename) = self.inline_rename.as_ref().filter(|r| r.is_new_folder) {
                    let cur_path = &self.tab().current_path;
                    if rename.target.parent() == Some(cur_path.as_path()) {
                        let mut list = Vec::with_capacity(entries.len() + 1);
                        list.push(FileEntry {
                            name: rename.input.clone(),
                            name_lower: rename.input.to_lowercase(),
                            path: rename.target.clone(),
                            is_dir: true,
                            is_hidden: false,
                            size: 0,
                            size_str: String::new(),
                            created: None,
                            modified: None,
                            modified_str: String::new(),
                            extension: String::new(),
                            sync_status: CloudSyncStatus::None,
                        });
                        list.extend(entries.iter().cloned());
                        entries = std::sync::Arc::new(list);
                    }
                }
                let active_filter = self.tab().filter.clone();
                let last_clicked_path = self.tab().last_clicked.clone();
                let mut row_rects: Vec<(PathBuf, egui::Rect)> = Vec::new();
                let mut any_row_interacted = false;

                let scroll_out = if self.view_mode == ActiveViewMode::Thumbnails {
                    let tile_gap = 6.0f32;
                    let target_h = (self.thumb_size * 0.90).clamp(80.0, 320.0);

                    let pending_new_folder = self
                        .inline_rename
                        .as_ref()
                        .filter(|r| r.is_new_folder)
                        .map(|r| (r.target.clone(), r.input.clone()));
                    let entries_ptr = std::sync::Arc::as_ptr(&entries) as usize;
                    let entries_len = entries.len();
                    let row_inner_w_bits = row_inner_w.to_bits();
                    let thumb_size_bits = self.thumb_size.to_bits();
                    let cache_hit = self.river_cache.entries_ptr == entries_ptr
                        && self.river_cache.entries_len == entries_len
                        && self.river_cache.pending_new_folder == pending_new_folder
                        && self.river_cache.row_inner_w_bits == row_inner_w_bits
                        && self.river_cache.thumb_size_bits == thumb_size_bits
                        && self.river_cache.thumb_cache_gen == self.thumb_cache_gen;

                    if !cache_hit {
                        let mut river_rows: Vec<RiverRow> = Vec::new();
                        let mut cur_start = 0usize;
                        let mut cur_aspects: Vec<f32> = Vec::new();
                        let mut sum_w = 0.0f32;
                        let mut cur_y = 0.0f32;

                        for (idx, entry) in entries.iter().enumerate() {
                            let aspect = self
                                .thumb_cache
                                .get(&entry.path)
                                .map(|tex| {
                                    let sz = tex.resolution_vec2();
                                    (sz.x / sz.y.max(1.0)).clamp(0.45, 2.6)
                                })
                                .unwrap_or(1.15);
                            let item_w = target_h * aspect;
                            cur_aspects.push(aspect);
                            sum_w += item_w;

                            let count = cur_aspects.len();
                            let gaps = tile_gap * (count.saturating_sub(1) as f32);
                            let avail = (row_inner_w - gaps).max(80.0);
                            if sum_w >= avail {
                                let row_h = (target_h * (avail / sum_w))
                                    .clamp(target_h * 0.60, target_h * 1.45);
                                let mut widths: Vec<f32> =
                                    cur_aspects.iter().map(|a| (row_h * a).max(48.0)).collect();
                                let used: f32 = widths.iter().sum();
                                if let Some(last) = widths.last_mut() {
                                    *last = (*last + (avail - used)).max(48.0);
                                }
                                river_rows.push(RiverRow {
                                    start: cur_start,
                                    end: idx + 1,
                                    height: row_h,
                                    widths,
                                    y: cur_y,
                                });
                                cur_y += row_h + tile_gap;
                                cur_start = idx + 1;
                                cur_aspects.clear();
                                sum_w = 0.0;
                            }
                        }
                        if !cur_aspects.is_empty() {
                            let widths: Vec<f32> = cur_aspects
                                .iter()
                                .map(|a| (target_h * a).max(48.0))
                                .collect();
                            river_rows.push(RiverRow {
                                start: cur_start,
                                end: entries.len(),
                                height: target_h,
                                widths,
                                y: cur_y,
                            });
                        }
                        self.river_cache = RiverLayoutCache {
                            entries_ptr,
                            entries_len,
                            pending_new_folder,
                            row_inner_w_bits,
                            thumb_size_bits,
                            thumb_cache_gen: self.thumb_cache_gen,
                            rows: river_rows,
                        };
                    }
                    let river_rows = std::mem::take(&mut self.river_cache.rows);

                    let out = egui::ScrollArea::vertical()
                        .id_salt("details_rows_scroll")
                        .animated(false)
                        .show_viewport(ui, |ui, viewport| {
                            ui.set_min_width(row_inner_w);
                            ui.spacing_mut().item_spacing.y = tile_gap;

                            if self.scroll_to_selected {
                                if let Some(target_idx) = last_clicked_path
                                    .as_ref()
                                    .and_then(|p| entries.iter().position(|e| &e.path == p))
                                {
                                    if let Some(rr) = river_rows
                                        .iter()
                                        .find(|r| target_idx >= r.start && target_idx < r.end)
                                    {
                                        let y = ui.max_rect().top() + rr.y;
                                        ui.scroll_to_rect(
                                            egui::Rect::from_min_size(
                                                egui::pos2(ui.max_rect().left(), y),
                                                egui::vec2(row_inner_w, rr.height),
                                            ),
                                            None,
                                        );
                                    }
                                    self.scroll_to_selected = false;
                                }
                            }

                            let first_vis = river_rows
                                .iter()
                                .position(|r| r.y + r.height >= viewport.min.y)
                                .unwrap_or(river_rows.len());
                            let last_vis = river_rows
                                .iter()
                                .rposition(|r| r.y <= viewport.max.y)
                                .map(|i| i + 1)
                                .unwrap_or(first_vis);

                            let top_skip = river_rows.get(first_vis).map(|r| r.y).unwrap_or(0.0);
                            if top_skip > 0.0 {
                                ui.allocate_exact_size(
                                    egui::vec2(row_inner_w, top_skip),
                                    egui::Sense::hover(),
                                );
                            }

                            let mut new_thumbs: Vec<PathBuf> = Vec::new();
                            for rr in &river_rows[first_vis..last_vis.max(first_vis)] {
                                let row_h = rr.height;
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = tile_gap;
                                    for (offset, entry) in entries[rr.start..rr.end].iter().enumerate() {
                                        let tile_w = rr.widths[offset];
                                        let is_selected =
                                            self.tabs[self.active_tab].selected.contains(&entry.path);
                                        let is_renaming_this = self
                                            .inline_rename
                                            .as_ref()
                                            .is_some_and(|r| r.target == entry.path);
                                        let (tile_rect, tile_resp) = ui.allocate_exact_size(
                                            egui::vec2(tile_w, row_h),
                                            if is_renaming_this {
                                                egui::Sense::hover()
                                            } else {
                                                egui::Sense::click_and_drag()
                                            },
                                        );
                                        let is_hovered =
                                            tile_resp.hovered() || ui.rect_contains_pointer(tile_rect);
                                        let tile_resp = tile_resp.on_hover_text(&entry.name);

                                        let bg = if is_selected {
                                            pal.selected_bg
                                        } else if is_hovered {
                                            pal.bg_hover
                                        } else {
                                            pal.bg_surface
                                        };
                                        let stroke = if is_selected {
                                            egui::Stroke::new(2.0, pal.accent_blue)
                                        } else if is_hovered {
                                            egui::Stroke::new(1.0, pal.accent_blue)
                                        } else {
                                            egui::Stroke::new(1.0, pal.outline_subtle)
                                        };

                                        let is_thumb_media =
                                            !entry.is_dir && is_thumbnail_ext(&entry.extension);
                                        if is_thumb_media {
                                            let sig = (
                                                entry.size,
                                                entry.modified.map(|m| m.timestamp_millis()),
                                            );
                                            if self.thumb_requested.get(&entry.path) != Some(&sig) {
                                                self.thumb_retry.remove(&entry.path);
                                                self.thumb_requested.insert(entry.path.clone(), sig);
                                                new_thumbs.push(entry.path.clone());
                                            }
                                        }

                                        let p = ui.painter();

                                        if let Some(tex) = self.thumb_cache.get(&entry.path) {
                                            self.thumb_tick = self.thumb_tick.wrapping_add(1);
                                            self.thumb_last_used
                                                .insert(entry.path.clone(), self.thumb_tick);
                                            p.rect_filled(tile_rect, 6.0, pal.bg_surface);
                                            let tex_sz = tex.resolution_vec2();
                                            let scale = (tile_rect.width() / tex_sz.x)
                                                .max(tile_rect.height() / tex_sz.y);
                                            let draw_sz = tex_sz * scale;
                                            let frac_x = (tile_rect.width() / draw_sz.x).min(1.0);
                                            let frac_y = (tile_rect.height() / draw_sz.y).min(1.0);
                                            let uv_rect = egui::Rect::from_min_max(
                                                egui::pos2(0.5 - frac_x * 0.5, 0.5 - frac_y * 0.5),
                                                egui::pos2(0.5 + frac_x * 0.5, 0.5 + frac_y * 0.5),
                                            );
                                            p.add(
                                                egui::epaint::RectShape::filled(
                                                    tile_rect,
                                                    6.0,
                                                    egui::Color32::WHITE,
                                                )
                                                .with_texture(tex.id(), uv_rect),
                                            );
                                            if !is_renaming_this {
                                                let mut name_job = highlighted_name_job(
                                                    "",
                                                    &entry.name,
                                                    &active_filter,
                                                    egui::Color32::WHITE,
                                                    is_selected,
                                                    pal,
                                                );
                                                name_job.wrap.max_width =
                                                    (tile_rect.width() - 12.0).max(24.0);
                                                name_job.wrap.max_rows = 2;
                                                name_job.wrap.break_anywhere = true;
                                                let galley = p.layout_job(name_job);
                                                let cap_h = (galley.size().y + 6.0)
                                                    .clamp(20.0, (row_h * 0.48).max(20.0));
                                                let cap_rect = egui::Rect::from_min_max(
                                                    egui::pos2(
                                                        tile_rect.left(),
                                                        tile_rect.bottom() - cap_h,
                                                    ),
                                                    tile_rect.max,
                                                );
                                                let cap_alpha = if is_selected || is_hovered {
                                                    215
                                                } else {
                                                    165
                                                };
                                                p.rect_filled(
                                                    cap_rect,
                                                    egui::CornerRadius {
                                                        nw: 0,
                                                        ne: 0,
                                                        sw: 6,
                                                        se: 6,
                                                    },
                                                    egui::Color32::from_rgba_unmultiplied(
                                                        18, 20, 24, cap_alpha,
                                                    ),
                                                );
                                                let clipped_p = p.with_clip_rect(cap_rect);
                                                clipped_p.galley(
                                                    egui::pos2(
                                                        cap_rect.left() + 6.0,
                                                        cap_rect.center().y - galley.size().y * 0.5,
                                                    ),
                                                    galley,
                                                    egui::Color32::WHITE,
                                                );
                                            }
                                        } else {
                                            p.rect_filled(tile_rect, 6.0, bg);
                                            let icon_sz = (row_h * 0.34).clamp(20.0, 56.0);
                                            p.text(
                                                egui::pos2(
                                                    tile_rect.center().x,
                                                    tile_rect.center().y - 8.0,
                                                ),
                                                egui::Align2::CENTER_CENTER,
                                                entry_icon(entry),
                                                egui::FontId::proportional(icon_sz),
                                                pal.text_primary,
                                            );
                                            let base_color = if is_selected {
                                                pal.selected_fg
                                            } else if entry.is_hidden {
                                                pal.text_secondary
                                            } else {
                                                pal.text_primary
                                            };
                                            if !is_renaming_this {
                                                let mut name_job = highlighted_name_job(
                                                    "",
                                                    &entry.name,
                                                    &active_filter,
                                                    base_color,
                                                    is_selected,
                                                    pal,
                                                );
                                                name_job.wrap.max_width =
                                                    (tile_rect.width() - 12.0).max(24.0);
                                                name_job.wrap.max_rows = 2;
                                                name_job.wrap.break_anywhere = true;
                                                let galley = p.layout_job(name_job);
                                                let clipped_p = p.with_clip_rect(tile_rect.shrink(4.0));
                                                clipped_p.galley(
                                                    egui::pos2(
                                                        (tile_rect.center().x
                                                            - galley.size().x * 0.5)
                                                            .max(tile_rect.left() + 6.0),
                                                        tile_rect.bottom() - galley.size().y - 6.0,
                                                    ),
                                                    galley,
                                                    base_color,
                                                );
                                            }
                                        }

                                        if let Some((badge, color, _tip)) =
                                            sync_badge(entry.sync_status, pal)
                                        {
                                            p.text(
                                                egui::pos2(
                                                    tile_rect.left() + 6.0,
                                                    tile_rect.top() + 5.0,
                                                ),
                                                egui::Align2::LEFT_TOP,
                                                badge,
                                                egui::FontId::proportional(11.0),
                                                color,
                                            );
                                        }
                                        if self.favorites.contains(&entry.path) {
                                            p.text(
                                                egui::pos2(
                                                    tile_rect.right() - 6.0,
                                                    tile_rect.top() + 5.0,
                                                ),
                                                egui::Align2::RIGHT_TOP,
                                                "★",
                                                egui::FontId::proportional(12.0),
                                                pal.star_gold,
                                            );
                                        }

                                        p.rect_stroke(
                                            tile_rect,
                                            6.0,
                                            stroke,
                                            egui::StrokeKind::Inside,
                                        );

                                        if let Some(rename) = self
                                            .inline_rename
                                            .as_mut()
                                            .filter(|r| r.target == entry.path)
                                        {
                                            let edit_rect = egui::Rect::from_min_max(
                                                egui::pos2(
                                                    tile_rect.left() + 4.0,
                                                    tile_rect.bottom() - 26.0,
                                                ),
                                                egui::pos2(
                                                    tile_rect.right() - 4.0,
                                                    tile_rect.bottom() - 4.0,
                                                ),
                                            );
                                            ui.scope_builder(
                                                egui::UiBuilder::new().max_rect(edit_rect),
                                                |ui| {
                                                    show_inline_rename_edit(
                                                        ui,
                                                        rename,
                                                        entry.is_dir,
                                                        edit_rect.width(),
                                                        actions,
                                                    );
                                                },
                                            );
                                        }

                                        row_rects.push((entry.path.clone(), tile_rect));

                                        if tile_resp
                                            .drag_started_by(egui::PointerButton::Primary)
                                            && self.marquee_start.is_none()
                                        {
                                            any_row_interacted = true;
                                            let paths = if self
                                                .tab()
                                                .selected
                                                .contains(&entry.path)
                                                && !self.tab().selected.is_empty()
                                            {
                                                self.tab().selected.iter().cloned().collect()
                                            } else {
                                                let tab = &mut self.tabs[self.active_tab];
                                                tab.selected.clear();
                                                tab.selected.insert(entry.path.clone());
                                                tab.last_clicked = Some(entry.path.clone());
                                                vec![entry.path.clone()]
                                            };
                                            self.drag_payload = Some(paths);
                                        }

                                        if entry.is_dir
                                            && self.drag_payload.is_some()
                                            && ui.rect_contains_pointer(tile_rect)
                                            && !self
                                                .drag_payload
                                                .as_ref()
                                                .is_some_and(|srcs| srcs.contains(&entry.path))
                                        {
                                            ui.painter().rect_stroke(
                                                tile_rect,
                                                6.0,
                                                egui::Stroke::new(1.5, pal.drop_target_stroke),
                                                egui::StrokeKind::Inside,
                                            );
                                            *drop_target = Some(entry.path.clone());
                                            details_subfolder_hit = true;
                                        }

                                        if tile_resp.clicked() {
                                            any_row_interacted = true;
                                            let mods = ui.input(|i| i.modifiers);
                                            if mods.ctrl || mods.command || mods.shift {
                                                self.select_entry(entry, mods);
                                            } else {
                                                actions
                                                    .push(PendingAction::Open(entry.path.clone()));
                                            }
                                        }
                                        if tile_resp.middle_clicked() && entry.is_dir {
                                            any_row_interacted = true;
                                            actions.push(PendingAction::OpenInNewTab(
                                                entry.path.clone(),
                                            ));
                                        }
                                        if tile_resp.secondary_clicked() {
                                            any_row_interacted = true;
                                            if !self.tabs[self.active_tab]
                                                .selected
                                                .contains(&entry.path)
                                            {
                                                self.select_entry(entry, egui::Modifiers::NONE);
                                            }
                                        }
                                        tile_resp.context_menu(|ui| {
                                            self.show_entry_context_menu(ui, entry, actions);
                                        });
                                    }
                                });
                            }
                            if !new_thumbs.is_empty() {
                                self.thumb_queue.push_batch_lifo(new_thumbs);
                            }

                            let total_h = river_rows
                                .last()
                                .map(|r| r.y + r.height)
                                .unwrap_or(0.0);
                            let rendered_end = river_rows
                                .get(last_vis.saturating_sub(1))
                                .map(|r| r.y + r.height)
                                .unwrap_or(top_skip);
                            let bottom_skip = (total_h - rendered_end).max(0.0);
                            if bottom_skip > 0.0 {
                                ui.allocate_exact_size(
                                    egui::vec2(row_inner_w, bottom_skip),
                                    egui::Sense::hover(),
                                );
                            }
                        });
                    self.river_cache.rows = river_rows;
                    out
                } else {
                    let row_h = 24.0f32;
                    egui::ScrollArea::vertical()
                        .id_salt("details_rows_scroll")
                        .animated(false)
                        .show_rows(ui, row_h, entries.len(), |ui, row_range| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                            if self.scroll_to_selected {
                                if let Some(target_idx) = last_clicked_path
                                    .as_ref()
                                    .and_then(|p| entries.iter().position(|e| &e.path == p))
                                {
                                    let y = ui.max_rect().top()
                                        + (target_idx as f32)
                                            * (row_h + ui.spacing().item_spacing.y);
                                    ui.scroll_to_rect(
                                        egui::Rect::from_min_size(
                                            egui::pos2(ui.max_rect().left(), y),
                                            egui::vec2(row_inner_w, row_h),
                                        ),
                                        None,
                                    );
                                    self.scroll_to_selected = false;
                                }
                            }
                            for row_idx in row_range {
                                let entry = &entries[row_idx];
                            let is_selected =
                                self.tabs[self.active_tab].selected.contains(&entry.path);
                            let icon = entry_icon(entry);
                            let mod_str: &str = &entry.modified_str;
                            let is_pending_new_folder = self
                                .inline_rename
                                .as_ref()
                                .is_some_and(|r| r.is_new_folder && r.target == entry.path);
                            let size_cow: std::borrow::Cow<'_, str> = if is_pending_new_folder {
                                std::borrow::Cow::Borrowed("")
                            } else if entry.is_dir {
                                match self.folder_sizes.get(&entry.path) {
                                    Some(&s) => std::borrow::Cow::Owned(format_size(s)),
                                    None => std::borrow::Cow::Borrowed("..."),
                                }
                            } else {
                                std::borrow::Cow::Borrowed(&entry.size_str)
                            };

                            let row_id = ui.scope_id().with(("detail_row", row_idx));
                            let is_hovered = ui
                                .ctx()
                                .read_response(row_id)
                                .is_some_and(|r| r.hovered());

                            let row_bg = if is_selected {
                                pal.selected_bg
                            } else if is_hovered {
                                pal.bg_hover
                            } else if row_idx % 2 == 1 {
                                pal.bg_row_alt
                            } else {
                                egui::Color32::TRANSPARENT
                            };

                            let base_color = if is_selected {
                                pal.selected_fg
                            } else if entry.is_hidden {
                                pal.text_secondary
                            } else {
                                pal.text_primary
                            };
                            let name_job = highlighted_name_job(
                                icon,
                                &entry.name,
                                &active_filter,
                                base_color,
                                is_selected,
                                pal,
                            );

                            let frame_inner = egui::Frame::NONE
                                .fill(row_bg)
                                .corner_radius(5.0)
                                .inner_margin(egui::Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.set_min_width(row_inner_w);
                                    ui.set_max_width(row_inner_w);
                                    ui.horizontal(|ui| {
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(name_w, 20.0),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.set_min_width(name_w);
                                                ui.set_max_width(name_w);
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                if let Some((badge, color, tip)) =
                                                    sync_badge(entry.sync_status, pal)
                                                {
                                                    ui.label(
                                                        egui::RichText::new(badge)
                                                            .size(11.5)
                                                            .strong()
                                                            .color(color),
                                                    )
                                                    .on_hover_text(tip);
                                                }
                                                if self.favorites.contains(&entry.path) {
                                                    ui.label(
                                                        egui::RichText::new("★")
                                                            .size(11.5)
                                                            .color(pal.star_gold),
                                                    )
                                                    .on_hover_text("Favorite (pinned to top)");
                                                }
                                                if let Some(rename) = self
                                                    .inline_rename
                                                    .as_mut()
                                                    .filter(|r| r.target == entry.path)
                                                {
                                                    ui.label(
                                                        egui::RichText::new(icon).size(13.0),
                                                    );
                                                    let avail = ui.available_width().max(60.0);
                                                    show_inline_rename_edit(
                                                        ui,
                                                        rename,
                                                        entry.is_dir,
                                                        avail,
                                                        actions,
                                                    );
                                                } else {
                                                    ui.add(
                                                        egui::Label::new(name_job).truncate(),
                                                    );
                                                }
                                            },
                                        );
                                        ui.add_space(6.0);
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(mod_w, 20.0),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.set_min_width(mod_w);
                                                ui.set_max_width(mod_w);
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(mod_str)
                                                            .size(11.5)
                                                            .weak(),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(size_w, 20.0),
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.set_min_width(size_w);
                                                ui.set_max_width(size_w);
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(size_cow.into_owned())
                                                            .size(11.5),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );
                                    });
                                });

                            let is_renaming_this = self
                                .inline_rename
                                .as_ref()
                                .is_some_and(|r| r.target == entry.path);
                            let row_resp = ui.interact(
                                frame_inner.response.rect,
                                row_id,
                                if is_renaming_this {
                                    egui::Sense::hover()
                                } else {
                                    egui::Sense::click_and_drag()
                                },
                            );
                            row_rects.push((entry.path.clone(), frame_inner.response.rect));

                            if row_resp.drag_started_by(egui::PointerButton::Primary)
                                && self.marquee_start.is_none()
                            {
                                any_row_interacted = true;
                                let paths = if self.tab().selected.contains(&entry.path)
                                    && !self.tab().selected.is_empty()
                                {
                                    self.tab().selected.iter().cloned().collect()
                                } else {
                                    let tab = &mut self.tabs[self.active_tab];
                                    tab.selected.clear();
                                    tab.selected.insert(entry.path.clone());
                                    tab.last_clicked = Some(entry.path.clone());
                                    vec![entry.path.clone()]
                                };
                                self.drag_payload = Some(paths);
                            }

                            if entry.is_dir
                                && self.drag_payload.is_some()
                                && ui.rect_contains_pointer(frame_inner.response.rect)
                                && !self
                                    .drag_payload
                                    .as_ref()
                                    .is_some_and(|srcs| srcs.contains(&entry.path))
                            {
                                ui.painter().rect_stroke(
                                    frame_inner.response.rect,
                                    2.0,
                                    egui::Stroke::new(1.5, pal.drop_target_stroke),
                                    egui::StrokeKind::Inside,
                                );
                                *drop_target = Some(entry.path.clone());
                                details_subfolder_hit = true;
                            }

                            if self.scroll_to_selected
                                && self.tab().last_clicked.as_ref() == Some(&entry.path)
                            {
                                row_resp.scroll_to_me(None);
                                self.scroll_to_selected = false;
                            }

                            if row_resp.clicked() {
                                any_row_interacted = true;
                                let mods = ui.input(|i| i.modifiers);
                                if mods.ctrl || mods.command || mods.shift {
                                    self.select_entry(entry, mods);
                                } else {
                                    actions.push(PendingAction::Open(entry.path.clone()));
                                }
                            }
                            if row_resp.middle_clicked() && entry.is_dir {
                                any_row_interacted = true;
                                actions.push(PendingAction::OpenInNewTab(entry.path.clone()));
                            }
                            if row_resp.secondary_clicked() {
                                any_row_interacted = true;
                                if !self.tabs[self.active_tab]
                                    .selected
                                    .contains(&entry.path)
                                {
                                    self.select_entry(entry, egui::Modifiers::NONE);
                                }
                            }
                            row_resp.context_menu(|ui| {
                                self.show_entry_context_menu(ui, entry, actions);
                            });
                        }
                    })
                };

                // Drag-select (marquee box): middle-drag anywhere in the list, or left-drag from empty space
                let list_rect = scroll_out.inner_rect;
                let (
                    primary_pressed,
                    middle_pressed,
                    primary_down,
                    middle_down,
                    pointer_pos,
                    mods_ctrl,
                    mods_shift,
                ) = ui.input(|i| {
                    (
                        i.pointer.primary_pressed(),
                        i.pointer.button_pressed(egui::PointerButton::Middle),
                        i.pointer.primary_down(),
                        i.pointer.button_down(egui::PointerButton::Middle),
                        i.pointer.interact_pos(),
                        i.modifiers.ctrl || i.modifiers.command,
                        i.modifiers.shift,
                    )
                });
                let mods_ctrl_shift = mods_ctrl || mods_shift;

                let overlay_open = egui::Popup::is_any_open(ui.ctx())
                    || self.drop_menu.is_some()
                    || self.modal.is_some();
                if self.drag_payload.is_none()
                    && !overlay_open
                    && ui.rect_contains_pointer(list_rect)
                {
                    if middle_pressed {
                        self.marquee_start = pointer_pos;
                        self.marquee_button = Some(egui::PointerButton::Middle);
                        if mods_ctrl_shift {
                            self.marquee_base_selected =
                                self.tabs[self.active_tab].selected.clone();
                        } else {
                            self.marquee_base_selected.clear();
                        }
                    } else if primary_pressed && !any_row_interacted {
                        let on_row = pointer_pos.is_some_and(|p| {
                            row_rects.iter().any(|(_, r)| r.contains(p))
                        });
                        if !on_row {
                            self.marquee_start = pointer_pos;
                            self.marquee_button = Some(egui::PointerButton::Primary);
                            if mods_ctrl_shift {
                                self.marquee_base_selected =
                                    self.tabs[self.active_tab].selected.clone();
                            } else {
                                self.marquee_base_selected.clear();
                                self.tabs[self.active_tab].selected.clear();
                            }
                        }
                    }
                }

                let marquee_active = match self.marquee_button {
                    Some(egui::PointerButton::Middle) => middle_down,
                    Some(egui::PointerButton::Primary) => primary_down,
                    _ => false,
                };

                if let (Some(start), Some(cur)) = (self.marquee_start, pointer_pos) {
                    if marquee_active {
                        let marquee = egui::Rect::from_two_pos(start, cur);
                        if marquee.width() > 3.0 || marquee.height() > 3.0 {
                            ui.painter().rect(
                                marquee,
                                2.0,
                                pal.marquee_fill,
                                egui::Stroke::new(1.0, pal.accent_blue),
                                egui::StrokeKind::Inside,
                            );
                            let tab = &mut self.tabs[self.active_tab];
                            tab.selected = self.marquee_base_selected.clone();
                            for (p, r) in &row_rects {
                                if r.intersects(marquee) {
                                    if mods_ctrl && !mods_shift {
                                        if tab.selected.contains(p) {
                                            tab.selected.remove(p);
                                        } else {
                                            tab.selected.insert(p.clone());
                                        }
                                    } else {
                                        tab.selected.insert(p.clone());
                                    }
                                }
                            }
                        }
                    }
                }
                if !marquee_active {
                    self.marquee_start = None;
                    self.marquee_button = None;
                    self.marquee_base_selected.clear();
                }
            },
        );

        let cur_dir = self.tab().current_path.clone();
        let details_full_rect = egui::Rect::from_min_max(
            egui::pos2(details_out.response.rect.left(), details_avail_rect.top()),
            egui::pos2(details_out.response.rect.right(), details_avail_rect.bottom()),
        );
        if self.drag_payload.is_some()
            && !details_subfolder_hit
            && ui.rect_contains_pointer(details_full_rect)
            && (ui.input(|i| i.modifiers.alt)
                || !self
                    .drag_payload
                    .as_ref()
                    .is_some_and(|srcs| srcs.iter().any(|s| s.parent() == Some(cur_dir.as_path()))))
        {
            ui.painter().rect_stroke(
                details_full_rect,
                4.0,
                egui::Stroke::new(1.5, pal.accent_blue),
                egui::StrokeKind::Inside,
            );
            *drop_target = Some(cur_dir);
        }
    }

    fn show_modals(&mut self, ctx: &egui::Context) {
        let Some(mut modal) = self.modal.take() else {
            return;
        };
        let mut keep_open = true;
        let cur_path = self.tab().current_path.clone();

        match &mut modal {
            ActiveModal::NewFile { input } => {
                egui::Window::new("New File")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.label("File name:");
                        let resp = ui.text_edit_singleline(input);
                        resp.request_focus();
                        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));

                        ui.horizontal(|ui| {
                            if ui.button("Create").clicked() || enter {
                                match fs_ops::create_file(&cur_path, input) {
                                    Ok(_) => {
                                        self.reload_active_tab();
                                        self.set_status(format!("Created file '{input}'"), false);
                                    }
                                    Err(e) => {
                            self.reload_active_tab();
                            self.set_status(e, true);
                        }
                                }
                                keep_open = false;
                            }
                            if ui.button("Cancel").clicked() || esc {
                                keep_open = false;
                            }
                        });
                    });
            }
            ActiveModal::ReplaceConfirm {
                archive,
                into_subfolder,
                conflicts,
            } => {
                let mut choice: Option<bool> = None;
                egui::Window::new("Replace Existing Items?")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.label(format!(
                            "{} item(s) already exist in the destination (extract):",
                            conflicts.len()
                        ));
                        ui.add_space(4.0);
                        for name in conflicts.iter().take(5) {
                            ui.label(format!("• {name}"));
                        }
                        if conflicts.len() > 5 {
                            ui.label(format!("...and {} more", conflicts.len() - 5));
                        }
                        ui.add_space(8.0);
                        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        ui.horizontal(|ui| {
                            if ui
                                .button(
                                    egui::RichText::new("Replace")
                                        .color(self.palette().error_text),
                                )
                                .clicked()
                            {
                                choice = Some(true);
                                keep_open = false;
                            }
                            if ui.button("Keep Both (Make a Copy)").clicked() {
                                choice = Some(false);
                                keep_open = false;
                            }
                            if ui.button("Cancel").clicked() || esc {
                                keep_open = false;
                            }
                        });
                    });
                if let Some(replace) = choice {
                    self.start_extract(
                        ctx,
                        archive.clone(),
                        *into_subfolder,
                        Some(replace),
                    );
                }
            }
            ActiveModal::ExtractPrompt { archive, pos } => {
                let mut extract_choice: Option<bool> = None;
                let stem = archive
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Extracted");
                let mut win = egui::Window::new("extract_prompt_popup")
                    .title_bar(false)
                    .collapsible(false)
                    .resizable(false)
                    .constrain(true);
                if let Some(p) = pos {
                    win = win.fixed_pos(egui::pos2(p.x + 6.0, p.y + 6.0));
                } else {
                    win = win.anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]);
                }
                let win_resp = win.show(ctx, |ui| {
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        keep_open = false;
                    }
                    ui.vertical(|ui| {
                        if ui.button("Extract Here").clicked() {
                            extract_choice = Some(false);
                            keep_open = false;
                        }
                        if ui.button(format!("Extract to {stem}\\")).clicked() {
                            extract_choice = Some(true);
                            keep_open = false;
                        }
                    });
                });
                if keep_open {
                    if let Some(inner) = win_resp {
                        let clicked_outside = ctx.input(|i| {
                            (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
                                && i.pointer
                                    .interact_pos()
                                    .is_some_and(|p| !inner.response.rect.contains(p))
                        });
                        if clicked_outside {
                            keep_open = false;
                        }
                    }
                }
                if let Some(into_subfolder) = extract_choice {
                    self.start_extract(ctx, archive.clone(), into_subfolder, None);
                }
            }
            ActiveModal::MediaInfo(state) => {
                let close_shortcut = ctx.input(|i| {
                    let ctrl = i.modifiers.ctrl || i.modifiers.command;
                    i.key_pressed(egui::Key::Escape)
                        || (!ctrl && !i.modifiers.alt && i.key_pressed(egui::Key::Q))
                        || (ctrl && i.key_pressed(egui::Key::I))
                });
                if close_shortcut {
                    keep_open = false;
                }
                let sections_opt = state.sections.lock().ok().and_then(|g| g.clone());
                let max_scroll_h = (ctx.content_rect().height() * 0.72).clamp(320.0, 560.0);
                let win_resp = egui::Window::new(format!("Media Info — {}", state.file_name))
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.set_width(540.0);
                        match &sections_opt {
                            None => {
                                ui.add_space(8.0);
                                ui.label("Loading media info...");
                                ui.add_space(8.0);
                            }
                            Some(sections) => {
                                egui::ScrollArea::vertical()
                                    .animated(false)
                                    .auto_shrink([false, true])
                                    .max_height(max_scroll_h)
                                    .show(ui, |ui| {
                                        egui::Grid::new("media_info_grid")
                                            .num_columns(2)
                                            .spacing([16.0, 4.0])
                                            .show(ui, |ui| {
                                                for (idx, (title, rows)) in
                                                    sections.iter().enumerate()
                                                {
                                                    if idx > 0 {
                                                        ui.add_space(6.0);
                                                        ui.end_row();
                                                    }
                                                    ui.label(
                                                        egui::RichText::new(title)
                                                            .size(12.5)
                                                            .strong()
                                                            .color(self.palette().accent_blue),
                                                    );
                                                    ui.end_row();
                                                    for (k, v) in rows {
                                                        ui.label(
                                                            egui::RichText::new(k)
                                                                .size(11.5)
                                                                .strong()
                                                                .color(self.palette().text_primary),
                                                        );
                                                        ui.add(
                                                            egui::Label::new(
                                                                egui::RichText::new(v)
                                                                    .size(11.5)
                                                                    .color(
                                                                        self.palette()
                                                                            .text_secondary,
                                                                    ),
                                                            )
                                                            .wrap(),
                                                        );
                                                        ui.end_row();
                                                    }
                                                }
                                            });
                                    });
                            }
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if let Some(sections) = &sections_opt
                                && ui.button("Copy All").clicked()
                            {
                                let mut out = String::new();
                                for (idx, (title, rows)) in sections.iter().enumerate() {
                                    if idx > 0 {
                                        out.push('\n');
                                    }
                                    out.push_str(&format!("[{title}]\n"));
                                    for (k, v) in rows {
                                        out.push_str(&format!("{k}: {v}\n"));
                                    }
                                }
                                ctx.copy_text(out);
                            }
                            if ui.button("Close (Esc)").clicked() {
                                keep_open = false;
                            }
                        });
                    });
                if let Some(r) = win_resp
                    && ctx.input(|i| i.pointer.any_click())
                    && !r.response.rect.contains(
                        ctx.input(|i| i.pointer.interact_pos().unwrap_or_default()),
                    )
                {
                    keep_open = false;
                }
            }
            ActiveModal::Shortcuts => {
                let esc = ctx.input(|i| {
                    i.key_pressed(egui::Key::Escape)
                        || (!i.modifiers.ctrl && !i.modifiers.alt && i.key_pressed(egui::Key::Q))
                });
                if esc {
                    keep_open = false;
                }
                let win_resp = egui::Window::new("Keyboard & Mouse Shortcuts")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.set_min_width(440.0);
                        let sections: &[(&str, &[(&str, &str)])] = &[
                            (
                                "Tabs",
                                &[
                                    ("Ctrl+T", "New tab"),
                                    ("Ctrl+W", "Close active tab (unpinned)"),
                                    ("Hold Ctrl+W (0.5s, pinned tab)", "Close all unpinned tabs"),
                                    ("Ctrl+Shift+T", "Reopen closed tab"),
                                    ("Alt+S / Ctrl+Tab", "Next tab"),
                                    ("Alt+W / Ctrl+Shift+Tab", "Previous tab"),
                                    ("Middle-click tab", "Close tab (including pinned)"),
                                    ("Middle-click folder / drive", "Open in new tab"),
                                ],
                            ),
                            (
                                "Navigation",
                                &[
                                    ("Alt+Left / Alt+Right", "Back / Forward"),
                                    ("Left / Backspace", "Go up to parent folder"),
                                    ("Right / Enter", "Open selected folder or file"),
                                    ("Up / Down", "Move selection"),
                                    ("Ctrl+L", "Edit address bar path"),
                                ],
                            ),
                            (
                                "Files & Editing",
                                &[
                                    ("Ctrl+C / Ctrl+X / Ctrl+V", "Copy / Cut / Paste"),
                                    ("Ctrl+A", "Select all"),
                                    ("F2", "Rename"),
                                    ("Ctrl+I", "Show media info"),
                                    ("Ctrl+Shift+N", "New folder"),
                                    ("Del", "Move to Recycle Bin"),
                                    ("Ctrl+Z", "Undo last trash, move, rename, or extract"),
                                ],
                            ),
                            (
                                "Search & View",
                                &[
                                    ("Type anywhere", "Filter current folder"),
                                    ("Ctrl+F", "Focus search box"),
                                    ("Esc", "Clear filter / close popup"),
                                    ("Ctrl+H", "Toggle hidden files"),
                                    ("F5", "Refresh"),
                                    ("Ctrl + / - / Scroll", "Zoom thumbnails"),
                                ],
                            ),
                            (
                                "Drag & Drop",
                                &[
                                    ("Left-drag", "Move (hold Ctrl to Copy)"),
                                    ("Alt + Left-drag", "Drop menu (Shortcut / ZIP / Copy / Move)"),
                                    ("Drag outside window", "Drop into external apps (e.g. DaVinci Resolve)"),
                                ],
                            ),
                        ];

                        egui::ScrollArea::vertical()
                            .max_height(420.0)
                            .auto_shrink([false, true])
                            .animated(false)
                            .show(ui, |ui| {
                                egui::Frame::NONE
                                    .inner_margin(egui::Margin {
                                        right: 12,
                                        ..Default::default()
                                    })
                                    .show(ui, |ui| {
                                        egui::Grid::new("shortcuts_grid")
                                            .num_columns(2)
                                            .spacing([18.0, 4.0])
                                            .show(ui, |ui| {
                                                for (idx, (title, items)) in
                                                    sections.iter().enumerate()
                                                {
                                                    if idx > 0 {
                                                        ui.add_space(6.0);
                                                        ui.end_row();
                                                    }
                                                    ui.label(
                                                        egui::RichText::new(*title)
                                                            .size(12.5)
                                                            .strong()
                                                            .color(self.palette().accent_blue),
                                                    );
                                                    ui.end_row();
                                                    for (keys, desc) in *items {
                                                        ui.label(
                                                            egui::RichText::new(*keys)
                                                                .size(11.5)
                                                                .strong()
                                                                .color(self.palette().text_primary),
                                                        );
                                                        ui.label(
                                                            egui::RichText::new(*desc)
                                                                .size(11.5)
                                                                .color(self.palette().text_secondary),
                                                        );
                                                        ui.end_row();
                                                    }
                                                }
                                            });
                                    });
                            });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("Close (Esc)").clicked() {
                                keep_open = false;
                            }
                        });
                    });
                if keep_open {
                    if let Some(inner) = win_resp {
                        let clicked_outside = ctx.input(|i| {
                            (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
                                && i.pointer
                                    .interact_pos()
                                    .is_some_and(|p| !inner.response.rect.contains(p))
                        });
                        if clicked_outside {
                            keep_open = false;
                        }
                    }
                }
            }
        }

        if keep_open {
            self.modal = Some(modal);
        }
    }
}

impl Drop for FileManagerApp {
    fn drop(&mut self) {
        self.drive_watch_stop.store(true, Ordering::Relaxed);
        self.dir_watcher.stop();
        self.dir_size_queue.close();
        self.thumb_queue.close();
    }
}

impl eframe::App for FileManagerApp {
    fn on_exit(&mut self) {
        self.drive_watch_stop.store(true, Ordering::Relaxed);
        self.dir_watcher.stop();
        self.dir_size_queue.close();
        self.thumb_queue.close();
        self.session_save_due.set(None);
        self.write_session();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.flush_session_if_due();
        while let Ok(drives) = self.drives_rx.try_recv() {
            self.drives = drives;
        }

        // Track user's window maximized / size / position preferences
        ctx.input(|i| {
            let vp = i.viewport();
            if let Some(max) = vp.maximized {
                self.window_prefs.maximized = max;
            }
            if !self.window_prefs.maximized {
                if let Some(rect) = vp.inner_rect {
                    self.window_prefs.size = [rect.width().max(820.0), rect.height().max(520.0)];
                }
                if let Some(outer) = vp.outer_rect {
                    self.window_prefs.pos = Some([outer.min.x, outer.min.y]);
                }
            }
        });

        let mut updated_active_dir_size = false;
        while let Ok((dir, sz)) = self.dir_size_rx.try_recv() {
            let tab = &self.tabs[self.active_tab];
            if dir.parent() == Some(tab.current_path.as_path()) || tab.recursive_search {
                updated_active_dir_size = true;
            }
            self.folder_sizes.insert(dir, sz);
            self.folder_sizes_gen = self.folder_sizes_gen.wrapping_add(1);
        }
        if updated_active_dir_size && self.sort_by == SortBy::Size {
            let tab = &mut self.tabs[self.active_tab];
            let entries = std::sync::Arc::make_mut(&mut tab.entries);
            fs_ops::sort_entries(
                entries,
                &tab.filter,
                self.sort_by,
                self.sort_order,
                Some(&self.folder_sizes),
                &self.favorites,
            );
        }
        if let Some(prx) = &self.task_progress_rx {
            while let Ok(prog) = prx.try_recv() {
                self.task_progress = Some(prog);
            }
        }
        if let Some(rx) = &self.archive_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.archive_rx = None;
                    self.task_progress_rx = None;
                    self.task_progress = None;
                    match res {
                        Ok(ArchiveJobResult::Compressed(msg)) => {
                            self.reload_active_tab();
                            self.set_status(msg, false);
                        }
                        Ok(ArchiveJobResult::Extracted { msg, created_paths }) => {
                            if !created_paths.is_empty() {
                                self.undo_stack.push(UndoEntry {
                                    label: msg.clone(),
                                    action: UndoAction::Extract(created_paths),
                                    created_at: std::time::Instant::now(),
                                });
                                self.show_undo_toast = true;
                            }
                            self.reload_active_tab();
                            self.set_status(msg, false);
                        }
                        Err(e) => {
                            self.reload_active_tab();
                            self.set_status(e, true);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.archive_rx = None;
                    self.task_progress_rx = None;
                    self.task_progress = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
            }
        }
        if self.archive_rx.is_none() && self.modal.is_none() {
            if let Some(next_job) = self.archive_queue.pop_front() {
                match next_job {
                    ArchiveQueueJob::Extract {
                        archive,
                        into_subfolder,
                    } => self.start_extract(&ctx, archive, into_subfolder, None),
                    ArchiveQueueJob::Compress { sources, dest_dir } => {
                        self.start_compress(&ctx, sources, dest_dir)
                    }
                }
            }
        }
        if let Some(rx) = &self.update_check_rx {
            match rx.try_recv() {
                Ok((manual, res)) => {
                    self.update_check_rx = None;
                    match res {
                        Ok(Some(info)) => {
                            let ver = info.version.clone();
                            self.update_available = Some(info);
                            self.set_status(format!("Update {ver} available"), false);
                        }
                        Ok(None) => {
                            self.update_available = None;
                            if manual {
                                self.set_status(
                                    format!("Up to date (v{})", env!("CARGO_PKG_VERSION")),
                                    false,
                                );
                            }
                        }
                        Err(e) => {
                            if manual {
                                self.set_status(e, true);
                            }
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.update_check_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
            }
        }
        if let Some(rx) = &self.update_download_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.update_download_rx = None;
                    self.task_progress_rx = None;
                    self.task_progress = None;
                    match res {
                        Ok(downloaded) => match fs_ops::launch_downloaded_update(&downloaded) {
                            Ok(()) => {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            Err(e) => {
                            self.reload_active_tab();
                            self.set_status(e, true);
                        }
                        },
                        Err(e) => {
                            self.reload_active_tab();
                            self.set_status(e, true);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.update_download_rx = None;
                    self.task_progress_rx = None;
                    self.task_progress = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
            }
        }
        if let Some(rx) = &self.transfer_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.transfer_rx = None;
                    self.task_progress_rx = None;
                    self.task_progress = None;
                    match res {
                        Ok(done) => {
                            if done.clear_clipboard {
                                self.clipboard = None;
                            }
                            if done.is_move {
                                self.tabs[self.active_tab].selected.clear();
                                let msg = format!(
                                    "Moved {} item(s) to {}",
                                    done.count,
                                    done.dest_dir.display()
                                );
                                if !done.expected_moves.is_empty() {
                                    self.undo_stack.push(UndoEntry {
                                        label: msg.clone(),
                                        action: UndoAction::Move(done.expected_moves),
                                        created_at: std::time::Instant::now(),
                                    });
                                    self.show_undo_toast = true;
                                }
                                self.reload_active_tab();
                                self.set_status(msg, false);
                            } else {
                                self.reload_active_tab();
                                self.set_status(
                                    format!(
                                        "Copied {} item(s) to {}",
                                        done.count,
                                        done.dest_dir.display()
                                    ),
                                    false,
                                );
                            }
                        }
                        Err(e) => {
                            self.reload_active_tab();
                            self.set_status(e, true);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.transfer_rx = None;
                    self.task_progress_rx = None;
                    self.task_progress = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
            }
        }
        if self.transfer_rx.is_none() {
            if let Some((is_move, clear_clip, sources, dest_dir)) = self.transfer_queue.pop_front() {
                self.execute_transfer(&ctx, is_move, clear_clip, sources, dest_dir);
            }
        }
        if let Some(rx) = &self.fs_job_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.fs_job_rx = None;
                    match res {
                        Ok(FsBgOutcome::Trashed { msg, targets }) => {
                            self.undo_stack.push(UndoEntry {
                                label: msg.clone(),
                                action: UndoAction::Trash(targets),
                                created_at: std::time::Instant::now(),
                            });
                            self.show_undo_toast = true;
                            self.reload_active_tab();
                            self.set_status(msg, false);
                        }
                        Ok(FsBgOutcome::Undid(msg)) => {
                            self.reload_active_tab();
                            self.set_status(msg, false);
                        }
                        Err(e) => {
                            self.reload_active_tab();
                            self.set_status(e, true);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.fs_job_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
            }
        }
        if self.fs_job_rx.is_none() {
            if let Some(next_job) = self.fs_job_queue.pop_front() {
                self.start_fs_job(&ctx, next_job);
            }
        }
        let mut uploaded_thumbs = 0usize;
        while uploaded_thumbs < MAX_THUMBS_PER_FRAME {
            let Ok((path, maybe_img)) = self.thumb_rx.try_recv() else {
                break;
            };
            match maybe_img {
                Some(color_img) => {
                    let tex = ctx.load_texture(
                        path.to_string_lossy().as_ref(),
                        color_img,
                        egui::TextureOptions::LINEAR,
                    );
                    self.thumb_tick = self.thumb_tick.wrapping_add(1);
                    self.thumb_cache.insert(path.clone(), tex);
                    self.thumb_cache_gen = self.thumb_cache_gen.wrapping_add(1);
                    self.thumb_last_used.insert(path.clone(), self.thumb_tick);
                    self.thumb_retry.remove(&path);
                    uploaded_thumbs += 1;
                }
                None => {
                    let entry = self.thumb_retry.entry(path).or_insert((0, None));
                    if entry.0 < 5 {
                        entry.0 += 1;
                        let delay_ms = 750u64.saturating_mul(1u64 << (entry.0 - 1).min(3));
                        entry.1 = Some(
                            std::time::Instant::now()
                                + std::time::Duration::from_millis(delay_ms),
                        );
                    }
                }
            }
        }
        if uploaded_thumbs >= MAX_THUMBS_PER_FRAME {
            ctx.request_repaint();
        }
        let thumb_len_before = self.thumb_cache.len();
        evict_oldest_thumbs(
            &mut self.thumb_cache,
            &mut self.thumb_last_used,
            &mut self.thumb_requested,
            MAX_MEM_THUMBS,
            MEM_THUMB_EVICT_TARGET,
        );
        if self.thumb_cache.len() != thumb_len_before {
            self.thumb_cache_gen = self.thumb_cache_gen.wrapping_add(1);
        }
        if !self.thumb_retry.is_empty() {
            let now = std::time::Instant::now();
            let mut retry_paths = Vec::new();
            let mut next_wait: Option<std::time::Duration> = None;
            for (path, (_, next_at)) in self.thumb_retry.iter_mut() {
                if let Some(when) = *next_at {
                    if now >= when {
                        *next_at = None;
                        retry_paths.push(path.clone());
                    } else {
                        let rem = when.duration_since(now);
                        next_wait = Some(next_wait.map_or(rem, |w| w.min(rem)));
                    }
                }
            }
            if !retry_paths.is_empty() {
                self.thumb_queue.push_batch_lifo(retry_paths);
            }
            if let Some(wait) = next_wait {
                ctx.request_repaint_after(wait.max(std::time::Duration::from_millis(100)));
            }
        }

        // Event-driven auto-refresh via ReadDirectoryChangesW; only poll at 1s when a cloud item is Syncing.
        let active_syncing = self
            .tab()
            .entries
            .iter()
            .any(|e| e.sync_status == CloudSyncStatus::Syncing);
        let ancestor_syncing = self.tab().ancestor_columns.iter().any(|(_, items)| {
            items
                .iter()
                .any(|e| e.sync_status == CloudSyncStatus::Syncing)
        });
        let dir_changed = !self.tab().recursive_search
            && self.modal.is_none()
            && self.dir_dirty.swap(false, Ordering::AcqRel);
        if dir_changed {
            self.last_auto_check = std::time::Instant::now();
            self.reload_active_tab_filter_only();
        } else if (active_syncing || ancestor_syncing)
            && !self.tab().recursive_search
            && self.modal.is_none()
        {
            if self.last_auto_check.elapsed() >= std::time::Duration::from_secs(1) {
                self.last_auto_check = std::time::Instant::now();
                if ancestor_syncing {
                    self.reload_active_tab();
                } else {
                    self.reload_active_tab_filter_only();
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }

        let mut completed_search = None;
        if let Some(rx) = &self.search_rx {
            while let Ok(msg) = rx.try_recv() {
                completed_search = Some(msg);
            }
        }
        if let Some((gen_id, tab_idx, mut entries)) = completed_search {
            if gen_id == self.search_gen.load(Ordering::Relaxed) && tab_idx < self.tabs.len() {
                fs_ops::sort_entries_by_favorites(&mut entries, &self.favorites);
                let count = entries.len();
                self.tabs[tab_idx].entries = std::sync::Arc::new(entries);
                self.search_rx = None;
                self.set_status(format!("{count} matches (with subfolders)"), false);
            }
        }

        let mut actions = Vec::new();
        let mut drop_target: Option<PathBuf> = None;
        self.handle_shortcuts(&ctx, &mut actions);

        let pal = self.palette();
        let tabs_panel_resp = egui::Panel::right("vertical_tabs")
            .resizable(true)
            .default_size(self.tabs_width)
            .min_size(100.0)
            .max_size(420.0)
            .frame(egui::Frame::side_top_panel(ui.style()).fill(pal.bg_tabs))
            .show(ui, |ui| {
                self.show_vertical_tabs(ui, &mut drop_target, &mut actions);
            });
        let new_tabs_w = tabs_panel_resp.response.rect.width();
        if (new_tabs_w - self.tabs_width).abs() > 1.0 {
            self.tabs_width = new_tabs_w.clamp(100.0, 420.0);
            if !ui.input(|i| i.pointer.primary_down()) {
                self.save_session();
            }
        }

        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(prog) = &self.task_progress {
                    let frac = if prog.total > 0 {
                        (prog.done as f32 / prog.total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .desired_width(110.0)
                            .desired_height(12.0),
                    );
                    let count_str = if prog.total > 0 {
                        format!("{} {}/{}", prog.label, prog.done, prog.total)
                    } else {
                        format!("{}...", prog.label)
                    };
                    let detail = if prog.current_item.is_empty() {
                        count_str
                    } else {
                        format!("{count_str} — {}", prog.current_item)
                    };
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(detail)
                                .size(11.5)
                                .color(pal.accent_blue),
                        )
                        .truncate(),
                    );
                } else {
                    let status_color = if self.status_is_error {
                        pal.error_text
                    } else {
                        ui.visuals().text_color()
                    };
                    ui.label(
                        egui::RichText::new(&self.status_message)
                            .size(11.5)
                            .color(status_color),
                    );
                }

                let tab = self.tab();
                if !tab.selected.is_empty() {
                    ui.separator();
                    let entries_ptr = std::sync::Arc::as_ptr(&tab.entries) as usize;
                    let sel_len = tab.selected.len();
                    let sel_size: u64 = match self.selection_summary_cache {
                        Some((cid, cptr, cfgen, clen, cbytes))
                            if cid == tab.id
                                && cptr == entries_ptr
                                && cfgen == self.folder_sizes_gen
                                && clen == sel_len =>
                        {
                            cbytes
                        }
                        _ => {
                            let total: u64 = tab
                                .entries
                                .iter()
                                .filter(|e| tab.selected.contains(&e.path))
                                .map(|e| {
                                    if e.is_dir {
                                        self.folder_sizes.get(&e.path).copied().unwrap_or(0)
                                    } else {
                                        e.size
                                    }
                                })
                                .sum();
                            self.selection_summary_cache =
                                Some((tab.id, entries_ptr, self.folder_sizes_gen, sel_len, total));
                            total
                        }
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "{sel_len} selected ({})",
                            format_size(sel_size)
                        ))
                        .size(11.5),
                    );
                }

                if let Some(clip) = &self.clipboard {
                    ui.separator();
                    let mode = match clip.op {
                        ClipboardOp::Copy => "Copied",
                        ClipboardOp::Cut => "Cut",
                    };
                    ui.label(
                        egui::RichText::new(format!("{mode}: {} item(s)", clip.paths.len()))
                            .size(11.5)
                            .weak(),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button(
                            egui::RichText::new("🗑 Recycle Bin")
                                .size(11.0)
                                .color(pal.text_secondary),
                        )
                        .on_hover_text("Open Windows Recycle Bin")
                        .clicked()
                    {
                        actions.push(PendingAction::OpenRecycleBin);
                    }
                    ui.separator();
                    if self.update_download_rx.is_some() {
                        ui.label(
                            egui::RichText::new("Downloading...")
                                .size(11.5)
                                .color(pal.accent_blue),
                        );
                    } else if let Some(info) = &self.update_available {
                        if ui
                            .button(
                                egui::RichText::new(format!("Update {}", info.version))
                                    .size(11.5)
                                    .color(pal.accent_blue),
                            )
                            .on_hover_text(format!("Download and install {}", info.asset_name))
                            .clicked()
                        {
                            actions.push(PendingAction::DownloadUpdate(info.clone()));
                        }
                    } else if self.update_check_rx.is_some() {
                        ui.label(
                            egui::RichText::new("Checking...")
                                .size(11.5)
                                .color(pal.text_secondary),
                        );
                    } else if ui
                        .small_button(
                            egui::RichText::new(format!(
                                "Check Update (v{})",
                                env!("CARGO_PKG_VERSION")
                            ))
                            .size(11.0)
                            .color(pal.text_secondary),
                        )
                        .on_hover_text(format!(
                            "Current version v{} — check GitHub Releases",
                            env!("CARGO_PKG_VERSION")
                        ))
                        .clicked()
                    {
                        actions.push(PendingAction::CheckForUpdates);
                    }
                    ui.separator();
                    let (theme_label, theme_tip) = match self.theme {
                        ThemeMode::Dark => ("☀ Light", "Switch to Light theme"),
                        ThemeMode::Light => ("🌙 Dark", "Switch to Dark theme"),
                    };
                    if ui
                        .small_button(
                            egui::RichText::new(theme_label)
                                .size(11.0)
                                .color(self.palette().text_secondary),
                        )
                        .on_hover_text(theme_tip)
                        .clicked()
                    {
                        self.theme = self.theme.toggled();
                        apply_theme(&ctx, self.theme);
                        self.save_session();
                    }
                    ui.separator();
                    if ui
                        .small_button(
                            egui::RichText::new("Shortcuts")
                                .size(11.0)
                                .color(self.palette().text_secondary),
                        )
                        .on_hover_text("Show keyboard & mouse shortcuts")
                        .clicked()
                    {
                        self.modal = Some(ActiveModal::Shortcuts);
                    }

                    if self.show_undo_toast {
                        if let Some(last_undo) = self.undo_stack.last() {
                            if last_undo.created_at.elapsed() < std::time::Duration::from_secs(12) {
                                ui.separator();
                                if ui.small_button("×").clicked() {
                                    self.show_undo_toast = false;
                                }
                                if ui
                                    .button(
                                        egui::RichText::new("Undo (Ctrl+Z)")
                                            .size(11.5)
                                            .color(pal.accent_blue),
                                    )
                                    .clicked()
                                {
                                    actions.push(PendingAction::Undo);
                                }
                                ui.label(
                                    egui::RichText::new(&last_undo.label)
                                        .size(11.5)
                                        .color(pal.text_secondary),
                                );
                            } else {
                                self.show_undo_toast = false;
                            }
                        }
                    }
                });
            });
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(ui.style()).fill(pal.bg_main))
            .show(ui, |ui| {
                // Register background context menu BEFORE child widgets so children receive clicks first.
                let bg_resp = ui.interact(
                    ui.max_rect(),
                    ui.scope_id().with("empty_bg_menu"),
                    egui::Sense::click(),
                );
                let cur_path = self.tab().current_path.clone();
                bg_resp.context_menu(|ui| {
                    if self.clipboard.is_some() && ui.button("Paste here (Ctrl+V)").clicked() {
                        actions.push(PendingAction::Paste(cur_path.clone()));
                        ui.close();
                    }
                    if ui.button("New Folder").clicked() {
                        actions.push(PendingAction::StartNewFolder);
                        ui.close();
                    }
                    if ui.button("New File").clicked() {
                        actions.push(PendingAction::StartNewFile);
                        ui.close();
                    }
                    if ui.button("Refresh (F5)").clicked() {
                        actions.push(PendingAction::Refresh);
                        ui.close();
                    }
                });

                let panel_w = ui.available_width();
                let sp = ui.spacing().item_spacing.x;
                let n = self.tab().ancestor_columns.len();

                // Reserve generous space for the active folder panel; collapse oldest left columns to 24px strips.
                let min_details_w = (panel_w * 0.44).max(520.0).min((panel_w - 80.0).max(260.0));
                let left_budget = (panel_w - min_details_w - 1.0 - 2.0 * sp).max(40.0);

                let base_w = 158.0f32;
                let strip_w = 24.0f32;
                let divider_cost = |count: usize| -> f32 {
                    if count == 0 {
                        0.0
                    } else {
                        (count as f32) * (1.0 + 2.0 * sp)
                    }
                };

                let mut this_pc_collapsed = false;
                let mut ancestor_collapsed = vec![false; n];
                let mut expanded_count = 1 + n;

                let calc_left_w = |pc_col: bool, anc_col: &[bool], exp_w: f32| -> f32 {
                    let pc_w = if pc_col { strip_w } else { exp_w };
                    let anc_w: f32 = anc_col
                        .iter()
                        .map(|&c| if c { strip_w } else { exp_w })
                        .sum();
                    pc_w + anc_w + divider_cost(anc_col.len())
                };

                // Collapse oldest columns (This PC first, then ancestor 0, 1, ...) until it fits
                if calc_left_w(this_pc_collapsed, &ancestor_collapsed, base_w) > left_budget {
                    this_pc_collapsed = true;
                    expanded_count -= 1;
                    for i in 0..n {
                        if calc_left_w(this_pc_collapsed, &ancestor_collapsed, base_w)
                            <= left_budget
                        {
                            break;
                        }
                        if expanded_count <= 1 {
                            break;
                        }
                        ancestor_collapsed[i] = true;
                        expanded_count -= 1;
                    }
                }

                // If remaining expanded columns still exceed budget slightly, shrink them evenly (min 115px)
                let fixed_w = (if this_pc_collapsed { strip_w } else { 0.0 })
                    + ancestor_collapsed
                        .iter()
                        .filter(|&&c| c)
                        .count() as f32
                        * strip_w
                    + divider_cost(n);
                let exp_w = if expanded_count > 0 {
                    ((left_budget - fixed_w) / expanded_count as f32)
                        .clamp(115.0, base_w)
                } else {
                    base_w
                };

                let this_pc_w = if this_pc_collapsed { strip_w } else { exp_w };
                let ancestor_widths: Vec<f32> = ancestor_collapsed
                    .iter()
                    .map(|&c| if c { strip_w } else { exp_w })
                    .collect();

                let actual_left_w = calc_left_w(this_pc_collapsed, &ancestor_collapsed, exp_w);
                let details_w = (panel_w - actual_left_w - 1.0 - 2.0 * sp - 4.0).max(260.0);

                let mut gate_rects: Vec<egui::Rect> = Vec::new();
                let mut div_xs: Vec<f32> = Vec::new();
                ui.horizontal_top(|ui| {
                    self.show_this_pc_column(
                        ui,
                        this_pc_w,
                        this_pc_collapsed,
                        &mut drop_target,
                        &mut gate_rects,
                        &mut actions,
                    );
                    self.show_ancestor_columns(
                        ui,
                        &ancestor_widths,
                        &mut drop_target,
                        &mut gate_rects,
                        &mut div_xs,
                        &mut actions,
                    );
                    self.show_active_details_pane(
                        ui,
                        details_w,
                        &mut drop_target,
                        &gate_rects,
                        &mut div_xs,
                        &mut actions,
                    );
                });
                for rect in gate_rects {
                    if let Some(&div_x) = div_xs.iter().find(|&&x| x > rect.right() - 2.0) {
                        Self::draw_path_gate_bridge(ui, rect, div_x, pal);
                    }
                }
            });

        // External files dropped from Windows Explorer
        if ctx.input(|i| !i.raw.dropped_files.is_empty()) {
            let target_dir = drop_target
                .clone()
                .unwrap_or_else(|| self.tab().current_path.clone());
            let external_dropped: Vec<PathBuf> = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .filter(|p| {
                        !p.as_os_str().is_empty()
                            && p != &target_dir
                            && p.parent() != Some(target_dir.as_path())
                    })
                    .collect()
            });
            if !external_dropped.is_empty() {
                actions.push(PendingAction::CopyTo(external_dropped, target_dir));
            }
        }

        // Handoff to native Windows OLE drag-and-drop when cursor leaves window or focus switches (e.g., Alt+Tab)
        if self.drag_payload.is_some() {
            ctx.request_repaint();
            let focused = ctx.input(|i| i.focused);
            if let Some((hwnd_raw, ui_tid)) = fs_ops::external_drag_handoff_target(focused) {
                let paths = self.drag_payload.take().unwrap_or_default();
                let ctx_rep = ctx.clone();
                fs_ops::start_external_file_drag(paths, hwnd_raw, ui_tid, move || {
                    ctx_rep.request_repaint();
                });
            }
        }

        // Internal drag-and-drop badge and drop completion
        if let Some(payload) = &self.drag_payload {
            let (is_copy, is_menu) =
                ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.modifiers.alt));
            let hover_pos = ctx.input(|i| i.pointer.hover_pos());
            if let Some(pos) = hover_pos {
                let (verb, badge_bg) = if is_menu {
                    ("Drop menu", egui::Color32::from_rgb(66, 69, 76))
                } else if is_copy {
                    ("Copy", egui::Color32::from_rgb(30, 142, 62))
                } else {
                    ("Move", pal.blue_strong)
                };
                let text = format!("{verb}: {} item(s)", payload.len());
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    ui.scope_id().with("drag_badge"),
                ));
                let badge_pos = pos + egui::vec2(14.0, 14.0);
                let galley = painter.layout_no_wrap(
                    text,
                    egui::FontId::proportional(12.0),
                    egui::Color32::WHITE,
                );
                let rect = egui::Rect::from_min_size(
                    badge_pos,
                    galley.size() + egui::vec2(12.0, 6.0),
                );
                painter.rect_filled(rect, 6.0, badge_bg);
                painter.galley(badge_pos + egui::vec2(6.0, 3.0), galley, egui::Color32::WHITE);
            }

            if ctx.input(|i| i.pointer.any_released()) {
                if let Some(dest) = drop_target {
                    let paths = self.drag_payload.take().unwrap_or_default();
                    if is_menu {
                        let pos = hover_pos.unwrap_or_else(|| ctx.content_rect().center());
                        self.drop_menu = Some(DropMenuState {
                            sources: paths,
                            dest,
                            pos,
                        });
                    } else if is_copy {
                        actions.push(PendingAction::CopyTo(paths, dest));
                    } else {
                        actions.push(PendingAction::MoveTo(paths, dest));
                    }
                } else {
                    self.drag_payload = None;
                }
            }
        }

        if let Some(menu) = self.drop_menu.take() {
            let mut keep_menu = true;
            let same_dir = menu
                .sources
                .iter()
                .any(|s| s.parent() == Some(menu.dest.as_path()));
            let shortcut_label = if menu.sources.len() == 1 {
                "Create shortcut here"
            } else {
                "Create shortcuts here"
            };
            let area_resp = egui::Area::new(ui.scope_id().with("drag_drop_menu"))
                .order(egui::Order::Foreground)
                .fixed_pos(menu.pos)
                .show(&ctx, |ui| {
                    egui::Frame::menu(ui.style()).show(ui, |ui| {
                        ui.set_min_width(180.0);
                        let dest_name = menu
                            .dest
                            .file_name()
                            .and_then(|n| n.to_str())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| menu.dest.to_str().unwrap_or("folder"));
                        ui.label(
                            egui::RichText::new(format!(
                                "{} item(s) → {dest_name}",
                                menu.sources.len()
                            ))
                            .size(11.0)
                            .color(pal.text_secondary),
                        );
                        ui.separator();
                        if !same_dir {
                            if ui.button("Copy here").clicked() {
                                actions.push(PendingAction::CopyTo(
                                    menu.sources.clone(),
                                    menu.dest.clone(),
                                ));
                                keep_menu = false;
                            }
                            if ui.button("Move here").clicked() {
                                actions.push(PendingAction::MoveTo(
                                    menu.sources.clone(),
                                    menu.dest.clone(),
                                ));
                                keep_menu = false;
                            }
                            ui.separator();
                        }
                        if ui.button(shortcut_label).clicked() {
                            actions.push(PendingAction::CreateShortcuts(
                                menu.sources.clone(),
                                menu.dest.clone(),
                            ));
                            keep_menu = false;
                        }
                        if ui.button("Compress to ZIP here").clicked() {
                            actions.push(PendingAction::CompressToZip(
                                menu.sources.clone(),
                                Some(menu.dest.clone()),
                            ));
                            keep_menu = false;
                        }
                        ui.separator();
                        if ui.button("Cancel").clicked() {
                            keep_menu = false;
                        }
                    });
                });

            let esc_pressed = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            let clicked_outside = ctx.input(|i| i.pointer.any_pressed())
                && !area_resp.response.rect.contains(
                    ctx.input(|i| i.pointer.interact_pos()).unwrap_or(menu.pos),
                );
            if keep_menu && !esc_pressed && !clicked_outside {
                self.drop_menu = Some(menu);
            }
        }

        self.show_modals(&ctx);

        for action in actions {
            self.handle_action(&ctx, action);
        }
    }
}

fn apply_type_to_filter_events(
    filter: &mut String,
    events: &[egui::Event],
    allow_text: bool,
) -> (bool, bool, bool) {
    let has_text_event = allow_text
        && events.iter().any(|ev| match ev {
            egui::Event::Text(t) | egui::Event::Ime(egui::ImeEvent::Commit(t)) => {
                t.chars().any(|ch| !ch.is_control())
            }
            _ => false,
        });

    let mut modified = false;
    let mut text_inserted = false;
    let mut go_up = false;

    for ev in events {
        match ev {
            egui::Event::Key {
                key: egui::Key::Backspace,
                pressed: true,
                modifiers,
                ..
            } => {
                if !filter.is_empty() {
                    filter.pop();
                    modified = true;
                } else if !has_text_event && !modifiers.ctrl && !modifiers.command && !modifiers.alt
                {
                    go_up = true;
                }
            }
            egui::Event::Text(t) if allow_text => {
                for ch in t.chars() {
                    if !ch.is_control() && !(filter.is_empty() && ch == ' ') {
                        filter.push(ch);
                        modified = true;
                        text_inserted = true;
                    }
                }
            }
            egui::Event::Ime(egui::ImeEvent::Commit(t)) if allow_text => {
                for ch in t.chars() {
                    if !ch.is_control() && !(filter.is_empty() && ch == ' ') {
                        filter.push(ch);
                        modified = true;
                        text_inserted = true;
                    }
                }
            }
            _ => {}
        }
    }

    (modified, text_inserted, go_up)
}

fn reorder_tabs_to_slot(
    tabs: &mut Vec<TabState>,
    active_tab: &mut usize,
    from_idx: usize,
    insert_before_idx: usize,
) -> bool {
    if from_idx >= tabs.len()
        || insert_before_idx > tabs.len()
        || insert_before_idx == from_idx
        || insert_before_idx == from_idx + 1
    {
        return false;
    }
    let active_id = tabs.get(*active_tab).map(|t| t.id);
    let tab = tabs.remove(from_idx);
    let target_idx = if insert_before_idx > from_idx {
        insert_before_idx - 1
    } else {
        insert_before_idx
    }
    .min(tabs.len());
    tabs.insert(target_idx, tab);
    if let Some(id) = active_id {
        if let Some(new_active) = tabs.iter().position(|t| t.id == id) {
            *active_tab = new_active;
        }
    }
    true
}

fn move_tab_in_section(
    tabs: &mut [TabState],
    active_tab: &mut usize,
    idx: usize,
    delta: isize,
) -> bool {
    if idx >= tabs.len() || delta == 0 {
        return false;
    }
    let is_pinned = tabs[idx].pinned;
    let group: Vec<usize> = tabs
        .iter()
        .enumerate()
        .filter(|(_, t)| t.pinned == is_pinned)
        .map(|(i, _)| i)
        .collect();
    let Some(pos) = group.iter().position(|&i| i == idx) else {
        return false;
    };
    let target_pos = if delta < 0 {
        if pos == 0 {
            return false;
        }
        pos - 1
    } else {
        if pos + 1 >= group.len() {
            return false;
        }
        pos + 1
    };
    let active_id = tabs.get(*active_tab).map(|t| t.id);
    tabs.swap(group[pos], group[target_pos]);
    if let Some(id) = active_id {
        if let Some(new_active) = tabs.iter().position(|t| t.id == id) {
            *active_tab = new_active;
        }
    }
    true
}

fn compute_tab_drop_slot(rects: &[(usize, egui::Rect)], pointer_y: f32) -> (usize, f32) {
    for (slot, (_, rect)) in rects.iter().enumerate() {
        if pointer_y < rect.center().y {
            return (slot, rect.top() - 1.0);
        }
    }
    let bottom = rects.last().map(|(_, r)| r.bottom() + 1.0).unwrap_or(0.0);
    (rects.len(), bottom)
}

fn chrome_tab_target_index(tabs: &[TabState], num_1_to_9: usize) -> Option<usize> {
    if tabs.is_empty() || !(1..=9).contains(&num_1_to_9) {
        return None;
    }
    let visual_order: Vec<usize> = tabs
        .iter()
        .enumerate()
        .filter(|(_, t)| t.pinned)
        .map(|(i, _)| i)
        .chain(
            tabs.iter()
                .enumerate()
                .filter(|(_, t)| !t.pinned)
                .map(|(i, _)| i),
        )
        .collect();
    if num_1_to_9 == 9 {
        visual_order.last().copied()
    } else {
        visual_order.get(num_1_to_9 - 1).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_session_roundtrip() {
        let dir_a = std::env::temp_dir();
        let dir_b = std::env::current_dir().unwrap();
        let session_path = dir_a.join("rustdir_session_test.txt");

        let tabs = vec![
            TabState::new(1, dir_a.clone(), true),
            TabState::new(2, dir_b.clone(), false),
        ];
        let win = WindowPrefs {
            maximized: false,
            size: [1400.0, 900.0],
            pos: Some([100.0, 80.0]),
        };
        let mut sorts = HashMap::new();
        sorts.insert(dir_a.clone(), (SortBy::Modified, SortOrder::Desc));
        let mut views = HashMap::new();
        views.insert(dir_a.clone(), ActiveViewMode::Thumbnails);
        let mut favs = HashSet::new();
        favs.insert(dir_b.clone());
        save_session_to(
            &session_path,
            &tabs,
            1,
            210.0,
            88.0,
            360.0,
            180.0,
            ThemeMode::Light,
            &win,
            &sorts,
            &views,
            &favs,
        );

        let loaded = load_session_from(&session_path).unwrap();
        assert!(loaded.favorites.contains(&dir_b));
        assert_eq!(loaded.active_tab, 1);
        assert_eq!(loaded.tabs_width, 210.0);
        assert_eq!(loaded.pinned_height, 88.0);
        assert_eq!(loaded.name_col_width, 360.0);
        assert_eq!(loaded.thumb_size, 180.0);
        assert_eq!(loaded.theme, ThemeMode::Light);
        assert_eq!(ThemeMode::Light.toggled(), ThemeMode::Dark);
        assert_eq!(ThemeMode::Dark.toggled(), ThemeMode::Light);
        assert_eq!(
            loaded.path_views.get(&dir_a).copied(),
            Some(ActiveViewMode::Thumbnails)
        );
        assert!(!loaded.window.maximized);
        assert_eq!(loaded.window.size, [1400.0, 900.0]);
        assert_eq!(loaded.window.pos, Some([100.0, 80.0]));
        assert_eq!(
            loaded.path_sorts.get(&dir_a).copied(),
            Some((SortBy::Modified, SortOrder::Desc))
        );
        assert_eq!(loaded.tabs.len(), 2);
        assert!(loaded.tabs[0].pinned);
        assert!(!loaded.tabs[1].pinned);
        assert_eq!(loaded.tabs[0].current_path, dir_a);
        assert_eq!(loaded.tabs[1].current_path, dir_b);

        let _ = std::fs::remove_file(&session_path);
    }

    #[test]
    fn test_reorder_tabs_and_move_in_section() {
        let p = std::env::temp_dir();
        let mut tabs = vec![
            TabState::new(1, p.join("p1"), true),
            TabState::new(2, p.join("p2"), true),
            TabState::new(3, p.join("u1"), false),
            TabState::new(4, p.join("u2"), false),
            TabState::new(5, p.join("u3"), false),
        ];
        let mut active = 2; // tab id 3 (u1)

        // Move u1 (idx 2) to end (insert_before 5)
        assert!(reorder_tabs_to_slot(&mut tabs, &mut active, 2, 5));
        let ids: Vec<u64> = tabs.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![1, 2, 4, 5, 3]);
        assert_eq!(active, 4); // active follows tab id 3

        // No-op when inserting at own slot or next slot
        assert!(!reorder_tabs_to_slot(&mut tabs, &mut active, 4, 4));
        assert!(!reorder_tabs_to_slot(&mut tabs, &mut active, 4, 5));

        // Move tab id 3 (idx 4) before tab id 4 (idx 2)
        assert!(reorder_tabs_to_slot(&mut tabs, &mut active, 4, 2));
        let ids: Vec<u64> = tabs.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![1, 2, 3, 4, 5]);
        assert_eq!(active, 2);

        // Move within unpinned section only (cannot cross into pinned)
        assert!(!move_tab_in_section(&mut tabs, &mut active, 2, -1));
        assert!(move_tab_in_section(&mut tabs, &mut active, 2, 1));
        let ids: Vec<u64> = tabs.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![1, 2, 4, 3, 5]);
        assert_eq!(active, 3);

        // Move pinned tab p1 down
        assert!(move_tab_in_section(&mut tabs, &mut active, 0, 1));
        let ids: Vec<u64> = tabs.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![2, 1, 4, 3, 5]);
        assert_eq!(active, 3);
    }

    #[test]
    fn test_thumbnail_formats_and_audio_icons() {
        assert!(is_thumbnail_ext("webp"));
        assert!(is_thumbnail_ext("m4a"));
        assert!(is_thumbnail_ext("mp3"));
        assert!(is_thumbnail_ext("png"));
        assert!(is_thumbnail_ext("mp4"));
        assert!(!is_thumbnail_ext("txt"));
        assert!(!is_thumbnail_ext("wav"));
    }

    #[test]
    fn test_chrome_tab_target_index() {
        let p = std::env::temp_dir();
        let tabs = vec![
            TabState::new(1, p.join("u1"), false),
            TabState::new(2, p.join("p1"), true),
            TabState::new(3, p.join("u2"), false),
        ];
        // Visual order: p1 (idx 1), u1 (idx 0), u2 (idx 2)
        assert_eq!(chrome_tab_target_index(&tabs, 1), Some(1));
        assert_eq!(chrome_tab_target_index(&tabs, 2), Some(0));
        assert_eq!(chrome_tab_target_index(&tabs, 3), Some(2));
        assert_eq!(chrome_tab_target_index(&tabs, 4), None);
        // Ctrl+9 always jumps to the last tab
        assert_eq!(chrome_tab_target_index(&tabs, 9), Some(2));
    }

    #[test]
    fn test_load_thumbnail_image_format_fallback() {
        let dir = std::env::temp_dir().join(format!("rustdir_thumb_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let img = image::DynamicImage::new_rgb8(16, 16);

        let real_png = dir.join("real.png");
        img.save_with_format(&real_png, image::ImageFormat::Png)
            .unwrap();
        assert!(load_thumbnail_image(&real_png).is_some());

        // JPEG bytes saved with a .png extension should still decode via guessed format
        let misnamed_png = dir.join("misnamed.png");
        img.save_with_format(&misnamed_png, image::ImageFormat::Jpeg)
            .unwrap();
        assert!(load_thumbnail_image(&misnamed_png).is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_parse_ffprobe_sections() {
        let sample = "\
[FORMAT]
format_long_name=QuickTime / MOV
duration=65.500000
bit_rate=2500000
[/FORMAT]
[STREAM]
codec_type=video
codec_long_name=H.264 / AVC
width=1920
height=1080
r_frame_rate=30000/1001
pix_fmt=yuv420p
[/STREAM]
[STREAM]
codec_type=audio
codec_name=aac
sample_rate=48000
channels=2
channel_layout=stereo
bit_rate=192000
[/STREAM]
";
        let secs = parse_ffprobe_sections(sample, "mp4");
        assert_eq!(secs.len(), 3);
        assert_eq!(secs[0].0, "Format");
        assert!(secs[0].1.iter().any(|(k, v)| k == "Duration" && v == "01:05.500"));
        assert!(secs[0].1.iter().any(|(k, v)| k == "Bitrate" && v == "2.50 Mbps"));
        assert_eq!(secs[1].0, "Video");
        assert!(secs[1].1.iter().any(|(k, v)| k == "Resolution" && v == "1920 x 1080"));
        assert_eq!(secs[2].0, "Audio");
        assert!(secs[2].1.iter().any(|(k, v)| k == "Channels" && v == "2 (stereo)"));
    }

    #[test]
    fn test_load_thumbnail_image_applies_exif_orientation() {
        let dir = std::env::temp_dir().join(format!("rustdir_exif_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        // 24x12 landscape image: left half red, right half blue
        let mut raw = image::RgbImage::new(24, 12);
        for y in 0..12 {
            for x in 0..24 {
                let px = if x < 12 {
                    image::Rgb([240, 20, 20])
                } else {
                    image::Rgb([20, 40, 240])
                };
                raw.put_pixel(x, y, px);
            }
        }
        let mut encoded = Vec::new();
        image::DynamicImage::ImageRgb8(raw)
            .write_to(&mut std::io::Cursor::new(&mut encoded), image::ImageFormat::Jpeg)
            .unwrap();
        assert_eq!(&encoded[0..2], &[0xFF, 0xD8]);

        // Minimal EXIF APP1 segment with TIFF little-endian IFD0 Orientation = 8 (Rotate270)
        let mut tiff_exif: Vec<u8> = Vec::new();
        tiff_exif.extend_from_slice(b"Exif\0\0");
        tiff_exif.extend_from_slice(b"II"); // little-endian
        tiff_exif.extend_from_slice(&42u16.to_le_bytes());
        tiff_exif.extend_from_slice(&8u32.to_le_bytes()); // offset to IFD0
        tiff_exif.extend_from_slice(&1u16.to_le_bytes()); // 1 IFD entry
        tiff_exif.extend_from_slice(&0x0112u16.to_le_bytes()); // Orientation tag
        tiff_exif.extend_from_slice(&3u16.to_le_bytes()); // SHORT
        tiff_exif.extend_from_slice(&1u32.to_le_bytes()); // count = 1
        tiff_exif.extend_from_slice(&8u16.to_le_bytes()); // Rotate270 (90 deg CCW)
        tiff_exif.extend_from_slice(&0u16.to_le_bytes()); // value padding
        tiff_exif.extend_from_slice(&0u32.to_le_bytes()); // next IFD = 0

        let seg_len = (tiff_exif.len() + 2) as u16;
        let mut with_exif = Vec::with_capacity(encoded.len() + tiff_exif.len() + 4);
        with_exif.extend_from_slice(&encoded[0..2]);
        with_exif.extend_from_slice(&[0xFF, 0xE1]);
        with_exif.extend_from_slice(&seg_len.to_be_bytes());
        with_exif.extend_from_slice(&tiff_exif);
        with_exif.extend_from_slice(&encoded[2..]);

        let jpg_path = dir.join("portrait_exif.jpg");
        std::fs::write(&jpg_path, &with_exif).unwrap();

        assert_eq!(oriented_image_dimensions(&jpg_path), Some((12, 24)));

        let thumb = load_thumbnail_image(&jpg_path).unwrap();
        assert_eq!(thumb.width(), 140);
        assert_eq!(thumb.height(), 280);

        let rgb = thumb.to_rgb8();
        let top_px = rgb.get_pixel(70, 40);
        let bottom_px = rgb.get_pixel(70, 240);
        // After 270 deg CW (90 deg CCW), original right-half blue is on top, left-half red is on bottom
        assert!(top_px[2] > 180 && top_px[0] < 80, "expected blue top pixel, got {top_px:?}");
        assert!(bottom_px[0] > 180 && bottom_px[2] < 80, "expected red bottom pixel, got {bottom_px:?}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn backspace_event() -> egui::Event {
        egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn test_type_to_filter_unikey_vietnamese_order() {
        let mut filter = String::new();
        // Type "c", "h", "a"
        let (m, t, up) = apply_type_to_filter_events(
            &mut filter,
            &[
                egui::Event::Text("c".into()),
                egui::Event::Text("h".into()),
                egui::Event::Text("a".into()),
            ],
            true,
        );
        assert!(m && t && !up);
        assert_eq!(filter, "cha");

        // UniKey sends Backspace + "â" in the same frame for second 'a'
        let (m, t, up) = apply_type_to_filter_events(
            &mut filter,
            &[backspace_event(), egui::Event::Text("â".into())],
            true,
        );
        assert!(m && t && !up);
        assert_eq!(filter, "châ");

        // UniKey sends Backspace + "ấ" in the same frame for 's'
        let (m, t, up) = apply_type_to_filter_events(
            &mut filter,
            &[backspace_event(), egui::Event::Text("ấ".into())],
            true,
        );
        assert!(m && t && !up);
        assert_eq!(filter, "chấ");

        // Type "t"
        let (m, t, up) =
            apply_type_to_filter_events(&mut filter, &[egui::Event::Text("t".into())], true);
        assert!(m && t && !up);
        assert_eq!(filter, "chất");
    }

    #[test]
    fn test_type_to_filter_unikey_multi_backspace_and_go_up() {
        let mut filter = "chat".to_string();
        let (m, t, up) = apply_type_to_filter_events(
            &mut filter,
            &[
                backspace_event(),
                backspace_event(),
                egui::Event::Text("ất".into()),
            ],
            true,
        );
        assert!(m && t && !up);
        assert_eq!(filter, "chất");

        // Backspace alone on empty filter triggers go_up
        let mut empty = String::new();
        let (m, t, up) = apply_type_to_filter_events(&mut empty, &[backspace_event()], true);
        assert!(!m && !t && up);

        // Backspace + replacement char on empty filter must NOT go_up
        let (m, t, up) = apply_type_to_filter_events(
            &mut empty,
            &[backspace_event(), egui::Event::Text("â".into())],
            true,
        );
        assert!(m && t && !up);
        assert_eq!(empty, "â");
    }

    #[test]
    fn test_evict_oldest_thumbs() {
        let mut cache = HashMap::new();
        let mut last_used = HashMap::new();
        let mut requested = HashMap::new();
        for i in 1..=5u64 {
            let p = PathBuf::from(format!("img_{i}.png"));
            cache.insert(p.clone(), i);
            last_used.insert(p.clone(), i);
            requested.insert(p, (i, None));
        }
        evict_oldest_thumbs(&mut cache, &mut last_used, &mut requested, 4, 2);
        assert_eq!(cache.len(), 2);
        assert_eq!(last_used.len(), 2);
        assert_eq!(requested.len(), 2);
        assert!(cache.contains_key(&PathBuf::from("img_4.png")));
        assert!(cache.contains_key(&PathBuf::from("img_5.png")));
        assert!(!requested.contains_key(&PathBuf::from("img_1.png")));
    }

    #[test]
    fn test_prune_thumb_disk_cache() {
        let dir = std::env::temp_dir().join(format!(
            "rustdir_prune_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.rgba");
        let b = dir.join("b.rgba");
        let c = dir.join("c.rgba");
        std::fs::write(&a, vec![0u8; 100]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&b, vec![0u8; 100]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&c, vec![0u8; 100]).unwrap();

        prune_thumb_disk_cache(&dir, 250, 150);
        assert!(!a.exists(), "oldest file should be pruned");
        assert!(!b.exists(), "second oldest file should be pruned to reach target 150");
        assert!(c.exists(), "newest file should remain");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
