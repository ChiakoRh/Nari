// SPDX-License-Identifier: GPL-3.0-or-later

//! The lyrics page: synced `.lrc` lines that follow playback and seek on click.

use ryuko::{icons, BoxOpts, ButtonOpts, ButtonVariant, ScrollOpts, Size, Ui};

use crate::pages::frame;
use crate::state::State;
use crate::theme;
use crate::widgets::{cover, empty};

/// Every line is the same height so the scroll target can be computed without
/// measuring per frame; the active line grows by type size, not by box height.
/// The list is drawn at 1.25x the interface scale, so a lyric line reads at
/// body size even before it becomes the active heading.
const LINE_HEIGHT: f32 = 52.0;
const LYRIC_SCALE: f32 = 1.45;
/// The row the progress bar sits in. Every line carries one, used or not, so
/// moving the highlight never shifts the list.
const BAR_ROW: f32 = 7.0;

/// The thin bar under the active line. The painter runs after layout, so the
/// fraction is captured by value rather than read from the state again.
/// The bar under the active line. It spans the full list width and paints a
/// short rule in the middle, so it lands centred under the line above it.
fn lyric_progress(ui: &mut Ui, fraction: Option<f32>) {
    const BAR: f32 = 180.0;
    const HEIGHT: f32 = 3.0;
    let track = ryuko::Color::token(ryuko::Token::SurfaceRaised);
    let filled = ryuko::Color::token(ryuko::Token::Accent);
    ui.canvas(
        "lyric-progress",
        Size::Fill,
        Size::Px(BAR_ROW),
        ryuko::CanvasOpts::new(),
        move |canvas| {
            let Some(fraction) = fraction else {
                return;
            };
            let area = canvas.rect();
            let bar = ryuko::Rect {
                x: area.x + (area.w - BAR).max(0.0) / 2.0,
                y: area.y + (area.h - HEIGHT) / 2.0,
                w: BAR.min(area.w),
                h: HEIGHT,
            };
            canvas.fill_rect(bar, HEIGHT / 2.0, track);
            if fraction > 0.0 {
                let done = ryuko::Rect {
                    w: (bar.w * fraction).max(HEIGHT),
                    ..bar
                };
                canvas.fill_rect(done, HEIGHT / 2.0, filled);
            }
        },
    );
}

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
    // A different track means the open editor is about to write over someone
    // else's file.
    if state.lyrics_edit_for.is_some() && state.lyrics_edit_for != Some(song.id) {
        state.cancel_lyrics_edit();
    }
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
            // A long song title used to squeeze these into "No…", "Edi…" and
            // "Ti…", so they are glyphs with a tooltip instead of labels.
            if ui.icon_button(icons::MAXIMIZE_2, ButtonOpts::new().tooltip("Now playing")) {
                state.navigate(crate::state::Page::Fullscreen);
            }
            if state.lyrics_edit.is_none()
                && ui.icon_button(icons::PENCIL, ButtonOpts::new().tooltip("Edit lyrics"))
            {
                state.begin_lyrics_edit();
            }
            if ui.icon_button(
                icons::CLOCK,
                ButtonOpts::new()
                    .tooltip("Timing")
                    .selected(state.lyrics_timing),
            ) {
                state.lyrics_timing = !state.lyrics_timing;
            }
        });
        ui.separator();

        // Translation and romanization live on their own row: the header is
        // already full on a narrow window and these truncate to a stub there.
        if state
            .lyrics
            .as_ref()
            .is_some_and(|lyrics| !lyrics.is_empty())
        {
            ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                // One click, one language: the list of targets was longer than
                // the window and spilled out of its own menu.
                if ui.button("Translate", ButtonOpts::new().icon(icons::GLOBE)) {
                    state.lyrics_target = "en".to_string();
                    state.request_lyrics_alt(false);
                }
                if ui.button("Romanize", ButtonOpts::new().icon(icons::TYPE)) {
                    state.request_lyrics_alt(true);
                }
                if let Some(label) = &state.lyrics_alt_label {
                    ui.muted(label);
                }
                if state.lyrics_alt.is_some() {
                    ui.spacer();
                    if ui.button("Original", ButtonOpts::new().variant(ButtonVariant::Ghost)) {
                        state.clear_lyrics_alt();
                    }
                }
            });
        }

        if state.lyrics_timing {
            ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                ui.secondary("Stamp the highlighted line at the playhead, then save.");
                ui.spacer();
                if ui.button("Stamp", ButtonOpts::new().variant(ButtonVariant::Primary)) {
                    state.stamp_lyric_line();
                }
                if ui.button("-0.5s", ButtonOpts::new()) {
                    state.nudge_lyric_line(-500);
                }
                if ui.button("+0.5s", ButtonOpts::new()) {
                    state.nudge_lyric_line(500);
                }
                if ui.button("Save", ButtonOpts::new().icon(icons::CHECK)) {
                    state.save_lyric_timing();
                }
                if ui.button("Done", ButtonOpts::new().variant(ButtonVariant::Ghost)) {
                    state.lyrics_timing = false;
                    if state.lyrics_dirty {
                        state.toast("Times changed; Save writes them");
                    }
                }
            });
        }
        if let Some(buffer) = &mut state.lyrics_edit {
            ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                ui.secondary("One [mm:ss.xx] line before each lyric line.");
                ui.spacer();
            });
            ui.textarea(
                "lyrics-edit",
                buffer,
                ryuko::InputOpts::new().placeholder("[00:12.34]First line"),
            );
            let mut save = false;
            let mut cancel = false;
            ui.row(BoxOpts::new().gap(8.0), |ui| {
                if ui.button("Save", ButtonOpts::new().variant(ButtonVariant::Primary)) {
                    save = true;
                }
                if ui.button("Cancel", ButtonOpts::new().variant(ButtonVariant::Ghost)) {
                    cancel = true;
                }
            });
            if save {
                state.save_lyrics_edit();
            } else if cancel {
                state.cancel_lyrics_edit();
            }
            return;
        }
        let position_ms = (state.position * 1000.0) as i64;
        match state.lyrics.clone() {
            Some(lyrics) if !lyrics.is_empty() => {
                let active = lyrics.active_index(position_ms);
                let alt = state.lyrics_alt.clone();
                let mut tops: Vec<f32> = Vec::with_capacity(lyrics.lines.len());
                let mut cursor = 0.0_f32;
                // Lyrics are read from a metre away, not scanned like a table.
                // The scale covers the whole list, then goes back for the rest
                // of the page, which was already laid out.
                theme::apply_font_scale(ui, state.settings.font_scale * LYRIC_SCALE);
                ui.scroll(
                    ScrollOpts::new()
                        .id("lyrics-list")
                        .height(Size::Fill)
                        .gap(2.0),
                    |ui| {
                        // Before the first timed line there is nothing to
                        // highlight; a quiet note says the sheet is loaded and
                        // waiting, instead of leaving a blank page.
                        if active.is_none() {
                            ui.column(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                                ui.spacer();
                                ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                    ui.spacer();
                                    ui.icon(
                                        icons::MUSIC,
                                        36.0,
                                        ryuko::Color::token(ryuko::Token::TextMuted),
                                    );
                                    ui.spacer();
                                });
                                ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                    ui.spacer();
                                    ui.muted("Waiting for the first line");
                                    ui.spacer();
                                });
                                ui.spacer();
                            });
                        }
                        for (index, line) in lyrics.lines.iter().enumerate() {
                            let is_active = active == Some(index);
                            let translation = alt
                                .as_ref()
                                .and_then(|rows| rows.get(index))
                                .map(String::as_str)
                                .filter(|row| !row.is_empty());
                            // A timed gap is an empty line; a full row leaves a
                            // hole between stanzas, and a widget with no label
                            // draws a button-shaped blob, so it gets a short
                            // blank row and nothing else.
                            let gap = line.text.trim().is_empty() && translation.is_none();
                            let progress = if is_active && !gap {
                                let next = lyrics
                                    .lines
                                    .get(index + 1)
                                    .map(|line| line.time_ms)
                                    .unwrap_or(line.time_ms + 4_000);
                                let span = (next - line.time_ms).max(1) as f32;
                                Some(((position_ms - line.time_ms) as f32 / span).clamp(0.0, 1.0))
                            } else {
                                None
                            };
                            tops.push(cursor);
                            let mut seek = None;
                            // The row is sized by its text, not by a fixed
                            // figure: a long line wraps and used to spill over
                            // the line below. The measured height feeds the
                            // scroll anchor instead.
                            let mut content = 0.0_f32;
                            if gap {
                                ui.row(
                                    BoxOpts::new()
                                        .width(Size::Fill)
                                        .height(Size::Px(LINE_HEIGHT * 0.4)),
                                    |_| {},
                                );
                                content = LINE_HEIGHT * 0.4;
                            } else {
                                ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                    // Nari centres the words under the header,
                                    // the way Nora does; two spacers split the
                                    // spare width evenly.
                                    ui.spacer();
                                    ui.column(BoxOpts::new().gap(2.0), |ui| {
                                        // Two lines can carry the same words;
                                        // without the index their ids collide
                                        // and hovering one lights both.
                                        ui.with_id_int(index as i32, |ui| {
                                            if is_active {
                                                ui.heading(&line.text, 2);
                                            } else if ui.button(
                                                &line.text,
                                                ButtonOpts::new().variant(ButtonVariant::Ghost),
                                            ) {
                                                seek = Some(line.time_ms);
                                            }
                                            content = ui.last_rect().h;
                                            if let Some(row) = translation {
                                                ui.muted(row);
                                                content += ui.last_rect().h;
                                            }
                                        });
                                    });
                                    ui.spacer();
                                });
                            }
                            // The bar owns a full-width row of its own, so it is
                            // centred on the line by the list itself instead of
                            // hanging off the text's left edge.
                            lyric_progress(ui, progress);
                            cursor += content + BAR_ROW + 2.0;
                            if let Some(time_ms) = seek {
                                if time_ms >= 0 {
                                    state.seek_to(time_ms as f64 / 1000.0);
                                }
                            }
                        }
                    },
                );
                theme::apply_font_scale(ui, state.settings.font_scale);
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
                if ui.button(
                    "Search online",
                    ButtonOpts::new()
                        .variant(ButtonVariant::Primary)
                        .icon(icons::GLOBE),
                ) {
                    state.fetch_lyrics_online();
                }
                if !state.lyrics_log.is_empty() {
                    ui.heading("Last search", 4);
                    for line in state.lyrics_log.iter().take(12) {
                        ui.muted(line);
                    }
                }
            }
        }
    });
}
