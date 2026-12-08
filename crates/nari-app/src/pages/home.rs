// SPDX-License-Identifier: GPL-3.0-or-later

//! Home: a greeting, quick picks, recently added covers and artists.

use nari_core::ipc::Album;
use ryuko::{icons, BadgeOpts, BoxOpts, ButtonOpts, CardOpts, ScrollOpts, Size, Ui};

use crate::state::{Page, State};
use crate::widgets::{album_tile, artist_tile, cover, shorten, tile_rows};

fn quick_pick(ui: &mut Ui, state: &mut State, album: &Album) {
    let cover_tex = state
        .library
        .songs
        .iter()
        .find(|song| song.album.as_deref() == Some(album.title.as_str()))
        .and_then(|song| state.cover(song));
    let artist = album.artist_names.join(", ");

    let mut play = false;
    let clicked = ui.card(
        CardOpts::new()
            .id(format!("quick-{}", album.id))
            .hoverable(true)
            .width(Size::Fill)
            .height(Size::Px(68.0))
            .pad(10.0)
            .gap(12.0),
        |ui| {
            ui.row(BoxOpts::new().width(Size::Fill).gap(12.0), |ui| {
                cover(ui, cover_tex, 48.0, 6.0);
                ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(2.0), |ui| {
                    ui.text(&shorten(&album.title, 28));
                    ui.secondary(&shorten(&artist, 30));
                });
                if ui.icon_button(icons::PLAY, ButtonOpts::new().tooltip("Play album")) {
                    play = true;
                }
            });
        },
    );

    if play || clicked {
        state.navigate(Page::AlbumInfo(album.id));
    }
}

pub fn page(ui: &mut Ui, state: &mut State) {
    let albums: Vec<Album> = state.library.albums.iter().take(8).cloned().collect();
    let artists: Vec<nari_core::ipc::Artist> =
        state.library.artists.iter().take(8).cloned().collect();
    let songs = state.library.songs.len();
    let played = state.now_playing().map(|song| song.title.clone());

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

        ui.heading("Quick picks", 2);
        ui.column(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
            for album in albums.iter().take(3) {
                quick_pick(ui, state, album);
            }
        });

        ui.heading("Recently added", 2);
        tile_rows(
            ui,
            "home-albums",
            albums.len(),
            4,
            250.0,
            Size::Px(250.0),
            |ui, index| {
                let album = albums[index].clone();
                album_tile(ui, state, &album, 176.0);
            },
        );

        ui.heading("Artists", 2);
        tile_rows(
            ui,
            "home-artists",
            artists.len(),
            4,
            220.0,
            Size::Px(220.0),
            |ui, index| {
                let artist = artists[index].clone();
                artist_tile(ui, state, &artist, 176.0);
            },
        );
    });
}
