// SPDX-License-Identifier: GPL-3.0-or-later

//! Theme, accent color and fonts.

use nari_core::ipc::Song;
use ryuko::{Color, FontRole, ThemeMode, Token, Ui};

pub fn parse_hex(value: &str) -> Option<(u8, u8, u8)> {
    let value = value.strip_prefix('#')?;
    if value.len() != 6 {
        return None;
    }
    Some((
        u8::from_str_radix(&value[0..2], 16).ok()?,
        u8::from_str_radix(&value[2..4], 16).ok()?,
        u8::from_str_radix(&value[4..6], 16).ok()?,
    ))
}

/// The most saturated cached cover color, skipping near-black and near-white
/// ones that would make the accent invisible.
pub fn pick_accent(songs: &[Song]) -> Option<(u8, u8, u8)> {
    let mut best = (0.0f32, None);
    for accent in songs.iter().filter_map(|song| song.accent.as_deref()) {
        let Some((red, green, blue)) = parse_hex(accent) else {
            continue;
        };
        let max = red.max(green).max(blue);
        let min = red.min(green).min(blue);
        if max < 50 || min > 225 {
            continue;
        }
        let score = (max - min) as f32 * (max as f32 / 255.0);
        if score > best.0 {
            best = (score, Some((red, green, blue)));
        }
    }
    best.1
}

/// Nari follows the library's own artwork instead of a fixed accent. Mixing is
/// relative to the colors already in the theme, so it has to run once per
/// accent instead of on every frame; `State::accent_applied` remembers the last
/// pair of accent and mode it painted.
pub fn apply_accent(
    ui: &mut Ui,
    accent: Option<(u8, u8, u8)>,
    applied: &mut Option<((u8, u8, u8), ThemeMode)>,
) {
    let Some((red, green, blue)) = accent else {
        return;
    };
    let mode = ui.theme_mode();
    if *applied == Some(((red, green, blue), mode)) {
        return;
    }
    *applied = Some(((red, green, blue), mode));

    let tint = Color::rgb(red, green, blue);
    let dark = mode == ThemeMode::Dark;
    // A cover colour on the background is what makes a player feel like it
    // belongs to the song; a few percent is enough, more hides the UI.
    let levels: [(Token, f32); 5] = [
        (Token::Background, if dark { 0.26 } else { 0.16 }),
        (Token::Surface, if dark { 0.28 } else { 0.18 }),
        (Token::SurfaceRaised, 0.32),
        (Token::SurfaceMuted, 0.30),
        (Token::Border, 0.55),
    ];
    let mut theme = ui.theme();
    for (token, amount) in levels {
        let base = theme.color(token);
        theme.set_color(token, base.mix(tint, amount));
    }
    let secondary = theme.color(Token::TextSecondary);
    theme.set_color(Token::TextSecondary, secondary.mix(tint, 0.22));

    theme.set_color(Token::Accent, tint);
    let strong = base_strong(red, green, blue);
    theme.set_color(Token::AccentStrong, strong);
    theme.set_color(Token::AccentSubtle, Color::rgba(red, green, blue, 40));
}

fn base_strong(red: u8, green: u8, blue: u8) -> Color {
    Color::rgb(
        red.saturating_add(40),
        green.saturating_add(40),
        blue.saturating_add(40),
    )
}

pub fn theme_mode(choice: ryuko::ThemeChoice) -> ThemeMode {
    match choice {
        ryuko::ThemeChoice::Light => ThemeMode::Light,
        ryuko::ThemeChoice::Dark => ThemeMode::Dark,
        ryuko::ThemeChoice::System => ThemeMode::Dark,
    }
}

/// CUI's embedded fonts cover Latin only. The katakana mark and Japanese
/// library entries need a Gothic face, so load one from the platform.
pub fn load_fonts(ui: &mut Ui, state: &mut crate::state::State) {
    if state.fonts_ready {
        return;
    }
    state.fonts_ready = true;

    let gothic = [
        "C:\\Windows\\Fonts\\YuGothR.ttc",
        "C:\\Windows\\Fonts\\msgothic.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
    ];
    for path in gothic {
        let font = ui.load_font_file(path);
        if !font.is_none() {
            ui.set_font_role(FontRole::Body, font);
            ui.set_font_role(FontRole::Medium, font);
            state.body_font = Some(font);
            break;
        }
    }

    let display = [
        "resources/fonts/ShipporiMincho-Medium.ttf",
        "C:\\Windows\\Fonts\\YuGothB.ttc",
    ];
    for path in display {
        let font = ui.load_font_file(path);
        if !font.is_none() {
            ui.set_font_role(FontRole::Display, font);
            state.display_font = Some(font);
            break;
        }
    }
}
