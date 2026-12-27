#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod fs_ops;

use app::{FileManagerApp, load_window_prefs};
use eframe::egui;

fn install_panic_logger() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(dir) = dirs::config_dir().map(|d| d.join("rustdir")) {
            let _ = std::fs::create_dir_all(&dir);
            let log_path = dir.join("crash.log");
            let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
            let backtrace = std::backtrace::Backtrace::force_capture();
            let msg = format!("[{ts}] PANIC: {info}\n{backtrace}\n---\n");
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(log_path)
            {
                use std::io::Write;
                let _ = f.write_all(msg.as_bytes());
            }
        }
        default_hook(info);
    }));
}

fn main() -> eframe::Result {
    install_panic_logger();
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
