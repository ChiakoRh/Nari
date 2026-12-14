// SPDX-License-Identifier: GPL-3.0-or-later

//! The library view: loading from the database, the song lists, rows and jobs.

use super::*;

impl State {
    /// Loads every library list and opens the player once.
    pub fn load(&mut self, ui: &mut ryuko::Ui) {
        // Finishes a deferred slider write once the control has stopped moving.
        self.flush_settings();
        if !self.library.loaded {
            self.library.loaded = true;
            if let Ok(db) = Database::open() {
                self.library.songs = queries::all_songs(&db).unwrap_or_default();
                self.library.artists = queries::all_artists(&db).unwrap_or_default();
                self.library.albums = queries::all_albums(&db).unwrap_or_default();
                self.library.genres = queries::all_genres(&db).unwrap_or_default();
                self.library.folders = queries::all_folders(&db).unwrap_or_default();
                self.library.playlists = queries::all_playlists(&db).unwrap_or_default();
                self.library.smart = nari_core::smart::all(&db).unwrap_or_default();
                self.library.recent = queries::recently_played(&db, 30).unwrap_or_default();
                self.library.most_played = queries::most_played(&db, 30).unwrap_or_default();
                self.settings = Settings::load(&db).unwrap_or_default();
                self.lastfm_key = ryuko::TextBuffer::new(
                    &self
                        .settings
                        .lastfm_key
                        .clone()
                        .unwrap_or_default()
                        .replace('\n', " | "),
                );
                self.discord_id = ryuko::TextBuffer::new(
                    &self.settings.discord_client_id.clone().unwrap_or_default(),
                );
                self.db = Some(db);
                self.restore_view();
                // Covers scanned before the six swatches or the rule's
                // measurements existed only carry one accent; fill them in once,
                // off the UI thread.
                let missing = self
                    .db
                    .as_ref()
                    .and_then(|db| {
                        db.conn
                            .query_row(
                                "SELECT count(*) FROM songs
                                 WHERE (palette IS NULL OR palette_meta IS NULL)
                                   AND cover_path IS NOT NULL",
                                [],
                                |row| row.get::<_, i64>(0),
                            )
                            .ok()
                    })
                    .unwrap_or(0);
                if missing > 0 {
                    self.spawn_quiet_job(move || {
                        let Ok(db) = Database::open() else {
                            return String::new();
                        };
                        match nari_core::artwork::backfill_palettes(&db, 5000) {
                            Ok(done) => format!("Cover colours read: {done}"),
                            Err(error) => format!("Cover colours failed: {error}"),
                        }
                    });
                }
            }

            if !self.autostart_applied {
                self.autostart_applied = true;
                if let Err(error) = nari_core::autostart::set(self.settings.auto_launch) {
                    log::warn!("autostart: {error}");
                }
            }

            // A single instance per session, and never over a page that the
            // screenshot aid asked for.
            if !self.start_page_done {
                self.start_page_done = true;
                if std::env::var_os("NARI_PAGE").is_none() {
                    if let Some(page) = Self::start_page(&self.settings.default_page) {
                        self.page = page;
                    }
                }
            }

            self.song_grid = GridState::new(self.library.songs.len());

            for song in &self.library.songs {
                if let Some(path) = self.library.cover_path(song) {
                    if !self.covers.contains_key(path) {
                        match ui.image_load(path) {
                            Some((texture, _, _)) => {
                                self.covers.insert(path.to_string(), texture);
                            }
                            None => log::warn!("image_load failed for {path}"),
                        }
                    }
                }
            }
            log::info!(
                "{} songs, {} cover textures",
                self.library.songs.len(),
                self.covers.len()
            );
            for artist in &self.library.artists {
                if let Some(path) = &artist.image_path {
                    if let Some((texture, _, _)) = ui.image_load(path) {
                        self.artist_covers.insert(artist.id, texture);
                    }
                }
            }
            for playlist in &self.library.playlists {
                if let Some(path) = &playlist.cover_path {
                    if let Some((texture, _, _)) = ui.image_load(path) {
                        self.playlist_covers.insert(playlist.id, texture);
                    }
                }
            }
            self.refresh_accent();
            self.sync_watch();
        }

        if self.player.is_none() {
            if let Ok(player) = Player::new() {
                let _ = player.set_volume(self.settings.volume);
                let _ = player.set_replaygain(&self.settings.replaygain);
                let _ = player.set_gapless(self.settings.gapless);
                let _ = player.set_rate(self.settings.playback_rate);
                if self.settings.equalizer.enabled {
                    let gains: Vec<f64> = self
                        .settings
                        .equalizer
                        .bands
                        .iter()
                        .map(|band| *band as f64)
                        .collect();
                    let _ = player.set_equalizer(&gains);
                }
                self.player = Some(player);
                self.volume = self.settings.volume;
                self.theme = match self.settings.theme {
                    nari_core::settings::Theme::Light => ryuko::ThemeChoice::Light,
                    nari_core::settings::Theme::Dark => ryuko::ThemeChoice::Dark,
                    nari_core::settings::Theme::System => ryuko::ThemeChoice::System,
                };
            }
        }

        if !self.resume_restored {
            self.resume_restored = true;
            // The screenshot aid starts from an empty player; a restored pause
            // point would make every capture show the same old track.
            if std::env::var_os("NARI_DEMO").is_none() {
                self.restore_resume();
            }
        }

        if !self.artists_fetched
            && self
                .library
                .artists
                .iter()
                .any(|artist| artist.image_path.is_none())
        {
            self.artists_fetched = true;
            self.fetch_missing_artist_images();
        }
    }

