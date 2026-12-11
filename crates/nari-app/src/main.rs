// SPDX-License-Identifier: GPL-3.0-or-later

//! Nari, a desktop music player.

// Release builds are windowed; debug keeps the console so `RUST_LOG` output and
// `--scan` stay visible.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod discord;
mod hotkeys;
mod pages;
mod placement;
mod power;
mod scrobble;
mod shortcuts;
mod single_instance;
mod state;
mod theme;
mod tray;
mod widgets;

use std::path::Path;

use nari_core::{scan, Database, DEFAULT_MUSIC_EXTENSIONS};
use ryuko::{
    icons, App, AppDesc, BoxOpts, ButtonOpts, ButtonVariant, Color, Key, MenuItemOpts, Mods,
    NavOpts, PopoverOpts, Size, SliderOpts, TitleBarOpts, Token, Ui,
};

use crate::state::{Page, State};
use crate::widgets::{clock, count_label, cover, shorten};

/// How long ago a notification arrived, in the shortest form that still reads.
fn ago(elapsed: std::time::Duration) -> String {
    let seconds = elapsed.as_secs();
    if seconds < 60 {
        "just now".to_string()
    } else if seconds < 3_600 {
        format!("{}m ago", seconds / 60)
    } else if seconds < 86_400 {
        format!("{}h ago", seconds / 3_600)
    } else {
        format!("{}d ago", seconds / 86_400)
    }
}
fn title_bar(ui: &mut Ui, state: &mut State) {
    ui.title_bar(
        "main-title",
        TitleBarOpts::new().icon("ナリ").title("Nari"),
        |ui| {
            ui.row(BoxOpts::new().gap(4.0), |ui| {
                if ui.icon_button(icons::ARROW_LEFT, ButtonOpts::new().tooltip("Back")) {
                    state.go_back();
                }
                if ui.icon_button(icons::ARROW_RIGHT, ButtonOpts::new().tooltip("Forward")) {
                    state.go_forward();
                }
            });
            ui.secondary(state.page.title());
            ui.row(BoxOpts::new().width(Size::Grow(1.0)), |_| {});
            let unread = state
                .notifications
                .iter()
                .filter(|entry| !entry.read)
                .count();
            let tip = if unread > 0 {
                format!("{unread} new")
            } else {
                "Notifications".to_string()
            };
            if ui.icon_button(
                icons::BELL,
                ButtonOpts::new().tooltip(tip).selected(unread > 0),
            ) {
                for entry in &mut state.notifications {
                    entry.read = true;
                }
                ui.popover_toggle("notifications");
            }
            let entries: Vec<(String, String)> = state
                .notifications
                .iter()
                .rev()
                .take(8)
                .map(|entry| (entry.text.clone(), ago(entry.at.elapsed())))
                .collect();
            let mut clear = false;
            // Screenshot aid: `NARI_NOTIFICATIONS=1` opens the panel without a
            // click.
            if std::env::var_os("NARI_NOTIFICATIONS").is_some() {
                ui.popover_open("notifications");
            }
            ui.popover("notifications", PopoverOpts::new().width(320.0), |ui| {
                if entries.is_empty() {
                    ui.secondary("Nothing has happened yet.");
                }
                for (text, when) in &entries {
                    ui.row(BoxOpts::new().width(Size::Fill).gap(12.0), |ui| {
                        ui.text(&shorten(text, 48));
                        ui.spacer();
                        ui.muted(when);
                    });
                }
                if !entries.is_empty() {
                    ui.menu_separator();
                    if ui.menu_item("Clear all", MenuItemOpts::new().icon(icons::TRASH_2)) {
                        clear = true;
                    }
                }
            });
            if clear {
                state.notifications.clear();
                ui.popover_close("notifications");
            }

            if !state.online {
                ui.badge("Offline", ryuko::BadgeOpts::new());
            }
            if ui.icon_button(icons::SETTINGS, ButtonOpts::new().tooltip("Settings")) {
                state.navigate(Page::Settings);
            }
            ui.theme_switcher(&mut state.theme, true);
        },
    );
}

fn sidebar(ui: &mut Ui, state: &mut State) {
    ui.column(
        BoxOpts::new()
            .width(Size::Px(212.0))
            .height(Size::Fill)
            .pad_xy(10.0, 14.0)
            .gap(2.0)
            .bg(Color::token(Token::Surface))
            .border(1.0, Color::token(Token::Border)),
        |ui| {
            ui.nav_section("Library");
            for (page, label, icon) in Page::NAV {
                let opts = NavOpts::new()
                    .icon(icon)
                    .selected(state.page.section() == page)
                    .group("library");
                if ui.nav_item(label, opts) {
                    state.navigate(page);
                }
            }

            ui.nav_section("Collection");
            let favorites = NavOpts::new()
                .icon(icons::HEART)
                .selected(state.page == Page::Favorites)
                .group("collection");
            if ui.nav_item("Favorites", favorites) {
                state.navigate(Page::Favorites);
            }
            let history = NavOpts::new()
                .icon(icons::HISTORY)
                .selected(state.page == Page::History)
                .group("collection");
            if ui.nav_item("History", history) {
                state.navigate(Page::History);
            }

            ui.spacer();
        },
    );
}

