// SPDX-License-Identifier: GPL-3.0-or-later

//! Exporting and importing the application data: the database and the cover
//! cache. Settings live in the database, so those two together are the whole
//! profile.

use std::path::{Path, PathBuf};

use crate::{db::now_secs, paths, Result};

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        std::fs::copy(entry.path(), to.join(entry.file_name()))?;
    }
    Ok(())
}

/// Copies `database` and `covers` into a new folder under `parent` and returns
/// that folder. The name carries a Unix timestamp so two exports a minute
/// apart do not collide.
pub fn export_from(database: &Path, covers: &Path, parent: &Path) -> Result<PathBuf> {
    let target = parent.join(format!("Nari backup {}", now_secs()));
    std::fs::create_dir_all(&target)?;
    std::fs::copy(database, target.join("nari.db"))?;
    if covers.is_dir() {
        copy_folder(covers, &target.join("covers"))?;
    }
    Ok(target)
}

/// Exports the live profile.
pub fn export(parent: &Path) -> Result<PathBuf> {
    export_from(&paths::database_path(), &paths::cover_cache_dir(), parent)
}

/// Stages a backup for the next launch. Replacing the database under an open
/// connection would need a restart anyway, so the import is applied by
/// `apply_staged_import` before the database is opened.
pub fn stage_import_from(folder: &Path, staged: &Path, covers: &Path) -> Result<()> {
    let source = folder.join("nari.db");
    if !source.is_file() {
        return Err(crate::NariError::Other(format!(
            "{} does not hold nari.db",
            folder.display()
        )));
    }
    if let Some(parent) = staged.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(&source, staged)?;
    let backup_covers = folder.join("covers");
    if backup_covers.is_dir() {
        copy_folder(&backup_covers, covers)?;
    }
    Ok(())
}

pub fn stage_import(folder: &Path) -> Result<()> {
    paths::ensure_dirs()?;
    stage_import_from(folder, &staged_path(), &paths::cover_cache_dir())
}

fn staged_path() -> PathBuf {
    paths::data_dir().join("nari.db.imported")
}

/// Runs once at startup, before anything opens the database. Returns whether a
/// staged import was applied.
pub fn apply_staged_import() -> Result<bool> {
    apply_staged(&staged_path(), &paths::database_path())
}

fn apply_staged(staged: &Path, database: &Path) -> Result<bool> {
    if !staged.is_file() {
        return Ok(false);
    }
    // The sidecar files belong to the old database and would corrupt the new
    // one if SQLite replayed them against it.
    for suffix in ["-wal", "-shm"] {
        let mut sidecar = database.to_path_buf().into_os_string();
        sidecar.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(sidecar));
    }
    std::fs::copy(staged, database)?;
    std::fs::remove_file(staged)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("nari-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn an_export_folder_holds_the_database_and_the_covers() {
        let root = scratch("roundtrip");
        let database = root.join("nari.db");
        let covers = root.join("covers");
        std::fs::write(&database, b"database").unwrap();
        std::fs::create_dir_all(&covers).unwrap();
        std::fs::write(covers.join("a.jpg"), b"cover").unwrap();

        let parent = root.join("export");
        std::fs::create_dir_all(&parent).unwrap();
        let bundle = export_from(&database, &covers, &parent).unwrap();
        assert_eq!(std::fs::read(bundle.join("nari.db")).unwrap(), b"database");
        assert_eq!(
            std::fs::read(bundle.join("covers").join("a.jpg")).unwrap(),
            b"cover"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn staging_then_applying_replaces_the_database() {
        let root = scratch("staged");
        let bundle = root.join("bundle");
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::write(bundle.join("nari.db"), b"restored").unwrap();
        let staged = root.join("nari.db.imported");
        let covers = root.join("covers");
        stage_import_from(&bundle, &staged, &covers).unwrap();

        let database = root.join("nari.db");
        std::fs::write(&database, b"old").unwrap();
        assert!(apply_staged(&staged, &database).unwrap());
        assert_eq!(std::fs::read(&database).unwrap(), b"restored");
        assert!(!staged.exists());
        assert!(!apply_staged(&staged, &database).unwrap());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_folder_without_a_database_is_rejected() {
        let root = scratch("reject");
        let staged = root.join("nari.db.imported");
        assert!(stage_import_from(&root, &staged, &root.join("covers")).is_err());
        assert!(!staged.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
