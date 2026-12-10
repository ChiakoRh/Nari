// SPDX-License-Identifier: GPL-3.0-or-later

//! Turns the stored shortcut text into a key combination, and back. The text
//! is what `settings.keyboard_shortcuts` holds, so it has to survive a restart
//! and still describe the same key.

use ryuko::{Key, KeyCombo, Mods};

/// The combination `text` names, such as `Ctrl+Shift+Left`. `None` when a
/// stored string is not something CUI can represent, so a hand-edited settings
/// file cannot stop the app from starting.
pub fn combo(text: &str) -> Option<KeyCombo> {
    let parts: Vec<&str> = text
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let (name, modifiers) = parts.split_last()?;
    let key = key_named(name)?;
    let mut mods = Mods::NONE;
    for modifier in modifiers {
        mods = mods
            | match modifier.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => Mods::CTRL,
                "shift" => Mods::SHIFT,
                "alt" => Mods::ALT,
                "super" | "cmd" | "command" | "win" | "meta" => Mods::SUPER,
                _ => return None,
            };
    }
    Some(KeyCombo::new(mods, key))
}

/// The stored form of a combination, in a fixed modifier order so the same
/// chord always reads the same.
pub fn text(combo: KeyCombo) -> String {
    let mut out = String::new();
    for (mods, name) in [
        (Mods::CTRL, "Ctrl"),
        (Mods::SHIFT, "Shift"),
        (Mods::ALT, "Alt"),
        (Mods::SUPER, "Super"),
    ] {
        if combo.mods.contains(mods) {
            out.push_str(name);
            out.push('+');
        }
    }
    out.push_str(combo.key.name());
    out
}

/// CUI prints the name of every key, so the name is the only lookup table
/// needed; the range covers the whole enum.
fn key_named(name: &str) -> Option<Key> {
    (0..=127)
        .map(Key::from_raw)
        .find(|key| !matches!(key, Key::None) && key.name().eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_chord_reads_back_as_the_same_keys() {
        let parsed = combo("Ctrl+Shift+Left").expect("a chord");
        assert_eq!(parsed.key, Key::Left);
        assert!(parsed.mods.contains(Mods::CTRL));
        assert!(parsed.mods.contains(Mods::SHIFT));
        assert_eq!(text(parsed), "Ctrl+Shift+Left");
    }

    #[test]
    fn nonsense_is_rejected_rather_than_guessed() {
        assert!(combo("Hyper+Left").is_none());
        assert!(combo("Ctrl+NotAKey").is_none());
        assert!(combo("").is_none());
        assert_eq!(combo("Space").unwrap().key, Key::Space);
    }
}
