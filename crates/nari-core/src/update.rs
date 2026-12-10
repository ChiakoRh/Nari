// SPDX-License-Identifier: GPL-3.0-or-later

//! Asks GitHub for the newest release. The repository is public, so the call
//! needs no token; the rate limit for an unauthenticated client is 60 an hour,
//! which a check per launch cannot reach.

use crate::{http, Result};
use serde::Deserialize;

/// One published release, as far as the About page needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    pub name: String,
    pub notes: String,
    pub url: String,
}

#[derive(Deserialize)]
struct Raw {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
}

const LATEST: &str = "https://api.github.com/repos/ChiakoRh/Nari/releases/latest";

/// The newest release, if it is newer than `current`. A repository without a
/// published release answers 404, which is not an error: there is simply
/// nothing to offer.
pub fn check(current: &str) -> Result<Option<Release>> {
    let client = http::client()?;
    let response = client
        .get(LATEST)
        .header("User-Agent", "Nari")
        .header("Accept", "application/vnd.github+json")
        .send()?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    parse(&response.error_for_status()?.text()?, current)
}

/// Turns GitHub's answer into the one release worth showing, if it is newer.
/// Split out so the shape of the answer can be tested without a network.
fn parse(json: &str, current: &str) -> Result<Option<Release>> {
    let raw: Raw = serde_json::from_str(json)?;
    let version = raw.tag_name.trim_start_matches('v').to_string();
    if !is_newer(&version, current) {
        return Ok(None);
    }
    Ok(Some(Release {
        name: raw.name.unwrap_or_else(|| format!("Nari {version}")),
        notes: raw.body.unwrap_or_default(),
        url: raw
            .html_url
            .unwrap_or_else(|| "https://github.com/ChiakoRh/Nari/releases".to_string()),
        version,
    }))
}

/// Compares dotted versions by their numeric parts. Anything after a dash is a
/// pre-release and is ignored: a release is newer than every pre-release of
/// the same number, which is what the download page expects.
fn is_newer(candidate: &str, current: &str) -> bool {
    let parts = |version: &str| -> Vec<u64> {
        version
            .split(['.', '-', '+'])
            .take(3)
            .map(|part| part.parse().unwrap_or(0))
            .collect()
    };
    let candidate = parts(candidate);
    let current = parts(current);
    for index in 0..3 {
        let left = candidate.get(index).copied().unwrap_or(0);
        let right = current.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_sorts_above_the_version_that_precedes_it() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
    }

    #[test]
    fn a_pre_release_does_not_win_against_its_own_number() {
        assert!(!is_newer("0.2.0-beta.1", "0.2.0"));
        assert!(is_newer("0.2.0", "0.1.9-beta.3"));
    }
    #[test]
    fn a_release_answers_body_is_read_into_the_fields_the_page_shows() {
        let json = r#"{
            "tag_name": "v0.3.0",
            "name": "Nari 0.3.0",
            "body": "- Faster scan\n- Fixed cover art",
            "html_url": "https://github.com/ChiakoRh/Nari/releases/tag/v0.3.0"
        }"#;
        let release = parse(json, "0.1.0").unwrap().expect("a newer release");
        assert_eq!(release.version, "0.3.0");
        assert_eq!(release.name, "Nari 0.3.0");
        assert_eq!(release.notes, "- Faster scan\n- Fixed cover art");
        assert!(parse(json, "0.3.0").unwrap().is_none());
    }
}
