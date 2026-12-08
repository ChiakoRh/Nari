// SPDX-License-Identifier: GPL-3.0-or-later

//! Home: a greeting, quick picks, recently added covers and artists.

use nari_core::ipc::Album;
use ryuko::{icons, BadgeOpts, BoxOpts, CardOpts, ScrollOpts, Size, Ui};

use crate::pages::frame;
use crate::state::{Page, State};
use crate::widgets::{album_tile, artist_tile, cover, shorten};

fn quick_pick(ui: &mut Ui, state: &mut State, album: &Album) {
    let cover_tex = state
        .library
        .songs
        .iter()
        .find(|song| song.album.as_deref() == Some(album.title.as_str()))
        .and_then(|song| state.cover(song));
    let artist = album.artist_names.join(", ");

    let clicked = ui.card(
        CardOpts::new()
            .id(format!("quick-{}", album.id))
            .hoverable(true)
            .width(Size::Px(300.0))
            .height(Size::Px(64.0))
            .pad(8.0)
            .gap(10.0),
        |ui| {
            ui.row(BoxOpts::new().width(Size::Fill).gap(10.0), |ui| {
                cover(ui, cover_tex, 48.0, 6.0);
                ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(2.0), |ui| {
                    ui.text(&shorten(&album.title, 22));
                    ui.muted(&shorten(&artist, 24));
                });
                ui.icon(icons::PLAY, 14.0, ryuko::Color::token(ryuko::Token::Accent));
            });
        },
    );

    if clicked {
        state.navigate(Page::AlbumInfo(album.id));
    }
}

pub fn page(ui: &mut Ui, state: &mut State) {
    let albums: Vec<Album> = state.library.albums.iter().take(8).cloned().collect();
    let artists: Vec<nari_core::ipc::Artist> =
        state.library.artists.iter().take(8).cloned().collect();
    let songs = state.library.songs.len();
    let played = state.now_playing().map(|song| song.title.clone());

    frame(ui, |ui| {
        // One scroll for the whole page: nested scroll areas steal the wheel and
        // draw several scrollbars.
        ui.scroll(ScrollOpts::new().height(Size::Fill).gap(14.0), |ui| {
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

        ui.heading("Quick picks", 2);
        ui.row(BoxOpts::new().gap(10.0), |ui| {
            for album in albums.iter().take(3) {
                quick_pick(ui, state, album);
            }
        });

        ui.heading("Recently added", 2);
        for chunk in albums.chunks(4) {
            ui.row(BoxOpts::new().gap(14.0), |ui| {
                for album in chunk {
                    album_tile(ui, state, album, 206.0);
                }
            });
        }

        ui.heading("Artists", 2);
        for chunk in artists.chunks(5) {
            ui.row(BoxOpts::new().gap(14.0), |ui| {
                for artist in chunk {
                    artist_tile(ui, state, artist, 164.0);
                }
            });
        }
    });
});
}
