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

impl EqualizerSettings {
    /// Preset names, in the order the settings dropdown shows them.
    pub const PRESETS: &'static [&'static str] = &[
        "flat",
        "acoustic",
        "bass booster",
        "bass reducer",
        "classical",
        "club",
        "dance",
        "deep",
        "electronic",
        "hip-hop",
        "jazz",
        "latin",
        "live",
        "loudness",
        "lounge",
        "metal",
        "piano",
        "pop",
        "reggae",
        "rnb",
        "rock",
        "ska",
        "small speakers",
        "soft",
        "soft rock",
        "spoken word",
        "techno",
        "treble booster",
        "treble reducer",
        "vocal",
    ];

    /// Band gains in dB, 32 Hz to 16 kHz. The curves are Nora's presets, which
    /// in turn are the usual Winamp set; unknown names fall back to flat.
    pub fn preset(name: &str) -> [f32; 10] {
        match name {
            "acoustic" => [4.8, 4.5, 3.5, 0.4, 1.8, 1.6, 3.3, 3.8, 3.3, 1.3],
            "bass booster" => [5.0, 4.0, 3.0, 2.1, 1.1, -0.4, -0.4, -0.4, -0.4, -0.4],
            "bass reducer" => [-6.2, -4.5, -3.8, -3.0, -1.6, -0.4, -0.4, -0.4, -0.4, -0.4],
            "classical" => [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.5, -3.7, -5.3],
            "club" => [0.1, 0.1, 2.3, 3.5, 3.5, 3.5, 2.6, 0.1, 0.1, 0.2],
            "dance" => [6.8, 5.3, 4.0, 2.0, 0.0, 0.0, 0.0, -3.1, -3.1, 0.0],
            "deep" => [4.5, 3.0, 1.3, 0.4, 2.3, 1.8, 1.1, -2.8, -4.0, -5.0],
            "electronic" => [4.0, 3.5, 0.9, -0.6, -2.6, 1.8, 0.4, 0.9, 3.5, 4.3],
            "hip-hop" => [4.5, 3.8, 0.9, 2.3, -1.3, -1.3, 1.1, -1.3, 1.8, 2.3],
            "jazz" => [3.8, 2.3, 0.9, 1.8, -1.8, -1.8, -0.6, 1.1, 2.6, 3.5],
            "latin" => [4.0, 2.3, -0.6, -0.6, -1.8, -1.8, -1.8, -0.4, 2.6, 4.0],
            "live" => [-4.6, -2.9, -0.4, 1.8, 3.1, 3.7, 3.7, 2.6, 1.3, 0.4],
            "loudness" => [5.2, 3.5, -0.6, -0.6, -2.6, -0.4, -1.6, -5.5, 4.5, 0.4],
            "lounge" => [-3.5, -1.8, -1.1, 0.9, 3.5, 1.8, -0.4, -1.8, 1.8, 0.4],
            "metal" => [-0.3, 2.9, 2.7, -0.7, -2.7, -3.1, 0.0, 3.1, 5.7, 2.9],
            "piano" => [2.6, 1.6, -0.6, 2.1, 2.6, 0.6, 3.3, 4.0, 2.3, 3.0],
            "pop" => [-2.4, -0.9, 1.8, 3.5, 4.6, 3.3, 1.5, 0.0, -0.9, -1.1],
            "reggae" => [0.0, 0.0, 0.0, -1.3, -3.7, -0.7, 2.0, 3.3, 1.8, 0.0],
            "rnb" => [2.1, 6.2, 5.5, 1.1, -2.8, -1.8, 2.1, 2.6, 2.3, 3.5],
            "rock" => [5.9, 4.8, 1.5, -1.8, -4.6, -1.1, 2.6, 5.5, 6.6, 7.0],
            "ska" => [-1.8, -3.0, -2.8, -0.4, 2.6, 3.5, 5.5, 6.0, 6.5, 6.0],
            "small speakers" => [4.8, 3.5, 3.0, 1.8, 0.4, -0.6, -1.6, -3.0, -4.0, -4.5],
            "soft" => [3.0, 0.9, -0.9, -1.8, -1.1, 2.8, 5.2, 6.0, 6.5, 7.2],
            "soft rock" => [2.6, 2.6, 1.3, -0.4, -2.8, -3.5, -2.6, -0.4, 1.8, 2.6],
            "spoken word" => [-4.3, -1.1, -0.4, 0.1, 3.0, 4.3, 4.8, 3.8, 1.8, -0.6],
            "techno" => [4.8, 3.5, 0.1, -3.5, -3.0, 0.1, 4.8, 6.0, 6.0, 5.7],
            "treble booster" => [-0.4, -0.4, -0.4, -0.4, -0.4, 0.6, 2.1, 3.3, 3.8, 5.2],
            "treble reducer" => [-0.4, -0.4, -0.4, -0.4, -0.4, -1.6, -3.0, -4.0, -4.8, -5.5],
            "vocal" => [-2.1, -3.3, -3.3, 0.9, 3.3, 3.3, 2.6, 1.0, -0.3, -2.1],
            _ => [0.0; 10],
        }
    }
}

