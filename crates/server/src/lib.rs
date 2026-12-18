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
    if devices.all()?.is_empty() {
        for light in first_simulated_lights() {
            devices.save(light)?;
        }
    }
    let stored = devices.all()?;
    let (lights, reports) = SimulatedLights::new(
        stored
            .iter()
            .map(|device| (device.id().clone(), device.state().value)),
    );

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
                eprintln!("ignored a device report: {error}");
            }
        }
    });

    Ok(adapter_http::router(home, feed, dashboard)
        .merge(simulator::router(lights))
        .layer(axum::middleware::from_fn(
            adapter_http::refuse_other_websites,
        )))
}

fn first_simulated_lights() -> [Device; 2] {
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
