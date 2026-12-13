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
// LRCLIB answers in camelCase (`syncedLyrics`); without this every field came
// back empty and the app always reported "no lyrics found".
#[serde(rename_all = "camelCase")]
struct LrclibHit {
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    synced_lyrics: Option<String>,
    #[serde(default)]
    plain_lyrics: Option<String>,
}

/// Why a lookup ended the way it did. The interface shows these lines when a
/// search finds nothing, so a wrong tag or a blocked request is visible instead
/// of a silent "not found".
fn http_get(
    client: &reqwest::blocking::Client,
    url: &str,
    query: &[(&str, &str)],
    log: &mut Vec<String>,
) -> Option<Vec<LrclibHit>> {
    let response = client
        .get(url)
        .header("User-Agent", "Nari/0.1 (https://github.com/ChiakoRh/Nari)")
        .query(query)
        .send();
    let response = match response {
        Ok(response) => response,
        Err(error) => {
            log.push(format!("request failed: {error}"));
            return None;
        }
    };
    let status = response.status();
    let text = match response.text() {
        Ok(text) => text,
        Err(error) => {
            log.push(format!("{status}: could not read the body: {error}"));
            return None;
        }
    };
    if !status.is_success() {
        // LRCLIB answers 404 for "no such track", which is the usual reason a
        // lookup ends here.
        log.push(format!("{status} from {url}"));
        return None;
    }
    match parse_hits(&text) {
        Some(hits) if !hits.is_empty() => Some(hits),
        Some(_) => {
            log.push(format!("{url}: no results"));
            None
        }
        None => {
            log.push(format!("{url}: the answer was not JSON"));
            None
        }
    }
}

/// The exact lookup returns one object and the search returns an array, so both
/// shapes are read into a list.
fn parse_hits(text: &str) -> Option<Vec<LrclibHit>> {
    if let Ok(list) = serde_json::from_str::<Vec<LrclibHit>>(text) {
        return Some(list);
    }
    serde_json::from_str::<LrclibHit>(text)
        .ok()
        .map(|hit| vec![hit])
}

fn lyrics_from(hit: &LrclibHit, log: &mut Vec<String>) -> Option<Lyrics> {
    for (text, kind) in [
        (hit.synced_lyrics.as_deref(), "synced"),
        (hit.plain_lyrics.as_deref(), "plain"),
    ] {
        let Some(text) = text.filter(|text| !text.trim().is_empty()) else {
            continue;
        };
        let lyrics = parse_lrc(text, "lrclib");
        if !lyrics.is_empty() {
            log.push(format!("{kind} lyrics: {} lines", lyrics.lines.len()));
            return Some(lyrics);
        }
    }
    log.push("the hit carries no lyric text".to_string());
    None
}

/// LRCLIB's exact lookup needs the album name to match as well, and a tag that
/// says "Rendezvous" while the library says "Rendezvous (Single)" is enough for
/// a 404. The lookup therefore walks a ladder: with the album, without it, then
/// a search that keeps the closest duration.
pub fn fetch_lyrics_logged(
    client: &reqwest::blocking::Client,
    title: &str,
    artist: &str,
    album: Option<&str>,
    duration_secs: f64,
    log: &mut Vec<String>,
) -> Option<Lyrics> {
    let duration = if duration_secs > 0.0 {
        (duration_secs.round() as i64).to_string()
    } else {
        "0".to_string()
    };

    let mut attempts: Vec<Vec<(&str, &str)>> = vec![vec![
        ("track_name", title),
        ("artist_name", artist),
        ("duration", duration.as_str()),
    ]];
    if let Some(album) = album.filter(|album| !album.trim().is_empty()) {
        let mut with_album = attempts[0].clone();
        with_album.push(("album_name", album));
        attempts[0] = with_album;
        let mut without = attempts[0].clone();
        without.retain(|(key, _)| *key != "album_name");
        attempts.push(without);
    }

    for query in attempts {
        let with_album = query.iter().any(|(key, _)| *key == "album_name");
        let Some(hits) = http_get(client, "https://lrclib.net/api/get", &query, log) else {
            log.push(if with_album {
                "exact lookup with the album found nothing".to_string()
            } else {
                "exact lookup without the album found nothing".to_string()
            });
            continue;
        };
        for hit in &hits {
            if let Some(lyrics) = lyrics_from(hit, log) {
                return Some(lyrics);
            }
        }
    }

    let search = [("track_name", title), ("artist_name", artist)];
    let hits = http_get(client, "https://lrclib.net/api/search", &search, log)?;
    log.push(format!("search returned {} hits", hits.len()));
    let mut ranked = hits;
    if duration_secs > 0.0 {
        ranked.sort_by(|a, b| {
            let distance = |hit: &LrclibHit| (hit.duration.unwrap_or(0.0) - duration_secs).abs();
            distance(a).total_cmp(&distance(b))
        });
    }
    for hit in &ranked {
        if hit
            .duration
            .is_some_and(|seconds| duration_secs > 0.0 && (seconds - duration_secs).abs() > 5.0)
        {
            continue;
        }
        if let Some(lyrics) = lyrics_from(hit, log) {
            return Some(lyrics);
        }
    }
    None
}

