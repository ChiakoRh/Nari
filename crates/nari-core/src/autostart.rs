// SPDX-License-Identifier: GPL-3.0-or-later

//! Autostart at login through the per-user Run key. HKCU needs no elevation,
//! and the value is the quoted exe path so a release build and a `cargo run`
//! build each register themselves.

use crate::{NariError, Result};

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE: &str = "Nari";

#[cfg(windows)]
pub fn set(enabled: bool) -> Result<()> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(RUN_KEY)
        .map_err(|error| NariError::Other(format!("open Run key: {error}")))?;
    if enabled {
        let exe = std::env::current_exe()?;
        key.set_value(VALUE, &format!("\"{}\"", exe.display()))
            .map_err(|error| NariError::Other(format!("write Run value: {error}")))?;
    } else if key.get_value::<String, _>(VALUE).is_ok() {
        key.delete_value(VALUE)
            .map_err(|error| NariError::Other(format!("delete Run value: {error}")))?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set(_enabled: bool) -> Result<()> {
    Ok(())
}
