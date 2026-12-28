use crate::{
    ButtonName, Command, CommandRequest, Event, Level, Measure, Measured, OnOff, Pressed, Reading,
    Refusal, Sense, Sensed, Setting,
};
use std::{collections::BTreeMap, fmt, time::SystemTime};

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
    pub value: Setting,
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

pub fn checked_name(name: &str) -> Result<&str, InvalidName> {
    let name = name.trim();
    if (1..=MAX_NAME_LENGTH).contains(&name.chars().count()) {
        Ok(name)
    } else {
        Err(InvalidName)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Controlled(State),
    Button(Option<Pressed>),
    Sensor { sense: Sense, last: Option<Sensed> },
    Climate,
}

pub type Levels = BTreeMap<Measure, Option<Measured>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    id: DeviceId,
    name: String,
    room: Option<String>,
    kind: Kind,
    levels: Levels,
    buttons: Vec<ButtonName>,
}

impl Device {
    pub fn controlled(id: DeviceId, name: impl Into<String>, state: State) -> Self {
        Self::of_kind(id, name, Kind::Controlled(state))
    }

    pub fn button(id: DeviceId, name: impl Into<String>, last_press: Option<Pressed>) -> Self {
        Self::of_kind(id, name, Kind::Button(last_press))
    }

    pub fn sensor(
        id: DeviceId,
        name: impl Into<String>,
        sense: Sense,
        last: Option<Sensed>,
    ) -> Self {
        Self::of_kind(id, name, Kind::Sensor { sense, last })
    }

    pub fn climate(id: DeviceId, name: impl Into<String>) -> Self {
        Self::of_kind(id, name, Kind::Climate)
    }

    pub fn with_levels(self, levels: Levels) -> Self {
        Self { levels, ..self }
    }

    pub fn in_room(self, room: Option<String>) -> Self {
        Self { room, ..self }
    }

    fn of_kind(id: DeviceId, name: impl Into<String>, kind: Kind) -> Self {
        Self {
            id,
            name: name.into(),
            room: None,
            kind,
            levels: Levels::new(),
            buttons: Vec::new(),
        }
    }

    pub fn with_buttons(self, buttons: Vec<ButtonName>) -> Self {
        Self { buttons, ..self }
    }

    /// The buttons of a switch that has several, and none for a single button.
    pub fn buttons(&self) -> &[ButtonName] {
        &self.buttons
    }

    pub fn declare_buttons(&mut self, buttons: Vec<ButtonName>) -> bool {
        let changed = buttons != self.buttons;
        self.buttons = buttons;
        changed
    }

    /// Whether a press may name this button, or none for a single button.
    pub fn has_button(&self, which: Option<&ButtonName>) -> bool {
        match which {
            Some(which) => self.buttons.contains(which),
            None => self.buttons.is_empty(),
        }
    }

