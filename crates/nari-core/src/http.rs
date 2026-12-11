// SPDX-License-Identifier: GPL-3.0-or-later

use std::time::Duration;

use reqwest::blocking::Client;

use crate::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxySettings {
    pub address: String,
    pub bypass: Vec<String>,
}

#[cfg(windows)]
fn registry_proxy() -> Option<ProxySettings> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings")
        .ok()?;

    let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
    if enabled == 0 {
        return None;
    }

    let raw: String = key.get_value("ProxyServer").unwrap_or_default();
    let address = if let Some((_, value)) = raw.split_once('=') {
        value.split(';').next().unwrap_or("").to_string()
    } else {
        raw.split(';').next().unwrap_or("").to_string()
    };
    if address.is_empty() {
        return None;
    }

    let bypass: String = key.get_value("ProxyOverride").unwrap_or_default();
    let bypass = bypass
        .split(';')
        .map(|entry| entry.trim().replace('*', ""))
        .filter(|entry| !entry.is_empty())
        .collect();

    Some(ProxySettings { address, bypass })
}

#[cfg(not(windows))]
fn registry_proxy() -> Option<ProxySettings> {
    None
}

pub fn resolve_proxy() -> Option<ProxySettings> {
    registry_proxy().or_else(|| {
        let address = std::env::var("HTTPS_PROXY")
            .or_else(|_| std::env::var("https_proxy"))
            .or_else(|_| std::env::var("ALL_PROXY"))
            .or_else(|_| std::env::var("HTTP_PROXY"))
            .ok()?;
        let bypass = std::env::var("NO_PROXY")
            .or_else(|_| std::env::var("no_proxy"))
            .unwrap_or_default()
            .split(',')
            .map(|entry| entry.trim().to_string())
            .filter(|entry| !entry.is_empty())
            .collect();
        Some(ProxySettings { address, bypass })
    })
}

pub fn client() -> Result<Client> {
    let mut builder = Client::builder().timeout(Duration::from_secs(20));

    if let Some(settings) = resolve_proxy() {
        let mut proxy = reqwest::Proxy::all(&settings.address)?;
        if !settings.bypass.is_empty() {
            let list = settings.bypass.join(",");
            if let Some(no_proxy) = reqwest::NoProxy::from_string(&list) {
                proxy = proxy.no_proxy(Some(no_proxy));
            }
        }
        builder = builder.proxy(proxy);
    }

    Ok(builder.build()?)
}
