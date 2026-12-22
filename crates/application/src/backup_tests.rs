use super::*;
use domain::{AutomationId, Command, Date, LocalMoment, Scene, SceneId, TimeOfDay};
use ports::{
    AlertFailed, Archiver, AutomationRepository, BackupDrive, BackupFailed, BoxFuture, Calendar,
    PlaceRepository, SceneRepository,
};
use std::{
    collections::BTreeMap,
    future::Future,
    pin::pin,
    sync::atomic::{AtomicBool, Ordering},
    task::{Context, Poll, Waker},
    time::{Duration, SystemTime},
};

struct NoDevices;

impl DeviceRepository for NoDevices {
    fn all(&self) -> Result<Vec<Device>, StorageFailed> {
        Ok(Vec::new())
    }
    fn find(&self, _: &DeviceId) -> Result<Option<Device>, StorageFailed> {
        Ok(None)
    }
    fn save(&self, _: Device) -> Result<(), StorageFailed> {
        unreachable!("backups change no device")
    }
}

struct NoAutomations;

impl AutomationRepository for NoAutomations {
    fn all(&self) -> Result<Vec<(AutomationId, Automation)>, StorageFailed> {
        Ok(Vec::new())
    }
    fn add(&self, _: Automation) -> Result<AutomationId, StorageFailed> {
        unreachable!()
    }
    fn replace(&self, _: AutomationId, _: Automation) -> Result<bool, StorageFailed> {
        unreachable!()
    }
    fn remove(&self, _: AutomationId) -> Result<bool, StorageFailed> {
        unreachable!()
    }
}

struct NoScenes;

impl SceneRepository for NoScenes {
    fn all(&self) -> Result<Vec<(SceneId, Scene)>, StorageFailed> {
        Ok(Vec::new())
    }
    fn add(&self, _: Scene) -> Result<SceneId, StorageFailed> {
        unreachable!()
    }
    fn replace(&self, _: SceneId, _: Scene) -> Result<bool, StorageFailed> {
        unreachable!()
    }
    fn remove(&self, _: SceneId) -> Result<bool, StorageFailed> {
        unreachable!()
    }
}

/// The home is somewhere, or its storage fails when asked where.
struct ThePlace(Result<Option<Place>, StorageFailed>);

impl PlaceRepository for ThePlace {
    fn get(&self) -> Result<Option<Place>, StorageFailed> {
        self.0.clone()
    }
    fn set(&self, _: Place) -> Result<(), StorageFailed> {
        unreachable!()
    }
}

/// Tells the time of day as minutes after midnight, on 2026-12-22, and nothing for "Mars".
struct MinutesCalendar;

impl Calendar for MinutesCalendar {
    fn local_moment(&self, time_zone: Option<&str>, at: SystemTime) -> Option<LocalMoment> {
        if time_zone == Some("Mars") {
            return None;
        }
        let minutes = at.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs() / 60;
        Some(LocalMoment {
            date: Date::new(2026, 12, 22).unwrap(),
            time: TimeOfDay::new((minutes / 60) as u8, (minutes % 60) as u8).unwrap(),
            utc_offset_minutes: 0,
        })
    }
}

fn at(hour: u64, minute: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs((hour * 60 + minute) * 60)
}

#[derive(Default)]
struct Recorded(Mutex<Vec<Event>>);

