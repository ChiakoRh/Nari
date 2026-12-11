// SPDX-License-Identifier: GPL-3.0-or-later

//! The modal dialogs that are not a page: add to playlist, online metadata,
//! merge artist, delete file, save artwork and ignore folder. Each one is its
//! own function so a dialog that closes early cannot skip the others.

use std::path::Path;

use ryuko::{
    icons, BoxOpts, ButtonOpts, ButtonVariant, DialogOpts, FilePickerOpts, ImageOpts, InputOpts,
    ScrollOpts, Size, Ui,
};

use crate::state::{Page, State};
use crate::widgets::{count_label, shorten};

pub(crate) fn overlays(ui: &mut Ui, state: &mut State) {
    add_to_playlist(ui, state);
    online_metadata(ui, state);
    merge_artist(ui, state);
    delete_file(ui, state);
    save_artwork(ui, state);
    ignore_folder(ui, state);
    photo_picker(ui, state);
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

/// The "wrong photo?" picker: every picture the sources returned for one
/// artist, a thumbnail each, one click to make it the artist's picture.
fn photo_picker(ui: &mut Ui, state: &mut State) {
    let Some(mut pick) = state.photo_pick.take() else {
        return;
    };
    for tile in &mut pick.tiles {
        if tile.texture.is_none() {
            tile.texture = ui.image_load(&tile.preview).map(|(texture, _, _)| texture);
        }
    }

    const TILE: f32 = 104.0;
    const COLUMNS: usize = 3;
    let mut open = true;
    let mut dismissed = false;
    let mut chosen: Option<usize> = None;
    let mut use_link = false;
    ui.dialog(
        "Choose an artist photo",
        &mut open,
        DialogOpts::new().description(&pick.name),
        |ui| {
            if pick.loading {
                ui.secondary("Looking through Deezer and Wikipedia…");
            } else if pick.tiles.is_empty() {
                ui.secondary("No photo came back for this name.");
            } else {
                ui.secondary("Click a picture to use it for this artist.");
            }
            if !pick.tiles.is_empty() {
                let rows = pick.tiles.len().div_ceil(COLUMNS);
                ui.scroll(
                    ScrollOpts::new()
                        .id("photo-pick")
                        // Two rows fit whole; past that the dialog would grow taller
                        // than a short window.
                        .height(Size::Px((rows as f32 * (TILE + 68.0)).min(380.0)))
                        .gap(8.0),
                    |ui| {
                        for (row, tiles) in pick.tiles.chunks(COLUMNS).enumerate() {
                            ui.row(BoxOpts::new().gap(10.0), |ui| {
                                for (column, tile) in tiles.iter().enumerate() {
                                    let index = row * COLUMNS + column;
                                    ui.column(BoxOpts::new().gap(4.0), |ui| {
                                        if let Some(texture) = tile.texture {
                                            ui.image(
                                                texture,
                                                ImageOpts::new()
                                                    .width(Size::Px(TILE))
                                                    .height(Size::Px(TILE))
                                                    .radius(10.0),
                                            );
                                        }
                                        // The artist name is the point: it is
                                        // how two similar photos are told apart.
                                        if ui.button(
                                            &shorten(&tile.label, 18),
                                            ButtonOpts::new().variant(ButtonVariant::Ghost),
                                        ) {
                                            chosen = Some(index);
                                        }
                                        ui.muted(tile.source);
                                    });
                                }
                            });
                        }
                    },
                );
            }
            // Some artists have no photo in any free source, so the listener
            // can bring one: pasted from a shop page, or already on disk.
            ui.input(
                "photo-link",
                &mut pick.link,
                InputOpts::new().placeholder("…or paste an image link"),
            );
            ui.dialog_footer(|ui| {
                if ui.button("Use link", ButtonOpts::new()) {
                    use_link = true;
                }
                if ui.button("Choose a file…", ButtonOpts::new()) {
                    pick.choosing = true;
                }
                if ui.button("Cancel", ButtonOpts::new()) {
                    dismissed = true;
                }
            });
        },
    );

    if let Some(path) = ui.file_picker(
        "photo-file",
        &mut pick.choosing,
        FilePickerOpts::new()
            .title("Choose an artist photo")
            .filter("*.jpg;*.jpeg;*.png;*.webp;*.gif;*.bmp"),
    ) {
        state.apply_photo_file(pick.artist_id, Path::new(&path));
        return;
    }

    let link = pick.link.as_str().trim().to_string();
    match chosen {
        Some(index) => {
            if let Some(tile) = pick.tiles.get(index) {
                let url = tile.url.clone();
                state.apply_photo(pick.artist_id, &url);
            }
        }
        None if use_link && link.starts_with("http") => {
            state.apply_photo(pick.artist_id, &link);
        }
        None if open && !dismissed => state.photo_pick = Some(pick),
        None => {}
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
