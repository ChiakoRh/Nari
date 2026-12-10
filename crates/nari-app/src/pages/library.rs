// SPDX-License-Identifier: GPL-3.0-or-later

//! The library pages: songs, albums, artists, genres, folders, playlists,
//! favorites and history.

use nari_core::queries;
use nari_core::smart::{Field, Op, Rule};
use ryuko::{
    icons, BoxOpts, ButtonOpts, ButtonVariant, DialogOpts, InputOpts, ScrollOpts, SelectOpts, Size,
    Ui,
};

use crate::pages::frame;
use crate::state::{Page, SortField, State};
use crate::widgets::{
    album_tile, arrange, artist_tile, count_label, empty, genre_tile, page_header, playlist_tile,
    smart_tile, song_rows, sort_filter_bar, tile_rows,
};

fn toolbar(ui: &mut Ui, state: &mut State, ids: &[i64], fields: &[(SortField, &str)]) {
    ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
        if ui.button(
            "Play all",
            ButtonOpts::new()
                .variant(ButtonVariant::Primary)
                .icon(icons::PLAY),
        ) {
            if let Some(first) = ids.first().copied() {
                state.play_from(ids, first);
            }
        }
        if ui.button("Shuffle", ButtonOpts::new().icon(icons::SHUFFLE)) {
            if let Some(first) = ids.first().copied() {
                state.play_from(ids, first);
                state.queue.shuffle();
                state.apply_queue();
            }
        }
        ui.spacer();
        sort_filter_bar(ui, state, fields);
    });
}

