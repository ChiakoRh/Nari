// SPDX-License-Identifier: GPL-3.0-or-later

//! Shared pieces every page draws: rows, cards, headers and empty states.
//!
//! Rows and cards are `ui.card` calls, not plain boxes: a card is an
//! interactive widget with an id, which is what lets the context menu anchor
//! to it on right click. A plain box never becomes the anchor.

use nari_core::ipc::Song;
use ryuko::{
    icons, AvatarOpts, BoxOpts, ButtonOpts, ButtonVariant, CardOpts, Color, EmptyOpts, GridColumn,
    GridOpts, GridState, ImageOpts, MenuItemOpts, SelectOpts, Size, TextAlign, Texture, Token, Ui,
};

use crate::state::{Filter, Library, Page, Sort, SortField, State};

pub const SONG_ROW_HEIGHT: f32 = 68.0;

pub fn shorten(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub fn clock(seconds: f64) -> String {
    let total = seconds.max(0.0) as i64;
    if total >= 3600 {
        format!("{}:{:02}:{:02}", total / 3600, total / 60 % 60, total % 60)
    } else {
        format!("{}:{:02}", total / 60, total % 60)
    }
}

pub fn count_label(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

/// A page heading with its count, and the toolbar row underneath when needed.
pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.row(BoxOpts::new().width(Size::Fill).gap(10.0), |ui| {
        ui.heading(title, 1);
        ui.secondary(subtitle);
    });
}

pub fn empty(ui: &mut Ui, icon: &str, title: &str, description: &str) -> bool {
    ui.empty_state(title, EmptyOpts::new().icon(icon).description(description))
}

pub fn cover(ui: &mut Ui, texture: Option<Texture>, size: f32, radius: f32) {
    match texture {
        Some(texture) => {
            ui.image(
                texture,
                ImageOpts::new()
                    .width(Size::Px(size))
                    .height(Size::Px(size))
                    .radius(radius),
            );
        }
        None => {
            ui.boxed(
                BoxOpts::new()
                    .width(Size::Px(size))
                    .height(Size::Px(size))
                    .radius(radius)
                    .bg(Color::token(Token::SurfaceRaised)),
                |ui| {
                    // An empty grey square reads as a loading bug; a dim note
                    // says "this song has no artwork".
                    ui.column(BoxOpts::new().width(Size::Fill).height(Size::Fill), |ui| {
                        ui.spacer();
                        ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                            ui.spacer();
                            ui.icon(
                                icons::MUSIC,
                                (size * 0.36).min(28.0),
                                Color::token(Token::TextMuted),
                            );
                            ui.spacer();
                        });
                        ui.spacer();
                    });
                },
            );
        }
    }
}

/// A round artist picture, falling back to initials.
pub fn artist_picture(ui: &mut Ui, name: &str, texture: Option<Texture>, size: f32) {
    match texture {
        Some(texture) => {
            ui.image(
                texture,
                ImageOpts::new()
                    .width(Size::Px(size))
                    .height(Size::Px(size))
                    .radius(size / 2.0),
            );
        }
        None => {
            ui.avatar(name, AvatarOpts::new().size(size));
        }
    }
}

pub fn heart(ui: &mut Ui, active: bool) -> bool {
    // A filled chip reads as a selected filter; Nora and Nari keep the button
    // plain and only tint the glyph.
    ui.icon_button(
        icons::HEART,
        ButtonOpts::new()
            .variant(ButtonVariant::Ghost)
            .color(if active {
                Color::token(Token::Danger)
            } else {
                Color::token(Token::TextSecondary)
            })
            .tooltip(if active {
                "Remove from favorites"
            } else {
                "Favorite"
            }),
    )
}

/// What a row menu or a double click asked for, applied after the menu closes
/// so the borrow of the song is already gone.
enum RowAction {
    Play,
    PlayNext,
    Queue,
    Favorite,
    Info,
    Album,
    Reparse,
    Blacklist(bool),
    AddToPlaylist,
}

