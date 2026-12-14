// SPDX-License-Identifier: GPL-3.0-or-later

//! The song page and its tag editor.

use super::*;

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
                        if let Some(album_id) = state.library.album_of(&song).map(|a| a.id) {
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
                        state.queue_ids(&[id]);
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
                                ui.row(BoxOpts::new().width(Size::Fill), |ui| {
                                    ui.spacer();
                                    ui.muted(&plays.to_string());
                                    ui.spacer();
                                });
                                let bar = (*plays as f32 / max as f32 * 74.0).max(2.0);
                                // The bars grow up from one baseline, so a
                                // quiet month sits at the bottom instead of
                                // hanging from the top of the column.
                                ui.column(
                                    BoxOpts::new().width(Size::Fill).height(Size::Px(80.0)),
                                    |ui| {
                                        ui.spacer();
                                        ui.row(BoxOpts::new().width(Size::Fill), |ui| {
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
                                        });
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
            let edit = match form.to_edit() {
                Ok(edit) => edit,
                Err(message) => {
                    // The dialog stays open with the text as typed, so a typo
                    // in one field does not throw away the other six.
                    state.toast(message);
                    state.tag_form = Some(form);
                    return;
                }
            };
            let playing = state.now_playing().map(|now| now.id) == Some(id);
            let result = match &state.db {
                Some(db) if playing => nari_core::tags::queue_write(db, id, &edit)
                    .map(|()| (false, "Saved; written when the song stops".to_string())),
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
