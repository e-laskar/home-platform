//! Simulated lights, for development and acceptance tests without hardware.

use application::ports::{BoxFuture, DeviceGateway, NoResponse};
use domain::{Command, DeviceId, OnOff};
use std::{
    collections::HashMap,
    sync::{
        Mutex, MutexGuard, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
};

/// A value a light reported without being asked.
pub type Report = (DeviceId, OnOff);

struct Light {
    value: OnOff,
    reachable: bool,
}

pub struct SimulatedLights {
    lights: Mutex<HashMap<DeviceId, Light>>,
    reports: Sender<Report>,
}

impl SimulatedLights {
    /// Creates lights that are off, and the channel on which they report changes.
    pub fn new(ids: impl IntoIterator<Item = DeviceId>) -> (Self, Receiver<Report>) {
        let (reports, receiver) = mpsc::channel();
        let light = |id| {
            let light = Light {
                value: OnOff::Off,
                reachable: true,
            };
            (id, light)
        };
        let lights = Mutex::new(ids.into_iter().map(light).collect());
        (Self { lights, reports }, receiver)
    }

    /// Someone uses the physical switch. Returns false if the light does not exist.
    pub fn switch_at_wall(&self, id: &DeviceId, value: OnOff) -> bool {
        let mut lights = self.lock();
        let Some(light) = lights.get_mut(id) else {
            return false;
        };
        light.value = value;
        if light.reachable {
            // Nobody is listening only when the server is shutting down.
            let _ = self.reports.send((id.clone(), value));
        }
        true
    }

    /// Returns false if the light does not exist.
    pub fn set_reachable(&self, id: &DeviceId, reachable: bool) -> bool {
        self.lock()
            .get_mut(id)
            .map(|light| light.reachable = reachable)
            .is_some()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<DeviceId, Light>> {
        self.lights.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn apply(&self, id: &DeviceId, command: Command) -> Result<OnOff, NoResponse> {
        let mut lights = self.lock();
        let light = lights
            .get_mut(id)
            .filter(|light| light.reachable)
            .ok_or(NoResponse)?;
        light.value = match command {
            Command::TurnOn => OnOff::On,
            Command::TurnOff => OnOff::Off,
        };
        Ok(light.value)
    }
}

impl DeviceGateway for SimulatedLights {
    fn send<'a>(
        &'a self,
        device: &'a DeviceId,
        command: Command,
    ) -> BoxFuture<'a, Result<OnOff, NoResponse>> {
        Box::pin(async move { self.apply(device, command) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kitchen() -> DeviceId {
        DeviceId::new("kitchen")
    }

    #[test]
    fn a_reachable_light_confirms_commands() {
        let (lights, _) = SimulatedLights::new([kitchen()]);

        assert_eq!(lights.apply(&kitchen(), Command::TurnOn), Ok(OnOff::On));
        assert_eq!(lights.apply(&kitchen(), Command::TurnOff), Ok(OnOff::Off));
    }

    #[test]
    fn an_unreachable_light_neither_confirms_nor_reports() {
        let (lights, reports) = SimulatedLights::new([kitchen()]);
        lights.set_reachable(&kitchen(), false);

        assert_eq!(lights.apply(&kitchen(), Command::TurnOn), Err(NoResponse));
        assert!(lights.switch_at_wall(&kitchen(), OnOff::On));
        assert!(reports.try_recv().is_err());
    }

    #[test]
    fn the_wall_switch_reports_the_new_value() {
        let (lights, reports) = SimulatedLights::new([kitchen()]);

        assert!(lights.switch_at_wall(&kitchen(), OnOff::On));

        assert_eq!(reports.try_recv(), Ok((kitchen(), OnOff::On)));
        assert!(!lights.switch_at_wall(&DeviceId::new("attic"), OnOff::On));
    }
}