/// A fixed vertical gap. CUI boxes only take symmetric padding, so this is how
/// a column gets nudged off its centre.
fn gap(ui: &mut Ui, height: f32) {
    ui.row(BoxOpts::new().height(Size::Px(height)), |_| {});
}

fn player_bar(ui: &mut Ui, state: &mut State) {
    ui.row(
        BoxOpts::new()
            .height(Size::Px(92.0))
            .pad_xy(20.0, 8.0)
            .gap(14.0)
            .bg(Color::token(Token::Surface))
            .border(1.0, Color::token(Token::Border)),
        |ui| {
            let song = state.now_playing().cloned();
            let cover_tex = song.as_ref().and_then(|song| state.cover(song));
            let favorite = song.as_ref().map(|song| (song.id, song.is_favorite));

            ui.row(BoxOpts::new().width(Size::Px(280.0)).gap(10.0), |ui| {
                cover(ui, cover_tex, 56.0, 8.0);
                ui.column(
                    BoxOpts::new()
                        .width(Size::Grow(1.0))
                        .height(Size::Px(56.0))
                        .gap(2.0),
                    |ui| {
                        match &song {
                            Some(song) => {
                                if ui.link(&shorten(&song.title, 30)) {
                                    state.navigate(Page::SongInfo(song.id));
                                }
                            }
                            None => ui.text("Nothing playing"),
                        }
                        match &song {
                            Some(song) => {
                                let artists = song.artists.join(", ");
                                if ui.link(&shorten(&artists, 30)) {
                                    let id = song
                                        .artists
                                        .first()
                                        .and_then(|first| {
                                            state
                                                .library
                                                .artists
                                                .iter()
                                                .find(|artist| &artist.name == first)
                                        })
                                        .map(|artist| artist.id);
                                    if let Some(id) = id {
                                        state.navigate(Page::ArtistInfo(id));
                                    }
                                }
                            }
                            None => ui.secondary("Nari"),
                        }
                    },
                );
            });

            ui.column(
                BoxOpts::new()
                    .width(Size::Grow(1.0))
                    .height(Size::Fill)
                    .pad_xy(0.0, 4.0),
                |ui| {
                    // The row's own padding drops the transport a few pixels
                    // below the bar's centre, toward the seek row.
                    ui.row(
                        BoxOpts::new().width(Size::Fill).gap(6.0).pad_xy(0.0, 6.0),
                        |ui| {
                            ui.spacer();
                            let shuffled = state.queue.is_shuffled();
                            if ui.icon_button(
                                icons::SHUFFLE,
                                ButtonOpts::new().selected(shuffled).tooltip(if shuffled {
                                    "Shuffle on"
                                } else {
                                    "Shuffle off"
                                }),
                            ) {
                                if shuffled {
                                    state.queue.unshuffle();
                                } else {
                                    state.queue.shuffle();
                                }
                                state.apply_queue();
                            }
                            if ui.icon_button(
                                icons::SKIP_BACK,
                                ButtonOpts::new().tooltip("Previous"),
                            ) {
                                state.previous();
                            }
                            let icon = if state.playing {
                                icons::PAUSE
                            } else {
                                icons::PLAY
                            };
                            if ui.icon_button(
                                icon,
                                ButtonOpts::new().variant(ButtonVariant::Primary),
                            ) {
                                state.play_pause();
                            }
                            if ui
                                .icon_button(icons::SKIP_FORWARD, ButtonOpts::new().tooltip("Next"))
                            {
                                state.next();
                            }
                            let repeat = state.repeat;
                            if ui.icon_button(
                                icons::REPEAT,
                                ButtonOpts::new()
                                    .selected(repeat != nari_core::queue::RepeatMode::Off)
                                    .tooltip(match repeat {
                                        nari_core::queue::RepeatMode::Off => "Repeat off",
                                        nari_core::queue::RepeatMode::All => "Repeat all",
                                        nari_core::queue::RepeatMode::One => "Repeat one",
                                    }),
                            ) {
                                state.repeat = match state.repeat {
                                    nari_core::queue::RepeatMode::Off => {
                                        nari_core::queue::RepeatMode::All
                                    }
                                    nari_core::queue::RepeatMode::All => {
                                        nari_core::queue::RepeatMode::One
                                    }
                                    nari_core::queue::RepeatMode::One => {
                                        nari_core::queue::RepeatMode::Off
                                    }
                                };
                                state.queue.set_repeat(state.repeat);
                            }
                            if let Some((song_id, favorite)) = favorite {
                                if widgets::heart(ui, favorite) {
                                    state.toggle_favorite(song_id);
                                }
                            }
                            ui.spacer();
                        },
                    );
                    ui.spacer();
                    ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                        ui.muted(&clock(state.position));
                        let mut value = state.seek_preview.unwrap_or(state.position as f32);
                        // An empty label hides the slider's title row, which was
                        // pushing the track out of the bar; the id is scoped so
                        // the two unlabelled sliders stay distinct.
                        let mut changed = false;
                        let shown = value;
                        ui.with_id("seek", |ui| {
                            changed = ui.slider(
                                "",
                                &mut value,
                                0.0,
                                state.duration.max(1.0) as f32,
                                SliderOpts::new().show_value(false),
                            );
                        });
                        // The slider rewrites its value through two float
                        // round-trips, so it reports a change every frame by a
                        // fraction of a millisecond. Acting on that seeks on
                        // every frame and restarts the audio output, which is
                        // heard as constant stutter; a real drag moves far more.
                        if changed && (value - shown).abs() > 0.2 {
                            state.seek_preview = Some(value);
                            state.seek_to(value as f64);
                        }
                        if let Some(preview) = state.seek_preview {
                            if (state.position as f32 - preview).abs() < 1.0 {
                                state.seek_preview = None;
                            }
                        }
                        ui.muted(&clock(state.duration));
                    });
                },
            );

            ui.column(BoxOpts::new().height(Size::Fill), |ui| {
                ui.spacer();
                ui.row(BoxOpts::new().gap(6.0), |ui| {
                    let icon = if state.muted {
                        icons::VOLUME_X
                    } else {
                        icons::VOLUME_2
                    };
                    if ui.icon_button(icon, ButtonOpts::new().tooltip("Mute")) {
                        state.muted = !state.muted;
                        let volume = if state.muted { 0.0 } else { state.volume };
                        if let Some(player) = state.player.as_ref() {
                            let _ = player.set_volume(volume);
                        }
                    }
                    let mut volume = state.volume as f32;
                    let mut changed = false;
                    ui.with_id("volume", |ui| {
                        changed = ui.slider(
                            "",
                            &mut volume,
                            0.0,
                            100.0,
                            SliderOpts::new().show_value(false).width(Size::Px(90.0)),
                        );
                    });
                    if changed {
                        state.set_volume(volume as f64);
                    }
                    ui.row(
                        BoxOpts::new().width(Size::Px(38.0)).height(Size::Px(28.0)),
                        |ui| {
                            ui.muted(&format!("{}%", state.volume.round()));
                        },
                    );
                    if ui.icon_button(icons::MOON, ButtonOpts::new().tooltip("Sleep timer")) {
                        ui.popover_toggle("sleep-timer");
                    }
                    let mut sleep_choice: Option<Option<u32>> = None;
                    ui.popover("sleep-timer", PopoverOpts::new().width(170.0), |ui| {
                        if ui.menu_item("Off", MenuItemOpts::new()) {
                            sleep_choice = Some(None);
                        }
                        for minutes in [15, 30, 45, 60, 90] {
                            if ui.menu_item(&format!("{minutes} minutes"), MenuItemOpts::new()) {
                                sleep_choice = Some(Some(minutes));
                            }
                        }
                    });
                    if let Some(minutes) = sleep_choice {
                        ui.popover_close("sleep-timer");
                        state.set_sleep_timer(minutes);
                    }
                    if ui.icon_button(icons::LIST, ButtonOpts::new().tooltip("Queue")) {
                        state.navigate(Page::Queue);
                    }
                    if ui.icon_button(icons::FILE_TEXT, ButtonOpts::new().tooltip("Lyrics")) {
                        state.navigate(Page::Lyrics);
                    }
                    if ui.icon_button(icons::MAXIMIZE_2, ButtonOpts::new().tooltip("Now playing")) {
                        state.navigate(Page::Fullscreen);
                    }
                });
                // Lifts the whole cluster above the bar's centre.
                gap(ui, 18.0);
            });
        },
    );
}

