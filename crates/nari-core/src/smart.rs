// SPDX-License-Identifier: GPL-3.0-or-later

//! Smart playlists: a named list of rules that is evaluated against the
//! library. Nothing is stored per song, so editing a tag re-sorts the playlist
//! on the next frame with no rebuild.

use serde::{Deserialize, Serialize};

use crate::{db::now_secs, queries, Database, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Title,
    Artist,
    Album,
    Genre,
    Year,
    Favorite,
}

impl Field {
    pub const ALL: [Field; 6] = [
        Field::Title,
        Field::Artist,
        Field::Album,
        Field::Genre,
        Field::Year,
        Field::Favorite,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Field::Title => "Title",
            Field::Artist => "Artist",
            Field::Album => "Album",
            Field::Genre => "Genre",
            Field::Year => "Year",
            Field::Favorite => "Favorite",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Field::Title => "title",
            Field::Artist => "artist",
            Field::Album => "album",
            Field::Genre => "genre",
            Field::Year => "year",
            Field::Favorite => "favorite",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|field| field.id() == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Contains,
    Is,
    AtLeast,
    AtMost,
}

impl Op {
    pub fn label(self) -> &'static str {
        match self {
            Op::Contains => "contains",
            Op::Is => "is",
            Op::AtLeast => "at least",
            Op::AtMost => "at most",
        }
    }

    /// Whether the operator reads as a number rather than as text.
    pub fn is_numeric(self) -> bool {
        matches!(self, Op::AtLeast | Op::AtMost)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub field: Field,
    pub op: Op,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartPlaylist {
    pub id: i64,
    pub name: String,
    pub rules: Vec<Rule>,
}

impl SmartPlaylist {
    /// One line summary for the playlist tile, e.g. "Year at least 2015, Genre contains rock".
    pub fn describe(&self) -> String {
        if self.rules.is_empty() {
            return "Every song".to_string();
        }
        self.rules
            .iter()
            .map(|rule| {
                let value = if rule.field == Field::Favorite {
                    String::new()
                } else {
                    rule.value.clone()
                };
                format!("{} {} {}", rule.field.label(), rule.op.label(), value)
                    .trim_end()
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub fn all(db: &Database) -> Result<Vec<SmartPlaylist>> {
    let mut statement = db
        .conn
        .prepare("SELECT id, name, rules FROM smart_playlists ORDER BY name COLLATE NOCASE")?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let mut list = Vec::new();
    for row in rows {
        let (id, name, rules) = row?;
        // A row that no longer parses must not hide the whole page; it is
        // shown as an empty predicate instead.
        let rules = serde_json::from_str(&rules).unwrap_or_default();
        list.push(SmartPlaylist { id, name, rules });
    }
    Ok(list)
}

pub fn create(db: &Database, name: &str, rules: &[Rule]) -> Result<i64> {
    let rules = serde_json::to_string(rules)?;
    db.conn.execute(
        "INSERT INTO smart_playlists (name, rules, created_at) VALUES (?1, ?2, ?3)",
        rusqlite::params![name.trim(), rules, now_secs()],
    )?;
    Ok(db.conn.last_insert_rowid())
}

pub fn delete(db: &Database, id: i64) -> Result<()> {
    db.conn
        .execute("DELETE FROM smart_playlists WHERE id = ?1", [id])?;
    Ok(())
}

pub fn songs(db: &Database, rules: &[Rule]) -> Result<Vec<crate::ipc::Song>> {
    queries::smart_songs(db, rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(field: Field, op: Op, value: &str) -> Rule {
        Rule {
            field,
            op,
            value: value.to_string(),
        }
    }

    #[test]
    fn a_playlist_describes_its_rules_for_the_tile() {
        let playlist = SmartPlaylist {
            id: 1,
            name: "Old favourites".into(),
            rules: vec![
                rule(Field::Year, Op::AtMost, "1999"),
                rule(Field::Favorite, Op::Is, ""),
            ],
        };
        assert_eq!(
            playlist.describe(),
            "Year at most 1999, Favorite is".to_string()
        );
    }

    #[test]
    fn rules_survive_json() {
        let rules = vec![rule(Field::Genre, Op::Contains, "rock")];
        let json = serde_json::to_string(&rules).unwrap();
        assert!(json.contains("genre"));
        let restored: Vec<Rule> = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, rules);
    }

    #[test]
    fn a_playlist_round_trips_through_the_database() {
        let dir = std::env::temp_dir().join(format!("nari-smart-crud-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Database::open_at(&dir.join("test.db")).unwrap();
        let rules = vec![
            rule(Field::Year, Op::AtLeast, "2000"),
            rule(Field::Favorite, Op::Is, ""),
        ];
        let id = create(&db, "Recent favourites", &rules).unwrap();
        let stored = all(&db).unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].id, id);
        assert_eq!(stored[0].rules, rules);
        delete(&db, id).unwrap();
        assert!(all(&db).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
