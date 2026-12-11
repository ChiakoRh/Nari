// SPDX-License-Identifier: GPL-3.0-or-later

//! Artist artwork and biography from the network.
//!
//! Artwork comes from Deezer, which needs no key. Biography, tags and similar
//! artists come from Last.fm, which does need one; without a key that half is
//! skipped and the artwork is still fetched.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::http;
use crate::{Database, Result};

const DEEZER_BASE: &str = "https://api.deezer.com";
const LASTFM_BASE: &str = "https://ws.audioscrobbler.com/2.0/";

#[derive(Debug, Deserialize)]
struct DeezerSearch {
    #[serde(default)]
    data: Vec<DeezerArtist>,
}

#[derive(Debug, Deserialize)]
struct DeezerArtist {
    #[serde(default)]
    name: String,
    #[serde(default)]
    picture_medium: String,
    #[serde(default)]
    picture_big: String,
    #[serde(default)]
    picture_xl: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArtistInfo {
    pub bio: Option<String>,
    pub tags: Vec<String>,
    pub similar: Vec<String>,
}

/// Case and punctuation blind comparison, so `星街すいせい` still matches its
/// Deezer entry and `Ado` does not match `Adorable`.
fn names_match_clean(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn names_match(a: &str, b: &str) -> bool {
    names_match_clean(a) == names_match_clean(b)
}

/// Deezer answers with a grey silhouette when it has no photo of the artist,
/// under a URL whose hash segment is either empty (`/images/artist//1000x1000`)
/// or the MD5 of the empty string. Every real picture carries another hash.
fn is_placeholder_picture(url: &str) -> bool {
    /// MD5 of the empty string, which is what Deezer puts in the hash slot of
    /// the silhouette it serves for artists it has no photo of.
    const EMPTY_HASH: &str = "d41d8cd98f00b204e9800998ecf8427e";
    let mut segments = url.split('/');
    segments
        .find(|segment| *segment == "artist")
        .and_then(|_| segments.next())
        .map_or(true, |hash| hash.is_empty() || hash == EMPTY_HASH)
}

/// Tag rows for compilations, untagged files and folders are not people.
/// Searching Deezer for them returns a stranger who happens to carry the name.
fn is_person(name: &str) -> bool {
    const NOT_A_PERSON: [&str; 6] = [
        "",
        "unknown",
        "unknownartist",
        "various",
        "variousartists",
        "variousartist",
    ];
    !NOT_A_PERSON.contains(&names_match_clean(name).as_str())
}

/// One picture the picker can offer: where it came from, whose photo the source
/// returned, and where the image lives.
#[derive(Debug, Clone, PartialEq)]
pub struct PhotoCandidate {
    pub source: &'static str,
    /// The artist name the source answered with. The wrong photo is usually
    /// the wrong artist, so the picker shows this under every thumbnail.
    pub label: String,
    pub url: String,
}

fn deezer_search(client: &reqwest::blocking::Client, name: &str) -> Vec<DeezerArtist> {
    let Ok(response) = client
        .get(format!("{DEEZER_BASE}/search/artist"))
        .query(&[("q", name)])
        .send()
    else {
        return Vec::new();
    };
    let Ok(response) = response.error_for_status() else {
        return Vec::new();
    };
    let Ok(search) = response.json::<DeezerSearch>() else {
        return Vec::new();
    };
    search.data
}

fn best_picture(artist: &DeezerArtist) -> Option<String> {
    for url in [
        &artist.picture_xl,
        &artist.picture_big,
        &artist.picture_medium,
    ] {
        if !url.is_empty() && !is_placeholder_picture(url) {
            return Some(url.clone());
        }
    }
    None
}

fn artist_image_url(client: &reqwest::blocking::Client, name: &str) -> Option<String> {
    let artists = deezer_search(client, name);
    let artist = artists
        .iter()
        .find(|candidate| names_match(&candidate.name, name))?;
    best_picture(artist)
}

/// A free lead image from Wikipedia. English and Japanese are both tried
/// because a Japanese artist often has an article in one and not the other.
/// Coverage is patchy: a photo Wikipedia cannot host freely has no lead image,
/// so a name that returns nothing simply contributes no row to the picker.
fn wikipedia_picture(
    client: &reqwest::blocking::Client,
    lang: &str,
    name: &str,
    source: &'static str,
) -> Option<PhotoCandidate> {
    #[derive(Deserialize)]
    struct Thumbnail {
        #[serde(default)]
        source: String,
    }
    #[derive(Deserialize)]
    struct Page {
        #[serde(default)]
        title: String,
        #[serde(default)]
        thumbnail: Option<Thumbnail>,
    }
    #[derive(Deserialize)]
    struct Query {
        #[serde(default)]
        pages: std::collections::HashMap<String, Page>,
    }
    #[derive(Deserialize)]
    struct Root {
        query: Option<Query>,
    }

    let response = client
        .get(format!("https://{lang}.wikipedia.org/w/api.php"))
        .query(&[
            ("action", "query"),
            ("prop", "pageimages"),
            ("piprop", "thumbnail"),
            ("pithumbsize", "640"),
            ("pilicense", "any"),
            ("format", "json"),
            ("redirects", "1"),
            ("titles", name),
        ])
        .send()
        .ok()?
        .error_for_status()
        .ok()?;
    let root: Root = response.json().ok()?;
    let page = root.query?.pages.into_values().next()?;
    let url = page.thumbnail?.source;
    if url.is_empty() {
        return None;
    }
    Some(PhotoCandidate {
        source,
        label: page.title,
        url,
    })
}

/// Every picture the free sources offer, for the picker. Deezer contributes
/// several because the usual wrong photo is a wrong artist with a similar
/// name; Wikipedia adds one where it holds a free image. Exact name matches
/// come first so the likely right answer is the leftmost tile.
pub fn artist_photo_candidates(name: &str) -> Result<Vec<PhotoCandidate>> {
    let mut photos = Vec::new();
    if !is_person(name) {
        return Ok(photos);
    }
    let client = http::client()?;

    let mut artists = deezer_search(&client, name);
    artists.sort_by_key(|artist| !names_match(&artist.name, name));
    for artist in artists.iter().take(6) {
        if let Some(url) = best_picture(artist) {
            photos.push(PhotoCandidate {
                source: "Deezer",
                label: artist.name.clone(),
                url,
            });
        }
    }

    for (lang, source) in [("en", "Wikipedia"), ("ja", "Wikipedia (ja)")] {
        if let Some(photo) = wikipedia_picture(&client, lang, name, source) {
            photos.push(photo);
        }
    }

    let mut seen = std::collections::HashSet::new();
    photos.retain(|photo| seen.insert(photo.url.clone()));
    Ok(photos)
}

/// Writes a square thumbnail for the picker and returns its path. The index is
/// part of the name so a second search replaces the tiles of the first.
pub fn save_photo_preview(artist_id: i64, index: usize, bytes: &[u8]) -> Option<PathBuf> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let thumb = decoded.resize_to_fill(160, 160, image::imageops::FilterType::Lanczos3);
    let dir = picks_dir()?;
    let path = dir.join(preview_name(artist_id, index));
    thumb.save(&path).ok()?;
    Some(path)
}

/// Picker thumbnails live apart from the artist pictures so they can be swept
/// without touching a real photo.
fn picks_dir() -> Option<PathBuf> {
    crate::paths::ensure_dirs().ok()?;
    let dir = crate::paths::cover_cache_dir().join("picks");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

fn preview_name(artist_id: i64, index: usize) -> String {
    format!("artist-{artist_id}-pick-{index}.jpg")
}

/// Downloads each candidate and writes a picker thumbnail for it. One client
/// for the batch; a candidate whose download or decode failed is dropped
/// rather than drawn as an empty tile.
pub fn photo_previews(
    artist_id: i64,
    candidates: Vec<PhotoCandidate>,
) -> Vec<(PhotoCandidate, PathBuf)> {
    let Ok(client) = http::client() else {
        return Vec::new();
    };
    // The previous open left one tile per candidate it got that time; a shorter
    // answer now would otherwise keep showing the leftovers.
    if let Some(dir) = picks_dir() {
        let prefix = format!("artist-{artist_id}-pick-");
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                if entry.file_name().to_string_lossy().starts_with(&prefix) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
    candidates
        .into_iter()
        .enumerate()
        .filter_map(|(index, candidate)| {
            let bytes = download(&client, &candidate.url)?;
            let path = save_photo_preview(artist_id, index, &bytes)?;
            Some((candidate, path))
        })
        .collect()
}

/// Downloads one candidate and makes it the artist's picture. The file carries
/// the timestamp because the image cache is keyed by path, and the previous
/// file is removed once the row points at the new one.
pub fn apply_artist_photo(db: &Database, artist_id: i64, url: &str) -> Result<bool> {
    let client = http::client()?;
    let Some(bytes) = download(&client, url) else {
        return Ok(false);
    };
    apply_photo_bytes(db, artist_id, &bytes)
}

/// The same, for a picture the listener already has on disk. A file that is not
/// an image the decoder accepts leaves the artist untouched.
pub fn apply_artist_photo_file(db: &Database, artist_id: i64, source: &Path) -> Result<bool> {
    let Ok(bytes) = std::fs::read(source) else {
        return Ok(false);
    };
    apply_photo_bytes(db, artist_id, &bytes)
}

fn apply_photo_bytes(db: &Database, artist_id: i64, bytes: &[u8]) -> Result<bool> {
    let Some(decoded) = image::load_from_memory(bytes).ok() else {
        return Ok(false);
    };
    let thumb = decoded.resize_to_fill(320, 320, image::imageops::FilterType::Lanczos3);
    crate::paths::ensure_dirs()?;
    let path = crate::paths::cover_cache_dir()
        .join(format!("artist-{artist_id}-{}.jpg", crate::db::now_secs()));
    if thumb.save(&path).is_err() {
        return Ok(false);
    }
    let previous: Option<String> = db
        .conn
        .query_row(
            "SELECT image_path FROM artists WHERE id = ?1",
            [artist_id],
            |row| row.get(0),
        )
        .unwrap_or(None);
    db.conn.execute(
        "UPDATE artists SET image_path = ?1, updated_at = ?2 WHERE id = ?3",
        rusqlite::params![
            path.to_string_lossy().to_string(),
            crate::db::now_secs(),
            artist_id
        ],
    )?;
    if let Some(previous) = previous {
        let previous = PathBuf::from(previous);
        if previous != path && previous.parent() == Some(crate::paths::cover_cache_dir().as_path())
        {
            let _ = std::fs::remove_file(previous);
        }
    }
    Ok(true)
}

fn download(client: &reqwest::blocking::Client, url: &str) -> Option<Vec<u8>> {
    let bytes = client
        .get(url)
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .bytes()
        .ok()?;
    Some(bytes.to_vec())
}

/// Square JPEG so the circular avatar does not need a runtime crop.
fn save_artist_image(artist_id: i64, bytes: &[u8]) -> Option<PathBuf> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let thumb = decoded.resize_to_fill(320, 320, image::imageops::FilterType::Lanczos3);
    crate::paths::ensure_dirs().ok()?;
    let path = crate::paths::cover_cache_dir().join(format!("artist-{artist_id}.jpg"));
    thumb.save(&path).ok()?;
    Some(path)
}

fn lastfm_info(
    client: &reqwest::blocking::Client,
    name: &str,
    api_key: &str,
) -> Option<ArtistInfo> {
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

    let response = client
        .get(LASTFM_BASE)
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

    Some(ArtistInfo {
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

/// Fetches what is missing for one artist and stores it. Artwork is stored as
/// a file path on the artist row; bio and similar artists as text.
pub fn enrich_artist(db: &Database, artist_id: i64, lastfm_key: Option<&str>) -> Result<()> {
    let (name, has_image): (String, bool) = db.conn.query_row(
        "SELECT name, image_path IS NOT NULL FROM artists WHERE id = ?1",
        [artist_id],
        |row| Ok((row.get(0)?, row.get::<_, i64>(1)? != 0)),
    )?;

    let client = http::client()?;

    if !has_image && is_person(&name) {
        if let Some(url) = artist_image_url(&client, &name) {
            if let Some(bytes) = download(&client, &url) {
                if let Some(path) = save_artist_image(artist_id, &bytes) {
                    db.conn.execute(
                        "UPDATE artists SET image_path = ?1, updated_at = ?2 WHERE id = ?3",
                        rusqlite::params![
                            path.to_string_lossy().to_string(),
                            crate::db::now_secs(),
                            artist_id
                        ],
                    )?;
                }
            }
        }
    }

    if let Some(key) = lastfm_key {
        if let Some(info) = lastfm_info(&client, &name, key) {
            let similar = serde_json::to_string(&info.similar).unwrap_or_default();
            db.conn.execute(
                "UPDATE artists SET bio = ?1, similar = ?2, updated_at = ?3 WHERE id = ?4",
                rusqlite::params![info.bio, similar, crate::db::now_secs(), artist_id],
            )?;
        }
    }

    Ok(())
}

#[derive(Debug, Deserialize)]
struct DeezerAlbumSearch {
    #[serde(default)]
    data: Vec<DeezerAlbum>,
}

#[derive(Debug, Deserialize)]
struct DeezerAlbum {
    #[serde(default)]
    title: String,
    #[serde(default)]
    cover_xl: String,
    #[serde(default)]
    cover_big: String,
}

fn album_image_url(
    client: &reqwest::blocking::Client,
    title: &str,
    artist: &str,
) -> Option<String> {
    let query = format!("{artist} {title}");
    let response = client
        .get(format!("{DEEZER_BASE}/search/album"))
        .query(&[("q", query.as_str())])
        .send()
        .ok()?
        .error_for_status()
        .ok()?;
    let search: DeezerAlbumSearch = response.json().ok()?;

    // The first hit is sometimes a compilation or a karaoke version, so a
    // title that matches the album we know wins over the first result.
    let wanted = title.to_lowercase();
    let album = search
        .data
        .iter()
        .find(|album| {
            let found = album.title.to_lowercase();
            found.contains(&wanted) || wanted.contains(&found)
        })
        .or_else(|| search.data.first())?;

    for url in [&album.cover_xl, &album.cover_big] {
        if !url.is_empty() {
            return Some(url.clone());
        }
    }
    None
}

/// Fetches artwork for albums whose songs carry no embedded picture.
pub fn fetch_missing_covers(db: &Database) -> Result<u64> {
    let albums: Vec<(i64, String, String)> = {
        let mut statement = db.conn.prepare(
            "SELECT al.id, al.title,
                    COALESCE((SELECT GROUP_CONCAT(a.name, ', ') FROM albums_artists aa
                              JOIN artists a ON a.id = aa.artist_id WHERE aa.album_id = al.id), '')
             FROM albums al
             WHERE NOT EXISTS (SELECT 1 FROM album_songs sl
                               JOIN songs s ON s.id = sl.song_id
                               WHERE sl.album_id = al.id AND s.cover_path IS NOT NULL)",
        )?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let client = http::client()?;
    let mut fetched = 0;
    for (album_id, title, artist) in albums {
        let Some(url) = album_image_url(&client, &title, &artist) else {
            continue;
        };
        let Some(bytes) = download(&client, &url) else {
            continue;
        };
        let Some((path, accent)) = crate::artwork::save_cover_bytes(&bytes) else {
            continue;
        };
        db.conn.execute(
            "UPDATE songs SET cover_path = ?1, accent = ?2
             WHERE id IN (SELECT song_id FROM album_songs WHERE album_id = ?3)",
            rusqlite::params![path, accent, album_id],
        )?;
        fetched += 1;
    }
    Ok(fetched)
}

/// Fetches a photo for every artist that still has none. The artist page offers
/// this for one artist; this runs over the whole library after a scan, because
/// otherwise a new artist stays a placeholder until someone opens its page.
pub fn fetch_missing_artist_images(db: &Database) -> Result<u64> {
    let artists: Vec<(i64, String)> = {
        let mut statement = db
            .conn
            .prepare("SELECT id, name FROM artists WHERE image_path IS NULL ORDER BY id")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    if artists.is_empty() {
        return Ok(0);
    }
    let client = http::client()?;
    let mut fetched = 0;
    for (artist_id, name) in artists {
        if !is_person(&name) {
            continue;
        }
        let Some(url) = artist_image_url(&client, &name) else {
            continue;
        };
        let Some(bytes) = download(&client, &url) else {
            continue;
        };
        let Some(path) = save_artist_image(artist_id, &bytes) else {
            continue;
        };
        db.conn.execute(
            "UPDATE artists SET image_path = ?1, updated_at = ?2 WHERE id = ?3",
            rusqlite::params![
                path.to_string_lossy().to_string(),
                crate::db::now_secs(),
                artist_id
            ],
        )?;
        fetched += 1;
    }
    Ok(fetched)
}

pub fn artist_bio(db: &Database, artist_id: i64) -> Result<Option<String>> {
    let bio = db.conn.query_row(
        "SELECT bio FROM artists WHERE id = ?1",
        [artist_id],
        |row| row.get::<_, Option<String>>(0),
    )?;
    Ok(bio)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deezer_placeholder_picture_is_rejected() {
        // The shape Deezer serves for an artist it has no photo of.
        assert!(is_placeholder_picture(
            "https://cdn-images.dzcdn.net/images/artist//1000x1000-000000-80-0-0.jpg"
        ));
        // Ano's real row: a hash is present, but it is the MD5 of nothing.
        assert!(is_placeholder_picture(
            "https://cdn-images.dzcdn.net/images/artist/d41d8cd98f00b204e9800998ecf8427e/1000x1000-000000-80-0-0.jpg"
        ));
        assert!(!is_placeholder_picture(
            "https://cdn-images.dzcdn.net/images/artist/38a1a9152acf988028d10d989701a83c/1000x1000-000000-80-0-0.jpg"
        ));
    }

    #[test]
    fn placeholder_names_are_not_looked_up() {
        assert!(!is_person("Unknown Artist"));
        assert!(!is_person("unknown_artist"));
        assert!(!is_person("Various Artists"));
        assert!(!is_person("  "));
        assert!(is_person("Ado"));
        assert!(is_person("King Gnu"));
    }

    #[test]
    fn names_match_ignores_case_and_punctuation() {
        assert!(names_match("Ado", "ado"));
        assert!(names_match("YOASOBI", "Yoasobi"));
        assert!(!names_match("Ado", "Adorable"));
    }
}
