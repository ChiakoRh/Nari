// SPDX-License-Identifier: GPL-3.0-or-later

//! Detail pages for a song, an album, an artist, a genre, a folder and a
//! playlist.

use nari_core::ipc::Song;
use nari_core::queries;
use ryuko::{icons, BoxOpts, ButtonOpts, ButtonVariant, InputOpts, ScrollOpts, Size, Ui};

use crate::pages::frame;
use crate::state::{Page, State};
use crate::widgets::{artist_picture, clock, count_label, cover, empty, heart, shorten, song_rows};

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
            });
        });

        ui.row(BoxOpts::new().width(Size::Fill).gap(24.0), |ui| {
            ui.column(BoxOpts::new().gap(2.0), |ui| {
                ui.secondary("Duration");
                ui.text(&clock(song.duration_secs));
            });
            ui.column(BoxOpts::new().gap(2.0), |ui| {
                ui.secondary("Year");
                ui.text(
                    &song
                        .year
                        .map(|y| y.to_string())
                        .unwrap_or_else(|| "-".into()),
                );
            });
            ui.column(BoxOpts::new().gap(2.0), |ui| {
                ui.secondary("Track");
                ui.text(
                    &song
                        .track_number
                        .map(|t| t.to_string())
                        .unwrap_or_else(|| "-".into()),
                );
            });
            ui.column(BoxOpts::new().gap(2.0), |ui| {
                ui.secondary("Genres");
                ui.text(&if song.genres.is_empty() {
                    "-".to_string()
                } else {
                    song.genres.join(", ")
                });
            });
            ui.column(BoxOpts::new().gap(2.0), |ui| {
                ui.secondary("File");
                ui.muted(&shorten(&song.path, 70));
            });
        });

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
        ui.heading("Edit tags", 1);
        ui.muted(&shorten(&song.path, 90));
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

    frame(ui, |ui| {
        crate::widgets::page_header(ui, &folder.path, &count_label(ids.len(), "song", "songs"));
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
        });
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
}
