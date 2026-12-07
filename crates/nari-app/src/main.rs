// SPDX-License-Identifier: GPL-3.0-or-later

//! Nari, a desktop music player.

use std::collections::HashMap;
use std::path::Path;

use nari_core::{
    ipc::{PlayerState, Song},
    player::Player,
    queries, scan, Database, DEFAULT_MUSIC_EXTENSIONS,
};
use ryuko::{
    icons, App, AppDesc, BadgeOpts, BoxOpts, ButtonOpts, ButtonVariant, Color, ControlSize, Font,
    FontRole, GridColumn, GridOpts, GridState, ImageOpts, InputOpts, NavOpts, ProgressOpts,
    ScrollOpts, Size, TextAlign, TextBuffer, Texture, ThemeChoice, ThemeMode, Token, Tone, Ui,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Search,
    Recents,
    Songs,
    Albums,
    Artists,
    Playlists,
}

impl Page {
    const ALL: [(Self, &str, &str); 7] = [
        (Self::Home, "Home", icons::HOUSE),
        (Self::Search, "Search", icons::SEARCH),
        (Self::Recents, "Recents", icons::HISTORY),
        (Self::Songs, "Songs", icons::MUSIC),
        (Self::Albums, "Albums", icons::GRID_3X3),
        (Self::Artists, "Artists", icons::USERS),
        (Self::Playlists, "Playlists", icons::LIST),
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Search => "Search",
            Self::Recents => "Recents",
            Self::Songs => "Songs",
            Self::Albums => "Albums",
            Self::Artists => "Artists",
            Self::Playlists => "Playlists",
        }
    }
}

struct State {
    page: Page,
    theme: ThemeChoice,
    playing: bool,
    position: f64,
    duration: f64,
    now_path: Option<String>,
    player: Option<Player>,
    fonts_ready: bool,
    body_font: Option<Font>,
    display_font: Option<Font>,
    library_ready: bool,
    songs: Vec<Song>,
    covers: HashMap<i64, Texture>,
    grid: GridState,
    search: TextBuffer,
    accent: Option<(u8, u8, u8)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            page: Page::Home,
            theme: ThemeChoice::System,
            playing: false,
            position: 0.0,
            duration: 0.0,
            now_path: None,
            player: None,
            fonts_ready: false,
            body_font: None,
            display_font: None,
            library_ready: false,
            songs: Vec::new(),
            covers: HashMap::new(),
            grid: GridState::new(0),
            search: TextBuffer::new(""),
            accent: None,
        }
    }
}

fn load_library(ui: &mut Ui, state: &mut State) {
    if state.library_ready {
        return;
    }
    state.library_ready = true;
    if let Ok(db) = Database::open() {
        state.songs = queries::all_songs(&db).unwrap_or_default();
        state.grid = GridState::new(state.songs.len());
    }

    for song in &state.songs {
        if let Some(path) = &song.cover_path {
            if let Some((texture, _, _)) = ui.image_load(path) {
                state.covers.insert(song.id, texture);
            }
        }
    }

    state.accent = pick_accent(&state.songs);

    if let Ok(player) = Player::new() {
        let paths: Vec<&str> = state.songs.iter().map(|song| song.path.as_str()).collect();
        let loaded = player.load_queue(&paths).is_ok();
        if loaded {
            let _ = player.pause();
        }
        state.player = Some(player);
    }
}

/// Mirrors libmpv into the state the interface draws from.
fn sync_player(state: &mut State) {
    let Some(player) = state.player.as_mut() else {
        return;
    };
    let _ = player.poll();
    let status = player.status();
    state.position = status.position_secs;
    state.duration = status.duration_secs;
    state.playing = matches!(status.state, PlayerState::Playing);
    state.now_path = status.path;
}

fn play_song(state: &mut State, song_id: i64) {
    let Some(index) = state.songs.iter().position(|song| song.id == song_id) else {
        return;
    };
    if let Some(player) = state.player.as_ref() {
        let _ = player.play_index(index);
    }
}

fn pick_accent(songs: &[Song]) -> Option<(u8, u8, u8)> {
    let mut best = (0.0f32, None);
    for accent in songs.iter().filter_map(|song| song.accent.as_deref()) {
        let Some((red, green, blue)) = parse_hex(accent) else {
            continue;
        };
        let max = red.max(green).max(blue);
        let min = red.min(green).min(blue);
        if max < 50 || min > 225 {
            continue;
        }
        let score = (max - min) as f32 * (max as f32 / 255.0);
        if score > best.0 {
            best = (score, Some((red, green, blue)));
        }
    }
    best.1
}

