// SPDX-License-Identifier: GPL-3.0-or-later

//! M0: what does a 50,000-row grid cost per frame?
//!
//! `App::frame()` blocks while it waits for events, so timing it measures the
//! event loop, not the drawing. A headless `Context` has no event loop, which
//! makes it the right instrument for the 16.7 ms budget. The cursor walks down
//! on every frame so the grid has to re-resolve its visible rows.

use std::cell::Cell;
use std::time::Instant;

use ryuko::{BoxOpts, Context, GridColumn, GridOpts, GridState, Size, TextAlign};

const ROWS: usize = 50_000;
const FRAMES: u32 = 600;
const BUDGET_MS: f32 = 16.7;

fn percentile(sorted: &[(u32, f32)], fraction: f32) -> f32 {
    let index = ((sorted.len() as f32 - 1.0) * fraction) as usize;
    sorted[index].1
}

fn main() {
    let songs: Vec<[String; 4]> = (0..ROWS)
        .map(|i| {
            [
                format!("Track {:05}", i + 1),
                format!("Artist {}", i % 500 + 1),
                format!("Album {}", i % 1200 + 1),
                format!("{}:{:02}", 2 + i % 4, i % 60),
            ]
        })
        .collect();

    let columns = [
        GridColumn::new("Title").width(320.0).sortable(true),
        GridColumn::new("Artist").width(200.0).sortable(true),
        GridColumn::new("Album").width(220.0).sortable(true),
        GridColumn::new("Time").width(70.0).align(TextAlign::End),
    ];

    let mut state = GridState::new(ROWS);
    let mut ctx = Context::headless(940, 620);
    ctx.set_reduced_motion(true);
    let rows_drawn = Cell::new(0u32);
    let mut times: Vec<(u32, f32)> = Vec::with_capacity(FRAMES as usize);

    for frame in 0..FRAMES {
        let started = Instant::now();
        ctx.frame(1.0 / 60.0, |ui| {
            ui.column(BoxOpts::new().pad(12.0).gap(8.0), |ui| {
                ui.data_grid(
                    "songs",
                    &columns,
                    ROWS as i32,
                    &mut state,
                    GridOpts::new()
                        .striped(true)
                        .selectable(true)
                        .height(Size::Px(520.0)),
                    |ui, row, _| {
                        rows_drawn.set(rows_drawn.get() + 1);
                        for cell in &songs[row as usize] {
                            ui.grid_cell_text(cell);
                        }
                    },
                );
            });
        });

        times.push((frame, started.elapsed().as_secs_f32() * 1000.0));
        state.cursor = (state.cursor + 1).min(ROWS as i32 - 1);
    }

    let wall: f32 = times.iter().map(|(_, ms)| *ms).sum();
    let mut sorted = times.clone();
    sorted.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());

    let p50 = percentile(&sorted, 0.50);
    let p75 = percentile(&sorted, 0.75);
    let p90 = percentile(&sorted, 0.90);
    let p95 = percentile(&sorted, 0.95);
    let p99 = percentile(&sorted, 0.99);
    let max = *sorted.last().unwrap();
    let under20 = times.iter().filter(|(_, ms)| *ms < 20.0).count();
    let under25 = times.iter().filter(|(_, ms)| *ms < 25.0).count();

    println!("instrument         headless Context (no event wait)");
    println!("frames             {}", times.len());
    println!("wall time          {:.2} s", wall / 1000.0);
    println!(
        "rows per frame     {:.1}",
        rows_drawn.get() as f32 / times.len() as f32
    );
    println!("avg frame          {:.2} ms", wall / times.len() as f32);
    println!("p50 / p75 / p90    {:.2} / {:.2} / {:.2} ms", p50, p75, p90);
    println!(
        "p95 / p99 / max    {:.2} / {:.2} / {:.2} ms",
        p95, p99, max.1
    );
    println!(
        "under 20 ms        {} ({:.0}%)",
        under20,
        100.0 * under20 as f32 / times.len() as f32
    );
    println!(
        "under 25 ms        {} ({:.0}%)",
        under25,
        100.0 * under25 as f32 / times.len() as f32
    );
    println!(
        "over {:.1} ms       {}",
        BUDGET_MS,
        times.iter().filter(|(_, ms)| *ms > BUDGET_MS).count()
    );

    let ok = p95 <= BUDGET_MS;
    println!("VERDICT            {}", if ok { "PASS" } else { "FAIL" });
}
