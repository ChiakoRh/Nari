// SPDX-License-Identifier: GPL-3.0-or-later

//! The six-role rule applied to the real library, next to what the app would
//! paint. A regression check for the rule, not a product feature.
//!
//! Prints `id|room|accent|light|saturation|lightness|median|neutral`, on the
//! cached 320 px cover the app actually uses.

fn main() {
    let db = match nari_core::Database::open() {
        Ok(db) => db,
        Err(error) => {
            eprintln!("database: {error}");
            return;
        }
    };
    let rows: Vec<(i64, String, String)> = {
        let mut statement = match db.conn.prepare(
            "SELECT id, title, COALESCE(cover_path, '') FROM songs
             WHERE cover_path IS NOT NULL ORDER BY id",
        ) {
            Ok(statement) => statement,
            Err(error) => {
                eprintln!("query: {error}");
                return;
            }
        };
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .and_then(|rows| rows.collect())
            .unwrap_or_default()
    };
    for (id, title, path) in rows {
        let Ok(image) = image::open(&path) else {
            println!("{id}|unreadable|{title}");
            continue;
        };
        let analysis = nari_core::palette::analyse(&image);
        let roles = nari_core::palette::roles(&analysis);
        let hex = |rgb: (u8, u8, u8)| format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2);
        let room = nari_core::palette::hsl_to_hex(roles.hue, roles.saturation, roles.lightness);
        let accent = roles.accent.map(hex).unwrap_or_else(|| "-".to_string());
        println!(
            "{id}|{room}|{accent}|{}|{:.3}|{:.3}|{:.3}|{:.3}|{title}",
            if roles.light { "light" } else { "dark" },
            roles.saturation,
            roles.lightness,
            analysis.meta.median,
            analysis.meta.neutral,
        );
    }
}