    /// Re-reads the playlist list after a write, so a rename, delete, cover or
    /// import shows up without reloading the whole library.
    pub fn refresh_playlists(&mut self) {
        let Some(db) = self.db.as_ref() else {
            return;
        };
        self.library.playlists = queries::all_playlists(db).unwrap_or_default();
    }

    /// Reloads every list and any artwork that appeared since the last load.
    pub fn reload(&mut self, ui: &mut ryuko::Ui) {
        let Some(db) = &self.db else {
            return;
        };
        self.library.songs = queries::all_songs(db).unwrap_or_default();
        self.library.artists = queries::all_artists(db).unwrap_or_default();
        self.library.albums = queries::all_albums(db).unwrap_or_default();
        self.library.genres = queries::all_genres(db).unwrap_or_default();
        self.library.folders = queries::all_folders(db).unwrap_or_default();
        self.library.playlists = queries::all_playlists(db).unwrap_or_default();
        self.library.smart = nari_core::smart::all(db).unwrap_or_default();
        self.library.recent = queries::recently_played(db, 30).unwrap_or_default();
        self.library.most_played = queries::most_played(db, 30).unwrap_or_default();
        self.song_grid = GridState::new(self.library.songs.len());

        for artist in &self.library.artists {
            if let Some(path) = &artist.image_path {
                if let std::collections::hash_map::Entry::Vacant(entry) =
                    self.artist_covers.entry(artist.id)
                {
                    if let Some((texture, _, _)) = ui.image_load(path) {
                        entry.insert(texture);
                    }
                }
            }
        }
        self.refresh_accent();
        self.sync_watch();
    }

    /// A reload must not steal the palette from the track that is playing.
    /// Fetching artwork or editing tags reloads every song, and `pick_accent`
    /// would otherwise choose some other cover's colour.
    pub(crate) fn refresh_accent(&mut self) {
        let playing = self
            .now_playing()
            .and_then(|song| song.accent.as_deref())
            .and_then(crate::theme::parse_hex);
        self.palette = self
            .now_playing()
            .and_then(|song| song.palette.as_deref())
            .map(nari_core::palette::decode);
        self.palette_meta = self
            .now_playing()
            .and_then(|song| song.palette_meta.as_deref())
            .and_then(nari_core::palette::decode_meta);
        self.accent = playing.or_else(|| crate::theme::pick_accent(&self.library.songs));
    }

