// SPDX-License-Identifier: GPL-3.0-or-later

//! The screenshot and measurement aids, driven by `NARI_*` variables.
//!
//! They are read once, at first use. Reading them inside the frame loop would
//! take the environment lock fifteen times per frame for values that never
//! change after launch.

use std::sync::OnceLock;

use ryuko::Ui;

use crate::state::{Filter, Page, State};
use crate::theme;

/// Every aid, resolved once.
pub struct Aids {
    pub demo: bool,
    pub offline: bool,
    pub trace: bool,
    /// Outer: `NARI_ACCENT` is set. Inner: it parsed.
    accent: Option<Option<(u8, u8, u8)>>,
    filter: Option<Filter>,
    metadata: bool,
    merge: bool,
    photo: bool,
    /// A file the demo run applies to the artist page, to check the manual
    /// photo path without driving a file dialog.
    photo_file: Option<String>,
    /// A direct image link the demo applies, to check the pasted-link path.
    photo_url: Option<String>,
    /// A Nora export folder the demo imports once, to check the importer
    /// without opening the settings dialog by hand.
    nora_import: Option<String>,
    page: Option<Page>,
    play: bool,
    song: Option<i64>,
    style: Option<bool>,
    tab: Option<i32>,
    theme: Option<ryuko::ThemeChoice>,
    timing: bool,
    cover: bool,
    lyrics_edit: bool,
    translate: bool,
}

impl Aids {
    fn read() -> Self {
        let text = std::env::var("NARI_ACCENT").ok();
        let filter = std::env::var("NARI_FILTER").ok();
        Self {
            demo: std::env::var_os("NARI_DEMO").is_some(),
            offline: std::env::var_os("NARI_OFFLINE").is_some(),
            trace: std::env::var_os("NARI_TRACE").is_some(),
            accent: text.map(|value| theme::parse_hex(&value)),
            filter: filter.as_deref().map(|value| match value {
                "favorites" => Filter::Favorites,
                "non-favorites" => Filter::NonFavorites,
                "blacklisted" => Filter::Blacklisted,
                _ => Filter::All,
            }),
            metadata: std::env::var_os("NARI_METADATA").is_some(),
            merge: std::env::var_os("NARI_MERGE").is_some(),
            photo: std::env::var_os("NARI_PHOTO").is_some(),
            photo_file: std::env::var("NARI_PHOTO_FILE").ok(),
            photo_url: std::env::var("NARI_PHOTO_URL").ok(),
            nora_import: std::env::var("NARI_NORA_IMPORT").ok(),
            page: std::env::var("NARI_PAGE")
                .ok()
                .and_then(|name| parse_page(&name)),
            play: std::env::var_os("NARI_PLAY").is_some(),
            song: std::env::var("NARI_SONG")
                .ok()
                .and_then(|id| id.parse().ok()),
            style: std::env::var("NARI_STYLE")
                .ok()
                .map(|value| value == "rich"),
            tab: std::env::var("NARI_SETTINGS_TAB")
                .ok()
                .and_then(|value| value.parse().ok()),
            theme: std::env::var("NARI_THEME")
                .ok()
                .map(|value| match value.as_str() {
                    "light" => ryuko::ThemeChoice::Light,
                    "dark" => ryuko::ThemeChoice::Dark,
                    _ => ryuko::ThemeChoice::System,
                }),
            timing: std::env::var_os("NARI_TIMING").is_some(),
            cover: std::env::var_os("NARI_COVER").is_some(),
            lyrics_edit: std::env::var_os("NARI_LYRICS_EDIT").is_some(),
            translate: std::env::var_os("NARI_TRANSLATE").is_some(),
        }
    }
}

static NORA_IMPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn aids() -> &'static Aids {
    static AIDS: OnceLock<Aids> = OnceLock::new();
    AIDS.get_or_init(Aids::read)
}

