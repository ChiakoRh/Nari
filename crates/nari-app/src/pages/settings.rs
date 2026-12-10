// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings, in the same sections as Nora: appearance, playback, library,
//! lyrics, accounts and about.

use nari_core::lastfm::LastFmCredentials;
use nari_core::settings::Theme;
use ryuko::{
    icons, BoxOpts, ButtonOpts, ButtonVariant, Color, FaderOpts, FilePickerOpts, InputOpts,
    ScrollOpts, SegmentedOpts, SelectOpts, ShortcutRecorderOpts, Size, SliderOpts, TabsOpts, Token,
    Ui,
};

use crate::pages::frame;
use crate::state::{State, UpdateStatus};
use crate::theme;
use crate::widgets::{count_label, page_header, shorten};

const TABS: [&str; 9] = [
    "Appearance",
    "Interface",
    "Playback",
    "Library",
    "Lyrics",
    "Accounts",
    "Storage",
    "About",
    "Shortcuts",
];

/// A settings section: accent icon, title, then labelled option rows.
fn section<F: FnOnce(&mut Ui)>(ui: &mut Ui, title: &str, icon: &str, f: F) {
    ui.column(BoxOpts::new().width(Size::Fill).gap(0.0), |ui| {
        ui.row(
            BoxOpts::new().width(Size::Fill).gap(8.0).pad_xy(0.0, 8.0),
            |ui| {
                ui.icon(icon, 16.0, Color::token(Token::Accent));
                ui.heading(title, 2);
            },
        );
        f(ui);
    });
}

/// Hairline between two rows in the same section.
fn divider(ui: &mut Ui) {
    ui.boxed(
        BoxOpts::new()
            .width(Size::Fill)
            .height(Size::Px(1.0))
            .bg(Color::token(Token::Border)),
        |_| {},
    );
}

/// A labelled option: title and explanation on the left, control on the right.
fn option<F: FnOnce(&mut Ui)>(ui: &mut Ui, title: &str, detail: &str, f: F) {
    ui.row(
        BoxOpts::new().width(Size::Fill).gap(24.0).pad_xy(0.0, 10.0),
        |ui| {
            ui.column(BoxOpts::new().gap(2.0), |ui| {
                ui.text(title);
                if !detail.is_empty() {
                    ui.secondary(detail);
                }
            });
            ui.spacer();
            f(ui);
        },
    );
}

/// A switch with no visible label, paired with `option`'s own title. CUI
/// derives the widget id from the label, so each row gets its own zero-width
/// one to stay unique.
fn switch_option(ui: &mut Ui, slot: usize, title: &str, detail: &str, value: &mut bool) -> bool {
    let mut changed = false;
    option(ui, title, detail, |ui| {
        let label = "\u{200b}".repeat(slot + 1);
        changed = ui.switch(&label, value);
    });
    changed
}

/// A slider in a fixed right-hand column. CUI draws the slider label above the
/// track, so it is a zero-width space; `option` carries the real title.
fn slider_option(
    ui: &mut Ui,
    slot: usize,
    title: &str,
    detail: &str,
    value: &mut f32,
    range: (f32, f32),
    opts: SliderOpts,
) -> bool {
    let mut changed = false;
    option(ui, title, detail, |ui| {
        ui.column(BoxOpts::new().width(Size::Px(240.0)), |ui| {
            let label = "\u{200b}".repeat(slot + 1);
            changed = ui.slider(&label, value, range.0, range.1, opts);
        });
    });
    changed
}

/// A select in a fixed right-hand column, paired with `option`'s title.
fn select_option(
    ui: &mut Ui,
    id: &str,
    title: &str,
    detail: &str,
    values: &[&str],
    index: &mut i32,
) -> bool {
    let mut changed = false;
    option(ui, title, detail, |ui| {
        ui.column(BoxOpts::new().width(Size::Px(200.0)), |ui| {
            changed = ui.select(id, values, index, SelectOpts::new());
        });
    });
    changed
}