impl EventPublisher for Recorded {
    fn publish(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

struct Clock5Past3;

impl Clock for Clock5Past3 {
    fn now(&self) -> SystemTime {
        at(3, 5)
    }
}

/// Makes archives that say when they were made, or fails.
struct FakeArchiver {
    fails: bool,
}

impl Archiver for FakeArchiver {
    fn archive(&self, made_at: SystemTime) -> Result<Vec<u8>, BackupFailed> {
        if self.fails {
            return Err(BackupFailed("cannot read zigbee2mqtt".into()));
        }
        let minutes = made_at
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            / 60;
        Ok(format!("made at minute {minutes}").into_bytes())
    }
}

#[derive(Default)]
struct MemoryDrive {
    files: Mutex<BTreeMap<String, Vec<u8>>>,
    unplugged: AtomicBool,
    refuses_to_forget: bool,
}

impl MemoryDrive {
    fn with(files: &[&str]) -> Arc<Self> {
        let drive = Self::default();
        for file in files {
            drive
                .files
                .lock()
                .unwrap()
                .insert((*file).into(), b"old".to_vec());
        }
        Arc::new(drive)
    }

    fn names(&self) -> Vec<String> {
        self.files.lock().unwrap().keys().cloned().collect()
    }

    fn plugged(&self) -> Result<(), BackupFailed> {
        if self.unplugged.load(Ordering::SeqCst) {
            Err(BackupFailed("its folder is missing".into()))
        } else {
            Ok(())
        }
    }
}

impl BackupDrive for MemoryDrive {
    fn files(&self) -> Result<Vec<String>, BackupFailed> {
        self.plugged()?;
        Ok(self.names())
    }
    fn keep(&self, file: &str, archive: &[u8]) -> Result<(), BackupFailed> {
        self.plugged()?;
        self.files
            .lock()
            .unwrap()
            .insert(file.into(), archive.to_vec());
        Ok(())
    }
    fn forget(&self, file: &str) -> Result<(), BackupFailed> {
        if self.refuses_to_forget {
            return Err(BackupFailed(format!("cannot delete {file}")));
        }
        self.files.lock().unwrap().remove(file);
        Ok(())
    }
}

#[derive(Default)]
struct Phones {
    got: Mutex<Vec<(String, String)>>,
    unreachable: bool,
}

impl Alerts for Phones {
    fn send<'a>(
        &'a self,
        title: &'a str,
        message: &'a str,
    ) -> BoxFuture<'a, Result<(), AlertFailed>> {
        self.got
            .lock()
            .unwrap()
            .push((title.into(), message.into()));
        let sent = if self.unreachable {
            Err(AlertFailed("no network".into()))
        } else {
            Ok(())
        };
        Box::pin(std::future::ready(sent))
    }
}

/// The fakes never wait, so a single poll is enough and no runtime is needed.
fn run<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the fakes should answer immediately"),
    }
}

struct Setup {
    archiver_fails: bool,
    drive: Option<Arc<MemoryDrive>>,
    phones: Option<Arc<Phones>>,
    place: Result<Option<Place>, StorageFailed>,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            archiver_fails: false,
            drive: Some(MemoryDrive::with(&[])),
            phones: None,
            place: Ok(None),
        }
    }
}

impl Setup {
    fn home(self) -> (Home, Arc<Recorded>) {
        let events = Arc::new(Recorded::default());
        let home = Home::new(
            Arc::new(NoDevices),
            Storage {
                devices: Arc::new(NoDevices),
                automations: Arc::new(NoAutomations),
                scenes: Arc::new(NoScenes),
                place: Arc::new(ThePlace(self.place)),
                history: Arc::new(crate::history_fake::MemoryHistory::default()),
            },
            events.clone(),
            Arc::new(Clock5Past3),
            Arc::new(MinutesCalendar),
        )
        .with_alerts(self.phones.map(|phones| phones as Arc<dyn Alerts>));
        let archiver = Arc::new(FakeArchiver {
            fails: self.archiver_fails,
        });
        let drive = self.drive.map(|drive| drive as Arc<dyn BackupDrive>);
        (home.with_backups(Backups::new(archiver, drive)), events)
    }
}

impl DeviceGateway for NoDevices {
    fn send<'a>(
        &'a self,
        _: &'a DeviceId,
        _: Command,
    ) -> BoxFuture<'a, Result<Setting, NoResponse>> {
        unreachable!("backups send no command")
    }
}

fn date(day: u8) -> Date {
    Date::new(2026, 12, day).unwrap()
}