    pub fn now_playing(&self) -> Option<&Song> {
        self.now_path
            .as_deref()
            .and_then(|path| self.library.songs.iter().find(|song| song.path == path))
    }

    /// Artwork for a song, shared between songs that carry the same picture.
    pub fn cover(&self, song: &Song) -> Option<Texture> {
        let path = self.library.cover_path(song)?;
        self.covers.get(path).copied()
    }

    pub(crate) fn song_path(&self, song_id: i64) -> Option<String> {
        self.library.song(song_id).map(|song| song.path.clone())
    }

    /// The song the tag form is editing, or the one playing when no form is
    /// open.
    pub(crate) fn song_for_edit(&self) -> i64 {
        self.tag_form
            .as_ref()
            .map(|form| form.song_id)
            .or_else(|| self.now_playing().map(|song| song.id))
            .unwrap_or_default()
    }

    pub fn toggle_favorite(&mut self, song_id: i64) {
        let Some(song) = self.library.song(song_id).cloned() else {
            return;
        };
        let value = !song.is_favorite;
        self.write(
            |db| queries::set_favorite(db, song_id, value),
            "save the favorite",
        );
        if let Some(entry) = self.library.songs.iter_mut().find(|s| s.id == song_id) {
            entry.is_favorite = value;
        }
    }

    /// Nora lets an artist carry the same heart a song does; the flag already
    /// lived in the schema and in `Artist`, only the toggle was missing.
    pub fn toggle_artist_favorite(&mut self, artist_id: i64) {
        let Some(artist) = self.library.artist(artist_id).cloned() else {
            return;
        };
        let value = !artist.is_favorite;
        self.write(
            |db| queries::set_artist_favorite(db, artist_id, value),
            "save the artist favorite",
        );
        if let Some(entry) = self.library.artists.iter_mut().find(|a| a.id == artist_id) {
            entry.is_favorite = value;
        }
    }

    /// Appends every id to the queue. Returns how many had a path.
    pub fn queue_ids(&mut self, ids: &[i64]) -> usize {
        let mut added = 0;
        let mut appended = Vec::new();
        for id in ids {
            if let Some(path) = self.song_path(*id) {
                let entry = nari_core::queue::QueueEntry { song_id: *id, path };
                self.queue.append(entry.clone());
                appended.push(entry);
                added += 1;
            }
        }
        if added > 0 {
            self.extend_mpv_queue(&appended);
        }
        added
    }

    /// Sets the favourite flag on a group and returns how many actually
    /// changed, so a mixed selection reports the truth.
    pub fn favorite_ids(&mut self, ids: &[i64], value: bool) -> usize {
        let mut changed = 0;
        for id in ids {
            let Some(song) = self.library.song(*id).cloned() else {
                continue;
            };
            if song.is_favorite == value {
                continue;
            }
            self.write(
                |db| queries::set_favorite(db, *id, value),
                "save the favorite",
            );
            if let Some(entry) = self.library.songs.iter_mut().find(|song| song.id == *id) {
                entry.is_favorite = value;
            }
            changed += 1;
        }
        changed
    }

    /// Same for the blacklist flag, which is why a blacklisted row can be
    /// brought back in a group too.
    pub fn blacklist_ids(&mut self, ids: &[i64], value: bool) -> usize {
        let mut changed = 0;
        for id in ids {
            let Some(song) = self.library.song(*id).cloned() else {
                continue;
            };
            if song.is_blacklisted == value {
                continue;
            }
            self.write(
                |db| nari_core::library::set_song_blacklisted(db, *id, value),
                "save the blacklist flag",
            );
            if let Some(entry) = self.library.songs.iter_mut().find(|song| song.id == *id) {
                entry.is_blacklisted = value;
            }
            changed += 1;
        }
        changed
    }

