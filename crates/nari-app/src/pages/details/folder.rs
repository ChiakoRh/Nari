// SPDX-License-Identifier: GPL-3.0-or-later

//! One folder on disk and its tracks.

use super::*;

pub fn folder(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(folder) = state.library.folder(id).cloned() else {
        frame(ui, |ui| {
            empty(
                ui,
                icons::FOLDER,
                "Folder not found",
                "It may have been removed.",
            );
        });
        return;
    };
    // A path comparison, not a string prefix: "C:\Music\Rock" is a prefix of
    // "C:\Music\Rockabilly" as text but not as a directory.
    let root = std::path::Path::new(&folder.path);
    let songs: Vec<Song> = state
        .library
        .songs
        .iter()
        .filter(|song| std::path::Path::new(&song.path).starts_with(root))
        .cloned()
        .collect();
    let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();

    // The display font has no backslash; the full path goes in the muted
    // line, which uses the body font.
    let name = std::path::Path::new(&folder.path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| folder.path.clone());
    frame(ui, |ui| {
        crate::widgets::page_header(ui, &name, &count_label(ids.len(), "song", "songs"));
        ui.muted(&folder.path);
        ui.row(BoxOpts::new().gap(8.0), |ui| {
            if ui.button(
                "Rescan",
                ButtonOpts::new()
                    .variant(ButtonVariant::Primary)
                    .icon(icons::REFRESH_CW),
            ) {
                state.scan_folder(folder.path.clone());
            }
            if ui.button("Play all", ButtonOpts::new().icon(icons::PLAY)) {
                if let Some(first) = ids.first().copied() {
                    state.play_from(&ids, first);
                }
            }
            if folder.is_blacklisted {
                if ui.button("Include folder", ButtonOpts::new().icon(icons::EYE)) {
                    state.ignore_folder(folder.id, false);
                }
            } else if ui.button("Ignore folder", ButtonOpts::new().icon(icons::EYE_OFF)) {
                state.folder_to_ignore = Some(folder.id);
            }
        });
        if folder.is_blacklisted {
            ui.muted("Ignored: not scanned, and its tracks are outside the library.");
        }
        ui.separator();
        if ids.is_empty() {
            empty(
                ui,
                icons::MUSIC,
                "No songs",
                "This folder has no scanned tracks.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Grow(1.0));
        }
    });
}
