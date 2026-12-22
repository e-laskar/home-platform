use std::{fmt, time::SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sense {
    Contact,
    Motion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    Open,
    Closed,
    Motion,
    NoMotion,
}

impl Reading {
    pub fn sense(self) -> Sense {
        match self {
            Self::Open | Self::Closed => Sense::Contact,
            Self::Motion | Self::NoMotion => Sense::Motion,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sensed {
    pub reading: Reading,
    pub at: SystemTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lasting(u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidLasting;

impl fmt::Display for InvalidLasting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("A duration must be between 1 and 1440 minutes")
    }
}

impl std::error::Error for InvalidLasting {}

const A_MINUTE_IN_MILLIS: i128 = 60_000;

impl Lasting {
    pub fn new(minutes: i64) -> Result<Self, InvalidLasting> {
        match u16::try_from(minutes) {
            Ok(minutes @ 1..=1440) => Ok(Self(minutes)),
            _ => Err(InvalidLasting),
        }
    }

    pub fn minutes(self) -> u16 {
        self.0
    }

    pub(crate) fn is_reached_at(self, tick: SystemTime, since: SystemTime) -> bool {
        let half_a_minute = A_MINUTE_IN_MILLIS / 2;
        let minute = (millis(tick) + half_a_minute).div_euclid(A_MINUTE_IN_MILLIS);
        let elapsed = minute * A_MINUTE_IN_MILLIS - millis(since);
        elapsed.div_euclid(A_MINUTE_IN_MILLIS) == i128::from(self.0)
    }
}

fn millis(time: SystemTime) -> i128 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i128)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(millis: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_millis(millis)
    }

    #[test]
    fn a_duration_lasts_from_a_minute_to_a_day() {
        assert_eq!(Lasting::new(1).map(Lasting::minutes), Ok(1));
        assert_eq!(Lasting::new(1440).map(Lasting::minutes), Ok(1440));
        for refused in [-1, 0, 1441, 65_537] {
            assert_eq!(Lasting::new(refused), Err(InvalidLasting));
        }
        assert_eq!(
            InvalidLasting.to_string(),
            "A duration must be between 1 and 1440 minutes"
        );
    }

    #[test]
    fn it_is_reached_at_exactly_one_tick_even_when_ticks_are_a_little_off() {
        let two_minutes = Lasting::new(2).unwrap();
        for since in [600_000, 600_001, 629_999, 630_000, 659_999] {
            for off in [-900, 0, 3, 900] {
                let reached: Vec<_> = (9..16)
                    .filter(|minute| {
                        let tick = (minute * 60_000_i64 + off) as u64;
                        two_minutes.is_reached_at(at(tick), at(since))
                    })
                    .collect();
                let expected = if since == 600_000 { 12 } else { 13 };
                assert_eq!(reached, [expected], "since {since}, {off} off");
            }
        }
    }
}
