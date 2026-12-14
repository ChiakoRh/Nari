// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings and keyboard shortcuts as the interface sees them.

use super::*;

impl State {
    /// A settings write the interface has already drawn must not fail in
    /// silence: the next launch would come back with the old values.
    pub fn save_settings(&mut self) {
        let Some(db) = &self.db else {
            return;
        };
        let result = self.settings.save(db);
        if let Err(error) = result {
            self.toast(format!("Could not save the settings: {error}"));
        }
    }

    /// For a control that reports a change on every frame of a drag: the first
    /// step is written at once, the rest land in one write after the control
    /// goes quiet.
    pub fn save_settings_soon(&mut self) {
        self.settings_dirty_at = std::time::Instant::now();
        if !self.settings_dirty {
            self.settings_dirty = true;
            self.save_settings();
        }
    }

    /// Called once per frame; writes the deferred settings change when the
    /// control that made it has been quiet for 600 ms.
    pub fn flush_settings(&mut self) {
        if self.settings_dirty
            && self.settings_dirty_at.elapsed() >= std::time::Duration::from_millis(600)
        {
            self.settings_dirty = false;
            self.save_settings();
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
