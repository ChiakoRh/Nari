// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings, in the same sections as Nora: appearance, playback, library,
//! lyrics, accounts and about.

use nari_core::lastfm::LastFmCredentials;
use nari_core::settings::Theme;
use ryuko::{
    icons, BoxOpts, ButtonOpts, ButtonVariant, Color, FaderOpts, FilePickerOpts, InputOpts,
    ScrollOpts, SegmentedOpts, SelectOpts, ShortcutRecorderOpts, Size, SliderOpts, TabsOpts, Token,
    Ui,
};

use crate::pages::frame;
use crate::state::{State, UpdateStatus};
use crate::theme;
mod about;
mod accounts;
mod appearance;
mod interface;
mod keyboard;
mod library;
mod lyrics;
mod playback;
mod storage;

use crate::widgets::{count_label, page_header, shorten};

const TABS: [&str; 9] = [
    "Appearance",
    "Interface",
    "Playback",
    "Library",
    "Lyrics",
    "Accounts",
    "Storage",
    "About",
    "Shortcuts",
];

/// A settings section: accent icon, title, then labelled option rows.
fn section<F: FnOnce(&mut Ui)>(ui: &mut Ui, title: &str, icon: &str, f: F) {
    ui.column(BoxOpts::new().width(Size::Fill).gap(0.0), |ui| {
        ui.row(
            BoxOpts::new().width(Size::Fill).gap(8.0).pad_xy(0.0, 8.0),
            |ui| {
                ui.icon(icon, 16.0, Color::token(Token::Accent));
                ui.heading(title, 2);
            },
        );
        f(ui);
    });
}

/// Hairline between two rows in the same section.
fn divider(ui: &mut Ui) {
    ui.boxed(
        BoxOpts::new()
            .width(Size::Fill)
            .height(Size::Px(1.0))
            .bg(Color::token(Token::Border)),
        |_| {},
    );
}

/// A labelled option: title and explanation on the left, control on the right.
fn option<F: FnOnce(&mut Ui)>(ui: &mut Ui, title: &str, detail: &str, f: F) {
    ui.row(
        BoxOpts::new().width(Size::Fill).gap(24.0).pad_xy(0.0, 10.0),
        |ui| {
            ui.column(BoxOpts::new().gap(2.0), |ui| {
                ui.text(title);
                if !detail.is_empty() {
                    ui.secondary(detail);
                }
            });
            ui.spacer();
            f(ui);
        },
    );
}

/// A switch with no visible label, paired with `option`'s own title. CUI
/// derives the widget id from the label, so each row gets its own zero-width
/// one to stay unique.
fn switch_option(ui: &mut Ui, slot: usize, title: &str, detail: &str, value: &mut bool) -> bool {
    let mut changed = false;
    option(ui, title, detail, |ui| {
        let label = "\u{200b}".repeat(slot + 1);
        changed = ui.switch(&label, value);
    });
    changed
}

/// A slider in a fixed right-hand column. CUI draws the slider label above the
/// track, so it is a zero-width space; `option` carries the real title.
fn slider_option(
    ui: &mut Ui,
    slot: usize,
    title: &str,
    detail: &str,
    value: &mut f32,
    range: (f32, f32),
    opts: SliderOpts,
) -> bool {
    let mut changed = false;
    option(ui, title, detail, |ui| {
        ui.column(BoxOpts::new().width(Size::Px(240.0)), |ui| {
            let label = "\u{200b}".repeat(slot + 1);
            changed = ui.slider(&label, value, range.0, range.1, opts);
        });
    });
    changed
}

/// A select in a fixed right-hand column, paired with `option`'s title.
fn select_option(
    ui: &mut Ui,
    id: &str,
    title: &str,
    detail: &str,
    values: &[&str],
    index: &mut i32,
) -> bool {
    let mut changed = false;
    option(ui, title, detail, |ui| {
        ui.column(BoxOpts::new().width(Size::Px(200.0)), |ui| {
            changed = ui.select(id, values, index, SelectOpts::new());
        });
    });
    changed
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

        ui.scroll(
            ScrollOpts::new().height(Size::Fill).gap(28.0),
            |ui| match state.settings_tab {
                0 => appearance::page(ui, state),
                1 => interface::page(ui, state),
                2 => playback::page(ui, state),
                3 => library::page(ui, state),
                4 => lyrics::page(ui, state),
                5 => accounts::page(ui, state),
                6 => storage::page(ui, state),
                7 => about::page(ui, state),
                _ => keyboard::page(ui, state),
            },
        );
    });
}
