# RustDir

Windows file manager in Rust. Miller columns + Chrome-style vertical tabs.

It opens folders faster than you can regret opening `node_modules`.

![RustDir demo](assets/demo.png)

## TL;DR

- **Click once** to open files/folders (`Ctrl`/`Shift` click or **middle-drag** to select).
- **Middle-click** a folder to open in a new tab; **middle-click** a tab to close it.
- **Arrow keys**: `Left` = parent, `Right` = enter subfolder, `Up`/`Down` = move, `Enter` = open.
- **Search**: Just type to filter current folder; `Ctrl+F` to fuzzy-search subfolders.
- **Drives & Tabs**: Single-line drive usage, locked pinned tabs, tab fuzzy search, remembered layout & per-folder sort.
- **Dark & Light themes**: Toggle between Dark and Light mode from the bottom bar (saved across sessions).
- **Safe delete**: `Del` sends to Windows Recycle Bin.

## Install

Download `rustdir-*-windows-x86_64.zip` from [Releases](https://github.com/cutbypham/rustdir/releases), extract, and run `rustdir.exe` (or run `.\install.ps1` for a Start Menu shortcut).

Or build from source:

```powershell
cargo run --release
```

## Shortcuts

| Key | Action |
|---|---|
| `Ctrl+T` / `Ctrl+W` | New tab (home) / Close tab |
| `Ctrl+F` | Fuzzy search subfolders |
| `Type anywhere` | Filter current folder |
| `Ctrl+C` / `X` / `V` | Copy / Cut / Paste |
| `F2` / `Del` / `F5` | Rename / Recycle Bin / Refresh |
| `Ctrl+L` / `Ctrl+H` | Edit path / Toggle hidden |
