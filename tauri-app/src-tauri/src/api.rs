// SPDX-License-Identifier: GPL-3.0-or-later

//! The single Tauri command behind `window.api`: the ported renderer calls
//! `api_call(channel, args)`, exactly the channel names its Electron preload
//! used, and this module decides what each one means over `nari-core`.

use std::path::Path;

use nari_core::{library, paths, queries, scan, settings, stats};
use nari_ipc::Song;
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::convert::{self, Maps};
use crate::AppState;

fn text(args: &[Value], index: usize) -> String {
    args.get(index)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The mini player is built on first use. Loading it with the main window
/// costs a second webview and a second React tree, which this machine cannot
/// afford while the main UI is running.
fn mini_window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    if let Some(window) = app.get_webview_window("mini-player") {
        return Some(window);
    }
    let window = tauri::WebviewWindowBuilder::new(
        app,
        "mini-player",
        tauri::WebviewUrl::App("index.html#/mini-player".into()),
    )
    .title("Nari")
    .inner_size(400.0, 92.0)
    .resizable(false)
    .decorations(false)
    .visible(false)
    .build()
    .ok()?;
    // The main window is hidden while the mini player is up, so closing the
    // mini player has to end the process the same way closing main does.
    let handle = app.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { .. } = event {
            crate::shutdown_player(&handle);
            handle.exit(0);
        }
    });
    Some(window)
}

fn number(args: &[Value], index: usize) -> i64 {
    args.get(index).and_then(Value::as_i64).unwrap_or_default()
}

fn error(message: impl std::fmt::Display) -> String {
    message.to_string()
}

fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => dir_size(&entry.path()),
            Ok(meta) => meta.len(),
            Err(_) => 0,
        })
        .sum()
}

/// ISO-8601 UTC, the format the renderer feeds to `Date.parse`.
fn iso_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}

#[cfg(windows)]
fn disk_space(path: &Path) -> (u64, u64) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_bytes: *mut u64,
            total_bytes: *mut u64,
            free_total: *mut u64,
        ) -> i32;
    }
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    let mut free = 0u64;
    let mut total = 0u64;
    let ok =
        unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    if ok == 0 {
        (0, 0)
    } else {
        (total, free)
    }
}

#[cfg(not(windows))]
fn disk_space(_path: &Path) -> (u64, u64) {
    (0, 0)
}

/// Windows stores the app theme as a DWORD; 0 means dark.
fn system_is_dark() -> bool {
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
        use winreg::RegKey;
        let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
            KEY_READ,
        ) else {
            return false;
        };
        key.get_value::<u32, _>("AppsUseLightTheme")
            .map(|light| light == 0)
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Nora passes `{ start, end }`; a missing or empty range means "everything".
fn paginate(items: Vec<Value>, sort_type: &str, start: i64, end: i64) -> Value {
    let total = items.len() as i64;
    let (start, end) = if end <= start {
        (0, total)
    } else {
        (start.clamp(0, total), end.clamp(0, total))
    };
    let data: Vec<Value> = items
        .into_iter()
        .skip(start as usize)
        .take((end - start) as usize)
        .collect();
    json!({
        "data": data,
        "sortType": sort_type,
        "start": start,
        "end": end,
        "total": total,
    })
}

fn sorted_songs(mut songs: Vec<Song>, sort_type: &str, maps: &Maps) -> Vec<Song> {
    let meta = |id: i64| maps.meta.get(&id);
    match sort_type {
        "aToZ" => songs.sort_by_key(|song| song.title.to_lowercase()),
        "zToA" => {
            songs.sort_by_key(|song| song.title.to_lowercase());
            songs.reverse();
        }
        "dateAddedAscending" => songs.sort_by_key(|song| meta(song.id).map_or(0, |m| m.created_at)),
        "dateAddedDescending" => {
            songs.sort_by_key(|song| meta(song.id).map_or(0, |m| m.created_at));
            songs.reverse();
        }
        "dateModifiedAscending" => {
            songs.sort_by_key(|song| meta(song.id).map_or(0, |m| m.file_modified_at))
        }
        "dateModifiedDescending" => {
            songs.sort_by_key(|song| meta(song.id).map_or(0, |m| m.file_modified_at));
            songs.reverse();
        }
        "releasedYearAscending" => songs.sort_by_key(|song| song.year.unwrap_or(0)),
        "releasedYearDescending" => {
            songs.sort_by_key(|song| song.year.unwrap_or(0));
            songs.reverse();
        }
        "trackNoAscending" => songs.sort_by_key(|song| song.track_number.unwrap_or(0)),
        "trackNoDescending" => {
            songs.sort_by_key(|song| song.track_number.unwrap_or(0));
            songs.reverse();
        }
        "artistNameAscending" => songs.sort_by_key(|song| {
            song.artists
                .first()
                .map(|name| name.to_lowercase())
                .unwrap_or_default()
        }),
        "artistNameDescending" => {
            songs.sort_by_key(|song| {
                song.artists
                    .first()
                    .map(|name| name.to_lowercase())
                    .unwrap_or_default()
            });
            songs.reverse();
        }
        "albumNameAscending" => songs.sort_by_key(|song| {
            song.album
                .as_ref()
                .map(|name| name.to_lowercase())
                .unwrap_or_default()
        }),
        "albumNameDescending" => {
            songs.sort_by_key(|song| {
                song.album
                    .as_ref()
                    .map(|name| name.to_lowercase())
                    .unwrap_or_default()
            });
            songs.reverse();
        }
        "allTimeMostListened" => songs.sort_by_key(|song| -meta(song.id).map_or(0, |m| m.plays)),
        "allTimeLeastListened" => songs.sort_by_key(|song| meta(song.id).map_or(0, |m| m.plays)),
        "mostSkipped" => songs.sort_by_key(|song| -meta(song.id).map_or(0, |m| m.skip_count)),
        "leastSkipped" => songs.sort_by_key(|song| meta(song.id).map_or(0, |m| m.skip_count)),
        // `addedOrder` and anything unknown keep the library order (title_ci).
        _ => {}
    }
    songs
}

