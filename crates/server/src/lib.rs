//! Wires the adapters to the application.

mod calendar;
mod reports;
mod restore;
mod schedule;
mod simulator;

use adapter_alerts::{InvalidAddress, Ntfy};
use adapter_backups::{FolderDrive, Snapshot, TarArchiver};
use adapter_http::{Gate, LiveFeed};
use adapter_integrations::{Integrations, Launch, Timing};
use adapter_secrets::Argon2Secrets;
use adapter_sqlite::SqliteDevices;
use adapter_weather::OpenMeteo;
use application::{
    Access, Backups, Home, Storage,
    ports::{Alerts, BackupDrive, Clock, StorageFailed, WeatherService},
};
use axum::Router;
use calendar::ZonedCalendar;
use domain::{InvalidRetention, Moved, Retention, Trigger};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

pub fn retention_from(days: Option<&str>) -> Result<Retention, InvalidRetention> {
    match days {
        None => Ok(Retention::DEFAULT),
        Some(days) => Retention::new(days.parse().map_err(|_| InvalidRetention)?),
    }
}

/// The items of a list written between commas, such as an environment variable.
fn listed(list: Option<&str>) -> impl Iterator<Item = &str> {
    list.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
}

pub fn own_names_from(names: Option<&str>) -> Vec<String> {
    listed(names).map(str::to_ascii_lowercase).collect()
}

/// Where nightly backups go, if anywhere: Docker Compose passes an unset variable as empty.
pub fn backups_from(folder: Option<&str>) -> Option<PathBuf> {
    folder
        .map(str::trim)
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
}

pub fn folders_from(folders: Option<&str>) -> Vec<PathBuf> {
    listed(folders).map(PathBuf::from).collect()
}

pub struct Settings {
    pub dashboard: PathBuf,
    pub database: PathBuf,
    pub integrations: PathBuf,
    pub retention: Retention,
    pub own_names: Vec<String>,
    pub behind_https: bool,
    pub launch: Launch,
    pub alerts: Option<Arc<dyn Alerts>>,
    pub weather: Option<Arc<dyn WeatherService>>,
    /// Where nightly backups go, a folder the home never creates, so an unplugged drive is noticed.
    pub backups: Option<PathBuf>,
    /// More folders a backup holds, such as Zigbee2MQTT's.
    pub backup_folders: Vec<PathBuf>,
}

pub fn alerts_from(
    address: Option<&str>,
    token: Option<&str>,
) -> Result<Option<Arc<dyn Alerts>>, InvalidAddress> {
    let Some(address) = address.filter(|address| !address.is_empty()) else {
        return Ok(None);
    };
    Ok(Some(Arc::new(Ntfy::at(address, token)?)))
}

pub fn weather_from(
    address: Option<&str>,
) -> Result<Option<Arc<dyn WeatherService>>, adapter_weather::InvalidAddress> {
    match address.map(str::trim) {
        None | Some("") => Ok(None),
        Some(address) => Ok(Some(Arc::new(OpenMeteo::at(address)?))),
    }
}

pub struct Started {
    pub router: Router,
    pub integrations: Vec<String>,
}

pub fn launch_from(sandbox: Option<&str>, launcher: PathBuf) -> Result<Launch, String> {
    match sandbox.map(str::trim) {
        None | Some("on") => Ok(Launch::Sandboxed { launcher }),
        Some("off") => Ok(Launch::Unsandboxed),
        Some(other) => Err(format!("HOME_PLATFORM_SANDBOX is on or off, not {other}")),
    }
}

pub fn behind_https_from(https: Option<&str>) -> bool {
    matches!(https.map(str::trim), Some("true" | "1" | "yes"))
}

fn access_to(devices: &SqliteDevices) -> Access {
    Access::new(
        Arc::new(devices.keys()),
        Arc::new(Argon2Secrets),
        Arc::new(SystemClock),
    )
}

pub fn forget_password(database: &Path) -> Result<(), StorageFailed> {
    access_to(&SqliteDevices::open(database)?).forget_password()
}

pub use restore::{RestoreRefused, Restored, restore};

pub fn app(settings: &Settings) -> Result<Started, StorageFailed> {
    let retention = settings.retention;
    let devices = SqliteDevices::open(&settings.database)?;
    let gate = Gate::new(Arc::new(access_to(&devices)), settings.behind_https);
    let (reported, mut heard) = tokio::sync::mpsc::unbounded_channel();
    let integrations = Integrations::start(
        &settings.integrations,
        &integration_data_of(settings),
        Timing::DEFAULT,
        settings.launch.clone(),
        move |report| {
            let _ = reported.send(report);
        },
    );
    let feed = LiveFeed::default();
    let backups = backups_of(settings, devices.clone());
    let storage = Storage {
        automations: Arc::new(devices.automations()),
        place: Arc::new(devices.place()),
        history: Arc::new(devices.history()),
        scenes: Arc::new(devices.scenes()),
        devices: Arc::new(devices),
    };
    let home = Home::new(
        Arc::new(integrations.clone()),
        storage,
        Arc::new(feed.clone()),
        Arc::new(SystemClock),
        Arc::new(ZonedCalendar),
    );
    let home = Arc::new(
        home.with_alerts(settings.alerts.clone())
            .with_backups(backups)
            .with_weather(settings.weather.clone()),
    );

    schedule::forget_old_history(&home, SystemTime::now(), retention);
    let scheduled = home.clone();
    tokio::spawn(schedule::every_minute(SystemTime::now, move |at| {
        let home = scheduled.clone();
        async move { schedule::tick(&home, at, retention).await }
    }));

    let listener = home.clone();
    tokio::spawn(async move {
        while let Some(report) = heard.recv().await {
            reports::hear(&listener, report);
        }
    });

    let names = integrations.names().to_vec();
    let simulator = simulator::router(integrations, home.clone(), retention).route_layer(
        axum::middleware::from_fn_with_state(gate.clone(), adapter_http::require_session),
    );
    let router = adapter_http::router(home, feed, gate, &settings.dashboard)
        .merge(simulator)
        .layer(axum::middleware::from_fn_with_state(
            adapter_http::OwnNames::new(settings.own_names.clone()),
            adapter_http::refuse_other_websites,
        ));
    Ok(Started {
        router,
        integrations: names,
    })
}

