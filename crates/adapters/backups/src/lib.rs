//! Writes backups of the home as `.tar.gz` archives, and keeps them in a folder.
//!
//! An archive holds:
//! - `manifest.json`: the format of the archive, the schema of the database, when it was made
//! - `home-platform.db`: a consistent copy of the database
//! - `integration-data/`: the folders of the integrations, if any
//! - `folders/<name>/`: each folder it is told to add, without its `log` folder
//!
//! A restore unpacks an archive into an empty folder first, so that one it cannot read
//! changes nothing, then puts its parts back with [`put_back`].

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

/// What a backup says about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Manifest {
    pub format: u32,
    pub schema: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unpacking {
    /// The backup was made by a newer version, in a format this one does not know.
    Newer,
    /// The backup is not a whole archive of the home.
    Damaged(String),
    /// The backup or the folder it is unpacked into cannot be read or written.
    Failed(String),
}

/// Unpacks a backup into an empty folder, and reads its manifest.
pub fn unpack(backup: &Path, into: &Path) -> Result<Manifest, Unpacking> {
    let file = fs::File::open(backup)
        .map_err(|error| Unpacking::Failed(format!("cannot read {}: {error}", backup.display())))?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(io::BufReader::new(file)));
    archive.set_preserve_permissions(false);
    archive
        .unpack(into)
        .map_err(|error| Unpacking::Damaged(error.to_string()))?;
    let manifest = fs::read(into.join("manifest.json"))
        .map_err(|_| Unpacking::Damaged("it has no manifest".into()))?;
    let manifest: serde_json::Value = serde_json::from_slice(&manifest)
        .map_err(|_| Unpacking::Damaged("its manifest cannot be read".into()))?;
    let number = |field: &str| {
        manifest[field]
            .as_u64()
            .and_then(|number| u32::try_from(number).ok())
            .ok_or_else(|| Unpacking::Damaged(format!("its manifest has no {field}")))
    };
    let manifest = Manifest {
        format: number("format")?,
        schema: number("schema")?,
    };
    if manifest.format > FORMAT {
        return Err(Unpacking::Newer);
    }
    if !into.join("home-platform.db").is_file() {
        return Err(Unpacking::Damaged("it has no database".into()));
    }
    Ok(manifest)
}

/// Replaces what a folder holds with what another one holds, copied, since they may be
/// on different drives. The `log` folder of the folder is kept, links are copied as links.
pub fn put_back(from: &Path, folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_name() == "log" {
            continue;
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    copy_into(from, folder)
}

fn copy_into(from: &Path, folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let copy = folder.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(entry.path())?, &copy)?;
        } else if kind.is_dir() {
            if copy.is_dir() {
                continue;
            }
            fs::create_dir(&copy)?;
            copy_into(&entry.path(), &copy)?;
        } else {
            fs::copy(entry.path(), &copy)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
