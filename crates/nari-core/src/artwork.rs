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

/// Decodes, shrinks and stores a cover, returning its path and accent color.
/// A file that already exists is reused, which is what keeps identical album
/// art from being stored once per song.
///
/// The cache name carries a version: `cover-` files written before the change
/// from `resize_exact` (which distorted non-square art) are left unreferenced
/// and swept by the scan instead of being served again.
pub fn save_cover_bytes(bytes: &[u8]) -> Option<(String, String)> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let thumb = decoded.resize_to_fill(320, 320, image::imageops::FilterType::Lanczos3);
    let accent = dominant_hex(&thumb);
    crate::paths::ensure_dirs().ok()?;
    let path = crate::paths::cover_cache_dir().join(format!("cover2-{}.jpg", fnv_hex(bytes)));
    if !path.exists() {
        thumb.save(&path).ok()?;
    }
    Some((path.to_string_lossy().to_string(), accent))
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
