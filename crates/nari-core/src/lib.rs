// SPDX-License-Identifier: GPL-3.0-or-later

//! Library scanning, the metadata database and the playback engine.

pub mod artist_info;
pub mod artwork;
pub mod associate;
pub mod autostart;
pub mod backup;
pub mod db;
pub mod http;
pub mod lastfm;
pub mod library;
pub mod lyrics;
pub mod metadata;
pub mod nora_import;
pub mod palette;
pub mod paths;
pub mod player;
pub mod queries;
pub mod queue;
pub mod scan;
pub mod settings;
pub mod smart;
pub mod stats;
pub mod tags;
pub mod trash;
pub mod update;
pub mod watch;

pub use db::Database;
pub use http::{client as http_client, resolve_proxy};
pub use nari_ipc as ipc;

pub const APP_NAME: &str = "Nari";

pub const DEFAULT_MUSIC_EXTENSIONS: &[&str] = &[
    "mp3", "mp2", "flac", "m4a", "m4r", "aac", "ogg", "oga", "opus", "wav", "wma", "aiff", "aif",
    "alac", "ape", "wv", "mka", "mpc", "tta", "dsf", "dff", "ac3", "dts",
];

#[derive(Debug, thiserror::Error)]
pub enum NariError {
    #[error("database: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("tag: {0}")]
    Tag(#[from] lofty::error::LoftyError),
    #[error("walk: {0}")]
    Walk(#[from] walkdir::Error),
    #[error("mpv: {0}")]
    Mpv(#[from] libmpv2::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("http: {0}")]
    Http(#[from] reqwest::Error),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, NariError>;
