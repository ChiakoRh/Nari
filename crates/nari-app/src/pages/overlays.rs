// SPDX-License-Identifier: GPL-3.0-or-later

//! The modal dialogs that are not a page: add to playlist, online metadata,
//! merge artist, delete file, save artwork and ignore folder. Each one is its
//! own function so a dialog that closes early cannot skip the others.

use std::path::Path;

use ryuko::{icons, BoxOpts, ButtonOpts, ButtonVariant, DialogOpts, ScrollOpts, Size, Ui};

use crate::state::{Page, State};
use crate::widgets::{count_label, shorten};

pub(crate) fn overlays(ui: &mut Ui, state: &mut State) {
    add_to_playlist(ui, state);
    online_metadata(ui, state);
    merge_artist(ui, state);
    delete_file(ui, state);
    save_artwork(ui, state);
    ignore_folder(ui, state);
}

/// A destructive confirmation. `None` means the dialog is still open, so the
/// caller keeps its flag; `Some(true)` is the danger button, `Some(false)` is
/// Cancel or the window close. Every such dialog used to repeat the same
/// three-flag dance, and a copy that forgot the `!open` arm left the dialog on
/// screen for good.
fn confirm(
    ui: &mut Ui,
    title: &str,
    description: &str,
    action: &str,
    body: impl FnOnce(&mut Ui),
) -> Option<bool> {
    let mut open = true;
    let mut confirmed = false;
    let mut dismissed = false;
    ui.dialog(
        title,
        &mut open,
        DialogOpts::new().description(description),
        |ui| {
            body(ui);
            ui.dialog_footer(|ui| {
                if ui.button("Cancel", ButtonOpts::new()) {
                    dismissed = true;
                }
                if ui.button(action, ButtonOpts::new().variant(ButtonVariant::Danger)) {
                    confirmed = true;
                }
            });
        },
    );
    if confirmed {
        Some(true)
    } else if dismissed || !open {
        Some(false)
    } else {
        None
    }
}

fn add_to_playlist(ui: &mut Ui, state: &mut State) {
    let Some(song_id) = state.add_to_playlist_song else {
        return;
    };
    let playlists = state.library.playlists.clone();
    let mut open = true;
    let mut chosen: Option<i64> = None;
    ui.dialog("Add to playlist", &mut open, DialogOpts::new(), |ui| {
        if playlists.is_empty() {
            ui.secondary("No playlists yet. Create one on the Playlists page.");
        }
        ui.column(BoxOpts::new().gap(4.0), |ui| {
            for playlist in &playlists {
                if ui.button(&playlist.name, ButtonOpts::new().icon(icons::LIST)) {
                    chosen = Some(playlist.id);
                }
            }
        });
    });
    if let Some(playlist_id) = chosen {
        state.write(
            |db| nari_core::queries::add_to_playlist(db, playlist_id, song_id),
            "add it to the playlist",
        );
        state.refresh_playlists();
        state.toast("Added to playlist");
        state.add_to_playlist_song = None;
    } else if !open {
        state.add_to_playlist_song = None;
    }
}

fn online_metadata(ui: &mut Ui, state: &mut State) {
    let Some(song_id) = state.metadata_for else {
        return;
    };
    let candidates = state.metadata_results.clone();
    let mut open = true;
    let mut chosen: Option<usize> = None;
    let mut cover: Option<usize> = None;
    ui.dialog(
        "Online metadata",
        &mut open,
        DialogOpts::new().description(
            "Pick the match to copy into the fields. Nothing is written until you save.",
        ),
        |ui| {
            if candidates.is_empty() {
                ui.secondary("No match came back; the network may be down.");
            }
            let rows = candidates.len().min(6);
            ui.scroll(
                ScrollOpts::new()
                    .id("metadata-list")
                    .height(Size::Px(rows as f32 * 34.0))
                    .gap(4.0),
                |ui| {
                    for (index, candidate) in candidates.iter().enumerate() {
                        ui.row(BoxOpts::new().width(Size::Fill).gap(6.0), |ui| {
                            if ui.button(&shorten(&candidate.label(), 62), ButtonOpts::new()) {
                                chosen = Some(index);
                            }
                            if candidate.cover_url.is_some()
                                && ui.icon_button(
                                    icons::IMAGE,
                                    ButtonOpts::new().tooltip("Use this cover"),
                                )
                            {
                                cover = Some(index);
                            }
                        });
                    }
                },
            );
        },
    );
    if let Some(url) = cover
        .and_then(|index| candidates.get(index))
        .and_then(|row| row.cover_url.as_deref())
    {
        state.fetch_cover(song_id, url);
    } else if let Some(index) = chosen {
        if let Some(candidate) = candidates.get(index) {
            state.apply_candidate(candidate);
        }
    } else if !open {
        state.metadata_for = None;
    }
    if state.tag_form.as_ref().map(|form| form.song_id) != Some(song_id) {
        state.metadata_for = None;
    }
}

