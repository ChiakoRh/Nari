// SPDX-License-Identifier: GPL-3.0-or-later

//! Translation between `nari-core` records and the JSON shapes Nora's React
//! components already expect. Keeping the shapes identical is what lets the
//! ported renderer run without edits.

use std::collections::HashMap;

use nari_core::{Database, Result};
use nari_ipc::{Album, Artist, Folder, Genre, Playlist, Song};
use serde_json::{json, Value};

pub struct Meta {
    pub created_at: i64,
    pub file_created_at: i64,
    pub file_modified_at: i64,
    pub sample_rate: Option<i64>,
    pub bit_rate: Option<i64>,
    pub channels: Option<i64>,
    pub skip_count: i64,
    pub plays: i64,
}

pub struct Maps {
    pub artist_ids: HashMap<String, i64>,
    pub album_ids: HashMap<String, i64>,
    pub genre_ids: HashMap<String, i64>,
    pub meta: HashMap<i64, Meta>,
    pub artist_songs: HashMap<i64, Vec<(i64, String)>>,
    pub artist_albums: HashMap<i64, Vec<(i64, String)>>,
    pub album_songs: HashMap<i64, Vec<(i64, String)>>,
    pub genre_songs: HashMap<i64, Vec<(i64, String)>>,
}

fn push(map: &mut HashMap<i64, Vec<(i64, String)>>, key: i64, value: (i64, String)) {
    map.entry(key).or_default().push(value);
}

impl Maps {
    pub fn load(db: &Database) -> Result<Self> {
        let mut maps = Maps {
            artist_ids: HashMap::new(),
            album_ids: HashMap::new(),
            genre_ids: HashMap::new(),
            meta: HashMap::new(),
            artist_songs: HashMap::new(),
            artist_albums: HashMap::new(),
            album_songs: HashMap::new(),
            genre_songs: HashMap::new(),
        };

        let mut statement = db.conn.prepare("SELECT id, name FROM artists")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (id, name) = row?;
            maps.artist_ids.entry(name.clone()).or_insert(id);
            maps.artist_ids.entry(name.to_lowercase()).or_insert(id);
        }

        let mut statement = db.conn.prepare("SELECT id, title FROM albums")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (id, title) = row?;
            maps.album_ids.entry(title.to_lowercase()).or_insert(id);
        }

        let mut statement = db.conn.prepare("SELECT id, name FROM genres")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (id, name) = row?;
            maps.genre_ids.entry(name.clone()).or_insert(id);
            maps.genre_ids.entry(name.to_lowercase()).or_insert(id);
        }

        let mut statement = db.conn.prepare(
            "SELECT s.id, s.created_at, s.file_created_at, s.file_modified_at,
                    s.sample_rate, s.bit_rate, s.no_of_channels, s.skip_count,
                    (SELECT count(*) FROM play_history h WHERE h.song_id = s.id)
             FROM songs s",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                Meta {
                    created_at: row.get(1)?,
                    file_created_at: row.get(2)?,
                    file_modified_at: row.get(3)?,
                    sample_rate: row.get(4)?,
                    bit_rate: row.get(5)?,
                    channels: row.get(6)?,
                    skip_count: row.get(7)?,
                    plays: row.get(8)?,
                },
            ))
        })?;
        for row in rows {
            let (id, meta) = row?;
            maps.meta.insert(id, meta);
        }

        let mut statement = db.conn.prepare(
            "SELECT sa.artist_id, s.id, s.title FROM artists_songs sa
             JOIN songs s ON s.id = sa.song_id ORDER BY s.title_ci",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (artist, id, title) = row?;
            push(&mut maps.artist_songs, artist, (id, title));
        }

        let mut statement = db.conn.prepare(
            "SELECT ab.artist_id, al.id, al.title FROM albums_artists ab
             JOIN albums al ON al.id = ab.album_id ORDER BY al.title_ci",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (artist, id, title) = row?;
            push(&mut maps.artist_albums, artist, (id, title));
        }

        let mut statement = db.conn.prepare(
            "SELECT sl.album_id, s.id, s.title FROM album_songs sl
             JOIN songs s ON s.id = sl.song_id
             ORDER BY s.disk_number, s.track_number, s.title_ci",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (album, id, title) = row?;
            push(&mut maps.album_songs, album, (id, title));
        }

        let mut statement = db.conn.prepare(
            "SELECT gs.genre_id, s.id, s.title FROM genres_songs gs
             JOIN songs s ON s.id = gs.song_id ORDER BY s.title_ci",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (genre, id, title) = row?;
            push(&mut maps.genre_songs, genre, (id, title));
        }

        Ok(maps)
    }

    pub fn artist_id(&self, name: &str) -> i64 {
        self.artist_ids
            .get(name)
            .or_else(|| self.artist_ids.get(&name.to_lowercase()))
            .copied()
            .unwrap_or(0)
    }

    pub fn album_id(&self, title: &str) -> i64 {
        self.album_ids
            .get(&title.to_lowercase())
            .copied()
            .unwrap_or(0)
    }

    pub fn genre_id(&self, name: &str) -> i64 {
        self.genre_ids
            .get(name)
            .or_else(|| self.genre_ids.get(&name.to_lowercase()))
            .copied()
            .unwrap_or(0)
    }
}

