// SPDX-License-Identifier: GPL-3.0-or-later

//! The GitHub release check and the staged update prompt.

use super::*;

impl State {
    /// Asks GitHub for the newest release without blocking a frame.
    pub fn check_for_update(&mut self, announce: bool) {
        if self.update_rx.is_some() {
            return;
        }
        self.update_announce = announce;
        self.update_status = UpdateStatus::Checking;
        self.update_rx = Some(Job::spawn(|| {
            nari_core::update::check(env!("CARGO_PKG_VERSION")).map_err(|error| error.to_string())
        }));
    }

    pub fn poll_update(&mut self) {
        let Some(job) = &self.update_rx else {
            return;
        };
        let announce = self.update_announce;
        match job.poll() {
            Some(Ok(Ok(release))) => {
                self.update_rx = None;
                self.online = true;
                self.update_announce = false;
                match release {
                    Some(release) => {
                        self.toast(format!("Nari {} is available", release.version));
                        self.update_status = UpdateStatus::Available(release);
                    }
                    None => {
                        if announce {
                            self.toast("Nari is up to date");
                        }
                        self.update_status = UpdateStatus::Current;
                    }
                }
            }
            Some(Ok(Err(message))) => {
                self.update_rx = None;
                self.online = false;
                self.update_announce = false;
                if announce {
                    self.toast(format!("Update check failed: {message}"));
                }
                self.update_status = UpdateStatus::Failed(message);
            }
            None => {}
            Some(Err(())) => {
                self.update_rx = None;
                self.update_announce = false;
            }
        }
    }

    /// Starts the once-per-launch check.
    pub fn start_update_check(&mut self) {
        if self.update_checked {
            return;
        }
        self.update_checked = true;
        self.check_for_update(false);
    }
}
