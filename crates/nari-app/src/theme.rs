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

/// The colour a variant shows in the settings: the room's hue, since that is
/// what the page itself paints, blended towards the variant's own tone. It used
/// to take the single accent swatch, so the twelve swatches could show a yellow
/// family above a page the rule had painted red.
pub fn variant_color(spec: ThemeSpec, variant: Variant) -> Color {
    hsl(
        spec.hue,
        spec.saturation * 0.5 + variant.saturation * 0.5,
        variant.lightness,
    )
}

/// What the last palette was built from: the room, mode, variant and style.
pub type Applied = Option<(ThemeSpec, ThemeMode, Variant, Style)>;

/// How far the cover colour reaches past the accent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Nora's model: the page carries the room, the surfaces only hint at it.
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

/// The room the six-role rule chose, plus the control colour. Built in
/// `State::theme_spec`; `theme.rs` only turns it into tokens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeSpec {
    /// Room hue in degrees, saturation and lightness 0..=1.
    pub hue: f32,
    pub saturation: f32,
    pub lightness: f32,
    pub accent: (u8, u8, u8),
}

/// The number the surface spread is anchored to: the `Vibrant` variant, which
/// is the default, must keep the room exactly as the rule tuned it.
const TINT_ANCHOR: f32 = 0.30;

impl ThemeSpec {
    pub fn from_roles(roles: nari_core::palette::Roles) -> Option<ThemeSpec> {
        Some(ThemeSpec {
            hue: roles.hue,
            saturation: roles.saturation,
            lightness: roles.lightness,
            accent: roles.accent?,
        })
    }

    /// The pre-rule behaviour, for a cover stored before the rule existed: one
    /// accent hue and a fixed spread. Backfill replaces these rows.
    pub fn from_accent(accent: (u8, u8, u8)) -> ThemeSpec {
        let (hue, _, _) = rgb_to_hsl(accent);
        ThemeSpec {
            hue,
            saturation: 0.16,
            lightness: 0.115,
            accent,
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

/// The room comes from the rule unchanged; `variant` only decides how far the
/// tint reaches from the page into the surfaces, which is what the twelve tones
/// in the settings are for.
fn build_palette(spec: ThemeSpec, dark: bool, variant: Variant, style: Style) -> Palette {
    let spread = (variant.tint / TINT_ANCHOR).clamp(0.5, 1.3);
    let rich = style == Style::Rich;
    let hue = spec.hue;
    let room = spec.saturation * if rich { 1.15 } else { 1.0 };
    let (accent_red, accent_green, accent_blue) = spec.accent;
    let accent = if dark {
        Color::rgba(accent_red, accent_green, accent_blue, 255)
    } else {
        // On a pale page the cover's control colour is too light to read, so it
        // keeps its hue and saturation but drops to a contrast-safe lightness.
        let (hue_of, saturation_of, _) = rgb_to_hsl(spec.accent);
        hsl(hue_of, saturation_of * 0.85, 0.42)
    };

    if !dark {
        return Palette {
            background: hsl(hue, room * 0.35, 0.975),
            surface: hsl(hue, room * 0.30 * spread, 0.955),
            surface_raised: hsl(hue, room * 0.30 * spread, 0.925),
            surface_muted: hsl(hue, room * 0.25 * spread, 0.945),
            foreground: hsl(hue, 0.10, 0.14),
            text_secondary: hsl(hue, 0.08, 0.38),
            text_muted: hsl(hue, 0.07, 0.52),
            border: hsl(hue, room * 0.30 * spread, 0.87),
            border_subtle: hsl(hue, room * 0.25 * spread, 0.91),
            border_strong: hsl(hue, room * 0.35 * spread, 0.78),
            track: hsl(hue, room * 0.25 * spread, 0.89),
            track_hover: hsl(hue, room * 0.30 * spread, 0.83),
            accent,
        };
    }

    // Dark: the page is the room. The steps above it are fixed distances in
    // lightness, so a nearly black room and a lighter one both keep their
    // surfaces visible.
    let layer = |offset: f32| (spec.lightness + offset).clamp(0.0, 0.34);
    Palette {
        background: hsl(hue, room, spec.lightness),
        surface: hsl(hue, room * 0.80 * spread, layer(0.048)),
        surface_raised: hsl(hue, room * 0.62 * spread, layer(0.090)),
        surface_muted: hsl(hue, room * 0.70 * spread, layer(0.026)),
        foreground: hsl(hue, (room + 0.04).min(0.14), 0.94),
        text_secondary: hsl(hue, (room + 0.03).min(0.12), 0.62),
        text_muted: hsl(hue, (room + 0.02).min(0.10), 0.45),
        border: hsl(hue, room * 0.70 * spread, layer(0.100)),
        border_subtle: hsl(hue, room * 0.55 * spread, layer(0.060)),
        border_strong: hsl(hue, room * 0.75 * spread, layer(0.160)),
        track: hsl(hue, room * 0.60 * spread, layer(0.090)),
        track_hover: hsl(hue, room * 0.65 * spread, layer(0.130)),
        accent,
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

/// Nari follows the library's own artwork instead of a fixed accent. The room
/// and the control colour come from the six-role rule, and the whole palette is
/// rebuilt so the text keeps its contrast, which a plain mix into a fixed
/// palette cannot guarantee. Rebuilding is cheap but only needed when the spec,
/// mode, variant or style changes; `State::accent_applied` remembers that set.
pub fn apply_accent(
    ui: &mut Ui,
    spec: Option<ThemeSpec>,
    variant: Variant,
    style: Style,
    applied: &mut Applied,
) {
    let Some(spec) = spec else {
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
    *applied = Some((spec, ui.theme_mode(), variant, style));
    let mode = ui.theme_mode();
    let dark = mode == ThemeMode::Dark;
    let palette = build_palette(spec, dark, variant, style);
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
            // Derived from the control colour, not the room: a cover whose room
            // is grey and whose control is red must not tint the buttons red by
            // accident.
            {
                let (accent_hue, accent_saturation, accent_lightness) = rgb_to_hsl(spec.accent);
                hsl(
                    accent_hue,
                    accent_saturation,
                    (accent_lightness + if dark { 0.10 } else { -0.08 }).clamp(0.0, 1.0),
                )
            },
        ),
        (Token::AccentSubtle, Color::rgba(ar, ag, ab, 40)),
        (
            Token::AccentForeground,
            if luminance(ar, ag, ab) > 0.55 {
                hsl(rgb_to_hsl(spec.accent).0, 0.08, 0.10)
            } else {
                hsl(rgb_to_hsl(spec.accent).0, 0.05, 0.98)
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
