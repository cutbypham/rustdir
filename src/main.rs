#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod fs_ops;

use app::{FileManagerApp, load_window_prefs};
use eframe::egui;

fn main() -> eframe::Result {
    let win_prefs = load_window_prefs();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("RustDir — Windows File Manager")
        .with_min_inner_size([820.0, 520.0])
        .with_inner_size(win_prefs.size)
        .with_maximized(win_prefs.maximized);
    if let Some(pos) = win_prefs.pos {
        viewport = viewport.with_position(pos);
    }
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "RustDir",
        options,
        Box::new(|cc| Ok(Box::new(FileManagerApp::new(cc)))),
    )
}
