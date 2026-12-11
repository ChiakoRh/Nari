// SPDX-License-Identifier: GPL-3.0-or-later

//! One task that runs off the UI thread and answers once.
//!
//! Eight features used to spell out the same four lines - a channel, a receiver
//! field on `State`, a `thread::spawn` and a poll arm - and each of them had to
//! remember that a worker can die before it sends. The photo picker forgot, and
//! its dialog sat on "searching" for good. The type below carries the thread and
//! the channel, and makes a dead worker a case the caller has to answer.

use std::sync::mpsc::{self, Receiver};

/// The receiving half of a task on its own thread.
pub struct Job<T> {
    rx: Receiver<T>,
}

impl<T: Send + 'static> Job<T> {
    pub fn spawn(work: impl FnOnce() -> T + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        Self { rx }
    }

    /// `None` while the task runs. `Some(Err(()))` means the thread ended
    /// without sending, so whatever was waiting has to stop waiting.
    pub fn poll(&self) -> Option<Result<T, ()>> {
        match self.rx.try_recv() {
            Ok(value) => Some(Ok(value)),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(())),
        }
    }
}
