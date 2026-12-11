// SPDX-License-Identifier: GPL-3.0-or-later

//! Navigation, the page stack, and the open-file request.

use super::*;

impl State {
    pub fn navigate(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        self.save_view();
        self.back.push(self.page);
        self.forward.clear();
        self.page = page;
        // Each page keeps its own scroll offset in Nora; here a fresh grid
        // avoids showing a detail list scrolled to the middle.
        self.detail_grid = GridState::new(0);
        self.restore_view();
    }

    pub fn go_back(&mut self) {
        if let Some(previous) = self.back.pop() {
            self.save_view();
            self.forward.push(self.page);
            self.page = previous;
            self.restore_view();
        }
    }

    pub fn go_forward(&mut self) {
        if let Some(next) = self.forward.pop() {
            self.save_view();
            self.back.push(self.page);
            self.page = next;
            self.restore_view();
        }
    }

    /// Stores the sort and filter of the page being left, so the next visit to
    /// that view starts where the user left it.
    pub fn save_view(&mut self) {
        if !self.page.remembers_view() {
            return;
        }
        let key = self.page.view_key();
        let sort = if self.page.sorts_tiles() {
            self.tile_order.key().to_string()
        } else {
            format!(
                "{}:{}",
                self.sort.field.key(),
                if self.sort.descending { "desc" } else { "asc" }
            )
        };
        let filter = self.filter.key().to_string();
        let sort_changed = self.settings.per_view_sort.get(key) != Some(&sort);
        let filter_changed = self.settings.per_view_filter.get(key) != Some(&filter);
        if sort_changed {
            self.settings.per_view_sort.insert(key.to_string(), sort);
        }
        if filter_changed {
            self.settings
                .per_view_filter
                .insert(key.to_string(), filter);
        }
        if sort_changed || filter_changed {
            self.save_settings();
        }
    }

    pub fn restore_view(&mut self) {
        if !self.page.remembers_view() {
            return;
        }
        let key = self.page.view_key();
        if let Some(raw) = self.settings.per_view_sort.get(key).cloned() {
            let (field, direction) = raw.split_once(':').unwrap_or((raw.as_str(), "asc"));
            if self.page.sorts_tiles() {
                self.tile_order = TileOrder::from_key(field).unwrap_or_default();
            } else if let Some(field) = SortField::from_key(field) {
                self.sort.field = field;
                self.sort.descending = direction == "desc";
            }
        }
        if let Some(raw) = self.settings.per_view_filter.get(key) {
            if let Some(filter) = Filter::from_key(raw) {
                self.filter = filter;
            }
        }
    }

    /// The sidebar page named by `default_page`. Only the top-level entries are
    /// valid targets; anything else keeps Home.
    pub(crate) fn start_page(name: &str) -> Option<Page> {
        Page::NAV
            .iter()
            .map(|(page, label, _)| (*page, *label))
            .find(|(_, label)| label.eq_ignore_ascii_case(name.trim()))
            .map(|(page, _)| page)
    }

    /// Opens a link in the system browser.
    pub fn open_url(&mut self, url: &str) {
        #[cfg(windows)]
        let spawned = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
        #[cfg(target_os = "macos")]
        let spawned = std::process::Command::new("open").arg(url).spawn();
        #[cfg(all(not(windows), not(target_os = "macos")))]
        let spawned = std::process::Command::new("xdg-open").arg(url).spawn();
        if let Err(error) = spawned {
            self.toast(format!("Could not open the browser: {error}"));
        }
    }

    /// Picks up a file another launch handed over through the request file.
    pub fn poll_open_request(&mut self) {
        if let Some(target) = nari_core::associate::take_request() {
            self.open_request = Some(target);
        }
    }

    /// Plays the file a launch or a `nari://` link named. Only a file the
    /// library already knows can be played: an unknown path has no tag row to
    /// show, and importing it silently would add its folder behind the user's
    /// back.
    pub fn apply_open_request(&mut self) {
        let Some(target) = self.open_request.take() else {
            return;
        };
        let Some(path) = nari_core::associate::open_target(&target) else {
            return;
        };
        #[cfg(windows)]
        let wanted = path.replace('/', "\\").to_lowercase();
        #[cfg(not(windows))]
        let wanted = path.to_lowercase();
        let id = self
            .library
            .songs
            .iter()
            .find(|song| song.path.to_lowercase() == wanted)
            .map(|song| song.id);
        match id {
            Some(id) => {
                let ids: Vec<i64> = self.library.songs.iter().map(|song| song.id).collect();
                self.play_from(&ids, id);
            }
            None => self.toast("That file is not in the library; add its folder in Settings"),
        }
    }
}
