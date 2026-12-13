// SPDX-License-Identifier: GPL-3.0-or-later

//! How much of a cover sits in each of twelve hue sectors, next to the six
//! swatches the palette stores and the accent each rule would pick.
//!
//! A measurement for choosing the accent rule, not a product feature.

use image::GenericImageView;

/// The hue family counts as the cover's character only when this much of it is
/// saturated and this much of the cover is not neutral.
const MIN_DOMINANT: f32 = 12.0;
const MAX_NEUTRAL: f32 = 55.0;
/// Beyond this the nearest swatch is a different colour family, not the same.
const MAX_HUE_GAP: f32 = 30.0;
/// Only pixels this saturated vote on the cover's family.
const FAMILY_SATURATION: f32 = 0.30;
/// Accents below this saturation read as grey.
const MIN_ACCENT_SATURATION: f32 = 0.25;
/// Below this the accent disappears into a dark theme.
const MIN_ACCENT_LUMA: f32 = 0.55;

fn main() {
    // A path argument re-reads one image straight from disk, which is how a
    // stored palette is checked against the file it claims to describe.
    if let Some(path) = std::env::args()
        .nth(1)
        .filter(|first| !first.parse::<i64>().is_ok())
    {
        let Ok(image) = image::open(&path) else {
            eprintln!("{path}: unreadable");
            return;
        };
        let small = image.resize_exact(64, 64, image::imageops::FilterType::Triangle);
        let rgb = small.to_rgb8();
        let rgba = small.to_rgba8();
        let show = |label: &str, colours: Vec<palette_extract::Color>| {
            let text: Vec<String> = colours
                .iter()
                .map(|colour| format!("{:02x}{:02x}{:02x}", colour.r, colour.g, colour.b))
                .collect();
            println!("{label}: {}", text.join(","));
        };
        let call = |bytes: &[u8], encoding: palette_extract::PixelEncoding| {
            palette_extract::get_palette_with_options(
                bytes,
                encoding,
                palette_extract::Quality::new(1),
                palette_extract::MaxColors::new(16),
                palette_extract::PixelFilter::None,
            )
        };
        show(
            "rgb bytes as Rgb ",
            call(rgb.as_raw(), palette_extract::PixelEncoding::Rgb),
        );
        show(
            "rgba bytes as Rgba",
            call(rgba.as_raw(), palette_extract::PixelEncoding::Rgba),
        );
        show(
            "rgba bytes as Rgb ",
            call(rgba.as_raw(), palette_extract::PixelEncoding::Rgb),
        );
        println!(
            "ours: {}",
            nari_core::palette::encode(&nari_core::palette::extract(&image))
        );
        return;
    }
    let ids: Vec<i64> = std::env::args()
        .skip(1)
        .filter_map(|argument| argument.parse().ok())
        .collect();
    if ids.is_empty() {
        eprintln!("usage: spike_hist <song id>...");
        return;
    }
    let db = match nari_core::Database::open() {
        Ok(db) => db,
        Err(error) => {
            eprintln!("database: {error}");
            return;
        }
    };
    for id in ids {
        let row: Option<(String, String, Option<String>)> = db
            .conn
            .query_row(
                "SELECT title, COALESCE(palette, ''), cover_path FROM songs WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .ok();
        let Some((title, _stored, Some(cover))) = row else {
            println!("{id}|no cover|||||||||||");
            continue;
        };
        let Ok(image) = image::open(&cover) else {
            println!("{id}|unreadable cover|||||||||||");
            continue;
        };
        let small = image.resize_exact(96, 96, image::imageops::FilterType::Triangle);

        let mut counts = [0u32; 12];
        let mut sums = [(0u64, 0u64, 0u64); 12];
        let mut neutral = 0u32;
        let mut total = 0u32;
        for (_, _, pixel) in small.pixels() {
            let [red, green, blue, _] = pixel.0;
            total += 1;
            let (hue, saturation, luma) = hsl((red, green, blue));
            if saturation < FAMILY_SATURATION || !(0.08..=0.95).contains(&luma) {
                neutral += 1;
                continue;
            }
            // Shifted by half a sector so red does not split across 0 and 359.
            let sector = ((((hue + 15.0) / 30.0) as usize) % 12).min(11);
            counts[sector] += 1;
            let slot = &mut sums[sector];
            slot.0 += red as u64;
            slot.1 += green as u64;
            slot.2 += blue as u64;
        }
        let percent: Vec<String> = counts
            .iter()
            .map(|count| format!("{:.1}", *count as f32 / total.max(1) as f32 * 100.0))
            .collect();
        let hexes: Vec<String> = sums
            .iter()
            .zip(counts.iter())
            .map(|((red, green, blue), count)| {
                if *count == 0 {
                    "000000".to_string()
                } else {
                    format!(
                        "{:02x}{:02x}{:02x}",
                        (red / *count as u64) as u8,
                        (green / *count as u64) as u8,
                        (blue / *count as u64) as u8
                    )
                }
            })
            .collect();
        let dominant = (0..12)
            .max_by(|a, b| counts[*a].cmp(&counts[*b]))
            .unwrap_or(0);
        let dominant_percent = counts[dominant] as f32 / total.max(1) as f32 * 100.0;
        let neutral_percent = neutral as f32 / total.max(1) as f32 * 100.0;

        // Fresh from the file, not from the database: the stored rows predate
        // the fill-empty removal, so reading them back would show the bug.
        let swatches = nari_core::palette::extract(&image);
        let old = swatches[nari_core::palette::LIGHT_VIBRANT]
            .or(swatches[nari_core::palette::VIBRANT])
            .or(swatches[nari_core::palette::MUTED]);
        let target = sector_hue(dominant);
        let mut nearest: Option<(usize, f32)> = None;
        for (index, slot) in swatches.iter().enumerate() {
            let Some(colour) = slot else { continue };
            let gap = hue_gap(target, hsl(*colour).0);
            if nearest.is_none_or(|(_, best)| gap < best) {
                nearest = Some((index, gap));
            }
        }
        let neutral_cover = neutral_percent >= MAX_NEUTRAL || dominant_percent < MIN_DOMINANT;
        // First proposal: nearest swatch in hue, with no regard for how light
        // it is. This is the rule that was on the table.
        let (hue_pick, hue_source, gap) = if neutral_cover {
            (old, "keep".to_string(), 0.0)
        } else {
            match nearest {
                Some((index, gap)) if gap <= MAX_HUE_GAP => (
                    swatches[index],
                    nari_core::palette::SLOTS[index].to_string(),
                    gap,
                ),
                _ => (
                    Some(tone(sums[dominant], counts[dominant], 0.68)),
                    "derived".to_string(),
                    nearest.map_or(999.0, |(_, gap)| gap),
                ),
            }
        };
        // Final proposal: the family's hue, but the colour comes from the most
        // saturated swatch that belongs to it, lifted into a readable lightness
        // rather than thrown away. An average of the family is mud.
        let (gated, gated_source) = if neutral_cover {
            (old, "kept: neutral".to_string())
        } else {
            let mut best: Option<(usize, f32, f32, f32)> = None;
            for (index, slot) in swatches.iter().enumerate() {
                let Some(colour) = slot else { continue };
                let (hue, saturation, _) = hsl(*colour);
                if saturation < MIN_ACCENT_SATURATION || hue_gap(target, hue) > MAX_HUE_GAP {
                    continue;
                }
                if best.is_none_or(|(_, _, best_sat, _)| saturation > best_sat) {
                    best = Some((index, hue_gap(target, hue), saturation, hue));
                }
            }
            match best {
                Some((index, _, saturation, hue)) => {
                    let colour = swatches[index].unwrap();
                    let (_, _, luma) = hsl(colour);
                    let shown = if luma < MIN_ACCENT_LUMA {
                        from_hsl(hue, saturation, MIN_ACCENT_LUMA)
                    } else {
                        colour
                    };
                    let lifted = if shown == colour {
                        nari_core::palette::SLOTS[index].to_string()
                    } else {
                        format!("{} lifted", nari_core::palette::SLOTS[index])
                    };
                    (Some(shown), lifted)
                }
                None => (
                    Some(tone(
                        sums[dominant],
                        counts[dominant],
                        MIN_ACCENT_LUMA.max(0.62),
                    )),
                    "tone".to_string(),
                ),
            }
        };
        let mut slot_counts = [0u32; 6];
        {
            let small = image.resize_exact(64, 64, image::imageops::FilterType::Triangle);
            for (_, _, pixel) in small.pixels() {
                let [red, green, blue, _] = pixel.0;
                let mut best = (u32::MAX, usize::MAX);
                for (index, slot) in swatches.iter().enumerate() {
                    let Some((sr, sg, sb)) = slot else { continue };
                    let distance = (i32::from(red) - i32::from(*sr)).pow(2)
                        + (i32::from(green) - i32::from(*sg)).pow(2)
                        + (i32::from(blue) - i32::from(*sb)).pow(2);
                    if (distance as u32) < best.0 {
                        best = (distance as u32, index);
                    }
                }
                if best.1 != usize::MAX {
                    slot_counts[best.1] += 1;
                }
            }
        }
        let coverage: Vec<String> = slot_counts
            .iter()
            .map(|count| format!("{:.1}", *count as f32 / 4096.0 * 100.0))
            .collect();
        let hex = |colour: Option<(u8, u8, u8)>| {
            colour
                .map(|(red, green, blue)| format!("{red:02x}{green:02x}{blue:02x}"))
                .unwrap_or_else(|| "000000".to_string())
        };
        println!(
            "{id}|{title}|{cover}|{}|{}|{}|{neutral_percent:.1}|{dominant}|{dominant_percent:.1}|{}|{}|{}|{gap:.0}|{}|{}|{}",
            nari_core::palette::encode(&swatches),
            percent.join(","),
            hexes.join(","),
            hex(old),
            hex(hue_pick),
            hue_source,
            hex(gated),
            gated_source,
            coverage.join(","),
        );
    }
}

fn sector_hue(sector: usize) -> f32 {
    (sector as f32 * 30.0 - 15.0 + 360.0) % 360.0
}

/// The shorter way round the circle, in degrees.
fn hue_gap(first: f32, second: f32) -> f32 {
    let gap = (first - second).abs() % 360.0;
    gap.min(360.0 - gap)
}

/// A readable tone in a family whose swatches all missed it: the family's
/// average colour with the lightness and saturation pulled into a range an
/// accent may use.
fn family(sum: (u64, u64, u64), count: u32) -> (f32, f32, f32) {
    if count == 0 {
        return (0.0, 0.0, 0.5);
    }
    let colour = (
        (sum.0 / count as u64) as u8,
        (sum.1 / count as u64) as u8,
        (sum.2 / count as u64) as u8,
    );
    hsl(colour)
}

/// The family's average colour rendered at a lightness the theme can use.
fn tone(sum: (u64, u64, u64), count: u32, luma: f32) -> (u8, u8, u8) {
    let (hue, saturation, _) = family(sum, count);
    from_hsl(hue, saturation.clamp(0.45, 0.9), luma)
}

fn hsl((red, green, blue): (u8, u8, u8)) -> (f32, f32, f32) {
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

fn from_hsl(hue: f32, saturation: f32, luma: f32) -> (u8, u8, u8) {
    let chroma = (1.0 - (2.0 * luma - 1.0).abs()) * saturation;
    let x = chroma * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let (r, g, b) = match (hue / 60.0) as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = luma - chroma / 2.0;
    let to = |value: f32| ((value + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (to(r), to(g), to(b))
}
