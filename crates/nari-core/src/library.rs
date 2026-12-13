// SPDX-License-Identifier: GPL-3.0-or-later

//! Cross-type search, counts for the About page and the storage report.

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::{queries, Database, Result};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryStats {
    pub songs: i64,
    pub artists: i64,
    pub albums: i64,
    pub genres: i64,
    pub playlists: i64,
    pub folders: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchResults {
    pub songs: Vec<nari_ipc::Song>,
    pub albums: Vec<nari_ipc::Album>,
    pub artists: Vec<nari_ipc::Artist>,
    pub playlists: Vec<nari_ipc::Playlist>,
    pub genres: Vec<nari_ipc::Genre>,
}

impl SearchResults {
    pub fn is_empty(&self) -> bool {
        self.songs.is_empty()
            && self.albums.is_empty()
            && self.artists.is_empty()
            && self.playlists.is_empty()
            && self.genres.is_empty()
    }
}

fn count(db: &Database, table: &str) -> Result<i64> {
    Ok(db
        .conn
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
            row.get(0)
        })?)
}

pub fn stats(db: &Database) -> Result<LibraryStats> {
    Ok(LibraryStats {
        songs: count(db, "songs")?,
        artists: count(db, "artists")?,
        albums: count(db, "albums")?,
        genres: count(db, "genres")?,
        playlists: count(db, "playlists")?,
        folders: count(db, "music_folders")?,
    })
}