/// Global shortcuts. Skipped while a text field has the keyboard.
/// The combination bound to an action, with the shipped default as fallback.
fn chord(state: &State, action: &str) -> (Mods, Key) {
    let default = nari_core::settings::SHORTCUT_ACTIONS
        .iter()
        .find(|(id, _, _)| *id == action)
        .map(|(_, _, key)| *key)
        .unwrap_or("");
    let combo = state.key_combo(action, default);
    (combo.mods, combo.key)
}

fn shortcuts(ui: &mut Ui, state: &mut State) {
    if ui.wants_keyboard() {
        return;
    }
    let (mods, key) = chord(state, "play_pause");
    if ui.shortcut(mods, key) {
        state.play_pause();
    }
    let (mods, key) = chord(state, "previous");
    if ui.shortcut(mods, key) {
        state.previous();
    }
    let (mods, key) = chord(state, "next");
    if ui.shortcut(mods, key) {
        state.next();
    }
    let step = state.settings.seek_interval_secs as f64;
    let (mods, key) = chord(state, "back_10s");
    if ui.shortcut(mods, key) {
        state.nudge_seek(-step);
    }
    let (mods, key) = chord(state, "forward_10s");
    if ui.shortcut(mods, key) {
        state.nudge_seek(step);
    }
    let (mods, key) = chord(state, "volume_up");
    if ui.shortcut(mods, key) {
        let volume = (state.volume + 5.0).min(100.0);
        state.set_volume(volume);
    }
    let (mods, key) = chord(state, "volume_down");
    if ui.shortcut(mods, key) {
        let volume = (state.volume - 5.0).max(0.0);
        state.set_volume(volume);
    }
    let (mods, key) = chord(state, "mute");
    if ui.shortcut(mods, key) {
        state.toggle_mute();
    }
    let (mods, key) = chord(state, "shuffle");
    if ui.shortcut(mods, key) {
        state.toggle_shuffle();
    }
    let (mods, key) = chord(state, "repeat");
    if ui.shortcut(mods, key) {
        state.cycle_repeat();
    }
    let (mods, key) = chord(state, "favorite");
    if ui.shortcut(mods, key) {
        if let Some(song) = state.now_playing() {
            let id = song.id;
            state.toggle_favorite(id);
        }
    }
    let (mods, key) = chord(state, "lyrics");
    if ui.shortcut(mods, key) {
        state.navigate(Page::Lyrics);
    }
    let (mods, key) = chord(state, "queue");
    if ui.shortcut(mods, key) {
        state.navigate(Page::Queue);
    }
    let (mods, key) = chord(state, "search");
    if ui.shortcut(mods, key) {
        state.navigate(Page::Search);
    }
    let (mods, key) = chord(state, "back");
    if ui.shortcut(mods, key) {
        state.go_back();
    }
    let (mods, key) = chord(state, "forward");
    if ui.shortcut(mods, key) {
        state.go_forward();
    }
}

