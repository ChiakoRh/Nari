// SPDX-License-Identifier: GPL-3.0-or-later

use rusqlite::params;

use crate::{Database, Result};
use nari_ipc::{Album, Artist, Playlist, Song};

fn split_concat(value: String) -> Vec<String> {
    value
        .split('|')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

const SONG_SELECT: &str = "
SELECT s.id, s.path, s.title, s.duration, s.track_number, s.disk_number, s.year,
       s.is_favorite, s.is_blacklisted,
       COALESCE((SELECT GROUP_CONCAT(a.name, '|') FROM artists_songs sa
                 JOIN artists a ON a.id = sa.artist_id WHERE sa.song_id = s.id), '') AS artists,
       COALESCE((SELECT GROUP_CONCAT(al.title, '|') FROM album_songs sl
                 JOIN albums al ON al.id = sl.album_id WHERE sl.song_id = s.id), '') AS albums,
       COALESCE((SELECT GROUP_CONCAT(name, '|') FROM (
                   SELECT DISTINCT ar.name FROM album_songs sl
                   JOIN albums_artists ab ON ab.album_id = sl.album_id
                   JOIN artists ar ON ar.id = ab.artist_id
                   WHERE sl.song_id = s.id)), '') AS album_artists,
       COALESCE((SELECT GROUP_CONCAT(g.name, '|') FROM genres_songs sg
                 JOIN genres g ON g.id = sg.genre_id WHERE sg.song_id = s.id), '') AS genres,
       s.cover_path,
       s.accent
FROM songs s
";

fn map_song(row: &rusqlite::Row<'_>) -> rusqlite::Result<Song> {
    let artists: String = row.get(9)?;
    let albums: String = row.get(10)?;
    let album_artists: String = row.get(11)?;
    let genres: String = row.get(12)?;
    let cover_path: Option<String> = row.get(13)?;
    let accent: Option<String> = row.get(14)?;

    Ok(Song {
        id: row.get(0)?,
        path: row.get(1)?,
        title: row.get(2)?,
        artists: split_concat(artists),
        album: split_concat(albums).into_iter().next(),
        album_artists: split_concat(album_artists),
        cover_path,
        accent,
        genres: split_concat(genres),
        duration_secs: row.get(3)?,
        track_number: row.get(4)?,
        disk_number: row.get(5)?,
        year: row.get(6)?,
        is_favorite: row.get::<_, i64>(7)? != 0,
        is_blacklisted: row.get::<_, i64>(8)? != 0,
    })
}

pub fn all_songs(db: &Database) -> Result<Vec<Song>> {
    let sql = format!("{SONG_SELECT} ORDER BY s.title_ci, s.id");
    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map([], map_song)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn search_songs(db: &Database, query: &str) -> Result<Vec<Song>> {
    let pattern = format!("%{}%", query.to_lowercase());
    let sql = format!(
        "{SONG_SELECT} WHERE s.title_ci LIKE ?1 OR EXISTS \
         (SELECT 1 FROM artists_songs sa JOIN artists a ON a.id = sa.artist_id \
          WHERE sa.song_id = s.id AND a.name_ci LIKE ?1) \
         ORDER BY s.title_ci, s.id LIMIT 500"
    );
    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map(params![pattern], map_song)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn all_artists(db: &Database) -> Result<Vec<Artist>> {
    let mut statement = db.conn.prepare(
        "SELECT a.id, a.name, a.is_favorite FROM artists a \
         ORDER BY a.name_ci",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(Artist {
            id: row.get(0)?,
            name: row.get(1)?,
            is_favorite: row.get::<_, i64>(2)? != 0,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn all_albums(db: &Database) -> Result<Vec<Album>> {
    let mut statement = db.conn.prepare(
        "SELECT al.id, al.title, al.year, \
         COALESCE((SELECT GROUP_CONCAT(a.name, '|') FROM albums_artists aa \
                   JOIN artists a ON a.id = aa.artist_id WHERE aa.album_id = al.id), '') \
         FROM albums al ORDER BY al.title_ci",
    )?;
    let rows = statement.query_map([], |row| {
        let names: String = row.get(3)?;
        Ok(Album {
            id: row.get(0)?,
            title: row.get(1)?,
            year: row.get(2)?,
            artist_names: split_concat(names),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn all_playlists(db: &Database) -> Result<Vec<Playlist>> {
    let mut statement = db.conn.prepare(
        "SELECT p.id, p.name, (SELECT count(*) FROM playlists_songs ps \
         WHERE ps.playlist_id = p.id) FROM playlists p ORDER BY p.name_ci",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(Playlist {
            id: row.get(0)?,
            name: row.get(1)?,
            song_count: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
