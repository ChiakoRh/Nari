// SPDX-License-Identifier: GPL-3.0-or-later

//! Six colour swatches from a cover, the way Nora's `node-vibrant` makes them.
//!
//! MMCQ (median cut quantisation) finds the colours that actually cover the
//! artwork, and each one is scored against the six targets below. A single
//! bright speck can no longer win the way it did when the accent was simply the
//! most saturated pixel.

use image::DynamicImage;

/// The swatches, in the order they are stored.
pub const SLOTS: [&str; 6] = [
    "Vibrant",
    "LightVibrant",
    "DarkVibrant",
    "Muted",
    "LightMuted",
    "DarkMuted",
];

pub const VIBRANT: usize = 0;
pub const LIGHT_VIBRANT: usize = 1;
pub const DARK_VIBRANT: usize = 2;
pub const MUTED: usize = 3;
pub const LIGHT_MUTED: usize = 4;
pub const DARK_MUTED: usize = 5;

pub type Swatches = [Option<(u8, u8, u8)>; 6];

/// A room colour as `#rrggbb`, for measurement tools and logs.
pub fn hsl_to_hex(hue: f32, saturation: f32, lightness: f32) -> String {
    let (red, green, blue) = hsl_to_rgb(hue / 360.0, saturation, lightness);
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// The scoring targets, copied from `node-vibrant`'s default generator so a
/// cover lands on the same swatches Nora would choose.
struct Targets {
    target_dark_luma: f32,
    max_dark_luma: f32,
    min_light_luma: f32,
    target_light_luma: f32,
    min_normal_luma: f32,
    target_normal_luma: f32,
    max_normal_luma: f32,
    target_muted_saturation: f32,
    max_muted_saturation: f32,
    target_vibrant_saturation: f32,
    min_vibrant_saturation: f32,
    weight_saturation: f32,
    weight_luma: f32,
    weight_population: f32,
}

const TARGETS: Targets = Targets {
    target_dark_luma: 0.26,
    max_dark_luma: 0.45,
    min_light_luma: 0.55,
    target_light_luma: 0.74,
    min_normal_luma: 0.3,
    target_normal_luma: 0.5,
    max_normal_luma: 0.7,
    target_muted_saturation: 0.3,
    max_muted_saturation: 0.4,
    target_vibrant_saturation: 1.0,
    min_vibrant_saturation: 0.35,
    weight_saturation: 3.0,
    weight_luma: 6.5,
    weight_population: 0.5,
};

/// A colour with how many pixels of the artwork it covers.
#[derive(Clone, Copy)]
struct Swatch {
    rgb: (u8, u8, u8),
    saturation: f32,
    luma: f32,
    population: u32,
}

/// RGB to HSLA with the hue **in degrees**, the unit `Roles.hue` and
/// `theme::hsl` use. `hsl_to_rgb` takes it in turns instead; the division
/// happens at that call site so the two conventions never meet except here.
fn rgb_to_hsl((red, green, blue): (u8, u8, u8)) -> (f32, f32, f32) {
    let r = red as f32 / 255.0;
    let g = green as f32 / 255.0;
    let b = blue as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let luma = (max + min) / 2.0;
    if max == min {
        return (0.0, 0.0, luma);
    }
    let delta = max - min;
    let saturation = if luma > 0.5 {
        delta / (2.0 - max - min)
    } else {
        delta / (max + min)
    };
    let hue = if max == r {
        ((g - b) / delta + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if max == g {
        ((b - r) / delta + 2.0) / 6.0
    } else {
        ((r - g) / delta + 4.0) / 6.0
    };
    (hue * 360.0, saturation, luma)
}

/// HSL to RGB; `hue` is in turns (0..=1), not degrees.
fn hsl_to_rgb(hue: f32, saturation: f32, luma: f32) -> (u8, u8, u8) {
    if saturation <= 0.0 {
        let value = (luma * 255.0).round().clamp(0.0, 255.0) as u8;
        return (value, value, value);
    }
    let q = if luma < 0.5 {
        luma * (1.0 + saturation)
    } else {
        luma + saturation - luma * saturation
    };
    let p = 2.0 * luma - q;
    let channel = |mut t: f32| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        let value = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (value * 255.0).round().clamp(0.0, 255.0) as u8
    };
    (
        channel(hue + 1.0 / 3.0),
        channel(hue),
        channel(hue - 1.0 / 3.0),
    )
}

/// MMCQ over a 64 px copy, with the population counted by mapping every pixel
/// to its nearest palette colour. `palette_extract` returns colours without a
/// count, and the population is a third of the score, so it is measured here.
fn swatches_of(image: &DynamicImage) -> Vec<Swatch> {
    let small = image
        .resize_exact(64, 64, image::imageops::FilterType::Triangle)
        .to_rgb8();
    let colors = palette_extract::get_palette_with_options(
        small.as_raw(),
        palette_extract::PixelEncoding::Rgb,
        palette_extract::Quality::new(1),
        palette_extract::MaxColors::new(16),
        palette_extract::PixelFilter::None,
    );
    if colors.is_empty() {
        return Vec::new();
    }
    let mut population = vec![0u32; colors.len()];
    for pixel in small.pixels() {
        let [red, green, blue] = pixel.0;
        let mut best = (u32::MAX, 0usize);
        for (index, color) in colors.iter().enumerate() {
            let dr = red as i32 - color.r as i32;
            let dg = green as i32 - color.g as i32;
            let db = blue as i32 - color.b as i32;
            let distance = (dr * dr + dg * dg + db * db) as u32;
            if distance < best.0 {
                best = (distance, index);
            }
        }
        population[best.1] += 1;
    }
    colors
        .iter()
        .zip(population)
        .map(|(color, population)| {
            let rgb = (color.r, color.g, color.b);
            let (_, saturation, luma) = rgb_to_hsl(rgb);
            Swatch {
                rgb,
                saturation,
                luma,
                population,
            }
        })
        .collect()
}

fn comparison_value(
    swatch: &Swatch,
    target_saturation: f32,
    target_luma: f32,
    max_population: u32,
) -> f32 {
    let weights = &TARGETS;
    let saturation = 1.0 - (swatch.saturation - target_saturation).abs();
    let luma = 1.0 - (swatch.luma - target_luma).abs();
    let population = if max_population > 0 {
        swatch.population as f32 / max_population as f32
    } else {
        0.0
    };
    let sum = saturation * weights.weight_saturation
        + luma * weights.weight_luma
        + population * weights.weight_population;
    let weight_sum = weights.weight_saturation + weights.weight_luma + weights.weight_population;
    sum / weight_sum
}

/// The best swatch inside a luma and saturation window that no other slot has
/// taken yet; `selected` keeps the six slots distinct.
// Nine arguments, one per window edge plus the shared state: bundling them in
// a struct would only move the same list one line up.
#[allow(clippy::too_many_arguments)]
fn find_variation(
    swatches: &[Swatch],
    selected: &[usize],
    max_population: u32,
    target_luma: f32,
    min_luma: f32,
    max_luma: f32,
    target_saturation: f32,
    min_saturation: f32,
    max_saturation: f32,
) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for (index, swatch) in swatches.iter().enumerate() {
        if selected.contains(&index) {
            continue;
        }
        if swatch.saturation < min_saturation
            || swatch.saturation > max_saturation
            || swatch.luma < min_luma
            || swatch.luma > max_luma
        {
            continue;
        }
        let value = comparison_value(swatch, target_saturation, target_luma, max_population);
        if best.map_or(true, |(score, _)| value > score) {
            best = Some((value, index));
        }
    }
    best.map(|(_, index)| index)
}

/// The six swatches for a cover.
pub fn extract(image: &DynamicImage) -> Swatches {
    let swatches = swatches_of(image);
    let max_population = swatches
        .iter()
        .map(|swatch| swatch.population)
        .max()
        .unwrap_or(0);
    let t = &TARGETS;
    let mut selected: Vec<usize> = Vec::with_capacity(6);
    let mut slots: Swatches = [None; 6];
    let mut take = |target_luma: f32,
                    min_luma: f32,
                    max_luma: f32,
                    target_saturation: f32,
                    min_saturation: f32,
                    max_saturation: f32|
     -> Option<(u8, u8, u8)> {
        let index = find_variation(
            &swatches,
            &selected,
            max_population,
            target_luma,
            min_luma,
            max_luma,
            target_saturation,
            min_saturation,
            max_saturation,
        )?;
        selected.push(index);
        Some(swatches[index].rgb)
    };
    slots[VIBRANT] = take(
        t.target_normal_luma,
        t.min_normal_luma,
        t.max_normal_luma,
        t.target_vibrant_saturation,
        t.min_vibrant_saturation,
        1.0,
    );
    slots[LIGHT_VIBRANT] = take(
        t.target_light_luma,
        t.min_light_luma,
        1.0,
        t.target_vibrant_saturation,
        t.min_vibrant_saturation,
        1.0,
    );
    slots[DARK_VIBRANT] = take(
        t.target_dark_luma,
        0.0,
        t.max_dark_luma,
        t.target_vibrant_saturation,
        t.min_vibrant_saturation,
        1.0,
    );
    slots[MUTED] = take(
        t.target_normal_luma,
        t.min_normal_luma,
        t.max_normal_luma,
        t.target_muted_saturation,
        0.0,
        t.max_muted_saturation,
    );
    slots[LIGHT_MUTED] = take(
        t.target_light_luma,
        t.min_light_luma,
        1.0,
        t.target_muted_saturation,
        0.0,
        t.max_muted_saturation,
    );
    slots[DARK_MUTED] = take(
        t.target_dark_luma,
        0.0,
        t.max_dark_luma,
        t.target_muted_saturation,
        0.0,
        t.max_muted_saturation,
    );
    slots
}

/// Six slots as one database value: lowercase `#rrggbb`, comma separated, an
/// empty field for a slot the cover cannot fill.
pub fn encode(slots: &Swatches) -> String {
    slots
        .iter()
        .map(|slot| match slot {
            Some((red, green, blue)) => format!("#{red:02x}{green:02x}{blue:02x}"),
            None => String::new(),
        })
        .collect::<Vec<_>>()
        .join(",")
}

pub fn decode(text: &str) -> Swatches {
    let mut slots: Swatches = [None; 6];
    for (index, field) in text.split(',').take(6).enumerate() {
        let field = field.trim();
        if field.len() != 7 || !field.starts_with('#') {
            continue;
        }
        let parse = |range: std::ops::Range<usize>| u8::from_str_radix(&field[range], 16).ok();
        if let (Some(red), Some(green), Some(blue)) = (parse(1..3), parse(3..5), parse(5..7)) {
            slots[index] = Some((red, green, blue));
        }
    }
    slots
}

/// Everything the six-role rule needs from one cover, measured in a single
/// pass so the theme never has to decode an image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meta {
    /// Median Rec.601 luma, 0..=1. A bright speck cannot drag it the way it
    /// drags the mean.
    pub median: f32,
    /// Share of pixels that read as neutral (low saturation, or nearly black
    /// or white). A near-monochrome cover keeps a small warm cast from the
    /// quantiser, and this is what tells the rule to ignore it.
    pub neutral: f32,
    /// Share of sampled pixels nearest to each slot, 0..=1.
    pub coverage: [f32; 6],
}

