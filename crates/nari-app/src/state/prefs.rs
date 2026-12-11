// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings and keyboard shortcuts as the interface sees them.

use super::*;

impl State {
    pub fn save_settings(&self) {
        if let Some(db) = &self.db {
            let _ = self.settings.save(db);
        }
    }

    /// The combination bound to a shortcut action. A stored string that cannot
    /// be read falls back to the shipped default rather than disabling the key.
    pub fn key_combo(&self, action: &str, default: &str) -> ryuko::KeyCombo {
        let stored = self
            .settings
            .keyboard_shortcuts
            .get(action)
            .map(String::as_str)
            .unwrap_or(default);
        crate::shortcuts::combo(stored)
            .or_else(|| crate::shortcuts::combo(default))
            .unwrap_or_default()
    }
}
