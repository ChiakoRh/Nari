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

/// One of the twelve tones Nora derives from a cover. The tone decides the
/// accent lightness and saturation and, in turn, how strongly the accent tints
/// the surfaces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Variant {
    pub name: &'static str,
    saturation: f32,
    lightness: f32,
    tint: f32,
}

pub const VARIANTS: [Variant; 12] = [
    Variant {
        name: "Dark vibrant",
        saturation: 0.82,
        lightness: 0.30,
        tint: 0.30,
    },
    Variant {
        name: "Light vibrant",
        saturation: 0.80,
        lightness: 0.70,
        tint: 0.22,
    },
    Variant {
        name: "Dark muted",
        saturation: 0.32,
        lightness: 0.32,
        tint: 0.28,
    },
    Variant {
        name: "Light muted",
        saturation: 0.30,
        lightness: 0.72,
        tint: 0.24,
    },
    Variant {
        name: "Vibrant",
        saturation: 0.82,
        lightness: 0.52,
        tint: 0.30,
    },
    Variant {
        name: "Muted",
        saturation: 0.35,
        lightness: 0.54,
        tint: 0.26,
    },
    Variant {
        name: "High light vibrant",
        saturation: 0.80,
        lightness: 0.86,
        tint: 0.18,
    },
    Variant {
        name: "Medium light vibrant",
        saturation: 0.80,
        lightness: 0.76,
        tint: 0.20,
    },
    Variant {
        name: "High vibrant",
        saturation: 0.85,
        lightness: 0.80,
        tint: 0.18,
    },
    Variant {
        name: "Soft vibrant",
        saturation: 0.65,
        lightness: 0.62,
        tint: 0.24,
    },
    Variant {
        name: "Deep vibrant",
        saturation: 0.72,
        lightness: 0.38,
        tint: 0.30,
    },
    Variant {
        name: "Dark light vibrant",
        saturation: 0.12,
        lightness: 0.18,
        tint: 0.34,
    },
];

/// The colour a variant would use for this cover, for the setting's swatches.
pub fn variant_color(accent: (u8, u8, u8), variant: Variant) -> Color {
    let (hue, saturation, _) = rgb_to_hsl(accent);
    hsl(
        hue,
        saturation * 0.5 + variant.saturation * 0.5,
        variant.lightness,
    )
}