fn row_menu(ui: &mut Ui, id: &str, song: &Song) -> Option<RowAction> {
    let mut action = None;
    ui.context_menu(id, |ui| {
        if ui.menu_item("Play", MenuItemOpts::new().icon(icons::PLAY)) {
            action = Some(RowAction::Play);
        }
        if ui.menu_item("Play next", MenuItemOpts::new()) {
            action = Some(RowAction::PlayNext);
        }
        if ui.menu_item("Add to queue", MenuItemOpts::new()) {
            action = Some(RowAction::Queue);
        }
        ui.menu_separator();
        if ui.menu_item(
            if song.is_favorite {
                "Remove from favorites"
            } else {
                "Add to favorites"
            },
            MenuItemOpts::new().icon(icons::HEART),
        ) {
            action = Some(RowAction::Favorite);
        }
        if ui.menu_item("Add to playlist", MenuItemOpts::new().icon(icons::LIST)) {
            action = Some(RowAction::AddToPlaylist);
        }
        ui.menu_separator();
        if ui.menu_item("Info", MenuItemOpts::new().icon(icons::INFO)) {
            action = Some(RowAction::Info);
        }
        if ui.menu_item("Go to album", MenuItemOpts::new().icon(icons::GRID_3X3)) {
            action = Some(RowAction::Album);
        }
        if ui.menu_item("Reparse song", MenuItemOpts::new().icon(icons::REFRESH_CW)) {
            action = Some(RowAction::Reparse);
        }
        if ui.menu_item(
            if song.is_blacklisted {
                "Remove from blacklist"
            } else {
                "Blacklist"
            },
            MenuItemOpts::new().icon(icons::EYE_OFF),
        ) {
            action = Some(RowAction::Blacklist(!song.is_blacklisted));
        }
    });
    action
}

