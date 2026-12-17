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

/// Last known value of a capability, and when the device reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    pub value: OnOff,
    pub reported_at: SystemTime,
}

/// A request to change a device. It may fail, so it never changes state itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    TurnOn,
    TurnOff,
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

    fn at(seconds: u64, value: OnOff) -> State {
        State {
            value,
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
}
