// SPDX-License-Identifier: GPL-3.0-or-later

//! An artist: picture, counts, albums and credits.

use super::*;

pub fn artist(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(artist) = state.library.artist(id).cloned() else {
        frame(ui, |ui| {
            empty(ui, icons::USERS, "Artist not found", "Rescan the library.");
        });
        return;
    };
    let songs: Vec<Song> = state
        .library
        .songs
        .iter()
        .filter(|song| song.artists.contains(&artist.name))
        .cloned()
        .collect();
    let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
    let texture = state.artist_covers.get(&id).copied();
    let subtitle = format!(
        "{} · {}",
        count_label(artist.song_count as usize, "song", "songs"),
        count_label(artist.album_count as usize, "album", "albums")
    );
    let bio = state
        .db
        .as_ref()
        .and_then(|db| nari_core::artist_info::artist_bio(db, id).ok().flatten());

    frame(ui, |ui| {
        detail_header(ui, state, &artist.name, &subtitle, texture, true, &ids);
        ui.row(BoxOpts::new().gap(8.0), |ui| {
            // Same heart the songs use, so a liked artist reads the same way
            // as a liked track.
            if crate::widgets::heart(ui, artist.is_favorite) {
                state.toggle_artist_favorite(id);
            }
            if ui.button(
                "Fetch artwork and bio",
                ButtonOpts::new().icon(icons::DOWNLOAD),
            ) {
                state.fetch_artist_info(id);
            }
            // The automatic lookup matches on the name, so it cannot tell two
            // artists apart; this hands the choice back to the listener.
            if ui.button(
                "Wrong photo?",
                ButtonOpts::new().variant(ButtonVariant::Ghost),
            ) {
                state.open_photo_picker(id, &artist.name);
            }
            if ui.button("Merge into...", ButtonOpts::new().icon(icons::USERS)) {
                state.merge_filter = ryuko::TextBuffer::new("");
                state.merge_artist_from = Some(id);
            }
            if nari_core::scan::split_artists(&artist.name).len() > 1
                && ui.button("Split name", ButtonOpts::new().icon(icons::SCISSORS))
            {
                if let Some(db) = &state.db {
                    match nari_core::library::split_artist(db, id) {
                        Ok(parts) if !parts.is_empty() => {
                            state.toast(format!("Split into {}", parts.join(" and ")));
                            state.reload(ui);
                            state.navigate(Page::Artists);
                        }
                        Ok(_) => state.toast("This name has only one artist"),
                        Err(error) => state.toast(format!("Split failed: {error}")),
                    }
                }
            }
        });
        let matching: Vec<(i64, String)> = state
            .library
            .albums
            .iter()
            .filter(|album| album.artist_names.contains(&artist.name))
            .map(|album| (album.id, album.title.clone()))
            .take(6)
            .collect();
        if !matching.is_empty() {
            ui.row(BoxOpts::new().gap(6.0), |ui| {
                ui.secondary("Albums");
                for (album_id, title) in &matching {
                    if ui.button(title, ButtonOpts::new()) {
                        state.navigate(Page::AlbumInfo(*album_id));
                    }
                }
            });
        }
        if let Some(bio) = bio {
            ui.secondary(&shorten(&bio.replace('\n', " "), 300));
        }
        ui.separator();
        if ids.is_empty() {
            empty(
                ui,
                icons::MUSIC,
                "No songs",
                "This artist has no tracks in the library.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Grow(1.0));
        }
    });
}
