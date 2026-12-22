use crate::{
    Crossing, Device, DeviceId, Kind, Level, LocalMoment, OnOff, Reading, TimeOfDay, Weekday,
};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    Between(TimeWindow),
    Light {
        device: DeviceId,
        on_off: OnOff,
    },
    Sensor {
        sensor: DeviceId,
        reading: Reading,
    },
    Level {
        device: DeviceId,
        side: Crossing,
        threshold: Level,
    },
    Days(Days),
}

impl Condition {
    pub fn holds(&self, moment: &LocalMoment, devices: &[Device]) -> bool {
        let find = |id: &DeviceId| devices.iter().find(|device| device.id() == id);
        match self {
            Self::Between(window) => window.contains(moment.time),
            Self::Light { device, on_off } => matches!(
                find(device).map(Device::kind),
                Some(Kind::Light(state)) if state.value.on_off == *on_off
            ),
            Self::Sensor { sensor, reading } => matches!(
                find(sensor).map(Device::kind),
                Some(Kind::Sensor { last: Some(last), .. }) if last.reading == *reading
            ),
            Self::Level {
                device,
                side,
                threshold,
            } => find(device)
                .and_then(|device| device.level(threshold.measure()))
                .is_some_and(|level| side.holds(*threshold, level)),
            Self::Days(days) => days.contains(moment.date.weekday()),
        }
    }

    pub fn light(&self) -> Option<&DeviceId> {
        match self {
            Self::Light { device, .. } => Some(device),
            _ => None,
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
        let since_start = |end: TimeOfDay| {
            let minutes = end.minutes_since_midnight() as i32;
            (minutes - self.from.minutes_since_midnight() as i32).rem_euclid(24 * 60)
        };
        since_start(time) < since_start(self.to)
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
    use crate::{Date, LightValue, Measure, Sense, Sensed, State};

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
    fn each_condition_checks_the_moment_or_a_device() {
        let id = DeviceId::new;
        let at_noon = std::time::SystemTime::UNIX_EPOCH;
        let on = State {
            value: LightValue {
                on_off: OnOff::On,
                brightness: None,
            },
            reported_at: at_noon,
        };
        let open = Sensed {
            reading: Reading::Open,
            at: at_noon,
        };
        let degrees = |value| Level::new(Measure::Temperature, value).unwrap();
        let mut bedroom = Device::climate(id("bedroom"), "Bedroom");
        bedroom.declare([Measure::Temperature, Measure::Humidity]);
        bedroom.record_level(degrees(18.0), at_noon).unwrap();
        let devices = [
            Device::light(id("kitchen"), "Kitchen", on),
            Device::sensor(id("door"), "Door", Sense::Contact, Some(open)),
            Device::sensor(id("hallway"), "Hallway", Sense::Motion, None),
            bedroom,
        ];
        let light = |device, on_off| Condition::Light {
            device: id(device),
            on_off,
        };
        let sensor = |sensor, reading| Condition::Sensor {
            sensor: id(sensor),
            reading,
        };
        let level = |side, threshold| Condition::Level {
            device: id("bedroom"),
            side,
            threshold,
        };
        let night = Condition::Between(window((22, 0), (6, 0)));
        let saturday = Condition::Days(Days::new(&[Weekday::Saturday]).unwrap());
        let noon = moment(21, 12, 0);

        assert!(night.holds(&moment(21, 23, 0), &devices));
        assert!(!night.holds(&noon, &devices));
        assert!(saturday.holds(&moment(26, 12, 0), &devices));
        assert!(!saturday.holds(&noon, &devices));
        for (condition, holds) in [
            (light("kitchen", OnOff::On), true),
            (light("kitchen", OnOff::Off), false),
            (light("attic", OnOff::On), false),
            (light("door", OnOff::On), false),
            (sensor("door", Reading::Open), true),
            (sensor("door", Reading::Closed), false),
            (sensor("hallway", Reading::NoMotion), false),
            (sensor("kitchen", Reading::Open), false),
            (level(Crossing::Below, degrees(18.1)), true),
            (level(Crossing::Below, degrees(18.0)), false),
            (level(Crossing::Above, degrees(17.9)), true),
            (level(Crossing::Above, degrees(18.0)), false),
            (
                level(
                    Crossing::Below,
                    Level::new(Measure::Humidity, 90.0).unwrap(),
                ),
                false,
            ),
        ] {
            assert_eq!(condition.holds(&noon, &devices), holds, "{condition:?}");
        }
        assert_eq!(light("kitchen", OnOff::On).light(), Some(&id("kitchen")));
        assert_eq!(night.light(), None);
        assert_eq!(sensor("door", Reading::Open).light(), None);
    }
}
