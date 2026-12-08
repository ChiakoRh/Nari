// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings, in the same sections as Nora: appearance, playback, library,
//! lyrics, accounts and about.

use nari_core::lastfm::LastFmCredentials;
use nari_core::settings::Theme;
use ryuko::{
    icons, BoxOpts, ButtonOpts, ButtonVariant, CardOpts, Color, FaderOpts, InputOpts, ScrollOpts,
    SelectOpts, Size, SliderOpts, TabsOpts, Token, Ui,
};

use crate::pages::frame;
use crate::state::State;
use crate::widgets::{count_label, page_header};

const TABS: [&str; 6] = [
    "Appearance",
    "Playback",
    "Library",
    "Lyrics",
    "Accounts",
    "About",
];

/// A settings group on its own card, with an accent icon like Nora's sections.
fn section<F: FnOnce(&mut Ui)>(ui: &mut Ui, title: &str, icon: &str, f: F) {
    ui.card(
        CardOpts::new().width(Size::Fill).pad(16.0).gap(10.0),
        |ui| {
            ui.row(BoxOpts::new().gap(8.0), |ui| {
                ui.icon(icon, 16.0, Color::token(Token::Accent));
                ui.heading(title, 2);
            });
            f(ui);
        },
    );
}

/// A slider with no visible label. CUI draws the label above the track, so it
/// is a zero-width space, repeated to keep each widget's id unique.
fn bare_slider(
    ui: &mut Ui,
    slot: usize,
    value: &mut f32,
    min: f32,
    max: f32,
    opts: SliderOpts,
) -> bool {
    let label = "\u{200b}".repeat(slot + 1);
    ui.slider(&label, value, min, max, opts)
}

pub fn page(ui: &mut Ui, state: &mut State) {
    frame(ui, |ui| {
        page_header(
            ui,
            "Settings",
            "Everything is stored in your data directory.",
        );
        ui.tabs(
            "settings-tabs",
            &TABS,
            &mut state.settings_tab,
            TabsOpts::new(),
        );

        ui.row(BoxOpts::new().width(Size::Fill), |ui| {
            ui.column(
                BoxOpts::new()
                    .width(Size::Px(780.0))
                    .height(Size::Fill)
                    .gap(12.0),
                |ui| {
                    ui.scroll(
                        ScrollOpts::new().height(Size::Fill).gap(12.0),
                        |ui| match state.settings_tab {
                            0 => appearance(ui, state),
                            1 => playback(ui, state),
                            2 => library(ui, state),
                            3 => lyrics(ui, state),
                            4 => accounts(ui, state),
                            _ => about(ui, state),
                        },
                    );
                },
            );
        });
    });
}

fn appearance(ui: &mut Ui, state: &mut State) {
    section(ui, "Theme", icons::PALETTE, |ui| {
        if ui.theme_switcher(&mut state.theme, true) {
            state.settings.theme = match state.theme {
                ryuko::ThemeChoice::Light => Theme::Light,
                ryuko::ThemeChoice::Dark => Theme::Dark,
                ryuko::ThemeChoice::System => Theme::System,
            };
            state.save_settings();
        }
        ui.secondary("The accent color follows the artwork of the library.");
    });

    section(ui, "Motion and text", icons::TYPE, |ui| {
        if ui.switch("Reduce motion", &mut state.settings.reduced_motion) {
            state.save_settings();
        }
        let mut scale = state.settings.font_scale;
        if bare_slider(
            ui,
            0,
            &mut scale,
            0.8,
            1.4,
            SliderOpts::new().step(0.05).format("{:.2}x"),
        ) {
            state.settings.font_scale = scale;
            state.save_settings();
        }
        ui.muted(&format!("Font scale {scale:.2}x"));

        let densities = ["Comfortable", "Compact"];
        let mut index = if state.settings.row_density == "Compact" {
            1
        } else {
            0
        };
        if ui.select(
            "row-density",
            &densities,
            &mut index,
            SelectOpts::new().placeholder("Row density"),
        ) {
            state.settings.row_density = densities[index as usize].to_string();
            state.save_settings();
        }
    });
}

