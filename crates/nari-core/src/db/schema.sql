PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS music_folders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    path TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    parent_id INTEGER REFERENCES music_folders(id) ON DELETE SET NULL,
    is_blacklisted INTEGER NOT NULL DEFAULT 0,
    is_blacklisted_updated_at INTEGER NOT NULL,
    folder_created_at INTEGER,
    last_modified_at INTEGER,
    last_changed_at INTEGER,
    last_parsed_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_music_folders_parent ON music_folders(parent_id);
CREATE INDEX IF NOT EXISTS idx_music_folders_blacklisted ON music_folders(is_blacklisted);

CREATE TABLE IF NOT EXISTS artists (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    name_ci TEXT NOT NULL,
    is_favorite INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_artists_name_ci ON artists(name_ci);

CREATE TABLE IF NOT EXISTS albums (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    title_ci TEXT NOT NULL,
    year INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(title_ci, year)
);
CREATE INDEX IF NOT EXISTS idx_albums_year ON albums(year);

CREATE TABLE IF NOT EXISTS genres (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    name_ci TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS songs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    path TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    title_ci TEXT NOT NULL,
    duration REAL NOT NULL DEFAULT 0,
    skip_count INTEGER NOT NULL DEFAULT 0,
    is_favorite INTEGER NOT NULL DEFAULT 0,
    sample_rate INTEGER,
    bit_rate INTEGER,
    no_of_channels INTEGER,
    year INTEGER,
    disk_number INTEGER,
    track_number INTEGER,
    folder_id INTEGER REFERENCES music_folders(id) ON DELETE SET NULL,
    is_blacklisted INTEGER NOT NULL DEFAULT 0,
    is_blacklisted_updated_at INTEGER NOT NULL,
    is_favorite_updated_at INTEGER NOT NULL,
    file_created_at INTEGER NOT NULL,
    file_modified_at INTEGER NOT NULL,
    file_size INTEGER NOT NULL DEFAULT 0,
    cover_path TEXT,
    accent TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_songs_title_ci ON songs(title_ci);
CREATE INDEX IF NOT EXISTS idx_songs_year ON songs(year);
CREATE INDEX IF NOT EXISTS idx_songs_track ON songs(track_number);
CREATE INDEX IF NOT EXISTS idx_songs_created ON songs(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_songs_modified ON songs(file_modified_at DESC);
CREATE INDEX IF NOT EXISTS idx_songs_folder ON songs(folder_id);
CREATE INDEX IF NOT EXISTS idx_songs_favorite ON songs(is_favorite);
CREATE INDEX IF NOT EXISTS idx_songs_blacklisted ON songs(is_blacklisted);
CREATE INDEX IF NOT EXISTS idx_songs_skip ON songs(skip_count DESC);

CREATE TABLE IF NOT EXISTS artworks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    path TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT 'LOCAL',
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS palettes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    artwork_id INTEGER NOT NULL REFERENCES artworks(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    UNIQUE(artwork_id)
);

CREATE TABLE IF NOT EXISTS palette_swatches (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    palette_id INTEGER NOT NULL REFERENCES palettes(id) ON DELETE CASCADE,
    population INTEGER NOT NULL,
    hex TEXT NOT NULL,
    hsl TEXT NOT NULL,
    swatch_type TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS playlists (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    name_ci TEXT NOT NULL,
    cover_path TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_playlists_name_ci ON playlists(name_ci);

CREATE TABLE IF NOT EXISTS smart_playlists (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    rules TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_smart_playlists_name ON smart_playlists(name COLLATE NOCASE);

CREATE TABLE IF NOT EXISTS play_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    playback_percentage REAL NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_play_events_song ON play_events(song_id);

CREATE TABLE IF NOT EXISTS seek_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    position REAL NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS skip_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    position REAL NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS play_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_play_history_created ON play_history(created_at DESC);

CREATE TABLE IF NOT EXISTS scrobble_queue (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    song_id INTEGER REFERENCES songs(id) ON DELETE SET NULL,
    start_time_secs INTEGER NOT NULL,
    operation_type TEXT NOT NULL,
    track_title TEXT NOT NULL,
    artist_names TEXT NOT NULL,
    status TEXT NOT NULL,
    retry_count INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS user_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    data TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS user_keyboard_shortcuts (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    shortcuts TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS user_equalizer_preset (
    preset_name TEXT PRIMARY KEY,
    frequency_bands TEXT NOT NULL,
    is_enabled INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS ignored_artists (
    artist_id INTEGER PRIMARY KEY REFERENCES artists(id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS ignored_featuring_artists (
    artist_id INTEGER PRIMARY KEY REFERENCES artists(id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS ignored_duplicate_metadata (
    duplicate_group_id TEXT PRIMARY KEY,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS artists_songs (
    artist_id INTEGER NOT NULL REFERENCES artists(id) ON DELETE CASCADE,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (artist_id, song_id)
);
CREATE INDEX IF NOT EXISTS idx_artists_songs_song ON artists_songs(song_id);

CREATE TABLE IF NOT EXISTS album_songs (
    album_id INTEGER NOT NULL REFERENCES albums(id) ON DELETE CASCADE,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (album_id, song_id)
);
CREATE INDEX IF NOT EXISTS idx_album_songs_song ON album_songs(song_id);

CREATE TABLE IF NOT EXISTS genres_songs (
    genre_id INTEGER NOT NULL REFERENCES genres(id) ON DELETE CASCADE,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (genre_id, song_id)
);

CREATE TABLE IF NOT EXISTS albums_artists (
    album_id INTEGER NOT NULL REFERENCES albums(id) ON DELETE CASCADE,
    artist_id INTEGER NOT NULL REFERENCES artists(id) ON DELETE CASCADE,
    PRIMARY KEY (album_id, artist_id)
);

CREATE TABLE IF NOT EXISTS artworks_songs (
    artwork_id INTEGER NOT NULL REFERENCES artworks(id) ON DELETE CASCADE,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    PRIMARY KEY (artwork_id, song_id)
);
CREATE INDEX IF NOT EXISTS idx_artworks_songs_song ON artworks_songs(song_id);

CREATE TABLE IF NOT EXISTS playlists_songs (
    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, song_id)
);
CREATE INDEX IF NOT EXISTS idx_playlists_songs_order ON playlists_songs(playlist_id, position);

CREATE TABLE IF NOT EXISTS pending_tag_writes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    payload TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS shuffle_history (
    queue_id TEXT NOT NULL,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    played_at INTEGER NOT NULL,
    PRIMARY KEY (queue_id, song_id)
);
