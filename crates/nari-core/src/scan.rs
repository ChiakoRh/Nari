// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::Path;

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::Accessor;
use rusqlite::params;

use crate::{db::now_secs, Database, Result};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ScanSummary {
    pub added: u64,
    pub updated: u64,
    pub unchanged: u64,
    pub removed: u64,
}

/// Split on separators that are surrounded by spaces. `AC/DC` and `A&B` stay
/// intact, while `Artist A, Artist B` becomes two artists.
pub fn split_artists(raw: &str) -> Vec<String> {
    let mut parts = vec![raw.trim().to_string()];
    for separator in [" feat. ", " ft. ", " & ", " ; ", " / ", ", "] {
        parts = parts
            .into_iter()
            .flat_map(|part| {
                part.split(separator)
                    .map(|piece| piece.trim().to_string())
                    .filter(|piece| !piece.is_empty())
                    .collect::<Vec<_>>()
            })
            .collect();
    }
    parts.sort();
    parts.dedup();
    parts
}

/// `Album (CD1)` and `Album [Disc 2]` should land in one album. Only a
/// trailing parenthesised marker is removed, so real titles keep their text.
pub fn normalize_album_title(raw: &str) -> String {
    let title = raw.trim();
    let lower = title.to_ascii_lowercase();

    for marker in ["(cd", "(disc", "(disk", "[cd", "[disc", "[disk"] {
        if let Some(index) = lower.rfind(marker) {
            let tail = &title[index..];
            if tail.ends_with(')') || tail.ends_with(']') {
                let inner = tail.trim_matches(|c| matches!(c, '(' | ')' | '[' | ']'));
                if inner.chars().any(|c| c.is_ascii_digit()) {
                    return title[..index].trim().to_string();
                }
            }
        }
    }
    title.to_string()
}

fn dominant_hex(image: &image::DynamicImage) -> String {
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

fn save_cover(song_id: i64, tag: Option<&lofty::tag::Tag>) -> Option<(String, String)> {
    let picture = tag?.pictures().first()?;
    let decoded = image::load_from_memory(picture.data()).ok()?;
    let thumb = decoded.resize_exact(320, 320, image::imageops::FilterType::Lanczos3);
    let accent = dominant_hex(&thumb);
    crate::paths::ensure_dirs().ok()?;
    let path = crate::paths::cover_cache_dir().join(format!("{song_id}.jpg"));
    thumb.save(&path).ok()?;
    Some((path.to_string_lossy().to_string(), accent))
}

fn ensure_folder(db: &Database, root: &Path) -> Result<i64> {
    let path = root.to_string_lossy().to_string();
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.clone());
    let now = now_secs();

    db.conn.execute(
        "INSERT INTO music_folders (path, name, created_at, updated_at, is_blacklisted_updated_at)
         VALUES (?1, ?2, ?3, ?3, ?3) ON CONFLICT(path) DO NOTHING",
        params![path, name, now],
    )?;

    Ok(db.conn.query_row(
        "SELECT id FROM music_folders WHERE path = ?1",
        [path],
        |row| row.get(0),
    )?)
}

fn ensure_named(db: &Database, table: &str, value: &str) -> Result<i64> {
    let now = now_secs();
    let ci = value.to_lowercase();
    let sql = format!(
        "INSERT INTO {table} (name, name_ci, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?3)
         ON CONFLICT(name) DO UPDATE SET updated_at = excluded.updated_at"
    );
    db.conn.execute(&sql, params![value, ci, now])?;
    Ok(db.conn.query_row(
        &format!("SELECT id FROM {table} WHERE name = ?1"),
        [value],
        |row| row.get(0),
    )?)
}

fn ensure_album(db: &Database, title: &str, year: Option<i64>) -> Result<i64> {
    let now = now_secs();
    let ci = title.to_lowercase();
    db.conn.execute(
        "INSERT INTO albums (title, title_ci, year, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4)
         ON CONFLICT(title_ci, year) DO UPDATE SET updated_at = excluded.updated_at",
        params![title, ci, year, now],
    )?;
    Ok(db.conn.query_row(
        "SELECT id FROM albums WHERE title_ci = ?1 AND year IS ?2",
        params![ci, year],
        |row| row.get(0),
    )?)
}

fn u32_to_i64(value: Option<u32>) -> Option<i64> {
    value.map(|v| v as i64)
}