/// Notifications sit above the player bar, right aligned, one at a time. CUI's
/// own toast layer anchors to the window bottom, where the player bar covers
/// it, so the message is drawn in the layout instead.
fn toasts(ui: &mut Ui, state: &mut State) {
    let frame = state.frame;
    state
        .toasts
        .retain(|toast| frame.saturating_sub(toast.frame) < 240);
    let Some(message) = state.toasts.last().map(|toast| toast.text.clone()) else {
        return;
    };
    ui.row(
        BoxOpts::new().width(Size::Fill).pad_xy(28.0, 6.0).gap(8.0),
        |ui| {
            ui.spacer();
            ui.boxed(
                BoxOpts::new()
                    .width(Size::Px(320.0))
                    .pad(10.0)
                    .radius(10.0)
                    .bg(Color::token(Token::SurfaceRaised))
                    .border(1.0, Color::token(Token::Border)),
                |ui| ui.text(&message),
            );
        },
    );
}

/// Dialogs that are not a page: currently the playlist picker.
fn overlays(ui: &mut Ui, state: &mut State) {
    if let Some(song_id) = state.add_to_playlist_song {
        let playlists = state.library.playlists.clone();
        let mut open = true;
        let mut chosen: Option<i64> = None;
        ui.dialog(
            "Add to playlist",
            &mut open,
            ryuko::DialogOpts::new(),
            |ui| {
                if playlists.is_empty() {
                    ui.secondary("No playlists yet. Create one on the Playlists page.");
                }
                ui.column(BoxOpts::new().gap(4.0), |ui| {
                    for playlist in &playlists {
                        if ui.button(&playlist.name, ButtonOpts::new().icon(icons::LIST)) {
                            chosen = Some(playlist.id);
                        }
                    }
                });
            },
        );
        if let Some(playlist_id) = chosen {
            if let Some(db) = &state.db {
                let _ = nari_core::queries::add_to_playlist(db, playlist_id, song_id);
                state.toast("Added to playlist");
            }
            state.add_to_playlist_song = None;
        } else if !open {
            state.add_to_playlist_song = None;
        }
    }

    if let Some(song_id) = state.metadata_for {
        let candidates = state.metadata_results.clone();
        let mut open = true;
        let mut chosen: Option<usize> = None;
        let mut cover: Option<usize> = None;
        ui.dialog(
            "Online metadata",
            &mut open,
            ryuko::DialogOpts::new().description(
                "Pick the match to copy into the fields. Nothing is written until you save.",
            ),
            |ui| {
                if candidates.is_empty() {
                    ui.secondary("No match came back; the network may be down.");
                }
                ui.column(BoxOpts::new().width(Size::Fill).gap(4.0), |ui| {
                    for (index, candidate) in candidates.iter().enumerate() {
                        ui.row(BoxOpts::new().width(Size::Fill).gap(6.0), |ui| {
                            if ui.button(&shorten(&candidate.label(), 62), ButtonOpts::new()) {
                                chosen = Some(index);
                            }
                            if candidate.cover_url.is_some()
                                && ui.icon_button(
                                    icons::IMAGE,
                                    ButtonOpts::new().tooltip("Use this cover"),
                                )
                            {
                                cover = Some(index);
                            }
                        });
                    }
                });
            },
        );
        if let Some(url) = cover
            .and_then(|index| candidates.get(index))
            .and_then(|row| row.cover_url.as_deref())
        {
            state.fetch_cover(song_id, url);
        } else if let Some(index) = chosen {
            if let Some(candidate) = candidates.get(index) {
                state.apply_candidate(candidate);
            }
        } else if !open {
            state.metadata_for = None;
        }
        if state.tag_form.as_ref().map(|form| form.song_id) != Some(song_id) {
            state.metadata_for = None;
        }
    }

    if let Some(from) = state.merge_artist_from {
        let Some(source) = state.library.artist(from).cloned() else {
            state.merge_artist_from = None;
            return;
        };
        let mut open = true;
        let mut chosen: Option<i64> = None;
        let mut cancelled = false;
        ui.dialog(
            "Merge artist",
            &mut open,
            ryuko::DialogOpts::new(),
            |ui| {
                ui.secondary(&format!(
                    "Every song and album credited to {} will now name the artist you pick, and {} will be removed from the list.",
                    source.name, source.name
                ));
                ui.input(
                    "merge-filter",
                    &mut state.merge_filter,
                    ryuko::InputOpts::new().placeholder("Find an artist"),
                );
                let needle = state.merge_filter.as_str().to_lowercase();
                let matches: Vec<(i64, String)> = state
                    .library
                    .artists
                    .iter()
                    .filter(|artist| artist.id != from)
                    .filter(|artist| needle.is_empty() || artist.name.to_lowercase().contains(&needle))
                    .take(12)
                    .map(|artist| (artist.id, artist.name.clone()))
                    .collect();
                ui.column(BoxOpts::new().gap(4.0), |ui| {
                    for (target, name) in &matches {
                        if ui.button(name, ButtonOpts::new().icon(icons::USERS)) {
                            chosen = Some(*target);
                        }
                    }
                });
                if matches.is_empty() {
                    ui.muted("No artist matches that name.");
                }
                if ui.button("Cancel", ButtonOpts::new().variant(ButtonVariant::Ghost)) {
                    cancelled = true;
                }
            },
        );
        if let Some(target) = chosen {
            if let Some(db) = &state.db {
                match nari_core::library::merge_artists(db, from, target) {
                    Ok(moved) => {
                        state.toast(format!(
                            "Merged {} into another artist",
                            count_label(moved, "song", "songs")
                        ));
                        let target_name = state
                            .library
                            .artist(target)
                            .map(|artist| artist.name.clone());
                        state.merge_artist_from = None;
                        state.reload(ui);
                        if let Some(name) = target_name {
                            if let Some(id) = state
                                .library
                                .artists
                                .iter()
                                .find(|artist| artist.name == name)
                                .map(|artist| artist.id)
                            {
                                state.navigate(Page::ArtistInfo(id));
                            }
                        }
                    }
                    Err(error) => state.toast(format!("Merge failed: {error}")),
                }
            }
        } else if cancelled || !open {
            state.merge_artist_from = None;
        }
    }
    if let Some(song_id) = state.delete_song {
        let song = state.library.song(song_id).cloned();
        let mut open = true;
        let mut confirmed = false;
        let mut dismissed = false;
        ui.dialog(
            "Delete file",
            &mut open,
            ryuko::DialogOpts::new()
                .description("The file goes to the Recycle Bin, so this can be undone there."),
            |ui| match &song {
                Some(song) => {
                    ui.text(&shorten(&song.title, 48));
                    ui.secondary(&shorten(&song.path, 60));
                    ui.dialog_footer(|ui| {
                        if ui.button("Cancel", ButtonOpts::new()) {
                            dismissed = true;
                        }
                        if ui.button("Delete", ButtonOpts::new().variant(ButtonVariant::Danger)) {
                            confirmed = true;
                        }
                    });
                }
                None => {
                    // The row can disappear between the menu and the dialog.
                    dismissed = true;
                }
            },
        );
        if confirmed {
            state.delete_file(song_id);
            state.delete_song = None;
        } else if dismissed || !open {
            state.delete_song = None;
        }
    }

    if let Some(song_id) = state.artwork_save_for {
        let name = state.artwork_file_name(song_id);
        if let Some(chosen) = ui.file_picker(
            "save-artwork",
            &mut state.artwork_save_picker,
            ryuko::FilePickerOpts::new()
                .save(true)
                .name(&name)
                .filter("*.png;*.jpg;*.jpeg;*.webp")
                .filter_label("Images")
                .title("Save the artwork"),
        ) {
            state.artwork_save_for = None;
            state.save_artwork(song_id, Path::new(&chosen));
        }
    }
    if let Some(folder_id) = state.folder_to_ignore {
        let folder = state.library.folder(folder_id).cloned();
        let mut open = true;
        let mut confirmed = false;
        let mut dismissed = false;
        ui.dialog(
            "Ignore folder",
            &mut open,
            ryuko::DialogOpts::new().description(
                "Its tracks leave the library and their playlist entries. The files stay on disk; \
                 Include folder scans them back.",
            ),
            |ui| match &folder {
                Some(folder) => {
                    ui.secondary(&shorten(&folder.path, 60));
                    ui.muted(&count_label(folder.song_count as usize, "track", "tracks"));
                    ui.dialog_footer(|ui| {
                        if ui.button("Cancel", ButtonOpts::new()) {
                            dismissed = true;
                        }
                        if ui.button("Ignore", ButtonOpts::new().variant(ButtonVariant::Danger)) {
                            confirmed = true;
                        }
                    });
                }
                None => {
                    dismissed = true;
                }
            },
        );
        if confirmed {
            state.ignore_folder(folder_id, true);
            state.folder_to_ignore = None;
        } else if dismissed || !open {
            state.folder_to_ignore = None;
        }
    }
}

