// SPDX-License-Identifier: GPL-3.0-or-later

//! Types shared between the Nari core and the interface.

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Song {
    pub id: i64,
    pub path: String,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub album_artists: Vec<String>,
    pub cover_path: Option<String>,
    pub accent: Option<String>,
    /// The six cover swatches, comma separated: Vibrant, LightVibrant,
    /// DarkVibrant, Muted, LightMuted, DarkMuted.
    pub palette: Option<String>,
    /// Median luma, neutral share and per-slot coverage for `palette`, encoded
    /// by `nari_core::palette::encode_meta`.
    pub palette_meta: Option<String>,
    pub genres: Vec<String>,
    pub duration_secs: f64,
    pub track_number: Option<i64>,
    pub disk_number: Option<i64>,
    pub year: Option<i64>,
    pub is_favorite: bool,
    pub is_blacklisted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artist {
    pub id: i64,
    pub name: String,
    pub is_favorite: bool,
    pub image_path: Option<String>,
    pub song_count: i64,
    pub album_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Album {
    pub id: i64,
    pub title: String,
    pub year: Option<i64>,
    pub artist_names: Vec<String>,
    pub cover_path: Option<String>,
    pub song_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Genre {
    pub id: i64,
    pub name: String,
    pub song_count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    pub id: i64,
    pub path: String,
    pub song_count: i64,
    pub is_blacklisted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub song_count: i64,
    pub cover_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DayPlays {
    /// Local date, `YYYY-MM-DD`.
    pub date: String,
    pub plays: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListeningTotals {
    pub plays: i64,
    pub songs: i64,
    pub artists: i64,
    pub albums: i64,
    pub seconds_listened: i64,
    pub favorites: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopEntry<T> {
    pub item: T,
    pub plays: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScanProgress {
    pub folder: String,
    pub current: u64,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScanSummary {
    pub added: u64,
    pub updated: u64,
    pub unchanged: u64,
    pub removed: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PlayerState {
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaybackStatus {
    pub path: Option<String>,
    pub state: PlayerState,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub volume: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CoreEvent {
    ScanStarted { total: u64 },
    ScanProgress(ScanProgress),
    ScanFinished(ScanSummary),
    PlaybackChanged(PlaybackStatus),
    Error(String),
}