pub fn page(ui: &mut Ui, state: &mut State) {
    frame(ui, |ui| {
        page_header(
            ui,
            "Settings",
            "Everything is stored in your data directory.",
        );
        ui.tabs(
            "settings-tabs",
            &TABS,
            &mut state.settings_tab,
            TabsOpts::new(),
        );

        ui.scroll(
            ScrollOpts::new().height(Size::Fill).gap(28.0),
            |ui| match state.settings_tab {
                0 => appearance(ui, state),
                1 => interface(ui, state),
                2 => playback(ui, state),
                3 => library(ui, state),
                4 => lyrics(ui, state),
                5 => accounts(ui, state),
                6 => storage(ui, state),
                7 => about(ui, state),
                _ => keyboard(ui, state),
            },
        );
    });
}

fn appearance(ui: &mut Ui, state: &mut State) {
    section(ui, "Theme", icons::PALETTE, |ui| {
        option(
            ui,
            "Appearance",
            "Follow the system, or pin light or dark.",
            |ui| {
                if ui.theme_switcher(&mut state.theme, true) {
                    state.settings.theme = match state.theme {
                        ryuko::ThemeChoice::Light => Theme::Light,
                        ryuko::ThemeChoice::Dark => Theme::Dark,
                        ryuko::ThemeChoice::System => Theme::System,
                    };
                    state.save_settings();
                }
            },
        );
        divider(ui);
        if switch_option(
            ui,
            0,
            "Dynamic theme",
            "Builds the palette from the artwork of the playing song.",
            &mut state.settings.dynamic_theme,
        ) {
            state.save_settings();
            state.accent_applied = None;
        }
        divider(ui);
        option(
            ui,
            "Palette depth",
            "How much of the cover colour reaches the page, not just the accent.",
            |ui| {
                let mut index = state.settings.dynamic_style as i32;
                if ui.segmented(
                    "dynamic-style",
                    &theme::STYLES,
                    &mut index,
                    SegmentedOpts::new(),
                ) {
                    state.settings.dynamic_style = index.max(0) as usize;
                    state.save_settings();
                    state.accent_applied = None;
                }
            },
        );
        divider(ui);

        match state.accent {
            Some(accent) => {
                option(
                    ui,
                    "Palette",
                    "The same cover, twelve tones. Pick the one that fits the artwork.",
                    |_| {},
                );
                for (base, row) in [&theme::VARIANTS[0..6], &theme::VARIANTS[6..12]]
                    .into_iter()
                    .enumerate()
                {
                    ui.row(
                        BoxOpts::new().width(Size::Fill).gap(10.0).pad_xy(0.0, 8.0),
                        |ui| {
                            for (offset, variant) in row.iter().enumerate() {
                                let index = base * 6 + offset;
                                let color = theme::variant_color(accent, *variant);
                                let clicked = ui.card(
                                    ryuko::CardOpts::new()
                                        .id(format!("variant-{index}"))
                                        .width(Size::Px(136.0))
                                        .pad(6.0)
                                        .gap(6.0)
                                        .hoverable(true)
                                        .selected(state.settings.dynamic_variant == index),
                                    |ui| {
                                        ui.boxed(
                                            BoxOpts::new()
                                                .width(Size::Fill)
                                                .height(Size::Px(26.0))
                                                .radius(6.0)
                                                .bg(color),
                                            |_| {},
                                        );
                                        ui.muted(variant.name);
                                    },
                                );
                                if clicked {
                                    state.settings.dynamic_variant = index;
                                    state.save_settings();
                                    state.accent_applied = None;
                                }
                            }
                        },
                    );
                }
            }
            None => {
                option(
                    ui,
                    "Palette",
                    "Play a song with a cover to see the twelve tones.",
                    |_| {},
                );
            }
        }
    });
}