fn parse_page(name: &str) -> Option<Page> {
    let key = name.to_ascii_lowercase();
    match key.as_str() {
        "home" => Some(Page::Home),
        "search" => Some(Page::Search),
        "songs" => Some(Page::Songs),
        "albums" => Some(Page::Albums),
        "artists" => Some(Page::Artists),
        "genres" => Some(Page::Genres),
        "folders" => Some(Page::Folders),
        "playlists" => Some(Page::Playlists),
        "stats" | "statistics" => Some(Page::Stats),
        "favorites" => Some(Page::Favorites),
        "history" => Some(Page::History),
        "queue" => Some(Page::Queue),
        "lyrics" => Some(Page::Lyrics),
        "settings" => Some(Page::Settings),
        "fullscreen" | "nowplaying" => Some(Page::Fullscreen),
        _ => key
            .strip_prefix("song-edit-")
            .and_then(|id| id.parse().ok())
            .map(Page::SongEdit)
            .or_else(|| {
                key.strip_prefix("song-")
                    .filter(|rest| !rest.starts_with("edit-"))
                    .and_then(|id| id.parse().ok())
                    .map(Page::SongInfo)
            })
            .or_else(|| {
                key.strip_prefix("album-")
                    .and_then(|id| id.parse().ok())
                    .map(Page::AlbumInfo)
            })
            .or_else(|| {
                key.strip_prefix("artist-")
                    .and_then(|id| id.parse().ok())
                    .map(Page::ArtistInfo)
            })
            .or_else(|| {
                key.strip_prefix("folder-")
                    .and_then(|id| id.parse().ok())
                    .map(Page::FolderInfo)
            })
            .or_else(|| {
                key.strip_prefix("playlist-")
                    .and_then(|id| id.parse().ok())
                    .map(Page::PlaylistInfo)
            }),
    }
}

