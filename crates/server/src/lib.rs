//! Wires the adapters to the application.

mod calendar;
mod reports;
mod schedule;
mod simulator;

use adapter_http::LiveFeed;
use adapter_integrations::{Integrations, Timing};
use adapter_sqlite::SqliteDevices;
use application::{
    Home, Storage,
    ports::{Clock, StorageFailed},
};
use axum::Router;
use calendar::ZonedCalendar;
use domain::{DeviceId, InvalidRetention, Press, Retention};
use std::{path::PathBuf, sync::Arc, time::SystemTime};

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
    let (reported, mut heard) = tokio::sync::mpsc::unbounded_channel();
    let integrations = Integrations::start(
        &settings.integrations,
        &settings.database.with_file_name("integration-data"),
        Timing::DEFAULT,
        move |report| {
            let _ = reported.send(report);
        },
    );
    let feed = LiveFeed::default();
    let storage = Storage {
        automations: Arc::new(devices.automations()),
        place: Arc::new(devices.place()),
        history: Arc::new(devices.history()),
        devices: Arc::new(devices),
    };
    let home = Arc::new(Home::new(
        Arc::new(integrations.clone()),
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
            reports::hear(&listener, report);
        }
    });

    let names = integrations.names().to_vec();
    let router = adapter_http::router(home.clone(), feed, &settings.dashboard)
        .merge(simulator::router(integrations, home, retention))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_is_kept_30_days_unless_told_a_number_of_days_it_accepts() {
        assert_eq!(retention_from(None), Ok(Retention::DEFAULT));
        assert_eq!(retention_from(Some("7")), Retention::new(7));
        for days in ["0", "3651", "70000", "-1", "a month", ""] {
            assert_eq!(retention_from(Some(days)), Err(InvalidRetention), "{days}");
        }
    }
}
