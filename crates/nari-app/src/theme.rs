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

/// What the last palette was built from: cover colour, mode, variant, style.
pub type Applied = Option<((u8, u8, u8), ThemeMode, Variant, Style)>;

/// How far the cover colour reaches past the accent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Nora's model: a neutral page whose surfaces only hint at the cover.
    Subtle,
    /// The earlier Nari palette: page, surfaces and borders all carry the hue.
    Rich,
}

/// The two styles in the order the settings control lists them.
pub const STYLES: [&str; 2] = ["Subtle", "Rich"];

impl Style {
    pub fn from_index(index: usize) -> Self {
        if index == 1 {
            Style::Rich
        } else {
            Style::Subtle
        }
    }
}

/// Every colour the palette is allowed to touch, so the two styles differ in
/// the numbers below and nowhere else.
struct Palette {
    background: Color,
    surface: Color,
    surface_raised: Color,
    surface_muted: Color,
    foreground: Color,
    text_secondary: Color,
    text_muted: Color,
    border: Color,
    border_subtle: Color,
    border_strong: Color,
    track: Color,
    track_hover: Color,
    accent: Color,
}

fn build_palette(hue: f32, dark: bool, variant: Variant, style: Style) -> Palette {
    if style == Style::Subtle {
        let neutral_hue = if dark { 228.0 } else { 212.0 };
        let tint = 0.05;
        let foreground = if dark {
            hsl(neutral_hue, 0.02, 0.97)
        } else {
            hsl(neutral_hue, 0.05, 0.08)
        };
        return Palette {
            background: if dark {
                hsl(neutral_hue, 0.07, 0.14)
            } else {
                hsl(neutral_hue, 0.0, 1.0)
            },
            surface: if dark {
                hsl(hue, tint, 0.20)
            } else {
                hsl(hue, variant.saturation.min(0.25), 0.94)
            },
            surface_raised: if dark {
                hsl(hue, tint, 0.24)
            } else {
                hsl(hue, variant.saturation.min(0.30), 0.90)
            },
            surface_muted: if dark {
                hsl(hue, tint, 0.17)
            } else {
                hsl(hue, variant.saturation.min(0.20), 0.96)
            },
            foreground,
            text_secondary: if dark {
                hsl(neutral_hue, 0.03, 0.72)
            } else {
                hsl(neutral_hue, 0.05, 0.36)
            },
            text_muted: if dark {
                hsl(neutral_hue, 0.03, 0.54)
            } else {
                hsl(neutral_hue, 0.04, 0.50)
            },
            border: if dark {
                hsl(hue, tint, 0.26)
            } else {
                hsl(hue, tint, 0.84)
            },
            border_subtle: if dark {
                hsl(hue, tint, 0.19)
            } else {
                hsl(hue, tint, 0.89)
            },
            border_strong: if dark {
                hsl(hue, tint, 0.34)
            } else {
                hsl(hue, tint, 0.75)
            },
            track: if dark {
                hsl(hue, tint, 0.25)
            } else {
                hsl(hue, tint, 0.86)
            },
            track_hover: if dark {
                hsl(hue, tint, 0.31)
            } else {
                hsl(hue, tint, 0.80)
            },
            accent: hsl(
                hue,
                variant.saturation,
                if dark {
                    variant.lightness.max(0.60)
                } else {
                    variant.lightness.min(0.42)
                },
            ),
        };
    }

    // Rich: the page itself is tinted. The dark levels stay under 0.13
    // lightness so a pale cover cannot wash the interface out.
    let surface_saturation = variant.tint * 0.30;
    let foreground = if dark {
        hsl(hue, 0.05, 0.96)
    } else {
        hsl(hue, 0.10, 0.12)
    };
    Palette {
        background: if dark {
            hsl(hue, surface_saturation, 0.115)
        } else {
            hsl(hue, surface_saturation * 0.6, 0.975)
        },
        surface: if dark {
            hsl(hue, surface_saturation, 0.150)
        } else {
            hsl(hue, surface_saturation * 0.7, 0.945)
        },
        surface_raised: if dark {
            hsl(hue, surface_saturation, 0.190)
        } else {
            hsl(hue, surface_saturation * 0.7, 0.905)
        },
        surface_muted: if dark {
            hsl(hue, surface_saturation * 0.8, 0.128)
        } else {
            hsl(hue, surface_saturation * 0.6, 0.925)
        },
        foreground,
        text_secondary: if dark {
            hsl(hue, 0.07, 0.72)
        } else {
            hsl(hue, 0.08, 0.36)
        },
        text_muted: if dark {
            hsl(hue, 0.06, 0.54)
        } else {
            hsl(hue, 0.07, 0.50)
        },
        border: if dark {
            hsl(hue, surface_saturation * 0.7, 0.26)
        } else {
            hsl(hue, surface_saturation * 0.5, 0.84)
        },
        border_subtle: if dark {
            hsl(hue, surface_saturation * 0.6, 0.19)
        } else {
            hsl(hue, surface_saturation * 0.5, 0.89)
        },
        border_strong: if dark {
            hsl(hue, surface_saturation * 0.7, 0.34)
        } else {
            hsl(hue, surface_saturation * 0.5, 0.75)
        },
        track: if dark {
            hsl(hue, surface_saturation * 0.6, 0.24)
        } else {
            hsl(hue, surface_saturation * 0.5, 0.86)
        },
        track_hover: if dark {
            hsl(hue, surface_saturation * 0.6, 0.30)
        } else {
            hsl(hue, surface_saturation * 0.5, 0.80)
        },
        accent: hsl(
            hue,
            variant.saturation,
            if dark {
                variant.lightness.max(0.52)
            } else {
                variant.lightness.min(0.55)
            },
        ),
    }
}

