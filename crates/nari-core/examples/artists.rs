// SPDX-License-Identifier: GPL-3.0-or-later

//! Fetches Deezer artwork for every artist that has none yet.

use nari_core::{artist_info, queries, Database};

fn main() -> nari_core::Result<()> {
    let db = Database::open()?;
    let artists = queries::all_artists(&db)?;
    let todo: Vec<_> = artists
        .iter()
        .filter(|artist| artist.image_path.is_none())
        .collect();
    println!("{} of {} artists need artwork", todo.len(), artists.len());

    for artist in todo.iter().take(12) {
        match artist_info::enrich_artist(&db, artist.id, None) {
            Ok(()) => println!("{}: ok", artist.name),
            Err(error) => println!("{}: {error}", artist.name),
        }
    }
    Ok(())
}