/// A virtualized song list. `ids` is the visible order; clicking a row plays
/// it, double clicking opens its page.
pub fn song_rows(ui: &mut Ui, state: &mut State, ids: &[i64], height: Size) {
    let playing_id = state.now_playing().map(|song| song.id);
    // A data grid is one container with a header and a row per song, which is
    // how Nora and Nari draw a library list. Per-row cards read as separate
    // objects floating on the page.
    let columns = [
        GridColumn::new("#").width(44.0).fixed(true),
        GridColumn::new("Title").width(320.0).fixed(true),
        GridColumn::new("Artist").width(170.0).priority(2),
        GridColumn::new("Album").width(160.0).priority(3),
        GridColumn::new("Time").width(70.0).align(TextAlign::End),
        GridColumn::new("").width(56.0).fixed(true),
    ];
    let mut grid = GridState::default();
    ui.data_grid(
        "song_rows",
        &columns,
        ids.len() as i32,
        &mut grid,
        GridOpts::new().row_height(SONG_ROW_HEIGHT).height(height),
        |ui, row, clicked_row| {
            let song_id = ids[row as usize];
            let Some(song) = state.library.song(song_id) else {
                return;
            };

            // Copy what the row draws before any mutable use of `state`.
            let title = song.title.clone();
            let artists = song.artists.join(", ");
            let album = song.album.clone().unwrap_or_default();
            let duration = song.duration_secs;
            let favorite = song.is_favorite;
            let cover_tex = state
                .library
                .song(song_id)
                .and_then(|song| state.cover(song));

            ui.grid_cell(|ui| {
                if playing_id == Some(song_id) {
                    ui.icon(icons::PLAY, 12.0, Color::token(Token::Accent));
                } else {
                    ui.secondary(&(row + 1).to_string());
                }
            });
            ui.grid_cell(|ui| {
                ui.row(BoxOpts::new().width(Size::Fill).gap(10.0), |ui| {
                    cover(ui, cover_tex, 36.0, 6.0);
                    ui.row(BoxOpts::new().width(Size::Grow(1.0)), |ui| {
                        if playing_id == Some(song_id) {
                            ui.label(&shorten(&title, 46));
                        } else {
                            ui.text(&shorten(&title, 46));
                        }
                    });
                });
            });
            ui.grid_cell_text(&shorten(&artists, 22));
            ui.grid_cell_text(&shorten(&album, 18));
            ui.grid_cell_text(&clock(duration));
            ui.grid_cell(|ui| {
                if heart(ui, favorite) {
                    state.toggle_favorite(song_id);
                }
            });

            let action = state
                .library
                .song(song_id)
                .cloned()
                .and_then(|song| row_menu(ui, &format!("song-menu-{song_id}"), &song));

            match action {
                Some(RowAction::Play) => state.play_from(ids, song_id),
                Some(RowAction::PlayNext) => {
                    if let Some(song) = state.library.song(song_id) {
                        let entry = nari_core::queue::QueueEntry {
                            song_id,
                            path: song.path.clone(),
                        };
                        state.queue.play_next(entry);
                        state.toast("Playing next");
                    }
                }
                Some(RowAction::Queue) => {
                    if let Some(song) = state.library.song(song_id) {
                        let entry = nari_core::queue::QueueEntry {
                            song_id,
                            path: song.path.clone(),
                        };
                        state.queue.append(entry);
                        state.toast("Added to queue");
                    }
                }
                Some(RowAction::Favorite) => state.toggle_favorite(song_id),
                Some(RowAction::Info) => state.navigate(Page::SongInfo(song_id)),
                Some(RowAction::Album) => {
                    let album = state
                        .library
                        .song(song_id)
                        .and_then(|song| song.album.clone());
                    if let Some(album) = album {
                        if let Some(found) = state
                            .library
                            .albums
                            .iter()
                            .find(|entry| entry.title == album)
                        {
                            let album_id = found.id;
                            state.navigate(Page::AlbumInfo(album_id));
                        }
                    }
                }
                Some(RowAction::Reparse) => {
                    if let Some(db) = &state.db {
                        if let Some(song) = state.library.song(song_id) {
                            let path = song.path.clone();
                            let _ = nari_core::scan::rescan_file(db, std::path::Path::new(&path));
                        }
                    }
                    state.reload(ui);
                    state.toast("Song re-read");
                }
                Some(RowAction::Blacklist(value)) => {
                    if let Some(db) = &state.db {
                        let _ = nari_core::library::set_song_blacklisted(db, song_id, value);
                    }
                    if let Some(entry) = state.library.songs.iter_mut().find(|s| s.id == song_id) {
                        entry.is_blacklisted = value;
                    }
                }
                Some(RowAction::AddToPlaylist) => state.toast("Playlists page: create one first"),
                None => {}
            }

            if clicked_row {
                state.play_from(ids, song_id);
            }
        },
    );
}

pub fn album_tile(ui: &mut Ui, state: &mut State, album: &nari_core::ipc::Album, width: f32) {
    let cover_tex = state
        .library
        .songs
        .iter()
        .find(|song| song.album.as_deref() == Some(album.title.as_str()))
        .and_then(|song| state.cover(song));
    let artist = album.artist_names.join(", ");
    let clicked = ui.card(
        CardOpts::new()
            .id(format!("album-card-{}", album.id))
            .hoverable(true)
            .width(Size::Px(width))
            .height(Size::Px(width + 86.0))
            .pad(8.0)
            .gap(6.0),
        |ui| {
            cover(ui, cover_tex, width - 16.0, 8.0);
            ui.text(&shorten(&album.title, 24));
            ui.secondary(&shorten(&artist, 24));
            ui.row(
                BoxOpts::new().width(Size::Fill).height(Size::Px(18.0)),
                |ui| {
                    ui.muted(&count_label(album.song_count as usize, "song", "songs"));
                },
            );
        },
    );

    let _ = ui.context_menu(&format!("album-menu-{}", album.id), |ui| {
        if ui.menu_item("Play", MenuItemOpts::new().icon(icons::PLAY)) {
            state.play_album(album.id);
        }
        if ui.menu_item("Shuffle and play", MenuItemOpts::new().icon(icons::SHUFFLE)) {
            state.play_album(album.id);
            state.queue.shuffle();
            state.apply_queue();
        }
        if ui.menu_item("Info", MenuItemOpts::new().icon(icons::INFO)) {
            state.navigate(Page::AlbumInfo(album.id));
        }
    });

    if clicked {
        state.navigate(Page::AlbumInfo(album.id));
    }
}