#[test]
fn a_backup_is_made_at_three_in_the_morning_and_published() {
    let drive = MemoryDrive::with(&[]);
    let (home, events) = Setup {
        drive: Some(drive.clone()),
        ..Setup::default()
    }
    .home();

    assert!(run(home.back_up_if_due(at(2, 59))).is_empty());
    assert!(drive.names().is_empty());
    assert!(events.0.lock().unwrap().is_empty());

    assert!(run(home.back_up_if_due(at(3, 0))).is_empty());

    let kept = drive.files.lock().unwrap().clone();
    assert_eq!(
        kept,
        BTreeMap::from([(
            "home-2026-12-22.tar.gz".into(),
            b"made at minute 180".to_vec()
        )])
    );
    assert_eq!(*events.0.lock().unwrap(), [Event::BackupChanged]);
    let status = home.backup_status();
    assert_eq!(
        status,
        BackupStatus {
            drive: true,
            last_good: Some(date(22)),
            last_failure: None,
        }
    );
}

#[test]
fn only_the_newest_fourteen_backups_are_kept_and_other_files_are_left_alone() {
    let old: Vec<String> = (8..=21)
        .map(|day| format!("home-2026-12-{day:02}.tar.gz"))
        .collect();
    let mut files: Vec<&str> = old.iter().map(String::as_str).collect();
    files.push("photos.zip");
    let drive = MemoryDrive::with(&files);
    let (home, _) = Setup {
        drive: Some(drive.clone()),
        ..Setup::default()
    }
    .home();

    run(home.back_up_if_due(at(3, 0)));

    let names = drive.names();
    assert!(!names.contains(&"home-2026-12-08.tar.gz".to_owned()));
    assert!(names.contains(&"home-2026-12-09.tar.gz".to_owned()));
    assert!(names.contains(&"home-2026-12-22.tar.gz".to_owned()));
    assert!(names.contains(&"photos.zip".to_owned()));
    assert_eq!(names.len(), 15);
}

#[test]
fn a_failed_backup_is_remembered_and_sent_to_the_phones() {
    let drive = MemoryDrive::with(&["home-2026-12-21.tar.gz"]);
    let phones = Arc::new(Phones::default());
    let (home, events) = Setup {
        drive: Some(drive.clone()),
        phones: Some(phones.clone()),
        ..Setup::default()
    }
    .home();
    assert_eq!(home.backup_status().last_good, Some(date(21)));
    drive.unplugged.store(true, Ordering::SeqCst);

    let failures = run(home.back_up_if_due(at(3, 0)));

    assert_eq!(
        failures,
        [Error::BackupFailed("its folder is missing".into())]
    );
    assert_eq!(
        failures[0].to_string(),
        "The backup failed: its folder is missing"
    );
    assert_eq!(
        *phones.got.lock().unwrap(),
        [(
            "Backup".to_owned(),
            "The nightly backup failed: its folder is missing".to_owned()
        )]
    );
    assert_eq!(*events.0.lock().unwrap(), [Event::BackupChanged]);
    assert_eq!(
        home.backup_status(),
        BackupStatus {
            drive: true,
            last_good: Some(date(21)),
            last_failure: Some(BackupFailure {
                at: at(3, 0),
                reason: "its folder is missing".into(),
            }),
        }
    );

    drive.unplugged.store(false, Ordering::SeqCst);
    assert!(run(home.back_up_if_due(at(3, 0))).is_empty());
    let status = home.backup_status();
    assert_eq!(
        (status.last_good, status.last_failure),
        (Some(date(22)), None)
    );
}

#[test]
fn a_failure_is_not_sent_without_alerts_and_an_unsent_alert_is_reported_too() {
    let (home, _) = Setup {
        archiver_fails: true,
        ..Setup::default()
    }
    .home();
    assert_eq!(
        run(home.back_up_if_due(at(3, 0))),
        [Error::BackupFailed("cannot read zigbee2mqtt".into())]
    );

    let phones = Arc::new(Phones {
        unreachable: true,
        ..Phones::default()
    });
    let (home, _) = Setup {
        archiver_fails: true,
        phones: Some(phones.clone()),
        ..Setup::default()
    }
    .home();
    assert_eq!(
        run(home.back_up_if_due(at(3, 0))),
        [
            Error::BackupFailed("cannot read zigbee2mqtt".into()),
            Error::AlertFailed("no network".into())
        ]
    );
    assert_eq!(phones.got.lock().unwrap().len(), 1);
}