fn interface(ui: &mut Ui, state: &mut State) {
    section(ui, "Interface", icons::TYPE, |ui| {
        if switch_option(
            ui,
            1,
            "Reduce motion",
            "Skips springs and fades.",
            &mut state.settings.reduced_motion,
        ) {
            state.save_settings();
        }
        divider(ui);

        if switch_option(
            ui,
            5,
            "Close to tray",
            "The window hides to the notification area; quit from its menu.",
            &mut state.settings.close_to_tray,
        ) {
            state.save_settings();
        }
        divider(ui);

        if switch_option(
            ui,
            5,
            "Tray single click",
            "One click on the notification-area icon shows or hides the window.",
            &mut state.settings.tray_single_click,
        ) {
            state.save_settings();
        }
        divider(ui);

        option(
            ui,
            "Open music with Nari",
            "Adds Nari to the Open with list for music files and registers the nari:// link. The current handler stays.",
            |ui| {
                if ui.button(
                    if nari_core::associate::is_registered() {
                        "Registered"
                    } else {
                        "Register"
                    },
                    ButtonOpts::new().icon(icons::LINK),
                ) {
                    match nari_core::associate::register() {
                        Ok(()) => state.toast("Nari can open these files now"),
                        Err(error) => state.toast(format!("Could not register: {error}")),
                    }
                }
            },
        );
        divider(ui);

        if switch_option(
            ui,
            6,
            "Start with Windows",
            "Adds Nari to the per-user Run key.",
            &mut state.settings.auto_launch,
        ) {
            state.save_settings();
            if let Err(error) = nari_core::autostart::set(state.settings.auto_launch) {
                state.toast(format!("Autostart: {error}"));
            }
        }
        divider(ui);

        if switch_option(
            ui,
            7,
            "Keep the screen awake",
            "Blocks the display from sleeping while music plays.",
            &mut state.settings.prevent_screen_sleep,
        ) {
            state.save_settings();
        }
        divider(ui);

        let pages = [
            "Home",
            "Search",
            "Songs",
            "Playlists",
            "Folders",
            "Artists",
            "Albums",
            "Genres",
        ];
        let mut page = pages
            .iter()
            .position(|name| name.eq_ignore_ascii_case(&state.settings.default_page))
            .unwrap_or(0) as i32;
        if select_option(
            ui,
            "default-page",
            "Default page",
            "Where Nari opens.",
            &pages,
            &mut page,
        ) {
            state.settings.default_page = pages[page as usize].to_string();
            state.save_settings();
        }

        let mut scale = state.settings.font_scale;
        if slider_option(
            ui,
            2,
            "Font scale",
            &format!("{scale:.2}x"),
            &mut scale,
            (0.8, 1.4),
            SliderOpts::new().step(0.05).format("{:.2}x"),
        ) {
            state.settings.font_scale = scale;
            state.save_settings();
        }
        divider(ui);

        let densities = ["Comfortable", "Compact"];
        let mut index = if state.settings.row_density == "Compact" {
            1
        } else {
            0
        };
        if select_option(
            ui,
            "row-density",
            "Row density",
            "Height of every list row.",
            &densities,
            &mut index,
        ) {
            state.settings.row_density = densities[index as usize].to_string();
            state.save_settings();
        }
    });
}

