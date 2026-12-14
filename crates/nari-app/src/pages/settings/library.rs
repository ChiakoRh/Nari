// SPDX-License-Identifier: GPL-3.0-or-later

//! Scanning, folders and the tag-writing rules.

use super::*;

pub fn page(ui: &mut Ui, state: &mut State) {
    section(ui, "Library", icons::DATABASE, |ui| {
        option(
            ui,
            "Contents",
            &format!(
                "{} · {} · {} · {} · {}",
                count_label(state.library.songs.len(), "song", "songs"),
                count_label(state.library.albums.len(), "album", "albums"),
                count_label(state.library.artists.len(), "artist", "artists"),
                count_label(state.library.genres.len(), "genre", "genres"),
                count_label(state.library.playlists.len(), "playlist", "playlists"),
            ),
            |_| {},
        );
        divider(ui);

        if let Some(db) = &state.db {
            if let Ok(metrics) = nari_core::library::storage_metrics(db) {
                let mb = |bytes: u64| format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0));
                option(
                    ui,
                    "Storage",
                    &format!(
                        "Audio {} · database {} · covers {} · logs {}",
                        mb(metrics.file_bytes),
                        mb(metrics.database_bytes),
                        mb(metrics.cover_bytes),
                        mb(metrics.log_bytes)
                    ),
                    |_| {},
                );
                divider(ui);
            }
        }

        let folders = state.library.folders.clone();
        option(
            ui,
            "Folders",
            &count_label(folders.len(), "watched folder", "watched folders"),
            |_| {},
        );
        for folder in &folders {
            ui.row(
                BoxOpts::new().width(Size::Fill).gap(12.0).pad_xy(0.0, 6.0),
                |ui| {
                    ui.icon(icons::FOLDER, 15.0, Color::token(Token::TextSecondary));
                    ui.text(&folder.path);
                    ui.secondary(&count_label(folder.song_count as usize, "song", "songs"));
                    ui.spacer();
                    if ui.button("Rescan", ButtonOpts::new().icon(icons::REFRESH_CW)) {
                        state.scan_folder(folder.path.clone());
                    }
                },
            );
            divider(ui);
        }
    });

    section(ui, "Maintenance", icons::REFRESH_CW, |ui| {
        option(
            ui,
            "Rebuild",
            "Rereads tags, covers and durations in every watched folder.",
            |ui| {
                if ui.button(
                    "Rescan all folders",
                    ButtonOpts::new().icon(icons::REFRESH_CW),
                ) {
                    let paths: Vec<String> = state
                        .library
                        .folders
                        .iter()
                        .filter(|folder| !folder.is_blacklisted)
                        .map(|folder| folder.path.clone())
                        .collect();
                    if paths.is_empty() {
                        state.toast("No folder to scan");
                    }
                    // Every folder, not the first one the list happened to
                    // hold; the button says all of them.
                    for path in paths {
                        state.scan_folder(path);
                    }
                }
            },
        );
        divider(ui);
        option(
            ui,
            "Artwork",
            "Downloads covers for albums and artists that have none.",
            |ui| {
                if ui.button("Fetch missing covers", ButtonOpts::new().icon(icons::IMAGE)) {
                    state.fetch_missing_covers();
                }
            },
        );
        divider(ui);
        option(
            ui,
            "Reload",
            "Reads the database again without rescanning files.",
            |ui| {
                if ui.button("Reload library", ButtonOpts::new()) {
                    state.reload(ui);
                    state.toast("Library reloaded");
                }
            },
        );
    });
}
