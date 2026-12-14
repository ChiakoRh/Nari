// SPDX-License-Identifier: GPL-3.0-or-later

//! An album: its artwork, its tracks and the artist links.

use super::*;

fn songs_of_album(state: &State, album: &nari_core::ipc::Album) -> Vec<Song> {
    // Titles repeat across artists ("Greatest Hits", "Live"), so the album
    // artist has to match too; the title alone pulled in every other album
    // that shared the name.
    let mut songs: Vec<Song> = state
        .library
        .songs
        .iter()
        .filter(|song| {
            let title_matches = song
                .album
                .as_deref()
                .is_some_and(|title| title.eq_ignore_ascii_case(&album.title));
            if !title_matches {
                return false;
            }
            let credited = if song.album_artists.is_empty() {
                &song.artists
            } else {
                &song.album_artists
            };
            credited.iter().any(|name| {
                album
                    .artist_names
                    .iter()
                    .any(|other| other.eq_ignore_ascii_case(name))
            })
        })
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
    let songs = songs_of_album(state, &album);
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