    /// What a row menu asked for. The song list reports the intent and this
    /// decides what it touches, so the widget does not reach into the database.
    pub fn apply_row_action(&mut self, ui: &mut Ui, action: RowAction, song_id: i64, ids: &[i64]) {
        match action {
            RowAction::Play => self.play_from(ids, song_id),
            RowAction::PlayNext => {
                self.play_next_song(song_id);
                self.toast("Playing next");
            }
            RowAction::Queue => {
                let added = self.queue_ids(&[song_id]);
                if added == 0 {
                    self.toast("That song is no longer in the library");
                } else {
                    self.toast("Added to queue");
                }
            }
            RowAction::Favorite => self.toggle_favorite(song_id),
            RowAction::Info => self.navigate(Page::SongInfo(song_id)),
            RowAction::Album => {
                let album_id = self
                    .library
                    .song(song_id)
                    .and_then(|song| self.library.album_of(song))
                    .map(|album| album.id);
                if let Some(album_id) = album_id {
                    self.navigate(Page::AlbumInfo(album_id));
                }
            }
            RowAction::Reparse => {
                if let Some(path) = self.song_path(song_id) {
                    self.write(
                        |db| {
                            nari_core::scan::rescan_file(db, std::path::Path::new(&path))
                                .map(|_| ())
                        },
                        "re-read the file",
                    );
                }
                self.reload(ui);
                self.toast("Song re-read");
            }
            RowAction::Blacklist(value) => {
                self.write(
                    |db| nari_core::library::set_song_blacklisted(db, song_id, value),
                    "save the blacklist flag",
                );
                if let Some(entry) = self.library.songs.iter_mut().find(|s| s.id == song_id) {
                    entry.is_blacklisted = value;
                }
            }
            RowAction::AddToPlaylist => self.add_to_playlist_song = Some(song_id),
            RowAction::Artist => {
                let artist = self
                    .library
                    .song(song_id)
                    .and_then(|song| song.artists.first().cloned());
                let artist_id = artist.and_then(|artist| {
                    self.library
                        .artists
                        .iter()
                        .find(|entry| entry.name == artist)
                        .map(|entry| entry.id)
                });
                if let Some(artist_id) = artist_id {
                    self.navigate(Page::ArtistInfo(artist_id));
                }
            }
            RowAction::EditTags => self.navigate(Page::SongEdit(song_id)),
            RowAction::ShowInExplorer => {
                if let Some(path) = self.song_path(song_id) {
                    if let Err(error) = nari_core::paths::reveal_file(std::path::Path::new(&path)) {
                        self.toast(format!("Could not show the file: {error}"));
                    }
                }
            }
            RowAction::SaveArtwork => {
                if self
                    .library
                    .song(song_id)
                    .and_then(|song| song.cover_path.as_ref())
                    .is_some()
                {
                    self.artwork_save_for = Some(song_id);
                } else {
                    self.toast("This track has no artwork to save");
                }
            }
            RowAction::DeleteFile => self.delete_song = Some(song_id),
            RowAction::Delete => {
                self.write(|db| queries::delete_song(db, song_id), "remove the song");
                self.library.songs.retain(|song| song.id != song_id);
                let playing = self.now_playing().map(|song| song.id) == Some(song_id);
                if playing {
                    if let Some(player) = self.player.as_ref() {
                        let _ = player.stop();
                    }
                    self.now_path = None;
                    self.playing = false;
                }
                self.forget_in_queue(song_id);
                self.toast("Removed from the library");
            }
        }
    }

    /// Re-reads the history behind the statistics page, at most every few
    /// seconds.
    pub fn refresh_stats(&mut self) {
        if self.stats.is_some() && self.stats_at.elapsed() < std::time::Duration::from_secs(5) {
            return;
        }
        let Some(db) = &self.db else {
            return;
        };
        let Ok(totals) = nari_core::stats::totals(db) else {
            return;
        };
        self.stats = Some(StatsData {
            totals,
            daily: nari_core::stats::daily_plays_window(db, 30).unwrap_or_default(),
            hours: nari_core::stats::hour_histogram(db).unwrap_or([0; 24]),
            // Six rows per list: eight pushes the columns past the bottom of
            // a 760 pixel window and the page has to scroll for nothing.
            artists: nari_core::stats::top_artists(db, 5).unwrap_or_default(),
            albums: nari_core::stats::top_albums(db, 5).unwrap_or_default(),
            genres: nari_core::stats::top_genres(db, 5).unwrap_or_default(),
        });
        self.stats_at = std::time::Instant::now();
    }