/// The aids that decide what the first frame looks like. They run once, before
/// the window opens, so the page and dialog are already in place when it does.
pub fn initial(state: &mut State) {
    let aids = aids();
    if aids.offline {
        state.online = false;
    }
    if let Some(page) = aids.page {
        state.page = page;
    }
    if aids.merge {
        if let Page::ArtistInfo(id) = state.page {
            state.merge_artist_from = Some(id);
        }
    }
    if let Some(tab) = aids.tab {
        state.settings_tab = tab.clamp(0, 8);
    }
}

/// The aids that have to land before the lyrics are refreshed: the queue fill
/// and the track the pages should show.
pub fn before_lyrics(state: &mut State) {
    let aids = aids();
    demo_queue(state, aids.demo);
    if let Some(id) = aids.song {
        if let Some(song) = state.library.song(id) {
            state.now_path = Some(song.path.clone());
        }
    }
}

/// The rest, run once per frame after the lyrics refresh.
pub fn after_lyrics(ui: &mut Ui, state: &mut State) {
    let aids = aids();
    if aids.translate
        && state.frame == 3
        && state.lyrics_alt.is_none()
        && state.lyrics_alt_rx.is_none()
    {
        state.request_lyrics_alt(false);
    }
    // The edit page sets the flag inside its frame; the lookup needs the form
    // back in the state, which happens at the end of that frame.
    if aids.metadata
        && state.frame == 3
        && state.metadata_rx.is_none()
        && state.metadata_for.is_none()
    {
        state.metadata_search_requested = true;
    }
    // The picker needs the artist's name, which arrives with the library, so
    // it opens a few frames in rather than before the first one.
    if aids.photo && state.frame == 5 && state.photo_pick.is_none() {
        if let Page::ArtistInfo(id) = state.page {
            if let Some(artist) = state.library.artist(id) {
                let name = artist.name.clone();
                state.open_photo_picker(id, &name);
            }
        }
    }
    if let Some(url) = aids.photo_url.as_ref().filter(|_| state.frame == 8) {
        if let Page::ArtistInfo(id) = state.page {
            state.apply_photo(id, url);
        }
    }
    if let Some(folder) = aids.nora_import.as_ref().filter(|_| state.frame == 6) {
        if !NORA_IMPORTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            let folder = folder.clone();
            state.spawn_job(
                "Importing the Nora export",
                move || match nari_core::Database::open().and_then(|db| {
                    nari_core::nora_import::import(&db, std::path::Path::new(&folder))
                }) {
                    Ok(imported) => format!("Nora import: {imported}"),
                    Err(error) => format!("Nora import failed: {error}"),
                },
            );
        }
    }
    if let Some(path) = aids.photo_file.as_ref().filter(|_| state.frame == 8) {
        if let Page::ArtistInfo(id) = state.page {
            state.apply_photo_file(id, std::path::Path::new(path));
        }
    }
    if aids.timing {
        state.lyrics_timing = true;
    }
    if aids.cover && state.cover_fetch_rx.is_none() {
        if let Some(url) = state
            .metadata_results
            .first()
            .and_then(|row| row.cover_url.clone())
        {
            if let Some(id) = state.metadata_for {
                state.metadata_for = None;
                state.fetch_cover(id, &url);
            }
        }
    }
    if state.metadata_search_requested {
        state.metadata_search_requested = false;
        state.search_metadata();
    }
    // The playhead only exists after the first frame, so the editor opens on
    // the demo track a few frames in.
    if aids.lyrics_edit && state.frame == 3 && state.lyrics_edit.is_none() {
        state.begin_lyrics_edit();
    }
    // Starting playback without a click keeps the cost measurement honest.
    if aids.play && state.frame == 4 && !state.playing {
        // NARI_SONG picks the track, so a theme test can walk several covers.
        let id = aids
            .song
            .or_else(|| state.library.songs.first().map(|song| song.id));
        if let Some(id) = id {
            // Barely audible: these runs are measurements, not listening.
            if let Some(player) = state.player.as_ref() {
                let _ = player.set_volume(1.0);
            }
            let ids: Vec<i64> = state.library.songs.iter().map(|song| song.id).collect();
            state.play_from(&ids, id);
        }
    }
    // A seek before mpv has the file loaded is dropped, so this waits for a
    // duration and only then jumps.
    if let Ok(seconds) = std::env::var("NARI_SEEK") {
        static SEEKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if state.frame >= 8
            && state.duration > 0.0
            && !SEEKED.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            if let Ok(seconds) = seconds.parse::<f64>() {
                // The shared resume retry keeps asking until mpv reports the
                // position, because a seek issued during a load is dropped.
                state.seek_when_ready(seconds);
            }
        }
    }
    if let Some(accent) = aids.accent {
        state.accent = accent;
    }
    if let Some(style) = aids.style {
        state.settings.dynamic_style = usize::from(style);
    }
    if let Some(filter) = aids.filter {
        state.filter = filter;
    }
    if let Some(theme) = aids.theme {
        state.theme = theme;
    }
    let _ = ui;
}

