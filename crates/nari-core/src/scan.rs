// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::Path;

use lofty::config::ParseOptions;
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

/// Byte offset of `marker` in `text`, matched without regard to case. The
/// offsets come from `text` itself, so a character whose lowercase form has a
/// different byte length (`İ`, `ẞ`) cannot land a slice in the middle.
fn find_marker(text: &str, marker: &str) -> Vec<usize> {
    let hay: Vec<(usize, char)> = text.char_indices().collect();
    let needle: Vec<char> = marker.chars().collect();
    let mut hits = Vec::new();
    if needle.is_empty() || hay.len() < needle.len() {
        return hits;
    }
    for start in 0..=hay.len() - needle.len() {
        let matches = needle.iter().enumerate().all(|(step, wanted)| {
            let lower: Vec<char> = hay[start + step].1.to_lowercase().collect();
            lower.len() == 1 && lower[0] == *wanted
        });
        if matches {
            hits.push(hay[start].0);
        }
    }
    hits
}
/// The artist named in a title like `Song feat. Someone` or
/// `Song (ft. Someone)`. The marker has to stand as its own word, so `Defeat`
/// stays part of the title.
pub fn featuring_artist(title: &str) -> Option<String> {
    for marker in ["featuring", "feat.", "ft."] {
        for at in find_marker(title, marker) {
            let before = title[..at].chars().next_back();
            let word_start = matches!(before, None | Some(' ' | '(' | '[' | '-'));
            if !word_start {
                continue;
            }
            let rest = title[at + marker.len()..].trim();
            // Trailers are common in Japanese titles: "feat. A／B", so the
            // fullwidth slash ends the name just like " - " does.
            let rest = rest
                .trim_end_matches([')', ']', '}'])
                .trim_end_matches(['.', ',', ';'])
                .split(" - ")
                .next()
                .unwrap_or(rest)
                .split('／')
                .next()
                .unwrap_or(rest)
                .split(" / ")
                .next()
                .unwrap_or(rest)
                .trim();
            if !rest.is_empty() {
                return Some(rest.to_string());
            }
        }
    }
    None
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

fn save_cover(tag: Option<&lofty::tag::Tag>, audio: &Path) -> Option<crate::artwork::Cover> {
    let data = tag
        .and_then(|tag| tag.pictures().first())
        .map(|picture| picture.data().to_vec())
        .or_else(|| crate::artwork::folder_picture(audio))?;
    crate::artwork::save_cover_bytes(&data)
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

/// Opens the file, detects the real container from its header and reads it.
fn read_probe(
    path: &Path,
    options: ParseOptions,
) -> std::result::Result<lofty::file::TaggedFile, String> {
    let probe = Probe::open(path).map_err(|error| error.to_string())?;
    let probe = probe.guess_file_type().map_err(|error| error.to_string())?;
    probe
        .options(options)
        .read()
        .map_err(|error| error.to_string())
}

/// Re-reads one file, for the "Reparse song" action after an external tag edit.
pub fn rescan_file(db: &Database, path: &Path) -> Result<bool> {
    let folder_id = match db.conn.query_row(
        "SELECT folder_id FROM songs WHERE path = ?1",
        [path.to_string_lossy().to_string()],
        |row| row.get::<_, Option<i64>>(0),
    ) {
        Ok(Some(folder_id)) => folder_id,
        _ => return Ok(false),
    };
    let file_size = std::fs::metadata(path)?.len();
    scan_file(db, path, folder_id, file_size, true)
}

/// Bumped whenever parsing or tag extraction changes meaning, so an existing
/// library is re-read instead of keeping rows from an older parser.
const PARSE_VERSION: i64 = 6;

fn scan_file(
    db: &Database,
    path: &Path,
    folder_id: i64,
    file_size: u64,
    force: bool,
) -> Result<bool> {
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
        if !force && old_modified == modified && old_size == file_size as i64 {
            return Ok(false);
        }
    }

    // Some rips carry the wrong extension (an m4a named `.mp3`), so the format
    // comes from the file header, not the name.
    let options = ParseOptions::new().max_junk_bytes(256 * 1024);
    let tagged = match read_probe(path, options) {
        Ok(file) => Some(file),
        Err(error) => {
            log::warn!("skipping tags for {}: {error}", path.display());
            // A broken tag must not cost us the duration, so read the audio
            // properties alone; the filename supplies artist and title.
            read_probe(
                path,
                ParseOptions::new()
                    .read_tags(false)
                    .max_junk_bytes(256 * 1024),
            )
            .ok()
        }
    };
    let tag = tagged.as_ref().and_then(|file| file.primary_tag());
    let properties = tagged.as_ref().map(|file| file.properties());

    let fallback_title = path
        .file_stem()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path_string.clone());
    // Lofty rejects a few damaged ID3 tags that ffmpeg still plays. Those files
    // stay in the library, so recover what the filename usually carries.
    let (file_artist, file_title) = split_filename(&fallback_title);

    let title = tag
        .and_then(|t| t.title())
        .map(|value| value.into_owned())
        .unwrap_or(file_title);
    let artist_raw = tag
        .and_then(|t| t.artist())
        .map(|value| value.into_owned())
        .or(file_artist)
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
        .filter(|seconds| *seconds > 0.0)
        .or_else(|| matroska_duration(path))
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

    match save_cover(tag, path) {
        Some(cover) => {
            db.conn.execute(
                "UPDATE songs SET cover_path = ?1, accent = ?2, palette = ?3, palette_meta = ?4
                 WHERE id = ?5",
                params![cover.path, cover.accent, cover.palette, cover.meta, song_id],
            )?;
        }
        None => {
            // The artwork was removed from the file. Leaving the old row
            // behind kept showing a cover the file no longer has, and the
            // palette built from it.
            db.conn.execute(
                "UPDATE songs SET cover_path = NULL, accent = NULL, palette = NULL,
                 palette_meta = NULL WHERE id = ?1 AND cover_path IS NOT NULL",
                [song_id],
            )?;
        }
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
        // Album pages and tiles show the artist line; without this link the
        // name is always blank even though the song has an artist.
        for name in &artists {
            let artist_id = ensure_named(db, "artists", name)?;
            db.conn.execute(
                "INSERT OR IGNORE INTO albums_artists (album_id, artist_id) VALUES (?1, ?2)",
                params![album_id, artist_id],
            )?;
        }
    }

    Ok(true)
}

