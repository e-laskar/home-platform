use super::*;
use adapter_integrations::Launch;
use domain::Retention;
use tempfile::TempDir;

fn settings_in(folder: &Path) -> Settings {
    Settings {
        weather: None,
        dashboard: PathBuf::from("no-dashboard"),
        database: folder.join("home.db"),
        integrations: PathBuf::from("no-integrations"),
        retention: Retention::DEFAULT,
        own_names: vec![],
        behind_https: false,
        launch: Launch::Unsandboxed,
        alerts: None,
        backups: None,
        backup_folders: vec![],
    }
}

/// Makes a home in a folder of its own, and returns a backup of it in a file.
fn backup_of(home: &Settings, file: &Path) {
    let devices = SqliteDevices::open(&home.database).unwrap();
    let archive = archiver_of(home, devices)
        .archive(SystemTime::now())
        .unwrap();
    fs::write(file, archive).unwrap();
}

struct Homes {
    _folder: TempDir,
    backup: PathBuf,
    /// The home the backup is restored into.
    home: Settings,
}

/// A backup of a home with a Zigbee2MQTT folder and what an integration keeps, and an empty
/// home to restore it into.
fn homes() -> Homes {
    let folder = TempDir::new().unwrap();
    let other = folder.path().join("other");
    fs::create_dir_all(other.join("zigbee2mqtt")).unwrap();
    fs::write(
        other.join("zigbee2mqtt/configuration.yaml"),
        "network_key: [1]",
    )
    .unwrap();
    fs::create_dir_all(other.join("integration-data/zigbee")).unwrap();
    fs::write(other.join("integration-data/zigbee/kept.json"), "{}").unwrap();
    let mut other = settings_in(&other);
    other.backup_folders = vec![folder.path().join("other/zigbee2mqtt")];
    let backup = folder.path().join("home-2026-12-21.tar.gz");
    backup_of(&other, &backup);
    let home = folder.path().join("home");
    fs::create_dir(&home).unwrap();
    let mut home = settings_in(&home);
    home.backup_folders = vec![folder.path().join("home/zigbee2mqtt")];
    Homes {
        _folder: folder,
        backup,
        home,
    }
}

fn files_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_restore_puts_back_the_database_the_integration_data_and_the_folders() {
    let Homes {
        backup,
        home,
        _folder,
    } = homes();

    let restored = restore(&home, &backup).unwrap();

    assert_eq!(
        restored,
        Restored {
            saved: None,
            folders_left: vec![]
        }
    );
    SqliteDevices::open(&home.database).unwrap();
    let kept = home
        .database
        .with_file_name("integration-data/zigbee/kept.json");
    assert_eq!(fs::read_to_string(kept).unwrap(), "{}");
    let configuration = home.backup_folders[0].join("configuration.yaml");
    assert_eq!(
        fs::read_to_string(configuration).unwrap(),
        "network_key: [1]"
    );
    assert_eq!(
        files_in(home.database.parent().unwrap()),
        ["home.db", "integration-data", "zigbee2mqtt"]
    );
}

#[test]
fn the_home_as_it_was_is_saved_on_the_drive_if_plugged_in_or_next_to_it() {
    let Homes {
        backup,
        mut home,
        _folder,
    } = homes();
    let data = home.database.parent().unwrap().to_owned();
    fs::create_dir_all(data.join("integration-data/simulated")).unwrap();
    fs::write(data.join("integration-data/simulated/old.json"), "{}").unwrap();
    fs::create_dir_all(&home.backup_folders[0]).unwrap();
    SqliteDevices::open(&home.database).unwrap();
    for journal in ["home.db-wal", "home.db-shm"] {
        fs::write(data.join(journal), "stale").unwrap();
    }
    home.backups = Some(data.join("unplugged"));

    let saved = restore(&home, &backup).unwrap().saved.unwrap();

    assert_eq!(saved.parent(), Some(data.as_path()));
    let name = saved.file_name().unwrap().to_str().unwrap();
    assert!(
        name.starts_with("before-restore-") && name.ends_with(".tar.gz"),
        "{name}"
    );
    assert_eq!(domain::BackupName::parse(name), None);
    let unpacked = TempDir::new().unwrap();
    adapter_backups::unpack(&saved, unpacked.path()).unwrap();
    assert!(
        unpacked
            .path()
            .join("integration-data/simulated/old.json")
            .is_file()
    );
    assert!(!data.join("integration-data/simulated").exists());
    assert!(!data.join("home.db-wal").exists() && !data.join("home.db-shm").exists());

    let drive = data.join("drive");
    fs::create_dir(&drive).unwrap();
    home.backups = Some(drive.clone());
    let saved = restore(&home, &backup).unwrap().saved.unwrap();
    assert_eq!(saved.parent(), Some(drive.as_path()));
    assert!(saved.is_file());
}

#[test]
fn folders_not_listed_to_back_up_are_left_and_said() {
    let Homes {
        backup,
        mut home,
        _folder,
    } = homes();
    home.backup_folders = vec![];
    let restored = restore(&home, &backup).unwrap();
    assert_eq!(restored.folders_left, ["zigbee2mqtt"]);
    assert!(!home.database.with_file_name("zigbee2mqtt").exists());
}

fn refused(home: &Settings, backup: &Path) -> RestoreRefused {
    let before = files_in(home.database.parent().unwrap());
    let refused = restore(home, backup).unwrap_err();
    assert_eq!(
        files_in(home.database.parent().unwrap()),
        before,
        "nothing changed"
    );
    refused
}

