// SPDX-License-Identifier: GPL-3.0-or-later

//! Shared pieces every page draws: rows, cards, headers and empty states.
//!
//! Rows and cards are `ui.card` calls, not plain boxes: a card is an
//! interactive widget with an id, which is what lets the context menu anchor
//! to it on right click. A plain box never becomes the anchor.

use nari_core::ipc::Song;
use ryuko::{
    icons, AvatarOpts, BoxOpts, ButtonOpts, ButtonVariant, Canvas, CanvasOpts, CardOpts, Color,
    EmptyOpts, GridColumn, GridOpts, GridState, ImageOpts, MenuItemOpts, Rect, SelectOpts, Size,
    TextAlign, Texture, Token, Ui,
};
use std::cell::Cell;
use std::rc::Rc;

use crate::state::{Filter, Page, RowAction, Sort, SortField, State};

pub const SONG_ROW_HEIGHT: f32 = 68.0;

pub fn shorten(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Shortens by estimated pixel width. A CJK glyph is about twice an ASCII
/// one, so a plain character count lets Japanese titles run into the next
/// grid column.
pub fn shorten_px(text: &str, px: f32) -> String {
    let mut used = 0.0;
    let mut out = String::new();
    for ch in text.chars() {
        let width = if ch.is_ascii() { 7.0 } else { 13.5 };
        if used + width > px {
            out.push('.');
            return out;
        }
        used += width;
        out.push(ch);
    }
    text.to_string()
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

/// A state shared with the canvas painter, which runs after layout.
#[derive(Clone, Copy, Default)]
struct HeartLook {
    hovered: bool,
    pressed: bool,
    focused: bool,
}

pub fn heart(ui: &mut Ui, active: bool) -> bool {
    // A filled chip reads as a selected filter; Nora and Nari keep the button
    // plain and only fill the glyph. CUI ships the heart as a stroke-only
    // glyph, so the button is a canvas: a saved track is filled with two
    // halves, and the canvas paints its own hover, press and focus states.
    let color = if active {
        Color::token(Token::Danger)
    } else {
        Color::token(Token::TextSecondary)
    };
    let hover = Color::token(Token::Hover);
    let pressed = Color::token(Token::Active);
    let ring = Color::token(Token::FocusRing);
    let name = if active { "heart-on" } else { "heart-off" };
    let look = Rc::new(Cell::new(HeartLook {
        focused: ui.focus_visible(ui.make_id(name)),
        ..HeartLook::default()
    }));
    let painter = look.clone();
    let result = ui.canvas(
        name,
        Size::Px(HEART_BUTTON),
        Size::Px(HEART_BUTTON),
        CanvasOpts::new().focusable(true),
        move |canvas| {
            let rect = canvas.rect();
            let look = painter.get();
            if look.pressed {
                canvas.fill_rect(rect, 10.0, pressed);
            } else if look.hovered {
                canvas.fill_rect(rect, 10.0, hover);
            }
            let icon = Rect {
                x: rect.x + (rect.w - HEART_GLYPH) / 2.0,
                y: rect.y + (rect.h - HEART_GLYPH) / 2.0,
                w: HEART_GLYPH,
                h: HEART_GLYPH,
            };
            if active {
                fill_heart(canvas, icon, color);
            } else {
                canvas.icon(icons::HEART, icon, HEART_GLYPH, color);
            }
            if look.focused {
                canvas.stroke_rect(rect, 10.0, ring, 2.0);
            }
        },
    );
    look.set(HeartLook {
        hovered: result.hovered,
        pressed: result.pressed,
        focused: ui.focus_visible(ui.make_id(name)),
    });
    result.clicked
}

/// The repeat control, with the mode drawn on it. CUI has one repeat glyph
/// and no repeat-one variant, so the "1" is painted beside it instead of
/// leaving two modes that look identical.
pub fn repeat_button(ui: &mut Ui, mode: nari_core::queue::RepeatMode) -> bool {
    use nari_core::queue::RepeatMode;

    let on = mode != RepeatMode::Off;
    let color = if on {
        Color::token(Token::Accent)
    } else {
        Color::token(Token::TextSecondary)
    };
    let hover = Color::token(Token::Hover);
    let pressed = Color::token(Token::Active);
    let ring = Color::token(Token::FocusRing);
    let name = match mode {
        RepeatMode::Off => "repeat-off",
        RepeatMode::All => "repeat-all",
        RepeatMode::One => "repeat-one",
    };
    let look = Rc::new(Cell::new(HeartLook {
        focused: ui.focus_visible(ui.make_id(name)),
        ..HeartLook::default()
    }));
    let painter = look.clone();
    let result = ui.canvas(
        name,
        Size::Px(HEART_BUTTON),
        Size::Px(HEART_BUTTON),
        CanvasOpts::new().focusable(true),
        move |canvas| {
            let rect = canvas.rect();
            let look = painter.get();
            if look.pressed {
                canvas.fill_rect(rect, 10.0, pressed);
            } else if look.hovered {
                canvas.fill_rect(rect, 10.0, hover);
            }
            let glyph = Rect {
                x: rect.x + (rect.w - HEART_GLYPH) / 2.0,
                y: rect.y + (rect.h - HEART_GLYPH) / 2.0,
                w: HEART_GLYPH,
                h: HEART_GLYPH,
            };
            canvas.icon(icons::REPEAT, glyph, HEART_GLYPH, color);
            if mode == RepeatMode::One {
                canvas.text(
                    "1",
                    (rect.x + rect.w - 11.0, rect.y + rect.h - 8.0),
                    9.0,
                    color,
                );
            }
            if look.focused {
                canvas.stroke_rect(rect, 10.0, ring, 2.0);
            }
        },
    );
    look.set(HeartLook {
        hovered: result.hovered,
        pressed: result.pressed,
        focused: ui.focus_visible(ui.make_id(name)),
    });
    result.clicked
}

const HEART_BUTTON: f32 = 36.0;
const HEART_GLYPH: f32 = 16.0;

/// The left half of the Lucide heart outline, in the glyph's 24 unit box, from
/// the notch at the top to the point at the bottom. A heart is not convex, so
/// the filled shape is painted as two convex halves.
const HEART_HALF: [(f32, f32); 21] = [
    (0.5, 0.2083),
    (0.4695, 0.1805),
    (0.4399, 0.159),
    (0.4103, 0.1432),
    (0.3798, 0.1327),
    (0.3475, 0.1268),
    (0.3125, 0.125),
    (0.2615, 0.1307),
    (0.2131, 0.1477),
    (0.1696, 0.175),
    (0.1333, 0.2113),
    (0.106, 0.2547),
    (0.0891, 0.3032),
    (0.0833, 0.3542),
    (0.0883, 0.4002),
    (0.1019, 0.4427),
    (0.1224, 0.482),
    (0.1481, 0.5184),
    (0.1774, 0.552),
    (0.2083, 0.5833),
    (0.5, 0.875),
];

fn fill_heart(canvas: &mut Canvas, icon: Rect, color: Color) {
    // The canvas can draw rectangles, lines and circles but no polygon, so the
    // outline is filled with horizontal strips clipped to the shape.
    let points: Vec<(f32, f32)> = HEART_HALF
        .iter()
        .map(|(u, v)| (icon.x + u * icon.w, icon.y + v * icon.h))
        .collect();
    let axis = icon.x + icon.w / 2.0;
    let top = points.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let bottom = points.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
    let step = 0.35;
    let mut y = top + step / 2.0;
    while y < bottom {
        let mut low = f32::INFINITY;
        let mut high = f32::NEG_INFINITY;
        for i in 0..points.len() {
            let (x0, y0) = points[i];
            let (x1, y1) = points[(i + 1) % points.len()];
            if (y0 <= y && y1 > y) || (y1 <= y && y0 > y) {
                let x = x0 + (y - y0) / (y1 - y0) * (x1 - x0);
                low = low.min(x);
                high = high.max(x);
            }
        }
        if low.is_finite() {
            // Both lobes keep their own span, so the notch at the top stays open.
            let thickness = step + 0.15;
            canvas.line((low, y), (high, y), thickness, color);
            canvas.line(
                (2.0 * axis - low, y),
                (2.0 * axis - high, y),
                thickness,
                color,
            );
        }
        y += step;
    }
}

pub(crate) fn row_menu(ui: &mut Ui, id: &str, song: &Song) -> Option<RowAction> {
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
        if ui.menu_item("Edit tags", MenuItemOpts::new().icon(icons::PENCIL)) {
            action = Some(RowAction::EditTags);
        }
        ui.menu_separator();
        if ui.menu_item("Info", MenuItemOpts::new().icon(icons::INFO)) {
            action = Some(RowAction::Info);
        }
        if ui.menu_item("Go to album", MenuItemOpts::new().icon(icons::GRID_3X3)) {
            action = Some(RowAction::Album);
        }
        if ui.menu_item("Go to artist", MenuItemOpts::new().icon(icons::USERS)) {
            action = Some(RowAction::Artist);
        }
        if ui.menu_item(
            "Show in Explorer",
            MenuItemOpts::new().icon(icons::FOLDER_OPEN),
        ) {
            action = Some(RowAction::ShowInExplorer);
        }
        if ui.menu_item("Save artwork", MenuItemOpts::new().icon(icons::IMAGE)) {
            action = Some(RowAction::SaveArtwork);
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
        ui.menu_separator();
        if ui.menu_item(
            "Delete file",
            MenuItemOpts::new().icon(icons::TRASH_2).danger(true),
        ) {
            action = Some(RowAction::DeleteFile);
        }
        if ui.menu_item(
            "Remove from library",
            MenuItemOpts::new().icon(icons::TRASH_2).danger(true),
        ) {
            action = Some(RowAction::Delete);
        }
    });
    action
}

/// Actions for the checked rows. It reads the selection the grid reported last
/// frame, which is why a tick makes it appear on the next frame.
fn selection_bar(ui: &mut Ui, state: &mut State, ids: &[i64]) -> bool {
    let selected: Vec<i64> = ids
        .iter()
        .copied()
        .filter(|id| state.selection.contains(id))
        .collect();
    if selected.is_empty() {
        return false;
    }
    let mut clear = false;
    let songs: Vec<&nari_core::ipc::Song> = selected
        .iter()
        .filter_map(|id| state.library.song(*id))
        .collect();
    let all_favorite = !songs.is_empty() && songs.iter().all(|song| song.is_favorite);
    let all_blacklisted = !songs.is_empty() && songs.iter().all(|song| song.is_blacklisted);

    ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
        ui.secondary(&format!("{} selected", selected.len()));
        if ui.button(
            "Play",
            ButtonOpts::new()
                .icon(icons::PLAY)
                .variant(ButtonVariant::Primary),
        ) {
            if let Some(first) = selected.first().copied() {
                state.play_from(&selected, first);
            }
        }
        if ui.button("Queue", ButtonOpts::new().icon(icons::LIST)) {
            let added = state.queue_ids(&selected);
            state.toast(format!("Added {added} tracks to the queue"));
        }
        if ui.button(
            if all_favorite {
                "Unfavorite"
            } else {
                "Favorite"
            },
            ButtonOpts::new().icon(icons::HEART),
        ) {
            let changed = state.favorite_ids(&selected, !all_favorite);
            if all_favorite {
                state.toast(format!("Removed {changed} tracks from favorites"));
            } else {
                state.toast(format!("Added {changed} tracks to favorites"));
            }
        }
        if ui.button(
            if all_blacklisted {
                "Restore"
            } else {
                "Blacklist"
            },
            ButtonOpts::new().icon(icons::EYE_OFF),
        ) {
            let changed = state.blacklist_ids(&selected, !all_blacklisted);
            if all_blacklisted {
                state.toast(format!("{changed} tracks back in the library"));
            } else {
                state.toast(format!("{changed} tracks blacklisted"));
            }
        }
        if ui.button("Clear", ButtonOpts::new().icon(icons::X)) {
            clear = true;
        }
    });
    ui.separator();
    clear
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
        GridColumn::new("Title").width(292.0).fixed(true),
        GridColumn::new("Artist").width(154.0).priority(2),
        GridColumn::new("Album").width(144.0).priority(3),
        GridColumn::new("Year")
            .width(52.0)
            .priority(4)
            .align(TextAlign::End),
        GridColumn::new("Time").width(64.0).align(TextAlign::End),
        // CUI hands the spare width to the last shown column, so the heart
        // lives there and is pushed to the right edge with a spacer.
        GridColumn::new("").width(56.0),
    ];
    // A different list owns a different selection, and the grid needs one
    // flag per row.
    if state.selection_ids != ids {
        state.selection_ids = ids.to_vec();
        state.selection.clear();
        state.row_grid = GridState::new(ids.len());
    } else if state.row_grid.selected.len() != ids.len() {
        state.row_grid = GridState::new(ids.len());
        state.selection.retain(|id| ids.contains(id));
    }
    // Screenshot aid: `NARI_SELECT=1` ticks the first rows so the selection
    // bar can be captured without a mouse.
    if state.selection.is_empty() && std::env::var_os("NARI_SELECT").is_some() && ids.len() > 3 {
        state.selection = ids.iter().take(3).copied().collect();
    }
    for (index, id) in ids.iter().enumerate() {
        state.row_grid.selected[index] = state.selection.contains(id);
    }
    let clear_selection = selection_bar(ui, state, ids);

    // Taken out of the state so the closure can borrow the state mutably.
    let mut grid = std::mem::take(&mut state.row_grid);
    ui.data_grid(
        "song_rows",
        &columns,
        ids.len() as i32,
        &mut grid,
        GridOpts::new()
            .row_height(SONG_ROW_HEIGHT)
            .height(height)
            .selectable(true),
        |ui, row, clicked_row| {
            let song_id = ids[row as usize];
            let Some(song) = state.library.song(song_id) else {
                return;
            };

            // Copy what the row draws before any mutable use of `state`.
            let title = song.title.clone();
            let artists = song.artists.join(", ");
            let artist_name = song.artists.first().cloned();
            let artist_id = artist_name.as_deref().and_then(|name| {
                state
                    .library
                    .artists
                    .iter()
                    .find(|artist| artist.name == name)
                    .map(|artist| artist.id)
            });
            let album = song.album.clone().unwrap_or_default();
            let album_title = song.album.clone();
            let album_id = album_title.as_deref().and_then(|title| {
                state
                    .library
                    .albums
                    .iter()
                    .find(|album| album.title == title)
                    .map(|album| album.id)
            });
            let year = song.year.map(|year| year.to_string()).unwrap_or_default();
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
                    cover(ui, cover_tex, 44.0, 8.0);
                    ui.row(BoxOpts::new().width(Size::Grow(1.0)), |ui| {
                        // A link is an interactive component, so it both plays on
                        // a click and gives the row a widget a right click can
                        // anchor its menu to.
                        let clicked = ui.link(&shorten_px(&title, 260.0));
                        let action =
                            state.library.song(song_id).cloned().and_then(|song| {
                                row_menu(ui, &format!("song-menu-{song_id}"), &song)
                            });
                        if clicked {
                            state.play_from(ids, song_id);
                        }
                        if let Some(action) = action {
                            state.apply_row_action(ui, action, song_id, ids);
                        }
                    });
                });
            });
            ui.grid_cell(|ui| {
                if let Some(artist_id) = artist_id {
                    if ui.link(&shorten_px(&artists, 150.0)) {
                        state.navigate(Page::ArtistInfo(artist_id));
                    }
                } else {
                    ui.text(&shorten_px(&artists, 150.0));
                }
            });
            ui.grid_cell(|ui| {
                if let Some(album_id) = album_id {
                    if ui.link(&shorten_px(&album, 140.0)) {
                        state.navigate(Page::AlbumInfo(album_id));
                    }
                } else {
                    ui.text(&shorten_px(&album, 140.0));
                }
            });
            ui.grid_cell_text(&year);
            ui.grid_cell_text(&clock(duration));
            ui.grid_cell(|ui| {
                ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                    ui.spacer();
                    if heart(ui, favorite) {
                        state.toggle_favorite(song_id);
                    }
                });
            });

            if clicked_row {
                state.play_from(ids, song_id);
            }
        },
    );
    if clear_selection {
        for flag in grid.selected.iter_mut() {
            *flag = false;
        }
    }
    state.selection = ids
        .iter()
        .enumerate()
        .filter(|(index, _)| grid.selected.get(*index).copied().unwrap_or(false))
        .map(|(_, id)| *id)
        .collect();
    state.row_grid = grid;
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
            ui.row(BoxOpts::new().width(Size::Fill).gap(4.0), |ui| {
                ui.spacer();
                if artist.is_favorite {
                    ui.icon(icons::HEART, 12.0, Color::token(Token::Accent));
                }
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
        let like = if artist.is_favorite {
            "Unlike artist"
        } else {
            "Like artist"
        };
        if ui.menu_item(like, MenuItemOpts::new().icon(icons::HEART)) {
            state.toggle_artist_favorite(artist.id);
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
            state.write(
                |db| nari_core::queries::delete_playlist(db, playlist.id),
                "delete the playlist",
            );
            state.library.playlists.retain(|p| p.id != playlist.id);
            state.toast("Playlist deleted");
        }
    });

    if clicked {
        state.navigate(Page::PlaylistInfo(playlist.id));
    }
}