    pub fn id(&self) -> &DeviceId {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn room(&self) -> Option<&str> {
        self.room.as_deref()
    }

    pub fn kind(&self) -> Kind {
        self.kind.clone()
    }

    pub fn levels(&self) -> &Levels {
        &self.levels
    }

    pub fn measures(&self, measure: Measure) -> bool {
        self.levels.contains_key(&measure)
    }

    pub fn level(&self, measure: Measure) -> Option<Level> {
        Some(self.measured(measure)?.last)
    }

    pub fn measured(&self, measure: Measure) -> Option<Measured> {
        self.levels.get(&measure).copied().flatten()
    }

    pub fn declare(&mut self, measures: impl IntoIterator<Item = Measure>) -> bool {
        let declared: Levels = measures
            .into_iter()
            .map(|measure| (measure, self.measured(measure)))
            .collect();
        let changed = declared != self.levels;
        self.levels = declared;
        changed
    }

    pub fn record_level(&mut self, level: Level, at: SystemTime) -> Result<Option<Event>, Refusal> {
        let slot = self
            .levels
            .get_mut(&level.measure())
            .ok_or(Refusal::NotSupported)?;
        let known = *slot;
        if known.is_some_and(|known| known.last == level) {
            return Ok(None);
        }
        let measured = known.map_or(Measured::first(level), |known| known.then(level));
        *slot = Some(measured);
        Ok(Some(Event::Measured {
            device: self.id.clone(),
            level,
            at,
            notable: known.is_none_or(|known| known.noted != measured.noted),
        }))
    }

    pub fn rename(&mut self, name: &str) -> Result<Option<Event>, InvalidName> {
        let name = checked_name(name)?;
        if name == self.name {
            return Ok(None);
        }
        self.name = name.to_owned();
        Ok(Some(Event::Renamed {
            device: self.id.clone(),
            name: self.name.clone(),
        }))
    }

    pub fn move_to(&mut self, room: Option<&str>) -> Result<Option<Event>, InvalidName> {
        let room = room.map(checked_name).transpose()?;
        if room == self.room() {
            return Ok(None);
        }
        self.room = room.map(str::to_owned);
        Ok(Some(Event::Moved {
            device: self.id.clone(),
            room: self.room.clone(),
        }))
    }

    /// A light that is off is not brightened or dimmed: that would turn it on.
    pub fn ignores(&self, request: CommandRequest) -> bool {
        request.is_a_step() && self.on_off() == Some(OnOff::Off)
    }

    pub fn command_for(&self, request: CommandRequest) -> Result<Command, Refusal> {
        match self.kind {
            Kind::Controlled(state) => state.value.command_for(request),
            _ => Err(Refusal::NotSupported),
        }
    }

    pub fn on_off(&self) -> Option<OnOff> {
        match self.kind {
            Kind::Controlled(state) => state.value.on_off(),
            _ => None,
        }
    }

    pub fn is_a_light(&self) -> bool {
        matches!(&self.kind, Kind::Controlled(state) if matches!(state.value, Setting::Light(_)))
    }

    /// Records what a device reported. Returns an event only if the value changed.
    pub fn record(&mut self, told: State) -> Result<Option<Event>, Refusal> {
        let Kind::Controlled(state) = &mut self.kind else {
            return Err(Refusal::NotSupported);
        };
        let value = state
            .value
            .once_told(told.value)
            .ok_or(Refusal::NotSupported)?;
        let changed = state.value != value;
        *state = State { value, ..told };
        let state = *state;
        Ok(changed.then(|| Event::StateChanged {
            device: self.id.clone(),
            state,
        }))
    }

    pub fn record_press(&mut self, pressed: Pressed) -> Result<Event, Refusal> {
        let has_button = self.has_button(pressed.which.as_ref());
        let Kind::Button(last_press) = &mut self.kind else {
            return Err(Refusal::NotSupported);
        };
        if !has_button {
            return Err(Refusal::NotSupported);
        }
        *last_press = Some(pressed.clone());
        Ok(Event::Pressed {
            device: self.id.clone(),
            pressed,
        })
    }

    pub fn can_report(&self, reading: Reading) -> bool {
        matches!(self.kind, Kind::Sensor { sense, .. } if sense == reading.sense())
    }

    pub fn record_reading(&mut self, sensed: Sensed) -> Result<Option<Event>, Refusal> {
        let Kind::Sensor { sense, last } = &mut self.kind else {
            return Err(Refusal::NotSupported);
        };
        if sensed.reading.sense() != *sense {
            return Err(Refusal::NotSupported);
        }
        if last.is_some_and(|last| last.reading == sensed.reading) {
            return Ok(None);
        }
        *last = Some(sensed);
        Ok(Some(Event::Sensed {
            device: self.id.clone(),
            sensed,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Brightness, InvalidBrightness, LightValue, Press};
    use std::time::Duration;

    fn at(seconds: u64, on_off: OnOff) -> State {
        State {
            value: Setting::Light(LightValue {
                on_off,
                brightness: None,
                white: None,
            }),
            reported_at: SystemTime::UNIX_EPOCH + Duration::from_secs(seconds),
        }
    }

    fn kitchen() -> Device {
        Device::controlled(DeviceId::new("kitchen"), "Kitchen", at(0, OnOff::Off))
    }

    #[test]
    fn a_plug_or_a_button_is_not_a_light() {
        let plugged = State {
            value: Setting::Plug(OnOff::On),
            reported_at: SystemTime::UNIX_EPOCH,
        };
        assert!(kitchen().is_a_light());
        assert!(!Device::controlled(DeviceId::new("fridge"), "Fridge", plugged).is_a_light());
        assert!(!Device::button(DeviceId::new("hall"), "Hall", None).is_a_light());
    }

    #[test]
    fn a_new_value_changes_state_and_produces_an_event() {
        let mut light = kitchen();

        let event = light.record(at(1, OnOff::On));

        assert_eq!(light.kind(), Kind::Controlled(at(1, OnOff::On)));
        assert_eq!(
            event,
            Ok(Some(Event::StateChanged {
                device: DeviceId::new("kitchen"),
                state: at(1, OnOff::On)
            }))
        );
    }

    #[test]
    fn repeating_the_same_value_refreshes_the_timestamp_without_an_event() {
        let mut light = kitchen();

        assert_eq!(light.record(at(5, OnOff::Off)), Ok(None));
        assert_eq!(light.kind(), Kind::Controlled(at(5, OnOff::Off)));
    }

    fn dimmed(state: State, percent: i64) -> State {
        let brightness = Some(Brightness::new(percent).unwrap());
        let on_off = state.value.on_off().unwrap();
        let value = Setting::Light(LightValue {
            on_off,
            brightness,
            white: None,
        });
        State { value, ..state }
    }

    fn living_room() -> Device {
        let state = dimmed(at(0, OnOff::Off), 100);
        Device::controlled(DeviceId::new("living-room"), "Living room", state)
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

        light.record(dimmed(at(1, OnOff::On), 40)).unwrap();
        light.record(at(2, OnOff::Off)).unwrap();

        assert_eq!(
            light.kind(),
            Kind::Controlled(dimmed(at(2, OnOff::Off), 40))
        );
        assert!(light.command_for(dim_to(100)).is_ok());
    }

    #[test]
    fn a_light_that_cannot_be_dimmed_ignores_a_reported_brightness() {
        let mut light = kitchen();

        let event = light.record(dimmed(at(1, OnOff::Off), 40));

        assert_eq!(light.kind(), Kind::Controlled(at(1, OnOff::Off)));
        assert_eq!(event, Ok(None));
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

    #[test]
    fn a_device_moves_between_rooms_and_out_of_them() {
        let mut light = kitchen();
        assert_eq!(light.room(), None);
        assert_eq!(light.move_to(None), Ok(None));

        for (asked, room) in [
            (Some(" Ground floor "), Some("Ground floor")),
            (Some("Upstairs"), Some("Upstairs")),
            (None, None),
        ] {
            let moved = Event::Moved {
                device: DeviceId::new("kitchen"),
                room: room.map(str::to_owned),
            };
            assert_eq!(light.move_to(asked), Ok(Some(moved)));
            assert_eq!(light.room(), room);
            assert_eq!(light.move_to(asked), Ok(None));
        }
    }

    #[test]
    fn a_room_is_named_like_a_device() {
        let mut light = kitchen().in_room(Some("Upstairs".into()));
        for refused in ["", "  ", &"é".repeat(41)] {
            assert_eq!(light.move_to(Some(refused)), Err(InvalidName));
        }
        assert_eq!(light.room(), Some("Upstairs"));
    }

    fn hall_button() -> Device {
        Device::button(DeviceId::new("hall-button"), "Hall button", None)
    }

    fn pressed(press: Press, seconds: u64) -> Pressed {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        Pressed {
            press,
            which: None,
            at,
        }
    }

    #[test]
    fn every_press_is_an_event_even_the_same_press_twice() {
        let mut button = hall_button();
        let event = |pressed| {
            Ok(Event::Pressed {
                device: DeviceId::new("hall-button"),
                pressed,
            })
        };

        for press in [pressed(Press::Short, 1), pressed(Press::Short, 2)] {
            assert_eq!(button.record_press(press.clone()), event(press.clone()));
            assert_eq!(button.kind(), Kind::Button(Some(press)));
        }
        let long = pressed(Press::Long, 3);
        assert_eq!(button.record_press(long.clone()), event(long.clone()));
        assert_eq!(button.kind(), Kind::Button(Some(long)));
    }

    #[test]
    fn a_button_takes_no_command_and_reports_no_light_value() {
        let mut button = hall_button();

        for request in [CommandRequest::TurnOn, CommandRequest::TurnOff, dim_to(40)] {
            assert_eq!(button.command_for(request), Err(Refusal::NotSupported));
        }
        assert_eq!(button.record(at(1, OnOff::On)), Err(Refusal::NotSupported));
        assert_eq!(button.kind(), Kind::Button(None));
    }

    #[test]
    fn a_light_reports_no_press() {
        let mut light = kitchen();

        let refused = light.record_press(pressed(Press::Short, 1));

        assert_eq!(refused, Err(Refusal::NotSupported));
        assert_eq!(light.kind(), Kind::Controlled(at(0, OnOff::Off)));
    }

    fn sensed(reading: Reading, seconds: u64) -> Sensed {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        Sensed { reading, at }
    }

    #[test]
    fn a_sensor_remembers_when_its_reading_changed() {
        let front_door = DeviceId::new("front-door");
        let mut sensor = Device::sensor(front_door.clone(), "Front door", Sense::Contact, None);
        let changed = |sensed| {
            Ok(Some(Event::Sensed {
                device: front_door.clone(),
                sensed,
            }))
        };

        let opened = sensed(Reading::Open, 1);
        assert_eq!(sensor.record_reading(opened), changed(opened));
        assert_eq!(sensor.record_reading(sensed(Reading::Open, 2)), Ok(None));
        let sense = Sense::Contact;
        let last = Some(opened);
        assert_eq!(sensor.kind(), Kind::Sensor { sense, last });
        let closed = sensed(Reading::Closed, 3);
        assert_eq!(sensor.record_reading(closed), changed(closed));
    }

    #[test]
    fn a_device_records_only_the_readings_of_its_sense() {
        let sensor = |sense| Device::sensor(DeviceId::new("sensor"), "Sensor", sense, None);
        for reading in [Reading::Motion, Reading::NoMotion] {
            assert!(
                sensor(Sense::Motion)
                    .record_reading(sensed(reading, 1))
                    .is_ok()
            );
            assert_eq!(
                sensor(Sense::Contact).record_reading(sensed(reading, 1)),
                Err(Refusal::NotSupported)
            );
        }
        for reading in [Reading::Open, Reading::Closed] {
            assert_eq!(
                sensor(Sense::Motion).record_reading(sensed(reading, 1)),
                Err(Refusal::NotSupported)
            );
            assert_eq!(
                kitchen().record_reading(sensed(reading, 1)),
                Err(Refusal::NotSupported)
            );
        }
        assert_eq!(
            sensor(Sense::Motion).command_for(CommandRequest::TurnOn),
            Err(Refusal::NotSupported)
        );
    }

    fn battery(percent: f64) -> Level {
        Level::new(Measure::Battery, percent).unwrap()
    }

    #[test]
    fn a_device_measures_only_what_it_was_declared_to() {
        let mut button = hall_button();
        let at = SystemTime::UNIX_EPOCH;
        assert_eq!(
            button.record_level(battery(90.0), at),
            Err(Refusal::NotSupported)
        );

        assert!(button.declare([Measure::Battery]));
        assert!(!button.declare([Measure::Battery]));
        assert!(button.measures(Measure::Battery));
        assert!(!button.measures(Measure::Humidity));
        assert_eq!(button.level(Measure::Battery), None);
        button.record_level(battery(90.0), at).unwrap();

        assert!(button.declare([Measure::Battery, Measure::Temperature]));
        assert_eq!(button.level(Measure::Battery), Some(battery(90.0)));
        assert!(button.declare([]));
        assert_eq!(button.level(Measure::Battery), None);
        assert!(!button.measures(Measure::Battery));
    }

    #[test]
    fn a_level_is_notable_once_it_has_moved_enough_since_the_last_notable_one() {
        for (measure, levels) in [
            (
                Measure::Temperature,
                [(20.0, true), (20.9, false), (21.0, true), (20.0, true)],
            ),
            (
                Measure::Humidity,
                [(50.0, true), (54.9, false), (55.0, true), (50.0, true)],
            ),
            (
                Measure::Battery,
                [(90.0, true), (85.1, false), (85.0, true), (90.0, true)],
            ),
        ] {
            let mut bedroom = Device::climate(DeviceId::new("bedroom"), "Bedroom");
            bedroom.declare([measure]);
            for (value, notable) in levels {
                let level = Level::new(measure, value).unwrap();
                let at = SystemTime::UNIX_EPOCH;
                let device = DeviceId::new("bedroom");
                assert_eq!(
                    bedroom.record_level(level, at),
                    Ok(Some(Event::Measured {
                        device,
                        level,
                        at,
                        notable
                    }))
                );
                assert_eq!(bedroom.record_level(level, at), Ok(None));
                assert_eq!(bedroom.level(measure), Some(level));
            }
        }
    }

    #[test]
    fn a_switch_with_several_buttons_records_which_one_was_pressed() {
        let [on, off, left] = ["On", "Off", "Left"].map(|name| ButtonName::new(name).unwrap());
        let mut switch = hall_button();
        assert!(switch.declare_buttons(vec![on.clone(), off.clone()]));
        assert!(!switch.declare_buttons(vec![on.clone(), off.clone()]));
        assert_eq!(switch.buttons(), [on, off.clone()]);
        let press_of = |which| Pressed {
            which,
            ..pressed(Press::Short, 1)
        };

        assert_eq!(
            switch.record_press(press_of(Some(off.clone()))),
            Ok(Event::Pressed {
                device: DeviceId::new("hall-button"),
                pressed: press_of(Some(off.clone())),
            })
        );
        for unknown in [None, Some(left)] {
            assert_eq!(
                switch.record_press(press_of(unknown)),
                Err(Refusal::NotSupported)
            );
        }
        assert_eq!(switch.kind(), Kind::Button(Some(press_of(Some(off)))));
    }

    #[test]
    fn a_button_is_named_like_a_device() {
        assert_eq!(ButtonName::new(" On ").unwrap().as_str(), "On");
        assert_eq!(ButtonName::new(" "), Err(InvalidName));
    }

    #[test]
    fn a_light_that_is_off_ignores_steps_but_no_other_command() {
        let step = CommandRequest::Brighten { percent: 20 };
        let light = |on_off| {
            let value = dimmed(at(1, on_off), 40);
            Device::controlled(DeviceId::new("porch"), "Porch", value)
        };
        assert!(light(OnOff::Off).ignores(step));
        assert!(!light(OnOff::On).ignores(step));
        assert!(!light(OnOff::Off).ignores(CommandRequest::TurnOn));
    }
}
