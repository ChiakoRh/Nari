// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use libmpv2::Mpv;
use nari_ipc::{CoreEvent, PlaybackStatus, PlayerState};

use crate::Result;

/// A thin wrapper around libmpv. The interface never sees mpv types.
pub struct Player {
    mpv: Mpv,
    sleep_until: Option<Instant>,
    a_point: Option<f64>,
    b_point: Option<f64>,
    /// Filled by `poll_status` on its own thread. Every `get_property` is a
    /// synchronous round trip to mpv's core thread, so reading five of them
    /// per frame starved both the player and the interface.
    status: Arc<Mutex<PlaybackStatus>>,
    stop: Arc<AtomicBool>,
    poller: Option<JoinHandle<()>>,
    load_mark: Arc<Mutex<Option<Instant>>>,
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(poller) = self.poller.take() {
            let _ = poller.join();
        }
    }
}

impl Player {
    pub fn new() -> Result<Self> {
        let mpv = Mpv::with_initializer(|init| {
            init.set_option("ao", "wasapi")?;
            init.set_option("audio-exclusive", "no")?;
            init.set_option("audio-client-name", "Nari")?;
            init.set_option("gapless-audio", "yes")?;
            // Audio only: without these mpv opens a video window to show the
            // embedded cover art.
            init.set_option("vid", "no")?;
            init.set_option("audio-display", "no")?;
            init.set_option("force-window", "no")?;
            init.set_option("volume", "50")?;
            // Measured here: the first audible sample arrives about 200 ms after
            // `loadfile` (device open plus the first decode) and that barely
            // moves with this value. The stutter is the other side of the same
            // number: under CPU load the playback clock stalled up to 200 ms
            // with 0.3 s and far less with 0.6 s. WASAPI in shared mode owns
            // only a 22 ms device buffer, so this ring is all the slack there is.
            let _ = init.set_option("audio-buffer", "0.6");
            // ReplayGain without this boosts loud masters past full scale, which
            // is heard as crackle rather than as volume.
            let _ = init.set_option("replaygain-clip", "yes");
            // `NARI_MPV_LOG=<path>` writes mpv's own log, which is how an audio
            // device problem is told apart from a decode problem.
            if let Ok(path) = std::env::var("NARI_MPV_LOG") {
                let _ = init.set_option("log-file", path.as_str());
                let _ = init.set_option("msg-level", "all=v");
            }
            Ok(())
        })?;

        // Opening the output device costs about 90 ms, and mpv only does it when
        // a file is loaded. Paying that at startup with a silent file that stays
        // paused puts the first real track on the speakers 90 ms sooner; every
        // play path loads with `replace`, which drops this file.
        let prewarm = prewarm_path();
        if let Some(path) = prewarm
            .as_ref()
            .filter(|_| std::env::var("NARI_NO_PREWARM").is_err())
        {
            let _ = mpv.set_property("pause", true);
            let _ = mpv.command("loadfile", &[path.as_str(), "replace"]);
        }

        let status = Arc::new(Mutex::new(PlaybackStatus {
            path: None,
            state: PlayerState::Stopped,
            position_secs: 0.0,
            duration_secs: 0.0,
            volume: 50.0,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        // Set when a track is handed to mpv, so the poller can report how long
        // the first audible sample took to arrive.
        let load_mark: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
        // A client handle has its own event queue, so reading properties from
        // this thread never drains the events the interface polls.
        let watcher = mpv.create_client(Some("nari-status"))?;
        let poller = {
            let status = status.clone();
            let stop = stop.clone();
            let load_mark = load_mark.clone();
            std::thread::spawn(move || {
                let mut heard = false;
                while !stop.load(Ordering::Relaxed) {
                    let next = read_status(&watcher);
                    if next.position_secs > 0.0 && !heard {
                        heard = true;
                        if let Some(mark) = *load_mark.lock().unwrap_or_else(|e| e.into_inner()) {
                            log::info!("first audio after {:?}", mark.elapsed());
                        }
                    } else if next.position_secs == 0.0 {
                        heard = false;
                    }
                    if let Ok(mut slot) = status.lock() {
                        *slot = next;
                    }
                    std::thread::sleep(Duration::from_millis(80));
                }
            })
        };

        Ok(Self {
            mpv,
            sleep_until: None,
            a_point: None,
            b_point: None,
            status,
            stop,
            poller: Some(poller),
            load_mark,
        })
    }

    pub fn play(&self, path: &Path) -> Result<()> {
        let path = path.to_string_lossy();
        // `loadfile` blocks the caller until mpv's core has opened the file. The
        // interface calls this from the frame loop, so the wait is logged: if it
        // grows, the start of a track is holding up the next paint.
        let started = Instant::now();
        self.mpv.command("loadfile", &[&path, "replace"])?;
        log::info!("loadfile took {:?}", started.elapsed());
        *self.load_mark.lock().unwrap_or_else(|e| e.into_inner()) = Some(started);
        self.mpv.set_property("pause", false)?;
        Ok(())
    }

    /// Load a whole queue so mpv can keep the gap between tracks at zero.
    pub fn load_queue(&self, paths: &[impl AsRef<Path>]) -> Result<()> {
        let started = Instant::now();
        for (index, path) in paths.iter().enumerate() {
            let path = path.as_ref().to_string_lossy();
            let flag = if index == 0 { "replace" } else { "append" };
            self.mpv.command("loadfile", &[&path, flag])?;
        }
        log::info!(
            "load_queue {} entries took {:?}",
            paths.len(),
            started.elapsed()
        );
        *self.load_mark.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        self.mpv.set_property("pause", false)?;
        Ok(())
    }

    /// Adds one file to the end of mpv's own playlist. "Add to queue" used to
    /// go through `load_queue`, which reloads the playing file and is audible.
    pub fn append_to_queue(&self, path: &Path) -> Result<()> {
        let path = path.to_string_lossy();
        Ok(self.mpv.command("loadfile", &[&path, "append"])?)
    }

    /// Moves one entry of mpv's own playlist. Unlike a reload this keeps the
    /// playing track playing, which is what a shuffle toggle has to do.
    pub fn move_playlist_entry(&self, from: usize, to: usize) -> Result<()> {
        let from = from.to_string();
        let to = to.to_string();
        Ok(self.mpv.command("playlist-move", &[&from, &to])?)
    }

    /// Jump to a queue entry without reloading the queue, so gapless and the
    /// rest of the list survive.
    pub fn play_index(&self, index: usize) -> Result<()> {
        let started = Instant::now();
        self.mpv.set_property("playlist-pos", index as i64)?;
        log::info!("play_index took {:?}", started.elapsed());
        self.mpv.set_property("pause", false)?;
        Ok(())
    }

    pub fn pause(&self) -> Result<()> {
        Ok(self.mpv.set_property("pause", true)?)
    }

    pub fn resume(&self) -> Result<()> {
        if self.paused_on_prewarm() {
            return Ok(());
        }
        Ok(self.mpv.set_property("pause", false)?)
    }

    pub fn toggle(&self) -> Result<()> {
        // Space on the paused pre-warm file would play silence.
        if self.paused_on_prewarm() {
            return Ok(());
        }
        let paused = self.mpv.get_property::<bool>("pause").unwrap_or(true);
        Ok(self.mpv.set_property("pause", !paused)?)
    }

    fn paused_on_prewarm(&self) -> bool {
        self.mpv
            .get_property::<String>("path")
            .is_ok_and(|path| path.ends_with(PREWARM_NAME))
    }

    pub fn stop(&self) -> Result<()> {
        Ok(self.mpv.command("stop", &[])?)
    }

    pub fn next(&self) -> Result<()> {
        Ok(self.mpv.command("playlist-next", &[])?)
    }

    pub fn previous(&self) -> Result<()> {
        Ok(self.mpv.command("playlist-prev", &[])?)
    }

    pub fn seek(&self, seconds: f64) -> Result<()> {
        let amount = seconds.to_string();
        Ok(self.mpv.command("seek", &[amount.as_str(), "relative"])?)
    }

    pub fn seek_to(&self, seconds: f64) -> Result<()> {
        let amount = seconds.to_string();
        Ok(self.mpv.command("seek", &[amount.as_str(), "absolute"])?)
    }

    pub fn set_volume(&self, volume: f64) -> Result<()> {
        Ok(self.mpv.set_property("volume", volume.clamp(0.0, 100.0))?)
    }

    pub fn volume(&self) -> f64 {
        self.mpv.get_property::<f64>("volume").unwrap_or(50.0)
    }

    pub fn set_rate(&self, rate: f64) -> Result<()> {
        Ok(self.mpv.set_property("speed", rate.clamp(0.25, 4.0))?)
    }

    /// Ten bands, matching Nora's equalizer. `gains` is in dB, -12 to 12.
    /// mpv takes the whole chain as one property, so it is rebuilt each time.
    pub fn set_equalizer(&self, gains: &[f64]) -> Result<()> {
        const BANDS: [f64; 10] = [
            32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
        ];

        let flat = gains.iter().all(|gain| gain.abs() < 0.01);
        if flat {
            return Ok(self.mpv.set_property("af", "")?);
        }

        let filters: Vec<String> = gains
            .iter()
            .zip(BANDS)
            .filter(|(gain, _)| gain.abs() >= 0.01)
            .map(|(gain, frequency)| {
                format!(
                    "equalizer=f={frequency}:width_type=o:width=1:g={}",
                    gain.clamp(-12.0, 12.0)
                )
            })
            .collect();
        Ok(self.mpv.set_property("af", filters.join(","))?)
    }

    /// ReplayGain as mpv implements it: tag based, with a fallback for files
    /// that carry no tags, so a quiet rip still sits at the same level.
    pub fn set_replaygain(&self, mode: &str) -> Result<()> {
        let value = match mode {
            "track" => "track",
            "album" => "album",
            "off" => "no",
            _ => "no",
        };
        self.mpv.set_property("replaygain", value)?;
        self.mpv.set_property("replaygain-fallback", "89")?;
        Ok(())
    }

    /// mpv's own gapless switch; already on at build time, but a settings
    /// change may need to flip it at runtime.
    pub fn set_gapless(&self, enabled: bool) -> Result<()> {
        Ok(self
            .mpv
            .set_property("gapless-audio", if enabled { "yes" } else { "no" })?)
    }

    /// Index of the entry mpv is playing, or `None` when nothing is loaded.
    pub fn playlist_position(&self) -> Option<usize> {
        self.mpv
            .get_property::<i64>("playlist-pos")
            .ok()
            .filter(|index| *index >= 0)
            .map(|index| index as usize)
    }

    pub fn playlist_length(&self) -> usize {
        self.mpv
            .get_property::<i64>("playlist-count")
            .unwrap_or(0)
            .max(0) as usize
    }

    pub fn status(&self) -> PlaybackStatus {
        self.status
            .lock()
            .map(|status| status.clone())
            .unwrap_or_else(|_| PlaybackStatus {
                path: None,
                state: PlayerState::Stopped,
                position_secs: 0.0,
                duration_secs: 0.0,
                volume: 50.0,
            })
    }

    pub fn at_end(&self) -> bool {
        self.mpv
            .get_property::<bool>("eof-reached")
            .unwrap_or(false)
    }

    pub fn set_sleep_timer(&mut self, duration: Duration) {
        self.sleep_until = Some(Instant::now() + duration);
    }

    pub fn clear_sleep_timer(&mut self) {
        self.sleep_until = None;
    }

    pub fn set_a_b(&mut self, a: f64, b: f64) {
        self.a_point = Some(a.min(b));
        self.b_point = Some(a.max(b));
    }

    pub fn clear_a_b(&mut self) {
        self.a_point = None;
        self.b_point = None;
    }

    /// Call once per UI tick. Returns only events the interface needs to see.
    pub fn poll(&mut self) -> Vec<CoreEvent> {
        let mut events = Vec::new();

        while let Some(result) = self.mpv.wait_event(0.0) {
            if let Err(error) = result {
                events.push(CoreEvent::Error(error.to_string()));
            }
        }

        if let (Some(a), Some(b)) = (self.a_point, self.b_point) {
            if self.mpv.get_property::<f64>("time-pos").unwrap_or(0.0) >= b {
                let _ = self.seek_to(a);
            }
        }

        if let Some(deadline) = self.sleep_until {
            if Instant::now() >= deadline {
                self.sleep_until = None;
                let _ = self.pause();
            }
        }

        events
    }
}

/// The properties the interface draws, read from the status thread.
fn read_status(mpv: &Mpv) -> PlaybackStatus {
    // The pre-warm file is a device warm-up, not a track: hiding it here keeps
    // it out of the player bar and out of the queue the interface shows.
    let path = mpv
        .get_property::<String>("path")
        .ok()
        .filter(|path| !path.ends_with(PREWARM_NAME));
    let duration_secs = mpv.get_property::<f64>("duration").unwrap_or(0.0);
    let paused = mpv.get_property::<bool>("pause").unwrap_or(true);
    let state = if duration_secs <= 0.0 || path.is_none() {
        PlayerState::Stopped
    } else if paused {
        PlayerState::Paused
    } else {
        PlayerState::Playing
    };
    // The pre-warm file has a duration of its own; report nothing for it.
    let (position_secs, duration_secs) = if path.is_some() {
        (
            mpv.get_property::<f64>("time-pos").unwrap_or(0.0),
            duration_secs,
        )
    } else {
        (0.0, 0.0)
    };

    PlaybackStatus {
        path,
        state,
        position_secs,
        duration_secs,
        volume: mpv.get_property::<f64>("volume").unwrap_or(50.0),
    }
}

/// File name of the silent warm-up track; `read_status` hides anything with it.
const PREWARM_NAME: &str = "nari-device-prewarm.wav";

/// Creates the silent file once and returns its path. `None` when it cannot be
/// written, in which case the player simply starts as it did before.
fn prewarm_path() -> Option<String> {
    let path = std::env::temp_dir().join(PREWARM_NAME);
    if !path.exists() && write_silence(&path).is_err() {
        return None;
    }
    Some(path.to_string_lossy().into_owned())
}

/// One second of 48 kHz stereo silence as a canonical PCM WAV, so mpv opens the
/// shared-mode device at the rate the rest of the system uses.
fn write_silence(path: &Path) -> std::io::Result<()> {
    const RATE: u32 = 48_000;
    const CHANNELS: u16 = 2;
    const BITS: u16 = 16;
    let frames = (RATE as usize) * (CHANNELS as usize) * (BITS as usize / 8);
    let mut wav = Vec::with_capacity(frames + 44);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&((36 + frames) as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&CHANNELS.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * u32::from(CHANNELS) * u32::from(BITS / 8)).to_le_bytes());
    wav.extend_from_slice(&(CHANNELS * (BITS / 8)).to_le_bytes());
    wav.extend_from_slice(&BITS.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(frames as u32).to_le_bytes());
    wav.resize(wav.len() + frames, 0);
    std::fs::write(path, wav)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prewarm_file_is_a_wav_mpv_can_open() {
        let path = std::env::temp_dir().join("nari-prewarm-test.wav");
        let _ = std::fs::remove_file(&path);
        write_silence(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        // 44 byte header plus one second of 48 kHz stereo 16-bit samples.
        assert_eq!(bytes.len(), 44 + 48_000 * 4);
        let _ = std::fs::remove_file(&path);
    }
}
