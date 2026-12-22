use crate::run_automations;
use adapter_integrations::Report;
use application::Home;
use domain::Trigger;
use std::sync::Arc;

pub(crate) fn hear(home: &Arc<Home>, report: Report) {
    let heard = match report {
        Report::Announced(announcement) => home.announce(announcement).map(drop),
        Report::Light(device, value) => home.record_state(&device, value).map(drop),
        Report::Pressed(button, press) => home.record_press(&button, press).map(|_| {
            tokio::spawn(run_automations(
                home.clone(),
                Trigger::Press { button, press },
            ));
        }),
        Report::Sensed(sensor, reading) => home.record_reading(&sensor, reading).map(|changed| {
            if changed {
                let happened = Trigger::Sensor { sensor, reading };
                tokio::spawn(run_automations(home.clone(), happened));
            }
        }),
    };
    if let Err(error) = heard {
        eprintln!("could not record what an integration reported: {error}");
    }
}