fn songs_json(songs: &[Song], maps: &Maps) -> Vec<Value> {
    songs.iter().map(|song| convert::song(song, maps)).collect()
}

pub(crate) fn settings_json(settings: &settings::Settings) -> Value {
    json!({
        "language": "en",
        "isDarkMode": match settings.theme {
            settings::Theme::Dark => true,
            settings::Theme::Light => false,
            settings::Theme::System => system_is_dark(),
        },
        "useSystemTheme": matches!(settings.theme, settings::Theme::System),
        "autoLaunchApp": settings.auto_launch,
        "openWindowMaximizedOnStart": false,
        "openWindowAsHiddenOnSystemStart": false,
        "isMiniPlayerAlwaysOnTop": false,
        "isMusixmatchLyricsEnabled": false,
        "hideWindowOnClose": settings.hide_on_close,
        "traySingleClickTogglesWindow": settings.tray_single_click,
        "sendSongScrobblingDataToLastFM": settings.lastfm_scrobble,
        "sendSongFavoritesDataToLastFM": settings.lastfm_favorites,
        "sendNowPlayingSongDataToLastFM": settings.lastfm_now_playing,
        "saveLyricsInLrcFilesForSupportedSongs": settings.save_lyrics_mode == "lrc",
        "enableDiscordRPC": settings.discord_rpc,
        "saveVerboseLogs": settings.verbose_logs,
        "mainWindowX": Value::Null,
        "mainWindowY": Value::Null,
        "miniPlayerX": Value::Null,
        "miniPlayerY": Value::Null,
        "mainWindowWidth": Value::Null,
        "mainWindowHeight": Value::Null,
        "miniPlayerWidth": Value::Null,
        "miniPlayerHeight": Value::Null,
        "zoomFactor": 1,
        "windowState": "normal",
        "recentSearches": settings.recent_searches,
        "customLrcFilesSaveLocation": settings.custom_lrc_folder,
        "lastFmSessionName": Value::Null,
        "lastFmSessionKey": Value::Null,
    })
}

fn equalizer_json(settings: &settings::Settings) -> Value {
    let bands = settings.equalizer.bands;
    json!({
        "thirtyTwoHertzFilter": bands[0],
        "sixtyFourHertzFilter": bands[1],
        "hundredTwentyFiveHertzFilter": bands[2],
        "twoHundredFiftyHertzFilter": bands[3],
        "fiveHundredHertzFilter": bands[4],
        "thousandHertzFilter": bands[5],
        "twoThousandHertzFilter": bands[6],
        "fourThousandHertzFilter": bands[7],
        "eightThousandHertzFilter": bands[8],
        "sixteenThousandHertzFilter": bands[9],
    })
}

fn equalizer_bands(value: &Value) -> [f32; 10] {
    let read = |key: &str| value.get(key).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    [
        read("thirtyTwoHertzFilter"),
        read("sixtyFourHertzFilter"),
        read("hundredTwentyFiveHertzFilter"),
        read("twoHundredFiftyHertzFilter"),
        read("fiveHundredHertzFilter"),
        read("thousandHertzFilter"),
        read("twoThousandHertzFilter"),
        read("fourThousandHertzFilter"),
        read("eightThousandHertzFilter"),
        read("sixteenThousandHertzFilter"),
    ]
}

fn song_values_by_ids(db: &nari_core::Database, ids: &[i64], maps: &Maps) -> Vec<Value> {
    let mut songs = Vec::new();
    for id in ids {
        if let Ok(Some(song)) = queries::song_by_id(db, *id) {
            songs.push(convert::song(&song, maps));
        }
    }
    songs
}

/// A file the renderer was handed (startup argument, drag and drop) may not be
/// in the library yet. Adding it through the normal scan path gives it a real
/// song id, which every other command already understands.
fn song_from_path(db: &nari_core::Database, path: &str) -> Option<Song> {
    let found = db
        .conn
        .query_row(
            "SELECT id FROM songs WHERE path = ?1 OR lower(path) = lower(?1)",
            [path],
            |row| row.get::<_, i64>(0),
        )
        .ok();
    if let Some(id) = found {
        return queries::song_by_id(db, id).ok().flatten();
    }
    if let Ok(true) = scan::rescan_file(db, Path::new(path)) {
        return db
            .conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1 OR lower(path) = lower(?1)",
                [path],
                |row| row.get::<_, i64>(0),
            )
            .ok()
            .and_then(|id| queries::song_by_id(db, id).ok().flatten());
    }
    None
}

fn supported_file(path: &str) -> bool {
    let extension = Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    nari_core::DEFAULT_MUSIC_EXTENSIONS
        .iter()
        .any(|known| known.trim_start_matches('.') == extension)
}

