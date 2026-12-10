// SPDX-License-Identifier: GPL-3.0-or-later

use rusqlite::Connection;

use crate::{paths, Result};

pub struct Database {
    pub conn: Connection,
}

impl Database {
    pub fn open() -> Result<Self> {
        paths::ensure_dirs()?;
        Self::open_at(&paths::database_path())
    }

    pub fn open_at(path: &std::path::Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        conn.execute_batch(include_str!("db/schema.sql"))?;
        let _ = conn.execute("ALTER TABLE songs ADD COLUMN cover_path TEXT", []);
        let _ = conn.execute("ALTER TABLE songs ADD COLUMN accent TEXT", []);
        let _ = conn.execute("ALTER TABLE artists ADD COLUMN image_path TEXT", []);
        let _ = conn.execute("ALTER TABLE artists ADD COLUMN bio TEXT", []);
        let _ = conn.execute("ALTER TABLE artists ADD COLUMN similar TEXT", []);
        let _ = conn.execute("ALTER TABLE playlists ADD COLUMN cover_path TEXT", []);
        Ok(Self { conn })
    }
}

pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_creates_all_tables() {
        let dir = std::env::temp_dir().join(format!("nari-db-test-{}", std::process::id()));
        let db = Database::open_at(&dir.join("test.db")).unwrap();
        let count: i64 = db
            .conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(count >= 25, "only {count} tables were created");
    }
}