/// The built-in CUI accents, which are Nari's fixed colour themes. The name
/// round-trips through settings, so a theme survives a restart without a
/// second numbering scheme.
pub fn parse_accent(name: &str) -> Option<ryuko::Accent> {
    ryuko::Accent::ALL
        .into_iter()
        .find(|accent| accent.name().eq_ignore_ascii_case(name))
}

/// Nari follows the library's own artwork instead of a fixed accent. The whole
/// palette is rebuilt from the accent's hue so the text keeps its contrast,
/// which a plain mix into a fixed palette cannot guarantee. Rebuilding is cheap
/// but only needed when the accent, mode, variant or style changes;
/// `State::accent_applied` remembers that set.
pub fn apply_accent(
    ui: &mut Ui,
    accent: Option<(u8, u8, u8)>,
    variant: Variant,
    style: Style,
    applied: &mut Applied,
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
    *applied = Some(((red, green, blue), ui.theme_mode(), variant, style));
    let mode = ui.theme_mode();
    let dark = mode == ThemeMode::Dark;
    let (hue, _, _) = rgb_to_hsl((red, green, blue));
    let palette = build_palette(hue, dark, variant, style);
    let accent_color = palette.accent;
    let (ar, ag, ab) = (accent_color.r(), accent_color.g(), accent_color.b());

    let mut theme = ui.theme();
    for (token, color) in [
        (Token::Background, palette.background),
        (Token::Surface, palette.surface),
        (Token::SurfaceRaised, palette.surface_raised),
        (Token::SurfaceMuted, palette.surface_muted),
        (Token::Foreground, palette.foreground),
        (Token::TextSecondary, palette.text_secondary),
        (Token::TextMuted, palette.text_muted),
        (Token::Border, palette.border),
        (Token::BorderSubtle, palette.border_subtle),
        (Token::BorderStrong, palette.border_strong),
        (Token::Accent, accent_color),
        (
            Token::AccentStrong,
            hsl(
                hue,
                variant.saturation,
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
        (Token::ControlGlyph, palette.foreground),
        (Token::ControlTrack, palette.track),
        (Token::ControlTrackHover, palette.track_hover),
        (Token::ControlThumb, palette.foreground),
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

/// The font scale slider only stores a number; the theme is what turns it into
/// text sizes, so the two are kept in step here.
pub fn apply_font_scale(ui: &mut Ui, scale: f32) {
    let mut theme = ui.theme();
    if (theme.font_scale() - scale).abs() > 0.001 {
        theme.set_font_scale(scale);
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
/// library entries need a CJK face behind the Latin one, so the body font is a
/// Latin sans with a Gothic font registered as its fallback. Yu Gothic alone
/// was the body font until it turned out to draw `\` as the Japanese yen
/// stroke, which mangled every Windows path in the settings page.
pub fn load_fonts(ui: &mut Ui, state: &mut crate::state::State) {
    if state.fonts_ready {
        return;
    }
    state.fonts_ready = true;

    // Nora's own face. `cargo run` has the workspace root as its working
    // directory, the shipped binary has the fonts next to itself.
    let bundled = |name: &str| -> Option<String> {
        let beside_exe = std::env::current_exe().ok().and_then(|exe| {
            exe.parent()
                .map(|dir| dir.join("resources/fonts").join(name))
        });
        let from_workdir = std::path::PathBuf::from("resources/fonts").join(name);
        for candidate in beside_exe.into_iter().chain(std::iter::once(from_workdir)) {
            if candidate.exists() {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
        None
    };

    // A bundled Japanese face makes a title look the same on every machine,
    // and Noto Sans JP reads better at row size than Yu Gothic.
    let bundled_jp = bundled("NotoSansJP-Regular.ttf");
    let jp_for = |platform: &str| bundled_jp.clone().unwrap_or_else(|| platform.to_string());

    // (regular, bold, CJK fallback). The bundled pair wins when it is there.
    let mut candidates: Vec<(String, String, String)> = Vec::new();
    if let (Some(regular), Some(bold)) = (
        bundled("Poppins-Regular.ttf"),
        bundled("Poppins-SemiBold.ttf"),
    ) {
        candidates.push((regular, bold, jp_for("C:\\Windows\\Fonts\\YuGothR.ttc")));
    }
    candidates.extend([
        (
            "C:\\Windows\\Fonts\\segoeui.ttf".to_string(),
            "C:\\Windows\\Fonts\\segoeuib.ttf".to_string(),
            jp_for("C:\\Windows\\Fonts\\YuGothR.ttc"),
        ),
        (
            "/System/Library/Fonts/Helvetica.ttc".to_string(),
            "/System/Library/Fonts/Helvetica.ttc".to_string(),
            jp_for("/System/Library/Fonts/Hiragino Sans GB.ttc"),
        ),
        (
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf".to_string(),
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf".to_string(),
            jp_for("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
        ),
    ]);
    for (regular_path, bold_path, cjk_path) in &candidates {
        let font = ui.load_font_file(regular_path);
        if font.is_none() {
            continue;
        }
        let medium = ui.load_font_file(bold_path);
        let cjk = ui.load_font_file(cjk_path);
        if !cjk.is_none() {
            // Which face actually won decides whether a shipped build still
            // needs the system font, so name both files.
            log::info!("fonts: body {regular_path}, fallback {cjk_path}");
            ui.add_font_fallback(font, cjk);
            if !medium.is_none() {
                ui.add_font_fallback(medium, cjk);
            }
        }
        ui.set_font_role(FontRole::Body, font);
        ui.set_font_role(
            FontRole::Medium,
            if medium.is_none() { font } else { medium },
        );
        state.body_font = Some(font);
        state.cjk_font = if cjk.is_none() { None } else { Some(cjk) };
        break;
    }

    let display: Vec<String> = [
        bundled("ShipporiMincho-Medium.ttf"),
        Some("C:\\Windows\\Fonts\\YuGothB.ttc".to_string()),
        Some("/System/Library/Fonts/Hiragino Sans GB.ttc".to_string()),
    ]
    .into_iter()
    .flatten()
    .collect();
    for path in &display {
        let font = ui.load_font_file(path);
        if !font.is_none() {
            if let Some(cjk) = state.cjk_font {
                ui.add_font_fallback(font, cjk);
            }
            ui.set_font_role(FontRole::Display, font);
            state.display_font = Some(font);
            break;
        }
    }
}
