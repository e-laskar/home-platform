use crate::{DeviceId, LocalMoment, OnOff, TimeOfDay, Weekday};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    Between(TimeWindow),
    Light { device: DeviceId, on_off: OnOff },
    Days(Days),
}

impl Condition {
    pub fn holds(
        &self,
        moment: &LocalMoment,
        state_of: impl Fn(&DeviceId) -> Option<OnOff>,
    ) -> bool {
        match self {
            Self::Between(window) => window.contains(moment.time),
            Self::Light { device, on_off } => state_of(device) == Some(*on_off),
            Self::Days(days) => days.contains(moment.date.weekday()),
        }
    }

    pub fn light(&self) -> Option<&DeviceId> {
        match self {
            Self::Light { device, .. } => Some(device),
            Self::Between(_) | Self::Days(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeWindow {
    from: TimeOfDay,
    to: TimeOfDay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidWindow;

impl fmt::Display for InvalidWindow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("A time window must end at another time than it starts")
    }
}

impl std::error::Error for InvalidWindow {}

impl TimeWindow {
    pub fn new(from: TimeOfDay, to: TimeOfDay) -> Result<Self, InvalidWindow> {
        if from == to {
            Err(InvalidWindow)
        } else {
            Ok(Self { from, to })
        }
    }

    pub fn from(self) -> TimeOfDay {
        self.from
    }

    pub fn to(self) -> TimeOfDay {
        self.to
    }

    pub fn contains(self, time: TimeOfDay) -> bool {
        let (from, to, time) = (
            self.from.minutes_since_midnight(),
            self.to.minutes_since_midnight(),
            time.minutes_since_midnight(),
        );
        if from < to {
            from <= time && time < to
        } else {
            from <= time || time < to
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Days(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoDays;

impl fmt::Display for NoDays {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Choose at least one day")
    }
}

impl std::error::Error for NoDays {}

impl Days {
    pub fn new(days: &[Weekday]) -> Result<Self, NoDays> {
        let days = days.iter().fold(0, |days, day| days | bit(*day));
        if days == 0 {
            Err(NoDays)
        } else {
            Ok(Self(days))
        }
    }

    pub fn contains(self, day: Weekday) -> bool {
        self.0 & bit(day) != 0
    }

    pub fn list(self) -> Vec<Weekday> {
        Weekday::ALL
            .into_iter()
            .filter(|day| self.contains(*day))
            .collect()
    }
}

fn bit(day: Weekday) -> u8 {
    1 << day as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Date;

    fn at(hour: u8, minute: u8) -> TimeOfDay {
        TimeOfDay::new(hour, minute).unwrap()
    }

    fn moment(day: u8, hour: u8, minute: u8) -> LocalMoment {
        LocalMoment {
            date: Date::new(2026, 12, day).unwrap(),
            time: at(hour, minute),
            utc_offset_minutes: 60,
        }
    }

    fn window(from: (u8, u8), to: (u8, u8)) -> TimeWindow {
        TimeWindow::new(at(from.0, from.1), at(to.0, to.1)).unwrap()
    }

    #[test]
    fn a_time_window_includes_its_start_but_not_its_end() {
        let office = window((9, 0), (17, 30));
        assert!(office.contains(at(9, 0)));
        assert!(office.contains(at(17, 29)));
        assert!(!office.contains(at(17, 30)));
        assert!(!office.contains(at(8, 59)));
        assert_eq!((office.from(), office.to()), (at(9, 0), at(17, 30)));
    }

    #[test]
    fn a_time_window_can_cross_midnight() {
        let night = window((22, 0), (6, 0));
        assert!(night.contains(at(22, 0)));
        assert!(night.contains(at(23, 59)));
        assert!(night.contains(at(0, 0)));
        assert!(night.contains(at(5, 59)));
        assert!(!night.contains(at(6, 0)));
        assert!(!night.contains(at(21, 59)));
        assert!(!night.contains(at(12, 0)));
    }

    #[test]
    fn a_time_window_ends_at_another_time_than_it_starts() {
        assert_eq!(TimeWindow::new(at(22, 0), at(22, 0)), Err(InvalidWindow));
        assert_eq!(
            InvalidWindow.to_string(),
            "A time window must end at another time than it starts"
        );
    }

    #[test]
    fn days_hold_at_least_one_day_and_list_them_in_week_order() {
        let weekend = Days::new(&[Weekday::Sunday, Weekday::Saturday, Weekday::Sunday]).unwrap();
        assert_eq!(weekend.list(), [Weekday::Saturday, Weekday::Sunday]);
        assert!(weekend.contains(Weekday::Saturday));
        assert!(!weekend.contains(Weekday::Monday));
        assert!(!weekend.contains(Weekday::Friday));
        let monday = Days::new(&[Weekday::Monday]).unwrap();
        assert_eq!(monday.list(), [Weekday::Monday]);
        assert!(!monday.contains(Weekday::Tuesday));
        assert_eq!(Days::new(&[]), Err(NoDays));
        assert_eq!(NoDays.to_string(), "Choose at least one day");
    }

    #[test]
    fn each_condition_checks_the_moment_or_the_state_of_its_light() {
        let kitchen = DeviceId::new("kitchen");
        let state_of = |device: &DeviceId| (device == &kitchen).then_some(OnOff::On);
        let night = Condition::Between(window((22, 0), (6, 0)));
        let saturday = Condition::Days(Days::new(&[Weekday::Saturday]).unwrap());
        let kitchen_on = Condition::Light {
            device: kitchen.clone(),
            on_off: OnOff::On,
        };
        let kitchen_off = Condition::Light {
            device: kitchen.clone(),
            on_off: OnOff::Off,
        };
        let attic_on = Condition::Light {
            device: DeviceId::new("attic"),
            on_off: OnOff::On,
        };

        assert!(night.holds(&moment(21, 23, 0), state_of));
        assert!(!night.holds(&moment(21, 12, 0), state_of));
        assert!(saturday.holds(&moment(26, 12, 0), state_of));
        assert!(!saturday.holds(&moment(21, 12, 0), state_of));
        assert!(kitchen_on.holds(&moment(21, 12, 0), state_of));
        assert!(!kitchen_off.holds(&moment(21, 12, 0), state_of));
        assert!(!attic_on.holds(&moment(21, 12, 0), state_of));
        assert_eq!(kitchen_on.light(), Some(&kitchen));
        assert_eq!(night.light(), None);
        assert_eq!(saturday.light(), None);
    }
}
