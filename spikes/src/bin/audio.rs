// SPDX-License-Identifier: GPL-3.0-or-later

//! Start latency and clock accuracy per file, with the same options the player
//! uses. A track that begins late, or whose `time-pos` falls behind the wall
//! clock, is the "playback lags and then stutters" report.
//!
//! usage: spike_audio <file> [seconds]
//! env:   NARI_AUDIO_BUFFER (seconds, default 0.3)

use std::time::{Duration, Instant};

use libmpv2::Mpv;

fn main() {
    let path = std::env::args().nth(1).unwrap_or_default();
    if path.is_empty() {
        eprintln!("usage: spike_audio <audio file> [seconds]");
        std::process::exit(2);
    }
    let seconds: f64 = std::env::args()
        .nth(2)
        .and_then(|value| value.parse().ok())
        .unwrap_or(6.0);
    let buffer = std::env::var("NARI_AUDIO_BUFFER").unwrap_or_else(|_| "0.3".to_string());
    // Test runs are measurements, so keep them nearly silent on the speakers.
    let volume = std::env::var("NARI_VOLUME").unwrap_or_else(|_| "1".to_string());
    let log_path = std::env::temp_dir().join("nari-audio.log");
    let log = log_path.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&log_path);

    let mpv = match Mpv::with_initializer(|init| {
        init.set_option("ao", "wasapi")?;
        init.set_option("audio-exclusive", "no")?;
        init.set_option("audio-client-name", "Nari")?;
        init.set_option("gapless-audio", "yes")?;
        init.set_option("vid", "no")?;
        init.set_option("audio-display", "no")?;
        init.set_option("force-window", "no")?;
        init.set_option("volume", volume.as_str())?;
        let _ = init.set_option("audio-buffer", buffer.as_str());
        let _ = init.set_option("replaygain-clip", "yes");
        // Extra options for experiments: `NARI_MPV_OPTS=key=value;key=value`.
        if let Ok(extra) = std::env::var("NARI_MPV_OPTS") {
            for pair in extra.split(';').filter(|pair| !pair.is_empty()) {
                if let Some((key, value)) = pair.split_once('=') {
                    let _ = init.set_option(key, value);
                }
            }
        }
        init.set_option("log-file", log.as_str())?;
        init.set_option("msg-level", "all=v")?;
        Ok(())
    }) {
        Ok(mpv) => mpv,
        Err(error) => {
            println!("init fail: {error}");
            return;
        }
    };

    // `NARI_PREWARM=<ms>` loads the file paused, waits, then starts. That splits
    // the start latency into device open (paid during the pause) and the rest.
    let prewarm: u64 = std::env::var("NARI_PREWARM")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let mut play_at = Instant::now();
    let mut load = Duration::ZERO;
    if prewarm > 0 {
        let _ = mpv.set_property("pause", true);
        if let Err(error) = mpv.command("loadfile", &[path.as_str(), "replace"]) {
            println!("loadfile fail: {error}");
            return;
        }
        std::thread::sleep(Duration::from_millis(prewarm));
        play_at = Instant::now();
    } else {
        let started = Instant::now();
        if let Err(error) = mpv.command("loadfile", &[path.as_str(), "replace"]) {
            println!("loadfile fail: {error}");
            return;
        }
        load = started.elapsed();
    }

    let mut first = None;
    let mut wall_start = Instant::now();
    let mut pos_start = 0.0;
    // mpv on WASAPI logs nothing when the output device underruns, so the
    // playback clock is the instrument: a stall shows up as wall time passing
    // without `time-pos` moving.
    let mut stalls: Vec<f64> = Vec::new();
    let mut last_pos = 0.0;
    let mut last_move = Instant::now();
    if prewarm > 0 {
        let _ = mpv.set_property("pause", false);
    }
    while play_at.elapsed().as_secs_f64() < seconds {
        while mpv.wait_event(0.0).is_some() {}
        let pos = mpv.get_property::<f64>("time-pos").unwrap_or(0.0);
        if pos > last_pos + 0.001 {
            let held = last_move.elapsed().as_secs_f64();
            if pos > 0.05 && held > 0.08 {
                stalls.push(held * 1000.0);
            }
            last_pos = pos;
            last_move = Instant::now();
        }
        if first.is_none() && pos > 0.02 {
            first = Some(play_at.elapsed());
            wall_start = Instant::now();
            pos_start = pos;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let pos_end = mpv.get_property::<f64>("time-pos").unwrap_or(pos_start);
    let audio = mpv.get_property::<i64>("audio-out-detected-device").ok();
    let log = std::fs::read_to_string(&log_path).unwrap_or_default();
    let underruns = log
        .lines()
        .filter(|line| {
            let lower = line.to_lowercase();
            lower.contains("underrun") || lower.contains("dropped") || lower.contains("xrun")
        })
        .count();
    let errors = log.lines().filter(|line| line.contains("[error]")).count();

    println!("file           {}", path);
    println!("audio-buffer   {buffer}");
    println!("loadfile       {:.0} ms", load.as_secs_f64() * 1000.0);
    match first {
        Some(after) => println!("first audio    {:.0} ms", after.as_secs_f64() * 1000.0),
        None => println!("first audio    never"),
    }
    println!(
        "clock          {:.3} s played in {:.3} s wall",
        pos_end - pos_start,
        wall_start.elapsed().as_secs_f64()
    );
    println!("underruns      {underruns}");
    match stalls
        .iter()
        .copied()
        .fold(None::<(usize, f64)>, |acc, value| match acc {
            Some((count, worst)) => Some((count + 1, worst.max(value))),
            None => Some((1, value)),
        }) {
        Some((count, worst)) => println!("stalls >80ms   {count} (worst {worst:.0} ms)"),
        None => println!("stalls >80ms   none"),
    }
    println!("log errors     {errors}");
    println!("ao device      {audio:?}");
}
