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
