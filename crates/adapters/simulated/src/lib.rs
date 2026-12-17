//! Simulated lights, for development and acceptance tests without hardware.

use application::ports::{BoxFuture, DeviceGateway, NoResponse};
use domain::{Command, DeviceId, LightValue, OnOff};
use std::{
    collections::HashMap,
    sync::{
        Mutex, MutexGuard, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
};

/// A value a light reported without being asked.
pub type Report = (DeviceId, LightValue);

struct Light {
    value: LightValue,
    reachable: bool,
}

pub struct SimulatedLights {
    lights: Mutex<HashMap<DeviceId, Light>>,
    reports: Sender<Report>,
}

impl SimulatedLights {
    /// Creates lights with their starting values, and the channel on which they report changes.
    pub fn new(
        lights: impl IntoIterator<Item = (DeviceId, LightValue)>,
    ) -> (Self, Receiver<Report>) {
        let (reports, receiver) = mpsc::channel();
        let light = |(id, value)| {
            let reachable = true;
            (id, Light { value, reachable })
        };
        let lights = Mutex::new(lights.into_iter().map(light).collect());
        (Self { lights, reports }, receiver)
    }

    /// Someone uses the physical switch. Returns false if the light does not exist.
    pub fn switch_at_wall(&self, id: &DeviceId, on_off: OnOff) -> bool {
        let mut lights = self.lock();
        let Some(light) = lights.get_mut(id) else {
            return false;
        };
        light.value.on_off = on_off;
        if light.reachable {
            // Nobody is listening only when the server is shutting down.
            let _ = self.reports.send((id.clone(), light.value));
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

    fn apply(&self, id: &DeviceId, command: Command) -> Result<LightValue, NoResponse> {
        let mut lights = self.lock();
        let light = lights
            .get_mut(id)
            .filter(|light| light.reachable)
            .ok_or(NoResponse)?;
        match command {
            Command::TurnOn => light.value.on_off = OnOff::On,
            Command::TurnOff => light.value.on_off = OnOff::Off,
            Command::SetBrightness(brightness) => {
                light.value = LightValue {
                    on_off: OnOff::On,
                    brightness: Some(brightness),
                }
            }
        }
        Ok(light.value)
    }
}

impl DeviceGateway for SimulatedLights {
    fn send<'a>(
        &'a self,
        device: &'a DeviceId,
        command: Command,
    ) -> BoxFuture<'a, Result<LightValue, NoResponse>> {
        Box::pin(async move { self.apply(device, command) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::Brightness;

    fn kitchen() -> DeviceId {
        DeviceId::new("kitchen")
    }

    fn at_full(on_off: OnOff) -> LightValue {
        LightValue {
            on_off,
            brightness: Some(Brightness::FULL),
        }
    }

    #[test]
    fn a_reachable_light_confirms_commands() {
        let (lights, _) = SimulatedLights::new([(kitchen(), at_full(OnOff::Off))]);

        let on = lights.apply(&kitchen(), Command::TurnOn);
        assert_eq!(on, Ok(at_full(OnOff::On)));
        let off = lights.apply(&kitchen(), Command::TurnOff);
        assert_eq!(off, Ok(at_full(OnOff::Off)));
    }

    #[test]
    fn setting_the_brightness_also_turns_the_light_on() {
        let (lights, _) = SimulatedLights::new([(kitchen(), at_full(OnOff::Off))]);
        let dimmed = Brightness::new(40).unwrap();

        let confirmed = lights.apply(&kitchen(), Command::SetBrightness(dimmed));

        let expected = LightValue {
            on_off: OnOff::On,
            brightness: Some(dimmed),
        };
        assert_eq!(confirmed, Ok(expected));
    }

    #[test]
    fn an_unreachable_light_neither_confirms_nor_reports() {
        let (lights, reports) = SimulatedLights::new([(kitchen(), at_full(OnOff::Off))]);
        lights.set_reachable(&kitchen(), false);

        assert_eq!(lights.apply(&kitchen(), Command::TurnOn), Err(NoResponse));
        assert!(lights.switch_at_wall(&kitchen(), OnOff::On));
        assert!(reports.try_recv().is_err());
    }

    #[test]
    fn the_wall_switch_reports_the_new_value() {
        let (lights, reports) = SimulatedLights::new([(kitchen(), at_full(OnOff::Off))]);

        assert!(lights.switch_at_wall(&kitchen(), OnOff::On));

        assert_eq!(reports.try_recv(), Ok((kitchen(), at_full(OnOff::On))));
        assert!(!lights.switch_at_wall(&DeviceId::new("attic"), OnOff::On));
    }
}