pub fn artist_tile(ui: &mut Ui, state: &mut State, artist: &nari_core::ipc::Artist, width: f32) {
    let texture = state.artist_covers.get(&artist.id).copied();
    let clicked = ui.card(
        CardOpts::new()
            .id(format!("artist-card-{}", artist.id))
            .hoverable(true)
            .width(Size::Px(width))
            .height(Size::Px(width + 54.0))
            .pad(8.0)
            .gap(6.0),
        |ui| {
            ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                ui.spacer();
                artist_picture(ui, &artist.name, texture, width - 32.0);
                ui.spacer();
            });
            ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                ui.spacer();
                ui.text(&shorten(&artist.name, 22));
                ui.spacer();
            });
            ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                ui.spacer();
                ui.muted(&count_label(artist.song_count as usize, "song", "songs"));
                ui.spacer();
            });
        },
    );

    ui.context_menu(&format!("artist-menu-{}", artist.id), |ui| {
        if ui.menu_item("Play all", MenuItemOpts::new().icon(icons::PLAY)) {
            state.play_artist(artist.id);
        }
        if ui.menu_item("Shuffle and play", MenuItemOpts::new().icon(icons::SHUFFLE)) {
            state.play_artist(artist.id);
            state.queue.shuffle();
            state.apply_queue();
        }
        if ui.menu_item("Info", MenuItemOpts::new().icon(icons::INFO)) {
            state.navigate(Page::ArtistInfo(artist.id));
        }
    });

    if clicked {
        state.navigate(Page::ArtistInfo(artist.id));
    }
}

pub fn playlist_tile(
    ui: &mut Ui,
    state: &mut State,
    playlist: &nari_core::ipc::Playlist,
    width: f32,
) {
    let texture = state.playlist_covers.get(&playlist.id).copied();
    let clicked = ui.card(
        CardOpts::new()
            .id(format!("playlist-card-{}", playlist.id))
            .hoverable(true)
            .width(Size::Px(width))
            .height(Size::Px(width + 74.0))
            .pad(8.0)
            .gap(6.0),
        |ui| {
            cover(ui, texture, width - 16.0, 8.0);
            ui.text(&shorten(&playlist.name, 22));
            ui.muted(&count_label(playlist.song_count as usize, "song", "songs"));
        },
    );

    ui.context_menu(&format!("playlist-menu-{}", playlist.id), |ui| {
        if ui.menu_item("Play", MenuItemOpts::new().icon(icons::PLAY)) {
            state.play_playlist(playlist.id);
        }
        if ui.menu_item("Info", MenuItemOpts::new().icon(icons::INFO)) {
            state.navigate(Page::PlaylistInfo(playlist.id));
        }
        ui.menu_separator();
        if ui.menu_item("Delete playlist", MenuItemOpts::new().danger(true)) {
            if let Some(db) = &state.db {
                let _ = nari_core::queries::delete_playlist(db, playlist.id);
                state.library.playlists.retain(|p| p.id != playlist.id);
                state.toast("Playlist deleted");
            }
        }
    });

    if clicked {
        state.navigate(Page::PlaylistInfo(playlist.id));
    }
}

pub fn genre_tile(ui: &mut Ui, state: &mut State, genre: &nari_core::ipc::Genre, width: f32) {
    let clicked = ui.card(
        CardOpts::new()
            .id(format!("genre-card-{}", genre.id))
            .hoverable(true)
            .width(Size::Px(width))
            .height(Size::Px(96.0))
            .pad(14.0)
            .gap(4.0),
        |ui| {
            ui.text(&shorten(&genre.name, 26));
            ui.secondary(&count_label(genre.song_count as usize, "song", "songs"));
        },
    );

    ui.context_menu(&format!("genre-menu-{}", genre.id), |ui| {
        if ui.menu_item("Play", MenuItemOpts::new().icon(icons::PLAY)) {
            if let Some(db) = &state.db {
                if let Ok(songs) = nari_core::queries::genre_songs(db, genre.id) {
                    let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
                    if let Some(first) = ids.first().copied() {
                        state.play_from(&ids, first);
                    }
                }
            }
        }
        if ui.menu_item("Info", MenuItemOpts::new().icon(icons::INFO)) {
            state.navigate(Page::GenreInfo(genre.id));
        }
    });

    if clicked {
        state.navigate(Page::GenreInfo(genre.id));
    }
}

