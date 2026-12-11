// SPDX-License-Identifier: GPL-3.0-or-later

//! Online lookups: metadata candidates, covers and artist photos.

use super::*;

impl State {
    /// Asks the online catalog for this song's metadata. The candidates land in
    /// `metadata_results` and the dialog on the song edit page picks one.
    pub fn search_metadata(&mut self) {
        let Some(song) = self.library.song(self.song_for_edit()).cloned() else {
            self.toast("Open a song's tags before searching");
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.metadata_rx = Some(rx);
        self.toast("Searching metadata…");
        std::thread::spawn(move || {
            let candidates = nari_core::metadata::search(
                &song.title,
                song.artists.first().map(String::as_str).unwrap_or(""),
                8,
            )
            .unwrap_or_default();
            let _ = tx.send((song.id, candidates));
        });
    }

    /// Downloads a candidate's cover and makes it the song's cover once the
    /// bytes arrive; the frame loop polls the channel.
    pub fn fetch_cover(&mut self, song_id: i64, url: &str) {
        let url = nari_core::metadata::larger_cover(url);
        let (tx, rx) = std::sync::mpsc::channel();
        self.cover_fetch_rx = Some(rx);
        self.toast("Downloading the cover…");
        std::thread::spawn(move || {
            let _ = tx.send((song_id, nari_core::metadata::download(&url)));
        });
    }

    /// Copies a candidate into the open tag form. Nothing is written until the
    /// page's Save runs, so every field can still be corrected or cleared.
    pub fn apply_candidate(&mut self, candidate: &nari_core::metadata::Candidate) {
        let Some(form) = &mut self.tag_form else {
            return;
        };
        form.title.set(&candidate.title);
        if !candidate.artist.is_empty() {
            form.artists.set(&candidate.artist);
            form.album_artists.set(&candidate.artist);
        }
        if !candidate.album.is_empty() {
            form.album.set(&candidate.album);
        }
        if let Some(year) = candidate.year {
            form.year.set(&year.to_string());
        }
        if let Some(track) = candidate.track_number {
            form.track.set(&track.to_string());
        }
        if !candidate.genre.is_empty() {
            form.genres.set(&candidate.genre);
        }
        self.metadata_for = None;
        self.toast("Fields filled in; check them and save");
    }

    /// Writes a guest named in the title into the artist list. The tag write
    /// goes through the same path as the edit page, including the delayed write
    /// when the file is the one playing.
    pub fn add_featured_artist(&mut self, song_id: i64, name: &str) {
        let Some(song) = self.library.song(song_id).cloned() else {
            return;
        };
        let mut artists = song.artists.clone();
        artists.push(name.to_string());
        let edit = nari_core::tags::TagEdit {
            artists: Some(artists),
            ..nari_core::tags::TagEdit::default()
        };
        let playing = self.now_playing().map(|now| now.id) == Some(song_id);
        let result = match &self.db {
            Some(db) if playing => nari_core::tags::queue_write(db, song_id, &edit)
                .map(|()| "Added; written when the song stops".to_string()),
            Some(db) => nari_core::tags::write_file_tags(std::path::Path::new(&song.path), &edit)
                .and_then(|()| {
                    nari_core::scan::rescan_file(db, std::path::Path::new(&song.path)).map(|_| ())
                })
                .map(|()| format!("{name} added as an artist")),
            None => Err(nari_core::NariError::Other("no database".into())),
        };
        match result {
            Ok(message) => self.toast(message),
            Err(error) => self.toast(format!("Could not write the artist: {error}")),
        }
    }

    /// Asks the configured online provider for the current song's lyrics. The
    /// request runs off the UI thread; `poll_jobs` puts the result in place.
    pub fn fetch_lyrics_online(&mut self) {
        let Some(song) = self.now_playing().cloned() else {
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.lyrics_rx = Some(rx);
        self.toast("Searching lyrics…");
        std::thread::spawn(move || {
            let lyrics = nari_core::lyrics::lyrics_for(
                std::path::Path::new(&song.path),
                &song.title,
                song.artists.first().map(String::as_str).unwrap_or(""),
                song.album.as_deref(),
                song.duration_secs,
            );
            let _ = tx.send((song.id, lyrics));
        });
    }

    pub fn fetch_missing_artist_images(&mut self) {
        self.spawn_job("Fetching artist photos", move || {
            let result = (|| -> nari_core::Result<u64> {
                let db = Database::open()?;
                nari_core::artist_info::fetch_missing_artist_images(&db)
            })();
            match result {
                Ok(count) => format!("Artist photos fetched for {count} artists"),
                Err(error) => format!("Artist photo fetch failed: {error}"),
            }
        });
    }

    pub fn fetch_missing_covers(&mut self) {
        self.spawn_job("Fetching covers", move || {
            let result = (|| -> nari_core::Result<u64> {
                let db = Database::open()?;
                nari_core::artist_info::fetch_missing_covers(&db)
            })();
            match result {
                Ok(count) => format!("Covers fetched for {count} albums"),
                Err(error) => format!("Cover fetch failed: {error}"),
            }
        });
    }

    /// Looks for alternative pictures for one artist and opens the picker on
    /// them. The current photo stays until the user chooses another.
    pub fn open_photo_picker(&mut self, artist_id: i64, name: &str) {
        self.photo_pick = Some(crate::state::PhotoPick {
            artist_id,
            name: name.to_string(),
            loading: true,
            tiles: Vec::new(),
            link: ryuko::TextBuffer::default(),
            choosing: false,
        });
        let (tx, rx) = std::sync::mpsc::channel();
        self.photo_rx = Some(rx);
        let name = name.to_string();
        std::thread::spawn(move || {
            let candidates =
                nari_core::artist_info::artist_photo_candidates(&name).unwrap_or_default();
            let previews = nari_core::artist_info::photo_previews(artist_id, candidates);
            let tiles: Vec<_> = previews
                .into_iter()
                .map(|(candidate, path)| {
                    (
                        candidate.source,
                        candidate.label,
                        candidate.url,
                        path.to_string_lossy().to_string(),
                    )
                })
                .collect();
            let _ = tx.send((artist_id, tiles));
        });
    }

    /// Replaces the artist's picture with the chosen one. The cached texture is
    /// dropped so the reload that follows the job loads the new file.
    pub fn apply_photo(&mut self, artist_id: i64, url: &str) {
        self.artist_covers.remove(&artist_id);
        let url = url.to_string();
        self.spawn_job("Choosing artist photo", move || {
            let result = (|| -> nari_core::Result<bool> {
                let db = Database::open()?;
                nari_core::artist_info::apply_artist_photo(&db, artist_id, &url)
            })();
            match result {
                Ok(true) => "Artist photo updated".to_string(),
                Ok(false) => "That photo could not be downloaded or read".to_string(),
                Err(error) => format!("Artist photo failed: {error}"),
            }
        });
        self.photo_pick = None;
    }

    /// Replaces the artist's picture with an image file the listener picked.
    pub fn apply_photo_file(&mut self, artist_id: i64, path: &std::path::Path) {
        self.artist_covers.remove(&artist_id);
        let path = path.to_path_buf();
        self.spawn_job("Choosing artist photo", move || {
            let result = (|| -> nari_core::Result<bool> {
                let db = Database::open()?;
                nari_core::artist_info::apply_artist_photo_file(&db, artist_id, &path)
            })();
            match result {
                Ok(true) => "Artist photo updated".to_string(),
                Ok(false) => "That file is not an image Nari can read".to_string(),
                Err(error) => format!("Artist photo failed: {error}"),
            }
        });
        self.photo_pick = None;
    }

    pub fn fetch_artist_info(&mut self, artist_id: i64) {
        self.spawn_job("Fetching artist info", move || {
            let result = (|| -> nari_core::Result<()> {
                let db = Database::open()?;
                nari_core::artist_info::enrich_artist(&db, artist_id, None)
            })();
            match result {
                Ok(()) => "Artist info saved".to_string(),
                Err(error) => format!("Artist info failed: {error}"),
            }
        });
    }

    /// Writes the cached cover of a song to `destination`. A name without an
    /// extension takes the one the cache holds, so the bytes keep their format.
    pub fn save_artwork(&mut self, song_id: i64, destination: &std::path::Path) {
        let Some(cover) = self
            .library
            .song(song_id)
            .and_then(|song| song.cover_path.clone())
        else {
            self.toast("This track has no artwork to save");
            return;
        };
        let destination = if destination.extension().is_none() {
            let extension = std::path::Path::new(&cover)
                .extension()
                .map(|extension| extension.to_owned())
                .unwrap_or_default();
            destination.with_extension(extension)
        } else {
            destination.to_path_buf()
        };
        match std::fs::read(&cover).and_then(|bytes| std::fs::write(&destination, bytes)) {
            Ok(()) => self.toast(format!("Artwork saved to {}", destination.display())),
            Err(error) => self.toast(format!("Could not save the artwork: {error}")),
        }
    }

    /// The file name a save dialog starts with: the album when there is one,
    /// otherwise the track title, with the cache's own extension.
    pub fn artwork_file_name(&self, song_id: i64) -> String {
        match self.library.song(song_id) {
            Some(song) => artwork_file_name_for(song),
            None => "artwork".to_string(),
        }
    }
}
