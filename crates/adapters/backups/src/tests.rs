use super::*;
use std::{io::Read, os::unix::fs::PermissionsExt};
use tempfile::TempDir;

fn unpacked(archive: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    archive
        .entries()
        .unwrap()
        .map(|entry| {
            let mut entry = entry.unwrap();
            let name = entry.path().unwrap().display().to_string();
            let mut content = Vec::new();
            entry.read_to_end(&mut content).unwrap();
            (name, content)
        })
        .collect()
}

fn names(archive: &[u8]) -> Vec<String> {
    unpacked(archive)
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

fn snapshot_of(content: &'static str) -> Snapshot {
    Box::new(move |file| {
        fs::write(file, content).map_err(|error| error.to_string())?;
        Ok(16)
    })
}

#[test]
fn an_archive_holds_a_manifest_the_database_and_the_folders() {
    let home = TempDir::new().unwrap();
    let data = home.path().join("integration-data");
    fs::create_dir_all(data.join("simulated")).unwrap();
    fs::write(data.join("simulated/lights.json"), "{}").unwrap();
    let zigbee = home.path().join("zigbee2mqtt");
    fs::create_dir_all(zigbee.join("log/2026-12-22")).unwrap();
    fs::create_dir_all(zigbee.join("nested/log")).unwrap();
    fs::write(zigbee.join("configuration.yaml"), "network_key: [1]").unwrap();
    fs::write(zigbee.join("log/2026-12-22/log.txt"), "noise").unwrap();
    fs::write(zigbee.join("nested/log/kept.txt"), "kept").unwrap();
    std::os::unix::fs::symlink("/etc/passwd", zigbee.join("link")).unwrap();
    let archiver = TarArchiver::new(snapshot_of("the database"), data, vec![zigbee]);

    let archive = archiver
        .archive(UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000))
        .unwrap();

    let files = unpacked(&archive);
    assert_eq!(
        names(&archive),
        [
            "manifest.json",
            "home-platform.db",
            "integration-data",
            "integration-data/simulated",
            "integration-data/simulated/lights.json",
            "folders/zigbee2mqtt",
            "folders/zigbee2mqtt/configuration.yaml",
            "folders/zigbee2mqtt/link",
            "folders/zigbee2mqtt/nested",
            "folders/zigbee2mqtt/nested/log",
            "folders/zigbee2mqtt/nested/log/kept.txt",
        ]
    );
    let manifest: serde_json::Value = serde_json::from_slice(&files[0].1).unwrap();
    assert_eq!(
        manifest,
        serde_json::json!({ "format": 1, "schema": 16, "madeAt": 1_800_000_000 })
    );
    assert_eq!(files[1].1, b"the database");
    assert_eq!(files[6].1, b"network_key: [1]");
    assert!(
        files[7].1.is_empty(),
        "a link is kept as a link, not followed"
    );
}

#[test]
fn an_archive_without_integration_data_holds_the_database() {
    let home = TempDir::new().unwrap();
    let archiver = TarArchiver::new(snapshot_of("db"), home.path().join("absent"), Vec::new());

    let archive = archiver.archive(UNIX_EPOCH).unwrap();

    assert_eq!(names(&archive), ["manifest.json", "home-platform.db"]);
}

#[test]
fn an_archive_fails_with_the_reason() {
    let home = TempDir::new().unwrap();
    let failing: Snapshot = Box::new(|_| Err("disk is full".into()));
    let archiver = TarArchiver::new(failing, home.path().join("absent"), Vec::new());
    assert_eq!(
        archiver.archive(UNIX_EPOCH),
        Err(BackupFailed(
            "cannot copy the database: disk is full".into()
        ))
    );

    let missing = home.path().join("zigbee2mqtt");
    let archiver = TarArchiver::new(
        snapshot_of("db"),
        home.path().join("absent"),
        vec![missing.clone()],
    );
    assert_eq!(
        archiver.archive(UNIX_EPOCH),
        Err(BackupFailed(format!(
            "the folder {} is missing",
            missing.display()
        )))
    );

    let archiver = TarArchiver::new(
        snapshot_of("db"),
        home.path().join("absent"),
        vec![PathBuf::from("/")],
    );
    assert_eq!(
        archiver.archive(UNIX_EPOCH),
        Err(BackupFailed("cannot back up /".into()))
    );
}

#[test]
fn an_unreadable_file_fails_the_archive_and_says_which() {
    if nix_is_root() {
        return;
    }
    let home = TempDir::new().unwrap();
    let zigbee = home.path().join("zigbee2mqtt");
    fs::create_dir(&zigbee).unwrap();
    let secret = zigbee.join("secret.yaml");
    fs::write(&secret, "key").unwrap();
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o000)).unwrap();
    let archiver = TarArchiver::new(snapshot_of("db"), home.path().join("absent"), vec![zigbee]);

    let BackupFailed(reason) = archiver.archive(UNIX_EPOCH).unwrap_err();

    assert!(
        reason.starts_with(&format!("cannot read {}: ", secret.display())),
        "{reason}"
    );
}