fn playback(ui: &mut Ui, state: &mut State) {
    section(ui, "Audio", icons::VOLUME_2, |ui| {
        let mut volume = state.volume as f32;
        if slider_option(
            ui,
            0,
            "Volume",
            &format!("{volume:.0}%"),
            &mut volume,
            (0.0, 100.0),
            SliderOpts::new(),
        ) {
            state.set_volume(volume as f64);
        }
        divider(ui);

        let mut rate = state.settings.playback_rate as f32;
        if slider_option(
            ui,
            1,
            "Playback speed",
            &format!("{rate:.2}x"),
            &mut rate,
            (0.25, 4.0),
            SliderOpts::new().step(0.05).format("{:.2}x"),
        ) {
            state.settings.playback_rate = rate as f64;
            state.save_settings();
            if let Some(player) = state.player.as_ref() {
                let _ = player.set_rate(rate as f64);
            }
        }
        divider(ui);

        let modes = ["Off", "Track gain", "Album gain"];
        let mut mode = match state.settings.replaygain.as_str() {
            "track" => 1,
            "album" => 2,
            _ => 0,
        };
        if select_option(
            ui,
            "replaygain",
            "ReplayGain",
            "Levels quiet and loud albums without touching the file.",
            &modes,
            &mut mode,
        ) {
            state.settings.replaygain = match mode {
                1 => "track".to_string(),
                2 => "album".to_string(),
                _ => "off".to_string(),
            };
            state.save_settings();
            if let Some(player) = state.player.as_ref() {
                let _ = player.set_replaygain(&state.settings.replaygain);
            }
        }
        divider(ui);

        if switch_option(
            ui,
            2,
            "Gapless playback",
            "Removes the pause between consecutive tracks.",
            &mut state.settings.gapless,
        ) {
            state.save_settings();
            if let Some(player) = state.player.as_ref() {
                let _ = player.set_gapless(state.settings.gapless);
            }
        }
        divider(ui);

        if switch_option(
            ui,
            40,
            "Play/pause fade",
            "Ramps the volume down before pausing and back up on resume.",
            &mut state.settings.fade_playback,
        ) {
            state.save_settings();
        }
    });

    section(ui, "Equalizer", icons::SLIDERS_HORIZONTAL, |ui| {
        let presets = nari_core::settings::EqualizerSettings::PRESETS;
        let mut preset_index = presets
            .iter()
            .position(|name| *name == state.settings.equalizer.preset)
            .unwrap_or(0) as i32;
        let mut changed = false;
        if switch_option(
            ui,
            3,
            "Enabled",
            "Applies the ten bands below to playback.",
            &mut state.settings.equalizer.enabled,
        ) {
            changed = true;
        }
        divider(ui);

        option(ui, "Preset", "Sets all bands at once.", |ui| {
            ui.row(BoxOpts::new().gap(8.0), |ui| {
                ui.column(BoxOpts::new().width(Size::Px(200.0)), |ui| {
                    if ui.select("eq-preset", presets, &mut preset_index, SelectOpts::new()) {
                        let name = presets[preset_index as usize];
                        state.settings.equalizer.preset = name.to_string();
                        state.settings.equalizer.bands =
                            nari_core::settings::EqualizerSettings::preset(name);
                        changed = true;
                    }
                });
                if ui.button("Reset", ButtonOpts::new().icon(icons::ROTATE_CCW)) {
                    state.settings.equalizer.bands = [0.0; 10];
                    state.settings.equalizer.preset = "flat".to_string();
                    changed = true;
                }
            });
        });

        let bands = [
            "32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
        ];
        ui.row(
            BoxOpts::new()
                .width(Size::Fill)
                .height(Size::Px(160.0))
                .gap(4.0)
                .pad_xy(12.0, 12.0)
                .radius(10.0)
                .bg(Color::token(Token::Surface)),
            |ui| {
                for (index, label) in bands.iter().enumerate() {
                    ui.column(
                        BoxOpts::new()
                            .width(Size::Grow(1.0))
                            .height(Size::Fill)
                            .gap(2.0),
                        |ui| {
                            let mut gain = state.settings.equalizer.bands[index];
                            if ui.fader(
                                &format!("eq-{index}"),
                                &mut gain,
                                -12.0,
                                12.0,
                                FaderOpts::new().length(108.0).hide_value(true),
                            ) {
                                state.settings.equalizer.bands[index] = gain;
                                changed = true;
                            }
                            ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                ui.spacer();
                                ui.muted(label);
                                ui.spacer();
                            });
                        },
                    );
                }
            },
        );

        if changed {
            state.save_settings();
            if let Some(player) = state.player.as_ref() {
                let gains: Vec<f64> = if state.settings.equalizer.enabled {
                    state
                        .settings
                        .equalizer
                        .bands
                        .iter()
                        .map(|band| *band as f64)
                        .collect()
                } else {
                    vec![0.0; 10]
                };
                let _ = player.set_equalizer(&gains);
            }
        }
    });
}

