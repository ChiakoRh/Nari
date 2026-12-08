// SPDX-License-Identifier: GPL-3.0-or-later

//! Lyrics: the `.lrc` sidecar next to the audio file, and LRCLIB as the keyless
//! network fallback.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::http;
use crate::Result;

#[derive(Debug, Clone, PartialEq)]
pub struct LyricLine {
    /// Start of the line in milliseconds, so sub-second offsets survive.
    pub time_ms: i64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lyrics {
    pub lines: Vec<LyricLine>,
    pub synced: bool,
    pub source: String,
}

impl Lyrics {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Index of the line that should be highlighted at `position_ms`.
    pub fn active_index(&self, position_ms: i64) -> Option<usize> {
        if !self.synced {
            return None;
        }
        let mut active = None;
        for (index, line) in self.lines.iter().enumerate() {
            if line.time_ms <= position_ms {
                active = Some(index);
            } else {
                break;
            }
        }
        active
    }
}

fn parse_timestamp(raw: &str) -> Option<i64> {
    let (minutes, rest) = raw.split_once(':')?;
    let minutes: i64 = minutes.trim().parse().ok()?;
    let (seconds, fraction) = match rest.split_once('.') {
        Some((seconds, fraction)) => (seconds, fraction),
        None => (rest, ""),
    };
    let seconds: i64 = seconds.trim().parse().ok()?;
    let millis = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<i64>().ok()? * 100,
        2 => fraction.parse::<i64>().ok()? * 10,
        _ => fraction.get(0..3)?.parse::<i64>().ok()?,
    };
    Some(minutes * 60_000 + seconds * 1000 + millis)
}

/// Reads both synced (`[00:12.34]text`) and plain LRC files. A file with no
/// timestamps still loads, as unsynced lyrics.
pub fn parse_lrc(text: &str, source: &str) -> Lyrics {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }

        let mut remainder = trimmed;
        let mut times = Vec::new();
        while let Some(rest) = remainder.strip_prefix('[') {
            let Some((stamp, after)) = rest.split_once(']') else {
                break;
            };
            // Skip ID tags such as `[ar:Ado]`; only `[mm:ss.xx]` is timing.
            match parse_timestamp(stamp) {
                Some(time) => {
                    times.push(time);
                    remainder = after;
                }
                None => {
                    remainder = "";
                    break;
                }
            }
        }

        let text = remainder.trim().to_string();
        if times.is_empty() {
            if text.is_empty() {
                continue;
            }
            lines.push(LyricLine { time_ms: -1, text });
        } else {
            for time in times {
                lines.push(LyricLine {
                    time_ms: time,
                    text: text.clone(),
                });
            }
        }
    }

    let synced = lines.iter().any(|line| line.time_ms >= 0);
    if synced {
        lines.sort_by_key(|line| line.time_ms);
    }

    Lyrics {
        lines,
        synced,
        source: source.to_string(),
    }
}

pub fn lrc_path_for(audio: &Path) -> PathBuf {
    audio.with_extension("lrc")
}

pub fn local_lyrics(audio: &Path) -> Option<Lyrics> {
    let path = lrc_path_for(audio);
    let text = std::fs::read_to_string(path).ok()?;
    let lyrics = parse_lrc(&text, "file");
    (!lyrics.is_empty()).then_some(lyrics)
}

pub fn save_lrc(audio: &Path, text: &str) -> Result<()> {
    std::fs::write(lrc_path_for(audio), text)?;
    Ok(())
}

#[derive(Debug, Deserialize)]
struct LrclibHit {
    #[serde(default)]
    synced_lyrics: Option<String>,
    #[serde(default)]
    plain_lyrics: Option<String>,
}

/// LRCLIB wants the exact duration for a precise hit, but a wrong duration only
/// costs the match, not the request.
pub fn fetch_lyrics(
    client: &reqwest::blocking::Client,
    title: &str,
    artist: &str,
    album: Option<&str>,
    duration_secs: f64,
) -> Option<Lyrics> {
    let duration = if duration_secs > 0.0 {
        (duration_secs.round() as i64).to_string()
    } else {
        "0".to_string()
    };
    let mut query = vec![
        ("track_name", title),
        ("artist_name", artist),
        ("duration", duration.as_str()),
    ];
    if let Some(album) = album {
        query.push(("album_name", album));
    }

    let response = client
        .get("https://lrclib.net/api/get")
        .header("User-Agent", "Nari/0.1 (https://github.com/ChiakoRh/Nari)")
        .query(&query)
        .send()
        .ok()?
        .error_for_status()
        .ok()?;
    let hit: LrclibHit = response.json().ok()?;

    if let Some(text) = hit.synced_lyrics {
        let lyrics = parse_lrc(&text, "lrclib");
        if !lyrics.is_empty() {
            return Some(lyrics);
        }
    }
    if let Some(text) = hit.plain_lyrics {
        let lyrics = parse_lrc(&text, "lrclib");
        if !lyrics.is_empty() {
            return Some(lyrics);
        }
    }
    None
}

/// Sidecar first, network second. The result is written next to the audio file
/// so the next launch needs no request.
pub fn lyrics_for(
    audio: &Path,
    title: &str,
    artist: &str,
    album: Option<&str>,
    duration_secs: f64,
) -> Option<Lyrics> {
    if let Some(lyrics) = local_lyrics(audio) {
        return Some(lyrics);
    }

    let client = http::client().ok()?;
    let lyrics = fetch_lyrics(&client, title, artist, album, duration_secs)?;

    // Only the sidecar is written; a network miss stays uncached so a later
    // launch can retry.
    if lyrics.synced {
        if let Some(text) = to_lrc(&lyrics) {
            let _ = save_lrc(audio, &text);
        }
    }
    Some(lyrics)
}

pub fn to_lrc(lyrics: &Lyrics) -> Option<String> {
    if !lyrics.synced {
        return None;
    }
    let mut out = String::new();
    for line in &lyrics.lines {
        let minutes = line.time_ms / 60_000;
        let seconds = (line.time_ms % 60_000) / 1000;
        let centis = (line.time_ms % 1000) / 10;
        out.push_str(&format!(
            "[{minutes:02}:{seconds:02}.{centis:02}]{}\n",
            line.text
        ));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_parse_to_millis() {
        assert_eq!(parse_timestamp("01:02.34"), Some(62_340));
        assert_eq!(parse_timestamp("00:05"), Some(5_000));
        assert_eq!(parse_timestamp("ar:Ado"), None);
    }

    #[test]
    fn multiple_timestamps_duplicate_the_line() {
        let lyrics = parse_lrc("[00:01.00][00:03.00]la la\n[00:02.00]la", "test");
        assert!(lyrics.synced);
        assert_eq!(lyrics.lines.len(), 3);
        assert_eq!(lyrics.active_index(2_000), Some(1));
        assert_eq!(lyrics.active_index(9_000), Some(2));
    }

    #[test]
    fn plain_text_is_unsynced() {
        let lyrics = parse_lrc("first\nsecond", "test");
        assert!(!lyrics.synced);
        assert_eq!(lyrics.lines.len(), 2);
        assert_eq!(lyrics.active_index(10_000), None);
    }

    #[test]
    fn round_trip_keeps_the_timing() {
        let lyrics = parse_lrc("[00:12.50]hello", "test");
        let text = to_lrc(&lyrics).unwrap();
        assert_eq!(parse_lrc(&text, "test").lines[0].time_ms, 12_500);
    }
}
