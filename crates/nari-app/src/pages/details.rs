// SPDX-License-Identifier: GPL-3.0-or-later

//! Detail pages for a song, an album, an artist, a genre, a folder and a
//! playlist.

use nari_core::ipc::Song;
use nari_core::queries;
use ryuko::{icons, BoxOpts, ButtonOpts, ButtonVariant, InputOpts, ScrollOpts, Size, Ui};

use crate::pages::frame;
use crate::state::{Page, State};
use crate::widgets::{artist_picture, clock, count_label, cover, empty, heart, shorten, song_rows};
use ryuko::{Color, Token};

fn stat(ui: &mut Ui, label: &str, value: &str) {
    ui.column(BoxOpts::new().gap(2.0), |ui| {
        ui.secondary(label);
        ui.text(value);
    });
}

fn sample_rate_label(value: Option<i64>) -> String {
    match value {
        Some(rate) if rate > 0 => format!("{:.1} kHz", rate as f64 / 1000.0),
        _ => "-".to_string(),
    }
}

fn bitrate_label(value: Option<i64>) -> String {
    match value {
        Some(rate) if rate >= 1000 => format!("{} kbps", rate / 1000),
        _ => "-".to_string(),
    }
}

fn size_label(bytes: i64) -> String {
    if bytes <= 0 {
        return "-".to_string();
    }
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1.0 {
        format!("{mb:.1} MB")
    } else {
        format!("{} KB", (bytes / 1024).max(1))
    }
}

/// `YYYY-MM-DD` from a Unix timestamp, using the civil-from-days algorithm so
/// no date crate is needed for one label.
fn date_label(unix: i64) -> String {
    if unix <= 0 {
        return "-".to_string();
    }
    let z = unix / 86400 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

fn detail_header(
    ui: &mut Ui,
    state: &mut State,
    title: &str,
    subtitle: &str,
    texture: Option<ryuko::Texture>,
    round: bool,
    ids: &[i64],
) {
    ui.row(BoxOpts::new().width(Size::Fill).gap(20.0), |ui| {
        if round {
            artist_picture(ui, title, texture, 168.0);
        } else {
            cover(ui, texture, 168.0, 10.0);
        }
        ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(6.0), |ui| {
            ui.heading(title, 1);
            ui.secondary(subtitle);
            ui.row(BoxOpts::new().gap(8.0), |ui| {
                if ui.button(
                    "Play",
                    ButtonOpts::new()
                        .variant(ButtonVariant::Primary)
                        .icon(icons::PLAY),
                ) {
                    if let Some(first) = ids.first().copied() {
                        state.play_from(ids, first);
                    }
                }
                if ui.button("Shuffle", ButtonOpts::new().icon(icons::SHUFFLE)) {
                    if let Some(first) = ids.first().copied() {
                        state.play_from(ids, first);
                        state.queue.shuffle();
                        state.apply_queue();
                    }
                }
                if ui.button("Queue", ButtonOpts::new().icon(icons::LIST)) {
                    for id in ids {
                        if let Some(song) = state.library.song(*id) {
                            state.queue.append(nari_core::queue::QueueEntry {
                                song_id: song.id,
                                path: song.path.clone(),
                            });
                        }
                    }
                    state.toast("Added to queue");
                }
            });
        });
    });
    ui.separator();
}

