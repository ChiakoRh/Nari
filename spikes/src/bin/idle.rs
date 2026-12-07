// SPDX-License-Identifier: GPL-3.0-or-later

//! M0: does CUI repaint while nothing happens?
//!
//! The whole "idle CPU under 1%" goal collapses if the frame loop spins at
//! 60 fps with an empty screen. This probe counts frames over a fixed window
//! with no input at all, then exits from a watchdog thread so a blocking loop
//! cannot hang the measurement.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ryuko::{App, AppDesc, BoxOpts};

const WINDOW: Duration = Duration::from_secs(5);

fn main() {
    let frames = Arc::new(AtomicU32::new(0));
    let seen = Arc::clone(&frames);

    std::thread::spawn(move || {
        std::thread::sleep(WINDOW);
        eprintln!(
            "IDLE_FRAMES={} over {:?}",
            seen.load(Ordering::Relaxed),
            WINDOW
        );
        std::process::exit(0);
    });

    let mut app = App::new(AppDesc::new("Nari M0: idle repaint probe").size(480, 300));
    let started = Instant::now();

    loop {
        let n = frames.load(Ordering::Relaxed);
        let drawn = started.elapsed().as_secs_f32();

        if !app.frame(|ui| {
            ui.column(BoxOpts::new().pad(20.0).gap(8.0), |ui| {
                ui.heading("Idle repaint probe", 1);
                ui.secondary("No input is being delivered to this window.");
                ui.text(&format!("frames drawn: {n}"));
                ui.text(&format!("elapsed: {drawn:.2}s"));
            });
        }) {
            break;
        }

        frames.fetch_add(1, Ordering::Relaxed);
    }
}
