// SPDX-License-Identifier: GPL-3.0-or-later

//! The lyrics page: synced `.lrc` lines that follow playback and seek on click.

use ryuko::{icons, BoxOpts, ButtonOpts, CardOpts, ScrollOpts, Size, Ui};

use crate::pages::frame;
use crate::state::State;
use crate::widgets::{cover, empty};

pub fn page(ui: &mut Ui, state: &mut State) {
    let Some(song) = state.now_playing().cloned() else {
        frame(ui, |ui| {
            empty(
                ui,
                icons::MUSIC,
                "Nothing playing",
                "Start a song to see its lyrics here.",
            );
        });
        return;
    };
    let texture = state.cover(&song);

    frame(ui, |ui| {
        ui.row(BoxOpts::new().width(Size::Fill).gap(16.0), |ui| {
            cover(ui, texture, 120.0, 8.0);
            ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(4.0), |ui| {
                ui.heading(&song.title, 1);
                ui.secondary(&song.artists.join(", "));
                if let Some(album) = &song.album {
                    ui.muted(album);
                }
            });
            if ui.button("Now playing", ButtonOpts::new().icon(icons::MAXIMIZE_2)) {
                state.navigate(crate::state::Page::Fullscreen);
            }
        });
        ui.separator();

        let position_ms = (state.position * 1000.0) as i64;
        match state.lyrics.clone() {
            Some(lyrics) if !lyrics.is_empty() => {
                let active = lyrics.active_index(position_ms);
                let mut tops: Vec<f32> = Vec::with_capacity(lyrics.lines.len());
                let mut cursor = 0.0;
                ui.scroll(
                    ScrollOpts::new()
                        .id("lyrics-list")
                        .height(Size::Fill)
                        .gap(4.0),
                    |ui| {
                        for (index, line) in lyrics.lines.iter().enumerate() {
                            tops.push(cursor);
                            let is_active = active == Some(index);
                            let clicked = ui.card(
                                CardOpts::new()
                                    .id(format!("lyric-{index}"))
                                    .hoverable(true)
                                    .selected(is_active)
                                    .width(Size::Fill)
                                    .pad(8.0),
                                |ui| {
                                    if is_active {
                                        ui.heading(&line.text, 3);
                                    } else {
                                        ui.secondary(&line.text);
                                    }
                                },
                            );
                            // Measured, not assumed: active and inactive lines
                            // use different type sizes.
                            cursor += ui.last_rect().h + 4.0;
                            if clicked && line.time_ms >= 0 {
                                state.seek_to(line.time_ms as f64 / 1000.0);
                            }
                        }
                    },
                );
                if let Some(index) = active {
                    if state.lyrics_anchor != Some((song.id, index)) {
                        state.lyrics_anchor = Some((song.id, index));
                        let top = tops.get(index).copied().unwrap_or(0.0);
                        ui.scroll_to("lyrics-list", (top - 120.0).max(0.0));
                    }
                }
            }
            _ => {
                ui.secondary("No lyrics loaded for this song.");
                ui.secondary(
                    "Nari reads a .lrc file next to the audio, and asks LRCLIB when there is none.",
                );
            }
        }
    });
}