pub fn song(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(song) = state.library.song(id).cloned() else {
        frame(ui, |ui| {
            empty(
                ui,
                icons::MUSIC,
                "Song not found",
                "It may have been removed from the library.",
            );
        });
        return;
    };
    let texture = state.cover(&song);

    frame(ui, |ui| {
        ui.row(BoxOpts::new().width(Size::Fill).gap(20.0), |ui| {
            cover(ui, texture, 192.0, 10.0);
            ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(6.0), |ui| {
                ui.heading(&song.title, 1);
                ui.row(BoxOpts::new().gap(4.0), |ui| {
                    for artist in &song.artists {
                        if ui.button(artist, ButtonOpts::new().variant(ButtonVariant::Ghost)) {
                            if let Some(found) =
                                state.library.artists.iter().find(|a| &a.name == artist)
                            {
                                let artist_id = found.id;
                                state.navigate(Page::ArtistInfo(artist_id));
                            }
                        }
                    }
                });
                if let Some(album) = &song.album {
                    if ui.button(album, ButtonOpts::new().variant(ButtonVariant::Ghost)) {
                        if let Some(found) = state.library.albums.iter().find(|a| &a.title == album)
                        {
                            let album_id = found.id;
                            state.navigate(Page::AlbumInfo(album_id));
                        }
                    }
                }
                ui.row(BoxOpts::new().gap(8.0), |ui| {
                    if ui.button(
                        "Play",
                        ButtonOpts::new()
                            .variant(ButtonVariant::Primary)
                            .icon(icons::PLAY),
                    ) {
                        state.play_from(&[id], id);
                    }
                    if heart(ui, song.is_favorite) {
                        state.toggle_favorite(id);
                    }
                    if ui.button("Queue", ButtonOpts::new().icon(icons::LIST)) {
                        state.queue.append(nari_core::queue::QueueEntry {
                            song_id: song.id,
                            path: song.path.clone(),
                        });
                        state.toast("Added to queue");
                    }
                    if ui.button("Edit tags", ButtonOpts::new().icon(icons::PENCIL)) {
                        state.navigate(Page::SongEdit(id));
                    }
                    if ui.button("Add to playlist", ButtonOpts::new().icon(icons::PLUS)) {
                        state.add_to_playlist_song = Some(id);
                    }
                });
                // A title can name a guest the artist tags lost; offer to put
                // that name back instead of editing the file by hand.
                if let Some(featured) = nari_core::scan::featuring_artist(&song.title) {
                    if !song.artists.iter().any(|artist| artist == &featured) {
                        ui.row(BoxOpts::new().gap(6.0), |ui| {
                            ui.muted("The title names a guest artist.");
                            if ui.button(
                                &format!("Add {featured}"),
                                ButtonOpts::new().icon(icons::PLUS),
                            ) {
                                state.add_featured_artist(id, &featured);
                            }
                        });
                    }
                }
            });
        });

        let details = state
            .db
            .as_ref()
            .and_then(|db| queries::song_details(db, id).ok())
            .unwrap_or_default();
        let months = state
            .db
            .as_ref()
            .and_then(|db| queries::monthly_plays(db, id).ok())
            .unwrap_or_default();

        ui.row(BoxOpts::new().width(Size::Fill).gap(24.0), |ui| {
            stat(ui, "Duration", &clock(song.duration_secs));
            stat(ui, "Plays", &details.plays.to_string());
            stat(ui, "Skips", &details.skip_count.to_string());
            stat(ui, "Sample rate", &sample_rate_label(details.sample_rate));
            stat(ui, "Bitrate", &bitrate_label(details.bit_rate));
            stat(
                ui,
                "Channels",
                &details
                    .channels
                    .map(|channels| channels.to_string())
                    .unwrap_or_else(|| "-".into()),
            );
            stat(
                ui,
                "Year",
                &song
                    .year
                    .map(|y| y.to_string())
                    .unwrap_or_else(|| "-".into()),
            );
            stat(
                ui,
                "Track",
                &song
                    .track_number
                    .map(|t| t.to_string())
                    .unwrap_or_else(|| "-".into()),
            );
        });
        ui.row(BoxOpts::new().width(Size::Fill).gap(24.0), |ui| {
            stat(
                ui,
                "Genres",
                &if song.genres.is_empty() {
                    "-".to_string()
                } else {
                    song.genres.join(", ")
                },
            );
            stat(ui, "Added", &date_label(details.file_created_at));
            stat(ui, "Modified", &date_label(details.file_modified_at));
            stat(ui, "Size", &size_label(details.file_size));
        });
        ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
            ui.secondary("Location");
            ui.muted(&song.path);
        });

        ui.separator();
        ui.heading("Listening activity", 2);
        if months.is_empty() {
            ui.secondary("No plays recorded yet.");
        } else {
            let recent: Vec<(i64, i64, i64)> = months.iter().rev().take(8).rev().cloned().collect();
            let max = recent
                .iter()
                .map(|(_, _, plays)| *plays)
                .max()
                .unwrap_or(1)
                .max(1);
            ui.row(
                BoxOpts::new()
                    .width(Size::Fill)
                    .gap(10.0)
                    .height(Size::Px(120.0)),
                |ui| {
                    for (year, month, plays) in &recent {
                        ui.column(
                            BoxOpts::new()
                                .width(Size::Grow(1.0))
                                .height(Size::Fill)
                                .gap(4.0),
                            |ui| {
                                ui.muted(&plays.to_string());
                                let bar = (*plays as f32 / max as f32 * 74.0).max(2.0);
                                ui.row(
                                    BoxOpts::new().width(Size::Fill).height(Size::Px(80.0)),
                                    |ui| {
                                        ui.spacer();
                                        ui.boxed(
                                            BoxOpts::new()
                                                .width(Size::Px(18.0))
                                                .height(Size::Px(bar))
                                                .radius(4.0)
                                                .bg(Color::token(Token::Accent)),
                                            |_| {},
                                        );
                                        ui.spacer();
                                    },
                                );
                                ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                    ui.spacer();
                                    ui.muted(&format!("{month:02}/{year}"));
                                    ui.spacer();
                                });
                            },
                        );
                    }
                },
            );
        }

        let similar = state.similar_songs(id, 6);
        if !similar.is_empty() {
            ui.separator();
            ui.heading("Similar tracks", 2);
            for track in &similar {
                let label = shorten(
                    &format!("{} — {}", track.title, track.artists.join(", ")),
                    70,
                );
                if ui.link(&label) {
                    state.navigate(Page::SongInfo(track.id));
                }
            }
        }

        ui.separator();
        ui.heading("Lyrics", 2);
        match nari_core::lyrics::local_lyrics(std::path::Path::new(&song.path)) {
            Some(lyrics) => {
                ui.scroll(ScrollOpts::new().height(Size::Fill).gap(4.0), |ui| {
                    for line in &lyrics.lines {
                        ui.text(&line.text);
                    }
                });
            }
            None => {
                ui.secondary("No .lrc file next to this song.");
                ui.secondary("The lyrics page can fetch them when one is missing.");
            }
        }
    });
}

