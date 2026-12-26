# AGENTS.md

Guidance for coding agents working in `rustdir`.

## Project Overview

`rustdir` is a Windows file manager written in Rust (Edition 2024) using `eframe` / `egui` `0.38.0`.
It combines Miller columns (This PC, ancestor columns, active folder) with Chrome-style vertical tabs, a details/thumbnail view, background directory size & recursive fuzzy search, Recycle Bin deletion/undo, and Google Drive sync status & context-menu integration.

## Repository Layout

- `Cargo.toml` — Crate manifest (`eframe`, `trash`, `opener`, `chrono`, `dirs`, `image`, `windows-sys`).
- `src/main.rs` — App entry point, viewport setup, and persisted window preferences (`load_window_prefs`).
- `src/app.rs` — `FileManagerApp`, UI layout, Miller columns, vertical tabs, details/thumbnail views, keyboard shortcuts, drag-and-drop, context menus, background workers, and session persistence.
- `src/fs_ops.rs` — Filesystem operations, drive listing, sorting, fuzzy matching, breadcrumbs, recursive search, directory size computation, Google Drive path/sync detection, and Trash/restore helpers.
- `install.ps1` — Windows install script for Start Menu shortcut.
- `.github/` — GitHub Actions workflow(s) for release packaging.

## Build, Check, and Test

Run from the repository root (`c:\Users\master\repos\rustdir`):

```powershell
cargo check --offline
cargo test --offline
cargo run
cargo run --release
```

Notes:
- Keep `cargo check --offline` warning-free (`0 warnings`).
- All unit tests in `src/app.rs` and `src/fs_ops.rs` should pass before finishing.
- On this Windows PowerShell environment, `rg` may not be installed; use `Select-String` for fast code search.

## Architecture & UI Conventions

- **Deferred state mutations**: Collect UI actions into `Vec<PendingAction>` during rendering and apply them afterward to avoid borrow conflicts and mid-frame layout glitches.
- **No animations**: Keep `ScrollArea::animated(false)` and avoid bouncy/animated transitions.
- **Persistent state**: Remember tab state, pinned tabs, sidebar width, per-path sort order, per-path view mode (details vs. thumbnails), and window geometry/maximized state.
- **Miller column gate & dividers**: Active ancestor/drive items render a blue gate (`draw_path_gate_bridge`) that connects seamlessly into the `1.0` px vertical divider (`draw_blue_divider`) with no line cutting across the gate opening.
- **Sidebar width stability**: `egui::Panel::left("vertical_tabs")` has `.max_size(420.0)` and must not let child widgets expand the panel width unexpectedly.
- **Cloud sync**: Support Google Drive sync status and context menu actions (including empty-area right-clicks via `is_google_drive_path`); do not add OneDrive sync status handling.
- **Safe deletion**: `Del` moves items to the Windows Recycle Bin without a confirmation modal and supports undo (`Ctrl+Z`).

## Release / Ship

When the user says **ship** (always do all three: bump version, push to GitHub, and update the local app):
1. Bump the patch version in `Cargo.toml` and run `cargo check --offline` and `cargo test --offline` (also updates `Cargo.lock`).
2. Commit the release (`Release vX.Y.Z: ...`), create tag `vX.Y.Z`, and push both `HEAD` and the tag to `origin`.
3. Build `cargo build --release --offline`, update the local executable at `$env:LOCALAPPDATA\Programs\RustDir\rustdir.exe` (stopping any running `rustdir` process first or renaming `rustdir.exe` to `rustdir.exe.old`), and relaunch `rustdir.exe`.
