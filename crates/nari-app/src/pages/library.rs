// SPDX-License-Identifier: GPL-3.0-or-later

//! The library pages: songs, albums, artists, genres, folders, playlists,
//! favorites and history.

use nari_core::queries;
use ryuko::{
    icons, BoxOpts, ButtonOpts, ButtonVariant, InputOpts, ScrollOpts, SelectOpts, Size, Ui,
};

use crate::pages::frame;
use crate::state::{Page, SortField, State};
use crate::widgets::{
    album_tile, arrange, artist_tile, count_label, empty, genre_tile, page_header, playlist_tile,
    song_columns, song_rows, sort_filter_bar, tile_rows,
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
        page_header(
            ui,
            "Songs",
            &count_label(state.library.songs.len(), "song", "songs"),
        );
        let ids: Vec<i64> = state.library.songs.iter().map(|song| song.id).collect();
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
        song_columns(ui);

        let arranged = arrange(
            &state.library,
            state.library.songs.clone(),
            state.sort,
            state.filter,
        );
        let ids: Vec<i64> = arranged.iter().map(|song| song.id).collect();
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
            4,
            260.0,
            Size::Fill,
            |ui, index| {
                let album = albums[index].clone();
                album_tile(ui, state, &album, 176.0);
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
            230.0,
            Size::Fill,
            |ui, index| {
                let artist = artists[index].clone();
                artist_tile(ui, state, &artist, 146.0);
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
            3,
            110.0,
            Size::Fill,
            |ui, index| {
                let genre = genres[index].clone();
                genre_tile(ui, state, &genre, 262.0);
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
                        ui.muted(&count_label(folder.song_count as usize, "song", "songs"));
                    },
                );
                if clicked {
                    state.navigate(Page::FolderInfo(folder.id));
                }
            }
        });
    });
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
        });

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
            230.0,
            Size::Fill,
            |ui, index| {
                let playlist = playlists[index].clone();
                playlist_tile(ui, state, &playlist, 146.0);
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