    pub fn play_album(&mut self, album_id: i64) {
        let songs = self
            .db
            .as_ref()
            .and_then(|db| queries::album_songs(db, album_id).ok())
            .unwrap_or_default();
        let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
        if let Some(first) = ids.first().copied() {
            self.play_from(&ids, first);
        }
    }

    pub fn play_artist(&mut self, artist_id: i64) {
        let songs = self
            .db
            .as_ref()
            .and_then(|db| queries::artist_songs(db, artist_id).ok())
            .unwrap_or_default();
        let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
        if let Some(first) = ids.first().copied() {
            self.play_from(&ids, first);
        }
    }

    pub fn play_playlist(&mut self, playlist_id: i64) {
        let songs = self
            .db
            .as_ref()
            .and_then(|db| queries::playlist_songs(db, playlist_id).ok())
            .unwrap_or_default();
        let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
        if let Some(first) = ids.first().copied() {
            self.play_from(&ids, first);
        }
    }

    /// Tracks sharing artists or genres with this one, for the song page.
    pub fn similar_songs(&self, song_id: i64, limit: i64) -> Vec<Song> {
        self.db
            .as_ref()
            .and_then(|db| nari_core::stats::similar_songs(db, song_id, limit).ok())
            .unwrap_or_default()
    }

    /// Ignores a folder, or brings it back with a rescan. The job's
    /// completion reloads every list.
    pub fn ignore_folder(&mut self, folder_id: i64, value: bool) {
        let name = if value {
            "Ignoring folder"
        } else {
            "Including folder"
        };
        self.spawn_job(name, move || {
            let result = (|| -> nari_core::Result<String> {
                let db = Database::open()?;
                let removed = nari_core::library::set_folder_blacklisted(&db, folder_id, value)?;
                if value {
                    return Ok(format!("Folder ignored: {removed} tracks left the library"));
                }
                let path = queries::all_folders(&db)?
                    .into_iter()
                    .find(|folder| folder.id == folder_id)
                    .map(|folder| folder.path);
                match path {
                    Some(path) => {
                        let summary = nari_core::scan::scan_folder(
                            &db,
                            std::path::Path::new(&path),
                            nari_core::DEFAULT_MUSIC_EXTENSIONS,
                        )?;
                        Ok(format!("Folder included: {} tracks back", summary.added))
                    }
                    None => Ok("Folder included".to_string()),
                }
            })();
            result.unwrap_or_else(|error| format!("Folder change failed: {error}"))
        });
    }

    pub fn scan_folder(&mut self, path: String) {
        self.spawn_job("Scanning", move || {
            let result = (|| -> nari_core::Result<nari_core::scan::ScanSummary> {
                let db = Database::open()?;
                nari_core::scan::scan_folder(
                    &db,
                    std::path::Path::new(&path),
                    nari_core::DEFAULT_MUSIC_EXTENSIONS,
                )
            })();
            match result {
                Ok(summary) => format!(
                    "Scan done: {} added, {} updated, {} removed",
                    summary.added, summary.updated, summary.removed
                ),
                Err(error) => format!("Scan failed: {error}"),
            }
        });
    }

    /// Starts watching the folders that are not ignored. Changes made outside
    /// Nari then reach the library without a manual scan. Called after a reload
    /// as well, because a folder added or ignored since changes the set.
    fn sync_watch(&mut self) {
        let folders: Vec<String> = self
            .library
            .folders
            .iter()
            .filter(|folder| !folder.is_blacklisted)
            .map(|folder| folder.path.clone())
            .collect();
        if folders == self.watch_roots {
            return;
        }
        self.watch_roots = folders.clone();
        self.watch = if folders.is_empty() {
            None
        } else {
            nari_core::watch::start(&folders)
        };
        if self.watch.is_none() && !folders.is_empty() {
            log::warn!("watch: no folder could be watched; scans stay manual");
        }
        // Paths from a watcher that no longer exists are not worth a rescan.
        self.watch_pending.clear();
    }

