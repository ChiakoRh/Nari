// SPDX-License-Identifier: GPL-3.0-or-later

//! One-way import of Nora's JSON export: playlists, play history and liked
//! artists. Nora identifies a song by its own id, so `songs.json` is the
//! bridge from that id to a file path, which is the only key the two libraries
//! share.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{params, OptionalExtension};
use serde_json::Value;

use crate::{queries, Database, NariError, Result};

/// What an import actually changed. `unmatched` counts references to songs
/// that are not in this library, which is expected when the two folders differ.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Imported {
    pub playlists: usize,
    pub playlist_songs: usize,
    pub plays: usize,
    pub artists: usize,
    /// Songs marked as favourites. Nora keeps them in a playlist called
    /// "Favorites" while Nari has a page of its own, so that playlist becomes
    /// the flag instead of a duplicate list.
    pub favorites: usize,
    pub unmatched: usize,
}

impl std::fmt::Display for Imported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} playlists ({} songs), {} plays, {} liked artists, {} favourite songs",
            self.playlists, self.playlist_songs, self.plays, self.artists, self.favorites
        )
    }
}

fn read_json(folder: &Path, name: &str) -> Option<Value> {
    let text = std::fs::read_to_string(folder.join(name)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Windows paths are case-insensitive, and Nora may have stored either slash.
fn key(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

pub fn import(db: &Database, folder: &Path) -> Result<Imported> {
    let songs = read_json(folder, "songs.json").ok_or_else(|| {
        NariError::Other(format!(
            "{} is not a Nora export: songs.json is missing",
            folder.display()
        ))
    })?;
    // The whole import is one transaction: a half-written history would be
    // worse than none, and 4,000 single-row commits crawl.
    db.conn.execute_batch("BEGIN")?;
    let result = import_inner(db, folder, &songs);
    match &result {
        Ok(_) => db.conn.execute_batch("COMMIT")?,
        Err(_) => {
            let _ = db.conn.execute_batch("ROLLBACK");
        }
    }
    result
}

fn import_inner(db: &Database, folder: &Path, songs: &Value) -> Result<Imported> {
    let mut imported = Imported::default();

    let mut by_path: HashMap<String, i64> = HashMap::new();
    let mut statement = db.conn.prepare("SELECT id, path FROM songs")?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (id, path) = row?;
        by_path.insert(key(&path), id);
    }
    drop(statement);

    let mut by_nora: HashMap<String, i64> = HashMap::new();
    if let Some(list) = songs.get("songs").and_then(Value::as_array) {
        for song in list {
            let (Some(id), Some(path)) = (
                song.get("songId").and_then(Value::as_str),
                song.get("path").and_then(Value::as_str),
            ) else {
                continue;
            };
            if let Some(song_id) = by_path.get(&key(path)) {
                by_nora.insert(id.to_string(), *song_id);
            }
        }
    }

    if let Some(list) = read_json(folder, "playlists.json") {
        for playlist in list
            .get("playlists")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(name) = playlist.get("name").and_then(Value::as_str) else {
                continue;
            };
            let key = name.to_lowercase();
            // History is already in the play history, and Favorites duplicates
            // Nari's own favourites page; importing either would show the same
            // songs twice.
            if key == "history" {
                continue;
            }
            if key == "favorites" {
                for nora_id in playlist
                    .get("songs")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let Some(song_id) = nora_id.as_str().and_then(|id| by_nora.get(id).copied())
                    else {
                        imported.unmatched += 1;
                        continue;
                    };
                    db.conn.execute(
                        "UPDATE songs SET is_favorite = 1, is_favorite_updated_at = ?1,
                         updated_at = ?1 WHERE id = ?2 AND is_favorite = 0",
                        params![crate::db::now_secs(), song_id],
                    )?;
                    imported.favorites += db.conn.changes() as usize;
                }
                continue;
            }
            let existing: Option<i64> = db
                .conn
                .query_row(
                    "SELECT id FROM playlists WHERE name_ci = ?1",
                    params![name.to_lowercase()],
                    |row| row.get(0),
                )
                .optional()?;
            let playlist_id = match existing {
                Some(id) => id,
                None => {
                    imported.playlists += 1;
                    queries::create_playlist(db, name)?
                }
            };
            for nora_id in playlist
                .get("songs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(song_id) = nora_id.as_str().and_then(|id| by_nora.get(id).copied()) else {
                    imported.unmatched += 1;
                    continue;
                };
                queries::add_to_playlist(db, playlist_id, song_id)?;
                imported.playlist_songs += db.conn.changes() as usize;
            }
        }
    }

    if let Some(list) = read_json(folder, "listening_data.json") {
        for entry in list
            .get("listeningData")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(song_id) = entry
                .get("songId")
                .and_then(Value::as_str)
                .and_then(|id| by_nora.get(id).copied())
            else {
                imported.unmatched += 1;
                continue;
            };
            for year in entry
                .get("listens")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                for listen in year
                    .get("listens")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let Some(pair) = listen.as_array() else {
                        continue;
                    };
                    let Some(at) = pair.first().and_then(Value::as_i64) else {
                        continue;
                    };
                    let count = pair
                        .get(1)
                        .and_then(Value::as_i64)
                        .unwrap_or(1)
                        .clamp(1, 20);
                    for repeat in 0..count {
                        // A pair can stand for several listens; they are laid
                        // one second apart so the grouping still sees one day.
                        // Re-running an import must not count them twice, so the
                        // timestamp is the key.
                        let created_at = at / 1000 + repeat;
                        db.conn.execute(
                            "INSERT INTO play_history (song_id, created_at)
                             SELECT ?1, ?2 WHERE NOT EXISTS (
                                 SELECT 1 FROM play_history
                                 WHERE song_id = ?1 AND created_at = ?2)",
                            params![song_id, created_at],
                        )?;
                        imported.plays += db.conn.changes() as usize;
                    }
                }
            }
        }
    }

    if let Some(list) = read_json(folder, "artists.json") {
        for artist in list
            .get("artists")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if !artist
                .get("isAFavorite")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                continue;
            }
            let Some(name) = artist.get("name").and_then(Value::as_str) else {
                continue;
            };
            db.conn.execute(
                "UPDATE artists SET is_favorite = 1, updated_at = ?1
                 WHERE name_ci = ?2 AND is_favorite = 0",
                params![crate::db::now_secs(), name.to_lowercase()],
            )?;
            imported.artists += db.conn.changes() as usize;
        }
    }

    Ok(imported)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database(name: &str) -> (Database, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("nari-nora-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (Database::open_at(&dir.join("nari.db")).unwrap(), dir)
    }

    fn add_song(db: &Database, path: &str) -> i64 {
        db.conn
            .execute(
                "INSERT INTO songs (path, title, title_ci, duration, is_blacklisted_updated_at,
                 is_favorite_updated_at, file_created_at, file_modified_at, created_at, updated_at)
                 VALUES (?1, 'Song', 'song', 1.0, 0, 0, 0, 0, 0, 0)",
                params![path],
            )
            .unwrap();
        db.conn.last_insert_rowid()
    }

    #[test]
    fn imports_playlists_history_and_liked_artists() {
        let (db, dir) = database("import");
        let song = add_song(&db, "C:\\Music\\one.flac");
        std::fs::write(
            dir.join("songs.json"),
            r#"{"songs":[{"songId":"n1","path":"C:\\Music\\one.flac"}]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("playlists.json"),
            r#"{"playlists":[{"name":"Mix","songs":["n1","gone"]},
             {"name":"Favorites","songs":["n1"]},{"name":"History","songs":["n1"]}]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("listening_data.json"),
            r#"{"listeningData":[{"songId":"n1","listens":[{"year":2026,"listens":[[1700000000000,2]]}]}]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("artists.json"),
            r#"{"artists":[{"name":"Ado","isAFavorite":true},{"name":"Nobody","isAFavorite":true}]}"#,
        )
        .unwrap();
        db.conn
            .execute(
                "INSERT INTO artists (name, name_ci, created_at, updated_at)
                 VALUES ('Ado', 'ado', 0, 0)",
                [],
            )
            .unwrap();

        let imported = import(&db, &dir).unwrap();
        assert_eq!(imported.playlists, 1);
        assert_eq!(imported.playlist_songs, 1);
        assert_eq!(imported.plays, 2);
        assert_eq!(imported.artists, 1);
        assert_eq!(imported.favorites, 1);
        assert_eq!(imported.unmatched, 1);

        // Favorites and History became a flag and nothing else; Mix is the
        // only playlist the import had to create.
        let playlists: i64 = db
            .conn
            .query_row("SELECT count(*) FROM playlists", [], |row| row.get(0))
            .unwrap();
        assert_eq!(playlists, 1);

        let played: i64 = db
            .conn
            .query_row(
                "SELECT count(*) FROM play_history WHERE song_id = ?1",
                params![song],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(played, 2);

        // A second run changes nothing.
        let again = import(&db, &dir).unwrap();
        assert_eq!(again.playlist_songs, 0);
        assert_eq!(again.plays, 0);
        assert_eq!(again.artists, 0);
        assert_eq!(again.favorites, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