/// Sort and filter controls shared by the list pages.
pub fn sort_filter_bar(ui: &mut Ui, state: &mut State, fields: &[(SortField, &str)]) {
    ui.row(BoxOpts::new().gap(8.0), |ui| {
        let mut index = fields
            .iter()
            .position(|(field, _)| *field == state.sort.field)
            .unwrap_or(0) as i32;
        let labels: Vec<&str> = fields.iter().map(|(_, label)| *label).collect();
        if ui.select(
            "sort_field",
            &labels,
            &mut index,
            SelectOpts::new().placeholder("Sort").width(Size::Px(150.0)),
        ) {
            state.sort.field = fields[index as usize].0;
        }
        if ui.icon_button(
            if state.sort.descending {
                icons::ARROW_DOWN
            } else {
                icons::ARROW_UP
            },
            ButtonOpts::new().tooltip("Reverse order"),
        ) {
            state.sort.descending = !state.sort.descending;
        }

        let filters = ["All songs", "Favorites", "Non-favorites", "Blacklisted"];
        let mut filter_index = match state.filter {
            Filter::All => 0,
            Filter::Favorites => 1,
            Filter::NonFavorites => 2,
            Filter::Blacklisted => 3,
        };
        if ui.select(
            "filter_field",
            &filters,
            &mut filter_index,
            SelectOpts::new()
                .placeholder("Filter")
                .width(Size::Px(150.0)),
        ) {
            state.filter = match filter_index {
                1 => Filter::Favorites,
                2 => Filter::NonFavorites,
                3 => Filter::Blacklisted,
                _ => Filter::All,
            };
        }
    });
}

/// Runs a virtualized grid of fixed-size tiles. `f` draws one tile; the helper
/// handles the chunking so each page only writes the card itself.
pub fn tile_rows(
    ui: &mut Ui,
    id: &str,
    count: usize,
    columns: usize,
    row_height: f32,
    height: Size,
    mut f: impl FnMut(&mut Ui, usize),
) {
    let rows = count.div_ceil(columns.max(1)) as i32;
    ui.virtual_list(id, rows, row_height, height, |ui, row| {
        ui.row(BoxOpts::new().gap(14.0), |ui| {
            for column in 0..columns {
                let index = row as usize * columns + column;
                if index < count {
                    f(ui, index);
                }
            }
        });
    });
}

/// Sorts and filters a song list according to the page state.
pub fn arrange(library: &Library, songs: Vec<Song>, sort: Sort, filter: Filter) -> Vec<Song> {
    let mut songs: Vec<Song> = songs
        .into_iter()
        .filter(|song| filter.accepts(song))
        .collect();

    songs.sort_by(|a, b| {
        let order = match sort.field {
            SortField::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
            SortField::Artist => a
                .artists
                .first()
                .map(|s| s.to_lowercase())
                .cmp(&b.artists.first().map(|s| s.to_lowercase())),
            SortField::Album => a
                .album
                .as_deref()
                .map(str::to_lowercase)
                .cmp(&b.album.as_deref().map(str::to_lowercase)),
            SortField::Year => a.year.cmp(&b.year),
            SortField::Track => {
                (a.disk_number, a.track_number).cmp(&(b.disk_number, b.track_number))
            }
            SortField::Duration => a.duration_secs.total_cmp(&b.duration_secs),
            SortField::DateAdded => a.id.cmp(&b.id),
            SortField::SongCount | SortField::MostPlayed => a.id.cmp(&b.id),
        };
        if sort.descending {
            order.reverse()
        } else {
            order
        }
    });
    let _ = library;
    songs
}
