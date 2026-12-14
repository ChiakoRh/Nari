// SPDX-License-Identifier: GPL-3.0-or-later

//! Last.fm scrobbling, kept off the UI thread.
//!
//! The interface only watches the playback clock and decides when a track
//! qualifies. Signing, the queue table and the HTTP posts happen on one worker
//! thread with its own database connection, because a Last.fm round trip on the
//! frame loop would stall the player bar.

use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use nari_core::lastfm::{self, LastFmCredentials};
use nari_core::{settings::Settings, Database};
use nari_ipc::Song;

/// Last.fm counts a track after half of it, or four minutes, whichever comes
/// first; shorter tracks still need half. A zero duration means the tag had
/// none, and then four minutes is the only sane floor. Tracks of 30 seconds or
/// less are never accepted, so they are not sent at all.
fn qualifies(played: f64, duration: f64) -> bool {
    if duration > 0.0 && duration <= 30.0 {
        return false;
    }
    let half = if duration > 0.0 {
        duration * 0.5
    } else {
        240.0
    };
    played >= half.min(240.0)
}

enum Request {
    NowPlaying {
        song: Song,
        key: String,
    },
    Played {
        song: Song,
        started_at: i64,
        key: Option<String>,
    },
    Flush {
        key: String,
    },
}

struct Listening {
    song: Song,
    started_at: i64,
    played: f64,
    last_position: f64,
    /// When `last_position` was read, so a stalled frame can be told from a
    /// seek: the seconds it swallowed were still listened to.
    seen: std::time::Instant,
    announced: bool,
}

pub struct Scrobbler {
    tx: Sender<Request>,
    listening: Option<Listening>,
    last_flush: std::time::Instant,
}

impl Scrobbler {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel::<Request>();
        std::thread::spawn(move || {
            let mut key: Option<String> = None;
            let mut db: Option<Database> = None;
            loop {
                let request = rx.recv_timeout(Duration::from_secs(90));
                match request {
                    Ok(Request::NowPlaying { song, key: k }) => {
                        key = Some(k.clone());
                        if let Some(credentials) = LastFmCredentials::from_settings(Some(&k)) {
                            let _ = lastfm::now_playing(&credentials, &song);
                        }
                    }
                    Ok(Request::Played {
                        song,
                        started_at,
                        key: k,
                    }) => {
                        if db.is_none() {
                            db = Database::open().ok();
                        }
                        if let Some(connection) = db.as_ref() {
                            let _ = lastfm::enqueue(connection, &song, started_at);
                        }
                        if let Some(k) = k {
                            key = Some(k);
                        }
                    }
                    Ok(Request::Flush { key: k }) => key = Some(k),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                // The flush runs after every request so a queued scrobble goes
                // out at once, and on the 90 s timeout so the offline queue
                // drains even when the listener never touches the player.
                let Some(credentials) = key
                    .as_deref()
                    .and_then(|raw| LastFmCredentials::from_settings(Some(raw)))
                else {
                    continue;
                };
                if let Some(connection) = db.as_ref() {
                    let _ = lastfm::flush(connection, &credentials);
                }
            }
        });
        Self {
            tx,
            listening: None,
            last_flush: std::time::Instant::now(),
        }
    }

    /// Unix time the current track started, for the Rich Presence timestamp.
    pub fn started_at(&self) -> Option<i64> {
        self.listening
            .as_ref()
            .map(|listening| listening.started_at)
    }

    /// Called every frame with the player's current file. The library lookup
    /// only runs when the file actually changes, so this costs nothing while a
    /// track plays. `path` is `None` while stopped, which ends the track.
    pub fn observe(
        &mut self,
        path: Option<&str>,
        position: f64,
        playing: bool,
        settings: &Settings,
        lookup: impl FnOnce(&str) -> Option<Song>,
    ) {
        let key = settings
            .lastfm_key
            .as_deref()
            .filter(|raw| !raw.trim().is_empty())
            .map(str::to_string);

        let same = match (&self.listening, path) {
            (Some(listening), Some(path)) => listening.song.path == path,
            (None, None) => true,
            _ => false,
        };

        if !same {
            if let Some(finished) = self.listening.take() {
                if settings.lastfm_enabled
                    && qualifies(finished.played, finished.song.duration_secs)
                {
                    let _ = self.tx.send(Request::Played {
                        song: finished.song,
                        started_at: finished.started_at,
                        key: key.clone(),
                    });
                }
            }
            if let Some(song) = path.and_then(lookup) {
                // A track picked up mid-way (resume, a seek before this
                // observation) started earlier than now; the clock in the
                // Discord presence and the scrobble timestamp both need the
                // real start.
                let back = position.max(0.0).min(86_400.0) as i64;
                self.listening = Some(Listening {
                    song,
                    started_at: nari_core::db::now_secs() - back,
                    played: 0.0,
                    last_position: position,
                    announced: false,
                    seen: std::time::Instant::now(),
                });
            }
        }

        if let Some(listening) = self.listening.as_mut() {
            let elapsed = listening.seen.elapsed().as_secs_f64();
            listening.seen = std::time::Instant::now();
            if playing {
                let delta = position - listening.last_position;
                // A seek backwards, or a jump forward that the wall clock
                // cannot explain, is not listening time. The old fixed three
                // second cut also threw away everything a stalled frame
                // swallowed, and on this machine a stall lasts longer than
                // that.
                if delta > 0.0 && delta <= elapsed + 0.5 {
                    listening.played += delta;
                }
                if !listening.announced && settings.lastfm_enabled && settings.lastfm_now_playing {
                    if let Some(key) = key.clone() {
                        let _ = self.tx.send(Request::NowPlaying {
                            song: listening.song.clone(),
                            key,
                        });
                    }
                    listening.announced = true;
                }
            }
            listening.last_position = position;
        }

        if settings.lastfm_enabled && self.last_flush.elapsed() >= Duration::from_secs(90) {
            self.last_flush = std::time::Instant::now();
            if let Some(key) = key {
                let _ = self.tx.send(Request::Flush { key });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_is_half_the_track_or_four_minutes() {
        assert!(!qualifies(10.0, 200.0));
        assert!(qualifies(100.0, 200.0));
        // Three minutes of a ten minute track is not half and not four minutes.
        assert!(!qualifies(180.0, 600.0));
        assert!(qualifies(240.0, 600.0));
        // A track with no duration only ever qualifies on the four minute mark.
        assert!(!qualifies(200.0, 0.0));
        assert!(qualifies(240.0, 0.0));
    }

    #[test]
    fn a_track_lastfm_will_refuse_is_not_sent() {
        // Last.fm ignores anything of 30 seconds or less, however much of it
        // was heard, so the request is not made.
        assert!(!qualifies(30.0, 30.0));
        assert!(!qualifies(20.0, 20.0));
        assert!(qualifies(20.0, 31.0));
    }
}
