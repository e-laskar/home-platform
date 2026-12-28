use crate::{run_automations, run_crossed_automations};
use adapter_integrations::Report;
use application::Home;
use domain::Trigger;
use std::sync::Arc;

pub(crate) fn hear(home: &Arc<Home>, report: Report) {
    let heard = match report {
        Report::Announced(announcement) => home.announce(announcement).map(drop),
        Report::State(device, value) => home.record_state(&device, value).map(drop),
        Report::Pressed(button, which, press) => {
            home.record_press(&button, which.clone(), press).map(|_| {
                let happened = Trigger::Press {
                    button,
                    which,
                    press,
                };
                tokio::spawn(run_automations(home.clone(), happened));
            })
        }
        Report::Sensed(sensor, reading) => home.record_reading(&sensor, reading).map(|changed| {
            if changed {
                let happened = Trigger::Sensor { sensor, reading };
                tokio::spawn(run_automations(home.clone(), happened));
            }
        }),
        Report::Measured(device, levels) => home.record_levels(&device, levels).map(|moves| {
            for moved in moves {
                tokio::spawn(run_crossed_automations(home.clone(), moved));
            }
        }),
    };
    if let Err(error) = heard {
        eprintln!("could not record what an integration reported: {error}");
    }
}
