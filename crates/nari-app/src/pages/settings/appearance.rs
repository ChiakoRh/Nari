// SPDX-License-Identifier: GPL-3.0-or-later

//! Theme, palette depth, accent and font scale.

use super::*;

pub fn page(ui: &mut Ui, state: &mut State) {
    section(ui, "Theme", icons::PALETTE, |ui| {
        option(
            ui,
            "Appearance",
            "Follow the system, or pin light or dark.",
            |ui| {
                if ui.theme_switcher(&mut state.theme, true) {
                    state.settings.theme = match state.theme {
                        ryuko::ThemeChoice::Light => Theme::Light,
                        ryuko::ThemeChoice::Dark => Theme::Dark,
                        ryuko::ThemeChoice::System => Theme::System,
                    };
                    state.save_settings();
                }
            },
        );
        divider(ui);
        // CUI ships eight accents; the seven coloured ones are the built-in
        // themes, and the dynamic palette still wins on top of them.
        let names: Vec<&str> = std::iter::once("Off")
            .chain(ryuko::Accent::ALL[1..].iter().map(|accent| accent.name()))
            .collect();
        let mut accent_index = state
            .settings
            .accent
            .as_deref()
            .and_then(theme::parse_accent)
            .map(|accent| accent as i32)
            .unwrap_or(0);
        if select_option(
            ui,
            "accent-choice",
            "Accent",
            "A fixed colour theme; the dynamic theme replaces it while it is on.",
            &names,
            &mut accent_index,
        ) {
            state.settings.accent = if accent_index == 0 {
                None
            } else {
                Some(ryuko::Accent::ALL[accent_index as usize].name().to_string())
            };
            state.save_settings();
            state.accent_applied = None;
        }
        divider(ui);
        if switch_option(
            ui,
            0,
            "Dynamic theme",
            "Builds the palette from the artwork of the playing song.",
            &mut state.settings.dynamic_theme,
        ) {
            state.save_settings();
            state.accent_applied = None;
        }
        divider(ui);
        option(
            ui,
            "Palette depth",
            "How much of the cover colour reaches the page, not just the accent.",
            |ui| {
                let mut index = state.settings.dynamic_style as i32;
                if ui.segmented(
                    "dynamic-style",
                    &theme::STYLES,
                    &mut index,
                    SegmentedOpts::new(),
                ) {
                    state.settings.dynamic_style = index.max(0) as usize;
                    state.save_settings();
                    state.accent_applied = None;
                }
            },
        );
        divider(ui);

        match state.theme_spec() {
            Some(spec) => {
                option(
                    ui,
                    "Palette",
                    "The same cover, twelve tones. Pick the one that fits the artwork.",
                    |_| {},
                );
                for (base, row) in [&theme::VARIANTS[0..6], &theme::VARIANTS[6..12]]
                    .into_iter()
                    .enumerate()
                {
                    ui.row(
                        BoxOpts::new().width(Size::Fill).gap(10.0).pad_xy(0.0, 8.0),
                        |ui| {
                            for (offset, variant) in row.iter().enumerate() {
                                let index = base * 6 + offset;
                                let color = theme::variant_color(spec, *variant);
                                let clicked = ui.card(
                                    ryuko::CardOpts::new()
                                        .id(format!("variant-{index}"))
                                        .width(Size::Px(136.0))
                                        .pad(6.0)
                                        .gap(6.0)
                                        .hoverable(true)
                                        .selected(state.settings.dynamic_variant == index),
                                    |ui| {
                                        ui.boxed(
                                            BoxOpts::new()
                                                .width(Size::Fill)
                                                .height(Size::Px(26.0))
                                                .radius(6.0)
                                                .bg(color),
                                            |_| {},
                                        );
                                        ui.muted(variant.name);
                                    },
                                );
                                if clicked {
                                    state.settings.dynamic_variant = index;
                                    state.save_settings();
                                    state.accent_applied = None;
                                }
                            }
                        },
                    );
                }
            }
            None => {
                option(
                    ui,
                    "Palette",
                    "Play a song with a cover to see the twelve tones.",
                    |_| {},
                );
            }
        }
    });
}
