// SPDX-License-Identifier: GPL-3.0-or-later

//! Change notifications for the library folders.
//!
//! The scan stays pull-based; this only says when pulling is worth it. Events
//! arrive in bursts (a copy is create plus write plus chmod), so they are
//! collected until the folder has been quiet for a moment and handed over as
//! one batch.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use notify::{RecursiveMode, Watcher};

/// How long the folders must be quiet before a batch is sent.
const QUIET: Duration = Duration::from_millis(1200);
/// A single burst larger than this is cut off; the rescan covers the rest.
const LIMIT: usize = 4096;

pub struct Watch {
    /// Dropping this stops the notifications; the debounce thread then ends
    /// on the disconnected channel.
    _watcher: notify::RecommendedWatcher,
    changed: Receiver<Vec<PathBuf>>,
}

impl Watch {
    /// Every path that changed since the last call, or `None` when nothing
    /// arrived.
    pub fn take_changes(&self) -> Option<Vec<PathBuf>> {
        self.changed.try_recv().ok()
    }
}

/// Watches each folder recursively. Returns `None` when no folder could be
/// watched, which is not an error worth a dialog: a scan still works.
pub fn start(folders: &[String]) -> Option<Watch> {
    let (raw_tx, raw_rx) = mpsc::channel::<PathBuf>();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        let Ok(event) = result else {
            return;
        };
        // A read of a file also reports an event on some platforms; only a
        // change of the folder's contents matters.
        if !matches!(
            event.kind,
            notify::EventKind::Create(_)
                | notify::EventKind::Modify(_)
                | notify::EventKind::Remove(_)
        ) {
            return;
        }
        for path in event.paths {
            if raw_tx.send(path).is_err() {
                return;
            }
        }
    })
    .ok()?;

    let mut watched = 0;
    for folder in folders {
        if watcher
            .watch(std::path::Path::new(folder), RecursiveMode::Recursive)
            .is_ok()
        {
            watched += 1;
        } else {
            log::warn!("watch: could not watch {folder}");
        }
    }
    if watched == 0 {
        return None;
    }

    let (tx, changed) = mpsc::channel();
    std::thread::spawn(move || {
        let mut pending: Vec<PathBuf> = Vec::new();
        loop {
            let wait = if pending.is_empty() {
                QUIET * 10
            } else {
                QUIET
            };
            match raw_rx.recv_timeout(wait) {
                Ok(path) => {
                    if pending.len() < LIMIT {
                        pending.push(path);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    if !pending.is_empty() {
                        pending.sort();
                        pending.dedup();
                        if tx.send(std::mem::take(&mut pending)).is_err() {
                            return;
                        }
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });

    Some(Watch {
        _watcher: watcher,
        changed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_is_reported() {
        let dir = std::env::temp_dir().join(format!("nari-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let watch = start(&[dir.to_string_lossy().to_string()]).expect("a watch on a fresh folder");

        std::fs::write(dir.join("song.flac"), b"x").unwrap();
        let mut seen: Vec<String> = Vec::new();
        // The batch waits for the folder to be quiet, so allow a few seconds.
        for _ in 0..160 {
            if let Some(batch) = watch.take_changes() {
                seen = batch
                    .iter()
                    .map(|path| path.to_string_lossy().to_lowercase())
                    .collect();
                if seen.iter().any(|path| path.ends_with("song.flac")) {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            seen.iter().any(|path| path.ends_with("song.flac")),
            "batch: {seen:?}"
        );
    }
}