pub fn songs(ui: &mut Ui, state: &mut State) {
    frame(ui, |ui| {
        // Arrange before the header and toolbar so "Play all" and the count
        // both follow the active filter instead of the whole library.
        let arranged = arrange(
            &state.library,
            state.library.songs.clone(),
            state.sort,
            state.filter,
        );
        let ids: Vec<i64> = arranged.iter().map(|song| song.id).collect();
        let total = state.library.songs.len();
        let subtitle = if ids.len() == total {
            count_label(total, "song", "songs")
        } else {
            format!(
                "{} of {}",
                count_label(ids.len(), "song", "songs"),
                count_label(total, "song", "songs")
            )
        };
        page_header(ui, "Songs", &subtitle);
        toolbar(
            ui,
            state,
            &ids,
            &[
                (SortField::Title, "Title"),
                (SortField::Artist, "Artist"),
                (SortField::Album, "Album"),
                (SortField::Duration, "Duration"),
                (SortField::Year, "Year"),
                (SortField::Track, "Track"),
                (SortField::DateAdded, "Added"),
            ],
        );

        if ids.is_empty() {
            empty(
                ui,
                icons::MUSIC,
                "No songs",
                "Add a music folder to fill the library.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Fill);
        }
    });
}

pub fn albums(ui: &mut Ui, state: &mut State) {
    frame(ui, |ui| {
        page_header(
            ui,
            "Albums",
            &count_label(state.library.albums.len(), "album", "albums"),
        );
        // The restored sort may name a field this two-way select does not
        // offer; fall back to the title instead of showing one order and
        // applying another.
        if !matches!(state.sort.field, SortField::Title | SortField::SongCount) {
            state.sort.field = SortField::Title;
            state.sort.descending = false;
        }
        let mut albums = state.library.albums.clone();
        let mut sort_index = if state.sort.field == SortField::SongCount {
            1
        } else {
            0
        };
        if ui.select(
            "album-sort",
            &["Title", "Most songs"],
            &mut sort_index,
            SelectOpts::new().placeholder("Sort"),
        ) {
            state.sort.field = if sort_index == 1 {
                SortField::SongCount
            } else {
                SortField::Title
            };
            state.sort.descending = sort_index == 1;
        }
        if state.sort.field == SortField::SongCount {
            albums.sort_by_key(|album| album.song_count);
            if state.sort.descending {
                albums.reverse();
            }
        }
        tile_rows(
            ui,
            "album-grid",
            albums.len(),
            5,
            262.0,
            Size::Fill,
            |ui, index| {
                let album = albums[index].clone();
                album_tile(ui, state, &album, 170.0);
            },
        );
    });
}

pub fn artists(ui: &mut Ui, state: &mut State) {
    frame(ui, |ui| {
        page_header(
            ui,
            "Artists",
            &count_label(state.library.artists.len(), "artist", "artists"),
        );
        if !matches!(state.sort.field, SortField::Title | SortField::SongCount) {
            state.sort.field = SortField::Title;
            state.sort.descending = false;
        }
        let mut artists = state.library.artists.clone();
        let mut sort_index = if state.sort.field == SortField::SongCount {
            1
        } else {
            0
        };
        if ui.select(
            "artist-sort",
            &["Name", "Most songs"],
            &mut sort_index,
            SelectOpts::new().placeholder("Sort"),
        ) {
            state.sort.field = if sort_index == 1 {
                SortField::SongCount
            } else {
                SortField::Title
            };
            state.sort.descending = sort_index == 1;
        }
        if state.sort.field == SortField::SongCount {
            artists.sort_by_key(|artist| artist.song_count);
            if state.sort.descending {
                artists.reverse();
            }
        }
        tile_rows(
            ui,
            "artist-grid",
            artists.len(),
            5,
            228.0,
            Size::Fill,
            |ui, index| {
                let artist = artists[index].clone();
                artist_tile(ui, state, &artist, 170.0);
            },
        );
    });
}

pub fn genres(ui: &mut Ui, state: &mut State) {
    frame(ui, |ui| {
        page_header(
            ui,
            "Genres",
            &count_label(state.library.genres.len(), "genre", "genres"),
        );
        let genres = state.library.genres.clone();
        tile_rows(
            ui,
            "genre-grid",
            genres.len(),
            4,
            98.0,
            Size::Fill,
            |ui, index| {
                let genre = genres[index].clone();
                genre_tile(ui, state, &genre, 210.0);
            },
        );
    });
}

pub fn folders(ui: &mut Ui, state: &mut State) {
    frame(ui, |ui| {
        page_header(
            ui,
            "Folders",
            &count_label(state.library.folders.len(), "folder", "folders"),
        );
        ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
            if ui.button(
                "Scan all folders",
                ButtonOpts::new()
                    .variant(ButtonVariant::Primary)
                    .icon(icons::REFRESH_CW),
            ) {
                let paths: Vec<String> = state
                    .library
                    .folders
                    .iter()
                    .map(|folder| folder.path.clone())
                    .collect();
                if let Some(first) = paths.first() {
                    state.scan_folder(first.clone());
                }
            }
            ui.secondary("Music folder management lives on the Folders page.");
        });

        let folders = state.library.folders.clone();
        if folders.is_empty() {
            empty(
                ui,
                icons::FOLDER,
                "No music folders",
                "Scan a folder from the command line or the folder page.",
            );
            return;
        }
        ui.scroll(ScrollOpts::new().height(Size::Fill).gap(8.0), |ui| {
            for folder in &folders {
                let clicked = ui.card(
                    ryuko::CardOpts::new()
                        .id(format!("folder-{}", folder.id))
                        .hoverable(true)
                        .width(Size::Fill)
                        .pad(12.0)
                        .gap(4.0),
                    |ui| {
                        ui.text(&folder.path);
                        let count = count_label(folder.song_count as usize, "song", "songs");
                        if folder.is_blacklisted {
                            ui.muted(&format!("{count} · ignored"));
                        } else {
                            ui.muted(&count);
                        }
                    },
                );
                if clicked {
                    state.navigate(Page::FolderInfo(folder.id));
                }
            }
        });
    });
}