fn library(ui: &mut Ui, state: &mut State) {
    section(ui, "Library", icons::DATABASE, |ui| {
        option(
            ui,
            "Contents",
            &format!(
                "{} · {} · {} · {} · {}",
                count_label(state.library.songs.len(), "song", "songs"),
                count_label(state.library.albums.len(), "album", "albums"),
                count_label(state.library.artists.len(), "artist", "artists"),
                count_label(state.library.genres.len(), "genre", "genres"),
                count_label(state.library.playlists.len(), "playlist", "playlists"),
            ),
            |_| {},
        );
        divider(ui);

        if let Some(db) = &state.db {
            if let Ok(metrics) = nari_core::library::storage_metrics(db) {
                let mb = |bytes: u64| format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0));
                option(
                    ui,
                    "Storage",
                    &format!(
                        "Audio {} · database {} · covers {} · logs {}",
                        mb(metrics.file_bytes),
                        mb(metrics.database_bytes),
                        mb(metrics.cover_bytes),
                        mb(metrics.log_bytes)
                    ),
                    |_| {},
                );
                divider(ui);
            }
        }

        let folders = state.library.folders.clone();
        option(
            ui,
            "Folders",
            &count_label(folders.len(), "watched folder", "watched folders"),
            |_| {},
        );
        for folder in &folders {
            ui.row(
                BoxOpts::new().width(Size::Fill).gap(12.0).pad_xy(0.0, 6.0),
                |ui| {
                    ui.icon(icons::FOLDER, 15.0, Color::token(Token::TextSecondary));
                    ui.text(&folder.path);
                    ui.secondary(&count_label(folder.song_count as usize, "song", "songs"));
                    ui.spacer();
                    if ui.button("Rescan", ButtonOpts::new().icon(icons::REFRESH_CW)) {
                        state.scan_folder(folder.path.clone());
                    }
                },
            );
            divider(ui);
        }
    });

    section(ui, "Maintenance", icons::REFRESH_CW, |ui| {
        option(
            ui,
            "Rebuild",
            "Rereads tags, covers and durations in every watched folder.",
            |ui| {
                if ui.button(
                    "Rescan all folders",
                    ButtonOpts::new().icon(icons::REFRESH_CW),
                ) {
                    if let Some(first) = state.library.folders.first() {
                        let path = first.path.clone();
                        state.scan_folder(path);
                    }
                }
            },
        );
        divider(ui);
        option(
            ui,
            "Artwork",
            "Downloads covers for albums and artists that have none.",
            |ui| {
                if ui.button("Fetch missing covers", ButtonOpts::new().icon(icons::IMAGE)) {
                    state.fetch_missing_covers();
                }
            },
        );
        divider(ui);
        option(
            ui,
            "Reload",
            "Reads the database again without rescanning files.",
            |ui| {
                if ui.button("Reload library", ButtonOpts::new()) {
                    state.reload(ui);
                    state.toast("Library reloaded");
                }
            },
        );
    });
}

fn lyrics(ui: &mut Ui, state: &mut State) {
    section(ui, "Lyrics", icons::FILE_TEXT, |ui| {
        let mut save_lrc = state.settings.save_lyrics_mode == "lrc";
        if switch_option(
            ui,
            0,
            "Save fetched lyrics",
            "Writes new lyrics next to the song as .lrc.",
            &mut save_lrc,
        ) {
            state.settings.save_lyrics_mode = if save_lrc { "lrc" } else { "off" }.to_string();
            state.save_settings();
        }
        divider(ui);

        if switch_option(
            ui,
            1,
            "Prefer word-synced lyrics",
            "Word timing shows a karaoke highlight instead of one line at a time.",
            &mut state.settings.prioritize_word_synced,
        ) {
            state.save_settings();
        }
        divider(ui);

        option(
            ui,
            "Sources",
            "Tried in this order; local files always win.",
            |_| {},
        );
        for source in &state.settings.lyrics_sources {
            ui.row(
                BoxOpts::new().width(Size::Fill).gap(8.0).pad_xy(0.0, 4.0),
                |ui| {
                    ui.icon(icons::GLOBE, 14.0, Color::token(Token::TextSecondary));
                    ui.muted(source);
                },
            );
        }
    });
}

