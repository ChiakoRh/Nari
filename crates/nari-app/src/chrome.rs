// SPDX-License-Identifier: GPL-3.0-or-later

//! The window around the pages: the title bar, the sidebar, the player bar,
//! the shortcut handling and the toast stack.

use ryuko::{
    icons, BoxOpts, ButtonOpts, ButtonVariant, Color, Key, MenuItemOpts, Mods, NavOpts,
    PopoverOpts, Size, SliderOpts, TitleBarOpts, Token, Ui,
};

use crate::state::{Page, State};
use crate::widgets::{self, clock, cover, shorten};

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

pub(crate) fn title_bar(ui: &mut Ui, state: &mut State) {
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

pub(crate) fn sidebar(ui: &mut Ui, state: &mut State) {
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
pub(crate) fn gap(ui: &mut Ui, height: f32) {
    ui.row(BoxOpts::new().height(Size::Px(height)), |_| {});
}

pub(crate) fn player_bar(ui: &mut Ui, state: &mut State) {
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
pub(crate) fn chord(state: &State, action: &str) -> (Mods, Key) {
    let default = nari_core::settings::SHORTCUT_ACTIONS
        .iter()
        .find(|(id, _, _)| *id == action)
        .map(|(_, _, key)| *key)
        .unwrap_or("");
    let combo = state.key_combo(action, default);
    (combo.mods, combo.key)
}

pub(crate) fn shortcuts(ui: &mut Ui, state: &mut State) {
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
pub(crate) fn toasts(ui: &mut Ui, state: &mut State) {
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