/// Nari follows the library's own artwork instead of a fixed accent. The
/// theme resets on a theme switch, so this runs every frame.
fn apply_accent(ui: &mut Ui, accent: Option<(u8, u8, u8)>) {
    let Some((red, green, blue)) = accent else {
        return;
    };
    let mut theme = ui.theme();
    theme.set_color(Token::Accent, Color::rgb(red, green, blue));
    let strong = (
        red.saturating_add(40),
        green.saturating_add(40),
        blue.saturating_add(40),
    );
    theme.set_color(
        Token::AccentStrong,
        Color::rgb(strong.0, strong.1, strong.2),
    );
    theme.set_color(Token::AccentSubtle, Color::rgba(red, green, blue, 40));
}

fn parse_hex(value: &str) -> Option<(u8, u8, u8)> {
    let value = value.strip_prefix('#')?;
    if value.len() != 6 {
        return None;
    }
    Some((
        u8::from_str_radix(&value[0..2], 16).ok()?,
        u8::from_str_radix(&value[2..4], 16).ok()?,
        u8::from_str_radix(&value[4..6], 16).ok()?,
    ))
}

/// CUI's embedded fonts cover Latin only. The katakana mark and Japanese
/// library entries need a Gothic face, so load one from the platform.
fn load_fonts(ui: &mut Ui, state: &mut State) {
    if state.fonts_ready {
        return;
    }
    state.fonts_ready = true;

    let gothic = [
        "C:\\Windows\\Fonts\\YuGothR.ttc",
        "C:\\Windows\\Fonts\\msgothic.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
    ];
    for path in gothic {
        let font = ui.load_font_file(path);
        if !font.is_none() {
            ui.set_font_role(FontRole::Body, font);
            ui.set_font_role(FontRole::Medium, font);
            state.body_font = Some(font);
            break;
        }
    }

    let display = [
        "resources/fonts/ShipporiMincho-Medium.ttf",
        "C:\\Windows\\Fonts\\YuGothB.ttc",
    ];
    for path in display {
        let font = ui.load_font_file(path);
        if !font.is_none() {
            ui.set_font_role(FontRole::Display, font);
            state.display_font = Some(font);
            break;
        }
    }
}

fn title_bar(ui: &mut Ui, state: &mut State) {
    ui.row(
        BoxOpts::new()
            .height(Size::Px(52.0))
            .pad_xy(20.0, 10.0)
            .gap(10.0),
        |ui| {
            ui.badge(
                "ナリ",
                BadgeOpts::new().tone(Tone::Accent).size(ControlSize::Lg),
            );
            ui.secondary("Nari");
            ui.row(BoxOpts::new().width(Size::Grow(1.0)), |_| {});
            let _ = ui.icon_button(icons::SETTINGS, ButtonOpts::new().tooltip("Settings"));
            ui.theme_switcher(&mut state.theme, true);
        },
    );
}

fn sidebar(ui: &mut Ui, state: &mut State) {
    let songs = state.songs.len();
    ui.column(
        BoxOpts::new()
            .width(Size::Px(212.0))
            .height(Size::Fill)
            .pad_xy(10.0, 16.0)
            .gap(2.0)
            .bg(Color::token(Token::Surface))
            .border(1.0, Color::token(Token::Border)),
        |ui| {
            for (page, label, icon) in Page::ALL {
                let opts = NavOpts::new()
                    .icon(icon)
                    .selected(state.page == page)
                    .group("library");
                if ui.nav_item(label, opts) {
                    state.page = page;
                }
            }
            ui.spacer();
            ui.secondary(&format!("{songs} songs"));
            ui.muted("Nari 0.1");
        },
    );
}

struct AlbumCard {
    title: String,
    artist: String,
    cover: Option<Texture>,
    song_id: i64,
}