fn storage(ui: &mut Ui, state: &mut State) {
    section(ui, "Application data", icons::DATABASE, |ui| {
        let folder = nari_core::paths::data_dir();
        option(
            ui,
            "Data folder",
            "The library database, the cover cache and every setting live here.",
            |ui| {
                ui.muted(&folder.display().to_string());
            },
        );
        divider(ui);
        ui.row(
            BoxOpts::new().width(Size::Fill).gap(8.0).pad_xy(0.0, 8.0),
            |ui| {
                if ui.button("Export data", ButtonOpts::new().icon(icons::UPLOAD)) {
                    state.export_picker = true;
                }
                if ui.button("Import data", ButtonOpts::new().icon(icons::DOWNLOAD)) {
                    state.import_picker = true;
                }
                if ui.button("Open folder", ButtonOpts::new().icon(icons::FOLDER_OPEN)) {
                    // Explorer is the platform's own browser; no shell crate for one call.
                    let _ = std::process::Command::new("explorer").arg(&folder).spawn();
                }
                ui.spacer();
            },
        );
    });

    section(ui, "Restore", icons::ARCHIVE, |ui| {
        option(
            ui,
            "Importing a backup",
            "An import writes the database on the next launch, because the live one is open.",
            |_| {},
        );
    });

    if let Some(chosen) = ui.file_picker(
        "export-data",
        &mut state.export_picker,
        FilePickerOpts::new()
            .folders(true)
            .title("Choose where to save the backup"),
    ) {
        let parent = std::path::PathBuf::from(chosen);
        state.spawn_job("Exporting data", move || {
            match nari_core::backup::export(&parent) {
                Ok(path) => format!("Exported to {}", path.display()),
                Err(error) => format!("Export failed: {error}"),
            }
        });
    }

    if let Some(chosen) = ui.file_picker(
        "import-data",
        &mut state.import_picker,
        FilePickerOpts::new()
            .folders(true)
            .title("Choose the backup folder (the one holding nari.db)"),
    ) {
        let folder = std::path::PathBuf::from(chosen);
        state.spawn_job(
            "Importing data",
            move || match nari_core::backup::stage_import(&folder) {
                Ok(()) => "Backup staged: restart Nari to apply".to_string(),
                Err(error) => format!("Import failed: {error}"),
            },
        );
    }
}

