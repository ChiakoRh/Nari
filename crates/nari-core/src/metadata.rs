// SPDX-License-Identifier: GPL-3.0-or-later

//! Online metadata lookup through the iTunes Search API, which needs no key
//! and answers plain JSON. The result is offered as candidates; nothing is
//! written here.

use serde::Deserialize;

use crate::Result;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidate {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub year: Option<i64>,
    pub track_number: Option<i64>,
    pub genre: String,
    pub cover_url: Option<String>,
}

impl Candidate {
    /// "Title — Artist — Album (1999)", the one line the picker shows.
    pub fn label(&self) -> String {
        let mut parts = vec![self.title.clone()];
        if !self.artist.is_empty() {
            parts.push(self.artist.clone());
        }
        if !self.album.is_empty() {
            parts.push(self.album.clone());
        }
        let mut line = parts.join(" — ");
        if let Some(year) = self.year {
            line.push_str(&format!(" ({year})"));
        }
        line
    }
}

#[derive(Deserialize)]
struct Response {
    #[serde(default)]
    results: Vec<Hit>,
}

#[derive(Deserialize)]
struct Hit {
    #[serde(default, rename = "trackName")]
    track_name: String,
    #[serde(default, rename = "artistName")]
    artist_name: String,
    #[serde(default, rename = "collectionName")]
    collection_name: String,
    #[serde(default, rename = "trackNumber")]
    track_number: Option<i64>,
    #[serde(default, rename = "primaryGenreName")]
    genre: String,
    #[serde(default, rename = "artworkUrl100")]
    artwork_url100: Option<String>,
    /// ISO-8601, "2019-04-26T07:00:00Z"; only the year is wanted.
    #[serde(default, rename = "releaseDate")]
    release_date: String,
}

impl From<Hit> for Candidate {
    fn from(hit: Hit) -> Self {
        Candidate {
            title: hit.track_name,
            artist: hit.artist_name,
            album: hit.collection_name,
            year: hit.release_date.get(..4).and_then(|year| year.parse().ok()),
            track_number: hit.track_number,
            genre: hit.genre,
            cover_url: hit.artwork_url100,
        }
    }
}

/// Turns the API payload into candidates, dropping hits without a title.
pub fn parse(text: &str) -> Vec<Candidate> {
    let Ok(response) = serde_json::from_str::<Response>(text) else {
        return Vec::new();
    };
    response
        .results
        .into_iter()
        .map(Candidate::from)
        .filter(|candidate| !candidate.title.is_empty())
        .collect()
}

pub fn search(title: &str, artist: &str, limit: usize) -> Result<Vec<Candidate>> {
    let term = format!("{title} {artist}").trim().to_string();
    if term.is_empty() {
        return Ok(Vec::new());
    }
    let response = crate::http::client()?
        .get("https://itunes.apple.com/search")
        .query(&[
            ("term", term.as_str()),
            ("entity", "song"),
            ("limit", &limit.to_string()),
        ])
        .send()?;
    if !response.status().is_success() {
        return Ok(Vec::new());
    }
    Ok(parse(&response.text()?))
}

/// The 100 px artwork URL holds its size in the path; asking for a bigger
/// square gets a usable cover without a second lookup.
pub fn larger_cover(url: &str) -> String {
    url.replace("100x100bb", "600x600bb")
}

pub fn download(url: &str) -> Result<Vec<u8>> {
    let response = crate::http::client()?.get(url).send()?;
    if !response.status().is_success() {
        return Err(crate::NariError::Other(format!(
            "cover download failed: {}",
            response.status()
        )));
    }
    Ok(response.bytes()?.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_line_names_title_artist_album_and_year() {
        let candidate = Candidate {
            title: "Asterisk".to_string(),
            artist: "Orange Range".to_string(),
            album: "musiQ".to_string(),
            year: Some(2004),
            ..Candidate::default()
        };
        assert_eq!(candidate.label(), "Asterisk — Orange Range — musiQ (2004)");
    }

    #[test]
    fn parsing_keeps_what_the_payload_has_and_drops_empty_titles() {
        let payload = r#"{"resultCount":2,"results":[
            {"trackName":"Asterisk","artistName":"ORANGE RANGE","collectionName":"musiQ",
             "trackNumber":4,"primaryGenreName":"J-Pop",
             "artworkUrl100":"https://is1.mzstatic.com/x/100x100bb.jpg",
             "releaseDate":"2004-11-25T08:00:00Z"},
            {"trackName":"","artistName":"Nobody","collectionName":"Nothing"}
        ]}"#;
        let candidates = parse(payload);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].title, "Asterisk");
        assert_eq!(candidates[0].year, Some(2004));
        assert_eq!(candidates[0].track_number, Some(4));
        assert_eq!(
            larger_cover(candidates[0].cover_url.as_deref().unwrap()),
            "https://is1.mzstatic.com/x/600x600bb.jpg"
        );
    }

    #[test]
    fn a_broken_payload_is_an_empty_list_not_a_panic() {
        assert!(parse("<html>").is_empty());
    }
}
