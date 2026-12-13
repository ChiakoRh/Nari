// SPDX-License-Identifier: GPL-3.0-or-later

//! Lyrics: loading, the editor and the timing nudges.

use super::*;

impl State {
    /// Loads lyrics for the track on screen, once per track. Called after the
    /// status sync, because the demo pipeline points the bar at its song later
    /// in the frame.
    pub fn refresh_lyrics(&mut self) {
        if self.page != Page::Lyrics && self.page != Page::Fullscreen {
            return;
        }
        let current = self.now_playing().map(|song| {
            (
                song.id,
                song.path.clone(),
                song.title.clone(),
                song.artists.first().cloned(),
                song.album.clone(),
                song.duration_secs,
            )
        });
        if let Some((id, path, title, artist, album, duration)) = current {
            if self.lyrics_for != Some(id) {
                self.lyrics_for = Some(id);
                self.clear_lyrics_alt();
                // The sidecar is on disk, so it is read here; the network
                // fallback would block the frame for a whole request.
                self.lyrics = nari_core::lyrics::local_lyrics(std::path::Path::new(&path));
                self.lyrics_log.clear();
                if self.lyrics.is_none() {
                    self.lyrics_rx = Some(crate::state::Job::spawn(move || {
                        let (lyrics, log) = nari_core::lyrics::lyrics_for_logged(
                            std::path::Path::new(&path),
                            &title,
                            artist.as_deref().unwrap_or(""),
                            album.as_deref(),
                            duration,
                        );
                        (id, lyrics, log)
                    }));
                }
            }
        }
    }

    /// Runs the translator over the current lines on its own thread and keeps
    /// the answer aligned with them. One request per line is the only shape the
    /// service keeps trustworthy, so a long song is slow but never scrambled.
    pub fn request_lyrics_alt(&mut self, translit: bool) {
        let Some(lyrics) = &self.lyrics else {
            self.toast("There are no lines to translate");
            return;
        };
        let lines: Vec<String> = lyrics.lines.iter().map(|line| line.text.clone()).collect();
        if lines.is_empty() {
            return;
        }
        let target = self.lyrics_target.clone();
        let label = if translit {
            "Romanized".to_string()
        } else {
            nari_core::lyrics::TRANSLATE_TARGETS
                .iter()
                .find(|(_, code)| *code == target)
                .map(|(name, _)| (*name).to_string())
                .unwrap_or_else(|| target.clone())
        };
        self.toast(if translit {
            "Romanizing the lines…".to_string()
        } else {
            format!("Translating into {label}…")
        });
        self.lyrics_alt_rx = Some(Job::spawn(move || {
            let result = nari_core::lyrics::translate_lines(&lines, &target, translit);
            (label, result)
        }));
    }

    /// Drops the aid line, so the page goes back to the plain lyrics.
    pub fn clear_lyrics_alt(&mut self) {
        self.lyrics_alt = None;
        self.lyrics_alt_label = None;
    }

    /// Moves the line under the playhead by `delta_ms`. The list is re-sorted
    /// afterwards, because a stamp can land before the previous line.
    pub fn nudge_lyric_line(&mut self, delta_ms: i64) {
        let Some(lyrics) = &mut self.lyrics else {
            return;
        };
        let position_ms = (self.position * 1000.0) as i64;
        let Some(index) = lyrics
            .active_index(position_ms)
            .or(if lyrics.lines.is_empty() {
                None
            } else {
                Some(0)
            })
        else {
            return;
        };
        if let Some(line) = lyrics.lines.get_mut(index) {
            line.time_ms = (line.time_ms + delta_ms).max(0);
            lyrics.synced = true;
            lyrics.lines.sort_by_key(|line| line.time_ms);
            self.lyrics_anchor = None;
            self.lyrics_dirty = true;
        }
    }

    /// Sets the line under the playhead to the current position.
    pub fn stamp_lyric_line(&mut self) {
        let Some(lyrics) = &self.lyrics else {
            return;
        };
        let position_ms = (self.position * 1000.0) as i64;
        match lyrics.active_index(position_ms) {
            Some(index) => {
                if let Some(line) = lyrics.lines.get(index) {
                    let delta = position_ms - line.time_ms;
                    self.nudge_lyric_line(delta);
                }
            }
            // Before the first line nothing is active, so the first line takes
            // the stamp instead of the edit going nowhere.
            None if !lyrics.lines.is_empty() => {
                let delta = position_ms - lyrics.lines[0].time_ms;
                self.nudge_lyric_line(delta);
            }
            None => {}
        }
    }

    /// Writes the current times beside the audio and re-reads them.
    pub fn save_lyric_timing(&mut self) {
        let Some(song) = self.now_playing().cloned() else {
            return;
        };
        let Some(text) = self.lyrics.as_ref().and_then(nari_core::lyrics::to_lrc) else {
            self.toast("There is nothing timed to save");
            return;
        };
        match nari_core::lyrics::save_lrc(std::path::Path::new(&song.path), &text) {
            Ok(()) => {
                self.lyrics = nari_core::lyrics::local_lyrics(std::path::Path::new(&song.path));
                self.lyrics_anchor = None;
                self.lyrics_dirty = false;
                self.toast("Timing saved");
            }
            Err(error) => self.toast(format!("Could not save the timing: {error}")),
        }
    }

    /// Opens the lyrics text for editing. The buffer starts from what is on
    /// screen, so a fetched copy can be corrected and saved as a local file.
    pub fn begin_lyrics_edit(&mut self) {
        let Some(song_id) = self.now_playing().map(|song| song.id) else {
            return;
        };
        let text = self
            .lyrics
            .as_ref()
            .and_then(nari_core::lyrics::to_lrc)
            .unwrap_or_default();
        self.lyrics_edit = Some(ryuko::TextBuffer::with_capacity(&text, 64 * 1024));
        self.lyrics_edit_for = Some(song_id);
    }

    /// Writes the edited text beside the audio file and reads it back, so the
    /// page shows exactly what was saved.
    pub fn save_lyrics_edit(&mut self) {
        let Some(song_id) = self.lyrics_edit_for else {
            return;
        };
        let Some(song) = self.library.song(song_id).cloned() else {
            self.cancel_lyrics_edit();
            return;
        };
        let Some(buffer) = &self.lyrics_edit else {
            return;
        };
        let text = buffer.as_str().to_string();
        match nari_core::lyrics::save_lrc(std::path::Path::new(&song.path), &text) {
            Ok(()) => {
                self.lyrics = nari_core::lyrics::local_lyrics(std::path::Path::new(&song.path));
                self.lyrics_anchor = None;
                self.cancel_lyrics_edit();
                self.toast("Lyrics saved");
            }
            Err(error) => self.toast(format!("Could not save the lyrics: {error}")),
        }
    }

    pub fn cancel_lyrics_edit(&mut self) {
        self.lyrics_edit = None;
        self.lyrics_edit_for = None;
    }
}
