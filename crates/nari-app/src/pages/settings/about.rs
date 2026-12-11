// SPDX-License-Identifier: GPL-3.0-or-later

//! Version, update check and the licences.

use super::*;

pub fn page(ui: &mut Ui, state: &mut State) {
    section(ui, "Nari", icons::MUSIC, |ui| {
        ui.row(
            BoxOpts::new().width(Size::Fill).gap(12.0).pad_xy(0.0, 10.0),
            |ui| {
                ui.badge(
                    "ナリ",
                    ryuko::BadgeOpts::new()
                        .tone(ryuko::Tone::Accent)
                        .size(ryuko::ControlSize::Lg),
                );
                ui.column(BoxOpts::new().gap(2.0), |ui| {
                    ui.heading("Nari", 2);
                    ui.secondary("A native music player for Windows, Linux and macOS.");
                    ui.secondary(&format!("Version {}", env!("CARGO_PKG_VERSION")));
                    ui.secondary("Licensed under GPL-3.0-or-later.");
                });
            },
        );
        divider(ui);

        option(ui, "Library", "Everything Nari has indexed.", |_| {});
        ui.row(
            BoxOpts::new().width(Size::Fill).gap(24.0).pad_xy(0.0, 4.0),
            |ui| {
                for (value, label) in [
                    (state.library.songs.len(), "songs"),
                    (state.library.albums.len(), "albums"),
                    (state.library.artists.len(), "artists"),
                    (state.library.genres.len(), "genres"),
                    (state.library.playlists.len(), "playlists"),
                    (state.library.folders.len(), "folders"),
                ] {
                    ui.column(BoxOpts::new().gap(2.0), |ui| {
                        ui.heading(&value.to_string(), 3);
                        ui.muted(label);
                    });
                }
            },
        );
        divider(ui);

        let (detail, label) = match &state.update_status {
            UpdateStatus::Idle => (
                "Ask GitHub whether a newer release is out.".to_string(),
                "Check now",
            ),
            UpdateStatus::Checking => (
                "Checking GitHub for a newer release…".to_string(),
                "Checking",
            ),
            UpdateStatus::Current => ("This is the newest release.".to_string(), "Check again"),
            UpdateStatus::Available(release) => (
                format!("Version {} is available.", release.version),
                "Check again",
            ),
            UpdateStatus::Failed(message) => (format!("The check failed: {message}"), "Try again"),
        };
        option(ui, "Updates", &detail, |ui| {
            if ui.button(label, ButtonOpts::new().icon(icons::ROTATE_CCW)) {
                state.check_for_update(true);
            }
        });
        if let UpdateStatus::Available(release) = state.update_status.clone() {
            ui.row(
                BoxOpts::new().width(Size::Fill).gap(12.0).pad_xy(0.0, 6.0),
                |ui| {
                    ui.column(BoxOpts::new().gap(2.0).width(Size::Fill), |ui| {
                        ui.text(&release.name);
                        for line in release.notes.lines().take(6) {
                            let line = line.trim().trim_start_matches(['#', '-', '*']).trim();
                            if !line.is_empty() {
                                ui.secondary(&shorten(line, 96));
                            }
                        }
                    });
                    if ui.button("Open release", ButtonOpts::new().icon(icons::EXTERNAL_LINK)) {
                        state.open_url(&release.url);
                    }
                },
            );
        }
        divider(ui);
        option(
            ui,
            "Credits",
            "CUI by yappologistic · libmpv · lofty · rusqlite · reqwest · serde",
            |_| {},
        );
    });
}