fn parse_page(name: &str) -> Option<Page> {
    let key = name.to_ascii_lowercase();
    match key.as_str() {
        "home" => Some(Page::Home),
        "search" => Some(Page::Search),
        "songs" => Some(Page::Songs),
        "albums" => Some(Page::Albums),
        "artists" => Some(Page::Artists),
        "genres" => Some(Page::Genres),
        "folders" => Some(Page::Folders),
        "playlists" => Some(Page::Playlists),
        "stats" | "statistics" => Some(Page::Stats),
        "favorites" => Some(Page::Favorites),
        "history" => Some(Page::History),
        "queue" => Some(Page::Queue),
        "lyrics" => Some(Page::Lyrics),
        "settings" => Some(Page::Settings),
        "fullscreen" | "nowplaying" => Some(Page::Fullscreen),
        _ => key
            .strip_prefix("song-edit-")
            .and_then(|id| id.parse().ok())
            .map(Page::SongEdit)
            .or_else(|| {
                key.strip_prefix("song-")
                    .filter(|rest| !rest.starts_with("edit-"))
                    .and_then(|id| id.parse().ok())
                    .map(Page::SongInfo)
            })
            .or_else(|| {
                key.strip_prefix("album-")
                    .and_then(|id| id.parse().ok())
                    .map(Page::AlbumInfo)
            })
            .or_else(|| {
                key.strip_prefix("artist-")
                    .and_then(|id| id.parse().ok())
                    .map(Page::ArtistInfo)
            })
            .or_else(|| {
                key.strip_prefix("folder-")
                    .and_then(|id| id.parse().ok())
                    .map(Page::FolderInfo)
            })
            .or_else(|| {
                key.strip_prefix("playlist-")
                    .and_then(|id| id.parse().ok())
                    .map(Page::PlaylistInfo)
            }),
    }
}

/// Fills an empty queue from the library so the queue and now-playing pages can
/// be captured without clicking. It never touches the audio decoder.
fn demo_queue(state: &mut State, enabled: bool) {
    if !enabled || state.library.songs.is_empty() {
        return;
    }
    if state.queue.entries().is_empty() {
        // Favourites first: the demo is for screenshots, and a file with no
        // tags shows up as a hash name in the middle of the list.
        let favourites: Vec<_> = state
            .library
            .songs
            .iter()
            .filter(|song| song.is_favorite)
            .collect();
        let pool = if favourites.len() >= 4 {
            favourites
        } else {
            state.library.songs.iter().collect()
        };
        let entries: Vec<nari_core::queue::QueueEntry> = pool
            .into_iter()
            .take(12)
            .map(|song| nari_core::queue::QueueEntry {
                song_id: song.id,
                path: song.path.clone(),
            })
            .collect();
        state.queue.load(entries, 0);
    }
    // The pages read the track from the player status, which the demo never
    // starts, so point them at the current entry after every status sync.
    if state.now_path.is_none() {
        state.now_path = state.queue.current().map(|entry| entry.path.clone());
        state.duration = state
            .queue
            .current()
            .and_then(|entry| state.library.song(entry.song_id))
            .map(|song| song.duration_secs)
            .unwrap_or(0.0);
    }
}