/// Screenshot aid: `NARI_DEMO=1` fills an empty queue from the library so the
/// queue and now-playing pages can be captured without clicking. It never
/// touches the audio decoder.
fn demo_queue(state: &mut State) {
    if std::env::var("NARI_DEMO").is_err() || state.library.songs.is_empty() {
        return;
    }
    if state.queue.entries().is_empty() {
        // Favourites first: the demo is for screenshots, and a file with no
        // tags shows up as a hash name in the middle of the list.
        let favourites: Vec<_> = state
            .library
            .songs
            .iter()
            .filter(|song| song.is_favorite)
            .collect();
        let pool = if favourites.len() >= 4 {
            favourites
        } else {
            state.library.songs.iter().collect()
        };
        let entries: Vec<nari_core::queue::QueueEntry> = pool
            .into_iter()
            .take(12)
            .map(|song| nari_core::queue::QueueEntry {
                song_id: song.id,
                path: song.path.clone(),
            })
            .collect();
        state.queue.load(entries, 0);
    }
    // The pages read the track from the player status, which the demo never
    // starts, so point them at the current entry after every status sync.
    if state.now_path.is_none() {
        state.now_path = state.queue.current().map(|entry| entry.path.clone());
        state.duration = state
            .queue
            .current()
            .and_then(|entry| state.library.song(entry.song_id))
            .map(|song| song.duration_secs)
            .unwrap_or(0.0);
    }
}

/// Chrome and this player share two cores with the audio device, so a busy
/// background page can push the audio thread past its buffer. Above normal is
/// the smallest step that keeps nari scheduled ahead of it.
#[cfg(windows)]
fn raise_process_priority() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetPriorityClass(process: isize, class: u32) -> i32;
    }
    const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
    unsafe {
        SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
    }
}

#[cfg(not(windows))]
fn raise_process_priority() {}

