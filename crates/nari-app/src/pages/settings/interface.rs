// SPDX-License-Identifier: GPL-3.0-or-later

//! Page defaults, row density and window behaviour.

use super::*;

pub fn page(ui: &mut Ui, state: &mut State) {
    section(ui, "Interface", icons::TYPE, |ui| {
        if switch_option(
            ui,
            1,
            "Reduce motion",
            "Skips springs and fades.",
            &mut state.settings.reduced_motion,
        ) {
            state.save_settings();
        }
        divider(ui);

        if switch_option(
            ui,
            8,
            "Close to tray",
            "The window hides to the notification area; quit from its menu.",
            &mut state.settings.close_to_tray,
        ) {
            state.save_settings();
        }
        divider(ui);

        if switch_option(
            ui,
            9,
            "Tray single click",
            "One click on the notification-area icon shows or hides the window.",
            &mut state.settings.tray_single_click,
        ) {
            state.save_settings();
        }
        divider(ui);

        option(
            ui,
            "Open music with Nari",
            "Adds Nari to the Open with list for music files and registers the nari:// link. The current handler stays.",
            |ui| {
                if ui.button(
                    if nari_core::associate::is_registered() {
                        "Registered"
                    } else {
                        "Register"
                    },
                    ButtonOpts::new().icon(icons::LINK),
                ) {
                    match nari_core::associate::register() {
                        Ok(()) => state.toast("Nari can open these files now"),
                        Err(error) => state.toast(format!("Could not register: {error}")),
                    }
                }
            },
        );
        divider(ui);

        if switch_option(
            ui,
            6,
            "Start with Windows",
            "Adds Nari to the per-user Run key.",
            &mut state.settings.auto_launch,
        ) {
            state.save_settings();
            if let Err(error) = nari_core::autostart::set(state.settings.auto_launch) {
                state.toast(format!("Autostart: {error}"));
            }
        }
        divider(ui);

        if switch_option(
            ui,
            7,
            "Keep the screen awake",
            "Blocks the display from sleeping while music plays.",
            &mut state.settings.prevent_screen_sleep,
        ) {
            state.save_settings();
        }
        divider(ui);

        let pages = [
            "Home",
            "Search",
            "Songs",
            "Playlists",
            "Folders",
            "Artists",
            "Albums",
            "Genres",
        ];
        let mut page = pages
            .iter()
            .position(|name| name.eq_ignore_ascii_case(&state.settings.default_page))
            .unwrap_or(0) as i32;
        if select_option(
            ui,
            "default-page",
            "Default page",
            "Where Nari opens.",
            &pages,
            &mut page,
        ) {
            state.settings.default_page = pages[page as usize].to_string();
            state.save_settings();
        }

        let mut scale = state.settings.font_scale;
        if slider_option(
            ui,
            2,
            "Font scale",
            &format!("{scale:.2}x"),
            &mut scale,
            (0.8, 1.4),
            SliderOpts::new().step(0.05).format("{:.2}x"),
        ) {
            state.settings.font_scale = scale;
            state.save_settings_soon();
        }
        divider(ui);

        let densities = ["Comfortable", "Compact"];
        let mut index = if state.settings.row_density == "Compact" {
            1
        } else {
            0
        };
        if select_option(
            ui,
            "row-density",
            "Row density",
            "Height of every list row.",
            &densities,
            &mut index,
        ) {
            state.settings.row_density = densities[index as usize].to_string();
            state.save_settings();
        }
    });
}
