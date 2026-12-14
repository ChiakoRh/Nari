// SPDX-License-Identifier: GPL-3.0-or-later

//! Now playing: the full-screen view with a large cover and the lyric line
//! that is playing right now.

use ryuko::{icons, BoxOpts, ButtonOpts, ButtonVariant, Size, SliderOpts, Ui};

use crate::state::State;
use crate::widgets::{clock, cover, empty, heart, shorten};

pub fn page(ui: &mut Ui, state: &mut State) {
    let Some(song) = state.now_playing().cloned() else {
        ui.column(
            BoxOpts::new()
                .width(Size::Fill)
                .height(Size::Fill)
                .pad(40.0),
            |ui| {
                empty(
                    ui,
                    icons::MUSIC,
                    "Nothing playing",
                    "Pick a song from the library.",
                );
            },
        );
        return;
    };

    let texture = state.cover(&song);
    let active_line = state.lyrics.as_ref().and_then(|lyrics| {
        lyrics
            .active_index((state.position * 1000.0) as i64)
            .map(|index| {
                let current = lyrics.lines[index].text.clone();
                let next = lyrics
                    .lines
                    .get(index + 1)
                    .map(|line| line.text.clone())
                    .unwrap_or_default();
                (current, next)
            })
    });

    ui.column(
        BoxOpts::new()
            .width(Size::Fill)
            .height(Size::Fill)
            .pad_xy(40.0, 20.0)
            .gap(10.0),
        |ui| {
            ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                if ui.icon_button(icons::ARROW_LEFT, ButtonOpts::new().tooltip("Back")) {
                    state.navigate(crate::state::Page::Home);
                }
                ui.secondary("Now playing");
                ui.spacer();
                if ui.icon_button(icons::LIST, ButtonOpts::new().tooltip("Queue")) {
                    state.navigate(crate::state::Page::Queue);
                }
                if ui.icon_button(icons::FILE_TEXT, ButtonOpts::new().tooltip("Lyrics")) {
                    state.navigate(crate::state::Page::Lyrics);
                }
            });

            ui.column(
                BoxOpts::new().width(Size::Fill).height(Size::Grow(1.0)),
                |ui| {
                    ui.spacer();
                    // The cover block is a fixed width, so it has to be centred
                    // by hand; a plain column pins it to the left edge.
                    ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                        ui.spacer();
                        ui.column(BoxOpts::new().width(Size::Px(460.0)).gap(12.0), |ui| {
                            ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                ui.spacer();
                                cover(ui, texture, 360.0, 18.0);
                                ui.spacer();
                            });

                            ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                ui.spacer();
                                ui.column(BoxOpts::new().gap(2.0), |ui| {
                                    ui.heading(&shorten(&song.title, 40), 2);
                                    ui.secondary(&shorten(&song.artists.join(", "), 44));
                                });
                                ui.spacer();
                            });

                            let mut value = state.position as f32;
                            if ui.slider(
                                "",
                                &mut value,
                                0.0,
                                state.duration.max(1.0) as f32,
                                SliderOpts::new().show_value(false).width(Size::Fill),
                            ) {
                                state.seek_to(value as f64);
                            }
                            ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                                ui.muted(&clock(state.position));
                                ui.spacer();
                                ui.muted(&clock(state.duration));
                            });

                            ui.row(BoxOpts::new().width(Size::Fill).gap(6.0), |ui| {
                                ui.spacer();
                                if ui.icon_button(
                                    icons::SHUFFLE,
                                    ButtonOpts::new().tooltip("Shuffle"),
                                ) {
                                    // The smart mode is a setting, not a page
                                    // choice, so this button follows it too.
                                    state.shuffle_now();
                                    state.toast("Shuffled");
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
                                if ui.icon_button(
                                    icons::SKIP_FORWARD,
                                    ButtonOpts::new().tooltip("Next"),
                                ) {
                                    state.next();
                                }
                                if crate::widgets::repeat_button(ui, state.repeat) {
                                    let next = match state.repeat {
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
                                    state.repeat = next;
                                    state.queue.set_repeat(next);
                                }
                                if heart(ui, song.is_favorite) {
                                    state.toggle_favorite(song.id);
                                }
                                ui.spacer();
                            });

                            ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                                ui.spacer();
                                ui.muted("Volume");
                                let mut volume = state.volume as f32;
                                if ui.slider(
                                    "",
                                    &mut volume,
                                    0.0,
                                    100.0,
                                    SliderOpts::new().show_value(false).width(Size::Px(180.0)),
                                ) {
                                    state.set_volume(volume as f64);
                                }
                                ui.muted(&format!("{}%", volume.round()));
                                ui.spacer();
                            });

                            // The lyric line is the second focal point after the
                            // cover, so it gets a full row instead of a caption.
                            ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                ui.spacer();
                                ui.column(BoxOpts::new().gap(2.0), |ui| match &active_line {
                                    Some((current, next)) => {
                                        ui.label(&shorten(current, 60));
                                        if !next.is_empty() {
                                            ui.muted(&shorten(next, 60));
                                        }
                                    }
                                    None if state.lyrics.is_none() => ui.muted("No lyrics"),
                                    None => ui.muted("…"),
                                });
                                ui.spacer();
                            });
                        });
                        ui.spacer();
                    });
                },
            );
        },
    );
}
