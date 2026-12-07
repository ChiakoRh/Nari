// SPDX-License-Identifier: GPL-3.0-or-later

//! M0: can libmpv decode and play a local file through WASAPI?
//!
//! Nora's playback broke on Chromium's media stack, so the whole reason Nari
//! exists is that this has to work. The probe loads a file, watches the event
//! queue for a fixed window and then reads the properties back to prove audio
//! actually reached a device rather than merely decoding.

use std::time::{Duration, Instant};

use libmpv2::Mpv;

const WINDOW: Duration = Duration::from_secs(10);

fn main() {
    let path = std::env::args().nth(1).unwrap_or_default();
    if path.is_empty() {
        eprintln!("usage: spike_mpv <audio file>");
        std::process::exit(2);
    }

    let ao = std::env::var("NARI_AO").unwrap_or_else(|_| "wasapi".to_string());
    let exclusive = std::env::var("NARI_EXCLUSIVE").unwrap_or_else(|_| "no".to_string());
    let log_path = std::env::temp_dir().join("nari-mpv.log");
    let log = log_path.to_string_lossy().to_string();

    let mut rejected = Vec::new();
    let mpv = match Mpv::with_initializer(|init| {
        for (key, value) in [
            ("ao", ao.as_str()),
            ("audio-exclusive", exclusive.as_str()),
            ("audio-client-name", "Nari"),
            ("gapless-audio", "yes"),
            ("log-file", log.as_str()),
            ("msg-level", "all=v"),
        ] {
            if init.set_option(key, value).is_err() {
                rejected.push(key.to_string());
            }
        }
        Ok(())
    }) {
        Ok(mpv) => mpv,
        Err(error) => {
            println!("MPV_INIT       FAIL {error}");
            println!("VERDICT        FAIL (no libmpv-2.dll on the loader path?)");
            return;
        }
    };

    if !rejected.is_empty() {
        println!("options rejected: {}", rejected.join(", "));
    }

    if let Err(error) = mpv.command("loadfile", &[path.as_str(), "replace"]) {
        println!("LOADFILE       FAIL {error}");
        println!("VERDICT        FAIL");
        return;
    }

    let started = Instant::now();
    let mut events: Vec<String> = Vec::new();
    let mut max_pos = 0.0f64;
    let mut saw_end = false;

    while started.elapsed() < WINDOW {
        while let Some(event) = mpv.wait_event(0.05) {
            match event {
                Ok(event) => events.push(format!("{event:?}")),
                Err(error) => events.push(format!("ERR {error}")),
            }
        }

        if let Ok(pos) = mpv.get_property::<f64>("time-pos") {
            max_pos = max_pos.max(pos);
        }
        if events.iter().any(|e| e.starts_with("EndFile")) {
            saw_end = true;
            break;
        }
    }

    let ao = mpv.get_property::<String>("current-ao").unwrap_or_default();
    let device = mpv
        .get_property::<String>("audio-device")
        .unwrap_or_default();
    let idle = mpv.get_property::<bool>("core-idle").unwrap_or(true);
    let errors = events.iter().filter(|e| e.starts_with("ERR")).count();

    println!("events seen     {}", events.len());
    println!("current-ao      {ao}");
    println!("audio-device    {device}");
    println!("max time-pos    {max_pos:.2} s");
    println!("ended early     {saw_end}");
    println!("core-idle       {idle}");
    println!("event errors    {errors}");
    for event in events.iter().take(20) {
        println!("  {event}");
    }

    let playing = max_pos > 1.0 && errors == 0 && !ao.is_empty();
    println!("VERDICT         {}", if playing { "PASS" } else { "FAIL" });
}
