// SPDX-License-Identifier: GPL-3.0-or-later

//! Writing metadata back to the audio file.
//!
//! A write never touches a file mpv currently has open: the payload is parked
//! in `pending_tag_writes` and applied when playback of that file ends.

use std::path::Path;

use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::tag::{Accessor, TagExt};
use nari_ipc::Song;
use rusqlite::params;

use crate::{db::now_secs, Database, Result};

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TagEdit {
    pub title: Option<String>,
    pub artists: Option<Vec<String>>,
    pub album: Option<String>,
    pub album_artists: Option<Vec<String>>,
    pub year: Option<i64>,
    pub track_number: Option<i64>,
    pub disk_number: Option<i64>,
    pub genres: Option<Vec<String>>,
}

impl TagEdit {
    pub fn is_empty(&self) -> bool {
        self == &TagEdit::default()
    }
}

fn join(values: &[String]) -> String {
    values
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}

/// Applies the edit to the file on disk. The caller updates the database after
/// this succeeds, so the two never disagree.
pub fn write_file_tags(path: &Path, edit: &TagEdit) -> Result<()> {
    let mut tagged = lofty::read_from_path(path)?;
    let tag = match tagged.primary_tag_mut() {
        Some(tag) => tag,
        None => tagged
            .first_tag_mut()
            .ok_or_else(|| crate::NariError::Other("no writable tag in file".into()))?,
    };

    if let Some(title) = &edit.title {
        tag.set_title(title.clone());
    }
    if let Some(artists) = &edit.artists {
        tag.set_artist(join(artists));
    }
    if let Some(album) = &edit.album {
        tag.set_album(album.clone());
    }
    // Zero means "no value": the editor has no way to name a missing number,
    // so an emptied field arrives as 0 and has to remove the frame instead of
    // writing a literal zero into the file.
    if let Some(year) = edit.year {
        if year <= 0 {
            tag.remove_year();
        } else {
            tag.set_year(year.clamp(0, u16::MAX as i64) as u32);
        }
    }
    if let Some(track) = edit.track_number {
        if track <= 0 {
            tag.remove_track();
        } else {
            tag.set_track(track.clamp(0, u32::MAX as i64) as u32);
        }
    }
    if let Some(disk) = edit.disk_number {
        if disk <= 0 {
            tag.remove_disk();
        } else {
            tag.set_disk(disk.clamp(0, u32::MAX as i64) as u32);
        }
    }
    if let Some(genres) = &edit.genres {
        tag.set_genre(join(genres));
    }

    // Album artist lives in a format specific frame, and the key differs per
    // container, so it is written through the generic item interface.
    if let Some(album_artists) = &edit.album_artists {
        let value = join(album_artists);
        tag.remove_key(&lofty::tag::ItemKey::AlbumArtist);
        if !value.is_empty() {
            tag.insert_text(lofty::tag::ItemKey::AlbumArtist, value);
        }
    }

    tag.save_to_path(path, WriteOptions::default())?;
    Ok(())
}

/// Stores the edit for later, for a file that is playing right now.
pub fn queue_write(db: &Database, song_id: i64, edit: &TagEdit) -> Result<()> {
    db.conn.execute(
        "INSERT INTO pending_tag_writes (song_id, payload, created_at) VALUES (?1, ?2, ?3)",
        params![song_id, serde_json::to_string(edit)?, now_secs()],
    )?;
    Ok(())
}

/// Applies every parked edit for one song and clears them.
pub fn flush_pending(db: &Database, song: &Song) -> Result<()> {
    let payloads: Vec<(i64, String)> = {
        let mut statement = db
            .conn
            .prepare("SELECT id, payload FROM pending_tag_writes WHERE song_id = ?1")?;
        let rows = statement.query_map([song.id], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    for (row_id, payload) in payloads {
        let edit: TagEdit = serde_json::from_str(&payload)?;
        write_file_tags(Path::new(&song.path), &edit)?;
        db.conn
            .execute("DELETE FROM pending_tag_writes WHERE id = ?1", [row_id])?;
    }
    Ok(())
}

pub fn has_pending(db: &Database, song_id: i64) -> Result<bool> {
    let count: i64 = db.conn.query_row(
        "SELECT count(*) FROM pending_tag_writes WHERE song_id = ?1",
        [song_id],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_edit_is_detected() {
        assert!(TagEdit::default().is_empty());
    }

    #[test]
    fn join_skips_blanks() {
        assert_eq!(join(&["A".into(), " ".into(), "B".into()]), "A; B");
    }
}
