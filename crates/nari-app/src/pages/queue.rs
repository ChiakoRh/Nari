// SPDX-License-Identifier: GPL-3.0-or-later

//! The play queue: what is playing, what comes next, and reordering.

use ryuko::{icons, BoxOpts, ButtonOpts, CardOpts, Size, Ui};

use crate::pages::frame;
use crate::state::State;
use crate::widgets::{count_label, empty, page_header, shorten};

pub fn page(ui: &mut Ui, state: &mut State) {
    frame(ui, |ui| {
        let entries = state.queue.entries().to_vec();
        page_header(ui, "Queue", &count_label(entries.len(), "song", "songs"));

        ui.row(BoxOpts::new().gap(8.0), |ui| {
            if ui.button("Shuffle", ButtonOpts::new().icon(icons::SHUFFLE)) {
                state.queue.shuffle();
                state.apply_queue();
                state.toast("Queue shuffled");
            }
            if ui.button("Clear", ButtonOpts::new().icon(icons::TRASH_2)) {
                state.queue.clear();
                if let Some(player) = state.player.as_ref() {
                    let _ = player.stop();
                }
            }
        });

        if entries.is_empty() {
            empty(
                ui,
                icons::LIST,
                "Queue is empty",
                "Play an album or a song to fill it.",
            );
            return;
        }

        let current = state.queue.position();
        let mut move_up: Option<usize> = None;
        let mut move_down: Option<usize> = None;
        let mut remove: Option<usize> = None;
        let mut play: Option<usize> = None;

        ui.scroll(ryuko::ScrollOpts::new().height(Size::Fill).gap(6.0), |ui| {
            for (index, entry) in entries.iter().enumerate() {
                let (title, artist) = match state.library.song(entry.song_id) {
                    Some(song) => (song.title.clone(), song.artists.join(", ")),
                    None => (
                        std::path::Path::new(&entry.path)
                            .file_stem()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_else(|| entry.path.clone()),
                        String::new(),
                    ),
                };
                let playing = index == current;

                let clicked = ui.card(
                    CardOpts::new()
                        .id(format!("queue-{}", entry.song_id))
                        .hoverable(true)
                        .selected(playing)
                        .width(Size::Fill)
                        .pad_xy(12.0, 6.0)
                        .gap(10.0),
                    |ui| {
                        ui.row(BoxOpts::new().width(Size::Fill).gap(10.0), |ui| {
                            ui.row(
                                BoxOpts::new().width(Size::Px(28.0)).height(Size::Px(28.0)),
                                |ui| {
                                    if playing {
                                        ui.icon(
                                            icons::PLAY,
                                            14.0,
                                            ryuko::Color::token(ryuko::Token::Accent),
                                        );
                                    } else {
                                        ui.secondary(&(index + 1).to_string());
                                    }
                                },
                            );
                            ui.row(BoxOpts::new().width(Size::Grow(1.0)), |ui| {
                                ui.text(&shorten(&title, 50));
                            });
                            ui.row(BoxOpts::new().width(Size::Px(200.0)), |ui| {
                                ui.secondary(&shorten(&artist, 30));
                            });
                            if ui.icon_button(icons::ARROW_UP, ButtonOpts::new().tooltip("Move up"))
                            {
                                move_up = Some(index);
                            }
                            if ui.icon_button(
                                icons::ARROW_DOWN,
                                ButtonOpts::new().tooltip("Move down"),
                            ) {
                                move_down = Some(index);
                            }
                            if ui.icon_button(icons::X, ButtonOpts::new().tooltip("Remove")) {
                                remove = Some(index);
                            }
                        });
                    },
                );
                if clicked {
                    play = Some(index);
                }
            }
        });

        if let Some(index) = move_up {
            if index > 0 {
                state.queue.move_entry(index, index - 1);
            }
        }
        if let Some(index) = move_down {
            state.queue.move_entry(index, index + 1);
        }
        if let Some(index) = remove {
            state.queue.remove(index);
        }
        if let Some(index) = play {
            if let Some(player) = state.player.as_ref() {
                let _ = player.play_index(index);
            }
            state.queue.set_position(index);
        }
    });
}