fn playback(ui: &mut Ui, state: &mut State) {
    section(ui, "Audio", icons::VOLUME_2, |ui| {
        let mut volume = state.volume as f32;
        if bare_slider(ui, 1, &mut volume, 0.0, 100.0, SliderOpts::new()) {
            state.set_volume(volume as f64);
        }
        ui.muted(&format!("Volume {volume:.0}"));

        let mut rate = state.settings.playback_rate as f32;
        if bare_slider(
            ui,
            2,
            &mut rate,
            0.25,
            4.0,
            SliderOpts::new().step(0.05).format("{:.2}x"),
        ) {
            state.settings.playback_rate = rate as f64;
            state.save_settings();
            if let Some(player) = state.player.as_ref() {
                let _ = player.set_rate(rate as f64);
            }
        }
        ui.muted(&format!("Playback speed {rate:.2}x"));

        let modes = ["Off", "Track gain", "Album gain"];
        let mut mode = match state.settings.replaygain.as_str() {
            "track" => 1,
            "album" => 2,
            _ => 0,
        };
        if ui.select(
            "replaygain",
            &modes,
            &mut mode,
            SelectOpts::new().placeholder("ReplayGain"),
        ) {
            state.settings.replaygain = match mode {
                1 => "track".to_string(),
                2 => "album".to_string(),
                _ => "off".to_string(),
            };
            state.save_settings();
            if let Some(player) = state.player.as_ref() {
                let _ = player.set_replaygain(&state.settings.replaygain);
            }
        }

        if ui.switch("Gapless playback", &mut state.settings.gapless) {
            state.save_settings();
            if let Some(player) = state.player.as_ref() {
                let _ = player.set_gapless(state.settings.gapless);
            }
        }
    });

    section(ui, "Equalizer", icons::SLIDERS_HORIZONTAL, |ui| {
        let presets = nari_core::settings::EqualizerSettings::PRESETS;
        let mut preset_index = presets
            .iter()
            .position(|name| *name == state.settings.equalizer.preset)
            .unwrap_or(0) as i32;
        let mut changed = false;
        ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
            ui.row(BoxOpts::new().width(Size::Px(220.0)), |ui| {
                if ui.select(
                    "eq-preset",
                    presets,
                    &mut preset_index,
                    SelectOpts::new().placeholder("Preset"),
                ) {
                    let name = presets[preset_index as usize];
                    state.settings.equalizer.preset = name.to_string();
                    state.settings.equalizer.bands =
                        nari_core::settings::EqualizerSettings::preset(name);
                    changed = true;
                }
            });
            if ui.button("Reset", ButtonOpts::new().icon(icons::ROTATE_CCW)) {
                state.settings.equalizer.bands = [0.0; 10];
                state.settings.equalizer.preset = "flat".to_string();
                changed = true;
            }
            if ui.switch("Enabled", &mut state.settings.equalizer.enabled) {
                changed = true;
            }
        });

        let bands = [
            "32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
        ];
        ui.row(
            BoxOpts::new()
                .width(Size::Fill)
                .height(Size::Px(160.0))
                .gap(4.0),
            |ui| {
                for (index, label) in bands.iter().enumerate() {
                    ui.column(
                        BoxOpts::new()
                            .width(Size::Grow(1.0))
                            .height(Size::Fill)
                            .gap(2.0),
                        |ui| {
                            let mut gain = state.settings.equalizer.bands[index];
                            if ui.fader(
                                &format!("eq-{index}"),
                                &mut gain,
                                -12.0,
                                12.0,
                                FaderOpts::new().length(108.0).hide_value(true),
                            ) {
                                state.settings.equalizer.bands[index] = gain;
                                changed = true;
                            }
                            ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                ui.spacer();
                                ui.muted(label);
                                ui.spacer();
                            });
                        },
                    );
                }
            },
        );

        if changed {
            state.save_settings();
            if let Some(player) = state.player.as_ref() {
                let gains: Vec<f64> = if state.settings.equalizer.enabled {
                    state
                        .settings
                        .equalizer
                        .bands
                        .iter()
                        .map(|band| *band as f64)
                        .collect()
                } else {
                    vec![0.0; 10]
                };
                let _ = player.set_equalizer(&gains);
            }
        }
    });
}

fn library(ui: &mut Ui, state: &mut State) {
    section(ui, "Library", icons::DATABASE, |ui| {
        ui.secondary(&format!(
            "{} · {} · {} · {} · {}",
            count_label(state.library.songs.len(), "song", "songs"),
            count_label(state.library.albums.len(), "album", "albums"),
            count_label(state.library.artists.len(), "artist", "artists"),
            count_label(state.library.genres.len(), "genre", "genres"),
            count_label(state.library.playlists.len(), "playlist", "playlists"),
        ));

        let folders = state.library.folders.clone();
        for folder in &folders {
            ui.card(CardOpts::new().width(Size::Fill).pad(10.0).gap(4.0), |ui| {
                ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                    ui.text(&folder.path);
                    ui.secondary(&count_label(folder.song_count as usize, "song", "songs"));
                    ui.spacer();
                    if ui.button("Rescan", ButtonOpts::new().icon(icons::REFRESH_CW)) {
                        state.scan_folder(folder.path.clone());
                    }
                });
            });
        }

        if let Some(db) = &state.db {
            if let Ok(metrics) = nari_core::library::storage_metrics(db) {
                let mb = |bytes: u64| format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0));
                ui.muted(&format!(
                    "Audio {} · database {} · covers {} · logs {}",
                    mb(metrics.file_bytes),
                    mb(metrics.database_bytes),
                    mb(metrics.cover_bytes),
                    mb(metrics.log_bytes)
                ));
            }
        }
    });

    section(ui, "Maintenance", icons::REFRESH_CW, |ui| {
        ui.row(BoxOpts::new().gap(8.0), |ui| {
            if ui.button(
                "Rescan all folders",
                ButtonOpts::new().icon(icons::REFRESH_CW),
            ) {
                if let Some(first) = state.library.folders.first() {
                    let path = first.path.clone();
                    state.scan_folder(path);
                }
            }
            if ui.button("Fetch missing covers", ButtonOpts::new().icon(icons::IMAGE)) {
                state.fetch_missing_covers();
            }
            if ui.button("Reload library", ButtonOpts::new()) {
                state.reload(ui);
                state.toast("Library reloaded");
            }
        });
    });
}