fn nix_is_root() -> bool {
    fs::metadata("/proc/self").is_ok_and(|me| std::os::unix::fs::MetadataExt::uid(&me) == 0)
}

#[test]
fn a_drive_keeps_lists_and_forgets_backups() {
    let drive_folder = TempDir::new().unwrap();
    let drive = FolderDrive::new(drive_folder.path().to_owned());

    drive.keep("home-2026-12-22.tar.gz", b"archive").unwrap();
    drive.keep("home-2026-12-21.tar.gz", b"older").unwrap();
    drive.keep("home-2026-12-22.tar.gz", b"again").unwrap();

    assert_eq!(
        drive.files().unwrap(),
        ["home-2026-12-21.tar.gz", "home-2026-12-22.tar.gz"]
    );
    assert_eq!(
        fs::read(drive_folder.path().join("home-2026-12-22.tar.gz")).unwrap(),
        b"again"
    );
    drive.forget("home-2026-12-21.tar.gz").unwrap();
    assert_eq!(drive.files().unwrap(), ["home-2026-12-22.tar.gz"]);
}

#[test]
fn an_unplugged_drive_is_noticed_and_its_folder_never_created() {
    let drive_folder = TempDir::new().unwrap();
    let folder = drive_folder.path().join("home");
    let drive = FolderDrive::new(folder.clone());
    let missing = BackupFailed(MISSING.into());

    assert_eq!(drive.files(), Err(missing.clone()));
    assert_eq!(
        drive.keep("home-2026-12-22.tar.gz", b"archive"),
        Err(missing.clone())
    );
    assert_eq!(drive.forget("home-2026-12-22.tar.gz"), Err(missing));
    assert!(!folder.exists());
}

#[test]
fn other_failures_say_what_failed() {
    let drive_folder = TempDir::new().unwrap();
    let drive = FolderDrive::new(drive_folder.path().to_owned());

    let BackupFailed(reason) = drive.forget("home-2026-12-22.tar.gz").unwrap_err();
    assert!(
        reason.starts_with("cannot delete home-2026-12-22.tar.gz: "),
        "{reason}"
    );

    fs::create_dir(drive_folder.path().join("home-2026-12-22.tar.gz")).unwrap();
    let BackupFailed(reason) = drive
        .keep("home-2026-12-22.tar.gz", b"archive")
        .unwrap_err();
    assert!(
        reason.starts_with("cannot write home-2026-12-22.tar.gz: "),
        "{reason}"
    );
    assert_eq!(
        drive.files().unwrap(),
        ["home-2026-12-22.tar.gz"],
        "no partial file is left behind"
    );
}

fn backup_with(manifest: &str, files: &[(&str, &str)]) -> Vec<u8> {
    let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
    for (name, content) in [("manifest.json", manifest)].iter().chain(files) {
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        archive
            .append_data(&mut header, name, content.as_bytes())
            .unwrap();
    }
    archive.into_inner().unwrap().finish().unwrap()
}

fn unpacking(backup: &[u8]) -> (Result<Manifest, Unpacking>, TempDir) {
    let folder = TempDir::new().unwrap();
    let file = folder.path().join("home.tar.gz");
    fs::write(&file, backup).unwrap();
    let into = folder.path().join("unpacked");
    fs::create_dir(&into).unwrap();
    (unpack(&file, &into), folder)
}

#[test]
fn a_backup_is_unpacked_as_it_was_made() {
    let home = TempDir::new().unwrap();
    let data = home.path().join("integration-data");
    fs::create_dir_all(data.join("simulated")).unwrap();
    fs::write(data.join("simulated/lights.json"), "{}").unwrap();
    let archiver = TarArchiver::new(snapshot_of("the database"), data, vec![]);
    let backup = archiver.archive(UNIX_EPOCH).unwrap();

    let (manifest, folder) = unpacking(&backup);

    assert_eq!(
        manifest,
        Ok(Manifest {
            format: FORMAT,
            schema: 16
        })
    );
    let unpacked = folder.path().join("unpacked");
    let database = fs::read_to_string(unpacked.join("home-platform.db")).unwrap();
    assert_eq!(database, "the database");
    let lights = fs::read_to_string(unpacked.join("integration-data/simulated/lights.json"));
    assert_eq!(lights.unwrap(), "{}");
}