pub fn smart_tile(
    ui: &mut Ui,
    state: &mut State,
    playlist: &nari_core::smart::SmartPlaylist,
    width: f32,
) {
    let clicked = ui.card(
        CardOpts::new()
            .id(format!("smart-card-{}", playlist.id))
            .hoverable(true)
            .width(Size::Px(width))
            .height(Size::Px(width + 74.0))
            .pad(8.0)
            .gap(6.0),
        |ui| {
            // No cover: the rules are the identity, so the tile carries the
            // filter glyph on the surface tone instead of artwork.
            ui.column(
                BoxOpts::new()
                    .width(Size::Px(width - 16.0))
                    .height(Size::Px(width - 16.0))
                    .pad((width - 16.0 - 40.0) / 2.0)
                    .bg(Color::token(Token::SurfaceRaised))
                    .radius(8.0),
                |ui| {
                    ui.icon(icons::FILTER, 40.0, Color::token(Token::TextMuted));
                },
            );
            ui.text(&shorten(&playlist.name, 22));
            ui.muted(&shorten(&playlist.describe(), 30));
        },
    );
    if clicked {
        state.navigate(Page::Smart(playlist.id));
    }
}

pub fn genre_tile(ui: &mut Ui, state: &mut State, genre: &nari_core::ipc::Genre, width: f32) {
    let clicked = ui.card(
        CardOpts::new()
            .id(format!("genre-card-{}", genre.id))
            .hoverable(true)
            .width(Size::Px(width))
            .height(Size::Px(96.0))
            .pad(12.0)
            .gap(4.0),
        |ui| {
            // Nora draws a genre through the first cover it owns, sideways. The
            // text-only card was the one page with no artwork at all.
            let texture = state
                .library
                .songs
                .iter()
                .find(|song| {
                    song.genres
                        .iter()
                        .any(|name| name.eq_ignore_ascii_case(&genre.name))
                })
                .and_then(|song| state.cover(song));
            ui.row(BoxOpts::new().width(Size::Fill).gap(12.0), |ui| {
                cover(ui, texture, 72.0, 8.0);
                ui.column(BoxOpts::new().gap(2.0), |ui| {
                    ui.text(&shorten(&genre.name, 20));
                    ui.muted(&count_label(genre.song_count as usize, "song", "songs"));
                });
            });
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
pub fn arrange(songs: Vec<Song>, sort: Sort, filter: Filter) -> Vec<Song> {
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
        };
        if sort.descending {
            order.reverse()
        } else {
            order
        }
    });
    songs
}