use rusqlite::OptionalExtension;

/// Lofty has no Matroska reader, and a few libraries do hold `.mka`/`.webm`
/// audio, so the Segment Info duration is read straight from the EBML tree.
fn matroska_duration(path: &Path) -> Option<f64> {
    use std::io::{Read, Seek, SeekFrom};

    const SEGMENT: u32 = 0x1853_8067;
    const INFO: u32 = 0x1549_a966;
    const DURATION: u32 = 0x4489;

    fn read_id(reader: &mut std::io::BufReader<std::fs::File>) -> Option<u32> {
        let mut first = [0u8; 1];
        reader.read_exact(&mut first).ok()?;
        let length = first[0].leading_zeros() as usize + 1;
        if length > 4 {
            return None;
        }
        let mut id = first[0] as u32;
        for _ in 1..length {
            let mut byte = [0u8; 1];
            reader.read_exact(&mut byte).ok()?;
            id = (id << 8) | byte[0] as u32;
        }
        Some(id)
    }

    fn read_size(reader: &mut std::io::BufReader<std::fs::File>) -> Option<u64> {
        let mut first = [0u8; 1];
        reader.read_exact(&mut first).ok()?;
        let length = first[0].leading_zeros() as usize + 1;
        if length > 8 {
            return None;
        }
        let mask = if length == 8 { 0 } else { 0xffu8 >> length };
        let mut size = (first[0] & mask) as u64;
        for _ in 1..length {
            let mut byte = [0u8; 1];
            reader.read_exact(&mut byte).ok()?;
            size = (size << 8) | byte[0] as u64;
        }
        // All bits set means "unknown size", which a media segment may use.
        (size != (1u64 << (7 * length)) - 1).then_some(size)
    }

    let file = std::fs::File::open(path).ok()?;
    let mut reader = std::io::BufReader::new(file);

    // Walk the top level until the Segment, then until the Info element.
    for _ in 0..8 {
        let id = read_id(&mut reader)?;
        let size = read_size(&mut reader)?;
        if id == SEGMENT {
            break;
        }
        reader.seek(SeekFrom::Current(size as i64)).ok()?;
    }

    let segment_end = reader.stream_position().ok()? + 64 * 1024 * 1024;
    loop {
        let position = reader.stream_position().ok()?;
        if position > segment_end {
            return None;
        }
        let id = read_id(&mut reader)?;
        let size = read_size(&mut reader)?;
        if id == INFO {
            let info_end = reader.stream_position().ok()? + size;
            while reader.stream_position().ok()? < info_end {
                let inner = read_id(&mut reader)?;
                let inner_size = read_size(&mut reader)?;
                if inner == DURATION {
                    let mut raw = vec![0u8; inner_size as usize];
                    reader.read_exact(&mut raw).ok()?;
                    let seconds = match raw.len() {
                        4 => f32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]) as f64,
                        8 => f64::from_be_bytes([
                            raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7],
                        ]),
                        _ => return None,
                    };
                    // Matroska stores nanoseconds in a timecode scale that is
                    // 1 ms by default; both forms cover the common files.
                    return Some(if seconds > 10_000.0 {
                        seconds / 1000.0
                    } else {
                        seconds
                    });
                }
                reader.seek(SeekFrom::Current(inner_size as i64)).ok()?;
            }
            return None;
        }
        reader.seek(SeekFrom::Current(size as i64)).ok()?;
    }
}

