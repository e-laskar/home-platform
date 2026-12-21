use crate::{
    CommandRequest, Condition, Device, DeviceId, InvalidName, Kind, LocalMoment, Location, OnOff,
    Press, Refusal, SunEvent, SunOffset, TimeOfDay, device::checked_name, sun_time_in_utc_minutes,
};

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
    Press { button: DeviceId, press: Press },
    At(TimeOfDay),
    Sun { event: SunEvent, offset: SunOffset },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub device: DeviceId,
    pub command: CommandRequest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Automation {
    name: String,
    pub trigger: Trigger,
    pub action: Action,
    pub conditions: Vec<Condition>,
}

const MINUTES_IN_A_DAY: i64 = 24 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomationRefusal {
    NotAButton,
    Command(Refusal),
}

impl Automation {
    pub fn new(name: &str, trigger: Trigger, action: Action) -> Result<Self, InvalidName> {
        let name = checked_name(name)?.to_owned();
        Ok(Self {
            name,
            trigger,
            action,
            conditions: Vec::new(),
        })
    }

    pub fn only_when(self, conditions: Vec<Condition>) -> Self {
        Self { conditions, ..self }
    }

    pub fn conditions_hold(
        &self,
        moment: &LocalMoment,
        state_of: impl Fn(&DeviceId) -> Option<OnOff>,
    ) -> bool {
        self.conditions
            .iter()
            .all(|condition| condition.holds(moment, &state_of))
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_triggered_by(&self, button: &DeviceId, press: Press) -> bool {
        self.trigger
            == Trigger::Press {
                button: button.clone(),
                press,
            }
    }

    pub fn is_due_at(&self, moment: &LocalMoment, location: Option<Location>) -> bool {
        let due_minute = match self.trigger {
            Trigger::Press { .. } => return false,
            Trigger::At(time) => i64::from(time.minutes_since_midnight()),
            Trigger::Sun { event, offset } => {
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

    pub fn check(&self, button: Option<&Device>, light: &Device) -> Result<(), AutomationRefusal> {
        let needs_a_button = matches!(self.trigger, Trigger::Press { .. });
        let is_a_button = button.is_some_and(|button| matches!(button.kind(), Kind::Button(_)));
        if needs_a_button && !is_a_button {
            return Err(AutomationRefusal::NotAButton);
        }
        light
            .command_for(self.action.command)
            .map(|_| ())
            .map_err(AutomationRefusal::Command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Condition, Date, Days, InvalidBrightness, InvalidName, LightValue, Location, OnOff, State,
        SunEvent, SunOffset, TimeOfDay, TimeWindow, Weekday,
    };
    use std::time::SystemTime;

    fn hall_button() -> Device {
        Device::button(DeviceId::new("hall-button"), "Hall button", None)
    }

    fn light(id: &str, brightness: Option<i64>) -> Device {
        let value = LightValue {
            on_off: OnOff::Off,
            brightness: brightness.map(|percent| crate::Brightness::new(percent).unwrap()),
        };
        let reported_at = SystemTime::UNIX_EPOCH;
        Device::light(DeviceId::new(id), id, State { value, reported_at })
    }

    fn trigger(press: Press) -> Trigger {
        Trigger::Press {
            button: DeviceId::new("hall-button"),
            press,
        }
    }

    fn turn_on_kitchen() -> Action {
        Action {
            device: DeviceId::new("kitchen"),
            command: CommandRequest::TurnOn,
        }
    }

    fn automation(press: Press, command: CommandRequest) -> Automation {
        let action = Action {
            command,
            ..turn_on_kitchen()
        };
        Automation::new("Hall light", trigger(press), action).unwrap()
    }

    #[test]
    fn its_name_has_between_1_and_40_characters_without_surrounding_spaces() {
        let named = |name: &str| Automation::new(name, trigger(Press::Short), turn_on_kitchen());

        assert_eq!(named("  Night light ").unwrap().name(), "Night light");
        let forty = "é".repeat(40);
        assert_eq!(named(&forty).unwrap().name(), forty);
        for refused in ["", "   ", &"é".repeat(41)] {
            assert_eq!(named(refused), Err(InvalidName));
        }
    }

    #[test]
    fn only_its_button_and_press_trigger_it() {
        let automation = automation(Press::Double, CommandRequest::TurnOn);
        let hall = DeviceId::new("hall-button");

        assert!(automation.is_triggered_by(&hall, Press::Double));
        assert!(!automation.is_triggered_by(&hall, Press::Short));
        assert!(!automation.is_triggered_by(&DeviceId::new("porch-button"), Press::Double));
    }

    #[test]
    fn it_needs_a_button_and_a_light_that_takes_the_command() {
        let turn_on = automation(Press::Short, CommandRequest::TurnOn);
        let dim = |percent| automation(Press::Short, CommandRequest::SetBrightness { percent });

        assert_eq!(
            turn_on.check(Some(&hall_button()), &light("kitchen", None)),
            Ok(())
        );
        assert_eq!(
            dim(40).check(Some(&hall_button()), &light("kitchen", Some(100))),
            Ok(())
        );
        assert_eq!(
            turn_on.check(Some(&light("attic", None)), &light("kitchen", None)),
            Err(AutomationRefusal::NotAButton)
        );
        assert_eq!(
            dim(40).check(Some(&hall_button()), &light("kitchen", None)),
            Err(AutomationRefusal::Command(Refusal::NotSupported))
        );
        assert_eq!(
            dim(150).check(Some(&hall_button()), &light("kitchen", Some(100))),
            Err(AutomationRefusal::Command(Refusal::InvalidBrightness(
                InvalidBrightness
            )))
        );
        assert_eq!(
            turn_on.check(Some(&hall_button()), &hall_button()),
            Err(AutomationRefusal::Command(Refusal::NotSupported))
        );
    }

    #[test]
    fn a_press_trigger_needs_its_button_but_a_time_trigger_needs_none() {
        let kitchen = light("kitchen", None);
        let press = automation(Press::Short, CommandRequest::TurnOn);
        assert_eq!(
            press.check(None, &kitchen),
            Err(AutomationRefusal::NotAButton)
        );

        let at_half_past_seven = named(Trigger::At(TimeOfDay::new(7, 30).unwrap()));
        assert_eq!(at_half_past_seven.check(None, &kitchen), Ok(()));
        assert_eq!(
            at_half_past_seven.check(None, &hall_button()),
            Err(AutomationRefusal::Command(Refusal::NotSupported))
        );
    }

    fn named(trigger: Trigger) -> Automation {
        Automation::new("Timed", trigger, turn_on_kitchen()).unwrap()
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
        let no_light = |_: &DeviceId| None;
        assert!(automation.conditions_hold(&on_21_december_at(12, 0, 60), no_light));
        assert!(automation.conditions.is_empty());

        let automation = automation.only_when(vec![
            Condition::Between(night.unwrap()),
            Condition::Days(saturday),
        ]);

        let saturday_night = LocalMoment {
            date: Date::new(2026, 12, 26).unwrap(),
            ..on_21_december_at(23, 0, 60)
        };
        assert!(automation.conditions_hold(&saturday_night, no_light));
        assert!(!automation.conditions_hold(&on_21_december_at(23, 0, 60), no_light));
        let saturday_noon = LocalMoment {
            time: TimeOfDay::new(12, 0).unwrap(),
            ..saturday_night
        };
        assert!(!automation.conditions_hold(&saturday_noon, no_light));
        assert_eq!(automation.conditions.len(), 2);
    }

    #[test]
    fn a_time_trigger_is_due_at_its_minute_only() {
        let at_half_past_seven = named(Trigger::At(TimeOfDay::new(7, 30).unwrap()));

        assert!(at_half_past_seven.is_due_at(&on_21_december_at(7, 30, 60), None));
        assert!(!at_half_past_seven.is_due_at(&on_21_december_at(7, 29, 60), None));
        assert!(!at_half_past_seven.is_due_at(&on_21_december_at(7, 31, 60), None));
        let hall = DeviceId::new("hall-button");
        assert!(!at_half_past_seven.is_triggered_by(&hall, Press::Short));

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
        assert!(!after_sunset.is_triggered_by(&DeviceId::new("hall-button"), Press::Short));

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
}
