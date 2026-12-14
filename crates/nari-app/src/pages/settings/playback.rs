// SPDX-License-Identifier: GPL-3.0-or-later

//! ReplayGain, gapless, the equalizer and speed.

use super::*;

pub fn page(ui: &mut Ui, state: &mut State) {
    section(ui, "Player bar", icons::MUSIC, |ui| {
        if switch_option(
            ui,
            3,
            "Show remaining time",
            "The seek row counts down; turn it off to show the track length.",
            &mut state.settings.show_remaining_time,
        ) {
            state.save_settings();
        }
    });

    section(ui, "Audio", icons::VOLUME_2, |ui| {
        let modes = ["Smart", "Plain"];
        let mut shuffle_mode = if state.settings.shuffle_mode == "Plain" {
            1
        } else {
            0
        };
        if select_option(
            ui,
            "shuffle-mode",
            "Shuffle",
            "Smart keeps recently played songs out of the first half of a reshuffle.",
            &modes,
            &mut shuffle_mode,
        ) {
            state.settings.shuffle_mode = modes[shuffle_mode as usize].to_string();
            state.save_settings();
        }
        divider(ui);

        let mut volume = state.volume as f32;
        if slider_option(
            ui,
            0,
            "Volume",
            &format!("{volume:.0}%"),
            &mut volume,
            (0.0, 100.0),
            SliderOpts::new(),
        ) {
            state.set_volume(volume as f64);
        }
        divider(ui);

        let mut rate = state.settings.playback_rate as f32;
        if slider_option(
            ui,
            1,
            "Playback speed",
            &format!("{rate:.2}x"),
            &mut rate,
            (0.25, 4.0),
            SliderOpts::new().step(0.05).format("{:.2}x"),
        ) {
            state.settings.playback_rate = rate as f64;
            state.save_settings_soon();
            if let Some(player) = state.player.as_ref() {
                let _ = player.set_rate(rate as f64);
            }
        }
        divider(ui);

        let modes = ["Off", "Track gain", "Album gain"];
        let mut mode = match state.settings.replaygain.as_str() {
            "track" => 1,
            "album" => 2,
            _ => 0,
        };
        if select_option(
            ui,
            "replaygain",
            "ReplayGain",
            "Levels quiet and loud albums without touching the file.",
            &modes,
            &mut mode,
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
        divider(ui);

        if switch_option(
            ui,
            2,
            "Gapless playback",
            "Removes the pause between consecutive tracks.",
            &mut state.settings.gapless,
        ) {
            state.save_settings();
            if let Some(player) = state.player.as_ref() {
                let _ = player.set_gapless(state.settings.gapless);
            }
        }
        divider(ui);

        if switch_option(
            ui,
            40,
            "Play/pause fade",
            "Ramps the volume down before pausing and back up on resume.",
            &mut state.settings.fade_playback,
        ) {
            state.save_settings();
        }
    });

    section(ui, "Equalizer", icons::SLIDERS_HORIZONTAL, |ui| {
        let presets = nari_core::settings::EqualizerSettings::PRESETS;
        let mut preset_index = presets
            .iter()
            .position(|name| *name == state.settings.equalizer.preset)
            .unwrap_or(0) as i32;
        let mut changed = false;
        if switch_option(
            ui,
            41,
            "Enabled",
            "Applies the ten bands below to playback.",
            &mut state.settings.equalizer.enabled,
        ) {
            changed = true;
        }
        divider(ui);

        option(ui, "Preset", "Sets all bands at once.", |ui| {
            ui.row(BoxOpts::new().gap(8.0), |ui| {
                ui.column(BoxOpts::new().width(Size::Px(200.0)), |ui| {
                    if ui.select("eq-preset", presets, &mut preset_index, SelectOpts::new()) {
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
            });
        });

        let bands = [
            "32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
        ];
        ui.row(
            BoxOpts::new()
                .width(Size::Fill)
                .height(Size::Px(160.0))
                .gap(4.0)
                .pad_xy(12.0, 12.0)
                .radius(10.0)
                .bg(Color::token(Token::Surface)),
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
            state.save_settings_soon();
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