/// `nari://default/<kind>` is resolved to the bundled default cover by `Img.tsx`.
/// The backend has no access to the renderer's asset URLs, so the marker carries
/// the kind and the renderer picks the picture.
fn artwork(path: Option<&str>, kind: &str) -> Value {
    match path {
        Some(path) if !path.is_empty() => json!({
            "isDefaultArtwork": false,
            "artworkPath": path,
            "optimizedArtworkPath": path,
        }),
        _ => json!({
            "isDefaultArtwork": true,
            "artworkPath": format!("nari://default/{kind}"),
            "optimizedArtworkPath": format!("nari://default/{kind}"),
        }),
    }
}

pub fn song(song: &Song, maps: &Maps) -> Value {
    let meta = maps.meta.get(&song.id);
    let artists: Vec<Value> = song
        .artists
        .iter()
        .map(|name| json!({ "artistId": maps.artist_id(name), "name": name }))
        .collect();
    let album_artists: Vec<Value> = song
        .album_artists
        .iter()
        .map(|name| json!({ "artistId": maps.artist_id(name), "name": name }))
        .collect();
    let genres: Vec<Value> = song
        .genres
        .iter()
        .map(|name| json!({ "genreId": maps.genre_id(name), "name": name }))
        .collect();
    let album = song
        .album
        .as_ref()
        .map(|title| json!({ "albumId": maps.album_id(title), "name": title }));

    json!({
        "songId": song.id,
        "title": song.title,
        "duration": song.duration_secs,
        "artists": artists,
        "album": album,
        "genres": genres,
        "albumArtists": album_artists,
        "bitrate": meta.and_then(|m| m.bit_rate).map(|rate| rate / 1000),
        "trackNo": song.track_number,
        "discNo": song.disk_number,
        "noOfChannels": meta.and_then(|m| m.channels),
        "year": song.year,
        "sampleRate": meta.and_then(|m| m.sample_rate),
        "paletteId": song.accent,
        "isAFavorite": song.is_favorite,
        "isArtworkAvailable": song.cover_path.is_some(),
        "path": song.path,
        "createdDate": meta.map(|m| m.file_created_at),
        "modifiedDate": meta.map(|m| m.file_modified_at),
        "addedDate": meta.map(|m| m.created_at).unwrap_or(0),
        "artworkPaths": artwork(song.cover_path.as_deref(), "song"),
        "isBlacklisted": song.is_blacklisted,
    })
}

