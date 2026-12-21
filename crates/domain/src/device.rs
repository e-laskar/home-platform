use crate::{Brightness, Command, CommandRequest, Event, LightValue, Refusal};
use std::{fmt, time::SystemTime};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidName;

impl fmt::Display for InvalidName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "A name must have between 1 and {MAX_NAME_LENGTH} characters"
        )
    }
}

impl std::error::Error for InvalidName {}

const MAX_NAME_LENGTH: usize = 40;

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

    pub fn rename(&mut self, name: &str) -> Result<Option<Event>, InvalidName> {
        let name = name.trim();
        if !(1..=MAX_NAME_LENGTH).contains(&name.chars().count()) {
            return Err(InvalidName);
        }
        if name == self.name {
            return Ok(None);
        }
        self.name = name.to_owned();
        Ok(Some(Event::Renamed {
            device: self.id.clone(),
            name: self.name.clone(),
        }))
    }

    pub fn command_for(&self, request: CommandRequest) -> Result<Command, Refusal> {
        match request {
            CommandRequest::TurnOn => Ok(Command::TurnOn),
            CommandRequest::TurnOff => Ok(Command::TurnOff),
            CommandRequest::SetBrightness { .. } if !self.dimmable => Err(Refusal::NotSupported),
            CommandRequest::SetBrightness { percent } => Brightness::new(percent)
                .map(Command::SetBrightness)
                .map_err(Refusal::InvalidBrightness),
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
    use crate::{InvalidBrightness, InvalidName, OnOff};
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

    fn dim_to(percent: i64) -> CommandRequest {
        CommandRequest::SetBrightness { percent }
    }

    #[test]
    fn only_a_light_created_with_a_brightness_can_be_dimmed() {
        let light = kitchen();
        assert_eq!(
            light.command_for(CommandRequest::TurnOn),
            Ok(Command::TurnOn)
        );
        assert_eq!(
            light.command_for(CommandRequest::TurnOff),
            Ok(Command::TurnOff)
        );
        assert_eq!(light.command_for(dim_to(40)), Err(Refusal::NotSupported));

        let forty = Command::SetBrightness(Brightness::new(40).unwrap());
        assert_eq!(living_room().command_for(dim_to(40)), Ok(forty));
    }

    #[test]
    fn a_light_says_it_cannot_be_dimmed_before_checking_the_brightness() {
        let out_of_range = Err(Refusal::InvalidBrightness(InvalidBrightness));
        assert_eq!(
            kitchen().command_for(dim_to(150)),
            Err(Refusal::NotSupported)
        );
        assert_eq!(living_room().command_for(dim_to(150)), out_of_range);
    }

    #[test]
    fn a_dimmable_light_keeps_its_brightness_when_a_report_leaves_it_out() {
        let mut light = living_room();

        light.record(dimmed(at(1, OnOff::On), 40));
        light.record(at(2, OnOff::Off));

        assert_eq!(light.state(), dimmed(at(2, OnOff::Off), 40));
        assert!(light.command_for(dim_to(100)).is_ok());
    }

    #[test]
    fn a_light_that_cannot_be_dimmed_ignores_a_reported_brightness() {
        let mut light = kitchen();

        let event = light.record(dimmed(at(1, OnOff::Off), 40));

        assert_eq!(light.state(), at(1, OnOff::Off));
        assert_eq!(event, None);
        assert_eq!(light.command_for(dim_to(100)), Err(Refusal::NotSupported));
    }

    #[test]
    fn a_rename_keeps_the_name_without_its_surrounding_spaces_and_produces_an_event() {
        let mut light = kitchen();

        let event = light.rename("  Pantry ");

        assert_eq!(light.name(), "Pantry");
        let renamed = Event::Renamed {
            device: DeviceId::new("kitchen"),
            name: "Pantry".into(),
        };
        assert_eq!(event, Ok(Some(renamed)));
    }

    #[test]
    fn keeping_the_same_name_produces_no_event() {
        let mut light = kitchen();

        assert_eq!(light.rename("Kitchen "), Ok(None));
        assert_eq!(light.name(), "Kitchen");
    }

    #[test]
    fn a_name_has_between_1_and_40_characters() {
        let forty = "é".repeat(40);
        let mut light = kitchen();
        assert!(light.rename(&forty).is_ok());
        assert_eq!(light.name(), forty);

        for refused in ["", "   ", &"é".repeat(41)] {
            let mut light = kitchen();
            assert_eq!(light.rename(refused), Err(InvalidName));
            assert_eq!(light.name(), "Kitchen");
        }
        assert_eq!(
            InvalidName.to_string(),
            "A name must have between 1 and 40 characters"
        );
    }
}
