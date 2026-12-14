// SPDX-License-Identifier: GPL-3.0-or-later

//! The play queue: what is playing, what comes next, and reordering.

use ryuko::{icons, BoxOpts, ButtonOpts, CardOpts, Size, Ui};

use crate::pages::frame;
use crate::state::State;
use crate::widgets::{clock, count_label, cover, empty, shorten};

pub fn page(ui: &mut Ui, state: &mut State) {
    frame(ui, |ui| {
        let entries = state.queue.entries().to_vec();
        let position = state.queue.position();

        // Duration comes from the library because queue entries only carry the
        // path and id; one pass over the entries is cheaper than a lookup per
        // frame when the list scrolls.
        let mut total = 0.0;
        let mut remaining = 0.0;
        for (index, entry) in entries.iter().enumerate() {
            let seconds = state
                .library
                .song(entry.song_id)
                .map(|song| song.duration_secs)
                .unwrap_or(0.0);
            total += seconds;
            if index >= position {
                remaining += seconds;
            }
        }

        let subtitle = if entries.is_empty() {
            count_label(0, "song", "songs")
        } else {
            format!(
                "{} • {} ({} remaining)",
                count_label(entries.len(), "song", "songs"),
                clock(total),
                clock(remaining)
            )
        };

        ui.row(BoxOpts::new().width(Size::Fill).gap(12.0), |ui| {
            ui.heading("Queue", 1);
            ui.spacer();
            if ui.button("Shuffle", ButtonOpts::new().icon(icons::SHUFFLE)) {
                if entries.len() < 2 {
                    state.toast("Nothing to shuffle");
                } else {
                    state.shuffle_now();
                    state.toast("Queue shuffled");
                }
            }
            if ui.button("Clear", ButtonOpts::new().icon(icons::TRASH_2)) {
                state.clear_queue();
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

        let info_song = state
            .library
            .song(entries[position.min(entries.len() - 1)].song_id)
            .cloned();
        let info_cover = info_song.as_ref().and_then(|song| state.cover(song));
        // The header used to name the album only, so the queue never showed
        // which track was playing; the album and the artists go on the line
        // under it.
        let info_title = info_song
            .as_ref()
            .map(|song| song.title.clone())
            .unwrap_or_else(|| "Play queue".to_string());
        let info_under = info_song
            .as_ref()
            .map(|song| {
                let artists = song.artists.join(", ");
                match &song.album {
                    Some(album) if !artists.is_empty() => format!("{artists} · {album}"),
                    Some(album) => album.clone(),
                    None => artists,
                }
            })
            .unwrap_or_default();

        ui.row(
            BoxOpts::new().width(Size::Fill).gap(14.0).pad_xy(0.0, 6.0),
            |ui| {
                cover(ui, info_cover, 72.0, 8.0);
                ui.column(BoxOpts::new().gap(1.0), |ui| {
                    ui.muted("QUEUE");
                    ui.heading(&shorten(&info_title, 50), 2);
                    if !info_under.is_empty() {
                        ui.secondary(&shorten(&info_under, 60));
                    }
                    ui.muted(&subtitle);
                });
            },
        );

        let current = state.queue.position();
        let mut move_up: Option<usize> = None;
        let mut move_down: Option<usize> = None;
        let mut remove: Option<usize> = None;
        let mut play: Option<usize> = None;

        ui.scroll(ryuko::ScrollOpts::new().height(Size::Fill).gap(4.0), |ui| {
            for (index, entry) in entries.iter().enumerate() {
                let song = state.library.song(entry.song_id);
                let (title, artist, duration) = match song {
                    Some(song) => (
                        song.title.clone(),
                        song.artists.join(", "),
                        song.duration_secs,
                    ),
                    None => (
                        std::path::Path::new(&entry.path)
                            .file_stem()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_else(|| entry.path.clone()),
                        String::new(),
                        0.0,
                    ),
                };
                let texture = song.and_then(|song| state.cover(song));
                let playing = index == current;

                let clicked = ui.card(
                    CardOpts::new()
                        .id(format!("queue-{}", entry.song_id))
                        .hoverable(true)
                        .selected(playing)
                        .width(Size::Fill)
                        .pad_xy(10.0, 4.0)
                        .gap(10.0),
                    |ui| {
                        ui.row(BoxOpts::new().width(Size::Fill).gap(10.0), |ui| {
                            ui.row(
                                BoxOpts::new().width(Size::Px(24.0)).height(Size::Px(24.0)),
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
                            cover(ui, texture, 36.0, 4.0);
                            ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(1.0), |ui| {
                                ui.text(&shorten(&title, 46));
                                ui.muted(&shorten(&artist, 36));
                            });
                            ui.row(BoxOpts::new().width(Size::Px(52.0)), |ui| {
                                ui.secondary(&clock(duration));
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
            state.apply_queue();
        }
        if let Some(index) = move_down {
            if index + 1 < entries.len() {
                state.queue.move_entry(index, index + 1);
            }
            state.apply_queue();
        }
        if let Some(index) = remove {
            // Removing the playing track has to move the playhead too, or the
            // queue index would point at a song that is no longer in the list.
            let playing = index == state.queue.position();
            state.queue.remove(index);
            if playing {
                let last = state.queue.entries().len().saturating_sub(1);
                state.queue.set_position(state.queue.position().min(last));
            }
            state.apply_queue();
        }
        if let Some(index) = play {
            if let Some(player) = state.player.as_ref() {
                let _ = player.play_index(index);
            }
            state.queue.set_position(index);
        }
    });
}
