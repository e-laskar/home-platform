use crate::run_automations;
use adapter_integrations::{Integrations, Report};
use adapter_simulated::SimulatedDevices;
use application::{
    Home,
    ports::{BoxFuture, DeviceGateway, NoResponse},
};
use domain::{Command, DeviceId, LightValue};
use std::sync::Arc;

pub(crate) struct Gateway {
    pub(crate) integrations: Integrations,
    pub(crate) simulated: Arc<SimulatedDevices>,
}

impl DeviceGateway for Gateway {
    fn send<'a>(
        &'a self,
        device: &'a DeviceId,
        command: Command,
    ) -> BoxFuture<'a, Result<LightValue, NoResponse>> {
        if self.integrations.owns(device) {
            self.integrations.send(device, command)
        } else {
            self.simulated.send(device, command)
        }
    }
}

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
