// SPDX-License-Identifier: GPL-3.0-or-later

//! Everything the interface draws from, in one place.
//!
//! CUI is immediate mode, so the page functions cannot own data: they read and
//! write this struct every frame. Navigation keeps a real history stack so the
//! back and forward buttons behave like a browser's.

use std::collections::HashMap;

use nari_core::{
    ipc::{
        Album, Artist, DayPlays, Folder, Genre, ListeningTotals, PlaybackStatus, PlayerState,
        Playlist, Song, TopEntry,
    },
    lyrics::Lyrics,
    player::Player,
    queries,
    queue::Queue,
    settings::Settings,
    Database,
};
use ryuko::{Font, GridState, Texture, Ui};

/// What a song row menu asked for. The widget reports the intent, `State`
/// decides what it touches.
pub enum RowAction {
    Play,
    PlayNext,
    Queue,
    Favorite,
    Info,
    Album,
    Artist,
    Reparse,
    Blacklist(bool),
    AddToPlaylist,
    EditTags,
    ShowInExplorer,
    /// Copy the cached cover to a file the user picks.
    SaveArtwork,
    /// Drop the row, keep the file.
    Delete,
    /// Move the file to the Recycle Bin, then drop the row.
    DeleteFile,
}

/// The name a save dialog starts with: artist and album, with characters a
/// file name cannot hold replaced, and the cache's own extension so the bytes
/// keep their format.
pub fn artwork_file_name_for(song: &nari_core::ipc::Song) -> String {
    let base = song.album.clone().unwrap_or_else(|| song.title.clone());
    let artist = song.artists.first().cloned().unwrap_or_default();
    let mut name = if artist.is_empty() {
        base
    } else {
        format!("{artist} - {base}")
    };
    for bad in ['/', '\\', ':', '*', '?', '"', '<', '>', '|'] {
        name = name.replace(bad, " ");
    }
    let extension = song
        .cover_path
        .as_deref()
        .and_then(|path| std::path::Path::new(path).extension())
        .map(|extension| extension.to_string_lossy().to_string())
        .unwrap_or_else(|| "jpg".to_string());
    format!("{name}.{extension}")
}
/// The state of the release check shown on the About page.
#[derive(Debug, Clone, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    Current,
    Available(nari_core::update::Release),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Search,
    Songs,
    Albums,
    Artists,
    Genres,
    Folders,
    Playlists,
    Stats,
    Favorites,
    History,
    Queue,
    Lyrics,
    Settings,
    Fullscreen,
    SongInfo(i64),
    SongEdit(i64),
    AlbumInfo(i64),
    ArtistInfo(i64),
    GenreInfo(i64),
    FolderInfo(i64),
    PlaylistInfo(i64),
    Smart(i64),
}

impl Page {
    /// Sidebar entries. Detail pages are not listed; they are reached from a
    /// card or a row.
    pub const NAV: [(Self, &'static str, &'static str); 10] = [
        (Self::Home, "Home", ryuko::icons::HOUSE),
        (Self::Search, "Search", ryuko::icons::SEARCH),
        (Self::Songs, "Songs", ryuko::icons::MUSIC),
        (Self::Playlists, "Playlists", ryuko::icons::LIST),
        (Self::Folders, "Folders", ryuko::icons::FOLDER),
        (Self::Artists, "Artists", ryuko::icons::USERS),
        (Self::Albums, "Albums", ryuko::icons::GRID_3X3),
        (Self::Genres, "Genres", ryuko::icons::TAG),
        (Self::Stats, "Statistics", ryuko::icons::CHART_BAR),
        (Self::Settings, "Settings", ryuko::icons::SETTINGS),
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Search => "Search",
            Self::Songs => "Songs",
            Self::Albums => "Albums",
            Self::Artists => "Artists",
            Self::Genres => "Genres",
            Self::Folders => "Folders",
            Self::Playlists => "Playlists",
            Self::Stats => "Statistics",
            Self::Favorites => "Favorites",
            Self::History => "History",
            Self::Queue => "Queue",
            Self::Lyrics => "Lyrics",
            Self::Settings => "Settings",
            Self::Fullscreen => "Now playing",
            Self::SongInfo(_) => "Song",
            Self::SongEdit(_) => "Edit tags",
            Self::AlbumInfo(_) => "Album",
            Self::ArtistInfo(_) => "Artist",
            Self::GenreInfo(_) => "Genre",
            Self::FolderInfo(_) => "Folder",
            Self::PlaylistInfo(_) => "Playlist",
            Self::Smart(_) => "Smart playlist",
        }
    }

    /// Sidebar highlight: a detail page keeps its parent entry lit.
    pub fn section(self) -> Self {
        match self {
            Self::SongInfo(_) => Self::Songs,
            Self::SongEdit(_) => Self::Songs,
            Self::AlbumInfo(_) => Self::Albums,
            Self::ArtistInfo(_) => Self::Artists,
            Self::GenreInfo(_) => Self::Genres,
            Self::FolderInfo(_) => Self::Folders,
            Self::PlaylistInfo(_) => Self::Playlists,
            Self::Smart(_) => Self::Playlists,
            Self::Favorites | Self::History => Self::Playlists,
            Self::Queue | Self::Lyrics | Self::Fullscreen => Self::Home,
            other => other,
        }
    }

    /// Only the views that own a sort or filter control remember one. The
    /// other pages would store whatever the previous page left in the shared
    /// sort state.
    pub fn remembers_view(self) -> bool {
        matches!(
            self,
            Self::Songs | Self::Favorites | Self::Albums | Self::Artists
        )
    }

    /// Key for the remembered sort and filter. A detail page shares the key of
    /// the list it was opened from, so the choice made inside a playlist sticks
    /// to the playlist view instead of every song list.
    pub fn view_key(self) -> &'static str {
        match self {
            Self::Home | Self::Fullscreen => "home",
            Self::Search => "search",
            Self::Songs | Self::SongInfo(_) | Self::SongEdit(_) => "songs",
            Self::Albums | Self::AlbumInfo(_) => "albums",
            Self::Artists | Self::ArtistInfo(_) => "artists",
            Self::Genres | Self::GenreInfo(_) => "genres",
            Self::Folders | Self::FolderInfo(_) => "folders",
            Self::Playlists | Self::PlaylistInfo(_) | Self::Smart(_) => "playlists",
            Self::Stats => "stats",
            Self::Favorites => "favorites",
            Self::History => "history",
            Self::Queue => "queue",
            Self::Lyrics => "lyrics",
            Self::Settings => "settings",
        }
    }
}

