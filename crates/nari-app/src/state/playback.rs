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
        let playlist_pos = player.playlist_position();
        self.position = status.position_secs;
        self.duration = status.duration_secs;
        self.playing = matches!(status.state, PlayerState::Playing);
        self.now_path = status.path;
        // mpv moves its playlist on its own when a track ends, so the queue
        // index has to follow the entry that is actually playing. Without this,
        // next and previous start from where playback began. The playlist
        // position is exact; the path is only a fallback for a queue that mpv
        // has not reported yet, and it cannot tell two copies of one song apart.
        if let Some(index) = playlist_pos {
            if index < self.queue.entries().len() {
                self.queue.set_position(index);
            }
        } else if let Some(index) = self
            .now_path
            .as_deref()
            .and_then(|path| self.queue.index_of(path))
        {
            self.queue.set_position(index);
        }
        // The smart-shuffle memory is written here rather than on skip, because
        // a track that ends on its own counts as played too.
        if self.queue.is_shuffled() {
            if let Some(entry) = self.queue.entries().get(self.queue.position()) {
                let song_id = entry.song_id;
                if self.shuffle_recorded != Some(song_id) {
                    self.shuffle_recorded = Some(song_id);
                    let queue_id = self.queue.id().to_string();
                    self.write(
                        |db| nari_core::queue::remember_played(db, &queue_id, song_id),
                        "remember the shuffle",
                    );
                }
            }
        }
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

        // The palette has to follow whatever mpv is playing, not only a
        // track the listener started: an automatic next and a restored
        // session arrive here with no other code setting the accent.
        let (track_accent, track_palette, track_meta) = match self.now_playing() {
            Some(song) => (
                song.accent.as_deref().and_then(crate::theme::parse_hex),
                song.palette.as_deref().map(nari_core::palette::decode),
                song.palette_meta
                    .as_deref()
                    .and_then(nari_core::palette::decode_meta),
            ),
            None => (None, None, None),
        };
        if track_accent.is_some() {
            self.accent = track_accent;
            self.palette = track_palette;
            self.palette_meta = track_meta;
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
        // The index comes from the list that was actually built. An id the
        // library no longer holds is dropped by the filter, and counting on
        // `ids` then pointed mpv at a different track than the one clicked.
        let start = entries
            .iter()
            .position(|entry| entry.song_id == song_id)
            .unwrap_or(0);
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
            self.mpv_order = self.queue.entries().iter().map(|e| e.song_id).collect();
        }

        if let Some(song) = self.library.song(song_id).cloned() {
            self.lyrics_for = None;
            self.lyrics = None;
            self.lyrics_alt = None;
            self.lyrics_alt_label = None;
            self.write(|db| queries::record_play(db, song.id), "record the play");
            self.accent = song
                .accent
                .as_deref()
                .and_then(crate::theme::parse_hex)
                .or(self.accent);
            self.palette = song.palette.as_deref().map(nari_core::palette::decode);
            self.palette_meta = song
                .palette_meta
                .as_deref()
                .and_then(nari_core::palette::decode_meta);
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

    /// Seeks once mpv has the file loaded. A seek sent during a load is
    /// dropped, so the sync retries this until the position is reached.
    pub fn seek_when_ready(&mut self, seconds: f64) {
        self.resume_tries = 0;
        self.resume_target = Some(seconds);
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

    /// Volume from the slider or a shortcut. A drag fires on every frame, so
    /// the write is deferred the way every other dragged slider defers it.
    pub fn set_volume(&mut self, volume: f64) {
        self.volume = volume.clamp(0.0, 100.0);
        self.settings.volume = self.volume;
        if let Some(player) = self.player.as_ref() {
            let _ = player.set_volume(self.volume);
        }
        self.save_settings_soon();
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
            self.shuffle_now();
            return;
        }
        self.apply_queue();
    }

    /// Smart shuffle: songs played lately or skipped sink to the end, so a
    /// reshuffle does not replay the last hour. Without a database the plain
    /// shuffle is still useful.
    pub fn shuffle_now(&mut self) {
        if self.settings.shuffle_mode != "Smart" {
            self.queue.shuffle();
            self.apply_queue();
            return;
        }
        let ids: Vec<i64> = self
            .queue
            .entries()
            .iter()
            .map(|entry| entry.song_id)
            .collect();
        let queue_id = self.queue.id().to_string();
        let order = self
            .db
            .as_ref()
            .and_then(|db| nari_core::queue::smart_order(db, &ids, &queue_id).ok());
        match order {
            Some(order) if !order.is_empty() => self.queue.shuffle_with(&order),
            _ => self.queue.shuffle(),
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

    /// Pushes the current queue order to mpv. Needed after any reorder,
    /// because mpv keeps its own copy of the list. When the same songs are
    /// already loaded, the order is sent as playlist moves: reloading would
    /// stop the playing track and start it again at zero.
    pub fn apply_queue(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let order: Vec<i64> = self.queue.entries().iter().map(|e| e.song_id).collect();
        if order.is_empty() {
            return;
        }
        if let Some(moves) = nari_core::queue::reorder_moves(&self.mpv_order, &order) {
            for (from, to) in moves {
                if player.move_playlist_entry(from, to).is_err() {
                    break;
                }
            }
            self.mpv_order = order;
            return;
        }
        // A reload starts the current track again at zero and, because
        // `load_queue` clears pause, started playback even when the listener had
        // paused. Both are restored here.
        let (resume_at, was_playing) = (self.position, self.playing);
        let paths: Vec<&str> = self
            .queue
            .entries()
            .iter()
            .map(|entry| entry.path.as_str())
            .collect();
        if player.load_queue(&paths).is_ok() {
            if player.play_index(self.queue.position()).is_ok() {
                if resume_at > 1.0 {
                    let _ = player.seek_to(resume_at);
                }
                if !was_playing {
                    let _ = player.pause();
                }
            }
            self.mpv_order = order;
        }
    }

    /// Empties the queue. mpv's own list is left behind on purpose; only its
    /// remembered order is dropped, so the next load is not diffed against a
    /// list that no longer exists.
    pub fn clear_queue(&mut self) {
        self.queue.clear();
        self.mpv_order.clear();
        self.now_path = None;
        self.playing = false;
        if let Some(player) = self.player.as_ref() {
            let _ = player.stop();
        }
    }

    /// Puts a song directly after the playing one, in the app queue and in
    /// mpv's own copy. Without the second half "Play next" looked right on the
    /// queue page and the following track came from somewhere else.
    pub fn play_next_song(&mut self, song_id: i64) {
        let Some(path) = self.song_path(song_id) else {
            return;
        };
        self.queue.play_next(nari_core::queue::QueueEntry {
            song_id,
            path: path.clone(),
        });
        if self.now_path.is_none() {
            return;
        }
        let placed = {
            let Some(player) = self.player.as_ref() else {
                return;
            };
            player
                .append_to_queue(std::path::Path::new(&path))
                .and_then(|()| {
                    let last = player.playlist_length().saturating_sub(1);
                    let at = player
                        .playlist_position()
                        .map(|position| position + 1)
                        .unwrap_or(last)
                        .min(last);
                    if at < last {
                        player.move_playlist_entry(last, at)?;
                    }
                    Ok(at)
                })
                .ok()
        };
        match placed {
            Some(at) => {
                let at = at.min(self.mpv_order.len());
                self.mpv_order.insert(at, song_id);
            }
            // mpv refused: a reload is the only way back to a known order.
            None => self.apply_queue(),
        }
    }

    /// Hands songs that were just queued to mpv, so the queue page and the
    /// player agree about what comes next. With nothing loaded there is
    /// nothing to extend: the next play loads the list itself.
    pub fn extend_mpv_queue(&mut self, entries: &[nari_core::queue::QueueEntry]) {
        if self.now_path.is_none() || entries.is_empty() {
            return;
        }
        let sent = match self.player.as_ref() {
            Some(player) => entries.iter().all(|entry| {
                player
                    .append_to_queue(std::path::Path::new(&entry.path))
                    .is_ok()
            }),
            None => false,
        };
        if sent {
            self.mpv_order
                .extend(entries.iter().map(|entry| entry.song_id));
        } else {
            // mpv refused the append (its playlist drifted); a reload is the
            // only way back to a known state.
            self.apply_queue();
        }
    }

    /// Drops a song from the queue, so a deleted file cannot be played from
    /// it. `Queue::remove` keeps the playhead on the same song.
    pub fn forget_in_queue(&mut self, song_id: i64) {
        let mut index = 0;
        while index < self.queue.entries().len() {
            if self.queue.entries()[index].song_id == song_id {
                self.queue.remove(index);
            } else {
                index += 1;
            }
        }
        if self.queue.entries().is_empty() {
            if let Some(player) = self.player.as_ref() {
                let _ = player.stop();
            }
            self.mpv_order.clear();
            self.playing = false;
            self.now_path = None;
            return;
        }
        self.apply_queue();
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
        self.mpv_order = vec![song.id];
        let _ = player.play_index(0);
        let _ = player.pause();
        self.resume_target = Some(position);
        self.resume_tries = 0;
        self.position = position;
        self.now_path = Some(song.path.clone());
        self.duration = song.duration_secs;
        // The restored track owns the palette from the first frame, not the
        // cover `pick_accent` happened to like at startup.
        self.refresh_accent();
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
            self.playing = false;
        }
        match nari_core::trash::move_to_recycle_bin(std::path::Path::new(&path)) {
            Ok(()) => {
                self.write(|db| queries::delete_song(db, song_id), "remove the song");
                self.library.songs.retain(|song| song.id != song_id);
                self.forget_in_queue(song_id);
                self.toast("Moved to the Recycle Bin");
            }
            Err(error) => {
                log::warn!("recycle {path}: {error}");
                self.toast("Could not move the file to the Recycle Bin");
            }
        }
    }
}