/// Every action the shortcut editor offers: id, label, and the combination a
/// fresh install binds to it. The list lives beside the defaults so the two
/// can never drift.
pub const SHORTCUT_ACTIONS: [(&str, &str, &str); 16] = [
    ("play_pause", "Play or pause", "Space"),
    ("previous", "Previous track", "Ctrl+Left"),
    ("next", "Next track", "Ctrl+Right"),
    ("back_10s", "Seek back", "Shift+Left"),
    ("forward_10s", "Seek forward", "Shift+Right"),
    ("volume_up", "Volume up", "Ctrl+Up"),
    ("volume_down", "Volume down", "Ctrl+Down"),
    ("mute", "Mute", "Ctrl+M"),
    ("shuffle", "Shuffle", "Ctrl+S"),
    ("repeat", "Repeat", "Ctrl+T"),
    ("favorite", "Favorite the current track", "Ctrl+H"),
    ("lyrics", "Lyrics page", "Ctrl+L"),
    ("queue", "Queue page", "Ctrl+Q"),
    ("search", "Search", "Ctrl+F"),
    ("back", "Go back", "Alt+Left"),
    ("forward", "Go forward", "Alt+Right"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub accent: Option<String>,
    pub dynamic_theme: bool,
    pub dynamic_variant: usize,
    /// 0 = subtle (Nora's model), 1 = rich (page carries the cover hue).
    pub dynamic_style: usize,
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
    pub replaygain: String,
    pub gapless: bool,
    /// Ramps the volume over about a fifth of a second on play and pause
    /// instead of cutting the signal.
    pub fade_playback: bool,
    pub repeat: RepeatMode,
    pub shuffle: bool,
    /// `Smart` sinks songs played lately to the end; `Plain` is a blind
    /// shuffle. The transport and the Queue page both follow this.
    pub shuffle_mode: String,
    pub default_page: String,
    pub seek_interval_secs: f32,
    pub show_remaining_time: bool,
    pub show_track_number_as_index: bool,
    pub similarity_search: bool,
    pub auto_launch: bool,
    pub hide_on_close: bool,
    pub tray_single_click: bool,
    pub reduced_motion: bool,
    /// The window hides to the notification area instead of quitting.
    pub close_to_tray: bool,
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
    /// `api key\napi secret\nsession key`, the three values Last.fm's login
    /// hands out. Empty until the user signs in.
    pub lastfm_key: Option<String>,
    pub discord_rpc: bool,
    /// Discord application id; Rich Presence only runs once it is set.
    pub discord_client_id: Option<String>,
    pub verbose_logs: bool,
    pub manual_proxy: Option<String>,
    pub keyboard_shortcuts: BTreeMap<String, String>,
    pub equalizer: EqualizerSettings,
    pub columns: BTreeMap<String, Vec<String>>,
    pub hidden_sidebar_sections: Vec<String>,
    pub per_view_sort: BTreeMap<String, String>,
    pub per_view_filter: BTreeMap<String, String>,
    pub window_bounds: BTreeMap<String, String>,
    pub recent_searches: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        let mut keyboard_shortcuts = BTreeMap::new();
        for (action, _, key) in SHORTCUT_ACTIONS {
            keyboard_shortcuts.insert(action.to_string(), key.to_string());
        }

        Self {
            theme: Theme::System,
            accent: None,
            dynamic_theme: true,
            dynamic_variant: 4,
            dynamic_style: 0,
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
            replaygain: "off".to_string(),
            gapless: true,
            fade_playback: false,
            repeat: RepeatMode::Off,
            shuffle: false,
            shuffle_mode: "Smart".to_string(),
            default_page: "Home".to_string(),
            seek_interval_secs: 5.0,
            show_remaining_time: false,
            show_track_number_as_index: true,
            similarity_search: true,
            auto_launch: false,
            hide_on_close: false,
            tray_single_click: false,
            reduced_motion: false,
            close_to_tray: true,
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
            lastfm_key: None,
            discord_rpc: false,
            discord_client_id: None,
            verbose_logs: false,
            manual_proxy: None,
            keyboard_shortcuts,
            equalizer: EqualizerSettings::default(),
            columns: BTreeMap::new(),
            hidden_sidebar_sections: Vec::new(),
            per_view_sort: BTreeMap::new(),
            per_view_filter: BTreeMap::new(),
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
    fn older_settings_files_get_the_dynamic_theme_defaults() {
        let json = r#"{"theme":"Dark","accent":null}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert!(settings.dynamic_theme);
        assert_eq!(settings.dynamic_variant, 4);
        assert_eq!(settings.dynamic_style, 0);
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