fn archive_with(manifest: serde_json::Value, database: &[u8], file: &Path) {
    let mut archive = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::default(),
    ));
    for (name, content) in [
        ("manifest.json", manifest.to_string().as_bytes()),
        (DATABASE, database),
    ] {
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        archive.append_data(&mut header, name, content).unwrap();
    }
    fs::write(file, archive.into_inner().unwrap().finish().unwrap()).unwrap();
}

#[test]
fn a_backup_with_a_newer_schema_is_refused_and_changes_nothing() {
    let Homes {
        backup,
        home,
        _folder,
    } = homes();
    SqliteDevices::open(&home.database).unwrap();
    let newer = serde_json::json!({ "format": 1, "schema": SCHEMA_VERSION + 1 });
    archive_with(newer, b"", &backup);
    assert_eq!(refused(&home, &backup), RestoreRefused::Newer);
    let newer = serde_json::json!({ "format": 2, "schema": 1 });
    archive_with(newer, b"", &backup);
    assert_eq!(refused(&home, &backup), RestoreRefused::Newer);
}

#[test]
fn a_damaged_backup_is_refused_and_changes_nothing() {
    let Homes {
        backup,
        home,
        _folder,
    } = homes();
    SqliteDevices::open(&home.database).unwrap();
    let this_version = serde_json::json!({ "format": 1, "schema": SCHEMA_VERSION });
    archive_with(
        this_version,
        b"not a database at all, not even close",
        &backup,
    );
    match refused(&home, &backup) {
        RestoreRefused::Damaged(reason) => {
            assert!(
                reason.starts_with("its database cannot be read: "),
                "{reason}"
            )
        }
        other => panic!("{other:?}"),
    }
    fs::write(&backup, b"half a backup").unwrap();
    assert!(matches!(
        refused(&home, &backup),
        RestoreRefused::Damaged(_)
    ));
    let missing = backup.with_file_name("missing.tar.gz");
    assert!(matches!(
        refused(&home, &missing),
        RestoreRefused::Failed(_)
    ));
}

#[test]
fn a_home_that_cannot_be_saved_is_not_replaced() {
    let Homes {
        backup,
        home,
        _folder,
    } = homes();
    SqliteDevices::open(&home.database).unwrap();
    match refused(&home, &backup) {
        RestoreRefused::NotSaved(reason) => {
            let folder = home.backup_folders[0].display();
            assert_eq!(reason, format!("the folder {folder} is missing"));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_new_home_that_cannot_be_restored_says_why() {
    let Homes {
        backup,
        home,
        _folder,
    } = homes();
    fs::write(&home.backup_folders[0], "a file, not a folder").unwrap();
    match restore(&home, &backup) {
        Err(RestoreRefused::Failed(reason)) => {
            let folder = home.backup_folders[0].display();
            assert!(
                reason.starts_with(&format!("cannot restore {folder}: ")),
                "{reason}"
            );
            assert!(!reason.contains("as it was"), "{reason}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_restore_that_fails_after_saving_says_where_the_home_as_it_was_is() {
    use std::os::unix::fs::PermissionsExt;
    let Homes {
        backup,
        home,
        _folder,
    } = homes();
    SqliteDevices::open(&home.database).unwrap();
    let zigbee = &home.backup_folders[0];
    fs::create_dir(zigbee).unwrap();
    fs::write(zigbee.join("state.json"), "{}").unwrap();
    fs::set_permissions(zigbee, fs::Permissions::from_mode(0o555)).unwrap();

    let failed = restore(&home, &backup);

    fs::set_permissions(zigbee, fs::Permissions::from_mode(0o755)).unwrap();
    match failed {
        Err(RestoreRefused::Failed(reason)) => {
            let data = home.database.parent().unwrap().display();
            let saved = format!(". The home as it was is in {data}/before-restore-");
            assert!(reason.contains(&saved), "{reason}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_home_without_a_folder_for_its_database_cannot_be_restored() {
    let Homes {
        backup,
        mut home,
        _folder,
    } = homes();
    home.database = PathBuf::from("/");
    assert!(matches!(
        restore(&home, &backup),
        Err(RestoreRefused::Failed(_))
    ));
    home.database = PathBuf::from("/no/such/folder/home.db");
    match restore(&home, &backup) {
        Err(RestoreRefused::Failed(reason)) => {
            assert!(
                reason.starts_with("cannot make a folder in /no/such/folder: "),
                "{reason}"
            )
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn refusals_say_what_to_do() {
    let said = |refused: RestoreRefused| refused.to_string();
    assert_eq!(
        said(RestoreRefused::Newer),
        "This backup was made by a newer version of the home: update it first"
    );
    assert_eq!(
        said(RestoreRefused::Damaged("it has no manifest".into())),
        "This backup is damaged and cannot be restored: it has no manifest"
    );
    assert_eq!(
        said(RestoreRefused::NotSaved("the folder x is missing".into())),
        "The home as it was could not be saved, so nothing was restored: the folder x is missing"
    );
    assert_eq!(
        said(RestoreRefused::Failed("cannot restore x".into())),
        "The backup could not be restored: cannot restore x"
    );
}

#[test]
fn a_journal_that_cannot_be_removed_stops_the_restore() {
    let Homes {
        backup,
        home,
        _folder,
    } = homes();
    let journal = home.database.with_file_name("home.db-wal");
    fs::create_dir_all(journal.join("not a journal")).unwrap();
    match restore(&home, &backup) {
        Err(RestoreRefused::Failed(reason)) => {
            let expected = format!("cannot remove {}: ", journal.display());
            assert!(reason.starts_with(&expected), "{reason}");
        }
        other => panic!("{other:?}"),
    }
    assert!(!home.database.exists());
}