/// One card per album, in the order the songs were returned.
fn album_cards(songs: &[Song], covers: &HashMap<i64, Texture>) -> Vec<AlbumCard> {
    let mut cards: Vec<AlbumCard> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for song in songs {
        let Some(album) = song.album.as_deref() else {
            continue;
        };
        if album.is_empty() || seen.contains(&album) {
            continue;
        }
        seen.push(album);
        let artist = song
            .album_artists
            .first()
            .or_else(|| song.artists.first())
            .cloned()
            .unwrap_or_else(|| "Unknown artist".to_string());
        cards.push(AlbumCard {
            title: album.to_string(),
            artist,
            cover: covers.get(&song.id).copied(),
            song_id: song.id,
        });
    }
    cards
}

fn album_card(ui: &mut Ui, card: &AlbumCard, width: f32) {
    ui.boxed(
        BoxOpts::new()
            .width(Size::Px(width))
            .height(Size::Px(width + 62.0))
            .pad(8.0)
            .gap(6.0)
            .radius(12.0)
            .bg(Color::token(Token::Surface))
            .border(1.0, Color::token(Token::Border)),
        |ui| {
            let art = width - 16.0;
            if let Some(cover) = card.cover {
                ui.image(
                    cover,
                    ImageOpts::new()
                        .width(Size::Fill)
                        .height(Size::Px(art))
                        .radius(8.0),
                );
            } else {
                ui.boxed(
                    BoxOpts::new()
                        .width(Size::Fill)
                        .height(Size::Px(art))
                        .radius(8.0)
                        .bg(Color::token(Token::SurfaceRaised)),
                    |_| {},
                );
            }
            ui.text(&shorten(&card.title, 26));
            ui.secondary(&shorten(&card.artist, 28));
        },
    );
}

fn shorten(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn quick_card(ui: &mut Ui, card: &AlbumCard) -> bool {
    let mut play = false;
    ui.row(
        BoxOpts::new()
            .width(Size::Px(260.0))
            .height(Size::Px(72.0))
            .pad(10.0)
            .gap(12.0)
            .radius(12.0)
            .bg(Color::token(Token::Surface))
            .border(1.0, Color::token(Token::Border)),
        |ui| {
            if let Some(cover) = card.cover {
                ui.image(
                    cover,
                    ImageOpts::new()
                        .width(Size::Px(52.0))
                        .height(Size::Px(52.0))
                        .radius(6.0),
                );
            }
            ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(2.0), |ui| {
                ui.text(&shorten(&card.title, 30));
                ui.secondary(&shorten(&card.artist, 32));
            });
            if ui.icon_button(icons::PLAY, ButtonOpts::new().tooltip("Play")) {
                play = true;
            }
        },
    );
    play
}

fn song_grid(
    ui: &mut Ui,
    songs: &[Song],
    covers: &HashMap<i64, Texture>,
    grid: &mut GridState,
    height: Size,
) -> Option<i64> {
    let textures: Vec<Option<Texture>> = songs
        .iter()
        .map(|song| covers.get(&song.id).copied())
        .collect();
    let mut picked = None;
    ui.data_grid(
        "song_grid",
        &[
            GridColumn::new("Title").width(340.0).sortable(true),
            GridColumn::new("Artist").width(210.0),
            GridColumn::new("Album").width(180.0),
            GridColumn::new("Time").width(70.0).align(TextAlign::End),
        ],
        songs.len() as i32,
        grid,
        GridOpts::new()
            .striped(false)
            .row_height(44.0)
            .height(height),
        |ui, row, clicked| {
            let song = &songs[row as usize];
            let cover = textures[row as usize];
            if clicked {
                picked = Some(song.id);
            }
            ui.grid_cell(|ui| {
                ui.row(BoxOpts::new().gap(8.0), |ui| {
                    if let Some(cover) = cover {
                        ui.image(
                            cover,
                            ImageOpts::new()
                                .width(Size::Px(28.0))
                                .height(Size::Px(28.0))
                                .radius(4.0),
                        );
                    } else {
                        ui.boxed(
                            BoxOpts::new().width(Size::Px(28.0)).height(Size::Px(28.0)),
                            |_| {},
                        );
                    }
                    ui.text(&song.title);
                });
            });
            ui.grid_cell_text(&song.artists.join(", "));
            ui.grid_cell_text(song.album.as_deref().unwrap_or(""));
            let total = song.duration_secs as i64;
            ui.grid_cell_text(&format!("{}:{:02}", total / 60, total % 60));
        },
    );
    picked
}