/// Sidecar first, network second. The result is written next to the audio file
/// so the next launch needs no request. The returned lines say what was tried.
pub fn lyrics_for_logged(
    audio: &Path,
    title: &str,
    artist: &str,
    album: Option<&str>,
    duration_secs: f64,
) -> (Option<Lyrics>, Vec<String>) {
    let mut log = Vec::new();
    let sidecar = lrc_path_for(audio);
    match local_lyrics(audio) {
        Some(lyrics) => {
            log.push(format!("sidecar: {} lines", lyrics.lines.len()));
            return (Some(lyrics), log);
        }
        None => log.push(format!("sidecar: none at {}", sidecar.display())),
    }

    let client = match http::client() {
        Ok(client) => client,
        Err(error) => {
            log.push(format!("http client: {error}"));
            return (None, log);
        }
    };
    let lyrics = fetch_lyrics_logged(&client, title, artist, album, duration_secs, &mut log);
    if let Some(lyrics) = &lyrics {
        if lyrics.synced {
            match to_lrc(lyrics).map(|text| save_lrc(audio, &text)) {
                Some(Ok(())) => log.push(format!("saved {}", sidecar.display())),
                Some(Err(error)) => log.push(format!("could not save the sidecar: {error}")),
                None => {}
            }
        }
    }
    (lyrics, log)
}

pub fn lyrics_for(
    audio: &Path,
    title: &str,
    artist: &str,
    album: Option<&str>,
    duration_secs: f64,
) -> Option<Lyrics> {
    lyrics_for_logged(audio, title, artist, album, duration_secs).0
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

/// Google only romanizes when `tl` names the script's own language; with
/// `tl=en` the answer carries no `dt=rm` slot and every line comes back
/// unchanged, which is why Romanize used to do nothing.
fn source_language(lines: &[String]) -> &'static str {
    let sample = lines.iter().find(|line| !line.trim().is_empty());
    let Some(sample) = sample else {
        return "auto";
    };
    let mut kana = false;
    let mut han = false;
    for character in sample.chars() {
        let code = character as u32;
        if (0x3040..=0x30ff).contains(&code) {
            kana = true;
        } else if (0x4e00..=0x9fff).contains(&code) {
            han = true;
        } else if (0xac00..=0xd7af).contains(&code) {
            return "ko";
        } else if (0x0400..=0x04ff).contains(&code) {
            return "ru";
        } else if (0x0600..=0x06ff).contains(&code) {
            return "ar";
        } else if (0x0e00..=0x0e7f).contains(&code) {
            return "th";
        } else if (0x0370..=0x03ff).contains(&code) {
            return "el";
        }
    }
    // Kana makes Japanese certain; Han alone is usually Chinese.
    if kana {
        "ja"
    } else if han {
        "zh-CN"
    } else {
        "auto"
    }
}

/// Runs one translator request per line and returns the replacements in order.
/// The lyric lines never change: this is a reading aid, not an edit.
pub fn translate_lines(lines: &[String], target: &str, translit: bool) -> Result<Vec<String>> {
    let client = http::client()?;
    let mut out = Vec::with_capacity(lines.len());
    let mut done = 0usize;
    let mut failure: Option<String> = None;
    let read_as = if translit {
        source_language(lines)
    } else {
        target
    };
    for line in lines {
        if line.trim().is_empty() {
            out.push(String::new());
            continue;
        }
        // A single rejected line keeps its original text; a run where nothing
        // comes back is a real failure and has to reach the user.
        match gtx_line(&client, line, read_as, translit) {
            Ok(text) => {
                done += 1;
                out.push(text);
            }
            Err(error) => {
                if failure.is_none() {
                    failure = Some(error.to_string());
                }
                out.push(line.clone());
            }
        }
    }
    if done == 0 && !lines.is_empty() {
        // The reason is the whole point: a 429 and an empty answer used to read
        // the same on screen.
        return Err(crate::NariError::Other(
            failure.unwrap_or_else(|| "the translator sent nothing back".into()),
        ));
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

    /// Live check against LRCLIB, so a change to the query ladder is seen
    /// before the app is built. Network, so it is ignored by default:
    /// `cargo test -p nari-core live_lrclib -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_lrclib_lookup() {
        let audio = std::path::Path::new("C:/nari-test/none/akanesasu.flac");
        let (lyrics, log) = lyrics_for_logged(audio, "akanesasu", "ZUTOMAYO", None, 209.0);
        for line in &log {
            println!("{line}");
        }
        let lyrics = lyrics.expect("LRCLIB has this song");
        assert!(!lyrics.lines.is_empty());
    }

    #[test]
    fn the_romanize_language_follows_the_script() {
        let japanese = vec!["届きませんね そのリプライ".to_string()];
        assert_eq!(source_language(&japanese), "ja");
        let chinese = vec!["我爱你".to_string()];
        assert_eq!(source_language(&chinese), "zh-CN");
        let english = vec!["Love me, love me".to_string()];
        assert_eq!(source_language(&english), "auto");
    }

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
