// SPDX-License-Identifier: GPL-3.0-or-later

//! Home: shortcuts, quick picks as compact rows, then albums and artists.

use nari_core::ipc::{Album, Song};
use ryuko::{
    icons, BoxOpts, ButtonOpts, ButtonVariant, CardOpts, Color, ScrollOpts, Size, Token, Ui,
};

use crate::pages::frame;
use crate::state::{Page, State};
use crate::widgets::{album_tile, artist_tile, count_label, cover, row_menu, shorten};

/// Card width on the rails, and the gap between two cards.
const TILE: f32 = 168.0;
const TILE_GAP: f32 = 14.0;
/// Five cards fit the content width at the default window size. A row does not
/// wrap on its own, so the count is chosen here instead of measured per frame.
const TILE_COLUMNS: usize = 5;

/// Draws cards in rows of `TILE_COLUMNS`. Both the album rail and the artist
/// rail are the same shape; only the card differs.
fn rail<T>(ui: &mut Ui, items: &[T], mut card: impl FnMut(&mut Ui, &T)) {
    for chunk in items.chunks(TILE_COLUMNS) {
        ui.row(BoxOpts::new().gap(TILE_GAP), |ui| {
            for item in chunk {
                card(ui, item);
            }
        });
    }
}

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

/// A newest song as a cover tile, which is how Nora shows recently added
/// songs on Home: the artwork is the card and the text sits under it.
fn quick_tile(ui: &mut Ui, state: &mut State, song: &Song, ids: &[i64]) {
    let texture = state.cover(song);
    let song_id = song.id;
    let title = shorten(&song.title, 24);
    // Measured in pixels, not characters: a long artist name used to wrap
    // onto a second line and made one tile taller than its neighbours.
    let artists = crate::widgets::shorten_px(&song.artists.join(", "), 96.0);
    let duration = crate::widgets::clock(song.duration_secs);
    let mut play_clicked = false;
    let mut action = None;
    let card_clicked = ui.card(
        CardOpts::new()
            .id(format!("home-quick-{song_id}"))
            .hoverable(true)
            .width(Size::Px(TILE))
            // The cover used to reach the card border; the explicit padding
            // keeps the artwork inside the frame at every density.
            .pad_xy(8.0, 8.0)
            .gap(6.0),
        |ui| {
            cover(ui, texture, TILE - 32.0, 8.0);
            ui.row(BoxOpts::new().width(Size::Fill).gap(6.0), |ui| {
                if ui.link(&title) {
                    play_clicked = true;
                }
                ui.spacer();
                play_clicked |= ui.button(
                    "",
                    ButtonOpts::new()
                        .icon(icons::PLAY)
                        .variant(ButtonVariant::Ghost)
                        .size(ryuko::ControlSize::Sm),
                );
            });
            action = state
                .library
                .song(song_id)
                .cloned()
                .and_then(|song| row_menu(ui, &format!("home-menu-{song_id}"), &song));
            ui.row(BoxOpts::new().width(Size::Fill).gap(6.0), |ui| {
                ui.muted(&artists);
                ui.spacer();
                ui.secondary(&duration);
            });
        },
    );
    if let Some(action) = action {
        state.apply_row_action(ui, action, song_id, ids);
    }
    if card_clicked || play_clicked {
        state.play_from(ids, song_id);
    }
}

/// Nora's Home names the playing track and the one after it. Two cards, so a
/// glance at the page answers "what is on" and "what is next".
fn now_next(ui: &mut Ui, state: &mut State) {
    let now = state.now_playing().cloned();
    let next = state
        .queue
        .next_index()
        .and_then(|index| state.queue.entries().get(index))
        .and_then(|entry| state.library.song(entry.song_id))
        .cloned();
    if now.is_none() && next.is_none() {
        return;
    }
    ui.row(BoxOpts::new().width(Size::Fill).gap(14.0), |ui| {
        now_next_card(ui, state, "PLAYING NOW", now.as_ref());
        now_next_card(ui, state, "PLAYING NEXT", next.as_ref());
    });
}

fn now_next_card(ui: &mut Ui, state: &mut State, label: &str, song: Option<&Song>) {
    let texture = song.and_then(|song| state.cover(song));
    let title = song
        .map(|song| shorten(&song.title, 34))
        .unwrap_or_else(|| "Nothing playing".to_string());
    let artists = song
        .map(|song| crate::widgets::shorten_px(&song.artists.join(", "), 150.0))
        .unwrap_or_default();
    let id = label.to_ascii_lowercase().replace(' ', "-");
    ui.card(
        CardOpts::new()
            .id(format!("home-{id}"))
            .width(Size::Fill)
            .pad_xy(10.0, 10.0)
            .gap(8.0),
        |ui| {
            ui.muted(label);
            ui.row(BoxOpts::new().width(Size::Fill).gap(10.0), |ui| {
                cover(ui, texture, 52.0, 8.0);
                ui.column(BoxOpts::new().gap(2.0), |ui| {
                    ui.secondary(&title);
                    if !artists.is_empty() {
                        ui.muted(&artists);
                    }
                });
            });
        },
    );
}