/// Nari follows the library's own artwork instead of a fixed accent. The whole
/// palette is rebuilt from the accent's hue so the text keeps its contrast,
/// which a plain mix into a fixed palette cannot guarantee. Rebuilding is cheap
/// but only needed when the accent, mode or variant changes;`State::accent_applied`
/// remembers that triple.
pub fn apply_accent(
    ui: &mut Ui,
    accent: Option<(u8, u8, u8)>,
    variant: Variant,
    applied: &mut Option<((u8, u8, u8), ThemeMode, Variant)>,
) {
    let Some((red, green, blue)) = accent else {
        // Dynamic theme turned off: put the stock palette back once.
        if applied.is_some() {
            let mode = ui.theme_mode();
            ui.set_theme(mode);
            *applied = None;
        }
        return;
    };
    // The palette is rebuilt on every frame on purpose. CUI animates a theme
    // change by rewriting the whole colour table for ~0.32 s, which would erase
    // a palette written only once; 20 `set_color` calls cost nothing next to a
    // frame of layout.
    *applied = Some(((red, green, blue), ui.theme_mode(), variant));
    let mode = ui.theme_mode();

    let (hue, _, _) = rgb_to_hsl((red, green, blue));
    let dark = mode == ThemeMode::Dark;
    let saturation = variant.saturation;
    let surface_saturation = variant.tint * 0.30;

    // A tinted background is what makes the player feel like it belongs to the
    // song, but it has to stay a background: the dark levels never go above
    // 0.13 lightness, so a pale cover cannot wash the interface out.
    let background = if dark {
        hsl(hue, surface_saturation, 0.115)
    } else {
        hsl(hue, surface_saturation * 0.6, 0.975)
    };
    let surface = if dark {
        hsl(hue, surface_saturation, 0.150)
    } else {
        hsl(hue, surface_saturation * 0.7, 0.945)
    };
    let surface_raised = if dark {
        hsl(hue, surface_saturation, 0.190)
    } else {
        hsl(hue, surface_saturation * 0.7, 0.905)
    };
    let surface_muted = if dark {
        hsl(hue, surface_saturation * 0.8, 0.128)
    } else {
        hsl(hue, surface_saturation * 0.6, 0.925)
    };

    // Text is derived from the mode, not from the cover, so it cannot fall
    // below readable contrast on a bright or a dark accent.
    let foreground = if dark {
        hsl(hue, 0.05, 0.96)
    } else {
        hsl(hue, 0.10, 0.12)
    };
    let text_secondary = if dark {
        hsl(hue, 0.07, 0.72)
    } else {
        hsl(hue, 0.08, 0.36)
    };
    let text_muted = if dark {
        hsl(hue, 0.06, 0.54)
    } else {
        hsl(hue, 0.07, 0.50)
    };

    let accent_color = {
        let mut light = variant.lightness;
        // The accent sits on the surface, so dark modes need it lighter than
        // the cover itself and light modes need it darker.
        light = if dark {
            light.max(0.52)
        } else {
            light.min(0.55)
        };
        hsl(hue, saturation, light)
    };
    let (ar, ag, ab) = (accent_color.r(), accent_color.g(), accent_color.b());

    let mut theme = ui.theme();
    for (token, color) in [
        (Token::Background, background),
        (Token::Surface, surface),
        (Token::SurfaceRaised, surface_raised),
        (Token::SurfaceMuted, surface_muted),
        (Token::Foreground, foreground),
        (Token::TextSecondary, text_secondary),
        (Token::TextMuted, text_muted),
        (
            Token::Border,
            if dark {
                hsl(hue, surface_saturation * 0.7, 0.26)
            } else {
                hsl(hue, surface_saturation * 0.5, 0.84)
            },
        ),
        (
            Token::BorderSubtle,
            if dark {
                hsl(hue, surface_saturation * 0.6, 0.19)
            } else {
                hsl(hue, surface_saturation * 0.5, 0.89)
            },
        ),
        (
            Token::BorderStrong,
            if dark {
                hsl(hue, surface_saturation * 0.7, 0.34)
            } else {
                hsl(hue, surface_saturation * 0.5, 0.75)
            },
        ),
        (Token::Accent, accent_color),
        (
            Token::AccentStrong,
            hsl(
                hue,
                saturation,
                (variant.lightness + if dark { 0.12 } else { -0.12 }).clamp(0.0, 1.0),
            ),
        ),
        (Token::AccentSubtle, Color::rgba(ar, ag, ab, 40)),
        (
            Token::AccentForeground,
            if luminance(ar, ag, ab) > 0.55 {
                hsl(hue, 0.08, 0.10)
            } else {
                hsl(hue, 0.05, 0.98)
            },
        ),
        (Token::ControlOn, accent_color),
        (Token::ControlGlyph, foreground),
        (
            Token::ControlTrack,
            if dark {
                hsl(hue, surface_saturation * 0.6, 0.24)
            } else {
                hsl(hue, surface_saturation * 0.5, 0.86)
            },
        ),
        (
            Token::ControlTrackHover,
            if dark {
                hsl(hue, surface_saturation * 0.6, 0.30)
            } else {
                hsl(hue, surface_saturation * 0.5, 0.80)
            },
        ),
        (Token::ControlThumb, foreground),
        (Token::ControlThumbOn, accent_color),
        (Token::Hover, Color::rgba(ar, ag, ab, 20)),
        (Token::Active, Color::rgba(ar, ag, ab, 36)),
        (Token::FocusRing, accent_color),
        (
            Token::Scrim,
            Color::rgba(0, 0, 0, if dark { 160 } else { 90 }),
        ),
    ] {
        theme.set_color(token, color);
    }
}

/// HSL to RGBA. `hue` is in degrees, saturation and lightness in 0..=1.
fn hsl(hue: f32, saturation: f32, lightness: f32) -> Color {
    let saturation = saturation.clamp(0.0, 1.0);
    let lightness = lightness.clamp(0.0, 1.0);
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sector = (hue.rem_euclid(360.0)) / 60.0;
    let x = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (red, green, blue) = match sector as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    let channel = |value: f32| ((value + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color::rgb(channel(red), channel(green), channel(blue))
}

fn rgb_to_hsl((red, green, blue): (u8, u8, u8)) -> (f32, f32, f32) {
    let r = red as f32 / 255.0;
    let g = green as f32 / 255.0;
    let b = blue as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lightness = (max + min) / 2.0;
    let delta = max - min;
    if delta < f32::EPSILON {
        return (0.0, 0.0, lightness);
    }
    let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs());
    let hue = if max == r {
        ((g - b) / delta).rem_euclid(6.0) * 60.0
    } else if max == g {
        ((b - r) / delta + 2.0) * 60.0
    } else {
        ((r - g) / delta + 4.0) * 60.0
    };
    (hue, saturation, lightness)
}

/// Relative luminance, used only to decide black or white on the accent.
fn luminance(red: u8, green: u8, blue: u8) -> f32 {
    let channel = |value: u8| {
        let value = value as f32 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(red) + 0.7152 * channel(green) + 0.0722 * channel(blue)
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
