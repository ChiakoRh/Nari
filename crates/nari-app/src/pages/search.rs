// SPDX-License-Identifier: GPL-3.0-or-later

//! Search across every library type, with one tab per type.

use ryuko::{icons, BoxOpts, ButtonOpts, CardOpts, InputOpts, ScrollOpts, Size, TabsOpts, Ui};

use crate::pages::frame;
use crate::state::{Page, State};
use crate::widgets::{artist_picture, count_label, empty, shorten, song_rows};

const TABS: [&str; 6] = ["All", "Songs", "Albums", "Artists", "Genres", "Playlists"];

/// Case-insensitive contains, matching how the database's `_ci` columns are
/// compared.
fn matches(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(needle)
}

pub fn page(ui: &mut Ui, state: &mut State) {
    frame(ui, |ui| {
        ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
            ui.row(BoxOpts::new().width(Size::Grow(1.0)), |ui| {
                let result = ui.search(
                    "library_search",
                    &mut state.search,
                    InputOpts::new().placeholder("Songs, artists, albums, genres…"),
                );
                if result.submitted {
                    let query = state.search.as_str().trim().to_string();
                    if !query.is_empty() {
                        state.settings.add_recent_search(&query);
                        state.save_settings();
                    }
                }
            });
        });
        ui.tabs("search-tabs", &TABS, &mut state.search_tab, TabsOpts::new());

        let query = state.search.as_str().trim().to_lowercase();
        if query.is_empty() {
            let recents = state.settings.recent_searches.clone();
            if recents.is_empty() {
                empty(
                    ui,
                    icons::SEARCH,
                    "Search your library",
                    "Type a title, an artist, an album or a genre.",
                );
            } else {
                ui.heading("Recent searches", 3);
                ui.row(BoxOpts::new().gap(6.0), |ui| {
                    for entry in recents.iter().take(8) {
                        if ui.button(entry, ButtonOpts::new().icon(icons::HISTORY)) {
                            state.search = ryuko::TextBuffer::new(entry);
                        }
                    }
                });
            }
            return;
        }

        let songs: Vec<nari_core::ipc::Song> = state
            .library
            .songs
            .iter()
            .filter(|song| {
                matches(&song.title, &query)
                    || song.artists.iter().any(|artist| matches(artist, &query))
                    || song
                        .album
                        .as_deref()
                        .is_some_and(|album| matches(album, &query))
                    || song.genres.iter().any(|genre| matches(genre, &query))
            })
            .cloned()
            .collect();
        let albums: Vec<nari_core::ipc::Album> = state
            .library
            .albums
            .iter()
            .filter(|album| matches(&album.title, &query))
            .cloned()
            .collect();
        let artists: Vec<nari_core::ipc::Artist> = state
            .library
            .artists
            .iter()
            .filter(|artist| matches(&artist.name, &query))
            .cloned()
            .collect();
        let genres: Vec<nari_core::ipc::Genre> = state
            .library
            .genres
            .iter()
            .filter(|genre| matches(&genre.name, &query))
            .cloned()
            .collect();
        let playlists: Vec<nari_core::ipc::Playlist> = state
            .library
            .playlists
            .iter()
            .filter(|playlist| matches(&playlist.name, &query))
            .cloned()
            .collect();

        let tab = state.search_tab;
        ui.scroll(ScrollOpts::new().height(Size::Fill).gap(10.0), |ui| {
            if (tab == 0 || tab == 2) && !albums.is_empty() {
                ui.heading("Albums", 3);
                ui.row(BoxOpts::new().gap(8.0), |ui| {
                    for album in albums.iter().take(6) {
                        let clicked = ui.card(
                            CardOpts::new()
                                .id(format!("search-album-{}", album.id))
                                .hoverable(true)
                                .width(Size::Px(150.0))
                                .pad(8.0)
                                .gap(4.0),
                            |ui| {
                                ui.text(&shorten(&album.title, 20));
                                ui.muted(&shorten(&album.artist_names.join(", "), 20));
                            },
                        );
                        if clicked {
                            state.navigate(Page::AlbumInfo(album.id));
                        }
                    }
                });
            }
            if (tab == 0 || tab == 3) && !artists.is_empty() {
                ui.heading("Artists", 3);
                ui.row(BoxOpts::new().gap(8.0), |ui| {
                    for artist in artists.iter().take(6) {
                        let clicked = ui.card(
                            CardOpts::new()
                                .id(format!("search-artist-{}", artist.id))
                                .hoverable(true)
                                .width(Size::Px(120.0))
                                .pad(8.0)
                                .gap(4.0),
                            |ui| {
                                ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                    ui.spacer();
                                    artist_picture(
                                        ui,
                                        &artist.name,
                                        state.artist_covers.get(&artist.id).copied(),
                                        48.0,
                                    );
                                    ui.spacer();
                                });
                                ui.text(&shorten(&artist.name, 16));
                            },
                        );
                        if clicked {
                            state.navigate(Page::ArtistInfo(artist.id));
                        }
                    }
                });
            }
            if (tab == 0 || tab == 4) && !genres.is_empty() {
                ui.heading("Genres", 3);
                ui.row(BoxOpts::new().gap(8.0), |ui| {
                    for genre in genres.iter().take(6) {
                        if ui.button(&genre.name, ButtonOpts::new()) {
                            state.navigate(Page::GenreInfo(genre.id));
                        }
                    }
                });
            }
            if (tab == 0 || tab == 5) && !playlists.is_empty() {
                ui.heading("Playlists", 3);
                ui.row(BoxOpts::new().gap(8.0), |ui| {
                    for playlist in playlists.iter().take(6) {
                        if ui.button(&playlist.name, ButtonOpts::new().icon(icons::LIST)) {
                            state.navigate(Page::PlaylistInfo(playlist.id));
                        }
                    }
                });
            }
            if tab == 0 || tab == 1 {
                ui.heading("Songs", 3);
                ui.secondary(&count_label(songs.len(), "match", "matches"));
                let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
                if ids.is_empty() {
                    empty(ui, icons::MUSIC, "No songs matched", "Try a shorter query.");
                } else {
                    song_rows(ui, state, &ids, Size::Px(360.0));
                }
            }
        });
    });
}
