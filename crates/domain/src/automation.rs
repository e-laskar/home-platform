use crate::{
    ButtonName, CommandRequest, Condition, Crossing, Device, DeviceId, InvalidName, Kind, Lasting,
    Level, LocalMoment, Location, Moved, Press, Reading, Refusal, SceneId, SunEvent, SunOffset,
    TimeOfDay, device::checked_name, sun_time_in_utc_minutes,
};
use std::{fmt, time::SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AutomationId(u64);

impl AutomationId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }

    pub fn value(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trigger {
    Press {
        button: DeviceId,
        /// Which button, on a switch that has several.
        which: Option<ButtonName>,
        press: Press,
    },
    Sensor {
        sensor: DeviceId,
        reading: Reading,
    },
    Lasting {
        sensor: DeviceId,
        reading: Reading,
        lasting: Lasting,
    },
    Level {
        device: DeviceId,
        crossing: Crossing,
        threshold: Level,
    },
    At(TimeOfDay),
    Sun {
        event: SunEvent,
        offset: SunOffset,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub devices: Vec<DeviceId>,
    pub command: CommandRequest,
    pub alert: Option<AlertText>,
    pub scene: Option<SceneId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertText(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidAlert;

const LONGEST_ALERT: usize = 200;

impl fmt::Display for InvalidAlert {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "An alert must have between 1 and {LONGEST_ALERT} characters"
        )
    }
}

impl std::error::Error for InvalidAlert {}

impl AlertText {
    pub fn new(text: &str) -> Result<Self, InvalidAlert> {
        let text = text.trim();
        if (1..=LONGEST_ALERT).contains(&text.chars().count()) {
            Ok(Self(text.to_owned()))
        } else {
            Err(InvalidAlert)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Automation {
    name: String,
    pub triggers: Vec<Trigger>,
    pub action: Action,
    pub conditions: Vec<Condition>,
}

const MINUTES_IN_A_DAY: i64 = 24 * 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomationRefusal {
    NoTrigger,
    NoAction,
    Unknown(DeviceId),
    NotAButton(DeviceId),
    SeveralButtons(DeviceId),
    NoSuchButton(DeviceId, ButtonName),
    NeverReports(DeviceId),
    Command(DeviceId, Refusal),
}

impl Automation {
    pub fn new(name: &str, triggers: Vec<Trigger>, action: Action) -> Result<Self, InvalidName> {
        let name = checked_name(name)?.to_owned();
        Ok(Self {
            name,
            triggers,
            action,
            conditions: Vec::new(),
        })
    }

    pub fn only_when(self, conditions: Vec<Condition>) -> Self {
        Self { conditions, ..self }
    }

    pub fn conditions_hold(&self, moment: &LocalMoment, devices: &[Device]) -> bool {
        self.conditions
            .iter()
            .all(|condition| condition.holds(moment, devices))
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_triggered_by(&self, happened: &Trigger) -> bool {
        self.triggers.contains(happened)
    }

    pub fn is_crossed_by(&self, moved: &Moved) -> bool {
        self.triggers.iter().any(|trigger| {
            matches!(trigger, Trigger::Level { device, crossing, threshold }
                if *device == moved.device
                    && threshold.measure() == moved.measure()
                    && crossing.crossed(*threshold, moved))
        })
    }

    pub fn has_waited_until(&self, tick: SystemTime, devices: &[Device]) -> bool {
        self.triggers.iter().any(|trigger| {
            let Trigger::Lasting {
                sensor,
                reading,
                lasting,
            } = trigger
            else {
                return false;
            };
            let known = devices.iter().find(|device| device.id() == sensor);
            matches!(
                known.map(Device::kind),
                Some(Kind::Sensor { last: Some(last), .. })
                    if last.reading == *reading && lasting.is_reached_at(tick, last.at)
            )
        })
    }

    pub fn is_due_at(&self, moment: &LocalMoment, location: Option<Location>) -> bool {
        self.triggers
            .iter()
            .any(|trigger| trigger.is_due_at(moment, location))
    }

    pub fn uses_the_sun(&self) -> bool {
        self.triggers
            .iter()
            .any(|trigger| matches!(trigger, Trigger::Sun { .. }))
    }

    pub fn check(&self, devices: &[Device]) -> Result<(), AutomationRefusal> {
        if self.triggers.is_empty() {
            return Err(AutomationRefusal::NoTrigger);
        }
        let Action {
            devices: commanded,
            alert,
            scene,
            ..
        } = &self.action;
        if commanded.is_empty() && alert.is_none() && scene.is_none() {
            return Err(AutomationRefusal::NoAction);
        }
        let find = |id: &DeviceId| {
            devices
                .iter()
                .find(|device| device.id() == id)
                .ok_or_else(|| AutomationRefusal::Unknown(id.clone()))
        };
        for trigger in &self.triggers {
            match trigger {
                Trigger::Press { button, which, .. } => {
                    let device = find(button)?;
                    if !matches!(device.kind(), Kind::Button(_)) {
                        return Err(AutomationRefusal::NotAButton(button.clone()));
                    }
                    if !device.has_button(which.as_ref()) {
                        return Err(match which {
                            Some(which) => {
                                AutomationRefusal::NoSuchButton(button.clone(), which.clone())
                            }
                            None => AutomationRefusal::SeveralButtons(button.clone()),
                        });
                    }
                }
                Trigger::Sensor { sensor, reading }
                | Trigger::Lasting {
                    sensor, reading, ..
                } => {
                    if !find(sensor)?.can_report(*reading) {
                        return Err(AutomationRefusal::NeverReports(sensor.clone()));
                    }
                }
                Trigger::Level {
                    device, threshold, ..
                } => {
                    if !find(device)?.measures(threshold.measure()) {
                        return Err(AutomationRefusal::NeverReports(device.clone()));
                    }
                }
                Trigger::At(_) | Trigger::Sun { .. } => {}
            }
        }
        for light in commanded {
            find(light)?
                .command_for(self.action.command)
                .map_err(|refusal| AutomationRefusal::Command(light.clone(), refusal))?;
        }
        for condition in &self.conditions {
            let (device, reports) = match condition {
                Condition::Sensor { sensor, reading } => {
                    (sensor, find(sensor)?.can_report(*reading))
                }
                Condition::Level {
                    device, threshold, ..
                } => (device, find(device)?.measures(threshold.measure())),
                _ => continue,
            };
            if !reports {
                return Err(AutomationRefusal::NeverReports(device.clone()));
            }
        }
        Ok(())
    }
}

impl Trigger {
    fn is_due_at(&self, moment: &LocalMoment, location: Option<Location>) -> bool {
        let due_minute = match *self {
            Self::Press { .. }
            | Self::Sensor { .. }
            | Self::Lasting { .. }
            | Self::Level { .. } => return false,
            Self::At(time) => i64::from(time.minutes_since_midnight()),
            Self::Sun { event, offset } => {
                let Some(utc) = location
                    .and_then(|location| sun_time_in_utc_minutes(event, moment.date, location))
                else {
                    return false;
                };
                let local =
                    utc + f64::from(moment.utc_offset_minutes) + f64::from(offset.minutes());
                (local.round() as i64).rem_euclid(MINUTES_IN_A_DAY)
            }
        };
        due_minute == i64::from(moment.time.minutes_since_midnight())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Condition, Date, Days, InvalidBrightness, InvalidName, LightValue, Location, Measure,
        Measured, OnOff, Reading, Sense, Sensed, Setting, State, SunEvent, SunOffset, TimeOfDay,
        TimeWindow, Weekday,
    };
    use std::time::Duration;

    fn hall_button() -> Device {
        Device::button(DeviceId::new("hall-button"), "Hall button", None)
    }

    fn light(id: &str, brightness: Option<i64>) -> Device {
        let value = Setting::Light(LightValue {
            on_off: OnOff::Off,
            brightness: brightness.map(|percent| crate::Brightness::new(percent).unwrap()),
            white: None,
        });
        let reported_at = SystemTime::UNIX_EPOCH;
        Device::controlled(DeviceId::new(id), id, State { value, reported_at })
    }

    fn id(id: &str) -> DeviceId {
        DeviceId::new(id)
    }

    fn pressed(button: &str, press: Press) -> Trigger {
        Trigger::Press {
            button: id(button),
            which: None,
            press,
        }
    }

    fn at(hour: u8, minute: u8) -> Trigger {
        Trigger::At(TimeOfDay::new(hour, minute).unwrap())
    }

    fn on(lights: &[&str], command: CommandRequest) -> Action {
        Action {
            devices: lights.iter().map(|light| id(light)).collect(),
            command,
            alert: None,
            scene: None,
        }
    }

    #[test]
    fn a_scene_is_enough_of_an_action() {
        let mut action = on(&[], CommandRequest::TurnOn);
        let at_seven = |action: Action| when(vec![at(7, 0)], action).check(&[]);
        assert_eq!(at_seven(action.clone()), Err(AutomationRefusal::NoAction));
        action.scene = Some(SceneId::new(1));
        assert_eq!(at_seven(action), Ok(()));
    }

    fn turn_on_kitchen() -> Action {
        on(&["kitchen"], CommandRequest::TurnOn)
    }

    fn when(triggers: Vec<Trigger>, action: Action) -> Automation {
        Automation::new("Hall light", triggers, action).unwrap()
    }

    fn automation(press: Press, command: CommandRequest) -> Automation {
        when(
            vec![pressed("hall-button", press)],
            on(&["kitchen"], command),
        )
    }

    fn home() -> Vec<Device> {
        vec![
            hall_button(),
            light("kitchen", None),
            light("living-room", Some(100)),
        ]
    }

    #[test]
    fn its_name_has_between_1_and_40_characters_without_surrounding_spaces() {
        let named = |name: &str| {
            Automation::new(
                name,
                vec![pressed("hall-button", Press::Short)],
                turn_on_kitchen(),
            )
        };

        assert_eq!(named("  Night light ").unwrap().name(), "Night light");
        let forty = "é".repeat(40);
        assert_eq!(named(&forty).unwrap().name(), forty);
        for refused in ["", "   ", &"é".repeat(41)] {
            assert_eq!(named(refused), Err(InvalidName));
        }
    }

    #[test]
    fn only_its_buttons_and_presses_trigger_it() {
        let automation = when(
            vec![
                pressed("hall-button", Press::Double),
                pressed("gate-button", Press::Long),
                at(7, 30),
            ],
            turn_on_kitchen(),
        );

        assert!(automation.is_triggered_by(&pressed("hall-button", Press::Double)));
        assert!(automation.is_triggered_by(&pressed("gate-button", Press::Long)));
        assert!(!automation.is_triggered_by(&pressed("hall-button", Press::Long)));
        assert!(!automation.is_triggered_by(&pressed("gate-button", Press::Double)));
        assert!(!automation.is_triggered_by(&pressed("porch-button", Press::Double)));
    }

    #[test]
    fn it_needs_a_trigger_and_a_light() {
        let no_trigger = when(vec![], turn_on_kitchen());
        let no_light = when(
            vec![pressed("hall-button", Press::Short)],
            on(&[], CommandRequest::TurnOn),
        );

        assert_eq!(no_trigger.check(&home()), Err(AutomationRefusal::NoTrigger));
        assert_eq!(no_light.check(&home()), Err(AutomationRefusal::NoAction));
    }

    #[test]
    fn each_press_needs_a_known_button() {
        let automation = |button: &str| {
            when(
                vec![at(7, 30), pressed(button, Press::Short)],
                turn_on_kitchen(),
            )
        };

        assert_eq!(automation("hall-button").check(&home()), Ok(()));
        assert_eq!(
            automation("attic-button").check(&home()),
            Err(AutomationRefusal::Unknown(id("attic-button")))
        );
        assert_eq!(
            automation("kitchen").check(&home()),
            Err(AutomationRefusal::NotAButton(id("kitchen")))
        );
    }

    #[test]
    fn each_light_must_be_known_and_take_the_command() {
        let press = vec![pressed("hall-button", Press::Short)];
        let automation = |lights: &[&str], command| when(press.clone(), on(lights, command));
        let dim = |percent| CommandRequest::SetBrightness { percent };

        assert_eq!(
            automation(&["kitchen", "living-room"], CommandRequest::TurnOn).check(&home()),
            Ok(())
        );
        assert_eq!(automation(&["living-room"], dim(40)).check(&home()), Ok(()));
        assert_eq!(
            automation(&["living-room", "kitchen"], dim(40)).check(&home()),
            Err(AutomationRefusal::Command(
                id("kitchen"),
                Refusal::NotSupported
            ))
        );
        assert_eq!(
            automation(&["living-room"], dim(150)).check(&home()),
            Err(AutomationRefusal::Command(
                id("living-room"),
                Refusal::InvalidBrightness(InvalidBrightness)
            ))
        );
        assert_eq!(
            automation(&["kitchen", "hall-button"], CommandRequest::TurnOn).check(&home()),
            Err(AutomationRefusal::Command(
                id("hall-button"),
                Refusal::NotSupported
            ))
        );
        assert_eq!(
            automation(&["kitchen", "attic"], CommandRequest::TurnOn).check(&home()),
            Err(AutomationRefusal::Unknown(id("attic")))
        );
    }

    fn front_door(reading: Reading) -> Trigger {
        Trigger::Sensor {
            sensor: id("front-door"),
            reading,
        }
    }

    #[test]
    fn a_reading_triggers_only_the_automations_that_expect_it() {
        let when_opened = when(
            vec![
                pressed("hall-button", Press::Short),
                front_door(Reading::Open),
            ],
            turn_on_kitchen(),
        );

        assert!(when_opened.is_triggered_by(&front_door(Reading::Open)));
        assert!(!when_opened.is_triggered_by(&front_door(Reading::Closed)));
        assert!(!when_opened.is_due_at(&on_21_december_at(7, 30, 60), None));
    }

    #[test]
    fn an_expected_reading_needs_a_known_sensor_that_reports_it() {
        let expecting = |sensor: &str, reading| {
            let sensor = id(sensor);
            let mut home = home();
            home.push(Device::sensor(
                id("front-door"),
                "Front door",
                Sense::Contact,
                None,
            ));
            when(vec![Trigger::Sensor { sensor, reading }], turn_on_kitchen()).check(&home)
        };

        assert_eq!(expecting("front-door", Reading::Open), Ok(()));
        assert_eq!(expecting("front-door", Reading::Closed), Ok(()));
        for (sensor, reading) in [
            ("front-door", Reading::Motion),
            ("kitchen", Reading::Open),
            ("hall-button", Reading::Open),
        ] {
            assert_eq!(
                expecting(sensor, reading),
                Err(AutomationRefusal::NeverReports(id(sensor)))
            );
        }
        assert_eq!(
            expecting("attic-door", Reading::Open),
            Err(AutomationRefusal::Unknown(id("attic-door")))
        );
    }

    fn bedroom_above(value: f64) -> Trigger {
        Trigger::Level {
            device: id("bedroom"),
            crossing: Crossing::Above,
            threshold: Level::new(Measure::Temperature, value).unwrap(),
        }
    }

    #[test]
    fn a_level_crossing_its_threshold_triggers_it() {
        let automation = when(vec![at(7, 30), bedroom_above(25.0)], turn_on_kitchen());
        let moved = |device: &str, measure, from, to| Moved {
            device: id(device),
            from: Measured::first(Level::new(measure, from).unwrap()),
            to: Measured::first(Level::new(measure, to).unwrap()),
        };

        assert!(automation.is_crossed_by(&moved("bedroom", Measure::Temperature, 24.0, 26.0)));
        assert!(!automation.is_crossed_by(&moved("bedroom", Measure::Temperature, 26.0, 27.0)));
        assert!(!automation.is_crossed_by(&moved("bedroom", Measure::Humidity, 24.0, 26.0)));
        assert!(!automation.is_crossed_by(&moved("cellar", Measure::Temperature, 24.0, 26.0)));
        assert!(!automation.is_due_at(&on_21_december_at(12, 0, 60), None));
    }

    #[test]
    fn a_threshold_needs_a_known_device_that_measures_it() {
        let expecting = when(vec![bedroom_above(25.0)], turn_on_kitchen());
        let with_bedroom = |measure| {
            let mut bedroom = Device::climate(id("bedroom"), "Bedroom");
            bedroom.declare([measure]);
            let mut home = home();
            home.push(bedroom);
            home
        };

        assert_eq!(expecting.check(&with_bedroom(Measure::Temperature)), Ok(()));
        assert_eq!(
            expecting.check(&with_bedroom(Measure::Humidity)),
            Err(AutomationRefusal::NeverReports(id("bedroom")))
        );
        assert_eq!(
            expecting.check(&home()),
            Err(AutomationRefusal::Unknown(id("bedroom")))
        );
    }

    #[test]
    fn a_condition_needs_a_known_device_that_reports_what_it_expects() {
        let mut bedroom = Device::climate(id("bedroom"), "Bedroom");
        bedroom.declare([Measure::Temperature]);
        let door = Device::sensor(id("door"), "Door", Sense::Contact, None);
        let mut home = home();
        home.extend([bedroom, door]);
        let checking = |condition| {
            when(vec![at(7, 30)], turn_on_kitchen())
                .only_when(vec![condition])
                .check(&home)
        };
        let sensor = |sensor, reading| Condition::Sensor {
            sensor: id(sensor),
            reading,
        };
        let level = |device, measure| Condition::Level {
            device: id(device),
            side: Crossing::Above,
            threshold: Level::new(measure, 20.0).unwrap(),
        };
        let never = |device| Err(AutomationRefusal::NeverReports(id(device)));
        let unknown = |device| Err(AutomationRefusal::Unknown(id(device)));

        assert_eq!(checking(sensor("door", Reading::Open)), Ok(()));
        assert_eq!(checking(sensor("door", Reading::Motion)), never("door"));
        assert_eq!(checking(sensor("attic", Reading::Open)), unknown("attic"));
        assert_eq!(checking(level("bedroom", Measure::Temperature)), Ok(()));
        assert_eq!(
            checking(level("bedroom", Measure::Battery)),
            never("bedroom")
        );
        assert_eq!(checking(level("attic", Measure::Battery)), unknown("attic"));
    }

    fn door_open_for(minutes: i64) -> Trigger {
        Trigger::Lasting {
            sensor: id("door"),
            reading: Reading::Open,
            lasting: Lasting::new(minutes).unwrap(),
        }
    }

    #[test]
    fn a_reading_that_has_lasted_long_enough_triggers_it() {
        let automation = when(vec![at(7, 30), door_open_for(5)], turn_on_kitchen());
        let minute = |minute: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(minute * 60);
        let door = |reading: Option<Reading>| {
            let last = reading.map(|reading| Sensed {
                reading,
                at: minute(10),
            });
            [Device::sensor(id("door"), "Door", Sense::Contact, last)]
        };
        let open = door(Some(Reading::Open));

        assert!(automation.has_waited_until(minute(15), &open));
        assert!(!automation.has_waited_until(minute(14), &open));
        assert!(!automation.has_waited_until(minute(16), &open));
        assert!(!automation.has_waited_until(minute(15), &door(Some(Reading::Closed))));
        assert!(!automation.has_waited_until(minute(15), &door(None)));
        assert!(!automation.has_waited_until(minute(15), &home()));
        assert!(!automation.is_due_at(&on_21_december_at(12, 0, 60), None));
        assert!(!named(at(7, 30)).has_waited_until(minute(15), &open));
    }

    #[test]
    fn a_duration_needs_a_known_sensor_that_reports_it() {
        let expecting = when(vec![door_open_for(5)], turn_on_kitchen());
        let with_door = |sense| {
            let mut home = home();
            home.push(Device::sensor(id("door"), "Door", sense, None));
            home
        };

        assert_eq!(expecting.check(&with_door(Sense::Contact)), Ok(()));
        assert_eq!(
            expecting.check(&with_door(Sense::Motion)),
            Err(AutomationRefusal::NeverReports(id("door")))
        );
        assert_eq!(
            expecting.check(&home()),
            Err(AutomationRefusal::Unknown(id("door")))
        );
    }

    #[test]
    fn an_alert_has_between_1_and_200_characters_once_trimmed() {
        let longest = "é".repeat(200);
        assert_eq!(AlertText::new(&longest).unwrap().as_str(), longest);
        assert_eq!(AlertText::new("  Hello \n").unwrap().as_str(), "Hello");
        for refused in ["", " ", &"é".repeat(201)] {
            assert_eq!(AlertText::new(refused), Err(InvalidAlert));
        }
        assert_eq!(
            InvalidAlert.to_string(),
            "An alert must have between 1 and 200 characters"
        );
    }

    #[test]
    fn an_alert_is_enough_without_a_light() {
        let mut action = on(&[], CommandRequest::TurnOn);
        action.alert = AlertText::new("Hello").ok();
        assert_eq!(when(vec![at(7, 30)], action).check(&home()), Ok(()));
    }

    #[test]
    fn a_time_trigger_needs_no_button() {
        let at_half_past_seven = when(vec![at(7, 30)], turn_on_kitchen());

        assert_eq!(at_half_past_seven.check(&[light("kitchen", None)]), Ok(()));
    }

    #[test]
    fn only_a_sun_trigger_uses_the_sun() {
        let offset = SunOffset::new(0).unwrap();
        let sunset = Trigger::Sun {
            event: SunEvent::Sunset,
            offset,
        };

        assert!(when(vec![at(7, 30), sunset], turn_on_kitchen()).uses_the_sun());
        assert!(
            !when(
                vec![at(7, 30), pressed("hall-button", Press::Short)],
                turn_on_kitchen()
            )
            .uses_the_sun()
        );
    }

    fn named(trigger: Trigger) -> Automation {
        when(vec![trigger], turn_on_kitchen())
    }
    fn sun(event: SunEvent, offset: i16) -> Automation {
        let offset = SunOffset::new(offset).unwrap();
        named(Trigger::Sun { event, offset })
    }

    fn on_21_december_at(hour: u8, minute: u8, utc_offset_minutes: i32) -> LocalMoment {
        LocalMoment {
            date: Date::new(2026, 12, 21).unwrap(),
            time: TimeOfDay::new(hour, minute).unwrap(),
            utc_offset_minutes,
        }
    }

    fn paris() -> Option<Location> {
        Location::new(48.8566, 2.3522).ok()
    }

    #[test]
    fn an_automation_acts_only_when_all_its_conditions_hold() {
        let night = TimeWindow::new(
            TimeOfDay::new(22, 0).unwrap(),
            TimeOfDay::new(6, 0).unwrap(),
        );
        let saturday = Days::new(&[Weekday::Saturday]).unwrap();
        let automation = named(Trigger::At(TimeOfDay::new(23, 0).unwrap()));
        assert!(automation.conditions_hold(&on_21_december_at(12, 0, 60), &[]));
        assert!(automation.conditions.is_empty());

        let automation = automation.only_when(vec![
            Condition::Between(night.unwrap()),
            Condition::Days(saturday),
        ]);

        let saturday_night = LocalMoment {
            date: Date::new(2026, 12, 26).unwrap(),
            ..on_21_december_at(23, 0, 60)
        };
        assert!(automation.conditions_hold(&saturday_night, &[]));
        assert!(!automation.conditions_hold(&on_21_december_at(23, 0, 60), &[]));
        let saturday_noon = LocalMoment {
            time: TimeOfDay::new(12, 0).unwrap(),
            ..saturday_night
        };
        assert!(!automation.conditions_hold(&saturday_noon, &[]));
        assert_eq!(automation.conditions.len(), 2);
    }

    #[test]
    fn a_time_trigger_is_due_at_its_minute_only() {
        let at_half_past_seven = named(at(7, 30));

        assert!(at_half_past_seven.is_due_at(&on_21_december_at(7, 30, 60), None));
        assert!(!at_half_past_seven.is_due_at(&on_21_december_at(7, 29, 60), None));
        assert!(!at_half_past_seven.is_due_at(&on_21_december_at(7, 31, 60), None));
        assert!(!at_half_past_seven.is_triggered_by(&pressed("hall-button", Press::Short)));

        let press = automation(Press::Short, CommandRequest::TurnOn);
        assert!(!press.is_due_at(&on_21_december_at(7, 30, 60), paris()));
    }

    #[test]
    fn a_sun_trigger_is_due_at_the_local_minute_of_the_sun_moved_by_its_offset() {
        let after_sunset = sun(SunEvent::Sunset, 15);
        assert!(after_sunset.is_due_at(&on_21_december_at(17, 11, 60), paris()));
        assert!(!after_sunset.is_due_at(&on_21_december_at(17, 10, 60), paris()));
        assert!(!after_sunset.is_due_at(&on_21_december_at(17, 12, 60), paris()));
        assert!(!after_sunset.is_due_at(&on_21_december_at(17, 11, 0), paris()));
        assert!(!after_sunset.is_due_at(&on_21_december_at(17, 11, 60), None));
        assert!(!after_sunset.is_triggered_by(&pressed("hall-button", Press::Short)));

        let before_sunrise = sun(SunEvent::Sunrise, -30);
        assert!(before_sunrise.is_due_at(&on_21_december_at(8, 11, 60), paris()));

        let next_night = sun(SunEvent::Sunset, 720);
        assert!(next_night.is_due_at(&on_21_december_at(4, 56, 60), paris()));
    }

    #[test]
    fn a_sun_trigger_is_never_due_on_a_day_without_that_sun_event() {
        let tromso = Location::new(69.6496, 18.956).ok();
        let at_sunrise = sun(SunEvent::Sunrise, 0);

        let due = (0..24)
            .flat_map(|hour| (0..60).map(move |minute| on_21_december_at(hour, minute, 60)))
            .any(|moment| at_sunrise.is_due_at(&moment, tromso));

        assert!(!due);
    }

    #[test]
    fn it_is_due_when_any_of_its_times_is() {
        let twice_a_day = when(vec![at(7, 30), at(19, 0)], turn_on_kitchen());

        assert!(twice_a_day.is_due_at(&on_21_december_at(7, 30, 60), None));
        assert!(twice_a_day.is_due_at(&on_21_december_at(19, 0, 60), None));
        assert!(!twice_a_day.is_due_at(&on_21_december_at(12, 0, 60), None));
    }

    #[test]
    fn a_press_names_the_button_of_a_switch_that_has_several() {
        let on = ButtonName::new("On").unwrap();
        let off = ButtonName::new("Off").unwrap();
        let mut devices = home();
        devices.push(
            Device::button(id("hall-switch"), "Hall switch", None)
                .with_buttons(vec![on.clone(), off.clone()]),
        );
        let gets = |button: &str, which: Option<&ButtonName>| Trigger::Press {
            button: id(button),
            which: which.cloned(),
            press: Press::Short,
        };
        let check = |trigger| when(vec![trigger], turn_on_kitchen()).check(&devices);

        assert_eq!(check(gets("hall-switch", Some(&off))), Ok(()));
        assert_eq!(
            check(gets("hall-switch", None)),
            Err(AutomationRefusal::SeveralButtons(id("hall-switch")))
        );
        let left = ButtonName::new("Left").unwrap();
        assert_eq!(
            check(gets("hall-switch", Some(&left))),
            Err(AutomationRefusal::NoSuchButton(id("hall-switch"), left))
        );
        assert_eq!(
            check(gets("hall-button", Some(&on))),
            Err(AutomationRefusal::NoSuchButton(
                id("hall-button"),
                on.clone()
            ))
        );
        let on_off = when(vec![gets("hall-switch", Some(&off))], turn_on_kitchen());
        assert!(on_off.is_triggered_by(&gets("hall-switch", Some(&off))));
        assert!(!on_off.is_triggered_by(&gets("hall-switch", Some(&on))));
    }
}
