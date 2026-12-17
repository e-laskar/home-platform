//! Wires the adapters to the application.

mod simulator;

use adapter_http::LiveFeed;
use adapter_memory::InMemoryDevices;
use adapter_simulated::SimulatedLights;
use application::{
    Home,
    ports::{Clock, DeviceRepository},
};
use axum::Router;
use domain::{Device, DeviceId, OnOff, State};
use std::{path::Path, sync::Arc, thread, time::SystemTime};

struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// Builds the whole platform with one simulated light, "Kitchen".
pub fn app(dashboard: &Path) -> Router {
    let kitchen = DeviceId::new("kitchen");
    let devices = InMemoryDevices::default();
    let off = State {
        value: OnOff::Off,
        reported_at: SystemClock.now(),
    };
    devices.save(Device::new(kitchen.clone(), "Kitchen", off));

    let (lights, reports) = SimulatedLights::new([kitchen]);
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

    adapter_http::router(home, feed, dashboard).merge(simulator::router(lights))
}
