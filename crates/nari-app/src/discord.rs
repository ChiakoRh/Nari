// SPDX-License-Identifier: GPL-3.0-or-later

//! Discord Rich Presence over the local IPC socket.
//!
//! Discord listens on `\\.\pipe\discord-ipc-N` and speaks a length-prefixed
//! JSON protocol, so this needs no crate. The connection lives on its own
//! thread: a missing Discord must never cost the interface a frame.

use std::io::Write;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use serde_json::json;

#[derive(Debug, Clone, PartialEq)]
pub struct Presence {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub started_at: i64,
}

struct Update {
    client_id: Option<String>,
    presence: Option<Presence>,
}

pub struct Discord {
    tx: Sender<Update>,
    last_sent: Option<(Option<String>, Option<Presence>)>,
}

impl Discord {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel::<Update>();
        std::thread::spawn(move || {
            let mut connected: Option<std::fs::File> = None;
            let mut shown: Option<Presence> = None;
            let mut connection_client: Option<String> = None;
            loop {
                let mut update = match rx.recv_timeout(Duration::from_secs(5)) {
                    Ok(update) => update,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        // A stale pipe is only noticed by writing, so the tick
                        // keeps a dropped Discord from breaking the next track.
                        if let Some(file) = connected.as_mut() {
                            if write_frame(file, 1, &json!({"cmd": "PING"})).is_err() {
                                connected = None;
                            }
                        }
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                };

                let wanted = update.client_id.take().filter(|id| !id.trim().is_empty());
                if wanted != connection_client {
                    connected = None;
                    connection_client = wanted.clone();
                    shown = None;
                }
                let Some(client_id) = wanted else {
                    connected = None;
                    continue;
                };

                if connected.is_none() {
                    connected = connect(&client_id);
                }
                let Some(file) = connected.as_mut() else {
                    continue;
                };

                if update.presence == shown {
                    continue;
                }
                let activity = update.presence.as_ref().map(|presence| {
                    json!({
                        "details": presence.title,
                        "state": presence.artist,
                        "timestamps": {"start": presence.started_at},
                        "assets": {
                            "large_text": presence.album,
                        },
                    })
                });
                let frame = json!({
                    "cmd": "SET_ACTIVITY",
                    "args": {"pid": std::process::id(), "activity": activity},
                    "nonce": format!("{}", std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or(0)),
                });
                if write_frame(file, 1, &frame).is_err() {
                    connected = None;
                    continue;
                }
                shown = update.presence;
            }
        });
        Self {
            tx,
            last_sent: None,
        }
    }

    /// Sends the current track when it differs from the last one sent. Called
    /// every frame, so the comparison has to be cheap.
    pub fn update(&mut self, settings: &nari_core::settings::Settings, presence: Option<Presence>) {
        let client_id = settings
            .discord_client_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .map(str::to_string);
        let wanted = if settings.discord_rpc { presence } else { None };
        let signature = (client_id.clone(), wanted.clone());
        if self.last_sent.as_ref() == Some(&signature) {
            return;
        }
        self.last_sent = Some(signature);
        let _ = self.tx.send(Update {
            client_id,
            presence: wanted,
        });
    }
}

fn write_frame(
    file: &mut std::fs::File,
    op: u32,
    value: &serde_json::Value,
) -> std::io::Result<()> {
    let body = value.to_string();
    let mut message = Vec::with_capacity(8 + body.len());
    message.extend_from_slice(&op.to_le_bytes());
    message.extend_from_slice(&(body.len() as u32).to_le_bytes());
    message.extend_from_slice(body.as_bytes());
    file.write_all(&message)?;
    file.flush()
}

fn connect(client_id: &str) -> Option<std::fs::File> {
    for index in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{index}");
        let Ok(mut file) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
        else {
            continue;
        };
        let handshake = json!({"v": 1, "client_id": client_id});
        if write_frame(&mut file, 0, &handshake).is_ok() {
            log::info!("discord rich presence connected on ipc {index}");
            return Some(file);
        }
    }
    None
}