fn accounts(ui: &mut Ui, state: &mut State) {
    section(ui, "Last.fm", icons::GLOBE, |ui| {
        option(
            ui,
            "API credentials",
            "Paste an api key, api secret and session key, each on its own line.",
            |_| {},
        );
        ui.input(
            "lastfm-key",
            &mut state.lastfm_key,
            InputOpts::new().placeholder("api key | api secret | session key"),
        );
        ui.row(
            BoxOpts::new().width(Size::Fill).gap(8.0).pad_xy(0.0, 10.0),
            |ui| {
                if ui.button("Save", ButtonOpts::new().variant(ButtonVariant::Primary)) {
                    let raw = state.lastfm_key.as_str().trim().to_string();
                    if LastFmCredentials::from_settings(Some(&raw)).is_some() {
                        state.settings.lastfm_key = Some(raw);
                        state.settings.lastfm_enabled = true;
                        state.save_settings();
                        state.toast("Last.fm credentials saved");
                    } else {
                        state.toast("Needs three values: key, secret and session");
                    }
                }
                if ui.button("Send pending scrobbles", ButtonOpts::new()) {
                    let key = state.settings.lastfm_key.clone();
                    let db_path = nari_core::paths::database_path();
                    state.spawn_job("Sending scrobbles", move || {
                        let result = (|| -> nari_core::Result<String> {
                            let db = nari_core::Database::open_at(&db_path)?;
                            let credentials = LastFmCredentials::from_settings(key.as_deref())
                                .ok_or_else(|| {
                                    nari_core::NariError::Other("no Last.fm login".into())
                                })?;
                            let sent = nari_core::lastfm::flush(&db, &credentials)?;
                            Ok(format!("{sent} scrobbles sent"))
                        })();
                        result.unwrap_or_else(|error| format!("Scrobbling failed: {error}"))
                    });
                }
                ui.spacer();
            },
        );
        divider(ui);

        if switch_option(
            ui,
            2,
            "Scrobble played songs",
            "Sends a scrobble once a song has played long enough.",
            &mut state.settings.lastfm_scrobble,
        ) {
            state.save_settings();
        }
        divider(ui);

        if switch_option(
            ui,
            3,
            "Send now playing",
            "Shows the current track on your Last.fm profile.",
            &mut state.settings.lastfm_now_playing,
        ) {
            state.save_settings();
        }
    });

    section(ui, "Discord", icons::MESSAGE_SQUARE, |ui| {
        if switch_option(
            ui,
            4,
            "Rich presence",
            "Shows the playing track in your Discord profile.",
            &mut state.settings.discord_rpc,
        ) {
            state.save_settings();
        }
        divider(ui);
        option(
            ui,
            "Application ID",
            "From the Discord developer portal. Presence stays off until it is set.",
            |ui| {
                ui.input(
                    "discord-id",
                    &mut state.discord_id,
                    InputOpts::new().placeholder("application id"),
                );
                if ui.button("Save", ButtonOpts::new()) {
                    let raw = state.discord_id.as_str().trim().to_string();
                    if raw.is_empty() {
                        state.settings.discord_client_id = None;
                        state.save_settings();
                        state.toast("Discord presence disabled");
                    } else if raw.chars().all(|c| c.is_ascii_digit()) {
                        state.settings.discord_client_id = Some(raw);
                        state.save_settings();
                        state.toast("Discord application id saved");
                    } else {
                        state.toast("The application id is a number");
                    }
                }
            },
        );
    });
}

