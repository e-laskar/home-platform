//! Simulated lights and buttons, for development and acceptance tests without hardware.

use application::ports::{BoxFuture, DeviceGateway, NoResponse};
use domain::{Command, DeviceId, LightValue, OnOff, Press};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Mutex, MutexGuard, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
};

/// What a device reported without being asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    Light(DeviceId, LightValue),
    Pressed(DeviceId, Press),
}

struct Light {
    value: LightValue,
    reachable: bool,
}

pub struct SimulatedDevices {
    lights: Mutex<HashMap<DeviceId, Light>>,
    buttons: HashSet<DeviceId>,
    reports: Sender<Report>,
}

impl SimulatedDevices {
    /// Creates lights with their starting values, buttons, and the channel on which they report.
    pub fn new(
        lights: impl IntoIterator<Item = (DeviceId, LightValue)>,
        buttons: impl IntoIterator<Item = DeviceId>,
    ) -> (Self, Receiver<Report>) {
        let (reports, receiver) = mpsc::channel();
        let light = |(id, value)| {
            let reachable = true;
            (id, Light { value, reachable })
        };
        let lights = Mutex::new(lights.into_iter().map(light).collect());
        let buttons = buttons.into_iter().collect();
        let devices = Self {
            lights,
            buttons,
            reports,
        };
        (devices, receiver)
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
            let _ = self.reports.send(Report::Light(id.clone(), light.value));
        }
        true
    }

    pub fn press(&self, id: &DeviceId, press: Press) -> bool {
        if !self.buttons.contains(id) {
            return false;
        }
        let _ = self.reports.send(Report::Pressed(id.clone(), press));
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

impl DeviceGateway for SimulatedDevices {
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

    fn hall_button() -> DeviceId {
        DeviceId::new("hall-button")
    }

    fn at_full(on_off: OnOff) -> LightValue {
        LightValue {
            on_off,
            brightness: Some(Brightness::FULL),
        }
    }

    #[test]
    fn a_reachable_light_confirms_commands() {
        let (lights, _) =
            SimulatedDevices::new([(kitchen(), at_full(OnOff::Off))], [hall_button()]);

        let on = lights.apply(&kitchen(), Command::TurnOn);
        assert_eq!(on, Ok(at_full(OnOff::On)));
        let off = lights.apply(&kitchen(), Command::TurnOff);
        assert_eq!(off, Ok(at_full(OnOff::Off)));
    }

    #[test]
    fn setting_the_brightness_also_turns_the_light_on() {
        let (lights, _) =
            SimulatedDevices::new([(kitchen(), at_full(OnOff::Off))], [hall_button()]);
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
        let (lights, reports) =
            SimulatedDevices::new([(kitchen(), at_full(OnOff::Off))], [hall_button()]);
        lights.set_reachable(&kitchen(), false);

        assert_eq!(lights.apply(&kitchen(), Command::TurnOn), Err(NoResponse));
        assert!(lights.switch_at_wall(&kitchen(), OnOff::On));
        assert!(reports.try_recv().is_err());
    }

    #[test]
    fn the_wall_switch_reports_the_new_value() {
        let (lights, reports) =
            SimulatedDevices::new([(kitchen(), at_full(OnOff::Off))], [hall_button()]);

        assert!(lights.switch_at_wall(&kitchen(), OnOff::On));

        let switched_on = Report::Light(kitchen(), at_full(OnOff::On));
        assert_eq!(reports.try_recv(), Ok(switched_on));
        assert!(!lights.switch_at_wall(&DeviceId::new("attic"), OnOff::On));
    }

    #[test]
    fn a_button_reports_every_press() {
        let (devices, reports) =
            SimulatedDevices::new([(kitchen(), at_full(OnOff::Off))], [hall_button()]);

        for press in [Press::Short, Press::Short, Press::Double, Press::Long] {
            assert!(devices.press(&hall_button(), press));
            assert_eq!(
                reports.try_recv(),
                Ok(Report::Pressed(hall_button(), press))
            );
        }
    }

    #[test]
    fn only_a_button_can_be_pressed() {
        let (devices, reports) =
            SimulatedDevices::new([(kitchen(), at_full(OnOff::Off))], [hall_button()]);

        assert!(!devices.press(&kitchen(), Press::Short));
        assert!(!devices.press(&DeviceId::new("attic"), Press::Short));
        assert!(reports.try_recv().is_err());
        assert_eq!(
            devices.apply(&hall_button(), Command::TurnOn),
            Err(NoResponse)
        );
    }
}
