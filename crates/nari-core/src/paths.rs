// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("AppData\\Roaming"))
        })
        .unwrap_or_else(|| PathBuf::from("."));

    #[cfg(target_os = "linux")]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));

    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"))
        .unwrap_or_else(|| PathBuf::from("."));

    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    let base = PathBuf::from(".");

    base.join("Nari")
}

/// Hand a folder to the platform's own file browser. Each system names its
/// opener differently; `cfg!` keeps this to one call because all three names
/// compile everywhere and only the one that exists is ever spawned.
pub fn open_folder(path: &std::path::Path) -> std::io::Result<()> {
    let opener = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(path)
        .spawn()
        .map(|_| ())
}

/// The same, but with one file selected. Windows and macOS can select the file
/// itself; the Linux openers cannot, so there the folder is opened instead.
pub fn reveal_file(path: &std::path::Path) -> std::io::Result<()> {
    use std::process::Command;
    if cfg!(target_os = "windows") {
        return Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .map(|_| ());
    }
    if cfg!(target_os = "macos") {
        return Command::new("open").arg("-R").arg(path).spawn().map(|_| ());
    }
    open_folder(path.parent().unwrap_or(std::path::Path::new(".")))
}

pub fn database_path() -> PathBuf {
    data_dir().join("nari.db")
}

pub fn cover_cache_dir() -> PathBuf {
    data_dir().join("covers")
}

pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

pub fn ensure_dirs() -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir())?;
    std::fs::create_dir_all(cover_cache_dir())?;
    Ok(())
}
