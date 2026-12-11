// SPDX-License-Identifier: GPL-3.0-or-later

//! Playback: the player mirror, transport, fades and the resume point.

use super::*;

impl State {
    /// Mirrors libmpv into the state the interface draws from.
    pub fn sync_player(&mut self) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        let _ = player.poll();
        let status: PlaybackStatus = player.status();
        self.position = status.position_secs;
        self.duration = status.duration_secs;
        self.playing = matches!(status.state, PlayerState::Playing);
        self.now_path = status.path;
        // mpv reports no duration for a moment after a load starts; the library
        // row already knows it, so the bar does not flash 0:00.
        if self.duration <= 0.0 {
            if let Some(duration) = self.now_playing().map(|song| song.duration_secs) {
                self.duration = duration;
            }
        }
        if let Some(target) = self.resume_target {
            if (self.position - target).abs() < 1.5 {
                self.resume_target = None;
            } else if self.duration > 0.0 {
                // A seek issued before mpv finishes loading is dropped, so it
                // is retried for about two seconds and then given up on.
                let _ = self.player.as_ref().map(|player| player.seek_to(target));
                self.resume_tries += 1;
                if self.resume_tries > 120 {
                    self.resume_target = None;
                }
            }
        }
        if self.now_path.is_some()
            && self.position > 0.5
            && self.frame.wrapping_sub(self.resume_saved_frame) > 60
        {
            self.save_resume();
        }

        self.scrobbler.observe(
            self.now_path.as_deref(),
            self.position,
            self.playing,
            &self.settings,
            |path| {
                self.library
                    .songs
                    .iter()
                    .find(|song| song.path == path)
                    .cloned()
            },
        );

