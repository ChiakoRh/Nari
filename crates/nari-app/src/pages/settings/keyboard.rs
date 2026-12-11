// SPDX-License-Identifier: GPL-3.0-or-later

//! The shortcut editor.

use super::*;

/// One row per action, with a recorder in the right column. A combination the
/// setting file no longer parses still shows its text, so nothing is silently
/// forgotten.
pub fn page(ui: &mut Ui, state: &mut State) {
    section(ui, "Keyboard", icons::KEYBOARD, |ui| {
        ui.row(
            BoxOpts::new().width(Size::Fill).gap(24.0).pad_xy(0.0, 8.0),
            |ui| {
                ui.column(BoxOpts::new().gap(2.0), |ui| {
                    ui.text("Shortcuts");
                    ui.secondary(
                        "Click a combination, then press the keys. Backspace clears it, Escape cancels.",
                    );
                });
                ui.spacer();
                if ui.button("Reset all", ButtonOpts::new().icon(icons::ROTATE_CCW)) {
                    state.settings.keyboard_shortcuts =
                        nari_core::settings::Settings::default().keyboard_shortcuts;
                    state.save_settings();
                    state.toast("Shortcuts restored");
                }
            },
        );
        divider(ui);

        // A chord used twice fires both actions, so the page says so instead of
        // leaving the user to discover it.
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for (action, _, default) in nari_core::settings::SHORTCUT_ACTIONS {
            let stored = state
                .settings
                .keyboard_shortcuts
                .get(action)
                .cloned()
                .unwrap_or_else(|| default.to_string());
            *counts.entry(stored.to_ascii_lowercase()).or_default() += 1;
        }

        for (action, label, default) in nari_core::settings::SHORTCUT_ACTIONS {
            let stored = state
                .settings
                .keyboard_shortcuts
                .get(action)
                .cloned()
                .unwrap_or_else(|| default.to_string());
            let mut combo = crate::shortcuts::combo(&stored).unwrap_or_default();
            let detail = if counts
                .get(&stored.to_ascii_lowercase())
                .copied()
                .unwrap_or(0)
                > 1
            {
                "Also bound to another action."
            } else {
                ""
            };
            let mut changed = false;
            option(ui, label, detail, |ui| {
                ui.column(BoxOpts::new().width(Size::Px(200.0)), |ui| {
                    changed = ui.shortcut_recorder(
                        action,
                        &mut combo,
                        ShortcutRecorderOpts::new().placeholder("Set a key"),
                    );
                });
            });
            if changed {
                state
                    .settings
                    .keyboard_shortcuts
                    .insert(action.to_string(), crate::shortcuts::text(combo));
                state.save_settings();
            }
            divider(ui);
        }
    });
}
