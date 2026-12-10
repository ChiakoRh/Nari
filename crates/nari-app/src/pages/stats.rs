// SPDX-License-Identifier: GPL-3.0-or-later

//! Statistics: how much has been played, when, and what comes out on top.

use ryuko::{BoxOpts, ChartOpts, ScrollOpts, Series, Size, Ui};

use crate::pages::frame;
use crate::state::{Page, State};
use crate::widgets::shorten;

/// Seconds as "12 h 40 min". Seconds are noise at this scale.
fn listened(seconds: i64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    match (hours, minutes) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

pub fn page(ui: &mut Ui, state: &mut State) {
    state.refresh_stats();
    // The page navigates while drawing, so the rows are copied out of the
    // cache instead of borrowed from it.
    let Some((totals, days, hours, artists, albums, genres)) = state.stats.as_ref().map(|stats| {
        (
            stats.totals.clone(),
            stats
                .daily
                .iter()
                .map(|day| (day.date.clone(), day.plays as f32))
                .collect::<Vec<_>>(),
            stats.hours,
            stats.artists.clone(),
            stats.albums.clone(),
            stats.genres.clone(),
        )
    }) else {
        frame(ui, |ui| {
            ui.heading("Statistics", 2);
            ui.secondary("No history yet.");
        });
        return;
    };

    frame(ui, |ui| {
        // One scroll for the page, like Home: nested scroll areas would fight
        // over the wheel.
        ui.scroll(ScrollOpts::new().height(Size::Fill).gap(8.0), |ui| {
            ui.heading("Statistics", 2);
            // One line instead of four metric cards: the cards alone cost the
            // height the top lists need on a 760 pixel window.
            ui.secondary(&format!(
                "{} plays · {} listened · {} songs · {} favorites",
                totals.plays,
                listened(totals.seconds_listened),
                totals.songs,
                totals.favorites
            ));

            ui.secondary("Plays per day, last 30 days");
            if days.is_empty() {
                ui.muted("No plays in the last 30 days.");
            } else {
                let values: Vec<f32> = days.iter().map(|(_, plays)| *plays).collect();
                // Month and day only: the year is the same across the window
                // and a full date does not fit under a tick.
                let labels: Vec<&str> = days
                    .iter()
                    .map(|(date, _)| date.get(5..).unwrap_or(date))
                    .collect();
                ui.line_chart(
                    "stats-daily",
                    &[Series::new(&values).name("Plays")],
                    ChartOpts::new()
                        .height(140.0)
                        .area(true)
                        .smooth(true)
                        .labels(&labels),
                );
            }

            ui.secondary("When you listen");
            let hour_values: Vec<f32> = hours.iter().map(|plays| *plays as f32).collect();
            let hour_labels: Vec<String> = (0..24).map(|hour| format!("{hour:02}")).collect();
            let hour_labels: Vec<&str> = hour_labels.iter().map(String::as_str).collect();
            ui.bar_chart(
                "stats-hours",
                &[Series::new(&hour_values).name("Plays")],
                ChartOpts::new().height(100.0).labels(&hour_labels),
            );

            ui.row(BoxOpts::new().width(Size::Fill).gap(24.0), |ui| {
                ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(4.0), |ui| {
                    ui.secondary("Top artists");
                    for (index, entry) in artists.iter().enumerate() {
                        if top_row(ui, index + 1, &entry.item.name, entry.plays) {
                            state.navigate(Page::ArtistInfo(entry.item.id));
                        }
                    }
                });
                ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(4.0), |ui| {
                    ui.secondary("Top albums");
                    for (index, entry) in albums.iter().enumerate() {
                        if top_row(ui, index + 1, &entry.item.title, entry.plays) {
                            state.navigate(Page::AlbumInfo(entry.item.id));
                        }
                    }
                });
                ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(4.0), |ui| {
                    ui.secondary("Top genres");
                    for (index, entry) in genres.iter().enumerate() {
                        if top_row(ui, index + 1, &entry.item.name, entry.plays) {
                            state.navigate(Page::GenreInfo(entry.item.id));
                        }
                    }
                });
            });
        });
    });
}

/// Rank, name and play count. Returns true when the name was clicked.
fn top_row(ui: &mut Ui, rank: usize, name: &str, plays: i64) -> bool {
    let mut clicked = false;
    ui.row(BoxOpts::new().width(Size::Fill).gap(10.0), |ui| {
        ui.muted(&format!("{rank}"));
        clicked = ui.link(&shorten(name, 24));
        ui.row(BoxOpts::new().width(Size::Grow(1.0)), |_| {});
        ui.muted(&format!("{plays}"));
    });
    clicked
}
