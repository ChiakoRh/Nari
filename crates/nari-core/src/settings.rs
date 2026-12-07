// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::BTreeMap;

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::{Database, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Theme {
    Dark,
    Light,
    #[default]
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EqualizerSettings {
    pub enabled: bool,
    pub bands: [f32; 10],
    pub preset: String,
}

impl Default for EqualizerSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            bands: [0.0; 10],
            preset: "flat".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub accent: Option<String>,
    pub corner_style: String,
    pub font_scale: f32,
    pub row_density: String,
    pub reduce_motion: String,
    pub animation_speed: String,
    pub sidebar_entries: Vec<String>,
    pub window_controls: bool,
    pub controls_side: String,
    pub player_bar_layout: String,
    pub player_bar_island: String,
    pub center_player_bar: bool,
    pub now_playing_background: String,
    pub visualizer: String,
    pub now_playing_hide_controls: String,
    pub use_os_fullscreen: bool,
    pub volume: f64,
    pub muted: bool,
    pub playback_rate: f64,
    pub repeat: RepeatMode,
    pub shuffle: bool,
    pub default_page: String,
    pub seek_interval_secs: f32,
    pub show_remaining_time: bool,
    pub show_track_number_as_index: bool,
    pub similarity_search: bool,
    pub auto_launch: bool,
    pub hide_on_close: bool,
    pub tray_single_click: bool,
    pub reduced_motion: bool,
    pub disable_animations_on_battery: bool,
    pub prevent_screen_sleep: bool,
    pub save_lyrics_mode: String,
    pub prioritize_word_synced: bool,
    pub lyrics_sources: Vec<String>,
    pub lyrics_servers: BTreeMap<String, String>,
    pub custom_lrc_folder: Option<String>,
    pub lastfm_enabled: bool,
    pub lastfm_scrobble: bool,
    pub lastfm_favorites: bool,
    pub lastfm_now_playing: bool,
    pub discord_rpc: bool,
    pub verbose_logs: bool,
    pub manual_proxy: Option<String>,
    pub keyboard_shortcuts: BTreeMap<String, String>,
    pub equalizer: EqualizerSettings,
    pub columns: BTreeMap<String, Vec<String>>,
    pub hidden_sidebar_sections: Vec<String>,
    pub per_view_sort: BTreeMap<String, String>,
    pub window_bounds: BTreeMap<String, String>,
    pub recent_searches: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        let mut keyboard_shortcuts = BTreeMap::new();
        for (action, key) in [
            ("play_pause", "Space"),
            ("mute", "Ctrl+M"),
            ("next", "Ctrl+Right"),
            ("previous", "Ctrl+Left"),
            ("forward_10s", "Shift+Right"),
            ("back_10s", "Shift+Left"),
            ("volume_up", "Ctrl+Up"),
            ("volume_down", "Ctrl+Down"),
            ("shuffle", "Ctrl+S"),
            ("repeat", "Ctrl+T"),
            ("favorite", "Ctrl+H"),
            ("lyrics", "Ctrl+L"),
            ("queue", "Ctrl+Q"),
            ("search", "Ctrl+F"),
            ("mini_player", "Ctrl+N"),
            ("theme", "Ctrl+Y"),
        ] {
            keyboard_shortcuts.insert(action.to_string(), key.to_string());
        }

        Self {
            theme: Theme::System,
            accent: None,
            corner_style: "Subtle".to_string(),
            font_scale: 1.0,
            row_density: "Regular".to_string(),
            reduce_motion: "System".to_string(),
            animation_speed: "Standard".to_string(),
            sidebar_entries: vec![
                "Home".to_string(),
                "Search".to_string(),
                "Recents".to_string(),
                "Songs".to_string(),
                "Albums".to_string(),
                "Artists".to_string(),
                "Playlists".to_string(),
            ],
            window_controls: true,
            controls_side: "Right".to_string(),
            player_bar_layout: "Classic".to_string(),
            player_bar_island: "Off".to_string(),
            center_player_bar: false,
            now_playing_background: "Ambient".to_string(),
            visualizer: "Off".to_string(),
            now_playing_hide_controls: "Automatic".to_string(),
            use_os_fullscreen: false,
            volume: 50.0,
            muted: false,
            playback_rate: 1.0,
            repeat: RepeatMode::Off,
            shuffle: false,
            default_page: "Home".to_string(),
            seek_interval_secs: 5.0,
            show_remaining_time: false,
            show_track_number_as_index: true,
            similarity_search: true,
            auto_launch: false,
            hide_on_close: false,
            tray_single_click: false,
            reduced_motion: false,
            disable_animations_on_battery: false,
            prevent_screen_sleep: true,
            save_lyrics_mode: "NONE".to_string(),
            prioritize_word_synced: true,
            lyrics_sources: vec![
                "local_files".to_string(),
                "subsonic".to_string(),
                "jellyfin".to_string(),
                "plex".to_string(),
                "spotify".to_string(),
                "youtube_music".to_string(),
                "lrc_red".to_string(),
                "lrclib".to_string(),
            ],
            lyrics_servers: BTreeMap::new(),
            custom_lrc_folder: None,
            lastfm_enabled: false,
            lastfm_scrobble: false,
            lastfm_favorites: false,
            lastfm_now_playing: false,
            discord_rpc: false,
            verbose_logs: false,
            manual_proxy: None,
            keyboard_shortcuts,
            equalizer: EqualizerSettings::default(),
            columns: BTreeMap::new(),
            hidden_sidebar_sections: Vec::new(),
            per_view_sort: BTreeMap::new(),
            window_bounds: BTreeMap::new(),
            recent_searches: Vec::new(),
        }
    }
}

impl Settings {
    pub fn load(db: &Database) -> Result<Self> {
        let raw: Option<String> = db
            .conn
            .query_row("SELECT data FROM user_settings WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()?;

        Ok(match raw {
            Some(json) => serde_json::from_str(&json).unwrap_or_default(),
            None => Self::default(),
        })
    }

    pub fn save(&self, db: &Database) -> Result<()> {
        let json = serde_json::to_string(self)?;
        db.conn.execute(
            "INSERT INTO user_settings (id, data) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET data = excluded.data",
            params![json],
        )?;
        Ok(())
    }

    pub fn add_recent_search(&mut self, query: &str) {
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        self.recent_searches.retain(|item| item != query);
        self.recent_searches.insert(0, query.to_string());
        self.recent_searches.truncate(10);
    }
}

use rusqlite::OptionalExtension;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip_through_json() {
        let original = Settings::default();
        let json = serde_json::to_string(&original).unwrap();
        let restored: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(original, restored);
    }

    #[test]
    fn recent_searches_stop_at_ten() {
        let mut settings = Settings::default();
        for index in 0..20 {
            settings.add_recent_search(&format!("query {index}"));
        }
        assert_eq!(settings.recent_searches.len(), 10);
    }

    #[test]
    fn settings_persist_in_database() {
        let dir = std::env::temp_dir().join(format!("nari-settings-{}", std::process::id()));
        let db = Database::open_at(&dir.join("test.db")).unwrap();
        let settings = Settings {
            theme: Theme::Light,
            ..Settings::default()
        };
        settings.save(&db).unwrap();
        assert_eq!(Settings::load(&db).unwrap().theme, Theme::Light);
    }
}