        let presence = self.now_playing().map(|song| crate::discord::Presence {
            title: song.title.clone(),
            artist: song.artists.join(", "),
            album: song.album.clone().unwrap_or_default(),
            started_at: self
                .scrobbler
                .started_at()
                .unwrap_or_else(nari_core::db::now_secs),
        });
        self.discord.update(&self.settings, presence);
    }

    /// Plays a song from the visible list, so next/previous walk what the
    /// listener is looking at rather than the whole library.
    pub fn play_from(&mut self, ids: &[i64], song_id: i64) {
        let entries: Vec<nari_core::queue::QueueEntry> = ids
            .iter()
            .filter_map(|id| self.library.song(*id))
            .map(|song| nari_core::queue::QueueEntry {
                song_id: song.id,
                path: song.path.clone(),
            })
            .collect();
        let start = ids.iter().position(|id| *id == song_id).unwrap_or(0);
        self.queue.load(entries, start);

        if let Some(player) = self.player.as_ref() {
            let paths: Vec<&str> = self
                .queue
                .entries()
                .iter()
                .map(|entry| entry.path.as_str())
                .collect();
            let _ = player.load_queue(&paths);
            let _ = player.play_index(start);
        }

        if let Some(song) = self.library.song(song_id) {
            self.lyrics_for = None;
            self.lyrics = None;
            self.lyrics_alt = None;
            self.lyrics_alt_label = None;
            if let Some(db) = &self.db {
                let _ = queries::record_play(db, song.id);
            }
            self.accent = song
                .accent
                .as_deref()
                .and_then(crate::theme::parse_hex)
                .or(self.accent);
        }
    }

    pub fn play_pause(&mut self) {
        if !self.settings.fade_playback {
            if let Some(player) = self.player.as_ref() {
                let _ = player.toggle();
            }
            return;
        }
        // A second press during a ramp finishes it instead of stacking another.
        if self.fade.is_some() {
            self.finish_fade();
            return;
        }
        let base = if self.muted { 0.0 } else { self.volume };
        let fade = Fade {
            started: std::time::Instant::now(),
            up: !self.playing,
            base,
        };
        let starting = fade.up;
        if starting {
            if let Some(player) = self.player.as_ref() {
                let _ = player.resume();
            }
        }
        self.fade = Some(fade);
    }

    /// Steps the play/pause ramp. Called once per frame, after the status sync.
    pub fn tick_fade(&mut self) {
        let Some(fade) = self.fade.as_ref() else {
            return;
        };
        let (level, done) = fade.level();
        if let Some(player) = self.player.as_ref() {
            let _ = player.set_volume(level);
        }
        if done {
            self.finish_fade();
        }
    }

    /// Ends a ramp where it is: volume back to normal, and a fading-out pause
    /// applied now rather than in another frame.
    fn finish_fade(&mut self) {
        let Some(fade) = self.fade.take() else {
            return;
        };
        if let Some(player) = self.player.as_ref() {
            let _ = player.set_volume(fade.base);
            if !fade.up {
                let _ = player.pause();
            }
        }
    }

    /* MISSING fade */

    pub fn next(&mut self) {
        let Some(index) = self.queue.next_index() else {
            return;
        };
        if let Some(player) = self.player.as_ref() {
            let _ = player.play_index(index);
        }
        self.queue.set_position(index);
    }

    pub fn previous(&mut self) {
        let Some(index) = self.queue.previous_index() else {
            return;
        };
        if let Some(player) = self.player.as_ref() {
            let _ = player.play_index(index);
        }
        self.queue.set_position(index);
    }

    pub fn seek_to(&mut self, seconds: f64) {
        if let Some(player) = self.player.as_ref() {
            let _ = player.seek_to(seconds);
        }
    }

    /// Moves the playhead by `delta` seconds, kept inside the track.
    pub fn nudge_seek(&mut self, delta: f64) {
        if self.now_playing().is_none() {
            return;
        }
        let target = (self.position + delta).clamp(0.0, self.duration.max(0.0));
        self.seek_to(target);
    }

    pub fn set_volume(&mut self, volume: f64) {
        self.volume = volume.clamp(0.0, 100.0);
        self.settings.volume = self.volume;
        if let Some(player) = self.player.as_ref() {
            let _ = player.set_volume(self.volume);
        }
        if let Some(db) = &self.db {
            let _ = self.settings.save(db);
        }
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        let volume = if self.muted { 0.0 } else { self.volume };
        if let Some(player) = self.player.as_ref() {
            let _ = player.set_volume(volume);
        }
    }

    pub fn toggle_shuffle(&mut self) {
        if self.queue.is_shuffled() {
            self.queue.unshuffle();
        } else {
            self.queue.shuffle();
        }
        self.apply_queue();
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat {
            nari_core::queue::RepeatMode::Off => nari_core::queue::RepeatMode::All,
            nari_core::queue::RepeatMode::All => nari_core::queue::RepeatMode::One,
            nari_core::queue::RepeatMode::One => nari_core::queue::RepeatMode::Off,
        };
        self.queue.set_repeat(self.repeat);
    }

    /// Pushes the current queue order to mpv and starts the current entry.
    /// Needed after any reorder, because mpv keeps its own copy of the list.
    pub fn apply_queue(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let paths: Vec<&str> = self
            .queue
            .entries()
            .iter()
            .map(|entry| entry.path.as_str())
            .collect();
        if !paths.is_empty() && player.load_queue(&paths).is_ok() {
            let _ = player.play_index(self.queue.position());
        }
    }

    /// Minutes until playback pauses, or `None` to cancel. The deadline lives in
    /// the player so it still fires while the interface is idle.
    pub fn set_sleep_timer(&mut self, minutes: Option<u32>) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        match minutes {
            Some(minutes) => {
                player.set_sleep_timer(std::time::Duration::from_secs(u64::from(minutes) * 60));
                self.toast(format!("Sleep timer: {minutes} minutes"));
            }
            None => {
                player.clear_sleep_timer();
                self.toast("Sleep timer off");
            }
        }
    }

    fn resume_file() -> std::path::PathBuf {
        nari_core::paths::data_dir().join("resume.json")
    }

    /// Writes the current track and its position. Called from `sync_player`
    /// every few seconds, so a crash loses no more than that.
    fn save_resume(&mut self) {
        let Some(path) = self.now_path.clone() else {
            return;
        };
        if self.position <= 0.5 {
            return;
        }
        let payload = serde_json::json!({ "path": path, "position": self.position });
        let _ = std::fs::write(Self::resume_file(), payload.to_string());
        self.resume_saved_frame = self.frame;
    }

    /// Puts the remembered track back in the queue, paused where it stopped.
    /// `resume.json` is a convenience, not library data: a missing or stale
    /// entry is ignored instead of reported.
    pub(crate) fn restore_resume(&mut self) {
        let Ok(text) = std::fs::read_to_string(Self::resume_file()) else {
            return;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return;
        };
        let Some(path) = value.get("path").and_then(|value| value.as_str()) else {
            return;
        };
        let position = value
            .get("position")
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0);
        let Some(song) = self
            .library
            .songs
            .iter()
            .find(|song| song.path == path)
            .cloned()
        else {
            return;
        };
        let Some(player) = self.player.as_ref() else {
            return;
        };
        self.queue.load(
            vec![nari_core::queue::QueueEntry {
                song_id: song.id,
                path: song.path.clone(),
            }],
            0,
        );
        if player.load_queue(&[song.path.as_str()]).is_err() {
            return;
        }
        let _ = player.play_index(0);
        let _ = player.pause();
        self.resume_target = Some(position);
        self.resume_tries = 0;
        self.position = position;
        self.now_path = Some(song.path.clone());
        self.duration = song.duration_secs;
    }

    /// Moves the file to the Recycle Bin and drops the row. Playback stops
    /// first, because Windows refuses to recycle a file mpv still has open.
    pub fn delete_file(&mut self, song_id: i64) {
        let Some(path) = self.song_path(song_id) else {
            return;
        };
        if self.now_playing().map(|song| song.id) == Some(song_id) {
            if let Some(player) = self.player.as_ref() {
                let _ = player.stop();
            }
            self.now_path = None;
        }
        match nari_core::trash::move_to_recycle_bin(std::path::Path::new(&path)) {
            Ok(()) => {
                if let Some(db) = &self.db {
                    let _ = queries::delete_song(db, song_id);
                }
                self.library.songs.retain(|song| song.id != song_id);
                self.toast("Moved to the Recycle Bin");
            }
            Err(error) => {
                log::warn!("recycle {path}: {error}");
                self.toast("Could not move the file to the Recycle Bin");
            }
        }
    }
}
