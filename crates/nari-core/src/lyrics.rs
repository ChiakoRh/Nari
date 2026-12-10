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

/// Target languages for the translate button, in the order they are listed.
pub const TRANSLATE_TARGETS: &[(&str, &str)] = &[
    ("English", "en"),
    ("Persian", "fa"),
    ("Japanese", "ja"),
    ("Korean", "ko"),
    ("Chinese", "zh-CN"),
    ("Spanish", "es"),
    ("French", "fr"),
    ("German", "de"),
    ("Portuguese", "pt"),
    ("Russian", "ru"),
    ("Turkish", "tr"),
    ("Arabic", "ar"),
];

const GTX: &str = "https://translate.googleapis.com/translate_a/single";

/// Joins the sentence pairs of a `dt=t` answer. Google splits one line into as
/// many sentences as it likes, so they are glued back together.
fn parse_translation(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let mut out = String::new();
    for sentence in value.get(0)?.as_array()? {
        if let Some(text) = sentence.get(0).and_then(|part| part.as_str()) {
            out.push_str(text);
        }
    }
    let out = out.trim().to_string();
    (!out.is_empty()).then_some(out)
}

/// A `dt=rm` answer carries the romanization in the fourth slot of each entry;
/// the rest are nulls.
fn parse_transliteration(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let mut parts: Vec<&str> = Vec::new();
    for entry in value.get(0)?.as_array()? {
        if let Some(text) = entry.get(3).and_then(|part| part.as_str()) {
            if !text.trim().is_empty() {
                parts.push(text.trim());
            }
        }
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

fn gtx_line(
    client: &reqwest::blocking::Client,
    text: &str,
    target: &str,
    translit: bool,
) -> Result<String> {
    let response = client
        .get(GTX)
        .query(&[
            ("client", "gtx"),
            ("sl", "auto"),
            ("tl", target),
            ("dt", if translit { "rm" } else { "t" }),
            ("q", text),
        ])
        .send()?
        .error_for_status()?;
    let body = response.text()?;
    let parsed = if translit {
        parse_transliteration(&body)
    } else {
        parse_translation(&body)
    };
    parsed.ok_or_else(|| crate::NariError::Other("the translator sent nothing back".into()))
}

/// Runs one translator request per line and returns the replacements in order.
/// The lyric lines never change: this is a reading aid, not an edit.
pub fn translate_lines(lines: &[String], target: &str, translit: bool) -> Result<Vec<String>> {
    let client = http::client()?;
    let mut out = Vec::with_capacity(lines.len());
    let mut done = 0usize;
    for line in lines {
        if line.trim().is_empty() {
            out.push(String::new());
            continue;
        }
        // A single rejected line keeps its original text; a run where nothing
        // comes back is a real failure and has to reach the user.
        match gtx_line(&client, line, target, translit) {
            Ok(text) => {
                done += 1;
                out.push(text);
            }
            Err(_) => out.push(line.clone()),
        }
    }
    if done == 0 && !lines.is_empty() {
        return Err(crate::NariError::Other("the translator refused".into()));
    }
    Ok(out)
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
    fn a_translation_answer_is_glued_back_together() {
        // Slot one of each entry is the source text, not another sentence.
        let body = r#"[[["I'm running wild ","暴走中"],["because I want to be loved","愛されたい"]],null,"ja"]"#;
        assert_eq!(
            parse_translation(body).as_deref(),
            Some("I'm running wild because I want to be loved")
        );
        assert_eq!(parse_translation("not json"), None);
    }

    #[test]
    fn a_romanization_answer_reads_the_fourth_slot() {
        let body = r#"[[[null,null,null,"Aisaretai kara boso-chu"]],null,"ja"]"#;
        assert_eq!(
            parse_transliteration(body).as_deref(),
            Some("Aisaretai kara boso-chu")
        );
        assert_eq!(parse_transliteration("{}"), None);
    }
    #[test]
    fn round_trip_keeps_the_timing() {
        let lyrics = parse_lrc("[00:12.50]hello", "test");
        let text = to_lrc(&lyrics).unwrap();
        assert_eq!(parse_lrc(&text, "test").lines[0].time_ms, 12_500);
    }
}
