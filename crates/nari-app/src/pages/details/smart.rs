// SPDX-License-Identifier: GPL-3.0-or-later

//! A saved smart playlist and its rules.

use super::*;

pub fn smart(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(playlist) = state.library.smart(id).cloned() else {
        frame(ui, |ui| {
            empty(
                ui,
                icons::FILTER,
                "Smart playlist not found",
                "It may have been deleted.",
            );
        });
        return;
    };
    let songs: Vec<Song> = state
        .db
        .as_ref()
        .and_then(|db| nari_core::smart::songs(db, &playlist.rules).ok())
        .unwrap_or_default();
    let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
    let texture = songs.first().and_then(|song| state.cover(song));

    frame(ui, |ui| {
        detail_header(
            ui,
            state,
            &playlist.name,
            &count_label(ids.len(), "song", "songs"),
            texture,
            false,
            &ids,
        );
        ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
            ui.muted(&playlist.describe());
            ui.spacer();
            if ui.button("Delete playlist", ButtonOpts::new().icon(icons::TRASH_2)) {
                state.write(
                    |db| nari_core::smart::delete(db, id),
                    "delete the smart playlist",
                );
                state.library.smart.retain(|playlist| playlist.id != id);
                state.toast("Smart playlist deleted");
                state.navigate(Page::Playlists);
            }
        });
        if ids.is_empty() {
            empty(
                ui,
                icons::FILTER,
                "Nothing matches these rules",
                "Edit a tag or loosen a rule.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Grow(1.0));
        }
    });
}
