// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::{Path, PathBuf};

use nari_core::{queries, scan, Database, DEFAULT_MUSIC_EXTENSIONS};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args().nth(1).expect("usage: scan <music folder>");
    let root = Path::new(&folder);

    let db_path = PathBuf::from("target").join("nari-scan-example.db");
    let db = Database::open_at(&db_path)?;

    let started = std::time::Instant::now();
    let summary = scan::scan_folder(&db, root, DEFAULT_MUSIC_EXTENSIONS)?;
    let elapsed = started.elapsed();

    let songs = queries::all_songs(&db)?;
    let artists = queries::all_artists(&db)?;
    let albums = queries::all_albums(&db)?;
    let playlists = queries::all_playlists(&db)?;

    println!("folder      {folder}");
    println!("summary     {summary:?}");
    println!("elapsed     {elapsed:?}");
    println!("songs       {}", songs.len());
    println!("artists     {}", artists.len());
    println!("albums      {}", albums.len());
    println!("playlists   {}", playlists.len());

    for song in songs.iter().take(5) {
        println!(
            "  {} | {} | {} s",
            song.title,
            song.artists.join(", "),
            song.duration_secs
        );
    }

    let started = std::time::Instant::now();
    let found = queries::search_songs(&db, "king gnu")?;
    println!(
        "search      {} rows in {:?}",
        found.len(),
        started.elapsed()
    );

    Ok(())
}
