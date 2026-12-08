// SPDX-License-Identifier: GPL-3.0-or-later

//! The Tauri shell around `nari-core`: one command for the ported renderer's
//! data calls, and a small set of commands for audio transport. Decoding,
//! equalising and gapless playback stay inside libmpv.

mod api;
mod convert;
mod ui_state;

use std::sync::Mutex;

use nari_core::{paths, queries, settings::Settings, Database};
use nari_core::player::Player;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AppState {
    pub db: Mutex<Database>,
    pub player: Mutex<Option<Player>>,
    pub settings: Mutex<Settings>,
    pub current_song: Mutex<Option<i64>>,
    pub volume: Mutex<f64>,
}

pub fn remember_song(app: &AppHandle, id: i64) {
    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(mut current) = state.current_song.lock() {
            *current = Some(id);
        }
    }
}

#[tauri::command]
fn player_load(
    app: AppHandle,
    state: State<'_, AppState>,
    song_id: i64,
    autoplay: bool,
) -> Result<(), String> {
    let path = {
        let db = state.db.lock().map_err(|error| error.to_string())?;
        queries::song_by_id(&db, song_id)
            .map_err(|error| error.to_string())?
            .map(|song| song.path)
            .ok_or_else(|| format!("song {song_id} is not in the library"))?
    };

    {
        let mut guard = state.player.lock().map_err(|error| error.to_string())?;
        if guard.is_none() {
            let player = Player::new().map_err(|error| error.to_string())?;
            let settings = state.settings.lock().map_err(|error| error.to_string())?;
            let volume = *state
                .volume
                .lock()
                .map_err(|error| error.to_string())?;
            let _ = player.set_volume(volume * 100.0);
            let gains: Vec<f64> = settings
                .equalizer
                .bands
                .iter()
                .map(|gain| *gain as f64)
                .collect();
            let _ = player.set_equalizer(&gains);
            let _ = player.set_gapless(settings.gapless);
            *guard = Some(player);
        }
        let player = guard.as_ref().expect("player was just created");
        player
            .play(std::path::Path::new(&path))
            .map_err(|error| error.to_string())?;
        if !autoplay {
            let _ = player.pause();
        }
    }

    remember_song(&app, song_id);
    Ok(())
}

#[tauri::command]
fn player_command(
    state: State<'_, AppState>,
    action: String,
    value: Option<f64>,
) -> Result<Option<Value>, String> {
    let guard = state.player.lock().map_err(|error| error.to_string())?;
    let Some(player) = guard.as_ref() else {
        return Ok(None);
    };
    match action.as_str() {
        "play" => player.resume().map_err(|error| error.to_string())?,
        "pause" => player.pause().map_err(|error| error.to_string())?,
        "toggle" => player.toggle().map_err(|error| error.to_string())?,
        "stop" => player.stop().map_err(|error| error.to_string())?,
        "seek" => player
            .seek_to(value.unwrap_or(0.0))
            .map_err(|error| error.to_string())?,
        "volume" => {
            let volume = value.unwrap_or(100.0).clamp(0.0, 100.0);
            player
                .set_volume(volume)
                .map_err(|error| error.to_string())?;
            if let Ok(mut stored) = state.volume.lock() {
                *stored = volume / 100.0;
            }
        }
        "rate" => player
            .set_rate(value.unwrap_or(1.0))
            .map_err(|error| error.to_string())?,
        other => return Err(format!("unknown player command {other}")),
    }
    Ok(None)
}

#[tauri::command]
fn player_set_equalizer(state: State<'_, AppState>, gains: Vec<f64>) -> Result<(), String> {
    let mut settings = state.settings.lock().map_err(|error| error.to_string())?;
    for (index, gain) in gains.iter().take(10).enumerate() {
        settings.equalizer.bands[index] = *gain as f32;
    }
    settings.equalizer.enabled = gains.iter().any(|gain| *gain != 0.0);
    if let Some(player) = state.player.lock().map_err(|error| error.to_string())?.as_ref() {
        player
            .set_equalizer(&gains)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn player_status(state: State<'_, AppState>) -> Value {
    let status = state
        .player
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|player| player.status()));
    match status {
        Some(status) => json!({
            "path": status.path,
            "playing": matches!(status.state, nari_ipc::PlayerState::Playing),
            "paused": matches!(status.state, nari_ipc::PlayerState::Paused),
            "position": status.position_secs,
            "duration": status.duration_secs,
            "volume": status.volume,
        }),
        None => json!({
            "path": Value::Null,
            "playing": false,
            "paused": false,
            "position": 0,
            "duration": 0,
            "volume": 100,
        }),
    }
}

fn main() {
    let _ = paths::ensure_dirs();
    let db = Database::open().expect("the Nari database could not be opened");
    let settings = Settings::load(&db).unwrap_or_default();
    let volume = settings.volume;

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            db: Mutex::new(db),
            player: Mutex::new(None),
            settings: Mutex::new(settings),
            current_song: Mutex::new(None),
            volume: Mutex::new(volume),
        })
        .invoke_handler(tauri::generate_handler![
            api::api_call,
            player_load,
            player_command,
            player_set_equalizer,
            player_status
        ])
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let handle = window.app_handle().clone();
                window.on_window_event(move |event| {
                    let name = match event {
                        // The hidden mini-player window would otherwise keep the
                        // process alive after the main window closes, and libmpv
                        // would keep playing with no window on screen.
                        tauri::WindowEvent::CloseRequested { .. } => {
                            shutdown_player(&handle);
                            handle.exit(0);
                            return;
                        }
                        tauri::WindowEvent::Focused(true) => "app/focused",
                        tauri::WindowEvent::Focused(false) => "app/blurred",
                        _ => return,
                    };
                    let _ = handle.emit(name, ());
                });
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Nari")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                shutdown_player(app);
            }
        });
}

/// Stops libmpv before the process goes away. Dropping the player alone is not
/// enough: the audio thread outlives the window while the event loop is still
/// draining.
fn shutdown_player(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let player = state.player.lock().ok().and_then(|mut guard| guard.take());
    if let Some(player) = player {
        let _ = player.stop();
    }
}