#[test]
fn a_failed_archive_writes_nothing() {
    let drive = MemoryDrive::with(&[]);
    let (home, _) = Setup {
        archiver_fails: true,
        drive: Some(drive.clone()),
        ..Setup::default()
    }
    .home();

    run(home.back_up_if_due(at(3, 0)));

    assert!(drive.names().is_empty());
    assert_eq!(home.backup_status().last_good, None);
}

#[test]
fn an_old_backup_that_cannot_be_deleted_is_a_failure() {
    let old: Vec<String> = (8..=21)
        .map(|day| format!("home-2026-12-{day:02}.tar.gz"))
        .collect();
    let drive = MemoryDrive {
        refuses_to_forget: true,
        ..MemoryDrive::default()
    };
    for file in &old {
        drive.files.lock().unwrap().insert(file.clone(), Vec::new());
    }
    let (home, _) = Setup {
        drive: Some(Arc::new(drive)),
        ..Setup::default()
    }
    .home();

    assert_eq!(
        run(home.back_up_if_due(at(3, 0))),
        [Error::BackupFailed(
            "cannot delete home-2026-12-08.tar.gz".into()
        )]
    );
}

#[test]
fn without_a_drive_there_are_no_nightly_backups_but_one_can_be_downloaded() {
    let (home, events) = Setup {
        drive: None,
        ..Setup::default()
    }
    .home();

    assert!(run(home.back_up_if_due(at(3, 0))).is_empty());
    assert!(events.0.lock().unwrap().is_empty());
    assert_eq!(home.backup_status(), BackupStatus::default());
    assert_eq!(
        home.archive_now(),
        Ok((
            "home-2026-12-22.tar.gz".to_owned(),
            b"made at minute 185".to_vec()
        ))
    );
}

#[test]
fn a_download_fails_if_the_archive_does() {
    let (home, _) = Setup {
        archiver_fails: true,
        ..Setup::default()
    }
    .home();
    assert_eq!(
        home.archive_now(),
        Err(Error::BackupFailed("cannot read zigbee2mqtt".into()))
    );
}

#[test]
fn a_home_without_backups_shows_none_and_downloads_none() {
    let (home, _) = Setup::default().home();
    let home = Home {
        backups: None,
        ..home
    };
    assert_eq!(home.backup_status(), BackupStatus::default());
    assert!(run(home.back_up_if_due(at(3, 0))).is_empty());
    assert_eq!(
        home.archive_now(),
        Err(Error::BackupFailed(
            "this home was started without backups".into()
        ))
    );
}

#[test]
fn an_unknown_place_or_time_zone_is_reported_and_nothing_is_written() {
    let drive = MemoryDrive::with(&[]);
    let (home, _) = Setup {
        drive: Some(drive.clone()),
        place: Err(StorageFailed("disk is full".into())),
        ..Setup::default()
    }
    .home();
    assert_eq!(
        run(home.back_up_if_due(at(3, 0))),
        [Error::StorageFailed(StorageFailed("disk is full".into()))]
    );

    let mars = Place {
        location: domain::Location::new(0.0, 0.0).unwrap(),
        time_zone: "Mars".into(),
    };
    let (home, _) = Setup {
        drive: Some(drive.clone()),
        place: Ok(Some(mars)),
        ..Setup::default()
    }
    .home();
    assert_eq!(
        run(home.back_up_if_due(at(3, 0))),
        [Error::UnknownTimeZone("Mars".into())]
    );
    assert_eq!(
        home.archive_now(),
        Err(Error::UnknownTimeZone("Mars".into()))
    );
    assert!(drive.names().is_empty());
}
