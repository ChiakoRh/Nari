// SPDX-License-Identifier: GPL-3.0-or-later

//! Nari, a desktop music player.

// Release builds are windowed; debug keeps the console so `RUST_LOG` output and
// `--scan` stay visible.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chrome;
mod cli;
mod demo;
mod discord;
mod hotkeys;
mod pages;
mod placement;
mod power;
mod scrobble;
mod shortcuts;
mod single_instance;
mod state;
mod theme;
mod tray;
mod widgets;

use ryuko::{App, AppDesc, BoxOpts, Size};

use crate::state::State;

/// Chrome and this player share two cores with the audio device, so a busy
/// background page can push the audio thread past its buffer. Above normal is
/// the smallest step that keeps nari scheduled ahead of it.
#[cfg(windows)]
fn raise_process_priority() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetPriorityClass(process: isize, class: u32) -> i32;
    }
    const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
    unsafe {
        SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
    }
}

#[cfg(not(windows))]
fn raise_process_priority() {}

fn main() {
    env_logger::init();
    log::info!("nari starting");
    raise_process_priority();

    let args: Vec<String> = std::env::args().collect();
    let open_arg = args
        .iter()
        .skip(1)
        .find(|argument| nari_core::associate::open_target(argument).is_some())
        .cloned();

    // A second launch would share the database and the settings file with the
    // first. Focus the window that is already running and hand it the file it
    // was asked to open, because that instance owns every surface.
    if std::env::var_os("NARI_MULTI_INSTANCE").is_none() && !single_instance::acquire() {
        if let Some(target) = &open_arg {
            if let Err(error) = nari_core::associate::forward(target) {
                log::warn!("could not forward {target}: {error}");
            }
        }
        log::info!("another Nari is running, exiting");
        return;
    }
    if let Some(code) = cli::run(&args) {
        std::process::exit(code);
    }

    // A staged backup has to land before anything opens the database.
    match nari_core::backup::apply_staged_import() {
        Ok(true) => log::info!("staged backup applied"),
        Ok(false) => {}
        Err(error) => log::error!("staged backup failed: {error}"),
    }

    let mut state = State::default();
    state.open_request = open_arg;
    demo::initial(&mut state);
    let mut app = App::new(AppDesc::new("Nari").size(1180, 760));
    let trace = demo::aids().trace;
    let mut frames = 0u32;
    let mut started = std::time::Instant::now();
    let mut worst = std::time::Duration::ZERO;

    while app.frame(|ui| {
        let frame_start = std::time::Instant::now();
        state.frame += 1;
        theme::load_fonts(ui, &mut state);
        state.load(ui);
        state.start_update_check();
        state.poll_open_request();
        state.apply_open_request();
        state.sync_player();
        state.tick_fade();
        // Sorting happens while the page draws, so last frame's choice is what
        // lands here; the write only runs when a value really changed.
        state.save_view();
        // CUI centres the window as it creates it, so the saved rectangle is
        // applied a frame later, once there is a window to move.
        if !state.placement_restored && state.frame >= 2 {
            state.placement_restored = true;
            if let Some(bounds) = state
                .settings
                .window_bounds
                .get("main")
                .and_then(|text| placement::parse(text))
            {
                placement::apply(bounds);
            }
        }
        // A drag ends between frames, so the rectangle is sampled on a clock
        // rather than on a window event CUI does not forward. Counting frames
        // instead would stretch the interval to minutes: an idle Nari paints
        // about ten frames a second.
        if state.placement_checked.elapsed() >= std::time::Duration::from_secs(2) {
            state.placement_checked = std::time::Instant::now();
            if let Some((x, y, width, height)) = placement::current() {
                let text = format!("{x},{y},{width},{height}");
                if state.settings.window_bounds.get("main") != Some(&text) {
                    state
                        .settings
                        .window_bounds
                        .insert("main".to_string(), text);
                    state.save_settings();
                }
            }
        }
        while let Ok(key) = state.media.try_recv() {
            match key {
                crate::hotkeys::MediaKey::PlayPause => state.play_pause(),
                crate::hotkeys::MediaKey::Next => state.next(),
                crate::hotkeys::MediaKey::Previous => state.previous(),
                crate::hotkeys::MediaKey::Stop => {
                    if state.playing {
                        state.play_pause();
                    }
                }
            }
        }
        crate::tray::set_close_to_tray(state.settings.close_to_tray);
        crate::tray::set_tray_single_click(state.settings.tray_single_click);
        crate::power::keep_awake(state.playing && state.settings.prevent_screen_sleep);
        while let Ok(command) = state.tray.try_recv() {
            match command {
                crate::tray::TrayCommand::PlayPause => state.play_pause(),
                crate::tray::TrayCommand::Next => state.next(),
                crate::tray::TrayCommand::Previous => state.previous(),
            }
        }
        state.poll_watch();
        state.poll_update();
        state.poll_jobs(ui);
        demo::before_lyrics(&mut state);
        state.refresh_lyrics();
        demo::after_lyrics(ui, &mut state);
        // `set_theme` rebuilds the whole palette, so calling it every frame wipes
        // the cover colours `apply_accent` mixed in a frame earlier.
        let mode = theme::theme_mode(state.theme);
        if ui.theme_mode() != mode {
            ui.set_theme(mode);
            state.accent_applied = None;
        }
        // A fixed colour theme is a CUI accent; it is applied before the
        // dynamic palette so a cover can still override the accent tokens.
        if let Some(accent) = state
            .settings
            .accent
            .as_deref()
            .and_then(theme::parse_accent)
        {
            if ui.accent() != accent {
                ui.set_accent(accent);
                state.accent_applied = None;
            }
        }
        theme::apply_accent(
            ui,
            if state.settings.dynamic_theme {
                state.theme_spec()
            } else {
                None
            },
            theme::VARIANTS[state
                .settings
                .dynamic_variant
                .min(theme::VARIANTS.len() - 1)],
            theme::Style::from_index(state.settings.dynamic_style),
            &mut state.accent_applied,
        );
        theme::apply_font_scale(ui, state.settings.font_scale);
        chrome::shortcuts(ui, &mut state);

        ui.column(
            BoxOpts::new().width(Size::Fill).height(Size::Fill).gap(0.0),
            |ui| {
                chrome::title_bar(ui, &mut state);
                ui.row(BoxOpts::new().height(Size::Fill).gap(0.0), |ui| {
                    chrome::sidebar(ui, &mut state);
                    ui.column(
                        BoxOpts::new().width(Size::Fill).height(Size::Fill).gap(0.0),
                        |ui| {
                            ui.row(
                                BoxOpts::new()
                                    .width(Size::Fill)
                                    .height(Size::Grow(1.0))
                                    .gap(0.0),
                                |ui| pages::draw(ui, &mut state),
                            );
                            chrome::toasts(ui, &mut state);
                        },
                    );
                });
                chrome::player_bar(ui, &mut state);
            },
        );
        // CUI paints on input or animation only. A running track moves the
        // playhead, the lyrics and the seek bar with no input at all, so the
        // loop asks for the next frame itself; a quarter second keeps the bar
        // current without paying for a 60 fps repaint.
        if state.playing {
            ui.request_wakeup(0.25);
        }
        pages::overlays::overlays(ui, &mut state);
        // Debug aid: `NARI_TRACE=1` logs the frame rate, so playback cost can be
        // compared against idle without a profiler.
        if trace {
            frames += 1;
            let dt = frame_start.elapsed();
            worst = worst.max(dt);
            if started.elapsed() >= std::time::Duration::from_secs(1) {
                log::info!(
                    "{frames} frames, worst frame {:.0} ms",
                    worst.as_secs_f64() * 1000.0
                );
                frames = 0;
                worst = std::time::Duration::ZERO;
                started = std::time::Instant::now();
            }
        }
    }) {}
}
