use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeOfDay(u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidTime;

impl fmt::Display for InvalidTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("A time must be between 00:00 and 23:59")
    }
}

impl std::error::Error for InvalidTime {}

impl TimeOfDay {
    pub fn new(hour: u8, minute: u8) -> Result<Self, InvalidTime> {
        if hour < 24 && minute < 60 {
            Ok(Self(u16::from(hour) * 60 + u16::from(minute)))
        } else {
            Err(InvalidTime)
        }
    }

    pub fn hour(self) -> u8 {
        (self.0 / 60) as u8
    }

    pub fn minute(self) -> u8 {
        (self.0 % 60) as u8
    }

    pub fn minutes_since_midnight(self) -> u16 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    year: i32,
    month: u8,
    day: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidDate;

impl fmt::Display for InvalidDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("This date does not exist")
    }
}

impl std::error::Error for InvalidDate {}

const DAYS_BEFORE_MONTH: [u16; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];

impl Date {
    pub fn new(year: i32, month: u8, day: u8) -> Result<Self, InvalidDate> {
        let days_in_month = match month {
            2 if is_leap(year) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return Err(InvalidDate),
        };
        if (1..=days_in_month).contains(&day) {
            Ok(Self { year, month, day })
        } else {
            Err(InvalidDate)
        }
    }

    pub fn day_of_year(self) -> u16 {
        let leap_day = u16::from(self.month > 2 && is_leap(self.year));
        DAYS_BEFORE_MONTH[usize::from(self.month - 1)] + leap_day + u16::from(self.day)
    }
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalMoment {
    pub date: Date,
    pub time: TimeOfDay,
    pub utc_offset_minutes: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_of_day_goes_from_00_00_to_23_59() {
        let half_past_seven = TimeOfDay::new(7, 30).unwrap();
        assert_eq!((half_past_seven.hour(), half_past_seven.minute()), (7, 30));
        assert_eq!(half_past_seven.minutes_since_midnight(), 450);
        assert_eq!(
            TimeOfDay::new(23, 59).unwrap().minutes_since_midnight(),
            1439
        );
        assert_eq!(TimeOfDay::new(0, 0).unwrap().minutes_since_midnight(), 0);
        for (hour, minute) in [(24, 0), (7, 60)] {
            assert_eq!(TimeOfDay::new(hour, minute), Err(InvalidTime));
        }
        assert_eq!(
            InvalidTime.to_string(),
            "A time must be between 00:00 and 23:59"
        );
    }

    #[test]
    fn a_date_exists_in_the_calendar_and_knows_its_day_of_the_year() {
        let day_of_year = |year, month, day| Date::new(year, month, day).unwrap().day_of_year();

        assert_eq!(day_of_year(2026, 1, 1), 1);
        assert_eq!(day_of_year(2026, 3, 1), 60);
        assert_eq!(day_of_year(2024, 3, 1), 61);
        assert_eq!(day_of_year(2024, 2, 29), 60);
        assert_eq!(day_of_year(2000, 3, 1), 61);
        assert_eq!(day_of_year(2100, 3, 1), 60);
        assert_eq!(day_of_year(2026, 12, 31), 365);
        assert_eq!(day_of_year(2024, 12, 31), 366);
        assert!(Date::new(2024, 2, 29).is_ok());
        for (year, month, day) in [
            (2026, 2, 29),
            (2026, 4, 31),
            (2026, 13, 1),
            (2026, 0, 1),
            (2026, 1, 0),
        ] {
            assert_eq!(Date::new(year, month, day), Err(InvalidDate));
        }
        assert_eq!(InvalidDate.to_string(), "This date does not exist");
    }
}
