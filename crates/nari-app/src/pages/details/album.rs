// SPDX-License-Identifier: GPL-3.0-or-later

//! An album: its artwork, its tracks and the artist links.

use super::*;

fn songs_of_album(state: &State, album: &str) -> Vec<Song> {
    let mut songs: Vec<Song> = state
        .library
        .songs
        .iter()
        .filter(|song| song.album.as_deref() == Some(album))
        .cloned()
        .collect();
    songs.sort_by_key(|song| (song.disk_number, song.track_number, song.title.clone()));
    songs
}

pub fn album(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(album) = state.library.album(id).cloned() else {
        frame(ui, |ui| {
            empty(
                ui,
                icons::GRID_3X3,
                "Album not found",
                "Rescan the library.",
            );
        });
        return;
    };
    let songs = songs_of_album(state, &album.title);
    let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
    let texture = songs.first().and_then(|song| state.cover(song));
    let subtitle = format!(
        "{} · {}{}",
        album.artist_names.join(", "),
        count_label(songs.len(), "song", "songs"),
        album
            .year
            .map(|year| format!(" · {year}"))
            .unwrap_or_default()
    );

    frame(ui, |ui| {
        detail_header(ui, state, &album.title, &subtitle, texture, false, &ids);
        if ids.is_empty() {
            empty(
                ui,
                icons::MUSIC,
                "No songs",
                "This album has no tracks in the library.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Grow(1.0));
        }
    });
}