fn content(ui: &mut Ui, state: &mut State) {
    let songs = state.songs.clone();
    let cards = album_cards(&songs, &state.covers);
    let page = state.page;
    let mut to_play: Option<i64> = None;

    ui.column(
        BoxOpts::new()
            .width(Size::Fill)
            .height(Size::Fill)
            .pad_xy(28.0, 24.0)
            .gap(14.0),
        |ui| match page {
            Page::Home => {
                ui.heading("Good evening", 1);
                ui.secondary(&format!(
                    "{} songs, {} albums. Pick a cover to start.",
                    songs.len(),
                    cards.len()
                ));
                ui.heading("Quick picks", 2);
                ui.row(BoxOpts::new().gap(12.0), |ui| {
                    for card in cards.iter().take(3) {
                        if quick_card(ui, card) {
                            to_play = Some(card.song_id);
                        }
                    }
                });
                ui.heading("Recently added", 2);
                ui.row(BoxOpts::new().gap(14.0), |ui| {
                    for card in cards.iter().take(4) {
                        album_card(ui, card, 176.0);
                    }
                });
            }
            Page::Songs | Page::Recents => {
                ui.heading(page.title(), 1);
                ui.secondary(&format!("{} songs in the library", songs.len()));
                to_play = song_grid(ui, &songs, &state.covers, &mut state.grid, Size::Fill);
            }
            Page::Albums => {
                ui.heading("Albums", 1);
                ui.secondary(&format!("{} albums", cards.len()));
                ui.scroll(ScrollOpts::new().height(Size::Fill).gap(14.0), |ui| {
                    for chunk in cards.chunks(4) {
                        ui.row(BoxOpts::new().gap(14.0), |ui| {
                            for card in chunk {
                                album_card(ui, card, 176.0);
                            }
                        });
                    }
                });
            }
            Page::Artists => {
                ui.heading("Artists", 1);
                let mut names: Vec<(&str, i32)> = Vec::new();
                for song in &songs {
                    for artist in &song.artists {
                        match names.iter_mut().find(|(name, _)| *name == artist) {
                            Some((_, count)) => *count += 1,
                            None => names.push((artist, 1)),
                        }
                    }
                }
                names.sort_unstable_by(|a, b| a.0.cmp(b.0));
                ui.secondary(&format!("{} artists", names.len()));
                ui.data_grid(
                    "artist_grid",
                    &[
                        GridColumn::new("Artist").width(360.0).sortable(true),
                        GridColumn::new("Songs").width(90.0).align(TextAlign::End),
                    ],
                    names.len() as i32,
                    &mut state.grid,
                    GridOpts::new().row_height(40.0).height(Size::Fill),
                    |ui, row, _| {
                        let (name, song_count) = names[row as usize];
                        ui.grid_cell_text(name);
                        ui.grid_cell_text(&song_count.to_string());
                    },
                );
            }
            Page::Search => {
                ui.heading("Search", 1);
                let query = state.search.as_str().to_lowercase();
                let found: Vec<Song> = songs
                    .iter()
                    .filter(|song| {
                        query.is_empty()
                            || song.title.to_lowercase().contains(&query)
                            || song
                                .artists
                                .iter()
                                .any(|a| a.to_lowercase().contains(&query))
                            || song
                                .album
                                .as_deref()
                                .is_some_and(|album| album.to_lowercase().contains(&query))
                    })
                    .cloned()
                    .collect();
                ui.search(
                    "library_search",
                    &mut state.search,
                    InputOpts::new().placeholder("Songs, artists, albums"),
                );
                ui.secondary(&format!("{} results", found.len()));
                to_play = song_grid(ui, &found, &state.covers, &mut state.grid, Size::Fill);
            }
            Page::Playlists => {
                ui.heading("Playlists", 1);
                ui.secondary("No playlists yet.");
                ui.button(
                    "New playlist",
                    ButtonOpts::new().variant(ButtonVariant::Primary),
                );
            }
        },
    );

    if let Some(song_id) = to_play {
        play_song(state, song_id);
    }
}