fn main() {
    env_logger::init();
    log::info!("nari starting");
    raise_process_priority();

    let args: Vec<String> = std::env::args().collect();
    let open_arg = args
        .iter()
        .skip(1)
        .find(|argument| nari_core::associate::open_target(argument).is_some())
        .cloned();

    // A second launch would share the database and the settings file with the
    // first. Focus the window that is already running and hand it the file it
    // was asked to open, because that instance owns every surface.
    if std::env::var_os("NARI_MULTI_INSTANCE").is_none() && !single_instance::acquire() {
        if let Some(target) = &open_arg {
            if let Err(error) = nari_core::associate::forward(target) {
                log::warn!("could not forward {target}: {error}");
            }
        }
        log::info!("another Nari is running, exiting");
        return;
    }
    // The two command-line actions report a failure as a message and a non-zero
    // exit, not a panic: a script that calls them reads the exit code.
    if args.len() > 1 && args[1] == "--register" {
        match nari_core::associate::register() {
            Ok(()) => {
                println!("registered");
                return;
            }
            Err(error) => {
                eprintln!("could not register the file types: {error}");
                std::process::exit(1);
            }
        }
    }
    if args.len() > 2 && args[1] == "--scan" {
        let run = Database::open()
            .and_then(|db| scan::scan_folder(&db, Path::new(&args[2]), DEFAULT_MUSIC_EXTENSIONS));
        match run {
            Ok(summary) => {
                println!("{summary:?}");
                return;
            }
            Err(error) => {
                eprintln!("scan failed: {error}");
                std::process::exit(1);
            }
        }
    }

    // A staged backup has to land before anything opens the database.
    match nari_core::backup::apply_staged_import() {
        Ok(true) => log::info!("staged backup applied"),
        Ok(false) => {}
        Err(error) => log::error!("staged backup failed: {error}"),
    }

    let mut state = State::default();
    state.open_request = open_arg;
    // Screenshot aid: `NARI_OFFLINE=1` shows the badge without unplugging.
    if std::env::var_os("NARI_OFFLINE").is_some() {
        state.online = false;
    }
    if let Ok(page) = std::env::var("NARI_PAGE") {
        if let Some(found) = parse_page(&page) {
            state.page = found;
        }
    }
    // Screenshot aid: `NARI_MERGE=1` opens the merge dialog for the artist
    // page already on screen.
    if std::env::var_os("NARI_MERGE").is_some() {
        if let Page::ArtistInfo(id) = state.page {
            state.merge_artist_from = Some(id);
        }
    }
    // Screenshot aid: `NARI_SETTINGS_TAB=1` opens a settings tab without a click.
    if let Ok(tab) = std::env::var("NARI_SETTINGS_TAB") {
        if let Ok(index) = tab.parse::<i32>() {
            state.settings_tab = index.clamp(0, 8);
        }
    }
    let mut app = App::new(AppDesc::new("Nari").size(1180, 760));
    let trace = std::env::var("NARI_TRACE").is_ok();
    let mut frames = 0u32;
    let mut started = std::time::Instant::now();
    let mut worst = std::time::Duration::ZERO;

    while app.frame(|ui| {
        let frame_start = std::time::Instant::now();
        state.frame += 1;
        theme::load_fonts(ui, &mut state);
        state.load(ui);
        state.start_update_check();
        state.poll_open_request();
        state.apply_open_request();
        state.sync_player();
        state.tick_fade();
        // Sorting happens while the page draws, so last frame's choice is what
        // lands here; the write only runs when a value really changed.
        state.save_view();
        // CUI centres the window as it creates it, so the saved rectangle is
        // applied a frame later, once there is a window to move.
        if !state.placement_restored && state.frame >= 2 {
            state.placement_restored = true;
            if let Some(bounds) = state
                .settings
                .window_bounds
                .get("main")
                .and_then(|text| placement::parse(text))
            {
                placement::apply(bounds);
            }
        }
        // A drag ends between frames, so the rectangle is sampled on a clock
        // rather than on a window event CUI does not forward. Counting frames
        // instead would stretch the interval to minutes: an idle Nari paints
        // about ten frames a second.
        if state.placement_checked.elapsed() >= std::time::Duration::from_secs(2) {
            state.placement_checked = std::time::Instant::now();
            if let Some((x, y, width, height)) = placement::current() {
                let text = format!("{x},{y},{width},{height}");
                if state.settings.window_bounds.get("main") != Some(&text) {
                    state
                        .settings
                        .window_bounds
                        .insert("main".to_string(), text);
                    state.save_settings();
                }
            }
        }
        while let Ok(key) = state.media.try_recv() {
            match key {
                crate::hotkeys::MediaKey::PlayPause => state.play_pause(),
                crate::hotkeys::MediaKey::Next => state.next(),
                crate::hotkeys::MediaKey::Previous => state.previous(),
                crate::hotkeys::MediaKey::Stop => {
                    if state.playing {
                        state.play_pause();
                    }
                }
            }
        }
        crate::tray::set_close_to_tray(state.settings.close_to_tray);
        crate::tray::set_tray_single_click(state.settings.tray_single_click);
        crate::power::keep_awake(state.playing && state.settings.prevent_screen_sleep);
        while let Ok(command) = state.tray.try_recv() {
            match command {
                crate::tray::TrayCommand::PlayPause => state.play_pause(),
                crate::tray::TrayCommand::Next => state.next(),
                crate::tray::TrayCommand::Previous => state.previous(),
            }
        }
        // Screenshot aid: `NARI_THEME=light` pins the mode after settings load.
        if let Ok(choice) = std::env::var("NARI_THEME") {
            state.theme = match choice.as_str() {
                "light" => ryuko::ThemeChoice::Light,
                "dark" => ryuko::ThemeChoice::Dark,
                _ => ryuko::ThemeChoice::System,
            };
        }
        state.poll_watch();
        state.poll_update();
        state.poll_jobs(ui);
        demo_queue(&mut state);
        // Screenshot aid: `NARI_SONG=13` points the player at one library
        // song, because some pages need a track that actually has lyrics. It
        // runs before the lyrics refresh and replaces whatever the resume
        // restored.
        if let Ok(wanted) = std::env::var("NARI_SONG") {
            if let Ok(id) = wanted.parse::<i64>() {
                if let Some(song) = state.library.song(id) {
                    let path = song.path.clone();
                    state.now_path = Some(path);
                }
            }
        }
        state.refresh_lyrics();
        // Screenshot aid: `NARI_TRANSLATE=1` asks for a translation once the
        // lyrics are in.
        if std::env::var_os("NARI_TRANSLATE").is_some()
            && state.frame == 3
            && state.lyrics_alt.is_none()
            && state.lyrics_alt_rx.is_none()
        {
            state.request_lyrics_alt(false);
        }
        // The edit page sets the flag inside its frame; the lookup needs the
        // form back in the state, which happens at the end of that frame.
        // Screenshot aid: `NARI_METADATA=1` runs the lookup on the open edit
        // page once.
        if std::env::var_os("NARI_METADATA").is_some()
            && state.frame == 3
            && state.metadata_rx.is_none()
            && state.metadata_for.is_none()
        {
            state.metadata_search_requested = true;
        }
        // Screenshot aid: `NARI_TIMING=1` opens the timing bar.
        if std::env::var_os("NARI_TIMING").is_some() && !state.lyrics_timing {
            state.lyrics_timing = true;
        }
        // Screenshot aid: `NARI_COVER=1` takes the first candidate's cover as
        // soon as the lookup comes back.
        if std::env::var_os("NARI_COVER").is_some() && state.cover_fetch_rx.is_none() {
            if let Some(url) = state
                .metadata_results
                .first()
                .and_then(|row| row.cover_url.clone())
            {
                if let Some(id) = state.metadata_for {
                    state.metadata_for = None;
                    state.fetch_cover(id, &url);
                }
            }
        }
        if state.metadata_search_requested {
            state.metadata_search_requested = false;
            state.search_metadata();
        }
        // Screenshot aid: `NARI_LYRICS_EDIT=1` opens the editor once, on the
        // demo track, because the playhead only exists after the first frame.
        if std::env::var_os("NARI_LYRICS_EDIT").is_some()
            && state.frame == 3
            && state.lyrics_edit.is_none()
        {
            state.begin_lyrics_edit();
        }
        // Debug aid: `NARI_PLAY=1` starts the first library song, so playback
        // cost can be measured without a click.
        if std::env::var("NARI_PLAY").is_ok() && state.frame == 4 && !state.playing {
            if let Some(id) = state.library.songs.first().map(|song| song.id) {
                // Barely audible: these runs are measurements, not listening.
                if let Some(player) = state.player.as_ref() {
                    let _ = player.set_volume(1.0);
                }
                let ids: Vec<i64> = state.library.songs.iter().map(|song| song.id).collect();
                state.play_from(&ids, id);
            }
        }
        // Theme debugging: `NARI_ACCENT=#f18c11` pins the palette to one colour.
        if let Ok(hex) = std::env::var("NARI_ACCENT") {
            state.accent = theme::parse_hex(&hex);
        }
        // `NARI_STYLE=rich` pins the palette depth for a screenshot.
        if let Ok(style) = std::env::var("NARI_STYLE") {
            state.settings.dynamic_style = usize::from(style == "rich");
        }
        // `NARI_FILTER=favorites` pins the song list filter for a screenshot.
        if let Ok(filter) = std::env::var("NARI_FILTER") {
            state.filter = match filter.as_str() {
                "favorites" => crate::state::Filter::Favorites,
                "non-favorites" => crate::state::Filter::NonFavorites,
                "blacklisted" => crate::state::Filter::Blacklisted,
                _ => crate::state::Filter::All,
            };
        }
        // `set_theme` rebuilds the whole palette, so calling it every frame wipes
        // the cover colours `apply_accent` mixed in a frame earlier.
        let mode = theme::theme_mode(state.theme);
        if ui.theme_mode() != mode {
            ui.set_theme(mode);
            state.accent_applied = None;
        }
        theme::apply_accent(
            ui,
            if state.settings.dynamic_theme {
                state.accent
            } else {
                None
            },
            theme::VARIANTS[state
                .settings
                .dynamic_variant
                .min(theme::VARIANTS.len() - 1)],
            theme::Style::from_index(state.settings.dynamic_style),
            &mut state.accent_applied,
        );
        theme::apply_font_scale(ui, state.settings.font_scale);
        shortcuts(ui, &mut state);

        ui.column(
            BoxOpts::new().width(Size::Fill).height(Size::Fill).gap(0.0),
            |ui| {
                title_bar(ui, &mut state);
                ui.row(BoxOpts::new().height(Size::Fill).gap(0.0), |ui| {
                    sidebar(ui, &mut state);
                    ui.column(
                        BoxOpts::new().width(Size::Fill).height(Size::Fill).gap(0.0),
                        |ui| {
                            ui.row(
                                BoxOpts::new()
                                    .width(Size::Fill)
                                    .height(Size::Grow(1.0))
                                    .gap(0.0),
                                |ui| pages::draw(ui, &mut state),
                            );
                            toasts(ui, &mut state);
                        },
                    );
                });
                player_bar(ui, &mut state);
            },
        );
        overlays(ui, &mut state);
        // Debug aid: `NARI_TRACE=1` logs the frame rate, so playback cost can be
        // compared against idle without a profiler.
        if trace {
            frames += 1;
            let dt = frame_start.elapsed();
            worst = worst.max(dt);
            if started.elapsed() >= std::time::Duration::from_secs(1) {
                log::info!(
                    "{frames} frames, worst frame {:.0} ms",
                    worst.as_secs_f64() * 1000.0
                );
                frames = 0;
                worst = std::time::Duration::ZERO;
                started = std::time::Instant::now();
            }
        }
    }) {}
}
