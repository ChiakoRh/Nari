// SPDX-License-Identifier: GPL-3.0-or-later

//! Last.fm and Discord.

use super::*;

pub fn page(ui: &mut Ui, state: &mut State) {
    section(ui, "Last.fm", icons::GLOBE, |ui| {
        option(
            ui,
            "API credentials",
            "Paste an api key, api secret and session key, each on its own line.",
            |_| {},
        );
        ui.input(
            "lastfm-key",
            &mut state.lastfm_key,
            InputOpts::new().placeholder("api key | api secret | session key"),
        );
        ui.row(
            BoxOpts::new().width(Size::Fill).gap(8.0).pad_xy(0.0, 10.0),
            |ui| {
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
                ui.spacer();
            },
        );
        divider(ui);

        if switch_option(
            ui,
            2,
            "Scrobble played songs",
            "Sends a scrobble once a song has played long enough.",
            &mut state.settings.lastfm_scrobble,
        ) {
            state.save_settings();
        }
        divider(ui);

        if switch_option(
            ui,
            3,
            "Send now playing",
            "Shows the current track on your Last.fm profile.",
            &mut state.settings.lastfm_now_playing,
        ) {
            state.save_settings();
        }
    });

    section(ui, "Discord", icons::MESSAGE_SQUARE, |ui| {
        if switch_option(
            ui,
            4,
            "Rich presence",
            "Shows the playing track in your Discord profile.",
            &mut state.settings.discord_rpc,
        ) {
            state.save_settings();
        }
        divider(ui);
        option(
            ui,
            "Application ID",
            "From the Discord developer portal. Presence stays off until it is set.",
            |ui| {
                ui.input(
                    "discord-id",
                    &mut state.discord_id,
                    InputOpts::new().placeholder("application id"),
                );
                if ui.button("Save", ButtonOpts::new()) {
                    let raw = state.discord_id.as_str().trim().to_string();
                    if raw.is_empty() {
                        state.settings.discord_client_id = None;
                        state.save_settings();
                        state.toast("Discord presence disabled");
                    } else if raw.chars().all(|c| c.is_ascii_digit()) {
                        state.settings.discord_client_id = Some(raw);
                        state.save_settings();
                        state.toast("Discord application id saved");
                    } else {
                        state.toast("The application id is a number");
                    }
                }
            },
        );
    });
}
