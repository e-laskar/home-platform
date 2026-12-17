//! Business rules. No I/O and no dependency on other project crates.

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

/// Value of the `OnOff` capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnOff {
    On,
    Off,
}

/// Value of the `Brightness` capability, from 1% to 100%. Off is `OnOff::Off`, not 0%.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Brightness(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidBrightness;

impl Brightness {
    pub const FULL: Self = Self(100);

    pub fn new(percent: i64) -> Result<Self, InvalidBrightness> {
        match u8::try_from(percent) {
            Ok(percent @ 1..=100) => Ok(Self(percent)),
            _ => Err(InvalidBrightness),
        }
    }

    pub fn percent(self) -> u8 {
        self.0
    }
}

/// What a light reports about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightValue {
    pub on_off: OnOff,
    /// `None` if the light cannot be dimmed.
    pub brightness: Option<Brightness>,
}

/// Last known value of a device, and when the device reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    pub value: LightValue,
    pub reported_at: SystemTime,
}

/// A request to change a device. It may fail, so it never changes state itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    TurnOn,
    TurnOff,
    /// Also turns the light on.
    SetBrightness(Brightness),
}

/// A fact that already happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    StateChanged { device: DeviceId, state: State },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    id: DeviceId,
    name: String,
    state: State,
}

impl Device {
    pub fn new(id: DeviceId, name: impl Into<String>, state: State) -> Self {
        Self {
            id,
            name: name.into(),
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
            Command::SetBrightness(_) => self.state.value.brightness.is_some(),
        }
    }

    /// Records what the device reported. Returns an event only if the value changed.
    pub fn record(&mut self, reported: State) -> Option<Event> {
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

    #[test]
    fn brightness_goes_from_1_to_100_percent() {
        for percent in [1, 100] {
            let brightness = Brightness::new(percent).unwrap();
            assert_eq!(i64::from(brightness.percent()), percent);
        }
        for percent in [-1, 0, 101, 256 + 50] {
            assert_eq!(Brightness::new(percent), Err(InvalidBrightness));
        }
    }

    #[test]
    fn only_a_light_with_brightness_can_be_dimmed() {
        let dim = Command::SetBrightness(Brightness::FULL);
        let mut light = kitchen();
        assert!(light.supports(Command::TurnOn) && light.supports(Command::TurnOff));
        assert!(!light.supports(dim));

        let mut dimmable = at(1, OnOff::Off);
        dimmable.value.brightness = Some(Brightness::FULL);
        light.record(dimmable);

        assert!(light.supports(dim));
    }
}
