// SPDX-License-Identifier: GPL-3.0-or-later

//! Nora's `userData` is one flat JSON object the renderer reads fields from and
//! patches a few keys at a time. `nari-core` has its own narrower `Settings`,
//! so the extra keys the ported components need live in `ui.json` next to the
//! database and the two views are merged on read.

use std::io::Error;

use nari_core::{paths, settings::Settings};
use serde_json::{Map, Value};

fn state_file() -> std::path::PathBuf {
    paths::data_dir().join("ui.json")
}

fn load() -> Value {
    std::fs::read_to_string(state_file())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| Value::Object(Map::new()))
}

fn merge(base: &mut Value, overlay: &Value) {
    if let (Some(base), Some(overlay)) = (base.as_object_mut(), overlay.as_object()) {
        for (key, value) in overlay {
            match base.get_mut(key) {
                Some(slot) if slot.is_object() && value.is_object() => merge(slot, value),
                _ => {
                    base.insert(key.clone(), value.clone());
                }
            }
        }
    }
}

pub fn merged(settings: &Settings) -> Value {
    let mut base = crate::api::settings_json(settings);
    merge(&mut base, &load());
    base
}

pub fn save_patch(patch: &Value) -> std::io::Result<()> {
    if !patch.is_object() {
        return Ok(());
    }
    let mut stored = load();
    merge(&mut stored, patch);
    std::fs::create_dir_all(paths::data_dir())?;
    let text = serde_json::to_string_pretty(&stored).map_err(Error::other)?;
    std::fs::write(state_file(), text)
}
