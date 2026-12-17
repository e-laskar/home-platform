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
use domain::{Brightness, Device, DeviceId, LightValue, OnOff, State};
use std::{path::Path, sync::Arc, thread, time::SystemTime};

struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// Builds the whole platform with simulated lights: "Kitchen", and "Living room" which can be dimmed.
pub fn app(dashboard: &Path) -> Router {
    let devices = InMemoryDevices::default();
    let simulated = [
        ("kitchen", "Kitchen", None),
        ("living-room", "Living room", Some(Brightness::FULL)),
    ]
    .map(|(id, name, brightness)| {
        let id = DeviceId::new(id);
        let value = LightValue {
            on_off: OnOff::Off,
            brightness,
        };
        let reported_at = SystemClock.now();
        let device = Device::new(id.clone(), name, State { value, reported_at });
        devices.save(device).expect("memory storage never fails");
        (id, value)
    });

    let (lights, reports) = SimulatedLights::new(simulated);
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

    adapter_http::router(home, feed, dashboard)
        .merge(simulator::router(lights))
        .layer(axum::middleware::from_fn(
            adapter_http::refuse_other_websites,
        ))
}
