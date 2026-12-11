// SPDX-License-Identifier: GPL-3.0-or-later

//! Where lyrics come from and how they are shown.

use super::*;

pub fn page(ui: &mut Ui, state: &mut State) {
    section(ui, "Lyrics", icons::FILE_TEXT, |ui| {
        let mut save_lrc = state.settings.save_lyrics_mode == "lrc";
        if switch_option(
            ui,
            0,
            "Save fetched lyrics",
            "Writes new lyrics next to the song as .lrc.",
            &mut save_lrc,
        ) {
            state.settings.save_lyrics_mode = if save_lrc { "lrc" } else { "off" }.to_string();
            state.save_settings();
        }
        divider(ui);

        if switch_option(
            ui,
            1,
            "Prefer word-synced lyrics",
            "Word timing shows a karaoke highlight instead of one line at a time.",
            &mut state.settings.prioritize_word_synced,
        ) {
            state.save_settings();
        }
        divider(ui);

        option(
            ui,
            "Sources",
            "Tried in this order; local files always win.",
            |_| {},
        );
        for source in &state.settings.lyrics_sources {
            ui.row(
                BoxOpts::new().width(Size::Fill).gap(8.0).pad_xy(0.0, 4.0),
                |ui| {
                    ui.icon(icons::GLOBE, 14.0, Color::token(Token::TextSecondary));
                    ui.muted(source);
                },
            );
        }
    });
}