fn archiver_of(settings: &Settings, devices: SqliteDevices) -> TarArchiver {
    let snapshot: Snapshot = Box::new(move |file| {
        devices
            .snapshot_into(file)
            .map_err(|StorageFailed(reason)| reason)
    });
    TarArchiver::new(
        snapshot,
        integration_data_of(settings),
        settings.backup_folders.clone(),
    )
}

fn integration_data_of(settings: &Settings) -> PathBuf {
    settings.database.with_file_name("integration-data")
}

fn backups_of(settings: &Settings, devices: SqliteDevices) -> Backups {
    let archiver = archiver_of(settings, devices);
    let drive = settings
        .backups
        .clone()
        .map(|folder| Arc::new(FolderDrive::new(folder)) as Arc<dyn BackupDrive>);
    Backups::new(Arc::new(archiver), drive)
}

pub(crate) async fn run_automations(home: Arc<Home>, happened: Trigger) {
    for failure in home.run_automations(&happened).await {
        eprintln!("an automation failed: {failure}");
    }
}

pub(crate) async fn run_crossed_automations(home: Arc<Home>, moved: Moved) {
    for failure in home.run_crossed_automations(&moved).await {
        eprintln!("an automation failed: {failure}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_it_answers_to_are_listed_between_commas_whatever_their_case() {
        assert_eq!(own_names_from(None), Vec::<String>::new());
        assert_eq!(own_names_from(Some("")), Vec::<String>::new());
        assert_eq!(
            own_names_from(Some(" raspberrypi.local, Home.LAN ,,")),
            ["raspberrypi.local", "home.lan"]
        );
    }

    #[test]
    fn backups_go_to_a_folder_only_when_told_one() {
        assert_eq!(backups_from(None), None);
        assert_eq!(backups_from(Some("")), None);
        assert_eq!(backups_from(Some("  ")), None);
        assert_eq!(
            backups_from(Some(" /backups/home-platform ")),
            Some(PathBuf::from("/backups/home-platform"))
        );
    }

    #[test]
    fn more_folders_to_back_up_are_listed_between_commas() {
        assert_eq!(folders_from(None), Vec::<PathBuf>::new());
        assert_eq!(
            folders_from(Some("/backed-up/zigbee2mqtt, ,/srv/Notes ")),
            [
                PathBuf::from("/backed-up/zigbee2mqtt"),
                PathBuf::from("/srv/Notes")
            ]
        );
    }

    #[test]
    fn alerts_are_sent_only_when_told_where() {
        let sent = |address| alerts_from(address, Some("")).map(|alerts| alerts.is_some());
        assert_eq!(sent(None), Ok(false));
        assert_eq!(sent(Some("")), Ok(false));
        assert_eq!(sent(Some("https://ntfy.sh/my-home")), Ok(true));
        assert_eq!(sent(Some("ntfy.sh")), Err(InvalidAddress));
    }

    #[test]
    fn the_weather_is_asked_only_when_told_where() {
        let asked = |address| weather_from(address).map(|weather| weather.is_some());
        assert_eq!(asked(None), Ok(false));
        assert_eq!(asked(Some(" ")), Ok(false));
        assert_eq!(asked(Some("https://api.open-meteo.com")), Ok(true));
        assert_eq!(asked(Some("on")), Err(adapter_weather::InvalidAddress));
    }

    #[test]
    fn integrations_are_sandboxed_unless_told_off() {
        let launcher = PathBuf::from("/usr/local/bin/server");
        let sandboxed = Ok(Launch::Sandboxed {
            launcher: launcher.clone(),
        });

        assert_eq!(launch_from(None, launcher.clone()), sandboxed);
        assert_eq!(launch_from(Some("on"), launcher.clone()), sandboxed);
        assert_eq!(
            launch_from(Some(" off "), launcher.clone()),
            Ok(Launch::Unsandboxed)
        );
        assert_eq!(
            launch_from(Some("no"), launcher),
            Err("HOME_PLATFORM_SANDBOX is on or off, not no".into())
        );
    }

    #[test]
    fn it_is_behind_https_only_when_told_so() {
        for https in ["true", "1", "yes", " true "] {
            assert!(behind_https_from(Some(https)), "{https}");
        }
        for https in [None, Some("false"), Some("0"), Some(""), Some("TRUE-ish")] {
            assert!(!behind_https_from(https), "{https:?}");
        }
    }

    #[test]
    fn history_is_kept_30_days_unless_told_a_number_of_days_it_accepts() {
        assert_eq!(retention_from(None), Ok(Retention::DEFAULT));
        assert_eq!(retention_from(Some("7")), Retention::new(7));
        for days in ["0", "3651", "70000", "-1", "a month", ""] {
            assert_eq!(retention_from(Some(days)), Err(InvalidRetention), "{days}");
        }
    }
}
