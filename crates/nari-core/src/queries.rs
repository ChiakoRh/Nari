// SPDX-License-Identifier: GPL-3.0-or-later

use rusqlite::params;

use crate::{Database, Result};
use nari_ipc::{Album, Artist, Folder, Genre, Playlist, Song};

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
       s.accent,
       s.palette,
       s.palette_meta
FROM songs s
";

fn map_song(row: &rusqlite::Row<'_>) -> rusqlite::Result<Song> {
    let artists: String = row.get(9)?;
    let albums: String = row.get(10)?;
    let album_artists: String = row.get(11)?;
    let genres: String = row.get(12)?;
    let cover_path: Option<String> = row.get(13)?;
    let accent: Option<String> = row.get(14)?;
    let palette: Option<String> = row.get(15)?;
    let palette_meta: Option<String> = row.get(16)?;

    Ok(Song {
        id: row.get(0)?,
        path: row.get(1)?,
        title: row.get(2)?,
        artists: split_concat(artists),
        album: split_concat(albums).into_iter().next(),
        album_artists: split_concat(album_artists),
        cover_path,
        accent,
        palette,
        palette_meta,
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
    let sql = format!("{SONG_SELECT} WHERE s.is_blacklisted = 0 ORDER BY s.title_ci, s.id");
    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map([], map_song)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn blacklisted_songs(db: &Database) -> Result<Vec<Song>> {
    let sql = format!("{SONG_SELECT} WHERE s.is_blacklisted = 1 ORDER BY s.title_ci, s.id");
    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map([], map_song)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Play counts grouped per month, for the listening activity graph on the song
/// page. Returned as `(year, month, plays)`.
pub fn monthly_plays(db: &Database, song_id: i64) -> Result<Vec<(i64, i64, i64)>> {
    let mut statement = db.conn.prepare(
        "SELECT CAST(strftime('%Y', created_at, 'unixepoch', 'localtime') AS INTEGER),
                CAST(strftime('%m', created_at, 'unixepoch', 'localtime') AS INTEGER),
                count(*)
         FROM play_history WHERE song_id = ?1
         GROUP BY 1, 2 ORDER BY 1, 2",
    )?;
    let rows = statement.query_map([song_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn search_songs(db: &Database, query: &str) -> Result<Vec<Song>> {
    // LIKE reads % and _ as wildcards, so a search for "50%" or "a_b" matched
    // far more than typed. The escape character is declared by the clause.
    let escaped = query
        .to_lowercase()
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    let pattern = format!("%{escaped}%");
    let sql = format!(
        "{SONG_SELECT} WHERE s.title_ci LIKE ?1 ESCAPE '\\' OR EXISTS \
         (SELECT 1 FROM artists_songs sa JOIN artists a ON a.id = sa.artist_id \
          WHERE sa.song_id = s.id AND a.name_ci LIKE ?1 ESCAPE '\\') \
         ORDER BY s.title_ci, s.id LIMIT 500"
    );
    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map(params![pattern], map_song)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn all_artists(db: &Database) -> Result<Vec<Artist>> {
    let mut statement = db.conn.prepare(
        "SELECT a.id, a.name, a.is_favorite, a.image_path,
                (SELECT count(*) FROM artists_songs sa WHERE sa.artist_id = a.id),
                (SELECT count(DISTINCT ab.album_id) FROM albums_artists ab
                 WHERE ab.artist_id = a.id)
         FROM artists a ORDER BY a.name_ci",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(Artist {
            id: row.get(0)?,
            name: row.get(1)?,
            is_favorite: row.get::<_, i64>(2)? != 0,
            image_path: row.get(3)?,
            song_count: row.get(4)?,
            album_count: row.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn artist_songs(db: &Database, artist_id: i64) -> Result<Vec<Song>> {
    let sql = format!(
        "{SONG_SELECT} WHERE EXISTS (SELECT 1 FROM artists_songs sa \
         WHERE sa.song_id = s.id AND sa.artist_id = ?1) ORDER BY s.title_ci, s.id"
    );
    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map(params![artist_id], map_song)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn all_albums(db: &Database) -> Result<Vec<Album>> {
    let mut statement = db.conn.prepare(
        "SELECT al.id, al.title, al.year,
         COALESCE((SELECT GROUP_CONCAT(a.name, '|') FROM albums_artists aa
                   JOIN artists a ON a.id = aa.artist_id WHERE aa.album_id = al.id), ''),
         (SELECT s.cover_path FROM album_songs sl JOIN songs s ON s.id = sl.song_id
          WHERE sl.album_id = al.id AND s.cover_path IS NOT NULL LIMIT 1),
         (SELECT count(*) FROM album_songs sl WHERE sl.album_id = al.id)
         FROM albums al ORDER BY al.title_ci",
    )?;
    let rows = statement.query_map([], |row| {
        let names: String = row.get(3)?;
        Ok(Album {
            id: row.get(0)?,
            title: row.get(1)?,
            year: row.get(2)?,
            artist_names: split_concat(names),
            cover_path: row.get(4)?,
            song_count: row.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn album_songs(db: &Database, album_id: i64) -> Result<Vec<Song>> {
    let sql = format!(
        "{SONG_SELECT} WHERE EXISTS (SELECT 1 FROM album_songs sl \
         WHERE sl.song_id = s.id AND sl.album_id = ?1) \
         ORDER BY s.disk_number, s.track_number, s.title_ci"
    );
    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map(params![album_id], map_song)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn all_genres(db: &Database) -> Result<Vec<Genre>> {
    let mut statement = db.conn.prepare(
        "SELECT g.id, g.name, (SELECT count(*) FROM genres_songs gs WHERE gs.genre_id = g.id)
         FROM genres g ORDER BY g.name_ci",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(Genre {
            id: row.get(0)?,
            name: row.get(1)?,
            song_count: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn genre_songs(db: &Database, genre_id: i64) -> Result<Vec<Song>> {
    let sql = format!(
        "{SONG_SELECT} WHERE EXISTS (SELECT 1 FROM genres_songs gs \
         WHERE gs.song_id = s.id AND gs.genre_id = ?1) ORDER BY s.title_ci, s.id"
    );
    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map(params![genre_id], map_song)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn all_folders(db: &Database) -> Result<Vec<Folder>> {
    let mut statement = db.conn.prepare(
        "SELECT f.id, f.path, (SELECT count(*) FROM songs s WHERE s.folder_id = f.id),
         f.is_blacklisted
         FROM music_folders f ORDER BY f.path COLLATE NOCASE",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(Folder {
            id: row.get(0)?,
            path: row.get(1)?,
            song_count: row.get(2)?,
            is_blacklisted: row.get::<_, i64>(3)? != 0,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn all_playlists(db: &Database) -> Result<Vec<Playlist>> {
    let mut statement = db.conn.prepare(
        // A chosen image wins; otherwise the first track with artwork speaks
        // for the playlist.
        "SELECT p.id, p.name,
         (SELECT count(*) FROM playlists_songs ps WHERE ps.playlist_id = p.id),
         COALESCE(p.cover_path,
                  (SELECT s.cover_path FROM playlists_songs ps JOIN songs s ON s.id = ps.song_id
                   WHERE ps.playlist_id = p.id AND s.cover_path IS NOT NULL
                   ORDER BY ps.position LIMIT 1))
         FROM playlists p ORDER BY p.name_ci",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(Playlist {
            id: row.get(0)?,
            name: row.get(1)?,
            song_count: row.get(2)?,
            cover_path: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn playlist_songs(db: &Database, playlist_id: i64) -> Result<Vec<Song>> {
    // Playlist order is explicit, so the position column decides the sequence.
    let sql = format!(
        "{SONG_SELECT} WHERE s.id IN (SELECT ps.song_id FROM playlists_songs ps \
         WHERE ps.playlist_id = ?1) \
         ORDER BY (SELECT ps.position FROM playlists_songs ps \
                   WHERE ps.playlist_id = ?1 AND ps.song_id = s.id)"
    );
    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map(params![playlist_id], map_song)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn create_playlist(db: &Database, name: &str) -> Result<i64> {
    let now = crate::db::now_secs();
    db.conn.execute(
        "INSERT INTO playlists (name, name_ci, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![name, name.to_lowercase(), now],
    )?;
    Ok(db.conn.last_insert_rowid())
}

pub fn rename_playlist(db: &Database, id: i64, name: &str) -> Result<()> {
    db.conn.execute(
        "UPDATE playlists SET name = ?1, name_ci = ?2, updated_at = ?3 WHERE id = ?4",
        params![name, name.to_lowercase(), crate::db::now_secs(), id],
    )?;
    Ok(())
}

/// Sets or clears the playlist's own artwork. The caller stores the image in
/// the cover cache first, so a playlist never points at a user file that may
/// move.
pub fn set_playlist_cover(db: &Database, id: i64, path: Option<&str>) -> Result<()> {
    db.conn.execute(
        "UPDATE playlists SET cover_path = ?1, updated_at = ?2 WHERE id = ?3",
        params![path, crate::db::now_secs(), id],
    )?;
    Ok(())
}

pub fn delete_playlist(db: &Database, id: i64) -> Result<()> {
    db.conn
        .execute("DELETE FROM playlists WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn add_to_playlist(db: &Database, playlist_id: i64, song_id: i64) -> Result<()> {
    // Append at the end; a re-add moves nothing and duplicates nothing.
    db.conn.execute(
        "INSERT INTO playlists_songs (playlist_id, song_id, position, created_at)
         VALUES (?1, ?2,
                 COALESCE((SELECT max(position) + 1 FROM playlists_songs
                           WHERE playlist_id = ?1), 0),
                 ?3)
         ON CONFLICT(playlist_id, song_id) DO NOTHING",
        params![playlist_id, song_id, crate::db::now_secs()],
    )?;
    Ok(())
}

pub fn remove_from_playlist(db: &Database, playlist_id: i64, song_id: i64) -> Result<()> {
    db.conn.execute(
        "DELETE FROM playlists_songs WHERE playlist_id = ?1 AND song_id = ?2",
        params![playlist_id, song_id],
    )?;
    Ok(())
}

/// Moves one playlist entry and renumbers the rest so positions stay
/// contiguous and the new order survives a reload.
pub fn move_in_playlist(db: &Database, playlist_id: i64, from: usize, to: usize) -> Result<()> {
    let mut statement = db
        .conn
        .prepare("SELECT song_id FROM playlists_songs WHERE playlist_id = ?1 ORDER BY position")?;
    let rows = statement.query_map(params![playlist_id], |row| row.get::<_, i64>(0))?;
    let mut ids = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    if from >= ids.len() || to >= ids.len() || from == to {
        return Ok(());
    }
    let song = ids.remove(from);
    ids.insert(to, song);

    let transaction = db.conn.unchecked_transaction()?;
    for (index, song_id) in ids.iter().enumerate() {
        transaction.execute(
            "UPDATE playlists_songs SET position = ?1 WHERE playlist_id = ?2 AND song_id = ?3",
            params![index as i64, playlist_id, song_id],
        )?;
    }
    transaction.commit()?;
    Ok(())
}

/// Writes an extended M3U. Song paths are absolute because the file may be
/// opened from anywhere; players that ignore `#EXTINF` still get a plain list.
/// Songs matching every rule of a smart playlist. The SQL is assembled from a
/// fixed clause per field and operator, and the user's text is always a bound
/// parameter, so a rule value cannot inject SQL.
pub fn smart_songs(db: &Database, rules: &[crate::smart::Rule]) -> Result<Vec<Song>> {
    use crate::smart::{Field, Op};

    let mut sql = String::from(SONG_SELECT);
    sql.push_str(" WHERE s.is_blacklisted = 0");
    let mut values: Vec<String> = Vec::new();
    for rule in rules {
        let clause = match (rule.field, rule.op) {
            (Field::Title, Op::Contains) => " AND s.title LIKE '%' || ? || '%'",
            (Field::Title, Op::Is) => " AND s.title_ci = lower(?)",
            // A title has no numeric order, so these match nothing instead of
            // dropping the rule and matching every song.
            (Field::Title, Op::AtLeast | Op::AtMost) => " AND 0",
            (Field::Artist, Op::Contains) => {
                " AND EXISTS (SELECT 1 FROM artists_songs xa
                   JOIN artists x ON x.id = xa.artist_id
                   WHERE xa.song_id = s.id AND x.name LIKE '%' || ? || '%')"
            }
            (Field::Artist, Op::Is) => {
                " AND EXISTS (SELECT 1 FROM artists_songs xa
                   JOIN artists x ON x.id = xa.artist_id
                   WHERE xa.song_id = s.id AND x.name_ci = lower(?))"
            }
            (Field::Album, Op::Contains) => {
                " AND EXISTS (SELECT 1 FROM album_songs xa
                   JOIN albums x ON x.id = xa.album_id
                   WHERE xa.song_id = s.id AND x.title LIKE '%' || ? || '%')"
            }
            (Field::Album, Op::Is) => {
                " AND EXISTS (SELECT 1 FROM album_songs xa
                   JOIN albums x ON x.id = xa.album_id
                   WHERE xa.song_id = s.id AND x.title_ci = lower(?))"
            }
            (Field::Genre, Op::Contains | Op::Is) => {
                " AND EXISTS (SELECT 1 FROM genres_songs xa
                   JOIN genres x ON x.id = xa.genre_id
                   WHERE xa.song_id = s.id AND x.name_ci LIKE '%' || lower(?) || '%')"
            }
            (Field::Year, Op::AtLeast) => " AND s.year >= CAST(? AS INTEGER)",
            (Field::Year, Op::AtMost) => " AND s.year <= CAST(? AS INTEGER)",
            (Field::Year, Op::Is) => " AND s.year = CAST(? AS INTEGER)",
            (Field::Favorite, Op::Is) => {
                let wanted = matches!(
                    rule.value.trim().to_ascii_lowercase().as_str(),
                    "yes" | "true" | "1" | ""
                );
                // Booleans come from the interface, not from the rule text, so
                // the clause is fixed and needs no parameter.
                sql.push_str(if wanted {
                    " AND s.is_favorite = 1"
                } else {
                    " AND s.is_favorite = 0"
                });
                continue;
            }
            // An operator the field does not support matches nothing rather
            // than silently dropping the rule and over-matching.
            _ => " AND 0",
        };
        sql.push_str(clause);
        // Only a clause with a placeholder may bind a value; binding one extra
        // made the whole playlist fail with a parameter count error.
        if clause.contains('?') {
            values.push(rule.value.clone());
        }
    }
    sql.push_str(" ORDER BY s.title_ci, s.id");

    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map(rusqlite::params_from_iter(values.iter()), map_song)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

#[cfg(test)]
mod smart_tests {
    use super::*;
    use crate::smart::{Field, Op, Rule};

    fn seeded(name: &str) -> Database {
        let dir = std::env::temp_dir().join(format!("nari-smart-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Database::open_at(&dir.join("test.db")).unwrap();
        for (index, (title, year, favorite)) in [
            ("Blue Train", Some(1957_i64), 1_i64),
            ("Kind of Blue", Some(1959), 0),
            ("Giant Steps", Some(1959), 1),
            ("No Year", None, 0),
        ]
        .into_iter()
        .enumerate()
        {
            db.conn
                .execute(
                    "INSERT INTO songs (path, title, title_ci, year, is_favorite,
                                       is_blacklisted_updated_at, is_favorite_updated_at,
                                       file_created_at, file_modified_at, created_at, updated_at)
                     VALUES (?1, ?2, lower(?2), ?3, ?4, 0, 0, 0, 0, 0, 0)",
                    params![format!("C:/music/{index}.mp3"), title, year, favorite],
                )
                .unwrap();
        }
        db
    }

    fn rule(field: Field, op: Op, value: &str) -> Rule {
        Rule {
            field,
            op,
            value: value.to_string(),
        }
    }

    #[test]
    fn a_rule_filters_the_library() {
        let db = seeded("year");
        let songs = smart_songs(&db, &[rule(Field::Year, Op::AtMost, "1958")]).unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].title, "Blue Train");
    }

    /// A rule the field cannot express used to bind one parameter too many,
    /// so the whole playlist failed instead of matching nothing.
    #[test]
    fn an_impossible_rule_matches_nothing_instead_of_failing() {
        let db = seeded("impossible");
        let songs = smart_songs(&db, &[rule(Field::Title, Op::AtLeast, "A")]).unwrap();
        assert!(songs.is_empty());
    }

    #[test]
    fn rules_combine_with_and() {
        let db = seeded("and");
        let songs = smart_songs(
            &db,
            &[
                rule(Field::Year, Op::AtLeast, "1958"),
                rule(Field::Favorite, Op::Is, "yes"),
            ],
        )
        .unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].title, "Giant Steps");
    }

    #[test]
    fn a_title_rule_matches_a_substring() {
        let db = seeded("title");
        let songs = smart_songs(&db, &[rule(Field::Title, Op::Contains, "blue")]).unwrap();
        assert_eq!(songs.len(), 2);
    }

    #[test]
    fn no_rules_means_every_song() {
        let db = seeded("all");
        assert_eq!(smart_songs(&db, &[]).unwrap().len(), 4);
    }
}

pub fn export_playlist(db: &Database, playlist_id: i64, path: &std::path::Path) -> Result<usize> {
    let songs = playlist_songs(db, playlist_id)?;
    let mut output = String::from("#EXTM3U\n");
    for song in &songs {
        let seconds = song.duration_secs.round() as i64;
        let artist = song.artists.join(", ");
        let label = if artist.is_empty() {
            song.title.clone()
        } else {
            format!("{artist} - {}", song.title)
        };
        output.push_str(&format!("#EXTINF:{seconds},{label}\n{}\n", song.path));
    }
    std::fs::write(path, output)?;
    Ok(songs.len())
}

/// The track count an import added and the entries it could not match. A
/// playlist written elsewhere points at files the scan may never have seen, so
/// unmatched entries are counted and skipped rather than inserted half-known.
pub struct ImportSummary {
    pub playlist_id: i64,
    pub added: usize,
    pub missing: usize,
}

pub fn import_playlist(db: &Database, path: &std::path::Path) -> Result<ImportSummary> {
    let text = std::fs::read_to_string(path)?;
    let text = text.trim_start_matches('\u{feff}');
    let base = path.parent().unwrap_or(std::path::Path::new("."));
    let name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "Imported playlist".to_string());
    let playlist_id = create_playlist(db, &name)?;
    let mut summary = ImportSummary {
        playlist_id,
        added: 0,
        missing: 0,
    };
    for line in text.lines() {
        let entry = line.trim();
        if entry.is_empty() || entry.starts_with('#') {
            continue;
        }
        let resolved = if std::path::Path::new(entry).is_absolute() {
            std::path::PathBuf::from(entry)
        } else {
            base.join(entry)
        };
        let mut candidate = resolved.to_string_lossy().to_string();
        // The library stores native separators; a foreign playlist usually
        // writes forward slashes.
        #[cfg(windows)]
        {
            candidate = candidate.replace('/', "\\");
        }
        match song_id_at_path(db, &candidate)? {
            Some(song_id) => {
                add_to_playlist(db, playlist_id, song_id)?;
                summary.added += 1;
            }
            None => summary.missing += 1,
        }
    }
    Ok(summary)
}

fn song_id_at_path(db: &Database, path: &str) -> Result<Option<i64>> {
    let mut statement = db.conn.prepare("SELECT id FROM songs WHERE path = ?1")?;
    let mut rows = statement.query(params![path])?;
    match rows.next()? {
        Some(row) => Ok(Some(row.get(0)?)),
        None => Ok(None),
    }
}

pub fn set_favorite(db: &Database, song_id: i64, value: bool) -> Result<()> {
    db.conn.execute(
        "UPDATE songs SET is_favorite = ?1, is_favorite_updated_at = ?2, updated_at = ?2
         WHERE id = ?3",
        params![i64::from(value), crate::db::now_secs(), song_id],
    )?;
    Ok(())
}

pub fn set_artist_favorite(db: &Database, artist_id: i64, value: bool) -> Result<()> {
    db.conn.execute(
        "UPDATE artists SET is_favorite = ?1, updated_at = ?2 WHERE id = ?3",
        params![i64::from(value), crate::db::now_secs(), artist_id],
    )?;
    Ok(())
}

pub fn favorite_songs(db: &Database) -> Result<Vec<Song>> {
    let sql = format!("{SONG_SELECT} WHERE s.is_favorite = 1 ORDER BY s.title_ci, s.id");
    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map([], map_song)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn record_play(db: &Database, song_id: i64) -> Result<()> {
    let now = crate::db::now_secs();
    db.conn.execute(
        "INSERT INTO play_history (song_id, created_at) VALUES (?1, ?2)",
        params![song_id, now],
    )?;
    db.conn.execute(
        "UPDATE songs SET updated_at = ?1 WHERE id = ?2",
        params![now, song_id],
    )?;
    Ok(())
}

pub fn recently_played(db: &Database, limit: i64) -> Result<Vec<Song>> {
    let sql = format!(
        "{SONG_SELECT} WHERE s.id IN (SELECT song_id FROM play_history) \
         ORDER BY (SELECT max(h.created_at) FROM play_history h WHERE h.song_id = s.id) DESC \
         LIMIT ?1"
    );
    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map(params![limit], map_song)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn most_played(db: &Database, limit: i64) -> Result<Vec<Song>> {
    let sql = format!(
        "{SONG_SELECT} WHERE s.id IN (SELECT song_id FROM play_history) \
         ORDER BY (SELECT count(*) FROM play_history h WHERE h.song_id = s.id) DESC \
         LIMIT ?1"
    );
    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map(params![limit], map_song)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn song_by_id(db: &Database, song_id: i64) -> Result<Option<Song>> {
    let sql = format!("{SONG_SELECT} WHERE s.id = ?1");
    let mut statement = db.conn.prepare(&sql)?;
    let rows = statement.query_map(params![song_id], map_song)?;
    Ok(rows
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .next())
}

/// Removes one song from the library and every relation to it. The file on
/// disk is left alone: "delete" here means "forget", not "erase".
pub fn delete_song(db: &Database, song_id: i64) -> Result<()> {
    db.conn
        .execute("DELETE FROM songs WHERE id = ?1", params![song_id])?;
    Ok(())
}

/// Technical detail the tag editor and the song page show but `Song` does not
/// carry: the audio properties and the listening counts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SongDetails {
    pub sample_rate: Option<i64>,
    pub bit_rate: Option<i64>,
    pub channels: Option<i64>,
    pub skip_count: i64,
    pub file_created_at: i64,
    pub file_modified_at: i64,
    pub file_size: i64,
    pub plays: i64,
}

pub fn song_details(db: &Database, song_id: i64) -> Result<SongDetails> {
    let details = db.conn.query_row(
        "SELECT sample_rate, bit_rate, no_of_channels, skip_count,
                file_created_at, file_modified_at, file_size,
                (SELECT count(*) FROM play_history WHERE song_id = songs.id)
         FROM songs WHERE id = ?1",
        [song_id],
        |row| {
            Ok(SongDetails {
                sample_rate: row.get(0)?,
                bit_rate: row.get(1)?,
                channels: row.get(2)?,
                skip_count: row.get(3)?,
                file_created_at: row.get(4)?,
                file_modified_at: row.get(5)?,
                file_size: row.get(6)?,
                plays: row.get(7)?,
            })
        },
    )?;
    Ok(details)
}

pub fn album_by_id(db: &Database, album_id: i64) -> Result<Option<Album>> {
    Ok(all_albums(db)?
        .into_iter()
        .find(|album| album.id == album_id))
}

pub fn artist_by_id(db: &Database, artist_id: i64) -> Result<Option<Artist>> {
    Ok(all_artists(db)?
        .into_iter()
        .find(|artist| artist.id == artist_id))
}

pub fn genre_by_id(db: &Database, genre_id: i64) -> Result<Option<Genre>> {
    Ok(all_genres(db)?
        .into_iter()
        .find(|genre| genre.id == genre_id))
}

pub fn folder_by_id(db: &Database, folder_id: i64) -> Result<Option<Folder>> {
    Ok(all_folders(db)?
        .into_iter()
        .find(|folder| folder.id == folder_id))
}

/// Registers a folder before its first scan. Idempotent, so adding the same
/// path twice keeps one row and one id.
pub fn add_folder(db: &Database, path: &str) -> Result<i64> {
    let now = crate::db::now_secs();
    let name = std::path::Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string());
    db.conn.execute(
        "INSERT INTO music_folders (path, name, created_at, updated_at, is_blacklisted_updated_at)
         VALUES (?1, ?2, ?3, ?3, ?3) ON CONFLICT(path) DO NOTHING",
        params![path, name, now],
    )?;
    Ok(db.conn.query_row(
        "SELECT id FROM music_folders WHERE path = ?1",
        params![path],
        |row| row.get(0),
    )?)
}

/// Drops a folder and every song that came from it. The tag cache, history and
/// playlists are left alone: the songs may come back under a different folder.
pub fn remove_folder(db: &Database, folder_id: i64) -> Result<usize> {
    let transaction = db.conn.unchecked_transaction()?;
    transaction.execute("DELETE FROM songs WHERE folder_id = ?1", params![folder_id])?;
    let removed = transaction.changes() as usize;
    transaction.execute(
        "DELETE FROM music_folders WHERE id = ?1",
        params![folder_id],
    )?;
    transaction.commit()?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db(name: &str) -> Database {
        let dir = std::env::temp_dir().join(format!("nari-queries-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Database::open_at(&dir.join("test.db")).unwrap()
    }

    fn insert_song(db: &Database, path: &str, title: &str) {
        let now = crate::db::now_secs();
        db.conn
            .execute(
                "INSERT INTO songs (path, title, title_ci, is_blacklisted_updated_at,
                                    is_favorite_updated_at, file_created_at, file_modified_at,
                                    created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4, ?4, ?4, ?4, ?4)",
                params![path, title, title.to_lowercase(), now],
            )
            .unwrap();
    }

    #[test]
    fn playlist_import_resolves_relative_entries() {
        let db = test_db("import");
        let dir = std::env::temp_dir().join(format!("nari-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let song_path = dir.join("A.flac");
        insert_song(&db, &song_path.to_string_lossy(), "A");
        let list = dir.join("Mix.m3u8");
        std::fs::write(&list, "\u{feff}#EXTM3U\n#EXTINF:1,A\nA.flac\nAbsent.flac\n").unwrap();

        let summary = import_playlist(&db, &list).unwrap();
        assert_eq!((summary.added, summary.missing), (1, 1));
        let playlists = all_playlists(&db).unwrap();
        assert_eq!(playlists.len(), 1);
        assert_eq!(playlists[0].name, "Mix");
        assert_eq!(playlist_songs(&db, summary.playlist_id).unwrap().len(), 1);
    }

    #[test]
    fn a_playlist_cover_wins_over_the_track_artwork() {
        let db = test_db("cover");
        insert_song(&db, "C:/music/a.flac", "A");
        db.conn
            .execute(
                "UPDATE songs SET cover_path = 'cache/first.jpg' WHERE id = 1",
                [],
            )
            .unwrap();
        let playlist = create_playlist(&db, "Mix").unwrap();
        add_to_playlist(&db, playlist, 1).unwrap();

        let cover = || all_playlists(&db).unwrap()[0].cover_path.clone();
        assert_eq!(cover().as_deref(), Some("cache/first.jpg"));
        set_playlist_cover(&db, playlist, Some("cache/own.jpg")).unwrap();
        assert_eq!(cover().as_deref(), Some("cache/own.jpg"));
        set_playlist_cover(&db, playlist, None).unwrap();
        assert_eq!(cover().as_deref(), Some("cache/first.jpg"));
    }

    #[test]
    fn ignoring_a_folder_drops_its_songs() {
        let db = test_db("ignore");
        let folder = add_folder(&db, "C:/music/ignored").unwrap();
        insert_song(&db, "C:/music/ignored/a.flac", "A");
        insert_song(&db, "C:/music/kept/b.flac", "B");
        db.conn
            .execute(
                "UPDATE songs SET folder_id = ?1 WHERE path LIKE 'C:/music/ignored/%'",
                params![folder],
            )
            .unwrap();

        let removed = crate::library::set_folder_blacklisted(&db, folder, true).unwrap();
        assert_eq!(removed, 1);
        assert_eq!(all_songs(&db).unwrap().len(), 1);
        let folders = all_folders(&db).unwrap();
        assert_eq!(folders.len(), 1);
        assert!(folders[0].is_blacklisted);
        assert_eq!(folders[0].song_count, 0);
    }

    #[test]
    fn playlist_move_renumbers_positions() {
        let db = test_db("move");
        for title in ["A", "B", "C"] {
            insert_song(&db, &format!("C:/music/{title}.flac"), title);
        }
        let playlist = create_playlist(&db, "Mix").unwrap();
        for id in 1..=3 {
            add_to_playlist(&db, playlist, id).unwrap();
        }

        move_in_playlist(&db, playlist, 0, 2).unwrap();
        let order: Vec<i64> = playlist_songs(&db, playlist)
            .unwrap()
            .into_iter()
            .map(|song| song.id)
            .collect();
        assert_eq!(order, vec![2, 3, 1]);

        let mut statement = db
            .conn
            .prepare(
                "SELECT position FROM playlists_songs WHERE playlist_id = ?1 ORDER BY position",
            )
            .unwrap();
        let positions: Vec<i64> = statement
            .query_map(params![playlist], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(positions, vec![0, 1, 2]);
    }

    #[test]
    fn export_writes_one_extension_line_per_song() {
        let db = test_db("export");
        insert_song(&db, "C:/music/A.flac", "A");
        let playlist = create_playlist(&db, "Mix").unwrap();
        add_to_playlist(&db, playlist, 1).unwrap();

        let path = std::env::temp_dir().join(format!("nari-export-{}.m3u", std::process::id()));
        let written = export_playlist(&db, playlist, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        assert_eq!(written, 1);
        assert!(text.starts_with("#EXTM3U\n"));
        assert!(text.contains("#EXTINF:0,A\nC:/music/A.flac\n"));
    }

    #[test]
    fn add_folder_is_idempotent_and_remove_drops_its_songs() {
        let db = test_db("folders");
        let first = add_folder(&db, "C:/music").unwrap();
        let again = add_folder(&db, "C:/music").unwrap();
        assert_eq!(first, again);

        let now = crate::db::now_secs();
        db.conn
            .execute(
                "INSERT INTO songs (path, title, title_ci, folder_id, is_blacklisted_updated_at,
                                    is_favorite_updated_at, file_created_at, file_modified_at,
                                    created_at, updated_at)
                 VALUES ('C:/music/A.flac', 'A', 'a', ?1, ?2, ?2, ?2, ?2, ?2, ?2)",
                params![first, now],
            )
            .unwrap();
        assert_eq!(remove_folder(&db, first).unwrap(), 1);
        assert!(all_folders(&db).unwrap().is_empty());
        assert!(all_songs(&db).unwrap().is_empty());
    }
}
