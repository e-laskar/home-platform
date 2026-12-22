use crate::run_automations;
use adapter_integrations::Report;
use application::Home;
use std::sync::Arc;

pub(crate) fn hear(home: &Arc<Home>, report: Report) {
    let heard = match report {
        Report::Announced(announcement) => home.announce(announcement).map(drop),
        Report::Light(device, value) => home.record_state(&device, value).map(drop),
        Report::Pressed(device, press) => home.record_press(&device, press).map(|_| {
            tokio::spawn(run_automations(home.clone(), device, press));
        }),
    };
    if let Err(error) = heard {
        eprintln!("could not record what an integration reported: {error}");
    }
}
