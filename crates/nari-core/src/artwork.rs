// SPDX-License-Identifier: GPL-3.0-or-later

//! Cover artwork: extracting a picture from a file or a folder, and storing it
//! once in the cache no matter how many songs share it.

use std::path::Path;

/// FNV-1a, used to name a cover file after its bytes so the same artwork is
/// stored once no matter how many songs or albums carry it.
pub fn fnv_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// The most saturated color of an image, skipping the flat black and white
/// pixels that would make a theme accent invisible.
pub fn dominant_hex(image: &image::DynamicImage) -> String {
    let small = image
        .resize_exact(32, 32, image::imageops::FilterType::Triangle)
        .to_rgb8();
    let mut best = (0.0f32, (255u8, 140u8, 60u8));
    for pixel in small.pixels() {
        let [red, green, blue] = pixel.0;
        let max = red.max(green).max(blue) as f32;
        let min = red.min(green).min(blue) as f32;
        let saturation = if max > 0.0 { (max - min) / max } else { 0.0 };
        let score = saturation * (max / 255.0);
        if score > best.0 {
            best = (score, (red, green, blue));
        }
    }
    format!("#{:02x}{:02x}{:02x}", best.1 .0, best.1 .1, best.1 .2)
}

/// A stored cover: where it lives, the accent the theme should use, and the
/// six swatches it was cut from, already encoded for the database.
pub struct Cover {
    pub path: String,
    pub accent: String,
    pub palette: String,
    /// Median luma, neutral share and per-slot coverage, encoded for storage.
    pub meta: String,
}

/// Decodes, shrinks and stores a cover, returning its path and accent color.
/// A file that already exists is reused, which is what keeps identical album
/// art from being stored once per song.
///
/// The cache name carries a version: `cover-` files written before the change
/// from `resize_exact` (which distorted non-square art) are left unreferenced
/// and swept by the scan instead of being served again.
pub fn save_cover_bytes(bytes: &[u8]) -> Option<Cover> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let thumb = decoded.resize_to_fill(320, 320, image::imageops::FilterType::Lanczos3);
    let analysis = crate::palette::analyse(&thumb);
    let swatches = analysis.swatches;
    // Nora's accent is the light vibrant tone in the dark theme; the theme
    // picks the matching tone for light mode from the same text.
    let accent = swatches[crate::palette::LIGHT_VIBRANT]
        .or(swatches[crate::palette::VIBRANT])
        .or(swatches[crate::palette::MUTED])
        .map(|(red, green, blue)| format!("#{red:02x}{green:02x}{blue:02x}"))
        .unwrap_or_else(|| dominant_hex(&thumb));
    crate::paths::ensure_dirs().ok()?;
    let path = crate::paths::cover_cache_dir().join(format!("cover2-{}.jpg", fnv_hex(bytes)));
    if !path.exists() {
        thumb.save(&path).ok()?;
    }
    Some(Cover {
        path: path.to_string_lossy().to_string(),
        accent,
        palette: crate::palette::encode(&swatches),
        meta: crate::palette::encode_meta(&analysis.meta),
    })
}

/// Gives songs whose cover was stored before the six swatches existed their
/// palette, and songs stored before the rule existed their measured median,
/// neutral share and coverage. Decoding a cached 320 px JPEG costs a couple of
/// milliseconds, so this belongs in a background job, not in the scan itself.
pub fn backfill_palettes(db: &crate::Database, limit: i64) -> crate::Result<usize> {
    let rows: Vec<(i64, String)> = {
        let mut statement = db.conn.prepare(
            "SELECT id, cover_path FROM songs
             WHERE (palette IS NULL OR palette_meta IS NULL) AND cover_path IS NOT NULL
             ORDER BY id LIMIT ?1",
        )?;
        let rows = statement.query_map([limit], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let mut done = 0;
    // One transaction for the batch: a per-row commit pays a WAL fsync each
    // time, which is most of the cost on this disk.
    let transaction = db.conn.unchecked_transaction()?;
    for (id, path) in rows {
        let Ok(image) = image::open(&path) else {
            // A cover file the cache swept: leave the row alone rather than
            // marking it done with nothing to show.
            continue;
        };
        let analysis = crate::palette::analyse(&image);
        let swatches = analysis.swatches;
        let accent = swatches[crate::palette::LIGHT_VIBRANT]
            .or(swatches[crate::palette::VIBRANT])
            .or(swatches[crate::palette::MUTED])
            .map(|(red, green, blue)| format!("#{red:02x}{green:02x}{blue:02x}"));
        transaction.execute(
            "UPDATE songs SET palette = ?1, accent = COALESCE(?2, accent), palette_meta = ?3
             WHERE id = ?4",
            rusqlite::params![
                crate::palette::encode(&swatches),
                accent,
                crate::palette::encode_meta(&analysis.meta),
                id
            ],
        )?;
        done += 1;
    }
    transaction.commit()?;
    Ok(done)
}

/// A `cover.jpg`-style image next to the audio, or in the album folder when
/// the tracks sit in `Disc 1` subfolders.
pub fn folder_picture(audio: &Path) -> Option<Vec<u8>> {
    const NAMES: [&str; 8] = [
        "cover.jpg",
        "cover.jpeg",
        "folder.jpg",
        "folder.jpeg",
        "front.jpg",
        "album.jpg",
        "albumart.jpg",
        "cover.png",
    ];

    let dir = audio.parent()?;
    let mut candidates = vec![dir.to_path_buf()];
    let is_disc = dir
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| {
            let lower = name.to_ascii_lowercase();
            lower.starts_with("disc") || lower.starts_with("cd") || lower.contains("disk")
        })
        .unwrap_or(false);
    if is_disc {
        if let Some(parent) = dir.parent() {
            candidates.push(parent.to_path_buf());
        }
    }

    for folder in candidates {
        for name in NAMES {
            let path = folder.join(name);
            if path.is_file() {
                return std::fs::read(path).ok();
            }
        }
    }
    None
}
