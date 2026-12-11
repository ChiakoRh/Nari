// SPDX-License-Identifier: GPL-3.0-or-later

//! The page behind the sidebar.

pub mod details;
pub mod home;
pub mod library;
pub mod lyrics;
pub mod now_playing;
pub mod overlays;
pub mod queue;
pub mod search;
pub mod settings;
pub mod stats;

use crate::state::{Page, State};
use ryuko::{BoxOpts, Size, Ui};

/// Standard content frame: fills the area right of the sidebar.
pub fn frame<F: FnOnce(&mut Ui)>(ui: &mut Ui, f: F) {
    ui.column(
        BoxOpts::new()
            .width(Size::Fill)
            .height(Size::Fill)
            .pad_xy(28.0, 22.0)
            .gap(12.0),
        f,
    );
}

pub fn draw(ui: &mut Ui, state: &mut State) {
    match state.page {
        Page::Home => home::page(ui, state),
        Page::Search => search::page(ui, state),
        Page::Songs => library::songs(ui, state),
        Page::Albums => library::albums(ui, state),
        Page::Artists => library::artists(ui, state),
        Page::Genres => library::genres(ui, state),
        Page::Folders => library::folders(ui, state),
        Page::Playlists => library::playlists(ui, state),
        Page::Stats => stats::page(ui, state),
        Page::Favorites => library::favorites(ui, state),
        Page::History => library::history(ui, state),
        Page::Queue => queue::page(ui, state),
        Page::Lyrics => lyrics::page(ui, state),
        Page::Settings => settings::page(ui, state),
        Page::Fullscreen => now_playing::page(ui, state),
        Page::SongInfo(id) => details::song(ui, state, id),
        Page::SongEdit(id) => details::song_edit(ui, state, id),
        Page::AlbumInfo(id) => details::album(ui, state, id),
        Page::ArtistInfo(id) => details::artist(ui, state, id),
        Page::GenreInfo(id) => details::genre(ui, state, id),
        Page::FolderInfo(id) => details::folder(ui, state, id),
        Page::PlaylistInfo(id) => details::playlist(ui, state, id),
        Page::Smart(id) => details::smart(ui, state, id),
    }
}
