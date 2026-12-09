// SPDX-License-Identifier: GPL-3.0-or-later

//! Home: shortcuts, quick picks as compact rows, then albums and artists.

use nari_core::ipc::{Album, Song};
use ryuko::{icons, BadgeOpts, BoxOpts, CardOpts, Color, ScrollOpts, Size, Token, Ui};

use crate::pages::frame;
use crate::state::{Page, State};
use crate::widgets::{album_tile, artist_tile, cover, row_menu, shorten};

fn special_card(
    ui: &mut Ui,
    state: &mut State,
    page: Page,
    icon: &str,
    title: &str,
    subtitle: &str,
    tile: Color,
) {
    let clicked = ui.card(
        CardOpts::new()
            .id(format!("home-special-{title}"))
            .hoverable(true)
            .width(Size::Grow(1.0))
            .height(Size::Px(108.0))
            .pad(16.0)
            .gap(12.0),
        |ui| {
            ui.row(BoxOpts::new().width(Size::Fill).gap(16.0), |ui| {
                ui.boxed(
                    BoxOpts::new()
                        .width(Size::Px(76.0))
                        .height(Size::Px(76.0))
                        .radius(14.0)
                        .bg(tile),
                    |ui| {
                        ui.column(BoxOpts::new().width(Size::Fill).height(Size::Fill), |ui| {
                            ui.spacer();
                            ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                ui.spacer();
                                ui.icon(icon, 34.0, Color::rgb(255, 255, 255));
                                ui.spacer();
                            });
                            ui.spacer();
                        });
                    },
                );
                ui.column(
                    BoxOpts::new()
                        .width(Size::Grow(1.0))
                        .height(Size::Fill)
                        .gap(3.0),
                    |ui| {
                        ui.spacer();
                        ui.heading(title, 2);
                        ui.muted(subtitle);
                        ui.row(BoxOpts::new().gap(6.0), |ui| {
                            ui.secondary("Open");
                            ui.icon(icons::ARROW_RIGHT, 14.0, tile);
                        });
                        ui.spacer();
                    },
                );
            });
        },
    );
    if clicked {
        state.navigate(page);
    }
}

/// A compact horizontal row: small cover, title over artist, duration at the end.
fn quick_row(ui: &mut Ui, state: &mut State, song: &Song, ids: &[i64]) {
    let texture = state.cover(song);
    let song_id = song.id;
    let title = shorten(&song.title, 30);
    let artists = shorten(&song.artists.join(", "), 30);
    let duration = crate::widgets::clock(song.duration_secs);
    let artist_id = song.artists.first().and_then(|name| {
        state
            .library
            .artists
            .iter()
            .find(|artist| &artist.name == name)
            .map(|artist| artist.id)
    });
    let mut play_clicked = false;
    let mut artist_clicked = None;
    let mut action = None;
    let card_clicked = ui.card(
        CardOpts::new()
            .id(format!("home-quick-{song_id}"))
            .hoverable(true)
            .width(Size::Grow(1.0))
            .height(Size::Px(64.0))
            .pad_xy(10.0, 8.0)
            .gap(10.0),
        |ui| {
            ui.row(BoxOpts::new().width(Size::Fill).gap(12.0), |ui| {
                cover(ui, texture, 48.0, 6.0);
                ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(1.0), |ui| {
                    // The title link is interactive, so CUI anchors the row menu
                    // to it; the card alone reports a click and nothing else.
                    play_clicked = ui.link(&title);
                    action = state
                        .library
                        .song(song_id)
                        .cloned()
                        .and_then(|song| row_menu(ui, &format!("home-menu-{song_id}"), &song));
                    match artist_id {
                        Some(id) => {
                            if ui.link(&artists) {
                                artist_clicked = Some(id);
                            }
                        }
                        None => ui.muted(&artists),
                    }
                });
                ui.muted(&duration);
            });
        },
    );
    if let Some(action) = action {
        state.apply_row_action(ui, action, song_id, ids);
    }
    if let Some(id) = artist_clicked {
        state.navigate(Page::ArtistInfo(id));
        return;
    }
    if card_clicked || play_clicked {
        state.play_from(ids, song_id);
    }
}

pub fn page(ui: &mut Ui, state: &mut State) {
    // Newest eight without cloning or sorting the whole library: the clone was
    // the page's biggest per-frame allocation on a large collection.
    let mut picks: Vec<Song> = Vec::with_capacity(8);
    for song in &state.library.songs {
        let at = picks.partition_point(|other| other.id > song.id);
        if at < 8 {
            picks.insert(at, song.clone());
            if picks.len() > 8 {
                picks.pop();
            }
        }
    }
    let albums: Vec<Album> = state.library.albums.iter().take(5).cloned().collect();
    let artists = state
        .library
        .artists
        .iter()
        .take(5)
        .cloned()
        .collect::<Vec<_>>();
    let songs = state.library.songs.len();
    let played = state.now_playing().map(|song| song.title.clone());

    frame(ui, |ui| {
        // One scroll for the whole page: nested scroll areas steal the wheel and
        // draw several scrollbars.
        ui.scroll(ScrollOpts::new().height(Size::Fill).gap(16.0), |ui| {
            ui.heading("Welcome back", 1);
            ui.secondary(&format!(
                "{songs} songs, {} albums, {} artists",
                state.library.albums.len(),
                state.library.artists.len()
            ));
            if let Some(title) = &played {
                ui.row(BoxOpts::new().gap(8.0), |ui| {
                    ui.secondary("Now playing");
                    ui.badge(title, BadgeOpts::new());
                });
            }

            ui.row(BoxOpts::new().width(Size::Fill).gap(14.0), |ui| {
                let favorites = state
                    .library
                    .songs
                    .iter()
                    .filter(|song| song.is_favorite)
                    .count();
                special_card(
                    ui,
                    state,
                    Page::Favorites,
                    icons::HEART,
                    "Favorites",
                    &format!("{favorites} songs you loved"),
                    Color::token(Token::AccentStrong),
                );
                let history = state.library.recent.len();
                special_card(
                    ui,
                    state,
                    Page::History,
                    icons::HISTORY,
                    "History",
                    &format!("{history} recently played"),
                    Color::token(Token::Accent),
                );
            });

            if !picks.is_empty() {
                ui.heading("Quick picks", 2);
                let ids: Vec<i64> = picks.iter().map(|song| song.id).collect();
                for chunk in picks.chunks(2) {
                    ui.row(BoxOpts::new().width(Size::Fill).gap(12.0), |ui| {
                        for song in chunk {
                            quick_row(ui, state, song, &ids);
                        }
                    });
                }
            }

            if !albums.is_empty() {
                ui.heading("Recently added", 2);
                ui.row(BoxOpts::new().gap(14.0), |ui| {
                    for album in &albums {
                        album_tile(ui, state, album, 168.0);
                    }
                });
            }

            if !artists.is_empty() {
                ui.heading("Artists", 2);
                ui.row(BoxOpts::new().gap(14.0), |ui| {
                    for artist in &artists {
                        artist_tile(ui, state, artist, 168.0);
                    }
                });
            }
        });
    });
}