/// A sort key plus direction, per library page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sort {
    pub field: SortField,
    pub descending: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortField {
    #[default]
    Title,
    Artist,
    Album,
    Year,
    Track,
    Duration,
    DateAdded,
    SongCount,
    MostPlayed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Favorites,
    NonFavorites,
    Blacklisted,
}

impl SortField {
    /// Stable spelling for the stored view preferences; never the UI label,
    /// which may change.
    pub fn key(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Artist => "artist",
            Self::Album => "album",
            Self::Year => "year",
            Self::Track => "track",
            Self::Duration => "duration",
            Self::DateAdded => "added",
            Self::SongCount => "songs",
            Self::MostPlayed => "played",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "title" => Self::Title,
            "artist" => Self::Artist,
            "album" => Self::Album,
            "year" => Self::Year,
            "track" => Self::Track,
            "duration" => Self::Duration,
            "added" => Self::DateAdded,
            "songs" => Self::SongCount,
            "played" => Self::MostPlayed,
            _ => return None,
        })
    }
}

impl Filter {
    pub fn accepts(&self, song: &Song) -> bool {
        match self {
            Self::All => !song.is_blacklisted,
            Self::Favorites => song.is_favorite && !song.is_blacklisted,
            Self::NonFavorites => !song.is_favorite && !song.is_blacklisted,
            Self::Blacklisted => song.is_blacklisted,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Favorites => "favorites",
            Self::NonFavorites => "nonfavorites",
            Self::Blacklisted => "blacklisted",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "all" => Self::All,
            "favorites" => Self::Favorites,
            "nonfavorites" => Self::NonFavorites,
            "blacklisted" => Self::Blacklisted,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub text: String,
    pub frame: u64,
}

/// One line of the notification panel. The panel keeps more than a toast does,
/// which is the point of having it: the message is still there after the toast
/// has gone.
pub struct Notification {
    pub text: String,
    pub at: std::time::Instant,
    pub read: bool,
}

/// Text fields for the tag editor, seeded from the song when the page opens.
pub struct TagForm {
    pub song_id: i64,
    pub title: ryuko::TextBuffer,
    pub artists: ryuko::TextBuffer,
    pub album: ryuko::TextBuffer,
    pub album_artists: ryuko::TextBuffer,
    pub year: ryuko::TextBuffer,
    pub track: ryuko::TextBuffer,
    pub disk: ryuko::TextBuffer,
    pub genres: ryuko::TextBuffer,
}

fn join_list(values: &[String]) -> String {
    values.join("; ")
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn number(value: Option<i64>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

impl TagForm {
    pub fn from_song(song: &Song) -> Self {
        Self {
            song_id: song.id,
            title: ryuko::TextBuffer::new(&song.title),
            artists: ryuko::TextBuffer::new(&join_list(&song.artists)),
            album: ryuko::TextBuffer::new(song.album.as_deref().unwrap_or("")),
            album_artists: ryuko::TextBuffer::new(&join_list(&song.album_artists)),
            year: ryuko::TextBuffer::new(&number(song.year)),
            track: ryuko::TextBuffer::new(&number(song.track_number)),
            disk: ryuko::TextBuffer::new(&number(song.disk_number)),
            genres: ryuko::TextBuffer::new(&join_list(&song.genres)),
        }
    }

    /// Only fields the user actually typed something into reach the writer, so
    /// an empty field clears the tag rather than being silently skipped.
    pub fn to_edit(&self) -> nari_core::tags::TagEdit {
        nari_core::tags::TagEdit {
            title: Some(self.title.as_str().trim().to_string()),
            artists: Some(split_list(self.artists.as_str())),
            album: Some(self.album.as_str().trim().to_string()),
            album_artists: Some(split_list(self.album_artists.as_str())),
            year: self.year.as_str().trim().parse().ok(),
            track_number: self.track.as_str().trim().parse().ok(),
            disk_number: self.disk.as_str().trim().parse().ok(),
            genres: Some(split_list(self.genres.as_str())),
        }
    }
}

/// The whole library in memory. The song list is already needed for playback,
/// and the other lists are small next to it.
#[derive(Default)]
pub struct Library {
    pub songs: Vec<Song>,
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub genres: Vec<Genre>,
    pub folders: Vec<Folder>,
    pub playlists: Vec<Playlist>,
    pub smart: Vec<nari_core::smart::SmartPlaylist>,
    pub recent: Vec<Song>,
    pub most_played: Vec<Song>,
    pub loaded: bool,
}

impl Library {
    pub fn song(&self, id: i64) -> Option<&Song> {
        self.songs.iter().find(|song| song.id == id)
    }

    pub fn artist(&self, id: i64) -> Option<&Artist> {
        self.artists.iter().find(|artist| artist.id == id)
    }

    pub fn album(&self, id: i64) -> Option<&Album> {
        self.albums.iter().find(|album| album.id == id)
    }

    pub fn genre(&self, id: i64) -> Option<&Genre> {
        self.genres.iter().find(|genre| genre.id == id)
    }

    pub fn playlist(&self, id: i64) -> Option<&Playlist> {
        self.playlists.iter().find(|playlist| playlist.id == id)
    }

    pub fn smart(&self, id: i64) -> Option<&nari_core::smart::SmartPlaylist> {
        self.smart.iter().find(|playlist| playlist.id == id)
    }

    pub fn folder(&self, id: i64) -> Option<&Folder> {
        self.folders.iter().find(|folder| folder.id == id)
    }

    /// Cover for a song, falling back to the first song of its album so a
    /// single missing embedded picture does not leave a hole.
    pub fn cover_path<'a>(&'a self, song: &'a Song) -> Option<&'a str> {
        song.cover_path.as_deref().or_else(|| {
            let album = song.album.as_deref()?;
            self.songs
                .iter()
                .find(|other| other.album.as_deref() == Some(album) && other.cover_path.is_some())
                .and_then(|other| other.cover_path.as_deref())
        })
    }
}

/// Everything the statistics page draws. Queried once when the page opens, not
/// once per frame: the charts would otherwise re-read the whole history 60
/// times a second.
pub struct StatsData {
    pub totals: ListeningTotals,
    pub daily: Vec<DayPlays>,
    pub hours: [i64; 24],
    pub artists: Vec<TopEntry<Artist>>,
    pub albums: Vec<TopEntry<Album>>,
    pub genres: Vec<TopEntry<Genre>>,
}

/// A running volume ramp around play and pause. The clock is read every frame,
/// so a dropped frame only makes the fade shorter, never wrong.
pub struct Fade {
    started: std::time::Instant,
    up: bool,
    base: f64,
}

impl Fade {
    /// Seconds from silence to full. Long enough to hear, short enough not to
    /// delay the transport.
    const SECS: f32 = 0.2;

    fn level(&self) -> (f64, bool) {
        let elapsed = self.started.elapsed().as_secs_f32() / Self::SECS;
        let progress = elapsed.min(1.0);
        let curve = if self.up { progress } else { 1.0 - progress };
        (self.base * f64::from(curve), progress >= 1.0)
    }
}

pub struct State {
    pub page: Page,
    pub back: Vec<Page>,
    pub forward: Vec<Page>,

    pub db: Option<Database>,
    pub library: Library,
    pub settings: Settings,
    pub scrobbler: crate::scrobble::Scrobbler,
    pub theme: ryuko::ThemeChoice,

    pub player: Option<Player>,
    /// Presses from the hardware media keys, pumped on their own thread.
    pub media: std::sync::mpsc::Receiver<crate::hotkeys::MediaKey>,
    /// Clicks and menu choices from the notification-area icon.
    pub tray: std::sync::mpsc::Receiver<crate::tray::TrayCommand>,
    pub discord: crate::discord::Discord,
    pub queue: Queue,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
    pub now_path: Option<String>,
    pub volume: f64,
    pub muted: bool,
    pub seek_preview: Option<f32>,
    pub repeat: nari_core::queue::RepeatMode,

    /// Keyed by cover file path, not song id: songs of one album share one texture.
    pub covers: HashMap<String, Texture>,
    pub artist_covers: HashMap<i64, Texture>,
    pub playlist_covers: HashMap<i64, Texture>,

    pub fonts_ready: bool,
    pub body_font: Option<Font>,
    pub display_font: Option<Font>,
    /// The CJK face behind the body font; None when the platform has none.
    pub cjk_font: Option<Font>,

    pub search: ryuko::TextBuffer,
    pub search_tab: i32,
    pub settings_tab: i32,
    pub lastfm_key: ryuko::TextBuffer,
    pub discord_id: ryuko::TextBuffer,
    pub new_playlist: ryuko::TextBuffer,
    /// Artist whose credits a merge dialog is moving somewhere else.
    pub merge_artist_from: Option<i64>,
    pub merge_filter: ryuko::TextBuffer,
    pub smart_name: ryuko::TextBuffer,
    pub smart_value: ryuko::TextBuffer,
    pub smart_field: i32,
    pub smart_op: i32,
    pub smart_rules: Vec<nari_core::smart::Rule>,
    pub smart_dialog: bool,
    /// One channel per running slow task. Several can overlap (a watcher
    /// rescan while an artwork fetch is running), and a single slot dropped
    /// the first result on the floor.
    pub job_rxs: Vec<std::sync::mpsc::Receiver<String>>,
    pub export_picker: bool,
    pub import_picker: bool,
    pub song_grid: GridState,
    pub detail_grid: GridState,
    pub sort: Sort,
    pub filter: Filter,

    pub accent: Option<(u8, u8, u8)>,
    /// Accent, mode, variant and style the palette was last built for; see
    /// `theme::apply_accent`.
    pub accent_applied: crate::theme::Applied,
    pub toasts: Vec<Toast>,
    pub notifications: Vec<Notification>,
    pub frame: u64,

    pub lyrics: Option<Lyrics>,
    pub lyrics_for: Option<i64>,
    pub stats: Option<StatsData>,
    stats_at: std::time::Instant,
    /// A network lyrics lookup started from the Lyrics page.
    pub lyrics_rx: Option<std::sync::mpsc::Receiver<(i64, Option<Lyrics>)>>,
    /// A metadata lookup started from the song edit page.
    pub metadata_rx: Option<std::sync::mpsc::Receiver<(i64, Vec<nari_core::metadata::Candidate>)>>,
    /// Song the metadata dialog belongs to; the candidates are its result.
    pub metadata_for: Option<i64>,
    pub metadata_results: Vec<nari_core::metadata::Candidate>,
    /// Set by the song edit page; the frame loop turns it into a lookup once
    /// the form has been put back into the state.
    pub metadata_search_requested: bool,
    /// A downloaded online cover waiting to be written to a song.
    pub cover_fetch_rx: Option<std::sync::mpsc::Receiver<(i64, nari_core::Result<Vec<u8>>)>>,
    /// One shot per launch: fill in artist photos that were never fetched.
    artists_fetched: bool,
    /// Playback position is written to `resume.json` now and then, and read
    /// back once the player exists.
    resume_saved_frame: u64,
    resume_restored: bool,
    /// The default page from the settings applies once, after the first load.
    start_page_done: bool,
    /// The autostart registry value is written once per launch, not per frame.
    autostart_applied: bool,
    /// Playlist whose M3U8 export is waiting for a save dialog.
    pub playlist_export_for: Option<i64>,
    pub playlist_export_picker: bool,
    pub playlist_import_picker: bool,
    /// Playlist whose own cover image is waiting for a file dialog.
    pub playlist_cover_for: Option<i64>,
    pub playlist_cover_picker: bool,
    /// Where a restored track should jump to, applied once mpv knows the
    /// duration. A seek issued right after `play_index` is dropped because the
    /// file is still loading.
    resume_target: Option<f64>,
    resume_tries: u32,
    /// Song and active line the lyrics list last scrolled to, so a manual
    /// scroll is not pulled back on every frame.
    pub lyrics_anchor: Option<(i64, usize)>,
    /// The `.lrc` text while the lyrics page is in edit mode.
    pub lyrics_edit: Option<ryuko::TextBuffer>,
    /// The song the edit was opened for, so a track change drops it.
    pub lyrics_edit_for: Option<i64>,
    /// A translation or transliteration of the current lyric lines, aligned
    /// with `lyrics.lines`; it is only a reading aid and never saved.
    pub lyrics_alt: Option<Vec<String>>,
    pub lyrics_alt_label: Option<String>,
    pub lyrics_alt_rx: Option<std::sync::mpsc::Receiver<(String, nari_core::Result<Vec<String>>)>>,
    /// Target language code for the translate button.
    pub lyrics_target: String,
    /// The timing bar is open on the lyrics page.
    pub lyrics_timing: bool,
    /// A stamp changed the times and they are not on disk yet.
    pub lyrics_dirty: bool,
    pub tag_form: Option<TagForm>,
    pub add_to_playlist_song: Option<i64>,
    /// Song whose file is waiting for the confirmation dialog.
    pub delete_song: Option<i64>,
    /// Folder waiting to be ignored; ignoring drops its songs from the library.
    pub folder_to_ignore: Option<i64>,
    /// A file or link a launch asked this instance to open.
    pub open_request: Option<String>,
    /// Song whose cover a save dialog is writing out.
    pub artwork_save_for: Option<i64>,
    pub artwork_save_picker: bool,
    /// The release check running off the UI thread.
    pub update_rx:
        Option<std::sync::mpsc::Receiver<Result<Option<nari_core::update::Release>, String>>>,
    pub update_status: UpdateStatus,
    /// True once the launch check has been started, so it runs once.
    update_checked: bool,
    /// Whether the last network call Nari made got an answer. Unknown reads
    /// as online, so a machine without the internet is not called offline
    /// before anything has been tried.
    pub online: bool,
    /// Whether the running check was asked for by the user. A launch check
    /// that fails stays quiet; a pressed button that fails says so.
    update_announce: bool,
    /// Change notifications for the library folders, started after the first
    /// load.
    watch: Option<nari_core::watch::Watch>,
    /// The folders the current watcher covers, so a new or ignored folder
    /// restarts it.
    watch_roots: Vec<String>,
    /// Changed paths waiting for a free job slot.
    watch_pending: Vec<std::path::PathBuf>,
    /// Checked rows of the song grid, in the list's order.
    pub selection: Vec<i64>,
    /// The list the selection belongs to; a different list drops it.
    pub selection_ids: Vec<i64>,
    /// The song grid's own state, kept across frames so shift ranges and the
    /// keyboard cursor survive.
    pub row_grid: GridState,
    pub rename_buffer: ryuko::TextBuffer,
    pub rename_for: Option<i64>,
    /// The play/pause volume ramp, when one is running.
    fade: Option<Fade>,
    /// Window placement is restored once; CUI centres the window before that.
    pub placement_restored: bool,
    /// Idle frames are rare, so placement is sampled on a clock rather than
    /// every N frames.
    pub placement_checked: std::time::Instant,
}

impl Default for State {
    fn default() -> Self {
        Self {
            page: Page::Home,
            back: Vec::new(),
            forward: Vec::new(),
            db: None,
            library: Library::default(),
            settings: Settings::default(),
            scrobbler: crate::scrobble::Scrobbler::start(),
            theme: ryuko::ThemeChoice::System,
            player: None,
            media: crate::hotkeys::spawn(),
            tray: crate::tray::spawn(),
            discord: crate::discord::Discord::start(),
            queue: Queue::new(),
            playing: false,
            position: 0.0,
            duration: 0.0,
            now_path: None,
            volume: 50.0,
            muted: false,
            seek_preview: None,
            repeat: nari_core::queue::RepeatMode::Off,
            covers: HashMap::new(),
            artist_covers: HashMap::new(),
            playlist_covers: HashMap::new(),
            fonts_ready: false,
            body_font: None,
            display_font: None,
            cjk_font: None,
            search: ryuko::TextBuffer::new(""),
            search_tab: 0,
            settings_tab: 0,
            lastfm_key: ryuko::TextBuffer::new(""),
            discord_id: ryuko::TextBuffer::new(""),
            new_playlist: ryuko::TextBuffer::new(""),
            merge_artist_from: None,
            merge_filter: ryuko::TextBuffer::new(""),
            smart_name: ryuko::TextBuffer::new(""),
            smart_value: ryuko::TextBuffer::new(""),
            smart_field: 0,
            smart_op: 0,
            smart_rules: Vec::new(),
            smart_dialog: false,
            job_rxs: Vec::new(),
            export_picker: false,
            import_picker: false,
            song_grid: GridState::new(0),
            detail_grid: GridState::new(0),
            sort: Sort::default(),
            filter: Filter::All,
            accent: None,
            accent_applied: None,
            toasts: Vec::new(),
            notifications: Vec::new(),
            frame: 0,
            lyrics: None,
            lyrics_for: None,
            stats: None,
            stats_at: std::time::Instant::now(),
            lyrics_rx: None,
            metadata_rx: None,
            metadata_for: None,
            metadata_results: Vec::new(),
            metadata_search_requested: false,
            cover_fetch_rx: None,
            artists_fetched: false,
            resume_saved_frame: 0,
            resume_restored: false,
            start_page_done: false,
            autostart_applied: false,
            playlist_export_for: None,
            playlist_export_picker: false,
            playlist_import_picker: false,
            playlist_cover_for: None,
            playlist_cover_picker: false,
            folder_to_ignore: None,
            open_request: None,
            artwork_save_for: None,
            artwork_save_picker: false,
            update_rx: None,
            update_status: UpdateStatus::Idle,
            update_checked: false,
            online: true,
            update_announce: false,
            watch: None,
            watch_roots: Vec::new(),
            watch_pending: Vec::new(),
            selection: Vec::new(),
            selection_ids: Vec::new(),
            row_grid: GridState::new(0),
            resume_target: None,
            resume_tries: 0,
            lyrics_anchor: None,
            lyrics_edit: None,
            lyrics_edit_for: None,
            lyrics_timing: false,
            lyrics_dirty: false,
            lyrics_alt: None,
            lyrics_alt_label: None,
            lyrics_alt_rx: None,
            lyrics_target: "en".to_string(),
            tag_form: None,
            add_to_playlist_song: None,
            delete_song: None,
            fade: None,
            placement_restored: false,
            placement_checked: std::time::Instant::now(),
            rename_buffer: ryuko::TextBuffer::new(""),
            rename_for: None,
        }
    }
}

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
        let sort = format!(
            "{}:{}",
            self.sort.field.key(),
            if self.sort.descending { "desc" } else { "asc" }
        );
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
            if let Some(field) = SortField::from_key(field) {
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

    pub fn toast(&mut self, text: impl Into<String>) {
        let text = text.into();
        // A message that ends in an ellipsis is a progress line, not news; the
        // panel only keeps what has finished.
        if !text.ends_with('…') {
            self.notifications.push(Notification {
                text: text.clone(),
                at: std::time::Instant::now(),
                read: false,
            });
            if self.notifications.len() > 40 {
                self.notifications.remove(0);
            }
        }
        self.toasts.push(Toast {
            text,
            frame: self.frame,
        });
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    /// The sidebar page named by `default_page`. Only the top-level entries are
    /// valid targets; anything else keeps Home.
    fn start_page(name: &str) -> Option<Page> {
        Page::NAV
            .iter()
            .map(|(page, label, _)| (*page, *label))
            .find(|(_, label)| label.eq_ignore_ascii_case(name.trim()))
            .map(|(page, _)| page)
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

    /// Loads every library list and opens the player once.
    pub fn load(&mut self, ui: &mut ryuko::Ui) {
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
            self.accent = crate::theme::pick_accent(&self.library.songs);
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

    fn resume_file() -> std::path::PathBuf {
        nari_core::paths::data_dir().join("resume.json")
    }

    /// Writes the current track and its position. Called from `sync_player`
    /// every few seconds, so a crash loses no more than that.
    fn save_resume(&mut self) {
        let Some(path) = self.now_path.clone() else {
            return;
        };
        if self.position <= 0.5 {
            return;
        }
        let payload = serde_json::json!({ "path": path, "position": self.position });
        let _ = std::fs::write(Self::resume_file(), payload.to_string());
        self.resume_saved_frame = self.frame;
    }

    /// Puts the remembered track back in the queue, paused where it stopped.
    /// `resume.json` is a convenience, not library data: a missing or stale
    /// entry is ignored instead of reported.
    fn restore_resume(&mut self) {
        let Ok(text) = std::fs::read_to_string(Self::resume_file()) else {
            return;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return;
        };
        let Some(path) = value.get("path").and_then(|value| value.as_str()) else {
            return;
        };
        let position = value
            .get("position")
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0);
        let Some(song) = self
            .library
            .songs
            .iter()
            .find(|song| song.path == path)
            .cloned()
        else {
            return;
        };
        let Some(player) = self.player.as_ref() else {
            return;
        };
        self.queue.load(
            vec![nari_core::queue::QueueEntry {
                song_id: song.id,
                path: song.path.clone(),
            }],
            0,
        );
        if player.load_queue(&[song.path.as_str()]).is_err() {
            return;
        }
        let _ = player.play_index(0);
        let _ = player.pause();
        self.resume_target = Some(position);
        self.resume_tries = 0;
        self.position = position;
        self.now_path = Some(song.path.clone());
        self.duration = song.duration_secs;
    }

    /// Mirrors libmpv into the state the interface draws from.
    pub fn sync_player(&mut self) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        let _ = player.poll();
        let status: PlaybackStatus = player.status();
        self.position = status.position_secs;
        self.duration = status.duration_secs;
        self.playing = matches!(status.state, PlayerState::Playing);
        self.now_path = status.path;
        // mpv reports no duration for a moment after a load starts; the library
        // row already knows it, so the bar does not flash 0:00.
        if self.duration <= 0.0 {
            if let Some(duration) = self.now_playing().map(|song| song.duration_secs) {
                self.duration = duration;
            }
        }
        if let Some(target) = self.resume_target {
            if (self.position - target).abs() < 1.5 {
                self.resume_target = None;
            } else if self.duration > 0.0 {
                // A seek issued before mpv finishes loading is dropped, so it
                // is retried for about two seconds and then given up on.
                let _ = self.player.as_ref().map(|player| player.seek_to(target));
                self.resume_tries += 1;
                if self.resume_tries > 120 {
                    self.resume_target = None;
                }
            }
        }
        if self.now_path.is_some()
            && self.position > 0.5
            && self.frame.wrapping_sub(self.resume_saved_frame) > 60
        {
            self.save_resume();
        }

        self.scrobbler.observe(
            self.now_path.as_deref(),
            self.position,
            self.playing,
            &self.settings,
            |path| {
                self.library
                    .songs
                    .iter()
                    .find(|song| song.path == path)
                    .cloned()
            },
        );

        let presence = self.now_playing().map(|song| crate::discord::Presence {
            title: song.title.clone(),
            artist: song.artists.join(", "),
            album: song.album.clone().unwrap_or_default(),
            started_at: self
                .scrobbler
                .started_at()
                .unwrap_or_else(nari_core::db::now_secs),
        });
        self.discord.update(&self.settings, presence);
    }

    /// Loads lyrics for the track on screen, once per track. Called after the
    /// status sync, because the demo pipeline points the bar at its song later
    /// in the frame.
    pub fn refresh_lyrics(&mut self) {
        if self.page != Page::Lyrics && self.page != Page::Fullscreen {
            return;
        }
        let current = self.now_playing().map(|song| {
            (
                song.id,
                song.path.clone(),
                song.title.clone(),
                song.artists.first().cloned(),
                song.album.clone(),
                song.duration_secs,
            )
        });
        if let Some((id, path, title, artist, album, duration)) = current {
            if self.lyrics_for != Some(id) {
                self.lyrics_for = Some(id);
                self.clear_lyrics_alt();
                self.lyrics = nari_core::lyrics::lyrics_for(
                    std::path::Path::new(&path),
                    &title,
                    artist.as_deref().unwrap_or(""),
                    album.as_deref(),
                    duration,
                );
            }
        }
    }

    /// Plays a song from the visible list, so next/previous walk what the
    /// listener is looking at rather than the whole library.
    pub fn play_from(&mut self, ids: &[i64], song_id: i64) {
        let entries: Vec<nari_core::queue::QueueEntry> = ids
            .iter()
            .filter_map(|id| self.library.song(*id))
            .map(|song| nari_core::queue::QueueEntry {
                song_id: song.id,
                path: song.path.clone(),
            })
            .collect();
        let start = ids.iter().position(|id| *id == song_id).unwrap_or(0);
        self.queue.load(entries, start);

        if let Some(player) = self.player.as_ref() {
            let paths: Vec<&str> = self
                .queue
                .entries()
                .iter()
                .map(|entry| entry.path.as_str())
                .collect();
            let _ = player.load_queue(&paths);
            let _ = player.play_index(start);
        }

        if let Some(song) = self.library.song(song_id) {
            self.lyrics_for = None;
            self.lyrics = None;
            self.lyrics_alt = None;
            self.lyrics_alt_label = None;
            if let Some(db) = &self.db {
                let _ = queries::record_play(db, song.id);
            }
            self.accent = song
                .accent
                .as_deref()
                .and_then(crate::theme::parse_hex)
                .or(self.accent);
        }
    }

    pub fn play_pause(&mut self) {
        if !self.settings.fade_playback {
            if let Some(player) = self.player.as_ref() {
                let _ = player.toggle();
            }
            return;
        }
        // A second press during a ramp finishes it instead of stacking another.
        if self.fade.is_some() {
            self.finish_fade();
            return;
        }
        let base = if self.muted { 0.0 } else { self.volume };
        let fade = Fade {
            started: std::time::Instant::now(),
            up: !self.playing,
            base,
        };
        let starting = fade.up;
        if starting {
            if let Some(player) = self.player.as_ref() {
                let _ = player.resume();
            }
        }
        self.fade = Some(fade);
    }

    /// Steps the play/pause ramp. Called once per frame, after the status sync.
    pub fn tick_fade(&mut self) {
        let Some(fade) = self.fade.as_ref() else {
            return;
        };
        let (level, done) = fade.level();
        if let Some(player) = self.player.as_ref() {
            let _ = player.set_volume(level);
        }
        if done {
            self.finish_fade();
        }
    }

    /// Ends a ramp where it is: volume back to normal, and a fading-out pause
    /// applied now rather than in another frame.
    fn finish_fade(&mut self) {
        let Some(fade) = self.fade.take() else {
            return;
        };
        if let Some(player) = self.player.as_ref() {
            let _ = player.set_volume(fade.base);
            if !fade.up {
                let _ = player.pause();
            }
        }
    }

    /// Moves the file to the Recycle Bin and drops the row. Playback stops
    /// first, because Windows refuses to recycle a file mpv still has open.
    pub fn delete_file(&mut self, song_id: i64) {
        let Some(path) = self.song_path(song_id) else {
            return;
        };
        if self.now_playing().map(|song| song.id) == Some(song_id) {
            if let Some(player) = self.player.as_ref() {
                let _ = player.stop();
            }
            self.now_path = None;
        }
        match nari_core::trash::move_to_recycle_bin(std::path::Path::new(&path)) {
            Ok(()) => {
                if let Some(db) = &self.db {
                    let _ = queries::delete_song(db, song_id);
                }
                self.library.songs.retain(|song| song.id != song_id);
                self.toast("Moved to the Recycle Bin");
            }
            Err(error) => {
                log::warn!("recycle {path}: {error}");
                self.toast("Could not move the file to the Recycle Bin");
            }
        }
    }

    /// Pushes the current queue order to mpv and starts the current entry.
    /// Needed after any reorder, because mpv keeps its own copy of the list.
    pub fn apply_queue(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let paths: Vec<&str> = self
            .queue
            .entries()
            .iter()
            .map(|entry| entry.path.as_str())
            .collect();
        if !paths.is_empty() && player.load_queue(&paths).is_ok() {
            let _ = player.play_index(self.queue.position());
        }
    }

    /// Minutes until playback pauses, or `None` to cancel. The deadline lives in
    /// the player so it still fires while the interface is idle.
    pub fn set_sleep_timer(&mut self, minutes: Option<u32>) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        match minutes {
            Some(minutes) => {
                player.set_sleep_timer(std::time::Duration::from_secs(u64::from(minutes) * 60));
                self.toast(format!("Sleep timer: {minutes} minutes"));
            }
            None => {
                player.clear_sleep_timer();
                self.toast("Sleep timer off");
            }
        }
    }

    /// Tracks sharing artists or genres with this one, for the song page.
    pub fn similar_songs(&self, song_id: i64, limit: i64) -> Vec<Song> {
        self.db
            .as_ref()
            .and_then(|db| nari_core::stats::similar_songs(db, song_id, limit).ok())
            .unwrap_or_default()
    }

    pub fn toggle_favorite(&mut self, song_id: i64) {
        let Some(song) = self.library.song(song_id).cloned() else {
            return;
        };
        let value = !song.is_favorite;
        if let Some(db) = &self.db {
            let _ = queries::set_favorite(db, song_id, value);
        }
        if let Some(entry) = self.library.songs.iter_mut().find(|s| s.id == song_id) {
            entry.is_favorite = value;
        }
    }

    /// Appends every id to the queue. Returns how many had a path.
    pub fn queue_ids(&mut self, ids: &[i64]) -> usize {
        let mut added = 0;
        for id in ids {
            if let Some(path) = self.song_path(*id) {
                self.queue
                    .append(nari_core::queue::QueueEntry { song_id: *id, path });
                added += 1;
            }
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
            if let Some(db) = &self.db {
                let _ = queries::set_favorite(db, *id, value);
            }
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
            if let Some(db) = &self.db {
                let _ = nari_core::library::set_song_blacklisted(db, *id, value);
            }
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
                if let Some(path) = self.song_path(song_id) {
                    self.queue
                        .play_next(nari_core::queue::QueueEntry { song_id, path });
                    self.toast("Playing next");
                }
            }
            RowAction::Queue => {
                if let Some(path) = self.song_path(song_id) {
                    self.queue
                        .append(nari_core::queue::QueueEntry { song_id, path });
                    self.toast("Added to queue");
                }
            }
            RowAction::Favorite => self.toggle_favorite(song_id),
            RowAction::Info => self.navigate(Page::SongInfo(song_id)),
            RowAction::Album => {
                let album = self
                    .library
                    .song(song_id)
                    .and_then(|song| song.album.clone());
                let album_id = album.and_then(|album| {
                    self.library
                        .albums
                        .iter()
                        .find(|entry| entry.title == album)
                        .map(|entry| entry.id)
                });
                if let Some(album_id) = album_id {
                    self.navigate(Page::AlbumInfo(album_id));
                }
            }
            RowAction::Reparse => {
                if let (Some(db), Some(path)) = (&self.db, self.song_path(song_id)) {
                    let _ = nari_core::scan::rescan_file(db, std::path::Path::new(&path));
                }
                self.reload(ui);
                self.toast("Song re-read");
            }
            RowAction::Blacklist(value) => {
                if let Some(db) = &self.db {
                    let _ = nari_core::library::set_song_blacklisted(db, song_id, value);
                }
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
                    #[cfg(windows)]
                    let _ = std::process::Command::new("explorer")
                        .arg(format!("/select,{path}"))
                        .spawn();
                    #[cfg(not(windows))]
                    let _ = std::process::Command::new("xdg-open")
                        .arg(
                            std::path::Path::new(&path)
                                .parent()
                                .unwrap_or(Path::new(".")),
                        )
                        .spawn();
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
                if let Some(db) = &self.db {
                    let _ = queries::delete_song(db, song_id);
                }
                self.library.songs.retain(|song| song.id != song_id);
                if self.now_playing().map(|song| song.id) == Some(song_id) {
                    if let Some(player) = self.player.as_ref() {
                        let _ = player.stop();
                    }
                    self.now_path = None;
                }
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

    fn song_path(&self, song_id: i64) -> Option<String> {
        self.library.song(song_id).map(|song| song.path.clone())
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

    pub fn next(&mut self) {
        let Some(index) = self.queue.next_index() else {
            return;
        };
        if let Some(player) = self.player.as_ref() {
            let _ = player.play_index(index);
        }
        self.queue.set_position(index);
    }

    pub fn previous(&mut self) {
        let Some(index) = self.queue.previous_index() else {
            return;
        };
        if let Some(player) = self.player.as_ref() {
            let _ = player.play_index(index);
        }
        self.queue.set_position(index);
    }

    pub fn seek_to(&mut self, seconds: f64) {
        if let Some(player) = self.player.as_ref() {
            let _ = player.seek_to(seconds);
        }
    }

    /// The combination bound to a shortcut action. A stored string that cannot
    /// be read falls back to the shipped default rather than disabling the key.
    pub fn key_combo(&self, action: &str, default: &str) -> ryuko::KeyCombo {
        let stored = self
            .settings
            .keyboard_shortcuts
            .get(action)
            .map(String::as_str)
            .unwrap_or(default);
        crate::shortcuts::combo(stored)
            .or_else(|| crate::shortcuts::combo(default))
            .unwrap_or_default()
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        let volume = if self.muted { 0.0 } else { self.volume };
        if let Some(player) = self.player.as_ref() {
            let _ = player.set_volume(volume);
        }
    }

    pub fn toggle_shuffle(&mut self) {
        if self.queue.is_shuffled() {
            self.queue.unshuffle();
        } else {
            self.queue.shuffle();
        }
        self.apply_queue();
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat {
            nari_core::queue::RepeatMode::Off => nari_core::queue::RepeatMode::All,
            nari_core::queue::RepeatMode::All => nari_core::queue::RepeatMode::One,
            nari_core::queue::RepeatMode::One => nari_core::queue::RepeatMode::Off,
        };
        self.queue.set_repeat(self.repeat);
    }

    /// Moves the playhead by `delta` seconds, kept inside the track.
    pub fn nudge_seek(&mut self, delta: f64) {
        if self.now_playing().is_none() {
            return;
        }
        let target = (self.position + delta).clamp(0.0, self.duration.max(0.0));
        self.seek_to(target);
    }
    pub fn set_volume(&mut self, volume: f64) {
        self.volume = volume.clamp(0.0, 100.0);
        self.settings.volume = self.volume;
        if let Some(player) = self.player.as_ref() {
            let _ = player.set_volume(self.volume);
        }
        if let Some(db) = &self.db {
            let _ = self.settings.save(db);
        }
    }

    pub fn save_settings(&self) {
        if let Some(db) = &self.db {
            let _ = self.settings.save(db);
        }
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
        self.accent = crate::theme::pick_accent(&self.library.songs);
        self.sync_watch();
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
            let root = self.library.folders.iter().find(|folder| {
                !folder.is_blacklisted && path.starts_with(&folder.path.to_lowercase())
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
        let (tx, rx) = std::sync::mpsc::channel();
        self.job_rxs.push(rx);
        std::thread::spawn(move || {
            let _ = tx.send(task());
        });
    }

    /// Runs a slow task off the UI thread and reports it when it finishes.
    /// The task gets its own database connection because a rusqlite handle
    /// cannot be shared across threads.
    pub fn spawn_job(&mut self, name: &str, task: impl FnOnce() -> String + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.job_rxs.push(rx);
        self.toast(format!("{name}…"));
        std::thread::spawn(move || {
            let _ = tx.send(task());
        });
    }

    pub fn poll_jobs(&mut self, ui: &mut ryuko::Ui) {
        if let Some(rx) = &self.lyrics_alt_rx {
            match rx.try_recv() {
                Ok((label, result)) => {
                    self.lyrics_alt_rx = None;
                    match result {
                        Ok(lines) => {
                            self.lyrics_alt = Some(lines);
                            self.lyrics_alt_label = Some(label);
                        }
                        Err(error) => self.toast(format!("No translation: {error}")),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.lyrics_alt_rx = None,
            }
        }
        if let Some(rx) = &self.cover_fetch_rx {
            match rx.try_recv() {
                Ok((song_id, result)) => {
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
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.cover_fetch_rx = None,
            }
        }
        if let Some(rx) = &self.metadata_rx {
            match rx.try_recv() {
                Ok((song_id, candidates)) => {
                    self.metadata_rx = None;
                    self.metadata_for = Some(song_id);
                    self.metadata_results = candidates;
                    if self.metadata_results.is_empty() {
                        self.metadata_for = None;
                        self.toast("No metadata matched this track");
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.metadata_rx = None,
            }
        }
        if let Some(rx) = &self.lyrics_rx {
            match rx.try_recv() {
                Ok((song_id, lyrics)) => {
                    self.lyrics_rx = None;
                    self.lyrics_for = Some(song_id);
                    self.lyrics = lyrics;
                    if self.lyrics.is_none() {
                        self.toast("No online lyrics found");
                    } else {
                        self.toast("Lyrics loaded");
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.lyrics_rx = None,
            }
        }
        let mut messages: Vec<String> = Vec::new();
        self.job_rxs.retain_mut(|rx| match rx.try_recv() {
            Ok(message) => {
                messages.push(message);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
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
    /// Asks GitHub for the newest release without blocking a frame.
    pub fn check_for_update(&mut self, announce: bool) {
        if self.update_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.update_rx = Some(rx);
        self.update_announce = announce;
        self.update_status = UpdateStatus::Checking;
        std::thread::spawn(move || {
            let result = nari_core::update::check(env!("CARGO_PKG_VERSION"))
                .map_err(|error| error.to_string());
            let _ = tx.send(result);
        });
    }

    pub fn poll_update(&mut self) {
        let Some(rx) = &self.update_rx else {
            return;
        };
        let announce = self.update_announce;
        match rx.try_recv() {
            Ok(Ok(release)) => {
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
            Ok(Err(message)) => {
                self.update_rx = None;
                self.online = false;
                self.update_announce = false;
                if announce {
                    self.toast(format!("Update check failed: {message}"));
                }
                self.update_status = UpdateStatus::Failed(message);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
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

    /// Moves the line under the playhead by `delta_ms`. The list is re-sorted
    /// afterwards, because a stamp can land before the previous line.
    pub fn nudge_lyric_line(&mut self, delta_ms: i64) {
        let Some(lyrics) = &mut self.lyrics else {
            return;
        };
        let position_ms = (self.position * 1000.0) as i64;
        let Some(index) = lyrics
            .active_index(position_ms)
            .or(if lyrics.lines.is_empty() {
                None
            } else {
                Some(0)
            })
        else {
            return;
        };
        if let Some(line) = lyrics.lines.get_mut(index) {
            line.time_ms = (line.time_ms + delta_ms).max(0);
            lyrics.synced = true;
            lyrics.lines.sort_by_key(|line| line.time_ms);
            self.lyrics_anchor = None;
            self.lyrics_dirty = true;
        }
    }

    /// Runs the translator over the current lines on its own thread and keeps
    /// the answer aligned with them. One request per line is the only shape the
    /// service keeps trustworthy, so a long song is slow but never scrambled.
    pub fn request_lyrics_alt(&mut self, translit: bool) {
        let Some(lyrics) = &self.lyrics else {
            self.toast("There are no lines to translate");
            return;
        };
        let lines: Vec<String> = lyrics.lines.iter().map(|line| line.text.clone()).collect();
        if lines.is_empty() {
            return;
        }
        let target = self.lyrics_target.clone();
        let label = if translit {
            "Romanized".to_string()
        } else {
            nari_core::lyrics::TRANSLATE_TARGETS
                .iter()
                .find(|(_, code)| *code == target)
                .map(|(name, _)| (*name).to_string())
                .unwrap_or_else(|| target.clone())
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.lyrics_alt_rx = Some(rx);
        self.toast(if translit {
            "Romanizing the lines…".to_string()
        } else {
            format!("Translating into {label}…")
        });
        std::thread::spawn(move || {
            let result = nari_core::lyrics::translate_lines(&lines, &target, translit);
            let _ = tx.send((label, result));
        });
    }

    /// Drops the aid line, so the page goes back to the plain lyrics.
    pub fn clear_lyrics_alt(&mut self) {
        self.lyrics_alt = None;
        self.lyrics_alt_label = None;
    }
    /// Sets the line under the playhead to the current position.
    pub fn stamp_lyric_line(&mut self) {
        let Some(lyrics) = &self.lyrics else {
            return;
        };
        let position_ms = (self.position * 1000.0) as i64;
        match lyrics.active_index(position_ms) {
            Some(index) => {
                if let Some(line) = lyrics.lines.get(index) {
                    let delta = position_ms - line.time_ms;
                    self.nudge_lyric_line(delta);
                }
            }
            // Before the first line nothing is active, so the first line takes
            // the stamp instead of the edit going nowhere.
            None if !lyrics.lines.is_empty() => {
                let delta = position_ms - lyrics.lines[0].time_ms;
                self.nudge_lyric_line(delta);
            }
            None => {}
        }
    }

    /// Writes the current times beside the audio and re-reads them.
    pub fn save_lyric_timing(&mut self) {
        let Some(song) = self.now_playing().cloned() else {
            return;
        };
        let Some(text) = self.lyrics.as_ref().and_then(nari_core::lyrics::to_lrc) else {
            self.toast("There is nothing timed to save");
            return;
        };
        match nari_core::lyrics::save_lrc(std::path::Path::new(&song.path), &text) {
            Ok(()) => {
                self.lyrics = nari_core::lyrics::local_lyrics(std::path::Path::new(&song.path));
                self.lyrics_anchor = None;
                self.lyrics_dirty = false;
                self.toast("Timing saved");
            }
            Err(error) => self.toast(format!("Could not save the timing: {error}")),
        }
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

    /// Opens the lyrics text for editing. The buffer starts from what is on
    /// screen, so a fetched copy can be corrected and saved as a local file.
    pub fn begin_lyrics_edit(&mut self) {
        let Some(song_id) = self.now_playing().map(|song| song.id) else {
            return;
        };
        let text = self
            .lyrics
            .as_ref()
            .and_then(nari_core::lyrics::to_lrc)
            .unwrap_or_default();
        self.lyrics_edit = Some(ryuko::TextBuffer::with_capacity(&text, 64 * 1024));
        self.lyrics_edit_for = Some(song_id);
    }

    /// Writes the edited text beside the audio file and reads it back, so the
    /// page shows exactly what was saved.
    pub fn save_lyrics_edit(&mut self) {
        let Some(song_id) = self.lyrics_edit_for else {
            return;
        };
        let Some(song) = self.library.song(song_id).cloned() else {
            self.cancel_lyrics_edit();
            return;
        };
        let Some(buffer) = &self.lyrics_edit else {
            return;
        };
        let text = buffer.as_str().to_string();
        match nari_core::lyrics::save_lrc(std::path::Path::new(&song.path), &text) {
            Ok(()) => {
                self.lyrics = nari_core::lyrics::local_lyrics(std::path::Path::new(&song.path));
                self.lyrics_anchor = None;
                self.cancel_lyrics_edit();
                self.toast("Lyrics saved");
            }
            Err(error) => self.toast(format!("Could not save the lyrics: {error}")),
        }
    }

    pub fn cancel_lyrics_edit(&mut self) {
        self.lyrics_edit = None;
        self.lyrics_edit_for = None;
    }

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

    /// The song the tag form is editing, or the one playing when no form is
    /// open.
    fn song_for_edit(&self) -> i64 {
        self.tag_form
            .as_ref()
            .map(|form| form.song_id)
            .or_else(|| self.now_playing().map(|song| song.id))
            .unwrap_or_default()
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn fade(up: bool, elapsed: Duration) -> Fade {
        Fade {
            started: Instant::now() - elapsed,
            up,
            base: 80.0,
        }
    }

    /// `Instant` has a coarser clock than a float, so the endpoints are
    /// compared with a tolerance rather than exactly.
    fn near(left: (f64, bool), right: (f64, bool)) -> bool {
        (left.0 - right.0).abs() < 0.01 && left.1 == right.1
    }

    #[test]
    fn a_fade_in_starts_at_silence_and_ends_at_the_set_volume() {
        assert!(near(fade(true, Duration::ZERO).level(), (0.0, false)));
        assert!(near(
            fade(true, Duration::from_secs_f32(Fade::SECS)).level(),
            (80.0, true)
        ));
    }

    #[test]
    fn a_fade_out_starts_at_the_set_volume_and_ends_at_silence() {
        assert!(near(fade(false, Duration::ZERO).level(), (80.0, false)));
        assert!(near(
            fade(false, Duration::from_secs_f32(Fade::SECS)).level(),
            (0.0, true)
        ));
    }
    #[test]
    fn a_cover_name_drops_characters_a_file_cannot_hold() {
        let song = nari_core::ipc::Song {
            id: 1,
            path: "C:/Music/a.flac".to_string(),
            title: "Track".to_string(),
            artists: vec!["A/B".to_string()],
            album: Some("C:D".to_string()),
            album_artists: Vec::new(),
            cover_path: Some("C:/cache/cover.png".to_string()),
            accent: None,
            genres: Vec::new(),
            duration_secs: 1.0,
            track_number: None,
            disk_number: None,
            year: None,
            is_favorite: false,
            is_blacklisted: false,
        };
        assert_eq!(artwork_file_name_for(&song), "A B - C D.png");
    }
}