/// Builder for a smart playlist: name, then field/operator/value triples that
/// all have to match.
fn smart_dialog(ui: &mut Ui, state: &mut State) {
    let mut open = state.smart_dialog;
    ui.dialog(
        "New smart playlist",
        &mut open,
        DialogOpts::new().description("A song appears when it matches every rule."),
        |ui| {
            ui.input(
                "smart-name",
                &mut state.smart_name,
                InputOpts::new().placeholder("Playlist name"),
            );
            ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                let fields: Vec<&str> = Field::ALL.iter().map(|field| field.label()).collect();
                let index = state.smart_field.clamp(0, fields.len() as i32 - 1);
                ui.select(
                    "smart-field",
                    &fields,
                    &mut state.smart_field,
                    SelectOpts::new(),
                );
                let field = Field::ALL[index as usize];
                // A year is a number and a favourite is a flag, so those fields
                // only accept the operators that mean something for them.
                let ops: &[&str] = if field == Field::Year {
                    &["is", "at least", "at most"]
                } else if field == Field::Favorite {
                    &["is"]
                } else {
                    &["contains", "is"]
                };
                state.smart_op = state.smart_op.clamp(0, ops.len() as i32 - 1);
                ui.select("smart-op", ops, &mut state.smart_op, SelectOpts::new());
                ui.spacer();
            });
            let field = Field::ALL[state.smart_field.clamp(0, 5) as usize];
            if field == Field::Favorite {
                ui.muted("Favourite songs are picked by the heart, so no value is needed.");
            } else {
                ui.input(
                    "smart-value",
                    &mut state.smart_value,
                    InputOpts::new().placeholder(if field == Field::Year {
                        "year"
                    } else {
                        "value"
                    }),
                );
            }
            if ui.button("Add rule", ButtonOpts::new().icon(icons::PLUS)) {
                let op = match field {
                    Field::Year => match state.smart_op {
                        1 => Op::AtLeast,
                        2 => Op::AtMost,
                        _ => Op::Is,
                    },
                    Field::Favorite => Op::Is,
                    _ => match state.smart_op {
                        1 => Op::Is,
                        _ => Op::Contains,
                    },
                };
                let value = if field == Field::Favorite {
                    String::new()
                } else {
                    state.smart_value.as_str().trim().to_string()
                };
                if !value.is_empty() || field == Field::Favorite {
                    state.smart_rules.push(Rule { field, op, value });
                    state.smart_value = ryuko::TextBuffer::new("");
                } else {
                    state.toast("A rule needs a value");
                }
            }
            let rules = state.smart_rules.clone();
            for (index, rule) in rules.iter().enumerate() {
                ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                    ui.muted(&format!(
                        "{} {} {}",
                        rule.field.label(),
                        rule.op.label(),
                        rule.value
                    ));
                    ui.spacer();
                    if ui.icon_button(icons::X, ButtonOpts::new().tooltip("Remove rule")) {
                        state.smart_rules.remove(index);
                    }
                });
            }
            ui.dialog_footer(|ui| {
                if ui.button("Cancel", ButtonOpts::new()) {
                    state.smart_dialog = false;
                }
                if ui.button("Create", ButtonOpts::new().variant(ButtonVariant::Primary)) {
                    let name = state.smart_name.as_str().trim().to_string();
                    if name.is_empty() {
                        state.toast("Give the playlist a name");
                        return;
                    }
                    let rules = state.smart_rules.clone();
                    if let Some(db) = &state.db {
                        if nari_core::smart::create(db, &name, &rules).is_ok() {
                            state.library.smart = nari_core::smart::all(db).unwrap_or_default();
                        }
                    }
                    state.smart_name = ryuko::TextBuffer::new("");
                    state.smart_value = ryuko::TextBuffer::new("");
                    state.smart_rules.clear();
                    state.smart_dialog = false;
                    state.toast("Smart playlist created");
                }
            });
        },
    );
    state.smart_dialog = open;
}

