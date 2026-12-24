//! Writes backups of the home as `.tar.gz` archives, and keeps them in a folder.
//!
//! An archive holds:
//! - `manifest.json`: the format of the archive, the schema of the database, when it was made
//! - `home-platform.db`: a consistent copy of the database
//! - `integration-data/`: the folders of the integrations, if any
//! - `folders/<name>/`: each folder it is told to add, without its `log` folder

use application::ports::{Archiver, BackupDrive, BackupFailed};
use flate2::{Compression, write::GzEncoder};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// The format of the archives, for restores to know what they read.
pub const FORMAT: u32 = 1;

/// Copies the database into a file, and returns the version of its schema.
pub type Snapshot = Box<dyn Fn(&Path) -> Result<u32, String> + Send + Sync>;

pub struct TarArchiver {
    snapshot: Snapshot,
    integration_data: PathBuf,
    folders: Vec<PathBuf>,
}

impl TarArchiver {
    pub fn new(snapshot: Snapshot, integration_data: PathBuf, folders: Vec<PathBuf>) -> Self {
        Self {
            snapshot,
            integration_data,
            folders,
        }
    }
}

fn failed(what: &str, path: &Path, error: &io::Error) -> BackupFailed {
    BackupFailed(format!("cannot {what} {}: {error}", path.display()))
}

impl Archiver for TarArchiver {
    fn archive(&self, made_at: SystemTime) -> Result<Vec<u8>, BackupFailed> {
        let temporary = tempfile::tempdir()
            .map_err(|error| BackupFailed(format!("cannot make a temporary folder: {error}")))?;
        let database = temporary.path().join("home-platform.db");
        let schema = (self.snapshot)(&database)
            .map_err(|reason| BackupFailed(format!("cannot copy the database: {reason}")))?;
        let made_at = made_at.duration_since(UNIX_EPOCH).unwrap_or_default();
        let manifest = serde_json::json!({
            "format": FORMAT,
            "schema": schema,
            "madeAt": made_at.as_secs(),
        });

        let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
        archive.follow_symlinks(false);
        let manifest = manifest.to_string().into_bytes();
        let mut header = tar::Header::new_gnu();
        header.set_size(manifest.len() as u64);
        header.set_mode(0o644);
        header.set_mtime(made_at.as_secs());
        header.set_cksum();
        archive
            .append_data(&mut header, "manifest.json", manifest.as_slice())
            .map_err(|error| failed("write", Path::new("manifest.json"), &error))?;
        archive
            .append_path_with_name(&database, "home-platform.db")
            .map_err(|error| failed("write", Path::new("home-platform.db"), &error))?;
        if self.integration_data.is_dir() {
            add_folder(
                &mut archive,
                &self.integration_data,
                Path::new("integration-data"),
                false,
            )?;
        }
        for folder in &self.folders {
            let Some(name) = folder.file_name() else {
                return Err(BackupFailed(format!("cannot back up {}", folder.display())));
            };
            if !folder.is_dir() {
                return Err(BackupFailed(format!(
                    "the folder {} is missing",
                    folder.display()
                )));
            }
            add_folder(&mut archive, folder, &Path::new("folders").join(name), true)?;
        }
        let compressed = archive
            .into_inner()
            .and_then(GzEncoder::finish)
            .map_err(|error| failed("write", Path::new("the archive"), &error))?;
        Ok(compressed)
    }
}

/// Adds a folder and what it holds, in a stable order, without following links.
fn add_folder(
    archive: &mut tar::Builder<GzEncoder<Vec<u8>>>,
    folder: &Path,
    named: &Path,
    without_logs: bool,
) -> Result<(), BackupFailed> {
    archive
        .append_dir(named, folder)
        .map_err(|error| failed("read", folder, &error))?;
    let mut entries = fs::read_dir(folder)
        .and_then(|entries| entries.collect::<Result<Vec<_>, _>>())
        .map_err(|error| failed("read", folder, &error))?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let name = named.join(entry.file_name());
        let kind = entry
            .file_type()
            .map_err(|error| failed("read", &path, &error))?;
        if kind.is_dir() {
            if without_logs && entry.file_name() == "log" {
                continue;
            }
            add_folder(archive, &path, &name, false)?;
        } else {
            archive
                .append_path_with_name(&path, &name)
                .map_err(|error| failed("read", &path, &error))?;
        }
    }
    Ok(())
}

/// A folder the home never creates, such as on a USB drive, so an unplugged drive is noticed.
pub struct FolderDrive {
    folder: PathBuf,
}

const MISSING: &str = "its folder is missing. Is the USB drive plugged in?";

impl FolderDrive {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    fn failed(&self, what: &str, file: &str, error: &io::Error) -> BackupFailed {
        if error.kind() == io::ErrorKind::NotFound && !self.folder.is_dir() {
            BackupFailed(MISSING.into())
        } else {
            BackupFailed(format!("cannot {what} {file}: {error}"))
        }
    }
}

impl BackupDrive for FolderDrive {
    fn files(&self) -> Result<Vec<String>, BackupFailed> {
        let entries = fs::read_dir(&self.folder)
            .map_err(|error| self.failed("list", "the backups", &error))?;
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| self.failed("list", "the backups", &error))?;
            if let Ok(name) = entry.file_name().into_string() {
                files.push(name);
            }
        }
        files.sort();
        Ok(files)
    }

    fn keep(&self, file: &str, archive: &[u8]) -> Result<(), BackupFailed> {
        if !self.folder.is_dir() {
            return Err(BackupFailed(MISSING.into()));
        }
        let partial = self.folder.join(format!(".{file}.partial"));
        let written = fs::File::create(&partial).and_then(|mut written| {
            io::Write::write_all(&mut written, archive)?;
            written.sync_all()
        });
        let kept = written.and_then(|()| fs::rename(&partial, self.folder.join(file)));
        if let Err(error) = kept {
            let _ = fs::remove_file(&partial);
            return Err(self.failed("write", file, &error));
        }
        Ok(())
    }

    fn forget(&self, file: &str) -> Result<(), BackupFailed> {
        fs::remove_file(self.folder.join(file)).map_err(|error| self.failed("delete", file, &error))
    }
}

#[cfg(test)]
mod tests;
