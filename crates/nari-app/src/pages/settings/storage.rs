// SPDX-License-Identifier: GPL-3.0-or-later

//! Backup, restore and the size of the data directory.

use super::*;

pub fn page(ui: &mut Ui, state: &mut State) {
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
                    let _ = nari_core::paths::open_folder(&folder);
                }
                ui.spacer();
            },
        );
    });

    section(ui, "From Nora", icons::DOWNLOAD, |ui| {
        option(
            ui,
            "Import Nora export",
            "Copies the playlists, the play history and the liked artists from a Nora export folder. Songs are matched by file path, so anything missing here is skipped.",
            |ui| {
                // CUI sizes a button from its label, so the control needs its
                // own box; otherwise a long description squeezes it and the
                // label truncates.
                ui.boxed(BoxOpts::new().width(Size::Px(170.0)), |ui| {
                    if ui.button("Choose folder…", ButtonOpts::new().icon(icons::FOLDER_OPEN)) {
                        state.nora_picker = true;
                    }
                });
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
        "nora-import",
        &mut state.nora_picker,
        FilePickerOpts::new()
            .folders(true)
            .title("Choose the Nora export folder"),
    ) {
        let folder = std::path::PathBuf::from(chosen);
        state.spawn_job(
            "Importing the Nora export",
            move || match nari_core::Database::open()
                .and_then(|db| nari_core::nora_import::import(&db, &folder))
            {
                Ok(imported) => format!("Nora import: {imported}"),
                Err(error) => format!("Nora import failed: {error}"),
            },
        );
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