/// One row per action, with a recorder in the right column. A combination the
/// setting file no longer parses still shows its text, so nothing is silently
/// forgotten.
fn keyboard(ui: &mut Ui, state: &mut State) {
    section(ui, "Keyboard", icons::KEYBOARD, |ui| {
        ui.row(
            BoxOpts::new().width(Size::Fill).gap(24.0).pad_xy(0.0, 8.0),
            |ui| {
                ui.column(BoxOpts::new().gap(2.0), |ui| {
                    ui.text("Shortcuts");
                    ui.secondary(
                        "Click a combination, then press the keys. Backspace clears it, Escape cancels.",
                    );
                });
                ui.spacer();
                if ui.button("Reset all", ButtonOpts::new().icon(icons::ROTATE_CCW)) {
                    state.settings.keyboard_shortcuts =
                        nari_core::settings::Settings::default().keyboard_shortcuts;
                    state.save_settings();
                    state.toast("Shortcuts restored");
                }
            },
        );
        divider(ui);

        // A chord used twice fires both actions, so the page says so instead of
        // leaving the user to discover it.
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for (action, _, default) in nari_core::settings::SHORTCUT_ACTIONS {
            let stored = state
                .settings
                .keyboard_shortcuts
                .get(action)
                .cloned()
                .unwrap_or_else(|| default.to_string());
            *counts.entry(stored.to_ascii_lowercase()).or_default() += 1;
        }

        for (action, label, default) in nari_core::settings::SHORTCUT_ACTIONS {
            let stored = state
                .settings
                .keyboard_shortcuts
                .get(action)
                .cloned()
                .unwrap_or_else(|| default.to_string());
            let mut combo = crate::shortcuts::combo(&stored).unwrap_or_default();
            let detail = if counts
                .get(&stored.to_ascii_lowercase())
                .copied()
                .unwrap_or(0)
                > 1
            {
                "Also bound to another action."
            } else {
                ""
            };
            let mut changed = false;
            option(ui, label, detail, |ui| {
                ui.column(BoxOpts::new().width(Size::Px(200.0)), |ui| {
                    changed = ui.shortcut_recorder(
                        action,
                        &mut combo,
                        ShortcutRecorderOpts::new().placeholder("Set a key"),
                    );
                });
            });
            if changed {
                state
                    .settings
                    .keyboard_shortcuts
                    .insert(action.to_string(), crate::shortcuts::text(combo));
                state.save_settings();
            }
            divider(ui);
        }
    });
}
fn about(ui: &mut Ui, state: &mut State) {
    section(ui, "Nari", icons::MUSIC, |ui| {
        ui.row(
            BoxOpts::new().width(Size::Fill).gap(12.0).pad_xy(0.0, 10.0),
            |ui| {
                ui.badge(
                    "ナリ",
                    ryuko::BadgeOpts::new()
                        .tone(ryuko::Tone::Accent)
                        .size(ryuko::ControlSize::Lg),
                );
                ui.column(BoxOpts::new().gap(2.0), |ui| {
                    ui.heading("Nari", 2);
                    ui.secondary("A native music player for Windows, Linux and macOS.");
                    ui.secondary(&format!("Version {}", env!("CARGO_PKG_VERSION")));
                    ui.secondary("Licensed under GPL-3.0-or-later.");
                });
            },
        );
        divider(ui);

        option(ui, "Library", "Everything Nari has indexed.", |_| {});
        ui.row(
            BoxOpts::new().width(Size::Fill).gap(24.0).pad_xy(0.0, 4.0),
            |ui| {
                for (value, label) in [
                    (state.library.songs.len(), "songs"),
                    (state.library.albums.len(), "albums"),
                    (state.library.artists.len(), "artists"),
                    (state.library.genres.len(), "genres"),
                    (state.library.playlists.len(), "playlists"),
                    (state.library.folders.len(), "folders"),
                ] {
                    ui.column(BoxOpts::new().gap(2.0), |ui| {
                        ui.heading(&value.to_string(), 3);
                        ui.muted(label);
                    });
                }
            },
        );
        divider(ui);

        let (detail, label) = match &state.update_status {
            UpdateStatus::Idle => (
                "Ask GitHub whether a newer release is out.".to_string(),
                "Check now",
            ),
            UpdateStatus::Checking => (
                "Checking GitHub for a newer release…".to_string(),
                "Checking",
            ),
            UpdateStatus::Current => ("This is the newest release.".to_string(), "Check again"),
            UpdateStatus::Available(release) => (
                format!("Version {} is available.", release.version),
                "Check again",
            ),
            UpdateStatus::Failed(message) => (format!("The check failed: {message}"), "Try again"),
        };
        option(ui, "Updates", &detail, |ui| {
            if ui.button(label, ButtonOpts::new().icon(icons::ROTATE_CCW)) {
                state.check_for_update(true);
            }
        });
        if let UpdateStatus::Available(release) = state.update_status.clone() {
            ui.row(
                BoxOpts::new().width(Size::Fill).gap(12.0).pad_xy(0.0, 6.0),
                |ui| {
                    ui.column(BoxOpts::new().gap(2.0).width(Size::Fill), |ui| {
                        ui.text(&release.name);
                        for line in release.notes.lines().take(6) {
                            let line = line.trim().trim_start_matches(['#', '-', '*']).trim();
                            if !line.is_empty() {
                                ui.secondary(&shorten(line, 96));
                            }
                        }
                    });
                    if ui.button("Open release", ButtonOpts::new().icon(icons::EXTERNAL_LINK)) {
                        state.open_url(&release.url);
                    }
                },
            );
        }
        divider(ui);
        option(
            ui,
            "Credits",
            "CUI by yappologistic · libmpv · lofty · rusqlite · reqwest · serde",
            |_| {},
        );
    });
}