pub fn playlists(ui: &mut Ui, state: &mut State) {
    frame(ui, |ui| {
        page_header(
            ui,
            "Playlists",
            &count_label(state.library.playlists.len(), "playlist", "playlists"),
        );
        ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
            ui.row(BoxOpts::new().width(Size::Grow(1.0)), |ui| {
                ui.input(
                    "new_playlist",
                    &mut state.new_playlist,
                    InputOpts::new().placeholder("New playlist name"),
                );
            });
            if ui.button("Create", ButtonOpts::new().variant(ButtonVariant::Primary)) {
                let name = state.new_playlist.as_str().trim().to_string();
                if !name.is_empty() {
                    if let Some(db) = &state.db {
                        let _ = queries::create_playlist(db, &name);
                        state.library.playlists = queries::all_playlists(db).unwrap_or_default();
                    }
                    state.new_playlist = ryuko::TextBuffer::new("");
                }
            }
            if ui.button("Favorites", ButtonOpts::new().icon(icons::HEART)) {
                state.navigate(Page::Favorites);
            }
            if ui.button("History", ButtonOpts::new().icon(icons::HISTORY)) {
                state.navigate(Page::History);
            }
            if ui.button("New smart playlist", ButtonOpts::new().icon(icons::FILTER)) {
                state.smart_dialog = true;
            }
            if ui.button("Import M3U8", ButtonOpts::new().icon(icons::DOWNLOAD)) {
                state.playlist_import_picker = true;
            }
        });

        smart_dialog(ui, state);

        if let Some(chosen) = ui.file_picker(
            "import-m3u",
            &mut state.playlist_import_picker,
            ryuko::FilePickerOpts::new()
                .filter("m3u8")
                .title("Open a playlist"),
        ) {
            let path = std::path::PathBuf::from(chosen);
            if let Some(db) = &state.db {
                match queries::import_playlist(db, &path) {
                    Ok(summary) => {
                        state.library.playlists = queries::all_playlists(db).unwrap_or_default();
                        state.toast(format!(
                            "Imported {} tracks, {} not in the library",
                            summary.added, summary.missing
                        ));
                    }
                    Err(error) => state.toast(format!("Import failed: {error}")),
                }
            }
        }

        if !state.library.smart.is_empty() {
            ui.secondary("Smart playlists");
            let smart = state.library.smart.clone();
            tile_rows(
                ui,
                "smart-grid",
                smart.len(),
                5,
                248.0,
                Size::Fit,
                |ui, index| {
                    let playlist = smart[index].clone();
                    smart_tile(ui, state, &playlist, 170.0);
                },
            );
        }

        let playlists = state.library.playlists.clone();
        if playlists.is_empty() {
            empty(
                ui,
                icons::LIST,
                "No playlists yet",
                "Name one above and press Create.",
            );
            return;
        }
        tile_rows(
            ui,
            "playlist-grid",
            playlists.len(),
            5,
            248.0,
            Size::Fill,
            |ui, index| {
                let playlist = playlists[index].clone();
                playlist_tile(ui, state, &playlist, 170.0);
            },
        );
    });
}

pub fn favorites(ui: &mut Ui, state: &mut State) {
    frame(ui, |ui| {
        let songs: Vec<nari_core::ipc::Song> = state
            .library
            .songs
            .iter()
            .filter(|song| song.is_favorite)
            .cloned()
            .collect();
        page_header(ui, "Favorites", &count_label(songs.len(), "song", "songs"));
        let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
        toolbar(
            ui,
            state,
            &ids,
            &[(SortField::Title, "Title"), (SortField::Artist, "Artist")],
        );
        if ids.is_empty() {
            empty(
                ui,
                icons::HEART,
                "No favorites",
                "Press the heart on a song or in the player bar.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Fill);
        }
    });
}

pub fn history(ui: &mut Ui, state: &mut State) {
    frame(ui, |ui| {
        page_header(
            ui,
            "History",
            &count_label(state.library.recent.len(), "recent song", "recent songs"),
        );
        let mut sort_index = if state.sort.field == SortField::MostPlayed {
            1
        } else {
            0
        };
        if ui.select(
            "history-sort",
            &["Recently played", "Most played"],
            &mut sort_index,
            SelectOpts::new().placeholder("Sort"),
        ) {
            state.sort.field = if sort_index == 1 {
                SortField::MostPlayed
            } else {
                SortField::DateAdded
            };
        }
        let list = if state.sort.field == SortField::MostPlayed {
            &state.library.most_played
        } else {
            &state.library.recent
        };
        let ids: Vec<i64> = list.iter().map(|song| song.id).collect();
        if ids.is_empty() {
            empty(
                ui,
                icons::HISTORY,
                "Nothing played yet",
                "Songs you play show up here, newest first.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Fill);
        }
    });
}
