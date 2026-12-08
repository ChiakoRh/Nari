// SPDX-License-Identifier: GPL-3.0-or-later

//! Home: shortcuts, quick picks as compact rows, then albums and artists.

use nari_core::ipc::{Album, Song};
use ryuko::{icons, BadgeOpts, BoxOpts, CardOpts, Color, ScrollOpts, Size, Token, Ui};

use crate::pages::frame;
use crate::state::{Page, State};
use crate::widgets::{album_tile, artist_tile, cover, shorten};

fn special_card(
    ui: &mut Ui,
    state: &mut State,
    page: Page,
    icon: &str,
    title: &str,
    subtitle: &str,
    accent: Color,
) {
    let clicked = ui.card(
        CardOpts::new()
            .id(format!("home-special-{title}"))
            .hoverable(true)
            .width(Size::Grow(1.0))
            .height(Size::Px(96.0))
            .pad(14.0)
            .gap(12.0),
        |ui| {
            ui.row(BoxOpts::new().width(Size::Fill).gap(14.0), |ui| {
                ui.boxed(
                    BoxOpts::new()
                        .width(Size::Px(68.0))
                        .height(Size::Px(68.0))
                        .radius(12.0)
                        .bg(Color::token(Token::SurfaceRaised)),
                    |ui| {
                        ui.icon(icon, 30.0, accent);
                    },
                );
                ui.column(
                    BoxOpts::new()
                        .width(Size::Grow(1.0))
                        .height(Size::Fill)
                        .gap(4.0),
                    |ui| {
                        ui.spacer();
                        ui.heading(title, 3);
                        ui.muted(subtitle);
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
    let clicked = ui.card(
        CardOpts::new()
            .id(format!("home-quick-{song_id}"))
            .hoverable(true)
            .width(Size::Fill)
            .height(Size::Px(56.0))
            .pad_xy(8.0, 6.0)
            .gap(10.0),
        |ui| {
            ui.row(BoxOpts::new().width(Size::Fill).gap(10.0), |ui| {
                cover(ui, texture, 40.0, 6.0);
                ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(1.0), |ui| {
                    ui.text(&shorten(&song.title, 30));
                    ui.muted(&shorten(&song.artists.join(", "), 30));
                });
                ui.muted(&crate::widgets::clock(song.duration_secs));
            });
        },
    );
    if clicked {
        state.play_from(ids, song_id);
    }
}

pub fn page(ui: &mut Ui, state: &mut State) {
    let mut latest: Vec<Song> = state.library.songs.clone();
    latest.sort_by_key(|song| std::cmp::Reverse(song.id));
    let picks: Vec<Song> = latest.iter().take(8).cloned().collect();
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
                    Color::token(Token::Accent),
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
                        album_tile(ui, state, album, 170.0);
                    }
                });
            }

            if !artists.is_empty() {
                ui.heading("Artists", 2);
                ui.row(BoxOpts::new().gap(14.0), |ui| {
                    for artist in &artists {
                        artist_tile(ui, state, artist, 170.0);
                    }
                });
            }
        });
    });
}
