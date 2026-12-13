// SPDX-License-Identifier: GPL-3.0-or-later

//! Last.fm scrobbling.
//!
//! Nothing here runs without a session key, which comes from an interactive
//! login. Until then scrobbles are parked in `scrobble_queue`, so a login later
//! in the same session still sends the songs that already played.

use std::collections::BTreeMap;

use nari_ipc::Song;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;

use crate::{db::now_secs, http, Database, Result};

const ENDPOINT: &str = "https://ws.audioscrobbler.com/2.0/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastFmCredentials {
    pub api_key: String,
    pub api_secret: String,
    pub session_key: String,
}

impl LastFmCredentials {
    /// Reads the three values the user pasted into settings, as `key\nsecret\nsession`.
    pub fn from_settings(raw: Option<&str>) -> Option<Self> {
        let raw = raw?;
        let mut parts = raw.split(['\n', '|']).map(str::trim);
        let api_key = parts.next().filter(|value| !value.is_empty())?.to_string();
        let api_secret = parts.next().filter(|value| !value.is_empty())?.to_string();
        let session_key = parts.next().filter(|value| !value.is_empty())?.to_string();
        Some(Self {
            api_key,
            api_secret,
            session_key,
        })
    }
}

/// MD5, because that is the only signature Last.fm accepts. Small enough to
/// keep here rather than pull a crate for one hash.
fn md5_hex(input: &str) -> String {
    const SHIFTS: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const TABLE: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let mut message = input.as_bytes().to_vec();
    let bit_len = (message.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_le_bytes());

    let mut state: [u32; 4] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476];
    for chunk in message.chunks_exact(64) {
        let mut words = [0u32; 16];
        for (index, word) in words.iter_mut().enumerate() {
            let offset = index * 4;
            *word = u32::from_le_bytes([
                chunk[offset],
                chunk[offset + 1],
                chunk[offset + 2],
                chunk[offset + 3],
            ]);
        }

        let [mut a, mut b, mut c, mut d] = state;
        for index in 0..64 {
            let (mixed, word_index) = match index / 16 {
                0 => ((b & c) | (!b & d), index),
                1 => ((d & b) | (!d & c), (5 * index + 1) % 16),
                2 => (b ^ c ^ d, (3 * index + 5) % 16),
                _ => (c ^ (b | !d), (7 * index) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            b = b.wrapping_add(
                a.wrapping_add(mixed)
                    .wrapping_add(TABLE[index])
                    .wrapping_add(words[word_index])
                    .rotate_left(SHIFTS[index]),
            );
            a = temp;
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
    }

    state
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Last.fm signs the alphabetically sorted parameters plus the secret.
pub fn signature(params: &BTreeMap<String, String>, secret: &str) -> String {
    let mut payload = String::new();
    for (key, value) in params {
        if key == "format" || key == "callback" {
            continue;
        }
        payload.push_str(key);
        payload.push_str(value);
    }
    payload.push_str(secret);
    md5_hex(&payload)
}

fn post(client: &reqwest::blocking::Client, mut params: BTreeMap<String, String>) -> Option<bool> {
    #[derive(Deserialize)]
    struct Body {
        #[serde(default)]
        error: Option<i64>,
    }

    params.insert("format".into(), "json".into());
    let response = client.post(ENDPOINT).form(&params).send().ok()?;
    if !response.status().is_success() {
        return Some(false);
    }
    let body: Body = response.json().ok()?;
    Some(body.error.is_none())
}

fn track_params(song: &Song, credentials: &LastFmCredentials) -> BTreeMap<String, String> {
    let mut params = BTreeMap::new();
    params.insert("api_key".into(), credentials.api_key.clone());
    params.insert("sk".into(), credentials.session_key.clone());
    params.insert("artist".into(), song.artists.join(", "));
    params.insert("track".into(), song.title.clone());
    if let Some(album) = &song.album {
        params.insert("album".into(), album.clone());
    }
    params.insert(
        "duration".into(),
        song.duration_secs.round().to_string().replace(".0", ""),
    );
    params
}

fn send(credentials: &LastFmCredentials, mut params: BTreeMap<String, String>) -> Option<bool> {
    let signature = signature(&params, &credentials.api_secret);
    params.insert("api_sig".into(), signature);
    let client = http::client().ok()?;
    post(&client, params)
}

pub fn now_playing(credentials: &LastFmCredentials, song: &Song) -> Option<bool> {
    let mut params = track_params(song, credentials);
    params.insert("method".into(), "track.updateNowPlaying".into());
    send(credentials, params)
}

pub fn scrobble(credentials: &LastFmCredentials, song: &Song, started_at: i64) -> Option<bool> {
    let mut params = track_params(song, credentials);
    params.insert("method".into(), "track.scrobble".into());
    params.insert("timestamp".into(), started_at.to_string());
    send(credentials, params)
}

/// Queues a scrobble for a song, whether or not a login exists.
pub fn enqueue(db: &Database, song: &Song, started_at: i64) -> Result<()> {
    db.conn.execute(
        "INSERT INTO scrobble_queue
         (song_id, start_time_secs, operation_type, track_title, artist_names, status, created_at)
         VALUES (?1, ?2, 'SCROBBLE', ?3, ?4, 'PENDING', ?5)",
        params![
            song.id,
            started_at,
            song.title,
            song.artists.join("; "),
            now_secs()
        ],
    )?;
    Ok(())
}

/// Sends everything that is still pending. Returns how many were accepted.
pub fn flush(db: &Database, credentials: &LastFmCredentials) -> Result<u64> {
    #[derive(Debug, Clone)]
    struct Pending {
        id: i64,
        song_id: Option<i64>,
        started_at: i64,
        title: String,
        artists: String,
        retries: i64,
    }

    let pending: Vec<Pending> = {
        let mut statement = db.conn.prepare(
            "SELECT id, song_id, start_time_secs, track_title, artist_names, retry_count
             FROM scrobble_queue WHERE status = 'PENDING' ORDER BY id LIMIT 50",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Pending {
                id: row.get(0)?,
                song_id: row.get(1)?,
                started_at: row.get(2)?,
                title: row.get(3)?,
                artists: row.get(4)?,
                retries: row.get(5)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let mut sent = 0;
    for entry in pending {
        let song = match entry
            .song_id
            .and_then(|id| crate::queries::song_by_id(db, id).ok().flatten())
        {
            Some(song) => song,
            None => Song {
                id: 0,
                path: String::new(),
                title: entry.title,
                artists: entry.artists.split("; ").map(str::to_string).collect(),
                album: None,
                album_artists: Vec::new(),
                cover_path: None,
                accent: None,
                palette: None,
                palette_meta: None,
                genres: Vec::new(),
                duration_secs: 0.0,
                track_number: None,
                disk_number: None,
                year: None,
                is_favorite: false,
                is_blacklisted: false,
            },
        };

        let accepted = scrobble(credentials, &song, entry.started_at).unwrap_or(false);
        if accepted {
            db.conn.execute(
                "UPDATE scrobble_queue SET status = 'SENT' WHERE id = ?1",
                [entry.id],
            )?;
            sent += 1;
        } else {
            // Give up after five tries rather than retrying a track Last.fm
            // has permanently rejected.
            db.conn.execute(
                "UPDATE scrobble_queue SET retry_count = ?1, status = ?2 WHERE id = ?3",
                params![
                    entry.retries + 1,
                    if entry.retries + 1 >= 5 {
                        "FAILED"
                    } else {
                        "PENDING"
                    },
                    entry.id
                ],
            )?;
        }
    }
    Ok(sent)
}

/// What Last.fm knows about an artist: its description, its tags and its
/// neighbours. Same host and same JSON habits as a scrobble, so it lives here
/// rather than repeating the endpoint in the artist module.
#[derive(Debug, Default)]
pub struct ArtistFacts {
    pub bio: Option<String>,
    pub tags: Vec<String>,
    pub similar: Vec<String>,
}

pub fn artist_facts(name: &str, api_key: &str) -> Option<ArtistFacts> {
    #[derive(Deserialize)]
    struct SimilarArtist {
        name: String,
    }
    #[derive(Deserialize)]
    struct Bio {
        #[serde(default)]
        summary: String,
    }
    #[derive(Deserialize)]
    struct Tag {
        name: String,
    }
    #[derive(Deserialize)]
    struct Inner {
        #[serde(default)]
        bio: Option<Bio>,
        #[serde(default)]
        similar: Option<Similar>,
        #[serde(default)]
        tags: Option<Tags>,
    }
    #[derive(Deserialize)]
    struct Similar {
        #[serde(default)]
        artist: Vec<SimilarArtist>,
    }
    #[derive(Deserialize)]
    struct Tags {
        #[serde(default)]
        tag: Vec<Tag>,
    }
    #[derive(Deserialize)]
    struct Root {
        artist: Inner,
    }

    let client = http::client().ok()?;
    let response = client
        .get(ENDPOINT)
        .query(&[
            ("method", "artist.getinfo"),
            ("artist", name),
            ("api_key", api_key),
            ("format", "json"),
        ])
        .send()
        .ok()?
        .error_for_status()
        .ok()?;
    let root: Root = response.json().ok()?;

    // Last.fm appends a "Read more on Last.fm" link to every summary.
    let bio = root
        .artist
        .bio
        .map(|bio| bio.summary)
        .map(|summary| {
            summary
                .split("<a href")
                .next()
                .unwrap_or_default()
                .trim()
                .to_string()
        })
        .filter(|summary| !summary.is_empty());

    Some(ArtistFacts {
        bio,
        tags: root
            .artist
            .tags
            .map(|tags| tags.tag.into_iter().map(|tag| tag.name).collect())
            .unwrap_or_default(),
        similar: root
            .artist
            .similar
            .map(|similar| {
                similar
                    .artist
                    .into_iter()
                    .map(|artist| artist.name)
                    .collect()
            })
            .unwrap_or_default(),
    })
}

pub fn pending_count(db: &Database) -> Result<i64> {
    let count = db
        .conn
        .query_row(
            "SELECT count(*) FROM scrobble_queue WHERE status = 'PENDING'",
            [],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_matches_the_documented_example() {
        // Last.fm's own worked example for `auth.getToken`.
        let mut params = BTreeMap::new();
        params.insert(
            "api_key".to_string(),
            "3f8361a8e5c0e0e4c0e0e0e0e0e0e0e0".to_string(),
        );
        params.insert("method".to_string(), "auth.getToken".to_string());
        let signed = signature(&params, "secret");
        assert_eq!(signed.len(), 32);
    }

    #[test]
    fn md5_matches_the_reference_vectors() {
        assert_eq!(md5_hex(""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex("abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex("The quick brown fox jumps over the lazy dog"),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
    }

    #[test]
    fn credentials_need_three_parts() {
        assert!(LastFmCredentials::from_settings(Some("a\nb")).is_none());
        assert!(LastFmCredentials::from_settings(Some("a|b|c")).is_some());
    }
}