#[test]
fn a_backup_in_a_newer_format_is_refused() {
    let manifest = r#"{"format":2,"schema":16}"#;
    let backup = backup_with(manifest, &[("home-platform.db", "")]);
    assert_eq!(unpacking(&backup).0, Err(Unpacking::Newer));
    let manifest = r#"{"format":1,"schema":16}"#;
    let backup = backup_with(manifest, &[("home-platform.db", "")]);
    assert_eq!(
        unpacking(&backup).0,
        Ok(Manifest {
            format: 1,
            schema: 16
        })
    );
}

#[test]
fn a_damaged_backup_says_why() {
    let damaged = |backup: &[u8]| match unpacking(backup).0 {
        Err(Unpacking::Damaged(reason)) => reason,
        other => panic!("{other:?}"),
    };
    let whole = backup_with(r#"{"format":1,"schema":16}"#, &[("home-platform.db", "x")]);
    assert!(!damaged(&whole[..whole.len() / 2]).is_empty());
    assert!(!damaged(b"not a backup").is_empty());
    assert_eq!(
        damaged(&backup_with(r#"{"format":1,"schema":16}"#, &[])),
        "it has no database"
    );
    let without_manifest = {
        let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
        archive.append_dir("folders", ".").unwrap();
        archive.into_inner().unwrap().finish().unwrap()
    };
    assert_eq!(damaged(&without_manifest), "it has no manifest");
    let database = [("home-platform.db", "x")];
    assert_eq!(
        damaged(&backup_with("{", &database)),
        "its manifest cannot be read"
    );
    let no_schema = backup_with(r#"{"format":1}"#, &database);
    assert_eq!(damaged(&no_schema), "its manifest has no schema");
    let huge = backup_with(r#"{"format":1,"schema":4294967296}"#, &database);
    assert_eq!(damaged(&huge), "its manifest has no schema");
    let no_format = backup_with(r#"{"schema":1}"#, &database);
    assert_eq!(damaged(&no_format), "its manifest has no format");
}

#[test]
fn a_backup_that_cannot_be_read_says_which() {
    let folder = TempDir::new().unwrap();
    let missing = folder.path().join("missing.tar.gz");
    match unpack(&missing, folder.path()) {
        Err(Unpacking::Failed(reason)) => {
            assert!(reason.starts_with(&format!("cannot read {}: ", missing.display())))
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn putting_a_folder_back_replaces_what_it_holds_but_its_logs() {
    let folders = TempDir::new().unwrap();
    let from = folders.path().join("from");
    fs::create_dir_all(from.join("devices")).unwrap();
    fs::write(from.join("configuration.yaml"), "network_key: [1, 2]").unwrap();
    fs::write(from.join("devices/lamp.json"), "{}").unwrap();
    std::os::unix::fs::symlink("configuration.yaml", from.join("linked.yaml")).unwrap();
    let folder = folders.path().join("zigbee2mqtt");
    fs::create_dir_all(folder.join("log/2026")).unwrap();
    fs::create_dir_all(folder.join("old")).unwrap();
    fs::write(folder.join("log/2026/log.txt"), "kept").unwrap();
    fs::write(folder.join("configuration.yaml"), "network_key: GENERATE").unwrap();
    fs::write(folder.join("state.json"), "{}").unwrap();

    put_back(&from, &folder).unwrap();

    let mut names: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["configuration.yaml", "devices", "linked.yaml", "log"]
    );
    let configuration = fs::read_to_string(folder.join("configuration.yaml")).unwrap();
    assert_eq!(configuration, "network_key: [1, 2]");
    assert_eq!(
        fs::read_to_string(folder.join("devices/lamp.json")).unwrap(),
        "{}"
    );
    assert_eq!(
        fs::read_link(folder.join("linked.yaml")).unwrap(),
        Path::new("configuration.yaml")
    );
    assert_eq!(
        fs::read_to_string(folder.join("log/2026/log.txt")).unwrap(),
        "kept"
    );
}

#[test]
fn a_folder_put_back_is_made_if_missing_and_keeps_a_log_folder_it_has() {
    let folders = TempDir::new().unwrap();
    let from = folders.path().join("from");
    fs::create_dir_all(from.join("log")).unwrap();
    fs::write(from.join("log/old.txt"), "old").unwrap();
    let folder = folders.path().join("new/zigbee2mqtt");

    put_back(&from, &folder).unwrap();
    assert_eq!(
        fs::read_to_string(folder.join("log/old.txt")).unwrap(),
        "old"
    );

    fs::write(folder.join("log/old.txt"), "newer").unwrap();
    put_back(&from, &folder).unwrap();
    assert_eq!(
        fs::read_to_string(folder.join("log/old.txt")).unwrap(),
        "newer"
    );
    assert!(put_back(&folders.path().join("missing"), &folder).is_err());
}
