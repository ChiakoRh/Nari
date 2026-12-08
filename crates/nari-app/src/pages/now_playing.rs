// SPDX-License-Identifier: GPL-3.0-or-later

//! Now playing: the full-screen view with a large cover and the lyric line
//! that is playing right now.

use ryuko::{
    icons, BoxOpts, ButtonOpts, ButtonVariant, Color, ImageOpts, ProgressOpts, Size, SliderOpts,
    Token, Tone, Ui,
};

use crate::state::State;
use crate::widgets::{clock, empty, heart, shorten};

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
            .map(|index| (lyrics.lines[index].text.clone(), index))
    });

    ui.column(
        BoxOpts::new()
            .width(Size::Fill)
            .height(Size::Fill)
            .pad_xy(48.0, 24.0)
            .gap(12.0),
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

            ui.row(
                BoxOpts::new().width(Size::Fill).height(Size::Grow(1.0)),
                |ui| {
                    ui.spacer();
                    ui.column(
                        BoxOpts::new()
                            .width(Size::Px(400.0))
                            .pad(20.0)
                            .gap(10.0)
                            .radius(16.0)
                            .bg(Color::token(Token::Surface)),
                        |ui| {
                            ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                ui.spacer();
                                match texture {
                                    Some(texture) => ui.image(
                                        texture,
                                        ImageOpts::new()
                                            .width(Size::Px(300.0))
                                            .height(Size::Px(300.0))
                                            .radius(12.0),
                                    ),
                                    None => {
                                        ui.boxed(
                                            BoxOpts::new()
                                                .width(Size::Px(300.0))
                                                .height(Size::Px(300.0))
                                                .radius(12.0)
                                                .bg(Color::token(Token::SurfaceRaised)),
                                            |_| {},
                                        );
                                    }
                                }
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
                                SliderOpts::new().show_value(false),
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
                                    state.queue.shuffle();
                                    state.apply_queue();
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
                                if ui
                                    .icon_button(icons::REPEAT, ButtonOpts::new().tooltip("Repeat"))
                                {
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

                            let mut volume = state.volume as f32;
                            if ui.slider(
                                "",
                                &mut volume,
                                0.0,
                                100.0,
                                SliderOpts::new().show_value(false),
                            ) {
                                state.set_volume(volume as f64);
                            }

                            ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                ui.spacer();
                                match &active_line {
                                    Some((text, _)) => {
                                        ui.text(&shorten(text, 60));
                                    }
                                    None => {
                                        if state.lyrics.is_none() {
                                            ui.muted("No lyrics");
                                        }
                                    }
                                }
                                ui.spacer();
                            });
                            ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                ui.spacer();
                                ui.progress(
                                    if state.duration > 0.0 {
                                        (state.position / state.duration) as f32
                                    } else {
                                        0.0
                                    },
                                    ProgressOpts::new()
                                        .tone(Tone::Accent)
                                        .height(3.0)
                                        .width(Size::Px(300.0)),
                                );
                                ui.spacer();
                            });
                        },
                    );
                    ui.spacer();
                },
            );
        },
    );
}