fn player_bar(ui: &mut Ui, state: &mut State) {
    ui.row(
        BoxOpts::new()
            .height(Size::Px(84.0))
            .pad_xy(24.0, 14.0)
            .gap(14.0)
            .bg(Color::token(Token::Surface))
            .border(1.0, Color::token(Token::Border)),
        |ui| {
            let now: Option<&Song> = state
                .now_path
                .as_deref()
                .and_then(|path| state.songs.iter().find(|song| song.path == path))
                .or_else(|| state.songs.first());
            let cover = now.and_then(|song| state.covers.get(&song.id).copied());
            if let Some(cover) = cover {
                ui.image(
                    cover,
                    ImageOpts::new()
                        .width(Size::Px(56.0))
                        .height(Size::Px(56.0))
                        .radius(8.0),
                );
            }
            ui.column(BoxOpts::new().width(Size::Px(240.0)).gap(2.0), |ui| {
                let title = now
                    .map(|song| song.title.as_str())
                    .unwrap_or("Nothing playing");
                let artist = now
                    .and_then(|song| song.artists.first().map(String::as_str))
                    .unwrap_or("Nari");
                ui.text(&shorten(title, 34));
                ui.secondary(&shorten(artist, 34));
            });
            let mut toggle = false;
            let mut next = false;
            let mut previous = false;
            ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(6.0), |ui| {
                ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                    ui.spacer();
                    if ui.icon_button(icons::SKIP_BACK, ButtonOpts::new().tooltip("Previous")) {
                        previous = true;
                    }
                    let icon = if state.playing {
                        icons::PAUSE
                    } else {
                        icons::PLAY
                    };
                    if ui.icon_button(icon, ButtonOpts::new().variant(ButtonVariant::Primary)) {
                        toggle = true;
                    }
                    if ui.icon_button(icons::SKIP_FORWARD, ButtonOpts::new().tooltip("Next")) {
                        next = true;
                    }
                    ui.spacer();
                });
                ui.row(BoxOpts::new().width(Size::Fill).gap(10.0), |ui| {
                    ui.muted(&clock(state.position));
                    let target = state.position as f32;
                    let shown = if state.playing {
                        ui.animate("playhead", target)
                    } else {
                        target
                    };
                    let fraction = if state.duration > 0.0 {
                        (shown / state.duration as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    ui.progress(
                        fraction,
                        ProgressOpts::new()
                            .tone(Tone::Accent)
                            .height(4.0)
                            .width(Size::Grow(1.0)),
                    );
                    ui.muted(&clock(state.duration));
                });
            });
            if let Some(player) = state.player.as_ref() {
                if previous {
                    let _ = player.previous();
                }
                if toggle {
                    let _ = player.toggle();
                }
                if next {
                    let _ = player.next();
                }
            }
            ui.icon_button(icons::VOLUME_2, ButtonOpts::new().tooltip("Volume"));
            ui.icon_button(icons::LIST, ButtonOpts::new().tooltip("Queue"));
        },
    );
}

fn clock(seconds: f64) -> String {
    let total = seconds.max(0.0) as i64;
    format!("{}:{:02}", total / 60, total % 60)
}

fn main() {
    env_logger::init();
    log::info!("nari starting");

    let args: Vec<String> = std::env::args().collect();
    if args.len() > 2 && args[1] == "--scan" {
        let db = Database::open().expect("open database");
        let summary = scan::scan_folder(&db, Path::new(&args[2]), DEFAULT_MUSIC_EXTENSIONS)
            .expect("scan folder");
        println!("{summary:?}");
        return;
    }

    let mut state = State::default();
    if let Ok(page) = std::env::var("NARI_PAGE") {
        if let Some(found) = Page::ALL
            .iter()
            .find(|(_, key, _)| key.eq_ignore_ascii_case(&page))
            .map(|(page, _, _)| *page)
        {
            state.page = found;
        }
    }
    let mut app = App::new(AppDesc::new("Nari").size(1100, 720));

    while app.frame(|ui| {
        load_fonts(ui, &mut state);
        load_library(ui, &mut state);
        sync_player(&mut state);
        ui.set_theme(match state.theme {
            ThemeChoice::Light => ThemeMode::Light,
            ThemeChoice::Dark => ThemeMode::Dark,
            ThemeChoice::System => ThemeMode::Dark,
        });
        apply_accent(ui, state.accent);

        ui.column(
            BoxOpts::new().width(Size::Fill).height(Size::Fill).gap(0.0),
            |ui| {
                title_bar(ui, &mut state);
                ui.row(BoxOpts::new().height(Size::Fill).gap(0.0), |ui| {
                    sidebar(ui, &mut state);
                    content(ui, &mut state);
                });
                player_bar(ui, &mut state);
            },
        );
    }) {}
}