#[tauri::command]
pub fn api_call(
    app: AppHandle,
    state: State<'_, AppState>,
    channel: String,
    args: Vec<Value>,
) -> Result<Value, String> {
    let db = state.db.lock().map_err(error)?;

    let value = match channel.as_str() {
        // ------------------------------------------------ window and theme
        "app/changeAppTheme" => {
            let requested = args.first().and_then(Value::as_str).map(str::to_string);
            let mut settings = state.settings.lock().map_err(error)?;
            let current = crate::ui_state::merged(&settings);
            let current_dark = current
                .get("isDarkMode")
                .and_then(Value::as_bool)
                .unwrap_or(matches!(settings.theme, settings::Theme::Dark));
            let (dark, use_system) = match requested.as_deref() {
                Some("light") => (false, false),
                Some("dark") => (true, false),
                Some("system") => (system_is_dark(), true),
                _ => (!current_dark, false),
            };
            settings.theme = if use_system {
                settings::Theme::System
            } else if dark {
                settings::Theme::Dark
            } else {
                settings::Theme::Light
            };
            settings.save(&db).map_err(error)?;
            let _ = crate::ui_state::save_patch(&json!({
                "isDarkMode": dark,
                "useSystemTheme": use_system,
            }));
            drop(settings);
            let _ = app.emit("app/systemThemeChange", json!([dark, use_system]));
            let _ = app.emit(
                "app/dataUpdateEvent",
                json!([{ "dataType": "userData/theme" }]),
            );
            Value::Null
        }
        "app/changePlayerType" => {
            let kind = text(&args, 0);
            let mini = mini_window(&app);
            if kind == "mini" {
                if let Some(mini) = mini {
                    if let Some(main) = app.get_webview_window("main") {
                        let _ = main.hide();
                    }
                    let _ = mini.show();
                }
            } else {
                if let Some(mini) = mini {
                    let _ = mini.hide();
                }
                if let Some(main) = app.get_webview_window("main") {
                    let _ = main.show();
                    let _ = main.set_focus();
                }
            }
            Value::Null
        }
        "app/toggleMiniPlayerAlwaysOnTop" => Value::Null,
        "app/openInBrowser" => {
            let url = text(&args, 0);
            if !url.is_empty() {
                let _ = open_url(&url);
            }
            Value::Null
        }
        "app/openDevTools" => {
            if let Some(window) = app.get_webview_window("main") {
                window.open_devtools();
            }
            Value::Null
        }
        "app/revealSongInFileExplorer" => {
            if let Ok(Some(song)) = queries::song_by_id(&db, number(&args, 0)) {
                if let Some(parent) = Path::new(&song.path).parent() {
                    let _ = open_path(parent);
                }
            }
            Value::Null
        }
        "app/revealFolderInFileExplorer" => {
            let path = text(&args, 0);
            if !path.is_empty() {
                let _ = open_path(Path::new(&path));
            }
            Value::Null
        }
        "app/saveArtworkToSystem" => Value::Null,
        "app/getImgFileLocation" => Value::Null,
        "app/openLogFile" => {
            let _ = open_path(&paths::logs_dir());
            Value::Null
        }
        "app/getRendererLogs" => Value::Null,

        // ------------------------------------------------ settings and user
        "app/getUserData" => {
            let settings = state.settings.lock().map_err(error)?;
            crate::ui_state::merged(&settings)
        }
        "app/saveUserData" => {
            let mut payload = Map::new();
            payload.insert(
                "dataType".to_string(),
                args.first().cloned().unwrap_or(Value::Null),
            );
            payload.insert(
                "data".to_string(),
                args.get(1).cloned().unwrap_or(Value::Null),
            );
            crate::ui_state::save_patch(&from_js(args.get(1))).map_err(error)?;
            Value::Null
        }
        "app/getUserSettings" => {
            let settings = state.settings.lock().map_err(error)?;
            crate::ui_state::merged(&settings)
        }
        "app/saveUserSettings" => {
            let patch = args.first().cloned().unwrap_or(Value::Null);
            crate::ui_state::save_patch(&patch).map_err(error)?;
            let mut settings = state.settings.lock().map_err(error)?;
            if let Some(value) = patch.get("hideWindowOnClose").and_then(Value::as_bool) {
                settings.hide_on_close = value;
            }
            if let Some(value) = patch.get("enableDiscordRPC").and_then(Value::as_bool) {
                settings.discord_rpc = value;
            }
            if let Some(value) = patch
                .get("saveLyricsInLrcFilesForSupportedSongs")
                .and_then(Value::as_bool)
            {
                settings.save_lyrics_mode = if value { "lrc" } else { "database" }.to_string();
            }
            settings.save(&db).map_err(error)?;
            Value::Null
        }
        "app/getUserKeyboardShortcuts" => {
            let settings = state.settings.lock().map_err(error)?;
            json!(settings.keyboard_shortcuts)
        }
        "app/saveUserKeyboardShortcuts" => {
            let mut settings = state.settings.lock().map_err(error)?;
            if let Some(map) = args.first().and_then(Value::as_object) {
                settings.keyboard_shortcuts = map
                    .iter()
                    .filter_map(|(key, value)| {
                        value.as_str().map(|value| (key.clone(), value.to_string()))
                    })
                    .collect();
            }
            settings.save(&db).map_err(error)?;
            Value::Null
        }
        "app/getUserEqualizerPreset" => {
            let settings = state.settings.lock().map_err(error)?;
            equalizer_json(&settings)
        }
        "app/saveUserEqualizerPreset" => {
            let bands = equalizer_bands(&args.first().cloned().unwrap_or(Value::Null));
            let mut settings = state.settings.lock().map_err(error)?;
            settings.equalizer.bands = bands;
            settings.equalizer.enabled = bands.iter().any(|gain| *gain != 0.0);
            settings.save(&db).map_err(error)?;
            if let Some(player) = state.player.lock().map_err(error)?.as_ref() {
                let gains: Vec<f64> = bands.iter().map(|gain| *gain as f64).collect();
                let _ = player.set_equalizer(&gains);
            }
            Value::Null
        }
        "app/getIgnoredArtists"
        | "app/getIgnoredFeaturingArtists"
        | "app/getIgnoredDuplicateMetadata" => json!([]),
        "app/addIgnoredArtist"
        | "app/removeIgnoredArtist"
        | "app/addIgnoredFeaturingArtist"
        | "app/removeIgnoredFeaturingArtist"
        | "app/addIgnoredDuplicate" => Value::Null,

        // ------------------------------------------------ library reads
        "app/checkForStartUpSongs" => {
            let mut found: Option<Value> = None;
            for argument in std::env::args().skip(1) {
                let path = argument.trim_matches('"').to_string();
                if !supported_file(&path) || !Path::new(&path).is_file() {
                    continue;
                }
                if let Some(song) = song_from_path(&db, &path) {
                    let maps = Maps::load(&db).map_err(error)?;
                    found = Some(convert::audio_player_data(&song, &maps));
                }
                break;
            }
            found.unwrap_or(Value::Null)
        }
        "app/getSongFromUnknownSource" => {
            let path = text(&args, 0);
            if path.is_empty() || !supported_file(&path) {
                Value::Null
            } else {
                match song_from_path(&db, &path) {
                    Some(song) => {
                        let maps = Maps::load(&db).map_err(error)?;
                        convert::audio_player_data(&song, &maps)
                    }
                    None => Value::Null,
                }
            }
        }
        "app/addSongsFromFolderStructures" => {
            if let Some(list) = args.first().and_then(Value::as_array) {
                for entry in list {
                    let path = entry
                        .get("path")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    if !path.is_empty() {
                        let _ = queries::add_folder(&db, &path);
                        let _ = scan::scan_folder(
                            &db,
                            Path::new(&path),
                            nari_core::DEFAULT_MUSIC_EXTENSIONS,
                        );
                    }
                }
            }
            Value::Null
        }
        "app/getArtistDuplicates" => json!([]),
        "app/resolveArtistDuplicates" | "app/resolveSeparateArtists" => Value::Null,
        "app/getSongPosition" | "app/player/songPlaybackStateChange" => Value::Null,
        "app/getAllSongs" => {
            let sort_type = text(&args, 0);
            let filter = text(&args, 1);
            let range = args.get(2).cloned().unwrap_or(Value::Null);
            let start = range.get("start").and_then(Value::as_i64).unwrap_or(0);
            let end = range.get("end").and_then(Value::as_i64).unwrap_or(0);
            let maps = Maps::load(&db).map_err(error)?;
            let mut songs = match filter.as_str() {
                "blacklistedSongs" => queries::blacklisted_songs(&db).map_err(error)?,
                "favorites" => queries::favorite_songs(&db).map_err(error)?,
                "nonFavorites" => queries::all_songs(&db)
                    .map_err(error)?
                    .into_iter()
                    .filter(|song| !song.is_favorite)
                    .collect(),
                _ => queries::all_songs(&db).map_err(error)?,
            };
            songs = sorted_songs(songs, &sort_type, &maps);
            paginate(songs_json(&songs, &maps), &sort_type, start, end)
        }
        "app/getSongInfo" => {
            let ids: Vec<i64> = args
                .first()
                .and_then(Value::as_array)
                .map(|list| list.iter().filter_map(Value::as_i64).collect())
                .unwrap_or_default();
            let limit = number(&args, 3);
            let ids = if limit > 0 && (ids.len() as i64) > limit {
                ids[..limit as usize].to_vec()
            } else {
                ids
            };
            let maps = Maps::load(&db).map_err(error)?;
            json!(song_values_by_ids(&db, &ids, &maps))
        }
        "app/getSong" => {
            let id = number(&args, 0);
            match queries::song_by_id(&db, id).map_err(error)? {
                Some(song) => {
                    let maps = Maps::load(&db).map_err(error)?;
                    if args.get(1).and_then(Value::as_bool).unwrap_or(true) {
                        let _ = queries::record_play(&db, id);
                        crate::remember_song(&app, id);
                    }
                    convert::audio_player_data(&song, &maps)
                }
                None => Value::Null,
            }
        }
        "app/getAllFavoriteSongs" => {
            let sort_type = text(&args, 0);
            let range = args.get(1).cloned().unwrap_or(Value::Null);
            let start = range.get("start").and_then(Value::as_i64).unwrap_or(0);
            let end = range.get("end").and_then(Value::as_i64).unwrap_or(0);
            let maps = Maps::load(&db).map_err(error)?;
            let songs = sorted_songs(
                queries::favorite_songs(&db).map_err(error)?,
                &sort_type,
                &maps,
            );
            paginate(songs_json(&songs, &maps), &sort_type, start, end)
        }
        "app/getAllHistorySongs" => {
            let sort_type = text(&args, 0);
            let range = args.get(1).cloned().unwrap_or(Value::Null);
            let start = range.get("start").and_then(Value::as_i64).unwrap_or(0);
            let end = range.get("end").and_then(Value::as_i64).unwrap_or(0);
            let maps = Maps::load(&db).map_err(error)?;
            let songs = sorted_songs(
                queries::recently_played(&db, 2000).map_err(error)?,
                &sort_type,
                &maps,
            );
            paginate(songs_json(&songs, &maps), &sort_type, start, end)
        }
        "app/getSongListeningData" => {
            let ids: Vec<i64> = args
                .first()
                .and_then(Value::as_array)
                .map(|list| list.iter().filter_map(Value::as_i64).collect())
                .unwrap_or_default();
            let mut result = Vec::new();
            for id in ids {
                let mut events = Vec::new();
                if let Ok(mut statement) = db.conn.prepare(
                    "SELECT created_at FROM play_history WHERE song_id = ?1 ORDER BY created_at DESC",
                ) {
                    if let Ok(rows) = statement.query_map([id], |row| row.get::<_, i64>(0)) {
                        for created in rows.flatten() {
                            events.push(json!({ "playbackPercentage": "100", "createdAt": created }));
                        }
                    }
                }
                result.push(json!({
                    "songId": id,
                    "playEvents": events,
                    "skipEvents": [],
                    "seekEvents": [],
                }));
            }
            json!(result)
        }
        "app/updateSongListeningData" => Value::Null,
        "app/resyncSongsLibrary" => {
            let folders = queries::all_folders(&db).map_err(error)?;
            let mut failed = false;
            for folder in folders {
                if scan::scan_folder(
                    &db,
                    Path::new(&folder.path),
                    nari_core::DEFAULT_MUSIC_EXTENSIONS,
                )
                .is_err()
                {
                    failed = true;
                }
            }
            let _ = app.emit(
                "app/sendMessageToRendererEvent",
                if failed {
                    json!(["FAILURE", Value::Null])
                } else {
                    json!(["RESYNC_SUCCESSFUL", Value::Null])
                },
            );
            Value::Null
        }
        "app/getBlacklistData" => {
            let songs = queries::blacklisted_songs(&db).map_err(error)?;
            let folders = queries::all_folders(&db).map_err(error)?;
            json!({
                "songBlacklist": songs.iter().map(|song| song.id).collect::<Vec<i64>>(),
                "folderBlacklist": folders.iter().map(|folder| folder.path.clone()).collect::<Vec<String>>(),
            })
        }
        "app/blacklistSongs" => {
            if let Some(list) = args.first().and_then(Value::as_array) {
                for id in list.iter().filter_map(Value::as_i64) {
                    let _ = library::set_song_blacklisted(&db, id, true);
                }
            }
            Value::Null
        }
        "app/restoreBlacklistedSongs" => {
            if let Some(list) = args.first().and_then(Value::as_array) {
                for id in list.iter().filter_map(Value::as_i64) {
                    let _ = library::set_song_blacklisted(&db, id, false);
                }
            }
            Value::Null
        }
        "app/deleteSongsFromSystem" => {
            if let Some(list) = args.first().and_then(Value::as_array) {
                for path in list.iter().filter_map(Value::as_str) {
                    let _ = std::fs::remove_file(path);
                    let _ = db.conn.execute("DELETE FROM songs WHERE path = ?1", [path]);
                }
            }
            Value::Null
        }
        "app/generatePalettes" => Value::Null,
        "app/clearSongHistory" => {
            let _ = db.conn.execute("DELETE FROM play_history", []);
            Value::Null
        }
        "app/scrobbleSong" | "app/sendNowPlayingSongDataToLastFM" => Value::Null,
        "app/getSimilarTracksForASong" => {
            let id = number(&args, 0);
            let maps = Maps::load(&db).map_err(error)?;
            let songs = stats::similar_songs(&db, id, 30).map_err(error)?;
            let tracks: Vec<Value> = songs
                .iter()
                .enumerate()
                .map(|(index, song)| {
                    json!({
                        "songData": convert::song(song, &maps),
                        "title": song.title,
                        "artists": song.artists,
                        "match": (1.0 - index as f64 * 0.02).max(0.5),
                        "url": "",
                    })
                })
                .collect();
            json!({ "sortedAvailTracks": tracks, "sortedUnAvailTracks": [] })
        }
        "app/toggleLikeSongs" => {
            let ids: Vec<i64> = args
                .first()
                .and_then(Value::as_array)
                .map(|list| list.iter().filter_map(Value::as_i64).collect())
                .unwrap_or_default();
            let value = args.get(1).and_then(Value::as_bool).unwrap_or(true);
            for id in &ids {
                let _ = queries::set_favorite(&db, *id, value);
            }
            if value {
                json!({ "likes": ids, "dislikes": [] })
            } else {
                json!({ "likes": [], "dislikes": ids })
            }
        }

        // ------------------------------------------------ folders
        "app/getFolderData" => {
            let maps = Maps::load(&db).map_err(error)?;
            let requested: Vec<String> = args
                .first()
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let folders = queries::all_folders(&db).map_err(error)?;
            let mut items: Vec<Value> = folders
                .iter()
                .filter(|folder| requested.is_empty() || requested.contains(&folder.path))
                .map(|folder| convert::folder(folder, &db))
                .collect();
            let sort_type = text(&args, 1);
            if sort_type == "zToA" {
                items.reverse();
            }
            let _ = maps;
            json!(items)
        }
        "app/getFolderStructures" => {
            let folders = queries::all_folders(&db).map_err(error)?;
            let items: Vec<Value> = folders
                .iter()
                .map(|folder| {
                    json!({
                        "path": folder.path,
                        "stats": {
                            "lastModifiedDate": 0,
                            "lastChangedDate": 0,
                            "fileCreatedDate": 0,
                            "lastParsedDate": 0,
                        },
                        "subFolders": [],
                        "noOfSongs": folder.song_count,
                    })
                })
                .collect();
            json!(items)
        }
        "app/blacklistFolders"
        | "app/restoreBlacklistedFolders"
        | "app/toggleBlacklistedFolders" => Value::Null,
        "app/removeAMusicFolder" => {
            let path = text(&args, 0);
            if let Some(folder) = queries::all_folders(&db)
                .map_err(error)?
                .into_iter()
                .find(|folder| folder.path == path)
            {
                let _ = queries::remove_folder(&db, folder.id);
            }
            Value::Null
        }
        "app/addMusicFolder" => {
            let path = text(&args, 0);
            if !path.is_empty() {
                let id = queries::add_folder(&db, &path).map_err(error)?;
                let _ =
                    scan::scan_folder(&db, Path::new(&path), nari_core::DEFAULT_MUSIC_EXTENSIONS);
                let _ = id;
            }
            Value::Null
        }

        // ------------------------------------------------ artists, albums, genres
        "app/getArtistData" => {
            let maps = Maps::load(&db).map_err(error)?;
            let requested = args.first().cloned().unwrap_or(Value::Null);
            let mut artists = queries::all_artists(&db).map_err(error)?;
            if let Some(list) = requested.as_array() {
                if !list.is_empty() {
                    artists.retain(|artist| {
                        list.iter().any(|value| {
                            value.as_i64() == Some(artist.id)
                                || value.as_str() == Some(artist.name.as_str())
                        })
                    });
                }
            }
            let sort_type = text(&args, 1);
            if sort_type == "zToA" {
                artists.reverse();
            }
            let items: Vec<Value> = artists.iter().map(|a| convert::artist(a, &maps)).collect();
            paginate(items, &sort_type, number(&args, 3), number(&args, 4))
        }
        "app/toggleLikeArtists" => Value::Null,
        "app/getArtistArtworks" => Value::Null,
        "app/getAlbumData" => {
            let maps = Maps::load(&db).map_err(error)?;
            let requested = args.first().cloned().unwrap_or(Value::Null);
            let mut albums = queries::all_albums(&db).map_err(error)?;
            if let Some(list) = requested.as_array() {
                if !list.is_empty() {
                    albums.retain(|album| {
                        list.iter().any(|value| {
                            value.as_i64() == Some(album.id)
                                || value.as_str() == Some(album.title.as_str())
                        })
                    });
                }
            }
            let sort_type = text(&args, 1);
            if sort_type == "zToA" {
                albums.reverse();
            }
            let items: Vec<Value> = albums.iter().map(|a| convert::album(a, &maps)).collect();
            paginate(items, &sort_type, number(&args, 2), number(&args, 3))
        }
        "app/getAlbumInfoFromLastFM" => Value::Null,
        "app/getGenresData" => {
            let maps = Maps::load(&db).map_err(error)?;
            let requested = args.first().cloned().unwrap_or(Value::Null);
            let mut genres = queries::all_genres(&db).map_err(error)?;
            if let Some(list) = requested.as_array() {
                if !list.is_empty() {
                    genres.retain(|genre| {
                        list.iter().any(|value| {
                            value.as_i64() == Some(genre.id)
                                || value.as_str() == Some(genre.name.as_str())
                        })
                    });
                }
            }
            let sort_type = text(&args, 1);
            if sort_type == "zToA" {
                genres.reverse();
            }
            let items: Vec<Value> = genres.iter().map(|g| convert::genre(g, &maps)).collect();
            paginate(items, &sort_type, number(&args, 2), number(&args, 3))
        }

        // ------------------------------------------------ playlists
        "app/getPlaylistData" => {
            let requested = args.first().cloned().unwrap_or(Value::Null);
            let wanted: Vec<i64> = requested
                .as_array()
                .map(|list| {
                    list.iter()
                        .filter_map(|value| {
                            value
                                .as_i64()
                                .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let sort_type = text(&args, 1);

            // Nora keeps History and Favorites as rows with ids -1 and -2. Here
            // they are derived from the play history and the favorite flag.
            let mut items: Vec<Value> = Vec::new();
            if wanted.is_empty() || wanted.contains(&-2) {
                let songs: Vec<i64> = queries::favorite_songs(&db)
                    .map_err(error)?
                    .into_iter()
                    .map(|song| song.id)
                    .collect();
                items.push(json!({
                    "playlistId": -2,
                    "name": "Favorites",
                    "songs": songs,
                    "createdDate": 0,
                    "isArtworkAvailable": false,
                    "artworkPaths": {
                        "isDefaultArtwork": true,
                        "artworkPath": "",
                        "optimizedArtworkPath": "",
                    },
                }));
            }
            if wanted.is_empty() || wanted.contains(&-1) {
                let mut seen = std::collections::HashSet::new();
                let songs: Vec<i64> = queries::recently_played(&db, 2000)
                    .map_err(error)?
                    .into_iter()
                    .map(|song| song.id)
                    .filter(|id| seen.insert(*id))
                    .collect();
                items.push(json!({
                    "playlistId": -1,
                    "name": "History",
                    "songs": songs,
                    "createdDate": 0,
                    "isArtworkAvailable": false,
                    "artworkPaths": {
                        "isDefaultArtwork": true,
                        "artworkPath": "",
                        "optimizedArtworkPath": "",
                    },
                }));
            }

            let mut playlists = queries::all_playlists(&db).map_err(error)?;
            if !wanted.is_empty() {
                playlists.retain(|playlist| wanted.contains(&playlist.id));
            }
            for playlist in &playlists {
                let songs: Vec<i64> = queries::playlist_songs(&db, playlist.id)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|song| song.id)
                    .collect();
                items.push(convert::playlist(playlist, &songs));
            }

            paginate(items, &sort_type, number(&args, 2), number(&args, 3))
        }
        "app/addNewPlaylist" => {
            let name = text(&args, 0);
            let id = queries::create_playlist(&db, &name).map_err(error)?;
            if let Some(list) = args.get(1).and_then(Value::as_array) {
                for song in list.iter().filter_map(Value::as_i64) {
                    let _ = queries::add_to_playlist(&db, id, song);
                }
            }
            json!(id)
        }
        "app/addSongsToPlaylist" => {
            let playlist = number(&args, 0);
            if let Some(list) = args.get(1).and_then(Value::as_array) {
                for song in list.iter().filter_map(Value::as_i64) {
                    let _ = queries::add_to_playlist(&db, playlist, song);
                }
            }
            Value::Null
        }
        "app/removeSongFromPlaylist" => {
            let _ = queries::remove_from_playlist(&db, number(&args, 0), number(&args, 1));
            Value::Null
        }
        "app/renameAPlaylist" => {
            let _ = queries::rename_playlist(&db, number(&args, 0), &text(&args, 1));
            Value::Null
        }
        "app/removePlaylists" => {
            if let Some(list) = args.first().and_then(Value::as_array) {
                for playlist in list.iter().filter_map(Value::as_i64) {
                    let _ = queries::delete_playlist(&db, playlist);
                }
            }
            Value::Null
        }
        "app/addArtworkToAPlaylist" => Value::Null,
        "app/getArtworksForMultipleArtworksCover" => json!([]),
        "app/exportPlaylist" => {
            let playlist = number(&args, 0);
            let target = std::env::temp_dir().join(format!("nari-playlist-{playlist}.m3u8"));
            let written = queries::export_playlist(&db, playlist, &target).map_err(error)?;
            json!({ "path": target.to_string_lossy(), "written": written })
        }
        "app/importPlaylist" => Value::Null,

        // ------------------------------------------------ search and queue
        "app/search" => {
            let filter = args.first().cloned().unwrap_or(Value::Null);
            let query = text(&args, 1).to_lowercase();
            let maps = Maps::load(&db).map_err(error)?;
            let songs = if query.is_empty() {
                Vec::new()
            } else {
                queries::search_songs(&db, &query).map_err(error)?
            };
            let artists = queries::all_artists(&db)
                .map_err(error)?
                .into_iter()
                .filter(|artist| artist.name.to_lowercase().contains(&query))
                .map(|artist| convert::artist(&artist, &maps))
                .collect::<Vec<Value>>();
            let albums = queries::all_albums(&db)
                .map_err(error)?
                .into_iter()
                .filter(|album| album.title.to_lowercase().contains(&query))
                .map(|album| convert::album(&album, &maps))
                .collect::<Vec<Value>>();
            let genres = queries::all_genres(&db)
                .map_err(error)?
                .into_iter()
                .filter(|genre| genre.name.to_lowercase().contains(&query))
                .map(|genre| convert::genre(&genre, &maps))
                .collect::<Vec<Value>>();
            let playlists: Vec<Value> = queries::all_playlists(&db)
                .map_err(error)?
                .into_iter()
                .filter(|playlist| playlist.name.to_lowercase().contains(&query))
                .map(|playlist| convert::playlist(&playlist, &[]))
                .collect();
            if args.get(2).and_then(Value::as_bool).unwrap_or(false) && !query.is_empty() {
                let mut settings = state.settings.lock().map_err(error)?;
                settings.add_recent_search(&query);
                let _ = settings.save(&db);
            }
            let mut available = Vec::new();
            if !songs.is_empty() {
                available.push("songs");
            }
            if !artists.is_empty() {
                available.push("artists");
            }
            if !albums.is_empty() {
                available.push("albums");
            }
            if !playlists.is_empty() {
                available.push("playlists");
            }
            if !genres.is_empty() {
                available.push("genres");
            }
            let _ = filter;
            json!({
                "songs": songs_json(&songs, &maps),
                "artists": artists,
                "albums": albums,
                "playlists": playlists,
                "genres": genres,
                "availableResults": available,
            })
        }
        "app/clearSearchHistory" => {
            let mut settings = state.settings.lock().map_err(error)?;
            settings.recent_searches.clear();
            let _ = settings.save(&db);
            Value::Null
        }
        "app/getQueueInfo" => {
            let id = text(&args, 1);
            let (title, artwork_path) = if let Ok(parsed) = id.parse::<i64>() {
                match text(&args, 0).as_str() {
                    "album" => queries::album_by_id(&db, parsed)
                        .ok()
                        .flatten()
                        .map(|album| (album.title, album.cover_path.unwrap_or_default()))
                        .unwrap_or_default(),
                    "playlist" => queries::all_playlists(&db)
                        .ok()
                        .and_then(|list| list.into_iter().find(|item| item.id == parsed))
                        .map(|item| (item.name, item.cover_path.unwrap_or_default()))
                        .unwrap_or_default(),
                    "genre" => queries::genre_by_id(&db, parsed)
                        .ok()
                        .flatten()
                        .map(|genre| (genre.name, String::new()))
                        .unwrap_or_default(),
                    "artist" => queries::artist_by_id(&db, parsed)
                        .ok()
                        .flatten()
                        .map(|artist| (artist.name, artist.image_path.unwrap_or_default()))
                        .unwrap_or_default(),
                    _ => (String::new(), String::new()),
                }
            } else {
                (String::new(), String::new())
            };
            json!({ "title": title, "artworkPath": artwork_path })
        }

        // ------------------------------------------------ lyrics
        "app/getSongLyrics" => {
            let info = args.first().cloned().unwrap_or(Value::Null);
            let song_path = info
                .get("songPath")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            if song_path.is_empty() {
                Value::Null
            } else {
                let title = info
                    .get("songTitle")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let artist = info
                    .get("songArtists")
                    .and_then(Value::as_array)
                    .map(|list| {
                        list.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<&str>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                let lyrics = nari_core::lyrics::lyrics_for(
                    Path::new(&song_path),
                    &title,
                    &artist,
                    info.get("album").and_then(Value::as_str),
                    info.get("duration").and_then(Value::as_f64).unwrap_or(0.0),
                );
                match lyrics {
                    Some(lyrics) => lyrics_json(&lyrics),
                    None => Value::Null,
                }
            }
        }
        "app/saveLyricsToSong" => {
            let song_path = text(&args, 0);
            let text_value = args.get(1).cloned().unwrap_or(Value::Null);
            let raw = text_value
                .get("unparsedLyrics")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            if !song_path.is_empty() && !raw.is_empty() {
                let _ = nari_core::lyrics::save_lrc(Path::new(&song_path), &raw);
            }
            Value::Null
        }
        "app/getTranslatedLyrics"
        | "app/romanizeLyrics"
        | "app/convertLyricsToPinyin"
        | "app/convertLyricsToRomaja"
        | "app/resetLyrics" => Value::Null,

        // ------------------------------------------------ tags and metadata
        "app/getSongId3Tags" => Value::Null,
        "app/updateSongId3Tags" => Value::Null,
        "app/reParseSong" => {
            let path = text(&args, 0);
            if !path.is_empty() {
                let _ = scan::rescan_file(&db, Path::new(&path));
            }
            Value::Null
        }
        "app/isMetadataUpdatesPending" => json!(false),
        "app/searchSongMetadataResultsInInternet"
        | "app/fetchSongMetadataFromInternet"
        | "app/fetchSongInfoFromNet" => json!([]),

        // ------------------------------------------------ storage and app data
        "app/getStorageUsage" => {
            let metrics = library::storage_metrics(&db).map_err(error)?;
            let data = paths::data_dir();
            let app_data_size = dir_size(&data);
            let database_size = metrics.database_bytes;
            let artwork_cache = metrics.cover_bytes;
            let temp_artwork = dir_size(&data.join("temp_artworks"));
            let log_size = metrics.log_bytes;
            let total_artwork = artwork_cache + temp_artwork;
            let total_known = database_size + total_artwork + log_size;
            let exe = std::env::current_exe().ok();
            // GetDiskFreeSpaceExW wants a directory; a file path fails with 0.
            let exe_dir = exe
                .as_deref()
                .and_then(Path::parent)
                .map(Path::to_path_buf)
                .unwrap_or_else(|| Path::new(".").to_path_buf());
            let app_folder_size = dir_size(&exe_dir);
            let (root_size, free_space) = disk_space(&exe_dir);
            json!({
                "rootSizes": { "size": root_size, "freeSpace": free_space },
                "remainingSize": root_size.saturating_sub(app_folder_size),
                "appFolderSize": app_folder_size,
                "appDataSizes": {
                    "appDataSize": app_data_size,
                    "artworkCacheSize": artwork_cache,
                    "tempArtworkCacheSize": temp_artwork,
                    "totalArtworkCacheSize": total_artwork,
                    "logSize": log_size,
                    "databaseSize": database_size,
                    "totalKnownItemsSize": total_known,
                    "otherSize": app_data_size.saturating_sub(total_known),
                },
                "totalSize": app_data_size + app_folder_size,
                "generatedDate": iso_now(),
            })
        }
        "app/getDatabaseMetrics" => {
            let metrics = library::storage_metrics(&db).map_err(error)?;
            json!({ "databaseSize": metrics.database_bytes, "coverSize": metrics.cover_bytes })
        }
        "app/exportAppData" | "app/importAppData" | "app/compareEncryptedData" => Value::Null,
        "app/loginToLastFmInBrowser" => Value::Null,
        "app/getFolderLocation" => json!(paths::data_dir().to_string_lossy()),
        "app/toggleAutoLaunch" => Value::Null,
        "app/networkStatusChange" => Value::Null,
        "app/getAppLanguage" => Value::Null,
        "app/stopScreenSleeping" | "app/allowScreenSleeping" => Value::Null,
        "app/updateTraySingleClickBehavior" => Value::Null,
        "app/restartRenderer" | "app/restartApp" | "app/resetApp" => Value::Null,
        "app/setDiscordRpcActivity" => Value::Null,
        "app/incrementNoOfSongListens" => Value::Null,
        other => {
            eprintln!("nari: unhandled api channel {other}");
            Value::Null
        }
    };

    Ok(value)
}

fn from_js(value: Option<&Value>) -> Value {
    value.cloned().unwrap_or(Value::Null)
}

fn lyrics_json(lyrics: &nari_core::lyrics::Lyrics) -> Value {
    let parsed: Vec<Value> = lyrics
        .lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let next = lyrics
                .lines
                .get(index + 1)
                .map(|next| next.time_ms)
                .unwrap_or(line.time_ms + 5000);
            json!({
                "originalText": line.text,
                "translatedTexts": [],
                "isEnhancedSynced": false,
                "start": line.time_ms as f64 / 1000.0,
                "end": next as f64 / 1000.0,
            })
        })
        .collect();
    let raw = nari_core::lyrics::to_lrc(lyrics).unwrap_or_default();
    json!({
        "title": "",
        "source": lyrics.source,
        "lyricsType": if lyrics.synced { "SYNCED" } else { "UNSYNCED" },
        "lyrics": {
            "isSynced": lyrics.synced,
            "isRomanized": false,
            "isTranslated": false,
            "isReset": false,
            "parsedLyrics": parsed,
            "unparsedLyrics": raw,
        },
        "isOfflineLyricsAvailable": !lyrics.lines.is_empty(),
    })
}

fn open_url(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open").arg(url).spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(url).spawn()?;
    }
    Ok(())
}

pub fn open_path(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer").arg(path).spawn()?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open").arg(path).spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(path).spawn()?;
    }
    Ok(())
}