fn scan_file(db: &Database, path: &Path, folder_id: i64, file_size: u64) -> Result<bool> {
    let path_string = path.to_string_lossy().to_string();
    let modified = std::fs::metadata(path)?
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let existing: Option<(i64, i64, i64)> = db
        .conn
        .query_row(
            "SELECT id, file_modified_at, file_size FROM songs WHERE path = ?1",
            [&path_string],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;

    if let Some((_, old_modified, old_size)) = existing {
        if old_modified == modified && old_size == file_size as i64 {
            return Ok(false);
        }
    }

    let tagged = match Probe::open(path).and_then(|probe| probe.read()) {
        Ok(file) => Some(file),
        Err(error) => {
            log::warn!("skipping tags for {}: {error}", path.display());
            None
        }
    };
    let tag = tagged.as_ref().and_then(|file| file.primary_tag());
    let properties = tagged.as_ref().map(|file| file.properties());

    let fallback_title = path
        .file_stem()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path_string.clone());

    let title = tag
        .and_then(|t| t.title())
        .map(|value| value.into_owned())
        .unwrap_or(fallback_title);
    let artist_raw = tag
        .and_then(|t| t.artist())
        .map(|value| value.into_owned())
        .unwrap_or_else(|| "Unknown Artist".to_string());
    let artists = split_artists(&artist_raw);
    let album_title = tag
        .and_then(|t| t.album())
        .filter(|value| !value.is_empty())
        .map(|value| normalize_album_title(&value));
    let year = tag.and_then(|t| t.year()).map(i64::from);
    let track_number = tag.and_then(|t| t.track()).map(i64::from);
    let disk_number = tag.and_then(|t| t.disk()).map(i64::from);
    let genre_raw = tag
        .and_then(|t| t.genre())
        .map(|value| value.into_owned())
        .unwrap_or_default();
    let genres: Vec<String> = genre_raw
        .split(';')
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect();

    let duration = properties
        .map(|props| props.duration().as_secs_f64())
        .unwrap_or(0.0);
    let sample_rate = u32_to_i64(properties.and_then(|props| props.sample_rate()));
    let bit_rate = u32_to_i64(
        properties
            .and_then(|props| props.audio_bitrate())
            .or_else(|| properties.and_then(|props| props.overall_bitrate())),
    );
    let channels = properties.and_then(|props| props.channels()).map(i64::from);
    let created = std::fs::metadata(path)?
        .created()?
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(modified);
    let now = now_secs();

    let song_id = if let Some((id, _, _)) = existing {
        db.conn.execute(
            "UPDATE songs SET title = ?1, title_ci = ?2, duration = ?3, sample_rate = ?4,
             bit_rate = ?5, no_of_channels = ?6, year = ?7, disk_number = ?8,
             track_number = ?9, folder_id = ?10, file_created_at = ?11,
             file_modified_at = ?12, file_size = ?13, updated_at = ?14 WHERE id = ?15",
            params![
                title,
                title.to_lowercase(),
                duration,
                sample_rate,
                bit_rate,
                channels,
                year,
                disk_number,
                track_number,
                folder_id,
                created,
                modified,
                file_size as i64,
                now,
                id
            ],
        )?;
        db.conn
            .execute("DELETE FROM artists_songs WHERE song_id = ?1", [id])?;
        db.conn
            .execute("DELETE FROM genres_songs WHERE song_id = ?1", [id])?;
        db.conn
            .execute("DELETE FROM album_songs WHERE song_id = ?1", [id])?;
        id
    } else {
        db.conn.execute(
            "INSERT INTO songs (path, title, title_ci, duration, sample_rate, bit_rate,
             no_of_channels, year, disk_number, track_number, folder_id, file_created_at,
             file_modified_at, file_size, is_blacklisted_updated_at, is_favorite_updated_at,
             created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15, ?15, ?15)",
            params![
                path_string, title, title.to_lowercase(), duration, sample_rate, bit_rate,
                channels, year, disk_number, track_number, folder_id, created, modified,
                file_size as i64, now
            ],
        )?;
        db.conn.last_insert_rowid()
    };

    if let Some((cover, accent)) = save_cover(song_id, tag) {
        db.conn.execute(
            "UPDATE songs SET cover_path = ?1, accent = ?2 WHERE id = ?3",
            params![cover, accent, song_id],
        )?;
    }

    for name in &artists {
        let artist_id = ensure_named(db, "artists", name)?;
        db.conn.execute(
            "INSERT OR IGNORE INTO artists_songs (artist_id, song_id, created_at) VALUES (?1, ?2, ?3)",
            params![artist_id, song_id, now],
        )?;
    }
    for name in &genres {
        let genre_id = ensure_named(db, "genres", name)?;
        db.conn.execute(
            "INSERT OR IGNORE INTO genres_songs (genre_id, song_id, created_at) VALUES (?1, ?2, ?3)",
            params![genre_id, song_id, now],
        )?;
    }
    if let Some(album_title) = album_title {
        let album_id = ensure_album(db, &album_title, year)?;
        db.conn.execute(
            "INSERT OR IGNORE INTO album_songs (album_id, song_id, created_at) VALUES (?1, ?2, ?3)",
            params![album_id, song_id, now],
        )?;
    }

    Ok(true)
}

use rusqlite::OptionalExtension;

pub fn scan_folder(db: &Database, root: &Path, extensions: &[&str]) -> Result<ScanSummary> {
    let folder_id = ensure_folder(db, root)?;
    let mut summary = ScanSummary::default();

    for entry in walkdir::WalkDir::new(root).follow_links(false) {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !extensions.iter().any(|known| *known == extension) {
            continue;
        }
        let file_size = entry.metadata()?.len();
        if scan_file(db, path, folder_id, file_size)? {
            summary.updated += 1;
        } else {
            summary.unchanged += 1;
        }
    }

    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_artists_keeps_names_with_separators_inside() {
        assert_eq!(split_artists("AC/DC & A&B"), vec!["A&B", "AC/DC"]);
    }

    #[test]
    fn split_artists_splits_a_comma_list() {
        assert_eq!(
            split_artists("Artist A, Artist B"),
            vec!["Artist A", "Artist B"]
        );
    }

    #[test]
    fn album_disc_markers_are_removed() {
        assert_eq!(normalize_album_title("Album (CD1)"), "Album");
        assert_eq!(normalize_album_title("Album [Disc 2]"), "Album");
        assert_eq!(normalize_album_title("CD1"), "CD1");
    }

    #[test]
    fn empty_folder_gives_zero_summary() {
        let dir = std::env::temp_dir().join(format!("nari-scan-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Database::open_at(&dir.join("test.db")).unwrap();
        let summary = scan_folder(&db, &dir, &["flac"]).unwrap();
        assert_eq!(summary, ScanSummary::default());
    }
}