pub struct Analysis {
    pub swatches: Swatches,
    pub meta: Meta,
}

fn luma_of((red, green, blue): (u8, u8, u8)) -> f32 {
    (0.299 * red as f32 + 0.587 * green as f32 + 0.114 * blue as f32) / 255.0
}

/// Swatches plus the numbers the rule needs, all from one 64 px sample.
pub fn analyse(image: &DynamicImage) -> Analysis {
    let swatches = extract(image);
    let small = image
        .resize_exact(64, 64, image::imageops::FilterType::Triangle)
        .to_rgb8();
    let mut counts = [0u32; 6];
    let mut lumas = Vec::with_capacity(64 * 64);
    let mut neutral = 0u32;
    let mut assigned = 0u32;
    for pixel in small.pixels() {
        let [red, green, blue] = pixel.0;
        lumas.push(luma_of((red, green, blue)));
        let (_, saturation, lightness) = rgb_to_hsl((red, green, blue));
        if saturation < 0.30 || !(0.08..=0.95).contains(&lightness) {
            neutral += 1;
        }
        let mut best = (u32::MAX, usize::MAX);
        for (index, slot) in swatches.iter().enumerate() {
            let Some((sr, sg, sb)) = slot else {
                continue;
            };
            let distance = (i32::from(red) - i32::from(*sr)).pow(2)
                + (i32::from(green) - i32::from(*sg)).pow(2)
                + (i32::from(blue) - i32::from(*sb)).pow(2);
            if (distance as u32) < best.0 {
                best = (distance as u32, index);
            }
        }
        if best.1 != usize::MAX {
            counts[best.1] += 1;
        }
        assigned += 1;
    }
    let total = assigned.max(1) as f32;
    lumas.sort_by(|first, second| {
        first
            .partial_cmp(second)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let median = if lumas.is_empty() {
        0.0
    } else {
        lumas[lumas.len() / 2]
    };
    Analysis {
        swatches,
        meta: Meta {
            median,
            neutral: neutral as f32 / total,
            coverage: counts.map(|count| count as f32 / total),
        },
    }
}

/// `median,neutral,c0..c5`, plain floats: small enough to read in a database
/// browser and stable enough to compare in a test.
pub fn encode_meta(meta: &Meta) -> String {
    let mut parts = vec![
        format!("{:.4}", meta.median),
        format!("{:.4}", meta.neutral),
    ];
    parts.extend(meta.coverage.iter().map(|share| format!("{share:.4}")));
    parts.join(",")
}

pub fn decode_meta(text: &str) -> Option<Meta> {
    let fields: Vec<f32> = text
        .split(',')
        .map(|field| field.trim().parse::<f32>().ok())
        .collect::<Option<Vec<_>>>()?;
    if fields.len() != 8 {
        return None;
    }
    let mut coverage = [0.0f32; 6];
    coverage.copy_from_slice(&fields[2..8]);
    Some(Meta {
        median: fields[0],
        neutral: fields[1],
        coverage,
    })
}

/// The numbers the six-role rule runs on. They were tuned against 60 covers in
/// `palette-lab.html`; see `docs/PALETTE.md` before changing any of them.
#[derive(Clone, Copy, Debug)]
pub struct Rule {
    /// Room lightness is `offset + gain * median`, clamped to `min..=max`.
    pub offset: f32,
    pub gain: f32,
    pub max_lightness: f32,
    pub min_lightness: f32,
    /// A cover whose dominant swatch is this light inverts the room.
    pub light_cover: f32,
    pub ink_lightness: f32,
    pub saturation_scale: f32,
    pub ink_saturation_scale: f32,
    /// Neutral-share window for the dimmer, 0..=100.
    pub dimmer_from: f32,
    pub dimmer_to: f32,
    pub dimmer_floor: f32,
    /// A light cover must not take a near-white swatch as its control: the
    /// button would be a pale shape with the page's own light label on it.
    pub control_max_lightness: f32,
}

pub const RULE: Rule = Rule {
    offset: 0.045,
    gain: 0.14,
    max_lightness: 0.17,
    min_lightness: 0.05,
    light_cover: 0.75,
    ink_lightness: 0.09,
    saturation_scale: 0.85,
    ink_saturation_scale: 0.70,
    dimmer_from: 90.0,
    dimmer_to: 97.0,
    dimmer_floor: 0.30,
    control_max_lightness: 0.60,
};

/// What the interface should be made of: a room plus one control colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Roles {
    /// True when the cover is light and the room inverted.
    pub light: bool,
    /// Room hue in degrees, saturation and lightness 0..=1.
    pub hue: f32,
    pub saturation: f32,
    pub lightness: f32,
    /// The control colour. `None` only when the cover has no swatch at all.
    pub accent: Option<(u8, u8, u8)>,
    /// Set when the accent is the room's colour lifted in lightness instead of
    /// a different swatch: a single-hue cover has no second family to use.
    pub accent_lifted: bool,
}

fn chroma_of((red, green, blue): (u8, u8, u8)) -> f32 {
    let max = red.max(green).max(blue) as f32;
    let min = red.min(green).min(blue) as f32;
    if max == 0.0 {
        0.0
    } else {
        (max - min) / max
    }
}

fn hue_gap(first: f32, second: f32) -> f32 {
    let gap = (first - second).abs() % 360.0;
    gap.min(360.0 - gap)
}

/// The six-role rule. Three signals, one each: hue from the swatch that covers
/// the most area, lightness from the median luma, saturation from the swatch
/// but scaled down when the artwork is mostly neutral.
pub fn roles(analysis: &Analysis) -> Roles {
    roles_with(analysis, &RULE)
}

pub fn roles_with(analysis: &Analysis, rule: &Rule) -> Roles {
    let swatches = &analysis.swatches;
    let coverage = &analysis.meta.coverage;
    // Area first: a colour that covers a tenth of the cover should not paint
    // the window just because it is vivid. Chroma breaks near-ties so a grey
    // wall does not beat the artwork's actual colour.
    let mut room: Option<usize> = None;
    let mut best_weight = f32::MIN;
    for (index, slot) in swatches.iter().enumerate() {
        let Some(colour) = slot else { continue };
        let weight = coverage[index] * (0.35 + chroma_of(*colour));
        if weight > best_weight {
            best_weight = weight;
            room = Some(index);
        }
    }
    let Some(room) = room else {
        return Roles {
            light: false,
            hue: 0.0,
            saturation: 0.0,
            lightness: rule.min_lightness,
            accent: None,
            accent_lifted: false,
        };
    };
    let room_colour = swatches[room].unwrap();
    let (room_hue, _, room_lightness) = rgb_to_hsl(room_colour);
    let ink = (0..6)
        .filter(|index| swatches[*index].is_some())
        .min_by(|first, second| {
            let luma = |index: usize| rgb_to_hsl(swatches[index].unwrap()).2;
            luma(*first)
                .partial_cmp(&luma(*second))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    let light = room_lightness >= rule.light_cover;
    let (hue, mut saturation, lightness, skip) = if let (true, Some(ink)) = (light, ink) {
        let colour = swatches[ink].unwrap();
        let (hue, _, _) = rgb_to_hsl(colour);
        (
            hue,
            (chroma_of(colour) * rule.ink_saturation_scale).clamp(0.03, 0.26),
            rule.ink_lightness,
            ink,
        )
    } else {
        let lightness = (rule.offset + rule.gain * analysis.meta.median)
            .clamp(rule.min_lightness, rule.max_lightness);
        (
            room_hue,
            (chroma_of(room_colour) * rule.saturation_scale).clamp(0.04, 0.30),
            lightness,
            room,
        )
    };
    // A cover that is nearly all neutral pixels gets a nearly neutral room.
    let saturation_now = if light {
        saturation
    } else {
        let span = (rule.dimmer_to - rule.dimmer_from).max(0.001);
        let share = analysis.meta.neutral * 100.0;
        let t = ((share - rule.dimmer_from) / span).clamp(0.0, 1.0);
        saturation *= 1.0 - (1.0 - rule.dimmer_floor) * t;
        saturation
    };

    // The controls want a colour that reads as a control: saturated, light
    // enough to sit on a dark room, and not the room's own family, or the
    // button vanishes into the background.
    let mut accent: Option<usize> = None;
    for pass in 0..2 {
        let mut score = f32::MIN;
        for (index, slot) in swatches.iter().enumerate() {
            let Some(colour) = slot else { continue };
            if index == skip {
                continue;
            }
            if pass == 0 && coverage[index] < 0.015 {
                continue;
            }
            let (hue_of, _, lightness_of) = rgb_to_hsl(*colour);
            if lightness_of < 0.40 {
                continue;
            }
            if light && lightness_of > rule.control_max_lightness {
                continue;
            }
            if pass == 0 && hue_gap(hue_of, hue) < 25.0 {
                continue;
            }
            let value = chroma_of(*colour) * (lightness_of + 0.5);
            if value > score {
                score = value;
                accent = Some(index);
            }
        }
        if accent.is_some() {
            break;
        }
    }
    let (accent_colour, lifted) = match accent {
        Some(index) => (swatches[index], false),
        None => {
            // Single-family cover: keep the room's hue and lift it far enough
            // that the control still reads as something to press.
            let lifted = hsl_to_rgb(
                hue / 360.0,
                saturation_now.max(0.35),
                (lightness + 0.45).min(0.72),
            );
            (Some(lifted), true)
        }
    };
    Roles {
        light,
        hue,
        saturation: saturation_now,
        lightness,
        accent: accent_colour,
        accent_lifted: lifted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    fn image_of(color: Rgb<u8>) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_pixel(64, 64, color))
    }

    #[test]
    fn a_solid_blue_cover_is_blue() {
        let slots = extract(&image_of(Rgb([30, 90, 220])));
        let (red, green, blue) = slots[VIBRANT].expect("a vibrant swatch");
        assert!(
            blue > red,
            "expected a blue accent, got {red} {green} {blue}"
        );
        assert!(blue > green);
    }

    #[test]
    fn a_grey_cover_invents_no_colour() {
        // A grey cover has no vibrant tone, and a made-up one would tint the
        // whole interface from a picture that has no colour in it.
        let slots = extract(&image_of(Rgb([128, 128, 128])));
        assert!(slots[VIBRANT].is_none());
        assert!(slots[LIGHT_VIBRANT].is_none());
    }

    fn analysis(swatches: Swatches, coverage: [f32; 6], median: f32, neutral: f32) -> Analysis {
        Analysis {
            swatches,
            meta: Meta {
                median,
                neutral,
                coverage,
            },
        }
    }

    #[test]
    fn the_room_hue_is_degrees_not_turns() {
        // \`theme::hsl\` reads degrees; a hue in turns lands next to zero and
        // paints every room red, whatever the cover looks like.
        let swatches: Swatches = [
            Some((0, 200, 0)),
            None,
            None,
            Some((250, 250, 250)),
            None,
            None,
        ];
        let roles = roles(&analysis(
            swatches,
            [0.6, 0.0, 0.0, 0.1, 0.0, 0.0],
            0.3,
            0.2,
        ));
        assert!(
            (roles.hue - 120.0).abs() < 2.0,
            "green cover gave hue {}",
            roles.hue
        );
    }

    #[test]
    fn meta_round_trips_through_text() {
        let meta = Meta {
            median: 0.3333,
            neutral: 0.9870,
            coverage: [0.55, 0.10, 0.0, 0.30, 0.05, 0.0],
        };
        let decoded = decode_meta(&encode_meta(&meta)).expect("decoded");
        assert!((decoded.median - meta.median).abs() < 0.001);
        assert!((decoded.neutral - meta.neutral).abs() < 0.001);
        assert_eq!(decoded.coverage.len(), 6);
        assert!(decode_meta("junk").is_none());
    }

    #[test]
    fn a_near_monochrome_cover_gets_a_near_neutral_room() {
        // A black-and-white cover whose dominant swatch still carries a warm
        // cast from quantisation. The dimmer has to remove the cast.
        let swatches: Swatches = [
            Some((79, 68, 58)),
            None,
            None,
            Some((120, 120, 120)),
            None,
            None,
        ];
        let roles = roles(&analysis(
            swatches,
            [0.55, 0.0, 0.0, 0.05, 0.0, 0.0],
            0.333,
            0.987,
        ));
        assert!(!roles.light);
        assert!(
            roles.saturation < 0.10,
            "room stayed warm: {}",
            roles.saturation
        );
    }

    #[test]
    fn a_light_cover_inverts_the_room() {
        let swatches: Swatches = [
            None,
            Some((246, 241, 228)),
            None,
            None,
            Some((228, 220, 205)),
            Some((44, 40, 38)),
        ];
        let roles = roles(&analysis(
            swatches,
            [0.0, 0.6, 0.0, 0.0, 0.25, 0.15],
            0.80,
            0.20,
        ));
        assert!(roles.light);
        assert!((roles.lightness - RULE.ink_lightness).abs() < 0.001);
    }

    #[test]
    fn a_light_cover_does_not_take_a_near_white_control() {
        // Patient A: a bright cover whose only covered swatch is nearly white.
        // It reads as a button made of paper, so the ink colour has to carry
        // the control instead.
        let swatches: Swatches = [
            None,
            Some((251, 228, 228)),
            None,
            Some((120, 128, 150)),
            None,
            Some((34, 40, 52)),
        ];
        let roles = roles(&analysis(
            swatches,
            [0.0, 0.55, 0.0, 0.30, 0.0, 0.15],
            0.86,
            0.61,
        ));
        assert!(roles.light);
        let accent = roles.accent.expect("an accent");
        assert!(
            rgb_to_hsl(accent).2 <= RULE.control_max_lightness,
            "control stayed near white: {accent:?}"
        );
    }

    #[test]
    fn a_dark_cover_without_a_light_swatch_lifts_its_room_colour() {
        // Every swatch too dark to read as a control: the room's own hue has to
        // be lifted instead of leaving the button invisible.
        let swatches: Swatches = [
            Some((60, 10, 12)),
            None,
            Some((40, 8, 10)),
            Some((70, 20, 22)),
            None,
            None,
        ];
        let roles = roles(&analysis(
            swatches,
            [0.5, 0.0, 0.1, 0.2, 0.0, 0.0],
            0.10,
            0.69,
        ));
        assert!(roles.accent_lifted);
        let accent = roles.accent.expect("an accent");
        assert!(rgb_to_hsl(accent).2 > roles.lightness + 0.3);
    }

    #[test]
    fn a_single_family_cover_still_gets_a_readable_control() {
        // AIZO: every swatch is the same red family. A same-hue control is
        // acceptable as long as it is clearly lighter than the room.
        let swatches: Swatches = [
            Some((180, 30, 40)),
            Some((200, 60, 70)),
            Some((120, 20, 25)),
            Some((150, 25, 30)),
            None,
            None,
        ];
        let roles = roles(&analysis(
            swatches,
            [0.5, 0.2, 0.1, 0.2, 0.0, 0.0],
            0.10,
            0.69,
        ));
        assert!(!roles.accent_lifted);
        let accent = roles.accent.expect("an accent");
        assert!(rgb_to_hsl(accent).2 > roles.lightness + 0.25);
    }

    #[test]
    fn a_cover_with_no_swatch_has_no_room() {
        let roles = roles(&analysis([None; 6], [0.0; 6], 0.5, 1.0));
        assert!(!roles.light);
        assert!(roles.accent.is_none());
    }

    #[test]
    fn slots_round_trip_through_text() {
        let slots: Swatches = [
            Some((255, 136, 0)),
            Some((0, 0, 0)),
            None,
            Some((1, 2, 3)),
            None,
            Some((250, 250, 250)),
        ];
        assert_eq!(decode(&encode(&slots)), slots);
    }

    #[test]
    fn a_short_or_null_value_decodes_to_empty_slots() {
        assert_eq!(decode(""), [None; 6]);
        assert_eq!(decode("nonsense"), [None; 6]);
    }
}