fn merge_artist(ui: &mut Ui, state: &mut State) {
    let Some(from) = state.merge_artist_from else {
        return;
    };
    // The artist can vanish between opening the menu and answering.
    let Some(source) = state.library.artist(from).cloned() else {
        state.merge_artist_from = None;
        return;
    };
    let mut open = true;
    let mut chosen: Option<i64> = None;
    let mut cancelled = false;
    ui.dialog("Merge artist", &mut open, DialogOpts::new(), |ui| {
        ui.secondary(&format!(
            "Every song and album credited to {} will now name the artist you pick, and {} will be removed from the list.",
            source.name, source.name
        ));
        ui.input(
            "merge-filter",
            &mut state.merge_filter,
            ryuko::InputOpts::new().placeholder("Find an artist"),
        );
        let needle = state.merge_filter.as_str().to_lowercase();
        let matches: Vec<(i64, String)> = state
            .library
            .artists
            .iter()
            .filter(|artist| artist.id != from)
            .filter(|artist| needle.is_empty() || artist.name.to_lowercase().contains(&needle))
            .take(12)
            .map(|artist| (artist.id, artist.name.clone()))
            .collect();
        // A dozen matches would push Cancel off the bottom of the window. The
        // height is a whole number of 38 px rows so the last visible one is not
        // sliced in half.
        ui.scroll(
            ScrollOpts::new()
                .id("merge-list")
                .height(Size::Px(262.0))
                .gap(4.0),
            |ui| {
                for (target, name) in &matches {
                    if ui.button(name, ButtonOpts::new().icon(icons::USERS)) {
                        chosen = Some(*target);
                    }
                }
            },
        );
        if matches.is_empty() {
            ui.muted("No artist matches that name.");
        }
        if ui.button("Cancel", ButtonOpts::new().variant(ButtonVariant::Ghost)) {
            cancelled = true;
        }
    });
    if let Some(target) = chosen {
        if let Some(db) = &state.db {
            match nari_core::library::merge_artists(db, from, target) {
                Ok(moved) => {
                    state.toast(format!(
                        "Merged {} into another artist",
                        count_label(moved, "song", "songs")
                    ));
                    let target_name = state
                        .library
                        .artist(target)
                        .map(|artist| artist.name.clone());
                    state.merge_artist_from = None;
                    state.reload(ui);
                    if let Some(name) = target_name {
                        if let Some(id) = state
                            .library
                            .artists
                            .iter()
                            .find(|artist| artist.name == name)
                            .map(|artist| artist.id)
                        {
                            state.navigate(Page::ArtistInfo(id));
                        }
                    }
                }
                Err(error) => state.toast(format!("Merge failed: {error}")),
            }
        }
    } else if cancelled || !open {
        state.merge_artist_from = None;
    }
}

fn delete_file(ui: &mut Ui, state: &mut State) {
    let Some(song_id) = state.delete_song else {
        return;
    };
    // The row can disappear between the menu and the dialog.
    let Some(song) = state.library.song(song_id).cloned() else {
        state.delete_song = None;
        return;
    };
    let answer = confirm(
        ui,
        "Delete file",
        "The file goes to the Recycle Bin, so this can be undone there.",
        "Delete",
        |ui| {
            ui.text(&shorten(&song.title, 48));
            ui.secondary(&shorten(&song.path, 60));
        },
    );
    match answer {
        Some(true) => {
            state.delete_file(song_id);
            state.delete_song = None;
        }
        Some(false) => state.delete_song = None,
        None => {}
    }
}

fn save_artwork(ui: &mut Ui, state: &mut State) {
    let Some(song_id) = state.artwork_save_for else {
        return;
    };
    let name = state.artwork_file_name(song_id);
    if let Some(chosen) = ui.file_picker(
        "save-artwork",
        &mut state.artwork_save_picker,
        ryuko::FilePickerOpts::new()
            .save(true)
            .name(&name)
            .filter("*.png;*.jpg;*.jpeg;*.webp")
            .filter_label("Images")
            .title("Save the artwork"),
    ) {
        state.artwork_save_for = None;
        state.save_artwork(song_id, Path::new(&chosen));
    }
}

fn ignore_folder(ui: &mut Ui, state: &mut State) {
    let Some(folder_id) = state.folder_to_ignore else {
        return;
    };
    let Some(folder) = state.library.folder(folder_id).cloned() else {
        state.folder_to_ignore = None;
        return;
    };
    let answer = confirm(
        ui,
        "Ignore folder",
        "Its tracks leave the library and their playlist entries. The files stay on disk; \
         Include folder scans them back.",
        "Ignore",
        |ui| {
            ui.secondary(&shorten(&folder.path, 60));
            ui.muted(&count_label(folder.song_count as usize, "track", "tracks"));
        },
    );
    match answer {
        Some(true) => {
            state.ignore_folder(folder_id, true);
            state.folder_to_ignore = None;
        }
        Some(false) => state.folder_to_ignore = None,
        None => {}
    }
}
