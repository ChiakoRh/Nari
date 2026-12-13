// SPDX-License-Identifier: GPL-3.0-or-later

//! One playlist: artwork, rename, cover, export and delete.

use super::*;

pub fn playlist(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(playlist) = state.library.playlist(id).cloned() else {
        frame(ui, |ui| {
            empty(
                ui,
                icons::LIST,
                "Playlist not found",
                "It may have been deleted.",
            );
        });
        return;
    };
    let songs: Vec<Song> = state
        .db
        .as_ref()
        .and_then(|db| queries::playlist_songs(db, id).ok())
        .unwrap_or_default();
    let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
    let texture = state
        .playlist_covers
        .get(&id)
        .copied()
        .or_else(|| songs.first().and_then(|song| state.cover(song)));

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
            if state.rename_for != Some(id) {
                state.rename_for = Some(id);
                state.rename_buffer = ryuko::TextBuffer::new(&playlist.name);
            }
            ui.row(BoxOpts::new().width(Size::Grow(1.0)), |ui| {
                ui.input(
                    "playlist-rename",
                    &mut state.rename_buffer,
                    InputOpts::new().placeholder("Playlist name"),
                );
            });
            if ui.button("Rename", ButtonOpts::new().variant(ButtonVariant::Primary)) {
                let name = state.rename_buffer.as_str().trim().to_string();
                if !name.is_empty() {
                    state.write(
                        |db| queries::rename_playlist(db, id, &name),
                        "rename the playlist",
                    );
                    state.refresh_playlists();
                    state.toast("Playlist renamed");
                }
            }
            if ui.button("Cover", ButtonOpts::new().icon(icons::IMAGE)) {
                state.playlist_cover_for = Some(id);
                state.playlist_cover_picker = true;
            }
            if ids.is_empty() {
                // An export of an empty playlist writes a file with no tracks.
            } else if ui.button("Export M3U8", ButtonOpts::new().icon(icons::DOWNLOAD)) {
                state.playlist_export_for = Some(id);
                state.playlist_export_picker = true;
            }
            if ui.button("Delete playlist", ButtonOpts::new().icon(icons::TRASH_2)) {
                state.write(|db| queries::delete_playlist(db, id), "delete the playlist");
                state.library.playlists.retain(|p| p.id != id);
                state.toast("Playlist deleted");
                state.navigate(Page::Playlists);
            }
        });
        if ids.is_empty() {
            empty(
                ui,
                icons::LIST,
                "Empty playlist",
                "Add songs from a song's right-click menu.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Grow(1.0));
        }
    });
    if state.playlist_cover_for == Some(id) {
        if let Some(chosen) = ui.file_picker(
            "playlist-cover",
            &mut state.playlist_cover_picker,
            ryuko::FilePickerOpts::new()
                .filter("*.png;*.jpg;*.jpeg;*.webp")
                .filter_label("Images")
                .title("Choose a cover image"),
        ) {
            state.playlist_cover_for = None;
            let path = std::path::PathBuf::from(chosen);
            // The image is resized into the cover cache, so the playlist keeps
            // its own copy even if the original moves.
            match std::fs::read(&path)
                .ok()
                .and_then(|bytes| nari_core::artwork::save_cover_bytes(&bytes))
            {
                Some(cover) => {
                    let cover = cover.path;
                    state.write(
                        |db| queries::set_playlist_cover(db, id, Some(&cover)),
                        "save the playlist cover",
                    );
                    state.refresh_playlists();
                    // `reload` refills the lists but not the cover maps, so the
                    // new image is loaded here.
                    if let Some((texture, _, _)) = ui.image_load(&cover) {
                        state.playlist_covers.insert(id, texture);
                    }
                    state.toast("Playlist cover set");
                }
                None => state.toast("That file is not an image Nari can read"),
            }
        }
    }
    if state.playlist_export_for == Some(id) {
        let name = format!("{}.m3u8", playlist.name);
        if let Some(chosen) = ui.file_picker(
            "export-playlist",
            &mut state.playlist_export_picker,
            ryuko::FilePickerOpts::new()
                .save(true)
                .name(&name)
                .filter("m3u8")
                .title("Save the playlist"),
        ) {
            state.playlist_export_for = None;
            let path = std::path::PathBuf::from(chosen);
            state.spawn_job(
                "Exporting playlist",
                move || match nari_core::Database::open()
                    .and_then(|db| nari_core::queries::export_playlist(&db, id, &path))
                {
                    Ok(written) => format!("Wrote {written} tracks to {}", path.display()),
                    Err(error) => format!("Export failed: {error}"),
                },
            );
        }
    }
}
