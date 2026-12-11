// SPDX-License-Identifier: GPL-3.0-or-later

//! Detail pages for a song, an album, an artist, a genre, a folder and a
//! playlist.

use nari_core::ipc::Song;
use nari_core::queries;
use ryuko::{icons, BoxOpts, ButtonOpts, ButtonVariant, InputOpts, ScrollOpts, Size, Ui};

use crate::pages::frame;
use crate::state::{Page, State};
use crate::widgets::{artist_picture, clock, count_label, cover, empty, heart, shorten, song_rows};
use ryuko::{Color, Token};

fn stat(ui: &mut Ui, label: &str, value: &str) {
    ui.column(BoxOpts::new().gap(2.0), |ui| {
        ui.secondary(label);
        ui.text(value);
    });
}

fn sample_rate_label(value: Option<i64>) -> String {
    match value {
        Some(rate) if rate > 0 => format!("{:.1} kHz", rate as f64 / 1000.0),
        _ => "-".to_string(),
    }
}

fn bitrate_label(value: Option<i64>) -> String {
    match value {
        Some(rate) if rate >= 1000 => format!("{} kbps", rate / 1000),
        _ => "-".to_string(),
    }
}

fn size_label(bytes: i64) -> String {
    if bytes <= 0 {
        return "-".to_string();
    }
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1.0 {
        format!("{mb:.1} MB")
    } else {
        format!("{} KB", (bytes / 1024).max(1))
    }
}

/// `YYYY-MM-DD` from a Unix timestamp, using the civil-from-days algorithm so
/// no date crate is needed for one label.
fn date_label(unix: i64) -> String {
    if unix <= 0 {
        return "-".to_string();
    }
    let z = unix / 86400 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

fn detail_header(
    ui: &mut Ui,
    state: &mut State,
    title: &str,
    subtitle: &str,
    texture: Option<ryuko::Texture>,
    round: bool,
    ids: &[i64],
) {
    ui.row(BoxOpts::new().width(Size::Fill).gap(20.0), |ui| {
        if round {
            artist_picture(ui, title, texture, 168.0);
        } else {
            cover(ui, texture, 168.0, 10.0);
        }
        ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(6.0), |ui| {
            ui.heading(title, 1);
            ui.secondary(subtitle);
            ui.row(BoxOpts::new().gap(8.0), |ui| {
                if ui.button(
                    "Play",
                    ButtonOpts::new()
                        .variant(ButtonVariant::Primary)
                        .icon(icons::PLAY),
                ) {
                    if let Some(first) = ids.first().copied() {
                        state.play_from(ids, first);
                    }
                }
                if ui.button("Shuffle", ButtonOpts::new().icon(icons::SHUFFLE)) {
                    if let Some(first) = ids.first().copied() {
                        state.play_from(ids, first);
                        state.queue.shuffle();
                        state.apply_queue();
                    }
                }
                if ui.button("Queue", ButtonOpts::new().icon(icons::LIST)) {
                    for id in ids {
                        if let Some(song) = state.library.song(*id) {
                            state.queue.append(nari_core::queue::QueueEntry {
                                song_id: song.id,
                                path: song.path.clone(),
                            });
                        }
                    }
                    state.toast("Added to queue");
                }
            });
        });
    });
    ui.separator();
}

mod album;
mod artist;
mod folder;
mod genre;
mod playlist;
mod smart;
mod song;

pub use album::album;
pub use artist::artist;
pub use folder::folder;
pub use genre::genre;
pub use playlist::playlist;
pub use smart::smart;
pub use song::{song, song_edit};
