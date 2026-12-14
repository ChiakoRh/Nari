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

    /// Album and artist grids keep a `TileOrder`; the song lists keep a `Sort`.
    pub fn sorts_tiles(self) -> bool {
        matches!(self, Self::Albums | Self::Artists)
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
}

/// The two-way order both tile grids offer: by name, or by how many songs the
/// entry holds. The grids used to spend a `SortField` variant on this and then
/// repair the shared sort state on every frame; a separate type cannot end up
/// holding a song sort at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TileOrder {
    #[default]
    Name,
    Count,
}

impl TileOrder {
    pub fn key(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Count => "count",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "name" => Self::Name,
            "count" => Self::Count,
            _ => return None,
        })
    }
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

/// One tile of the "wrong photo?" picker: the source, the artist name that
/// source answered with, the image URL, a saved preview and its texture once
/// it is loaded.
pub struct PhotoTile {
    pub source: &'static str,
    pub label: String,
    pub url: String,
    pub preview: String,
    pub texture: Option<ryuko::Texture>,
}

/// The artist whose photo is being replaced, and the tiles the sources gave:
/// source label, artist name, image URL, preview path.
pub type PhotoResult = (i64, Vec<(&'static str, String, String, String)>);

/// The artist whose photo is being replaced, and what the sources offered.
pub struct PhotoPick {
    pub artist_id: i64,
    pub name: String,
    pub loading: bool,
    pub tiles: Vec<PhotoTile>,
    /// A link the listener pasted, for a photo no source has.
    pub link: ryuko::TextBuffer,
    pub choosing: bool,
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

    /// Every field reaches the writer, so an emptied one clears the tag. A
    /// number that cannot be read is an error rather than a silent skip: the
    /// old code sent `None`, which the writer treats as "leave it alone", and
    /// a cleared year came back on the next scan.
    pub fn to_edit(&self) -> std::result::Result<nari_core::tags::TagEdit, String> {
        /// Zero clears the frame; no year, track or disc is numbered 0.
        fn number(text: &str, label: &str) -> std::result::Result<Option<i64>, String> {
            let text = text.trim();
            if text.is_empty() {
                return Ok(Some(0));
            }
            text.parse::<i64>()
                .map(Some)
                .map_err(|_| format!("{label} must be a number"))
        }
        Ok(nari_core::tags::TagEdit {
            title: Some(self.title.as_str().trim().to_string()),
            artists: Some(split_list(self.artists.as_str())),
            album: Some(self.album.as_str().trim().to_string()),
            album_artists: Some(split_list(self.album_artists.as_str())),
            year: number(self.year.as_str(), "Year")?,
            track_number: number(self.track.as_str(), "Track")?,
            disk_number: number(self.disk.as_str(), "Disc")?,
            genres: Some(split_list(self.genres.as_str())),
        })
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

    /// The album a song belongs to. Titles repeat across artists ("Greatest
    /// Hits"), so a matching album artist decides before the bare title does;
    /// the old title-only lookup opened whichever album sorted first.
    pub fn album_of(&self, song: &Song) -> Option<&Album> {
        let title = song.album.as_deref()?;
        let credited = if song.album_artists.is_empty() {
            &song.artists
        } else {
            &song.album_artists
        };
        let mut fallback: Option<&Album> = None;
        for album in &self.albums {
            if !album.title.eq_ignore_ascii_case(title) {
                continue;
            }
            if credited.iter().any(|name| {
                album
                    .artist_names
                    .iter()
                    .any(|other| other.eq_ignore_ascii_case(name))
            }) {
                return Some(album);
            }
            fallback.get_or_insert(album);
        }
        fallback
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

/// The answer to one lyrics lookup: the song, the lines and the steps it took.
pub type LyricsLookup = (i64, Option<Lyrics>, Vec<String>);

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
    /// Song ids in the order mpv's own playlist holds them. Kept so a
    /// reshuffle can be sent as moves instead of a reload, which would start
    /// the playing track again from zero.
    pub mpv_order: Vec<i64>,
    /// Song the smart-shuffle memory already holds, so one track is written
    /// once even though the status is synced every frame.
    pub shuffle_recorded: Option<i64>,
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
    pub job_rxs: Vec<Job<String>>,
    pub export_picker: bool,
    pub import_picker: bool,
    pub nora_picker: bool,
    pub song_grid: GridState,
    pub detail_grid: GridState,
    pub sort: Sort,
    pub filter: Filter,
    pub tile_order: TileOrder,
    /// History's own two-way order. It used to live in `SortField::MostPlayed`,
    /// which made a song sort enum carry a page mode.
    pub history_most_played: bool,

    pub accent: Option<(u8, u8, u8)>,
    /// The playing cover's six swatches, when it has them.
    pub palette: Option<nari_core::palette::Swatches>,
    /// Median luma, neutral share and coverage measured with those swatches.
    pub palette_meta: Option<nari_core::palette::Meta>,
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
    /// One entry per lookup, so a failed lyric search explains itself.
    pub lyrics_log: Vec<String>,
    pub lyrics_rx: Option<Job<LyricsLookup>>,
    /// A metadata lookup started from the song edit page.
    pub metadata_rx: Option<Job<(i64, Vec<nari_core::metadata::Candidate>)>>,
    /// Song the metadata dialog belongs to; the candidates are its result.
    pub metadata_for: Option<i64>,
    pub metadata_results: Vec<nari_core::metadata::Candidate>,
    /// Set by the song edit page; the frame loop turns it into a lookup once
    /// the form has been put back into the state.
    pub metadata_search_requested: bool,
    /// A downloaded online cover waiting to be written to a song.
    pub cover_fetch_rx: Option<Job<(i64, nari_core::Result<Vec<u8>>)>>,
    /// One shot per launch: fill in artist photos that were never fetched.
    artists_fetched: bool,
    /// The artist photo picker, and the search feeding it.
    pub photo_pick: Option<PhotoPick>,
    pub photo_rx: Option<Job<PhotoResult>>,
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
    pub lyrics_alt_rx: Option<Job<(String, nari_core::Result<Vec<String>>)>>,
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
    pub update_rx: Option<Job<Result<Option<nari_core::update::Release>, String>>>,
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
    /// A slider drag changes a setting on every frame, and each write is a
    /// synchronous SQLite commit. The first change of a burst is written at
    /// once, the rest wait until the value has been quiet for a moment.
    settings_dirty: bool,
    settings_dirty_at: std::time::Instant,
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
            mpv_order: Vec::new(),
            shuffle_recorded: None,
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
            nora_picker: false,
            song_grid: GridState::new(0),
            detail_grid: GridState::new(0),
            sort: Sort::default(),
            filter: Filter::All,
            tile_order: TileOrder::Name,
            history_most_played: false,
            accent: None,
            palette: None,
            palette_meta: None,
            accent_applied: None,
            toasts: Vec::new(),
            notifications: Vec::new(),
            frame: 0,
            lyrics: None,
            lyrics_for: None,
            stats: None,
            stats_at: std::time::Instant::now(),
            lyrics_log: Vec::new(),
            lyrics_rx: None,
            metadata_rx: None,
            metadata_for: None,
            metadata_results: Vec::new(),
            metadata_search_requested: false,
            cover_fetch_rx: None,
            artists_fetched: false,
            photo_pick: None,
            photo_rx: None,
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
            settings_dirty: false,
            settings_dirty_at: std::time::Instant::now(),
            placement_restored: false,
            placement_checked: std::time::Instant::now(),
            rename_buffer: ryuko::TextBuffer::new(""),
            rename_for: None,
        }
    }
}

mod jobs;
mod library;

pub use jobs::Job;
mod lyrics;
mod metadata;
mod nav;
mod playback;
mod prefs;
mod update;

impl State {
    /// The room and control colours for the current track, from the six-role
    /// rule. A cover stored before the rule existed has no measurements, so the
    /// single accent stands in until the backfill job reaches its row.
    pub fn theme_spec(&self) -> Option<crate::theme::ThemeSpec> {
        use nari_core::palette;
        if let (Some(swatches), Some(meta)) = (self.palette, self.palette_meta) {
            let analysis = palette::Analysis { swatches, meta };
            if let Some(spec) = crate::theme::ThemeSpec::from_roles(palette::roles(&analysis)) {
                return Some(spec);
            }
        }
        self.accent.map(crate::theme::ThemeSpec::from_accent)
    }

    /// Runs a write against the shared connection and reports a failure. The
    /// interface has already drawn the change, so a silent error would leave
    /// the screen claiming something the database never stored.
    pub(crate) fn write(
        &mut self,
        run: impl FnOnce(&nari_core::Database) -> nari_core::Result<()>,
        action: &str,
    ) {
        let Some(db) = self.db.as_ref() else {
            return;
        };
        let result = run(db);
        if let Err(error) = result {
            self.toast(format!("Could not {action}: {error}"));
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
            palette: None,
            palette_meta: None,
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