/// The top of Home: the newest album as a tinted banner with its cover and a
/// play button, the way Nora opens. The counts that used to sit in a loose
/// heading line belong here.
fn hero_bar(ui: &mut Ui, state: &mut State, last: Option<&Song>, songs: usize) {
    let cover_tex = last.and_then(|song| state.cover(song));
    // The banner takes the song's own accent at low alpha, so it reads as a
    // tint of the cover instead of a second accent colour.
    let tint = last
        .and_then(|song| song.accent.as_deref())
        .and_then(crate::theme::parse_hex)
        .map(|(r, g, b)| Color::rgba(r, g, b, 56))
        .unwrap_or_else(|| Color::token(Token::AccentSubtle));
    let mut play = false;
    let mut shuffle = false;
    ui.boxed(
        BoxOpts::new()
            .width(Size::Fill)
            .radius(18.0)
            .pad(20.0)
            .bg(tint),
        |ui| {
            ui.row(BoxOpts::new().width(Size::Fill).gap(20.0), |ui| {
                cover(ui, cover_tex, 148.0, 12.0);
                ui.column(
                    BoxOpts::new()
                        .width(Size::Grow(1.0))
                        .height(Size::Fill)
                        .gap(6.0),
                    |ui| {
                        ui.spacer();
                        ui.muted("Welcome back");
                        match last {
                            // The banner names the song that played last, not
                            // the last album: the two disagreed while another
                            // track was playing, which read as a bug.
                            Some(song) => {
                                ui.heading(&shorten(&song.title, 40), 1);
                                let mut line = shorten(&song.artists.join(", "), 60);
                                if let Some(album) = &song.album {
                                    line.push_str(" · ");
                                    line.push_str(&shorten(album, 40));
                                }
                                ui.secondary(&line);
                                ui.muted(&format!(
                                    "{} · {} · {} artists",
                                    count_label(songs, "song", "songs"),
                                    count_label(state.library.albums.len(), "album", "albums"),
                                    state.library.artists.len()
                                ));
                            }
                            None => {
                                ui.heading("Your library is empty", 1);
                                ui.secondary("Add a music folder in Settings to fill it.");
                            }
                        }
                        ui.row(BoxOpts::new().gap(8.0), |ui| {
                            if last.is_some()
                                && ui.button(
                                    "Play",
                                    ButtonOpts::new()
                                        .variant(ButtonVariant::Primary)
                                        .icon(icons::PLAY),
                                )
                            {
                                play = true;
                            }
                            if last.is_some()
                                && ui.button("Shuffle", ButtonOpts::new().icon(icons::SHUFFLE))
                            {
                                shuffle = true;
                            }
                        });
                        ui.spacer();
                    },
                );
            });
        },
    );
    if let Some(song) = last {
        if play || shuffle {
            let id = song.id;
            let ids: Vec<i64> = state.library.songs.iter().map(|song| song.id).collect();
            state.play_from(&ids, id);
            if shuffle {
                state.shuffle_now();
            }
        }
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
    // Ten albums fill two rows of five at the usual window width; the rail
    // used to stop at five and the rest of the collection stayed hidden.
    let albums: Vec<Album> = state.library.albums.iter().take(10).cloned().collect();
    let artists = state
        .library
        .artists
        .iter()
        .take(5)
        .cloned()
        .collect::<Vec<_>>();
    // Nora keeps a "most loved" rail on Home; the same heart marks them here.
    let loved = state
        .library
        .artists
        .iter()
        .filter(|artist| artist.is_favorite && nari_core::artist_info::is_person(&artist.name))
        .take(5)
        .cloned()
        .collect::<Vec<_>>();
    let songs = state.library.songs.len();
    // The banner follows the playhead first: while a track is playing it is
    // the last song heard, and naming a different one read as a bug. History,
    // then the most played, then anything, covers a fresh library.
    let last = state
        .now_playing()
        .or_else(|| state.library.recent.first())
        .or_else(|| state.library.most_played.first())
        .or_else(|| state.library.songs.first())
        .cloned();

    frame(ui, |ui| {
        // One scroll for the whole page: nested scroll areas steal the wheel and
        // draw several scrollbars.
        // The edge fade keeps a half drawn card at the bottom reading as
        // "there is more" instead of as a clipped row.
        ui.scroll(
            ScrollOpts::new()
                .height(Size::Fill)
                .gap(16.0)
                .fade_edges(true),
            |ui| {
                hero_bar(ui, state, last.as_ref(), songs);
                now_next(ui, state);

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
                    ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                        ui.heading("Quick picks", 2);
                        ui.spacer();
                        if ui.button("See all", ButtonOpts::new().variant(ButtonVariant::Ghost)) {
                            state.navigate(Page::Songs);
                        }
                    });
                    let ids: Vec<i64> = picks.iter().map(|song| song.id).collect();
                    rail(ui, &picks, |ui, song| quick_tile(ui, state, song, &ids));
                }

                let recent: Vec<Song> = state.library.recent.iter().take(10).cloned().collect();
                if !recent.is_empty() {
                    ui.heading("Recently played", 2);
                    let ids: Vec<i64> = recent.iter().map(|song| song.id).collect();
                    rail(ui, &recent, |ui, song| quick_tile(ui, state, song, &ids));
                }

                if !albums.is_empty() {
                    ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                        ui.heading("Recently added", 2);
                        ui.spacer();
                        if ui.button("See all", ButtonOpts::new().variant(ButtonVariant::Ghost)) {
                            state.navigate(Page::Albums);
                        }
                    });
                    rail(ui, &albums, |ui, album| album_tile(ui, state, album, TILE));
                }

                if !loved.is_empty() {
                    ui.heading("Favorite artists", 2);
                    rail(ui, &loved, |ui, artist| {
                        artist_tile(ui, state, artist, TILE)
                    });
                }

                if !artists.is_empty() {
                    ui.heading("Artists", 2);
                    rail(ui, &artists, |ui, artist| {
                        artist_tile(ui, state, artist, TILE)
                    });
                }
            },
        );
    });
}