fn lyrics(ui: &mut Ui, state: &mut State) {
    section(ui, "Lyrics", icons::FILE_TEXT, |ui| {
        let mut save_lrc = state.settings.save_lyrics_mode == "lrc";
        if ui.switch("Save fetched lyrics as .lrc", &mut save_lrc) {
            state.settings.save_lyrics_mode = if save_lrc { "lrc" } else { "off" }.to_string();
            state.save_settings();
        }
        if ui.switch(
            "Prefer word-synced lyrics",
            &mut state.settings.prioritize_word_synced,
        ) {
            state.save_settings();
        }
        ui.secondary("Lyric sources are tried in this order; local files always win:");
        for source in &state.settings.lyrics_sources {
            ui.muted(&format!("· {source}"));
        }
    });
}

fn accounts(ui: &mut Ui, state: &mut State) {
    section(ui, "Last.fm", icons::GLOBE, |ui| {
        ui.secondary("Paste `api key`, `api secret` and `session key`, separated by new lines.");
        ui.input(
            "lastfm-key",
            &mut state.lastfm_key,
            InputOpts::new().placeholder("api key | api secret | session key"),
        );
        ui.row(BoxOpts::new().gap(8.0), |ui| {
            if ui.button("Save", ButtonOpts::new().variant(ButtonVariant::Primary)) {
                let raw = state.lastfm_key.as_str().trim().to_string();
                if LastFmCredentials::from_settings(Some(&raw)).is_some() {
                    state.settings.lastfm_key = Some(raw);
                    state.settings.lastfm_enabled = true;
                    state.save_settings();
                    state.toast("Last.fm credentials saved");
                } else {
                    state.toast("Needs three values: key, secret and session");
                }
            }
            if ui.button("Send pending scrobbles", ButtonOpts::new()) {
                let key = state.settings.lastfm_key.clone();
                let db_path = nari_core::paths::database_path();
                state.spawn_job("Sending scrobbles", move || {
                    let result = (|| -> nari_core::Result<String> {
                        let db = nari_core::Database::open_at(&db_path)?;
                        let credentials = LastFmCredentials::from_settings(key.as_deref())
                            .ok_or_else(|| {
                                nari_core::NariError::Other("no Last.fm login".into())
                            })?;
                        let sent = nari_core::lastfm::flush(&db, &credentials)?;
                        Ok(format!("{sent} scrobbles sent"))
                    })();
                    result.unwrap_or_else(|error| format!("Scrobbling failed: {error}"))
                });
            }
        });

        if ui.switch("Scrobble played songs", &mut state.settings.lastfm_scrobble) {
            state.save_settings();
        }
        if ui.switch("Send now playing", &mut state.settings.lastfm_now_playing) {
            state.save_settings();
        }
    });

    section(ui, "Discord", icons::MESSAGE_SQUARE, |ui| {
        if ui.switch("Discord rich presence", &mut state.settings.discord_rpc) {
            state.save_settings();
        }
    });
}

fn about(ui: &mut Ui, state: &mut State) {
    section(ui, "Nari", icons::MUSIC, |ui| {
        ui.row(BoxOpts::new().gap(12.0), |ui| {
            ui.badge(
                "ナリ",
                ryuko::BadgeOpts::new()
                    .tone(ryuko::Tone::Accent)
                    .size(ryuko::ControlSize::Lg),
            );
            ui.column(BoxOpts::new().gap(2.0), |ui| {
                ui.heading("Nari", 2);
                ui.secondary("A native music player for Windows, Linux and macOS.");
            });
        });
        ui.secondary(&format!("Version {}", env!("CARGO_PKG_VERSION")));
        ui.secondary("Licensed under GPL-3.0-or-later.");
        ui.secondary("Built with ryuko (CUI) and libmpv.");
    });

    section(ui, "Library stats", icons::CHART_BAR, |ui| {
        ui.secondary(&format!(
            "{} songs · {} albums · {} artists · {} genres · {} playlists · {} folders",
            state.library.songs.len(),
            state.library.albums.len(),
            state.library.artists.len(),
            state.library.genres.len(),
            state.library.playlists.len(),
            state.library.folders.len()
        ));
    });

    section(ui, "Credits", icons::STAR, |ui| {
        ui.secondary("CUI by yappologistic · libmpv · lofty · rusqlite · reqwest · serde");
    });
}