/// The search page shows every type at once, so each list is filtered with the
/// same lowercased pattern and capped; a search is not a library dump.
pub fn search(db: &Database, query: &str, limit: i64) -> Result<SearchResults> {
    let pattern = format!("%{}%", query.trim().to_lowercase());
    if query.trim().is_empty() {
        return Ok(SearchResults::default());
    }

    Ok(SearchResults {
        songs: queries::search_songs(db, query)?
            .into_iter()
            .take(limit as usize)
            .collect(),
        albums: queries::all_albums(db)?
            .into_iter()
            .filter(|album| {
                album
                    .title
                    .to_lowercase()
                    .contains(&pattern[1..pattern.len() - 1])
            })
            .take(limit as usize)
            .collect(),
        artists: queries::all_artists(db)?
            .into_iter()
            .filter(|artist| {
                artist
                    .name
                    .to_lowercase()
                    .contains(&pattern[1..pattern.len() - 1])
            })
            .take(limit as usize)
            .collect(),
        playlists: queries::all_playlists(db)?
            .into_iter()
            .filter(|playlist| {
                playlist
                    .name
                    .to_lowercase()
                    .contains(&pattern[1..pattern.len() - 1])
            })
            .take(limit as usize)
            .collect(),
        genres: queries::all_genres(db)?
            .into_iter()
            .filter(|genre| {
                genre
                    .name
                    .to_lowercase()
                    .contains(&pattern[1..pattern.len() - 1])
            })
            .take(limit as usize)
            .collect(),
    })
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StorageMetrics {
    pub database_bytes: u64,
    pub cover_bytes: u64,
    pub log_bytes: u64,
    pub file_bytes: u64,
}

fn dir_bytes(path: std::path::PathBuf) -> u64 {
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

pub fn storage_metrics(db: &Database) -> Result<StorageMetrics> {
    let file_bytes: i64 =
        db.conn
            .query_row("SELECT COALESCE(sum(file_size), 0) FROM songs", [], |row| {
                row.get(0)
            })?;

    let database_bytes = std::fs::metadata(crate::paths::database_path())
        .map(|meta| meta.len())
        .unwrap_or(0);

    Ok(StorageMetrics {
        database_bytes,
        cover_bytes: dir_bytes(crate::paths::cover_cache_dir()),
        log_bytes: dir_bytes(crate::paths::logs_dir()),
        file_bytes: file_bytes.max(0) as u64,
    })
}

pub fn set_song_blacklisted(db: &Database, song_id: i64, value: bool) -> Result<()> {
    db.conn.execute(
        "UPDATE songs SET is_blacklisted = ?1, is_blacklisted_updated_at = ?2, updated_at = ?2
         WHERE id = ?3",
        params![i64::from(value), crate::db::now_secs(), song_id],
    )?;
    Ok(())
}

/// Marks a folder as ignored. Ignoring also takes its songs out of the
/// library, so they disappear from every list; the files stay on disk and
/// including the folder again rescans it. Returns how many songs left.
pub fn set_folder_blacklisted(db: &Database, folder_id: i64, value: bool) -> Result<usize> {
    let now = crate::db::now_secs();
    let transaction = db.conn.unchecked_transaction()?;
    transaction.execute(
        "UPDATE music_folders SET is_blacklisted = ?1, is_blacklisted_updated_at = ?2,
         updated_at = ?2 WHERE id = ?3",
        params![i64::from(value), now, folder_id],
    )?;
    let removed = if value {
        transaction.execute("DELETE FROM songs WHERE folder_id = ?1", params![folder_id])?
    } else {
        0
    };
    transaction.commit()?;
    if removed > 0 {
        // Deleting rows leaves artists, albums and genres with nothing behind
        // them; the scan prunes those after a rescan, so do it here too.
        crate::scan::prune_orphans(db)?;
    }
    Ok(removed)
}

/// Folds one artist into another: every song and album credit that named
/// `from` now names `into`, and the empty `from` row is dropped. Returns how
/// many songs were credited to the artist being folded in.
pub fn merge_artists(db: &Database, from: i64, into: i64) -> Result<usize> {
    if from == into {
        return Ok(0);
    }
    let now = crate::db::now_secs();
    let transaction = db.conn.unchecked_transaction()?;
    // The join tables are keyed by (artist, song) and (album, artist), so a
    // song already credited to both sides keeps one row instead of failing.
    transaction.execute(
        "INSERT OR IGNORE INTO artists_songs (artist_id, song_id, created_at)
         SELECT ?1, song_id, ?3 FROM artists_songs WHERE artist_id = ?2",
        params![into, from, now],
    )?;
    transaction.execute(
        "INSERT OR IGNORE INTO albums_artists (album_id, artist_id)
         SELECT album_id, ?1 FROM albums_artists WHERE artist_id = ?2",
        params![into, from],
    )?;
    let moved: i64 = transaction.query_row(
        "SELECT count(*) FROM artists_songs WHERE artist_id = ?1",
        params![from],
        |row| row.get(0),
    )?;
    transaction.execute("DELETE FROM artists WHERE id = ?1", params![from])?;
    transaction.commit()?;
    Ok(moved as usize)
}
/// Stores downloaded artwork as a song's cover. The image goes through the
/// same resizing cache the scanner uses, so the list and the player get the
/// accent colour too.
pub fn set_song_cover(db: &Database, song_id: i64, bytes: &[u8]) -> Result<()> {
    let cover = crate::artwork::save_cover_bytes(bytes)
        .ok_or_else(|| crate::NariError::Other("not a readable image".into()))?;
    db.conn.execute(
        "UPDATE songs SET cover_path = ?1, accent = ?2, palette = ?3, palette_meta = ?4,
             updated_at = ?5 WHERE id = ?6",
        params![
            cover.path,
            cover.accent,
            cover.palette,
            cover.meta,
            crate::db::now_secs(),
            song_id
        ],
    )?;
    Ok(())
}
/// Runs the scanner's separator rule over an existing artist name. A name that
/// holds more than one artist becomes those artists, each keeping a credit on
/// every song the old row had, and the old row is dropped. Returns the names
/// that were created; an empty list means the name did not split.
pub fn split_artist(db: &Database, artist_id: i64) -> Result<Vec<String>> {
    let name: String = db
        .conn
        .query_row(
            "SELECT name FROM artists WHERE id = ?1",
            params![artist_id],
            |row| row.get(0),
        )
        .unwrap_or_default();
    let parts = crate::scan::split_artists(&name);
    if parts.len() < 2 || name.is_empty() {
        return Ok(Vec::new());
    }
    let now = crate::db::now_secs();
    let transaction = db.conn.unchecked_transaction()?;
    let mut created = Vec::new();
    for part in &parts {
        // The old row already owns the credits, so a part equal to the whole
        // name would be a no-op; the split only runs when there are two.
        transaction.execute(
            "INSERT OR IGNORE INTO artists (name, name_ci, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?3)",
            params![part, part.to_lowercase(), now],
        )?;
        let id: i64 = transaction.query_row(
            "SELECT id FROM artists WHERE name = ?1",
            params![part],
            |row| row.get(0),
        )?;
        transaction.execute(
            "INSERT OR IGNORE INTO artists_songs (artist_id, song_id, created_at)
             SELECT ?1, song_id, ?3 FROM artists_songs WHERE artist_id = ?2",
            params![id, artist_id, now],
        )?;
        created.push(part.clone());
    }
    transaction.execute("DELETE FROM artists WHERE id = ?1", params![artist_id])?;
    transaction.commit()?;
    Ok(created)
}
/// Songs that look like the same track: same lowercased title and at least one
/// matching artist. Each group is one duplicate set.
pub fn duplicate_groups(db: &Database) -> Result<Vec<Vec<nari_ipc::Song>>> {
    let songs = queries::all_songs(db)?;
    let mut groups: Vec<Vec<nari_ipc::Song>> = Vec::new();

    for song in &songs {
        let title = song.title.to_lowercase();
        let artists: Vec<String> = song.artists.iter().map(|a| a.to_lowercase()).collect();

        let target = groups.iter_mut().find(|group| {
            let first = &group[0];
            first.title.to_lowercase() == title
                && first
                    .artists
                    .iter()
                    .any(|artist| artists.contains(&artist.to_lowercase()))
        });

        match target {
            Some(group) => group.push(song.clone()),
            None => groups.push(vec![song.clone()]),
        }
    }

    Ok(groups.into_iter().filter(|group| group.len() > 1).collect())
}

/// Playlists whose name collides with an existing one, for the rename prompt.
pub fn playlist_name_taken(db: &Database, name: &str, except_id: Option<i64>) -> Result<bool> {
    let count: i64 = db.conn.query_row(
        "SELECT count(*) FROM playlists WHERE name_ci = ?1 AND id IS NOT ?2",
        params![name.to_lowercase(), except_id],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_count_every_table() {
        let dir = std::env::temp_dir().join(format!("nari-library-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Database::open_at(&dir.join("test.db")).unwrap();
        let stats = stats(&db).unwrap();
        assert_eq!(stats.songs, 0);
        assert_eq!(stats.folders, 0);
    }

    #[test]
    fn empty_query_returns_nothing() {
        let dir = std::env::temp_dir().join(format!("nari-library-q-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Database::open_at(&dir.join("test.db")).unwrap();
        assert!(search(&db, "  ", 10).unwrap().is_empty());
    }

    fn test_db(name: &str) -> Database {
        let dir = std::env::temp_dir().join(format!("nari-library-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Database::open_at(&dir.join("test.db")).unwrap()
    }

    fn insert_artist(db: &Database, name: &str) -> i64 {
        let now = crate::db::now_secs();
        db.conn
            .execute(
                "INSERT INTO artists (name, name_ci, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
                params![name, name.to_lowercase(), now],
            )
            .unwrap();
        db.conn.last_insert_rowid()
    }

    fn insert_song(db: &Database, path: &str, title: &str) -> i64 {
        let now = crate::db::now_secs();
        db.conn
            .execute(
                "INSERT INTO songs (path, title, title_ci, is_blacklisted_updated_at,
                 is_favorite_updated_at, file_created_at, file_modified_at, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4, ?4, ?4, ?4, ?4)",
                params![path, title, title.to_lowercase(), now],
            )
            .unwrap();
        db.conn.last_insert_rowid()
    }

    #[test]
    fn splitting_an_artist_name_credits_each_part_with_the_same_songs() {
        let db = test_db("split");
        let now = crate::db::now_secs();
        let both = insert_artist(&db, "Artist A, Artist B");
        let song = insert_song(&db, "C:/Music/a.flac", "A");
        db.conn
            .execute(
                "INSERT INTO artists_songs (artist_id, song_id, created_at) VALUES (?1, ?2, ?3)",
                params![both, song, now],
            )
            .unwrap();

        let parts = split_artist(&db, both).unwrap();
        assert_eq!(parts, vec!["Artist A", "Artist B"]);

        let credited: i64 = db
            .conn
            .query_row(
                "SELECT count(DISTINCT artist_id) FROM artists_songs WHERE song_id = ?1",
                params![song],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(credited, 2);

        let left: i64 = db
            .conn
            .query_row(
                "SELECT count(*) FROM artists WHERE id = ?1",
                params![both],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn a_name_without_a_separator_is_not_split() {
        let db = test_db("split-none");
        let artist = insert_artist(&db, "AC/DC");
        assert!(split_artist(&db, artist).unwrap().is_empty());
    }
    #[test]
    fn merging_an_artist_moves_its_credits_and_drops_the_empty_row() {
        let db = test_db("merge");
        let now = crate::db::now_secs();
        let old = insert_artist(&db, "Hige Dandism");
        let target = insert_artist(&db, "OFFICIAL HIGE DANDISM");
        let first = insert_song(&db, "C:/Music/a.flac", "A");
        let second = insert_song(&db, "C:/Music/b.flac", "B");

        // The first song is already credited to both, which the merge has to
        // survive without a duplicate key.
        for (artist, song) in [(old, first), (target, first), (old, second)] {
            db.conn
                .execute(
                    "INSERT INTO artists_songs (artist_id, song_id, created_at) VALUES (?1, ?2, ?3)",
                    params![artist, song, now],
                )
                .unwrap();
        }
        db.conn
            .execute(
                "INSERT INTO albums (title, title_ci, created_at, updated_at) VALUES ('A', 'a', ?1, ?1)",
                params![now],
            )
            .unwrap();
        let album = db.conn.last_insert_rowid();
        for artist in [old, target] {
            db.conn
                .execute(
                    "INSERT INTO albums_artists (album_id, artist_id) VALUES (?1, ?2)",
                    params![album, artist],
                )
                .unwrap();
        }

        let moved = merge_artists(&db, old, target).unwrap();
        assert_eq!(moved, 2);

        let left: i64 = db
            .conn
            .query_row(
                "SELECT count(*) FROM artists WHERE id = ?1",
                params![old],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(left, 0);

        let credited: i64 = db
            .conn
            .query_row(
                "SELECT count(*) FROM artists_songs WHERE artist_id = ?1",
                params![target],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(credited, 2);

        let album_rows: i64 = db
            .conn
            .query_row(
                "SELECT count(*) FROM albums_artists WHERE artist_id = ?1",
                params![target],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(album_rows, 1);
    }
}
