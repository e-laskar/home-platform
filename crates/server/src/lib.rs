//! Wires the adapters to the application.

mod calendar;
mod gateway;
mod schedule;
mod simulator;

use adapter_http::LiveFeed;
use adapter_integrations::{Integrations, Timing};
use adapter_simulated::{Report, SimulatedDevices};
use adapter_sqlite::SqliteDevices;
use application::{
    Home, Storage,
    ports::{Clock, DeviceRepository, StorageFailed},
};
use axum::Router;
use calendar::ZonedCalendar;
use domain::{
    Brightness, Device, DeviceId, InvalidRetention, Kind, LightValue, OnOff, Press, Retention,
    State,
};
use std::{path::PathBuf, sync::Arc, thread, time::SystemTime};
use tokio::runtime::Handle;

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

pub struct Settings {
    pub dashboard: PathBuf,
    pub database: PathBuf,
    pub integrations: PathBuf,
    pub retention: Retention,
}

pub struct Started {
    pub router: Router,
    pub integrations: Vec<String>,
}

pub fn app(settings: &Settings) -> Result<Started, StorageFailed> {
    let retention = settings.retention;
    let devices = SqliteDevices::open(&settings.database)?;
    for device in simulated_devices() {
        if devices.find(device.id())?.is_none() {
            devices.save(device)?;
        }
    }
    let (lights, buttons) = simulated_from(&devices.all()?);
    let (simulated, reports) = SimulatedDevices::new(lights, buttons);

    let simulated = Arc::new(simulated);
    let (integration_reports, mut heard) = tokio::sync::mpsc::unbounded_channel();
    let integrations =
        Integrations::start(&settings.integrations, Timing::DEFAULT, move |report| {
            let _ = integration_reports.send(report);
        });
    let gateway = gateway::Gateway {
        integrations: integrations.clone(),
        simulated: simulated.clone(),
    };
    let feed = LiveFeed::default();
    let storage = Storage {
        automations: Arc::new(devices.automations()),
        place: Arc::new(devices.place()),
        history: Arc::new(devices.history()),
        devices: Arc::new(devices),
    };
    let home = Arc::new(Home::new(
        Arc::new(gateway),
        storage,
        Arc::new(feed.clone()),
        Arc::new(SystemClock),
        Arc::new(ZonedCalendar),
    ));

    schedule::forget_old_history(&home, SystemTime::now(), retention);
    let scheduled = home.clone();
    tokio::spawn(schedule::every_minute(SystemTime::now, move |at| {
        let home = scheduled.clone();
        async move { schedule::tick(&home, at, retention).await }
    }));

    let listener = home.clone();
    tokio::spawn(async move {
        while let Some(report) = heard.recv().await {
            gateway::hear(&listener, report);
        }
    });

    let recorder = home.clone();
    let runtime = Handle::current();
    thread::spawn(move || {
        for report in reports {
            let recorded = match report {
                Report::Light(id, value) => recorder.record_state(&id, value),
                Report::Pressed(id, press) => {
                    let recorded = recorder.record_press(&id, press);
                    if recorded.is_ok() {
                        runtime.spawn(run_automations(recorder.clone(), id, press));
                    }
                    recorded
                }
            };
            if let Err(error) = recorded {
                eprintln!("could not record a device report: {error}");
            }
        }
    });

    let names = integrations.names().to_vec();
    let router = adapter_http::router(home.clone(), feed, &settings.dashboard)
        .merge(simulator::router(simulated, integrations, home, retention))
        .layer(axum::middleware::from_fn(
            adapter_http::refuse_other_websites,
        ));
    Ok(Started {
        router,
        integrations: names,
    })
}

pub(crate) async fn run_automations(home: Arc<Home>, button: DeviceId, press: Press) {
    for failure in home.run_automations(&button, press).await {
        eprintln!("an automation failed: {failure}");
    }
}

fn simulated_from(stored: &[Device]) -> (Vec<(DeviceId, LightValue)>, Vec<DeviceId>) {
    let simulated = simulated_devices().map(|device| device.id().clone());
    let mut lights = Vec::new();
    let mut buttons = Vec::new();
    for device in stored
        .iter()
        .filter(|device| simulated.contains(device.id()))
    {
        let id = device.id().clone();
        match device.kind() {
            Kind::Light(state) => lights.push((id, state.value)),
            Kind::Button(_) => buttons.push(id),
        }
    }
    (lights, buttons)
}

fn simulated_devices() -> [Device; 3] {
    let light = |id, name, brightness| {
        let value = LightValue {
            on_off: OnOff::Off,
            brightness,
        };
        let reported_at = SystemClock.now();
        Device::light(DeviceId::new(id), name, State { value, reported_at })
    };
    [
        light("kitchen", "Kitchen", None),
        light("living-room", "Living room", Some(Brightness::FULL)),
        Device::button(DeviceId::new("hall-button"), "Hall button", None),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[tokio::test]
    async fn a_simulated_light_missing_from_the_database_is_added_and_the_others_are_kept() {
        let folder = TempDir::new().unwrap();
        let database = folder.path().join("home.db");
        let dimmed = LightValue {
            on_off: OnOff::On,
            brightness: Some(Brightness::new(40).unwrap()),
        };
        let living_room = Device::light(
            DeviceId::new("living-room"),
            "Living room",
            State {
                value: dimmed,
                reported_at: SystemTime::UNIX_EPOCH,
            },
        );
        SqliteDevices::open(&database)
            .unwrap()
            .save(living_room.clone())
            .unwrap();

        let settings = Settings {
            dashboard: PathBuf::from("no-dashboard-files"),
            database: database.clone(),
            integrations: folder.path().join("no-integrations"),
            retention: Retention::DEFAULT,
        };
        let _app = app(&settings).unwrap();

        let stored = SqliteDevices::open(&database).unwrap().all().unwrap();
        let ids: Vec<_> = stored.iter().map(|device| device.id().as_str()).collect();
        assert_eq!(ids, ["hall-button", "kitchen", "living-room"]);
        assert_eq!(stored[2], living_room);
    }

    #[test]
    fn history_is_kept_30_days_unless_told_a_number_of_days_it_accepts() {
        assert_eq!(retention_from(None), Ok(Retention::DEFAULT));
        assert_eq!(retention_from(Some("7")), Retention::new(7));
        for days in ["0", "3651", "70000", "-1", "a month", ""] {
            assert_eq!(retention_from(Some(days)), Err(InvalidRetention), "{days}");
        }
    }

    #[test]
    fn only_the_simulated_devices_are_simulated_from_their_stored_state() {
        let stored_light = |id: &str, on_off| {
            let value = LightValue {
                on_off,
                brightness: None,
            };
            let reported_at = SystemTime::UNIX_EPOCH;
            Device::light(DeviceId::new(id), id, State { value, reported_at })
        };
        let stored_button = |id: &str| Device::button(DeviceId::new(id), id, None);
        let stored = [
            stored_light("attic", OnOff::On),
            stored_button("cellar-button"),
            stored_button("hall-button"),
            stored_light("kitchen", OnOff::On),
        ];

        let (lights, buttons) = simulated_from(&stored);

        let lights: Vec<_> = lights
            .into_iter()
            .map(|(id, value)| (id.as_str().to_owned(), value.on_off))
            .collect();
        assert_eq!(lights, [("kitchen".to_owned(), OnOff::On)]);
        assert_eq!(buttons, [DeviceId::new("hall-button")]);
    }
}
