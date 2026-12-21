//! Wires the adapters to the application.

mod simulator;

use adapter_http::LiveFeed;
use adapter_simulated::SimulatedLights;
use adapter_sqlite::SqliteDevices;
use application::{
    Home,
    ports::{Clock, DeviceRepository, StorageFailed},
};
use axum::Router;
use domain::{Brightness, Device, DeviceId, LightValue, OnOff, State};
use std::{path::Path, sync::Arc, thread, time::SystemTime};

struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

pub fn app(dashboard: &Path, database: &Path) -> Result<Router, StorageFailed> {
    let devices = SqliteDevices::open(database)?;
    for light in simulated_lights() {
        if devices.find(light.id())?.is_none() {
            devices.save(light)?;
        }
    }
    let (lights, reports) = SimulatedLights::new(simulated_states(&devices.all()?));

    let lights = Arc::new(lights);
    let feed = LiveFeed::default();
    let home = Arc::new(Home::new(
        lights.clone(),
        Arc::new(devices),
        Arc::new(feed.clone()),
        Arc::new(SystemClock),
    ));

    let recorder = home.clone();
    thread::spawn(move || {
        for (id, value) in reports {
            if let Err(error) = recorder.record_state(&id, value) {
                eprintln!("could not record a device report: {error}");
            }
        }
    });

    Ok(adapter_http::router(home, feed, dashboard)
        .merge(simulator::router(lights))
        .layer(axum::middleware::from_fn(
            adapter_http::refuse_other_websites,
        )))
}

fn simulated_states(stored: &[Device]) -> Vec<(DeviceId, LightValue)> {
    let simulated = simulated_lights().map(|light| light.id().clone());
    stored
        .iter()
        .filter(|device| simulated.contains(device.id()))
        .map(|device| (device.id().clone(), device.state().value))
        .collect()
}

fn simulated_lights() -> [Device; 2] {
    let light = |id, name, brightness| {
        let value = LightValue {
            on_off: OnOff::Off,
            brightness,
        };
        let reported_at = SystemClock.now();
        Device::new(DeviceId::new(id), name, State { value, reported_at })
    };
    [
        light("kitchen", "Kitchen", None),
        light("living-room", "Living room", Some(Brightness::FULL)),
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
        let living_room = Device::new(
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

        let _app = app(Path::new("no-dashboard-files"), &database).unwrap();

        let stored = SqliteDevices::open(&database).unwrap().all().unwrap();
        let ids: Vec<_> = stored.iter().map(|device| device.id().as_str()).collect();
        assert_eq!(ids, ["kitchen", "living-room"]);
        assert_eq!(stored[1], living_room);
    }

    #[test]
    fn only_the_simulated_lights_are_simulated_from_their_stored_state() {
        let stored_light = |id: &str, on_off| {
            let value = LightValue {
                on_off,
                brightness: None,
            };
            let reported_at = SystemTime::UNIX_EPOCH;
            Device::new(DeviceId::new(id), id, State { value, reported_at })
        };
        let stored = [
            stored_light("attic", OnOff::On),
            stored_light("kitchen", OnOff::On),
        ];

        let simulated: Vec<_> = simulated_states(&stored)
            .into_iter()
            .map(|(id, value)| (id.as_str().to_owned(), value.on_off))
            .collect();

        assert_eq!(simulated, [("kitchen".to_owned(), OnOff::On)]);
    }
}