pub fn audio_player_data(song: &Song, maps: &Maps) -> Value {
    let artists: Vec<Value> = song
        .artists
        .iter()
        .map(|name| {
            json!({
                "artistId": maps.artist_id(name),
                "name": name,
                "artworkPath": "",
            })
        })
        .collect();
    json!({
        "songId": song.id,
        "title": song.title,
        "artists": artists,
        "duration": song.duration_secs,
        "artworkPath": song.cover_path.clone().unwrap_or_default(),
        "path": song.path,
        "isAFavorite": song.is_favorite,
        "album": song.album.as_ref().map(|title| {
            json!({ "albumId": maps.album_id(title), "name": title })
        }),
        "paletteData": song.accent.as_ref().map(|accent| json!({
            "paletteId": accent,
            "Vibrant": { "hex": accent, "hsl": [0, 0, 0], "population": 0 }
        })),
        "isKnownSource": true,
        "isBlacklisted": song.is_blacklisted,
    })
}

fn song_pairs(list: Option<&Vec<(i64, String)>>) -> Vec<Value> {
    list.map(|entries| {
        entries
            .iter()
            .map(|(id, title)| json!({ "songId": id, "title": title }))
            .collect()
    })
    .unwrap_or_default()
}

pub fn artist(artist: &Artist, maps: &Maps) -> Value {
    let albums: Vec<Value> = maps
        .artist_albums
        .get(&artist.id)
        .map(|entries| {
            entries
                .iter()
                .map(|(id, title)| json!({ "albumId": id, "title": title }))
                .collect()
        })
        .unwrap_or_default();
    json!({
        "artistId": artist.id,
        "name": artist.name,
        "isAFavorite": artist.is_favorite,
        "songs": song_pairs(maps.artist_songs.get(&artist.id)),
        "albums": albums,
        "artworkPaths": artwork(artist.image_path.as_deref(), "artist"),
        "onlineArtworkPaths": Value::Null,
    })
}

pub fn album(album: &Album, maps: &Maps) -> Value {
    let artists: Vec<Value> = album
        .artist_names
        .iter()
        .map(|name| json!({ "artistId": maps.artist_id(name), "name": name }))
        .collect();
    json!({
        "albumId": album.id,
        "title": album.title,
        "artists": artists,
        "songs": song_pairs(maps.album_songs.get(&album.id)),
        "year": album.year,
        "artworkPaths": artwork(album.cover_path.as_deref(), "album"),
    })
}

pub fn genre(genre: &Genre, maps: &Maps) -> Value {
    json!({
        "genreId": genre.id,
        "name": genre.name,
        "songs": song_pairs(maps.genre_songs.get(&genre.id)),
        "artworkPaths": artwork(None, "genre"),
    })
}

pub fn playlist(playlist: &Playlist, songs: &[i64]) -> Value {
    json!({
        "playlistId": playlist.id,
        "name": playlist.name,
        "songs": songs,
        "createdDate": 0,
        "isArtworkAvailable": playlist.cover_path.is_some(),
        "artworkPaths": artwork(playlist.cover_path.as_deref(), "playlist"),
    })
}

/// `MusicFolder`, the shape the folders page walks. `nari-core` stores only the
/// registered roots, so each root reports the songs that live under it.
pub fn folder(folder: &Folder, db: &Database) -> Value {
    let prefix = format!("{}%", folder.path.replace('\\', "/"));
    let mut song_ids = Vec::new();
    if let Ok(mut statement) = db
        .conn
        .prepare("SELECT id FROM songs WHERE replace(path, '\\', '/') LIKE ?1 ORDER BY title_ci")
    {
        if let Ok(rows) = statement.query_map([&prefix], |row| row.get::<_, i64>(0)) {
            song_ids = rows.filter_map(std::result::Result::ok).collect();
        }
    }
    json!({
        "path": folder.path,
        "stats": {
            "lastModifiedDate": 0,
            "lastChangedDate": 0,
            "fileCreatedDate": 0,
            "lastParsedDate": 0,
        },
        "subFolders": [],
        "noOfSongs": song_ids.len(),
        "songIds": song_ids,
        "isBlacklisted": false,
    })
}
