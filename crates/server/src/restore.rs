//! Restores the home from a backup, with the home stopped.
//!
//! The backup is unpacked and checked next to the database first, so one that cannot be
//! restored changes nothing. The home as it is is then saved as a backup of its own, and
//! the parts of the backup replace the database, what the integrations keep and the folders
//! that `HOME_PLATFORM_BACKUP_FOLDERS` lists.

use crate::{Settings, archiver_of, integration_data_of};
use adapter_backups::{FolderDrive, Unpacking};
use adapter_sqlite::{SCHEMA_VERSION, SqliteDevices};
use application::ports::{Archiver, BackupDrive, BackupFailed, StorageFailed};
use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// What a restore did.
#[derive(Debug, PartialEq, Eq)]
pub struct Restored {
    /// The backup of the home as it was, if there was a home.
    pub saved: Option<PathBuf>,
    /// The folders the backup holds that are not listed to back up, so not put back.
    pub folders_left: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RestoreRefused {
    Newer,
    Damaged(String),
    NotSaved(String),
    Failed(String),
}

impl fmt::Display for RestoreRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Newer => write!(
                f,
                "This backup was made by a newer version of the home: update it first"
            ),
            Self::Damaged(reason) => {
                write!(f, "This backup is damaged and cannot be restored: {reason}")
            }
            Self::NotSaved(reason) => write!(
                f,
                "The home as it was could not be saved, so nothing was restored: {reason}"
            ),
            Self::Failed(reason) => write!(f, "The backup could not be restored: {reason}"),
        }
    }
}

impl std::error::Error for RestoreRefused {}

const DATABASE: &str = "home-platform.db";

pub fn restore(settings: &Settings, backup: &Path) -> Result<Restored, RestoreRefused> {
    let data = settings
        .database
        .parent()
        .ok_or_else(|| RestoreRefused::Failed("the database has no folder".into()))?;
    let unpacked = tempfile::Builder::new()
        .prefix(".restoring-")
        .tempdir_in(data)
        .map_err(|error| failed("make a folder in", data, &error))?;
    let manifest =
        adapter_backups::unpack(backup, unpacked.path()).map_err(|refused| match refused {
            Unpacking::Newer => RestoreRefused::Newer,
            Unpacking::Damaged(reason) => RestoreRefused::Damaged(reason),
            Unpacking::Failed(reason) => RestoreRefused::Failed(reason),
        })?;
    if manifest.schema > SCHEMA_VERSION {
        return Err(RestoreRefused::Newer);
    }
    let database = unpacked.path().join(DATABASE);
    SqliteDevices::open(&database).map_err(|StorageFailed(reason)| {
        RestoreRefused::Damaged(format!("its database cannot be read: {reason}"))
    })?;

    let saved = save(settings, data)?;
    let but_saved = |reason: String| match &saved {
        Some(saved) => RestoreRefused::Failed(format!(
            "{reason}. The home as it was is in {}",
            saved.display()
        )),
        None => RestoreRefused::Failed(reason),
    };
    put_back(settings, unpacked.path()).map_err(but_saved)?;
    let folders_left = put_back_folders(settings, unpacked.path()).map_err(but_saved)?;
    Ok(Restored {
        saved,
        folders_left,
    })
}

fn failed(what: &str, path: &Path, error: &io::Error) -> RestoreRefused {
    RestoreRefused::Failed(reason(what, path, error))
}

fn reason(what: &str, path: &Path, error: &io::Error) -> String {
    format!("cannot {what} {}: {error}", path.display())
}

/// Saves the home as it is, if there is one, on the USB drive if plugged in, or next to it.
fn save(settings: &Settings, data: &Path) -> Result<Option<PathBuf>, RestoreRefused> {
    if !settings.database.exists() {
        return Ok(None);
    }
    let not_saved = |BackupFailed(reason)| RestoreRefused::NotSaved(reason);
    let devices = SqliteDevices::open(&settings.database)
        .map_err(|StorageFailed(reason)| RestoreRefused::NotSaved(reason))?;
    let archive = archiver_of(settings, devices)
        .archive(SystemTime::now())
        .map_err(not_saved)?;
    let folder = settings
        .backups
        .clone()
        .filter(|folder| folder.is_dir())
        .unwrap_or_else(|| data.to_owned());
    let name = format!(
        "before-restore-{}.tar.gz",
        jiff::ZonedDateTime::now().strftime("%Y-%m-%d-%H%M%S")
    );
    FolderDrive::new(folder.clone())
        .keep(&name, &archive)
        .map_err(not_saved)?;
    Ok(Some(folder.join(name)))
}

/// Puts the database and what the integrations keep in place of those of the home.
fn put_back(settings: &Settings, unpacked: &Path) -> Result<(), String> {
    let integration_data = integration_data_of(settings);
    if integration_data.exists() {
        fs::remove_dir_all(&integration_data)
            .map_err(|error| reason("remove", &integration_data, &error))?;
    }
    let restored_data = unpacked.join("integration-data");
    if restored_data.is_dir() {
        fs::rename(&restored_data, &integration_data)
            .map_err(|error| reason("restore", &integration_data, &error))?;
    }
    for journal in ["-wal", "-shm"] {
        let mut file = settings.database.clone().into_os_string();
        file.push(journal);
        match fs::remove_file(&file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(reason("remove", Path::new(&file), &error));
            }
            _ => {}
        }
    }
    fs::rename(unpacked.join(DATABASE), &settings.database)
        .map_err(|error| reason("restore", &settings.database, &error))
}

/// Puts back the folders the backup holds, in the folders listed with the same name.
fn put_back_folders(settings: &Settings, unpacked: &Path) -> Result<Vec<String>, String> {
    let folders = unpacked.join("folders");
    let mut left = Vec::new();
    if !folders.is_dir() {
        return Ok(left);
    }
    let mut entries = fs::read_dir(&folders)
        .and_then(|entries| entries.collect::<Result<Vec<_>, _>>())
        .map_err(|error| reason("read", &folders, &error))?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let listed = settings
            .backup_folders
            .iter()
            .find(|folder| folder.file_name() == Some(name.as_os_str()));
        match listed {
            Some(folder) => adapter_backups::put_back(&entry.path(), folder)
                .map_err(|error| reason("restore", folder, &error))?,
            None => left.push(name.to_string_lossy().into_owned()),
        }
    }
    Ok(left)
}

#[cfg(test)]
mod tests;
