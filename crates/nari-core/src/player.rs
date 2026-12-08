// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::Path;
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
            // WASAPI in shared mode drops out as soon as another thread holds
            // the CPU longer than the buffer. The default 0.2 s is short for a
            // two-core machine that also paints its interface.
            let _ = init.set_option("audio-buffer", "0.6");
            // ReplayGain without this boosts loud masters past full scale, which
            // is heard as crackle rather than as volume.
            let _ = init.set_option("replaygain-clip", "yes");
            Ok(())
        })?;

        Ok(Self {
            mpv,
            sleep_until: None,
            a_point: None,
            b_point: None,
        })
    }

    pub fn play(&self, path: &Path) -> Result<()> {
        let path = path.to_string_lossy();
        self.mpv.command("loadfile", &[&path, "replace"])?;
        self.mpv.set_property("pause", false)?;
        Ok(())
    }

    /// Load a whole queue so mpv can keep the gap between tracks at zero.
    pub fn load_queue(&self, paths: &[impl AsRef<Path>]) -> Result<()> {
        for (index, path) in paths.iter().enumerate() {
            let path = path.as_ref().to_string_lossy();
            let flag = if index == 0 { "replace" } else { "append" };
            self.mpv.command("loadfile", &[&path, flag])?;
        }
        self.mpv.set_property("pause", false)?;
        Ok(())
    }

    /// Jump to a queue entry without reloading the queue, so gapless and the
    /// rest of the list survive.
    pub fn play_index(&self, index: usize) -> Result<()> {
        self.mpv.set_property("playlist-pos", index as i64)?;
        self.mpv.set_property("pause", false)?;
        Ok(())
    }

    pub fn pause(&self) -> Result<()> {
        Ok(self.mpv.set_property("pause", true)?)
    }

    pub fn resume(&self) -> Result<()> {
        Ok(self.mpv.set_property("pause", false)?)
    }

    pub fn toggle(&self) -> Result<()> {
        let paused = self.mpv.get_property::<bool>("pause").unwrap_or(true);
        Ok(self.mpv.set_property("pause", !paused)?)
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
        let path = self.mpv.get_property::<String>("path").ok();
        let duration_secs = self.mpv.get_property::<f64>("duration").unwrap_or(0.0);
        let paused = self.mpv.get_property::<bool>("pause").unwrap_or(true);
        let state = if duration_secs <= 0.0 || path.is_none() {
            PlayerState::Stopped
        } else if paused {
            PlayerState::Paused
        } else {
            PlayerState::Playing
        };

        PlaybackStatus {
            path,
            state,
            position_secs: self.mpv.get_property::<f64>("time-pos").unwrap_or(0.0),
            duration_secs,
            volume: self.volume(),
        }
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