    /// Turns a change batch into one rescan per affected folder. The scan
    /// already handles new, changed and deleted files, so nothing is acted on
    /// per path.
    pub fn poll_watch(&mut self) {
        let Some(watch) = &self.watch else {
            return;
        };
        while let Some(batch) = watch.take_changes() {
            self.watch_pending.extend(batch);
        }
        // A user's own scan or export matters more than the watcher's, so a
        // batch waits while a job is in flight.
        if self.watch_pending.is_empty() || !self.job_rxs.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.watch_pending);
        let mut roots: Vec<String> = Vec::new();
        for path in &pending {
            let path = path.to_string_lossy().to_lowercase();
            // A path comparison rather than a string prefix: `C:\\Music2\\` must
            // not count as inside `C:\\Music\\`.
            let changed = std::path::Path::new(&path);
            let root = self.library.folders.iter().find(|folder| {
                !folder.is_blacklisted
                    && changed.starts_with(std::path::Path::new(&folder.path.to_lowercase()))
            });
            if let Some(folder) = root {
                if !roots.contains(&folder.path) {
                    roots.push(folder.path.clone());
                }
            }
        }
        if roots.is_empty() {
            return;
        }
        self.spawn_quiet_job(move || {
            let Ok(db) = Database::open() else {
                return String::new();
            };
            let mut added = 0;
            let mut removed = 0;
            let mut updated = 0;
            for root in &roots {
                match nari_core::scan::scan_folder(
                    &db,
                    std::path::Path::new(root),
                    nari_core::DEFAULT_MUSIC_EXTENSIONS,
                ) {
                    Ok(summary) => {
                        added += summary.added;
                        removed += summary.removed;
                        updated += summary.updated;
                    }
                    Err(error) => log::warn!("watch: scan of {root} failed: {error}"),
                }
            }
            let mut parts = Vec::new();
            if added > 0 {
                parts.push(format!("{added} added"));
            }
            if removed > 0 {
                parts.push(format!("{removed} removed"));
            }
            if updated > 0 {
                parts.push(format!("{updated} changed"));
            }
            if parts.is_empty() {
                String::new()
            } else {
                format!("Library updated: {}", parts.join(", "))
            }
        });
    }

    /// Like `spawn_job`, but stays silent unless the task found something to
    /// say. Used by the folder watcher, which fires on its own schedule.
    pub fn spawn_quiet_job(&mut self, task: impl FnOnce() -> String + Send + 'static) {
        self.job_rxs.push(Job::spawn(task));
    }

    /// Runs a slow task off the UI thread and reports it when it finishes.
    /// The task gets its own database connection because a rusqlite handle
    /// cannot be shared across threads.
    pub fn spawn_job(&mut self, name: &str, task: impl FnOnce() -> String + Send + 'static) {
        self.toast(format!("{name}…"));
        self.job_rxs.push(Job::spawn(task));
    }

    pub fn poll_jobs(&mut self, ui: &mut ryuko::Ui) {
        if let Some(job) = &self.photo_rx {
            match job.poll() {
                Some(Ok((artist_id, tiles))) => {
                    self.photo_rx = None;
                    if let Some(pick) = self.photo_pick.as_mut() {
                        // A result for a picker that was closed or reopened on
                        // another artist is dropped, not shown.
                        if pick.artist_id == artist_id {
                            pick.loading = false;
                            pick.tiles = tiles
                                .into_iter()
                                .map(|(source, label, url, preview)| crate::state::PhotoTile {
                                    source,
                                    label,
                                    url,
                                    preview,
                                    texture: None,
                                })
                                .collect();
                        }
                    }
                }
                None => {}
                Some(Err(())) => {
                    // The thread died before answering; say so instead of
                    // leaving the dialog on "searching" for good.
                    self.photo_rx = None;
                    if let Some(pick) = self.photo_pick.as_mut() {
                        pick.loading = false;
                    }
                }
            }
        }
        if let Some(job) = &self.lyrics_alt_rx {
            match job.poll() {
                Some(Ok((label, result))) => {
                    self.lyrics_alt_rx = None;
                    match result {
                        Ok(lines) => {
                            self.lyrics_alt = Some(lines);
                            self.lyrics_alt_label = Some(label);
                        }
                        Err(error) => self.toast(format!("No translation: {error}")),
                    }
                }
                None => {}
                Some(Err(())) => self.lyrics_alt_rx = None,
            }
        }
        if let Some(job) = &self.cover_fetch_rx {
            match job.poll() {
                Some(Ok((song_id, result))) => {
                    self.cover_fetch_rx = None;
                    let written = match (&self.db, result) {
                        (Some(db), Ok(bytes)) => {
                            nari_core::library::set_song_cover(db, song_id, &bytes)
                        }
                        (_, Err(error)) => Err(error),
                        (None, Ok(_)) => Err(nari_core::NariError::Other("no database".into())),
                    };
                    match written {
                        Ok(()) => {
                            // Swap just this row back in; a full reload would
                            // reset every grid for one cover.
                            if let Some(db) = &self.db {
                                if let Ok(Some(updated)) =
                                    nari_core::queries::song_by_id(db, song_id)
                                {
                                    if let Some(slot) = self
                                        .library
                                        .songs
                                        .iter_mut()
                                        .find(|song| song.id == song_id)
                                    {
                                        *slot = updated;
                                    }
                                }
                            }
                            self.toast("Cover updated");
                        }
                        Err(error) => self.toast(format!("Cover download failed: {error}")),
                    }
                }
                None => {}
                Some(Err(())) => self.cover_fetch_rx = None,
            }
        }
        if let Some(job) = &self.metadata_rx {
            match job.poll() {
                Some(Ok((song_id, candidates))) => {
                    self.metadata_rx = None;
                    self.metadata_for = Some(song_id);
                    self.metadata_results = candidates;
                    if self.metadata_results.is_empty() {
                        self.metadata_for = None;
                        self.toast("No metadata matched this track");
                    }
                }
                None => {}
                Some(Err(())) => self.metadata_rx = None,
            }
        }
        if let Some(job) = &self.lyrics_rx {
            match job.poll() {
                Some(Ok((song_id, lyrics, log))) => {
                    self.lyrics_rx = None;
                    // A lookup that lands after the track changed belongs to
                    // the song that is no longer playing, and reporting it would
                    // put another track's failure on screen.
                    if self.now_playing().map(|song| song.id) == Some(song_id) {
                        self.lyrics_for = Some(song_id);
                        self.lyrics = lyrics;
                        self.lyrics_log = log;
                        if self.lyrics.is_none() {
                            self.toast("No online lyrics found");
                        } else {
                            self.toast("Lyrics loaded");
                        }
                    }
                }
                None => {}
                Some(Err(())) => {
                    self.lyrics_rx = None;
                    // The page asks again on the next frame while `lyrics_for`
                    // is unset, so a lookup that dies must still book its song
                    // as tried or the thread is respawned every frame.
                    self.lyrics_for = self.now_playing().map(|song| song.id);
                    self.lyrics_log = vec!["the lyrics lookup thread failed".to_string()];
                }
            }
        }
        let mut messages: Vec<String> = Vec::new();
        self.job_rxs.retain(|job| match job.poll() {
            None => true,
            Some(Ok(message)) => {
                messages.push(message);
                false
            }
            Some(Err(())) => false,
        });
        if messages.is_empty() {
            return;
        }
        // A quiet job sends an empty string when it changed nothing; the toast
        // is skipped but the reload still happens.
        for message in messages {
            if !message.is_empty() {
                self.toast(message);
            }
        }
        self.reload(ui);
    }
}
