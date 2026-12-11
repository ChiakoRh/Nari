// SPDX-License-Identifier: GPL-3.0-or-later

//! One genre and every song tagged with it.

use super::*;

pub fn genre(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(genre) = state.library.genre(id).cloned() else {
        frame(ui, |ui| {
            empty(ui, icons::TAG, "Genre not found", "Rescan the library.");
        });
        return;
    };
    let songs: Vec<Song> = state
        .library
        .songs
        .iter()
        .filter(|song| song.genres.contains(&genre.name))
        .cloned()
        .collect();
    let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();

    frame(ui, |ui| {
        crate::widgets::page_header(ui, &genre.name, &count_label(ids.len(), "song", "songs"));
        ui.row(BoxOpts::new().gap(8.0), |ui| {
            if ui.button(
                "Play all",
                ButtonOpts::new()
                    .variant(ButtonVariant::Primary)
                    .icon(icons::PLAY),
            ) {
                if let Some(first) = ids.first().copied() {
                    state.play_from(&ids, first);
                }
            }
            if ui.button("Shuffle", ButtonOpts::new().icon(icons::SHUFFLE)) {
                if let Some(first) = ids.first().copied() {
                    state.play_from(&ids, first);
                    state.queue.shuffle();
                    state.apply_queue();
                }
            }
        });
        ui.separator();
        if ids.is_empty() {
            empty(
                ui,
                icons::TAG,
                "No songs",
                "Nothing in the library carries this genre.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Grow(1.0));
        }
    });
}
