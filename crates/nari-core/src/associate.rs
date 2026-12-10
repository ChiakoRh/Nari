// SPDX-License-Identifier: GPL-3.0-or-later

//! Makes Nari a handler for music files and for `nari://` links.
//!
//! Everything lives under `HKCU\Software\Classes`, so it needs no elevation and
//! a portable copy of Nari leaves no trace. Only the "Open with" list is filled
//! in; the default handler for an extension stays whatever the user chose.

use crate::{NariError, Result};
use std::path::PathBuf;

pub const SCHEME: &str = "nari";

/// The request file a second launch writes for the running instance.
fn request_path() -> PathBuf {
    crate::paths::data_dir().join("open.request")
}

/// The file or link an argument names. Explorer hands a plain path; a link is
/// `nari://<path>` with the separators left as they are.
pub fn open_target(argument: &str) -> Option<String> {
    let argument = argument.trim();
    if argument.is_empty() || argument.starts_with("--") {
        return None;
    }
    let lower = argument.to_ascii_lowercase();
    let rest = match lower.strip_prefix("nari://") {
        Some(rest) => &argument[argument.len() - rest.len()..],
        None => argument,
    };
    let rest = rest.strip_prefix("open/").unwrap_or(rest);
    let decoded = percent_decode(rest);
    Some(decoded)
}

/// Only the escapes a path needs; `%20` for a space and `%25` for a percent.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok();
            if let Some(value) = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                out.push(value as char);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index] as char);
        index += 1;
    }
    out
}

/// Writes the target for the instance that already owns the session. It reads
/// it on its next frame and deletes the file.
pub fn forward(argument: &str) -> std::io::Result<()> {
    let Some(target) = open_target(argument) else {
        return Ok(());
    };
    let path = request_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, target)
}

/// Takes a forwarded target, if there is one.
pub fn take_request() -> Option<String> {
    let path = request_path();
    let target = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let target = target.trim().to_string();
    if target.is_empty() {
        None
    } else {
        Some(target)
    }
}

#[cfg(windows)]
pub fn register() -> Result<()> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    fn other(what: &'static str) -> impl Fn(std::io::Error) -> NariError {
        move |error| NariError::Other(format!("register {what}: {error}"))
    }
    let exe = std::env::current_exe()?;
    let exe = exe.display().to_string();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (classes, _) = hkcu
        .create_subkey("Software\\Classes")
        .map_err(other("Software\\Classes"))?;

    // "Open with" entry. SupportedTypes is what puts Nari in that list for
    // these extensions without touching the extension's own handler.
    let (app, _) = classes
        .create_subkey("Applications\\nari.exe")
        .map_err(other("Applications\\nari.exe"))?;
    app.set_value("FriendlyAppName", &"Nari")
        .map_err(other("FriendlyAppName"))?;
    let (icon, _) = classes
        .create_subkey("Applications\\nari.exe\\DefaultIcon")
        .map_err(other("DefaultIcon"))?;
    icon.set_value("", &format!("\"{exe}\",0"))
        .map_err(other("icons"))?;
    let (command, _) = classes
        .create_subkey("Applications\\nari.exe\\shell\\open\\command")
        .map_err(other("command"))?;
    command
        .set_value("", &format!("\"{exe}\" \"%1\""))
        .map_err(other("command value"))?;
    let (types, _) = classes
        .create_subkey("Applications\\nari.exe\\SupportedTypes")
        .map_err(other("SupportedTypes"))?;
    for extension in crate::DEFAULT_MUSIC_EXTENSIONS {
        types
            .set_value(format!(".{extension}"), &"")
            .map_err(other("supported type"))?;
    }

    // The scheme itself.
    let (scheme, _) = classes.create_subkey(SCHEME).map_err(other("nari"))?;
    scheme.set_value("", &"URL:Nari").map_err(other("scheme"))?;
    scheme
        .set_value("URL Protocol", &"")
        .map_err(other("URL Protocol"))?;
    let (icon, _) = classes
        .create_subkey(format!("{SCHEME}\\DefaultIcon"))
        .map_err(other("scheme icon"))?;
    icon.set_value("", &format!("\"{exe}\",0"))
        .map_err(other("scheme icon value"))?;
    let (command, _) = classes
        .create_subkey(format!("{SCHEME}\\shell\\open\\command"))
        .map_err(other("scheme command"))?;
    command
        .set_value("", &format!("\"{exe}\" \"%1\""))
        .map_err(other("scheme command value"))?;
    Ok(())
}

/// Whether this exe is the one registered. A moved install reads as not
/// registered, which is the truth: the old path no longer starts Nari.
#[cfg(windows)]
pub fn is_registered() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let expected = format!("\"{}\" \"%1\"", exe.display());
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let command = hkcu
        .open_subkey("Software\\Classes\\Applications\\nari.exe\\shell\\open\\command")
        .and_then(|key| key.get_value::<String, _>(""))
        .unwrap_or_default();
    command.eq_ignore_ascii_case(&expected)
}

#[cfg(not(windows))]
pub fn register() -> Result<()> {
    Ok(())
}

#[cfg(not(windows))]
pub fn is_registered() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_paths_resolve_the_same_way() {
        assert_eq!(
            open_target("nari://C:/Music/a%20b.flac").as_deref(),
            Some("C:/Music/a b.flac")
        );
        assert_eq!(
            open_target("C:\\Music\\a.flac").as_deref(),
            Some("C:\\Music\\a.flac")
        );
        assert_eq!(open_target("--scan"), None);
        assert_eq!(open_target(""), None);
    }

    #[test]
    fn a_forwarded_target_survives_the_round_trip() {
        let _ = take_request();
        forward("nari://C:/Music/a%20b.flac").unwrap();
        assert_eq!(take_request().as_deref(), Some("C:/Music/a b.flac"));
        // Taking it again reads nothing, which is what one frame expects.
        assert_eq!(take_request(), None);
    }
}