pub fn song_edit(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(song) = state.library.song(id).cloned() else {
        frame(ui, |ui| {
            empty(
                ui,
                icons::MUSIC,
                "Song not found",
                "It may have been removed from the library.",
            );
        });
        return;
    };
    if state.tag_form.as_ref().map(|form| form.song_id) != Some(id) {
        state.tag_form = Some(crate::state::TagForm::from_song(&song));
    }
    let Some(mut form) = state.tag_form.take() else {
        return;
    };

    frame(ui, |ui| {
        ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
            ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(2.0), |ui| {
                ui.heading("Edit tags", 1);
                ui.muted(&shorten(&song.path, 90));
            });
            if ui.button(
                "Search online",
                ButtonOpts::new()
                    .icon(icons::GLOBE)
                    .tooltip("Fill the fields from a catalog match"),
            ) {
                state.metadata_search_requested = true;
            }
        });
        ui.separator();

        let mut save = false;
        let mut cancel = false;

        ui.column(BoxOpts::new().width(Size::Fill).gap(6.0), |ui| {
            ui.secondary("Title");
            ui.input(
                "tag-title",
                &mut form.title,
                InputOpts::new().placeholder("Title"),
            );
            ui.secondary("Artists, separated by ;");
            ui.input(
                "tag-artists",
                &mut form.artists,
                InputOpts::new().placeholder("Artist; Artist"),
            );
            ui.secondary("Album");
            ui.input(
                "tag-album",
                &mut form.album,
                InputOpts::new().placeholder("Album"),
            );
            ui.secondary("Album artists, separated by ;");
            ui.input(
                "tag-album-artists",
                &mut form.album_artists,
                InputOpts::new().placeholder("Album artist"),
            );
            ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
                ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(4.0), |ui| {
                    ui.secondary("Year");
                    ui.input(
                        "tag-year",
                        &mut form.year,
                        InputOpts::new().placeholder("2026"),
                    );
                });
                ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(4.0), |ui| {
                    ui.secondary("Track");
                    ui.input(
                        "tag-track",
                        &mut form.track,
                        InputOpts::new().placeholder("1"),
                    );
                });
                ui.column(BoxOpts::new().width(Size::Grow(1.0)).gap(4.0), |ui| {
                    ui.secondary("Disk");
                    ui.input(
                        "tag-disk",
                        &mut form.disk,
                        InputOpts::new().placeholder("1"),
                    );
                });
            });
            ui.secondary("Genres, separated by ;");
            ui.input(
                "tag-genres",
                &mut form.genres,
                InputOpts::new().placeholder("Pop; J-pop"),
            );
        });

        ui.row(BoxOpts::new().gap(8.0), |ui| {
            if ui.button(
                "Save",
                ButtonOpts::new()
                    .variant(ButtonVariant::Primary)
                    .icon(icons::CHECK),
            ) {
                save = true;
            }
            if ui.button("Cancel", ButtonOpts::new()) {
                cancel = true;
            }
        });

        if save {
            let edit = form.to_edit();
            let playing = state.now_playing().map(|now| now.id) == Some(id);
            let result = match &state.db {
                Some(db) if playing => {
                    let _ = nari_core::tags::queue_write(db, id, &edit);
                    Ok((false, "Saved; written when the song stops".to_string()))
                }
                Some(_) => {
                    nari_core::tags::write_file_tags(std::path::Path::new(&song.path), &edit)
                        .map(|()| (true, "Tags written".to_string()))
                }
                None => Err(nari_core::NariError::Other("no database".into())),
            };
            match result {
                Ok((rescan, message)) => {
                    if rescan {
                        if let Some(db) = &state.db {
                            let _ =
                                nari_core::scan::rescan_file(db, std::path::Path::new(&song.path));
                        }
                        state.reload(ui);
                    }
                    state.toast(message);
                    state.navigate(Page::SongInfo(id));
                }
                Err(error) => {
                    state.toast(format!("Tag write failed: {error}"));
                    state.tag_form = Some(form);
                }
            }
        } else if cancel {
            state.navigate(Page::SongInfo(id));
        } else {
            state.tag_form = Some(form);
        }
    });
}

