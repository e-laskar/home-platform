use crate::{Command, Event, LightValue};
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceId(String);

impl DeviceId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Last known value of a device, and when the device reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    pub value: LightValue,
    pub reported_at: SystemTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    id: DeviceId,
    name: String,
    state: State,
    dimmable: bool,
}

impl Device {
    pub fn new(id: DeviceId, name: impl Into<String>, state: State) -> Self {
        Self {
            id,
            name: name.into(),
            dimmable: state.value.brightness.is_some(),
            state,
        }
    }

    pub fn id(&self) -> &DeviceId {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// Whether the device has the capability this command needs.
    pub fn supports(&self, command: Command) -> bool {
        match command {
            Command::TurnOn | Command::TurnOff => true,
            Command::SetBrightness(_) => self.dimmable,
        }
    }

    /// Records what the device reported. Returns an event only if the value changed.
    pub fn record(&mut self, mut reported: State) -> Option<Event> {
        reported.value.brightness = if self.dimmable {
            reported.value.brightness.or(self.state.value.brightness)
        } else {
            None
        };
        let changed = self.state.value != reported.value;
        self.state = reported;
        changed.then(|| Event::StateChanged {
            device: self.id.clone(),
            state: reported,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Brightness, OnOff};
    use std::time::Duration;

    fn at(seconds: u64, on_off: OnOff) -> State {
        State {
            value: LightValue {
                on_off,
                brightness: None,
            },
            reported_at: SystemTime::UNIX_EPOCH + Duration::from_secs(seconds),
        }
    }

    fn kitchen() -> Device {
        Device::new(DeviceId::new("kitchen"), "Kitchen", at(0, OnOff::Off))
    }

    #[test]
    fn a_new_value_changes_state_and_produces_an_event() {
        let mut light = kitchen();

        let event = light.record(at(1, OnOff::On));

        assert_eq!(light.state(), at(1, OnOff::On));
        assert_eq!(
            event,
            Some(Event::StateChanged {
                device: DeviceId::new("kitchen"),
                state: at(1, OnOff::On)
            })
        );
    }

    #[test]
    fn repeating_the_same_value_refreshes_the_timestamp_without_an_event() {
        let mut light = kitchen();

        assert_eq!(light.record(at(5, OnOff::Off)), None);
        assert_eq!(light.state(), at(5, OnOff::Off));
    }

    fn dimmed(mut state: State, percent: i64) -> State {
        state.value.brightness = Some(Brightness::new(percent).unwrap());
        state
    }

    fn living_room() -> Device {
        let state = dimmed(at(0, OnOff::Off), 100);
        Device::new(DeviceId::new("living-room"), "Living room", state)
    }

    #[test]
    fn only_a_light_created_with_a_brightness_can_be_dimmed() {
        let dim = Command::SetBrightness(Brightness::FULL);
        let light = kitchen();
        assert!(light.supports(Command::TurnOn) && light.supports(Command::TurnOff));
        assert!(!light.supports(dim));

        assert!(living_room().supports(dim));
    }

    #[test]
    fn a_dimmable_light_keeps_its_brightness_when_a_report_leaves_it_out() {
        let mut light = living_room();

        light.record(dimmed(at(1, OnOff::On), 40));
        light.record(at(2, OnOff::Off));

        assert_eq!(light.state(), dimmed(at(2, OnOff::Off), 40));
        assert!(light.supports(Command::SetBrightness(Brightness::FULL)));
    }

    #[test]
    fn a_light_that_cannot_be_dimmed_ignores_a_reported_brightness() {
        let mut light = kitchen();

        let event = light.record(dimmed(at(1, OnOff::Off), 40));

        assert_eq!(light.state(), at(1, OnOff::Off));
        assert_eq!(event, None);
        assert!(!light.supports(Command::SetBrightness(Brightness::FULL)));
    }
}