pub fn scan_folder(db: &Database, root: &Path, extensions: &[&str]) -> Result<ScanSummary> {
    let folder_id = ensure_folder(db, root)?;
    // An ignored folder stays out of the library until it is included again.
    let blacklisted: i64 = db.conn.query_row(
        "SELECT is_blacklisted FROM music_folders WHERE id = ?1",
        params![folder_id],
        |row| row.get(0),
    )?;
    if blacklisted != 0 {
        return Ok(ScanSummary::default());
    }
    let mut summary = ScanSummary::default();
    // Compared once per file when the deleted rows are swept, so a set keeps a
    // large folder linear instead of quadratic.
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    // A library written by an older parser must be read again, even though
    // the files themselves did not change.
    let version: i64 = db
        .conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let stale = version < PARSE_VERSION;
    // Repair references before reading files so a forced re-read can fill them.
    let repair = sync_cover_cache(db)?;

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
        seen.insert(path.to_string_lossy().to_string());
        // A song whose artwork file vanished must be read again even when the
        // audio itself is unchanged, or the cover stays missing for good.
        let force = stale || repair.iter().any(|known| Path::new(known) == path);
        if scan_file(db, path, folder_id, file_size, force)? {
            summary.updated += 1;
        } else {
            summary.unchanged += 1;
        }
    }

    // Deleted or renamed files keep their rows until a scan notices they are
    // gone; otherwise they linger as playable-but-missing entries.
    let known: Vec<String> = {
        let mut statement = db
            .conn
            .prepare("SELECT path FROM songs WHERE folder_id = ?1")?;
        let rows = statement.query_map(params![folder_id], |row| row.get(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for path in known {
        if !seen.contains(&path) {
            db.conn
                .execute("DELETE FROM songs WHERE path = ?1", params![path])?;
            summary.removed += 1;
        }
    }

    prune_orphans(db)?;
    let _ = sync_cover_cache(db)?;
    if stale {
        db.conn
            .execute_batch(&format!("PRAGMA user_version = {PARSE_VERSION}"))?;
    }

    Ok(summary)
}

/// Artists, albums and genres that lost their last song. Without this a
/// re-parse leaves the old misspelled names in every picker.
pub(crate) fn prune_orphans(db: &Database) -> Result<()> {
    db.conn.execute(
        "DELETE FROM albums_artists WHERE album_id NOT IN (SELECT album_id FROM album_songs)",
        [],
    )?;
    db.conn.execute(
        "DELETE FROM albums WHERE id NOT IN (SELECT album_id FROM album_songs)",
        [],
    )?;
    db.conn.execute(
        "DELETE FROM artists WHERE id NOT IN (SELECT artist_id FROM artists_songs)
         AND id NOT IN (SELECT artist_id FROM albums_artists) AND is_favorite = 0",
        [],
    )?;
    db.conn.execute(
        "DELETE FROM genres WHERE id NOT IN (SELECT genre_id FROM genres_songs)",
        [],
    )?;
    Ok(())
}

/// Keeps the cover cache consistent with the database.
///
/// A referenced file that disappeared (cache cleared by hand, disk cleanup)
/// is unlinked and its song path returned, so the scan can extract the art
/// again from the audio file instead of leaving a permanent hole. Unreferenced
/// files are removed only when they are older than ten minutes, so a file just
/// written by a concurrent scan is never deleted.
fn sync_cover_cache(db: &Database) -> Result<Vec<String>> {
    let mut referenced: Vec<String> = Vec::new();
    let mut reparse: Vec<String> = Vec::new();
    let covers: Vec<(String, String)> = {
        let mut statement = db
            .conn
            .prepare("SELECT path, cover_path FROM songs WHERE cover_path IS NOT NULL")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (song_path, cover_path) in covers {
        if Path::new(&cover_path).exists() {
            referenced.push(cover_path);
        } else {
            db.conn.execute(
                "UPDATE songs SET cover_path = NULL WHERE cover_path = ?1",
                [&cover_path],
            )?;
            reparse.push(song_path);
        }
    }
    let images: Vec<String> = {
        let mut statement = db
            .conn
            .prepare("SELECT image_path FROM artists WHERE image_path IS NOT NULL")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for image_path in images {
        if Path::new(&image_path).exists() {
            referenced.push(image_path);
        } else {
            db.conn.execute(
                "UPDATE artists SET image_path = NULL WHERE image_path = ?1",
                [&image_path],
            )?;
        }
    }

    let keep: Vec<String> = referenced
        .iter()
        .filter_map(|path| Path::new(path).file_name())
        .map(|name| name.to_string_lossy().to_string())
        .collect();

    let Ok(entries) = std::fs::read_dir(crate::paths::cover_cache_dir()) else {
        return Ok(reparse);
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let is_cover = name.starts_with("cover-")
            || name
                .trim_end_matches(".jpg")
                .chars()
                .all(|c| c.is_ascii_digit());
        if !is_cover || keep.contains(&name) {
            continue;
        }
        let fresh = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .map(|age| age.as_secs() < 600)
            .unwrap_or(false);
        if !fresh {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    Ok(reparse)
}

/// Best-effort artist and title from a file name, for files whose tags cannot
/// be read. Covers `25 - Artist - Title`, `Artist - Title`, `Artist   Title`
/// and a trailing bitrate bracket.
fn split_filename(stem: &str) -> (Option<String>, String) {
    let mut name = stem.trim();

    if name.ends_with(')') || name.ends_with(']') {
        let open = name.rfind(['(', '[']).filter(|index| {
            name[*index + 1..name.len() - 1]
                .chars()
                .all(|c| c.is_ascii_digit())
        });
        if let Some(index) = open {
            name = name[..index].trim_end();
        }
    }

    // `1_4 - Title - Artist` and `03 - Artist - Title` are both common and
    // indistinguishable, so this stays a best effort: drop a leading track
    // marker, then take the first field as the artist.
    let mut parts: Vec<&str> = name.split(" - ").collect();
    if parts.len() >= 2
        && parts[0]
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
    {
        parts.remove(0);
    }

    match parts.len() {
        0 => (None, String::new()),
        1 => split_on_wide_gap(parts[0]),
        _ => (
            Some(parts[0].trim().to_string()),
            parts[1..].join(" - ").trim().to_string(),
        ),
    }
}

/// `Artist   Title` uses a wide gap as the separator in some libraries.
fn split_on_wide_gap(name: &str) -> (Option<String>, String) {
    if let Some(index) = name.find("  ") {
        let artist = name[..index].trim();
        let title = name[index..].trim();
        if !artist.is_empty() && !title.is_empty() {
            return (Some(artist.to_string()), title.to_string());
        }
    }
    (None, name.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_featuring_artist_is_found_in_the_title() {
        assert_eq!(
            featuring_artist("Cry Baby (feat. Someone)").as_deref(),
            Some("Someone")
        );
        assert_eq!(
            featuring_artist("Song ft. Another - Live").as_deref(),
            Some("Another")
        );
        assert_eq!(
            featuring_artist("可愛くてごめん feat. ちゅーたん（CV：早見沙織）／HoneyWorks")
                .as_deref(),
            Some("ちゅーたん（CV：早見沙織）")
        );
        assert_eq!(featuring_artist("Defeat"), None);
        // A character whose lowercase form is longer used to shift every
        // offset after it; the search works on the original bytes now.
        assert_eq!(
            featuring_artist("İstanbul feat. Someone").as_deref(),
            Some("Someone")
        );
    }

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
    fn filenames_split_into_artist_and_title() {
        assert_eq!(
            split_filename("03 - Hoshimachi Suisei - Michizure"),
            (
                Some("Hoshimachi Suisei".to_string()),
                "Michizure".to_string()
            )
        );
        assert_eq!(
            split_filename("1_4 - Crime And Punishment - Ado (320)"),
            (Some("Crime And Punishment".to_string()), "Ado".to_string())
        );
        assert_eq!(
            split_filename("Usseewa   Ado"),
            (Some("Usseewa".to_string()), "Ado".to_string())
        );
        assert_eq!(
            split_filename("e337e3bb641f"),
            (None, "e337e3bb641f".to_string())
        );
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