fn songs_of_album(state: &State, album: &str) -> Vec<Song> {
    let mut songs: Vec<Song> = state
        .library
        .songs
        .iter()
        .filter(|song| song.album.as_deref() == Some(album))
        .cloned()
        .collect();
    songs.sort_by_key(|song| (song.disk_number, song.track_number, song.title.clone()));
    songs
}

pub fn album(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(album) = state.library.album(id).cloned() else {
        frame(ui, |ui| {
            empty(
                ui,
                icons::GRID_3X3,
                "Album not found",
                "Rescan the library.",
            );
        });
        return;
    };
    let songs = songs_of_album(state, &album.title);
    let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
    let texture = songs.first().and_then(|song| state.cover(song));
    let subtitle = format!(
        "{} · {}{}",
        album.artist_names.join(", "),
        count_label(songs.len(), "song", "songs"),
        album
            .year
            .map(|year| format!(" · {year}"))
            .unwrap_or_default()
    );

    frame(ui, |ui| {
        detail_header(ui, state, &album.title, &subtitle, texture, false, &ids);
        if ids.is_empty() {
            empty(
                ui,
                icons::MUSIC,
                "No songs",
                "This album has no tracks in the library.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Fill);
        }
    });
}

pub fn artist(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(artist) = state.library.artist(id).cloned() else {
        frame(ui, |ui| {
            empty(ui, icons::USERS, "Artist not found", "Rescan the library.");
        });
        return;
    };
    let songs: Vec<Song> = state
        .library
        .songs
        .iter()
        .filter(|song| song.artists.contains(&artist.name))
        .cloned()
        .collect();
    let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
    let texture = state.artist_covers.get(&id).copied();
    let subtitle = format!(
        "{} · {}",
        count_label(artist.song_count as usize, "song", "songs"),
        count_label(artist.album_count as usize, "album", "albums")
    );
    let bio = state
        .db
        .as_ref()
        .and_then(|db| nari_core::artist_info::artist_bio(db, id).ok().flatten());

    frame(ui, |ui| {
        detail_header(ui, state, &artist.name, &subtitle, texture, true, &ids);
        ui.row(BoxOpts::new().gap(8.0), |ui| {
            if ui.button(
                "Fetch artwork and bio",
                ButtonOpts::new().icon(icons::DOWNLOAD),
            ) {
                state.fetch_artist_info(id);
            }
            if ui.button("Merge into...", ButtonOpts::new().icon(icons::USERS)) {
                state.merge_filter = ryuko::TextBuffer::new("");
                state.merge_artist_from = Some(id);
            }
            if nari_core::scan::split_artists(&artist.name).len() > 1
                && ui.button("Split name", ButtonOpts::new().icon(icons::SCISSORS))
            {
                if let Some(db) = &state.db {
                    match nari_core::library::split_artist(db, id) {
                        Ok(parts) if !parts.is_empty() => {
                            state.toast(format!("Split into {}", parts.join(" and ")));
                            state.reload(ui);
                            state.navigate(Page::Artists);
                        }
                        Ok(_) => state.toast("This name has only one artist"),
                        Err(error) => state.toast(format!("Split failed: {error}")),
                    }
                }
            }
        });
        let matching: Vec<(i64, String)> = state
            .library
            .albums
            .iter()
            .filter(|album| album.artist_names.contains(&artist.name))
            .map(|album| (album.id, album.title.clone()))
            .take(6)
            .collect();
        if !matching.is_empty() {
            ui.row(BoxOpts::new().gap(6.0), |ui| {
                ui.secondary("Albums");
                for (album_id, title) in &matching {
                    if ui.button(title, ButtonOpts::new()) {
                        state.navigate(Page::AlbumInfo(*album_id));
                    }
                }
            });
        }
        if let Some(bio) = bio {
            ui.secondary(&shorten(&bio.replace('\n', " "), 300));
        }
        ui.separator();
        if ids.is_empty() {
            empty(
                ui,
                icons::MUSIC,
                "No songs",
                "This artist has no tracks in the library.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Fill);
        }
    });
}

pub fn genre(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(genre) = state.library.genre(id).cloned() else {
        frame(ui, |ui| {
            empty(ui, icons::TAG, "Genre not found", "Rescan the library.");
        });
        return;
    };
    let songs: Vec<Song> = state
        .library
        .songs
        .iter()
        .filter(|song| song.genres.contains(&genre.name))
        .cloned()
        .collect();
    let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();

    frame(ui, |ui| {
        crate::widgets::page_header(ui, &genre.name, &count_label(ids.len(), "song", "songs"));
        ui.row(BoxOpts::new().gap(8.0), |ui| {
            if ui.button(
                "Play all",
                ButtonOpts::new()
                    .variant(ButtonVariant::Primary)
                    .icon(icons::PLAY),
            ) {
                if let Some(first) = ids.first().copied() {
                    state.play_from(&ids, first);
                }
            }
            if ui.button("Shuffle", ButtonOpts::new().icon(icons::SHUFFLE)) {
                if let Some(first) = ids.first().copied() {
                    state.play_from(&ids, first);
                    state.queue.shuffle();
                    state.apply_queue();
                }
            }
        });
        ui.separator();
        if ids.is_empty() {
            empty(
                ui,
                icons::TAG,
                "No songs",
                "Nothing in the library carries this genre.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Fill);
        }
    });
}

pub fn folder(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(folder) = state.library.folder(id).cloned() else {
        frame(ui, |ui| {
            empty(
                ui,
                icons::FOLDER,
                "Folder not found",
                "It may have been removed.",
            );
        });
        return;
    };
    let songs: Vec<Song> = state
        .library
        .songs
        .iter()
        .filter(|song| song.path.starts_with(&folder.path))
        .cloned()
        .collect();
    let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();

    // The display font has no backslash; the full path goes in the muted
    // line, which uses the body font.
    let name = std::path::Path::new(&folder.path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| folder.path.clone());
    frame(ui, |ui| {
        crate::widgets::page_header(ui, &name, &count_label(ids.len(), "song", "songs"));
        ui.muted(&folder.path);
        ui.row(BoxOpts::new().gap(8.0), |ui| {
            if ui.button(
                "Rescan",
                ButtonOpts::new()
                    .variant(ButtonVariant::Primary)
                    .icon(icons::REFRESH_CW),
            ) {
                state.scan_folder(folder.path.clone());
            }
            if ui.button("Play all", ButtonOpts::new().icon(icons::PLAY)) {
                if let Some(first) = ids.first().copied() {
                    state.play_from(&ids, first);
                }
            }
            if folder.is_blacklisted {
                if ui.button("Include folder", ButtonOpts::new().icon(icons::EYE)) {
                    state.ignore_folder(folder.id, false);
                }
            } else if ui.button("Ignore folder", ButtonOpts::new().icon(icons::EYE_OFF)) {
                state.folder_to_ignore = Some(folder.id);
            }
        });
        if folder.is_blacklisted {
            ui.muted("Ignored: not scanned, and its tracks are outside the library.");
        }
        ui.separator();
        if ids.is_empty() {
            empty(
                ui,
                icons::MUSIC,
                "No songs",
                "This folder has no scanned tracks.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Fill);
        }
    });
}

pub fn smart(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(playlist) = state.library.smart(id).cloned() else {
        frame(ui, |ui| {
            empty(
                ui,
                icons::FILTER,
                "Smart playlist not found",
                "It may have been deleted.",
            );
        });
        return;
    };
    let songs: Vec<Song> = state
        .db
        .as_ref()
        .and_then(|db| nari_core::smart::songs(db, &playlist.rules).ok())
        .unwrap_or_default();
    let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
    let texture = songs.first().and_then(|song| state.cover(song));

    frame(ui, |ui| {
        detail_header(
            ui,
            state,
            &playlist.name,
            &count_label(ids.len(), "song", "songs"),
            texture,
            false,
            &ids,
        );
        ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
            ui.muted(&playlist.describe());
            ui.spacer();
            if ui.button("Delete playlist", ButtonOpts::new().icon(icons::TRASH_2)) {
                if let Some(db) = &state.db {
                    let _ = nari_core::smart::delete(db, id);
                    state.library.smart.retain(|playlist| playlist.id != id);
                    state.toast("Smart playlist deleted");
                    state.navigate(Page::Playlists);
                }
            }
        });
        if ids.is_empty() {
            empty(
                ui,
                icons::FILTER,
                "Nothing matches these rules",
                "Edit a tag or loosen a rule.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Fill);
        }
    });
}

pub fn playlist(ui: &mut Ui, state: &mut State, id: i64) {
    let Some(playlist) = state.library.playlist(id).cloned() else {
        frame(ui, |ui| {
            empty(
                ui,
                icons::LIST,
                "Playlist not found",
                "It may have been deleted.",
            );
        });
        return;
    };
    let songs: Vec<Song> = state
        .db
        .as_ref()
        .and_then(|db| queries::playlist_songs(db, id).ok())
        .unwrap_or_default();
    let ids: Vec<i64> = songs.iter().map(|song| song.id).collect();
    let texture = state
        .playlist_covers
        .get(&id)
        .copied()
        .or_else(|| songs.first().and_then(|song| state.cover(song)));

    frame(ui, |ui| {
        detail_header(
            ui,
            state,
            &playlist.name,
            &count_label(ids.len(), "song", "songs"),
            texture,
            false,
            &ids,
        );
        ui.row(BoxOpts::new().width(Size::Fill).gap(8.0), |ui| {
            if state.rename_for != Some(id) {
                state.rename_for = Some(id);
                state.rename_buffer = ryuko::TextBuffer::new(&playlist.name);
            }
            ui.row(BoxOpts::new().width(Size::Grow(1.0)), |ui| {
                ui.input(
                    "playlist-rename",
                    &mut state.rename_buffer,
                    InputOpts::new().placeholder("Playlist name"),
                );
            });
            if ui.button("Rename", ButtonOpts::new().variant(ButtonVariant::Primary)) {
                let name = state.rename_buffer.as_str().trim().to_string();
                if !name.is_empty() {
                    if let Some(db) = &state.db {
                        let _ = queries::rename_playlist(db, id, &name);
                        state.library.playlists = queries::all_playlists(db).unwrap_or_default();
                    }
                    state.toast("Playlist renamed");
                }
            }
            if ui.button("Cover", ButtonOpts::new().icon(icons::IMAGE)) {
                state.playlist_cover_for = Some(id);
                state.playlist_cover_picker = true;
            }
            if ids.is_empty() {
                // An export of an empty playlist writes a file with no tracks.
            } else if ui.button("Export M3U8", ButtonOpts::new().icon(icons::DOWNLOAD)) {
                state.playlist_export_for = Some(id);
                state.playlist_export_picker = true;
            }
            if ui.button("Delete playlist", ButtonOpts::new().icon(icons::TRASH_2)) {
                if let Some(db) = &state.db {
                    let _ = queries::delete_playlist(db, id);
                    state.library.playlists.retain(|p| p.id != id);
                    state.toast("Playlist deleted");
                    state.navigate(Page::Playlists);
                }
            }
        });
        if ids.is_empty() {
            empty(
                ui,
                icons::LIST,
                "Empty playlist",
                "Add songs from a song's right-click menu.",
            );
        } else {
            song_rows(ui, state, &ids, Size::Fill);
        }
    });
    if state.playlist_cover_for == Some(id) {
        if let Some(chosen) = ui.file_picker(
            "playlist-cover",
            &mut state.playlist_cover_picker,
            ryuko::FilePickerOpts::new()
                .filter("*.png;*.jpg;*.jpeg;*.webp")
                .filter_label("Images")
                .title("Choose a cover image"),
        ) {
            state.playlist_cover_for = None;
            let path = std::path::PathBuf::from(chosen);
            if let Some(db) = &state.db {
                // The image is resized into the cover cache, so the playlist
                // keeps its own copy even if the original moves.
                match std::fs::read(&path)
                    .ok()
                    .and_then(|bytes| nari_core::artwork::save_cover_bytes(&bytes))
                {
                    Some((cover, _)) => {
                        let _ = queries::set_playlist_cover(db, id, Some(&cover));
                        state.library.playlists = queries::all_playlists(db).unwrap_or_default();
                        // `reload` refills the lists but not the cover maps, so
                        // the new image is loaded here.
                        if let Some((texture, _, _)) = ui.image_load(&cover) {
                            state.playlist_covers.insert(id, texture);
                        }
                        state.toast("Playlist cover set");
                    }
                    None => state.toast("That file is not an image Nari can read"),
                }
            }
        }
    }
    if state.playlist_export_for == Some(id) {
        let name = format!("{}.m3u8", playlist.name);
        if let Some(chosen) = ui.file_picker(
            "export-playlist",
            &mut state.playlist_export_picker,
            ryuko::FilePickerOpts::new()
                .save(true)
                .name(&name)
                .filter("m3u8")
                .title("Save the playlist"),
        ) {
            state.playlist_export_for = None;
            let path = std::path::PathBuf::from(chosen);
            state.spawn_job(
                "Exporting playlist",
                move || match nari_core::Database::open()
                    .and_then(|db| nari_core::queries::export_playlist(&db, id, &path))
                {
                    Ok(written) => format!("Wrote {written} tracks to {}", path.display()),
                    Err(error) => format!("Export failed: {error}"),
                },
            );
        }
    }
}
