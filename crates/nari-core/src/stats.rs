// SPDX-License-Identifier: GPL-3.0-or-later

//! Listening statistics: what was played, when, and how much.

use rusqlite::params;

use crate::{Database, Result};
use nari_ipc::{Album, Artist, DayPlays, Genre, ListeningTotals, Song, TopEntry};

/// Days with plays, oldest first. Days without any play are absent, so the
/// caller decides whether to draw gaps or pad them.
pub fn daily_plays(db: &Database, days: i64) -> Result<Vec<DayPlays>> {
    let mut statement = db.conn.prepare(
        "SELECT date(created_at, 'unixepoch', 'localtime') AS day, count(*)
         FROM play_history
         WHERE created_at >= strftime('%s', 'now') - ?1 * 86400
         GROUP BY day ORDER BY day",
    )?;
    let rows = statement.query_map(params![days], |row| {
        Ok(DayPlays {
            date: row.get(0)?,
            plays: row.get(1)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Plays per day over the last `days` days, empty days included. A chart
/// needs the zeroes: without them two distant days are joined by a straight
/// line that looks like steady listening in between.
pub fn daily_plays_window(db: &Database, days: i64) -> Result<Vec<DayPlays>> {
    let mut statement = db.conn.prepare(
        "WITH RECURSIVE window(day) AS (
             SELECT date('now', 'localtime', printf('-%d days', ?1))
             UNION ALL
             SELECT date(day, '+1 day') FROM window WHERE day < date('now', 'localtime')
         )
         SELECT window.day,
                (SELECT count(*) FROM play_history
                 WHERE date(created_at, 'unixepoch', 'localtime') = window.day)
         FROM window ORDER BY window.day",
    )?;
    let rows = statement.query_map(params![days - 1], |row| {
        Ok(DayPlays {
            date: row.get(0)?,
            plays: row.get(1)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Plays per hour of the day (0 to 23), for the "when do you listen" chart.
pub fn hour_histogram(db: &Database) -> Result<[i64; 24]> {
    let mut hours = [0i64; 24];
    let mut statement = db.conn.prepare(
        "SELECT CAST(strftime('%H', created_at, 'unixepoch', 'localtime') AS INTEGER),
                count(*)
         FROM play_history GROUP BY 1",
    )?;
    let rows = statement.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?;
    for row in rows {
        let (hour, plays) = row?;
        if (0..24).contains(&hour) {
            hours[hour as usize] = plays;
        }
    }
    Ok(hours)
}

pub fn totals(db: &Database) -> Result<ListeningTotals> {
    // Seconds are estimated from the length of each played song, not from the
    // time the app was open; history has no end timestamp to measure against.
    db.conn
        .query_row(
            "SELECT (SELECT count(*) FROM play_history),
                    (SELECT count(*) FROM songs WHERE is_blacklisted = 0),
                    (SELECT count(*) FROM artists),
                    (SELECT count(*) FROM albums),
                    (SELECT CAST(COALESCE(sum(s.duration), 0) AS INTEGER) FROM play_history h
                     JOIN songs s ON s.id = h.song_id),
                    (SELECT count(*) FROM songs WHERE is_favorite = 1)",
            [],
            |row| {
                Ok(ListeningTotals {
                    plays: row.get(0)?,
                    songs: row.get(1)?,
                    artists: row.get(2)?,
                    albums: row.get(3)?,
                    seconds_listened: row.get(4)?,
                    favorites: row.get(5)?,
                })
            },
        )
        .map_err(Into::into)
}

/// Most played artists. `plays` counts history rows, so an artist with ten
/// songs and one play each outranks one song played five times, which is what
/// the statistics page is asked to show.
pub fn top_artists(db: &Database, limit: i64) -> Result<Vec<TopEntry<Artist>>> {
    let mut statement = db.conn.prepare(
        "SELECT a.id, a.name, a.is_favorite, a.image_path,
                (SELECT count(*) FROM artists_songs sa WHERE sa.artist_id = a.id),
                (SELECT count(DISTINCT ab.album_id) FROM albums_artists ab
                 WHERE ab.artist_id = a.id),
                count(h.song_id) AS plays
         FROM play_history h
         JOIN artists_songs sa ON sa.song_id = h.song_id
         JOIN artists a ON a.id = sa.artist_id
         GROUP BY a.id ORDER BY plays DESC, a.name_ci LIMIT ?1",
    )?;
    let rows = statement.query_map(params![limit], |row| {
        Ok(TopEntry {
            item: Artist {
                id: row.get(0)?,
                name: row.get(1)?,
                is_favorite: row.get::<_, i64>(2)? != 0,
                image_path: row.get(3)?,
                song_count: row.get(4)?,
                album_count: row.get(5)?,
            },
            plays: row.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn top_albums(db: &Database, limit: i64) -> Result<Vec<TopEntry<Album>>> {
    let mut statement = db.conn.prepare(
        "SELECT al.id, al.title, al.year,
                COALESCE((SELECT GROUP_CONCAT(ar.name, '|') FROM albums_artists aa
                          JOIN artists ar ON ar.id = aa.artist_id
                          WHERE aa.album_id = al.id), ''),
                (SELECT s.cover_path FROM album_songs sl JOIN songs s ON s.id = sl.song_id
                 WHERE sl.album_id = al.id AND s.cover_path IS NOT NULL LIMIT 1),
                (SELECT count(*) FROM album_songs sl WHERE sl.album_id = al.id),
                count(h.song_id) AS plays
         FROM play_history h
         JOIN album_songs asl ON asl.song_id = h.song_id
         JOIN albums al ON al.id = asl.album_id
         GROUP BY al.id ORDER BY plays DESC, al.title_ci LIMIT ?1",
    )?;
    let rows = statement.query_map(params![limit], |row| {
        let names: String = row.get(3)?;
        Ok(TopEntry {
            item: Album {
                id: row.get(0)?,
                title: row.get(1)?,
                year: row.get(2)?,
                artist_names: names
                    .split('|')
                    .filter(|part| !part.is_empty())
                    .map(str::to_string)
                    .collect(),
                cover_path: row.get(4)?,
                song_count: row.get(5)?,
            },
            plays: row.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn top_genres(db: &Database, limit: i64) -> Result<Vec<TopEntry<Genre>>> {
    let mut statement = db.conn.prepare(
        "SELECT g.id, g.name,
                (SELECT count(*) FROM genres_songs gs WHERE gs.genre_id = g.id),
                count(h.song_id) AS plays
         FROM play_history h
         JOIN genres_songs gs ON gs.song_id = h.song_id
         JOIN genres g ON g.id = gs.genre_id
         GROUP BY g.id ORDER BY plays DESC, g.name_ci LIMIT ?1",
    )?;
    let rows = statement.query_map(params![limit], |row| {
        Ok(TopEntry {
            item: Genre {
                id: row.get(0)?,
                name: row.get(1)?,
                song_count: row.get(2)?,
            },
            plays: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Locally similar songs: same album weighs most, then same artist, then a
/// shared genre, then proximity in the same folder. No network call, so it
/// answers instantly for an offline library.
pub fn similar_songs(db: &Database, song_id: i64, limit: i64) -> Result<Vec<Song>> {
    let mut statement = db.conn.prepare(
        "SELECT s.id, s.path, s.title, s.duration, s.track_number, s.disk_number, s.year,
                s.is_favorite, s.is_blacklisted,
                COALESCE((SELECT GROUP_CONCAT(a.name, '|') FROM artists_songs sa
                          JOIN artists a ON a.id = sa.artist_id WHERE sa.song_id = s.id), ''),
                COALESCE((SELECT GROUP_CONCAT(al.title, '|') FROM album_songs sl
                          JOIN albums al ON al.id = sl.album_id WHERE sl.song_id = s.id), ''),
                COALESCE((SELECT GROUP_CONCAT(name, '|') FROM (
                            SELECT DISTINCT ar.name FROM album_songs sl
                            JOIN albums_artists ab ON ab.album_id = sl.album_id
                            JOIN artists ar ON ar.id = ab.artist_id
                            WHERE sl.song_id = s.id)), ''),
                COALESCE((SELECT GROUP_CONCAT(g.name, '|') FROM genres_songs sg
                          JOIN genres g ON g.id = sg.genre_id WHERE sg.song_id = s.id), ''),
                s.cover_path, s.accent, s.palette, s.palette_meta,
                   (SELECT count(*) FROM album_songs x
                    WHERE x.song_id = s.id
                      AND x.album_id IN (SELECT album_id FROM album_songs WHERE song_id = ?1))
                 * 4
                 + (SELECT count(*) FROM artists_songs x
                    WHERE x.song_id = s.id
                      AND x.artist_id IN (SELECT artist_id FROM artists_songs WHERE song_id = ?1))
                 * 3
                 + (SELECT count(*) FROM genres_songs x
                    WHERE x.song_id = s.id
                      AND x.genre_id IN (SELECT genre_id FROM genres_songs WHERE song_id = ?1))
                 * 2
                 + (SELECT CASE WHEN s.folder_id = f.folder_id THEN 1 ELSE 0 END
                    FROM songs f WHERE f.id = ?1) AS score
         FROM songs s
         WHERE s.id != ?1 AND s.is_blacklisted = 0
         ORDER BY score DESC, s.title_ci LIMIT ?2",
    )?;
    let rows = statement.query_map(params![song_id, limit], map_song_stat)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn split(value: String) -> Vec<String> {
    value
        .split('|')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn map_song_stat(row: &rusqlite::Row<'_>) -> rusqlite::Result<Song> {
    let albums = split(row.get(10)?);
    Ok(Song {
        id: row.get(0)?,
        path: row.get(1)?,
        title: row.get(2)?,
        artists: split(row.get(9)?),
        album: albums.into_iter().next(),
        album_artists: split(row.get(11)?),
        cover_path: row.get(13)?,
        accent: row.get(14)?,
        palette: row.get(15)?,
        palette_meta: row.get(16)?,
        genres: split(row.get(12)?),
        duration_secs: row.get(3)?,
        track_number: row.get(4)?,
        disk_number: row.get(5)?,
        year: row.get(6)?,
        is_favorite: row.get::<_, i64>(7)? != 0,
        is_blacklisted: row.get::<_, i64>(8)? != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db(name: &str) -> Database {
        let dir = std::env::temp_dir().join(format!("nari-stats-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Database::open_at(&dir.join("test.db")).unwrap()
    }

    #[test]
    fn empty_library_reports_zeroes() {
        let db = test_db("empty");
        let totals = totals(&db).unwrap();
        assert_eq!(totals.plays, 0);
        assert_eq!(totals.seconds_listened, 0);
        assert!(daily_plays(&db, 30).unwrap().is_empty());
        assert_eq!(hour_histogram(&db).unwrap(), [0; 24]);
        assert!(top_artists(&db, 5).unwrap().is_empty());
        assert!(top_albums(&db, 5).unwrap().is_empty());
        assert!(top_genres(&db, 5).unwrap().is_empty());
        assert!(similar_songs(&db, 1, 5).unwrap().is_empty());
    }

    #[test]
    fn plays_are_counted_per_day_and_per_hour() {
        let db = test_db("plays");
        let now = crate::db::now_secs();
        db.conn
            .execute(
                "INSERT INTO songs (path, title, title_ci, duration, is_blacklisted_updated_at,
                                    is_favorite_updated_at, file_created_at, file_modified_at,
                                    created_at, updated_at)
                 VALUES ('C:/music/A.flac', 'A', 'a', 200, ?1, ?1, ?1, ?1, ?1, ?1)",
                params![now],
            )
            .unwrap();
        for _ in 0..3 {
            db.conn
                .execute(
                    "INSERT INTO play_history (song_id, created_at) VALUES (1, ?1)",
                    params![now],
                )
                .unwrap();
        }

        let days = daily_plays(&db, 30).unwrap();
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].plays, 3);

        // The filled window keeps the empty days so the chart can draw them.
        let window = daily_plays_window(&db, 30).unwrap();
        assert_eq!(window.len(), 30);
        assert_eq!(window.last().map(|day| day.plays), Some(3));
        assert!(window[..29].iter().all(|day| day.plays == 0));
        assert_eq!(hour_histogram(&db).unwrap().iter().sum::<i64>(), 3);

        let totals = totals(&db).unwrap();
        assert_eq!(totals.plays, 3);
        assert_eq!(totals.seconds_listened, 600);
    }

    #[test]
    fn similar_songs_prefer_the_same_artist() {
        let db = test_db("similar");
        let now = crate::db::now_secs();
        for title in ["A", "B", "C"] {
            db.conn
                .execute(
                    "INSERT INTO songs (path, title, title_ci, is_blacklisted_updated_at,
                                        is_favorite_updated_at, file_created_at, file_modified_at,
                                        created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?4, ?4, ?4, ?4, ?4)",
                    params![
                        format!("C:/music/{title}.flac"),
                        title,
                        title.to_lowercase(),
                        now
                    ],
                )
                .unwrap();
        }
        db.conn
            .execute(
                "INSERT INTO artists (name, name_ci, created_at, updated_at)
                 VALUES ('Singer', 'singer', ?1, ?1)",
                params![now],
            )
            .unwrap();
        // A and C share the artist, B has none.
        for song_id in [1, 3] {
            db.conn
                .execute(
                    "INSERT INTO artists_songs (artist_id, song_id, created_at)
                     VALUES (1, ?1, ?2)",
                    params![song_id, now],
                )
                .unwrap();
        }

        let similar = similar_songs(&db, 1, 10).unwrap();
        assert_eq!(similar.len(), 2);
        assert_eq!(similar[0].title, "C");
    }
}
