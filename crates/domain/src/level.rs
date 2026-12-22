use crate::DeviceId;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Measure {
    Temperature,
    Humidity,
    Battery,
}

impl Measure {
    pub const ALL: [Self; 3] = [Self::Temperature, Self::Humidity, Self::Battery];

    pub fn name(self) -> &'static str {
        match self {
            Self::Temperature => "temperature",
            Self::Humidity => "humidity",
            Self::Battery => "battery",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|measure| measure.name() == name)
    }

    fn lowest(self) -> i16 {
        match self {
            Self::Temperature => -100,
            Self::Humidity | Self::Battery => 0,
        }
    }

    fn notable_tenths(self) -> u16 {
        match self {
            Self::Temperature => 10,
            Self::Humidity | Self::Battery => 50,
        }
    }
}

const HIGHEST: i16 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    measure: Measure,
    tenths: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidLevel(Measure);

impl fmt::Display for InvalidLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (what, unit) = match self.0 {
            Measure::Temperature => ("temperature", " °C"),
            Measure::Humidity => ("humidity", "%"),
            Measure::Battery => ("battery level", "%"),
        };
        let lowest = self.0.lowest();
        write!(
            f,
            "A {what} must be between {lowest}{unit} and {HIGHEST}{unit}"
        )
    }
}

impl std::error::Error for InvalidLevel {}

impl Level {
    pub fn new(measure: Measure, value: f64) -> Result<Self, InvalidLevel> {
        let within = f64::from(measure.lowest())..=f64::from(HIGHEST);
        if !within.contains(&value) {
            return Err(InvalidLevel(measure));
        }
        let tenths = (value * 10.0).round() as i16;
        Ok(Self { measure, tenths })
    }

    pub fn from_tenths(measure: Measure, tenths: i64) -> Result<Self, InvalidLevel> {
        Self::new(measure, tenths as f64 / 10.0)
    }

    pub fn measure(self) -> Measure {
        self.measure
    }

    pub fn value(self) -> f64 {
        f64::from(self.tenths) / 10.0
    }

    pub fn tenths(self) -> i16 {
        self.tenths
    }

    pub(crate) fn is_notable_after(self, noted: Self) -> bool {
        self.tenths.abs_diff(noted.tenths) >= self.measure.notable_tenths()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    pub device: DeviceId,
    pub from: Level,
    pub to: Level,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crossing {
    Above,
    Below,
}

impl Crossing {
    pub(crate) fn crossed(self, threshold: Level, moved: &Moved) -> bool {
        let (from, to, threshold) = (moved.from.tenths, moved.to.tenths, threshold.tenths);
        match self {
            Self::Above => from <= threshold && threshold < to,
            Self::Below => from >= threshold && threshold > to,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(measure: Measure, value: f64) -> Level {
        Level::new(measure, value).unwrap()
    }

    #[test]
    fn a_level_is_kept_to_the_nearest_tenth() {
        assert_eq!(level(Measure::Temperature, 21.46).value(), 21.5);
        assert_eq!(level(Measure::Temperature, -3.54).value(), -3.5);
        assert_eq!(level(Measure::Humidity, 45.0).tenths(), 450);
        assert_eq!(
            Level::from_tenths(Measure::Battery, 125),
            Ok(level(Measure::Battery, 12.5))
        );
    }

    #[test]
    fn a_level_stays_within_what_its_measure_can_be() {
        for (measure, lowest, highest, told) in [
            (
                Measure::Temperature,
                -100.0,
                100.0,
                "A temperature must be between -100 °C and 100 °C",
            ),
            (
                Measure::Humidity,
                0.0,
                100.0,
                "A humidity must be between 0% and 100%",
            ),
            (
                Measure::Battery,
                0.0,
                100.0,
                "A battery level must be between 0% and 100%",
            ),
        ] {
            assert!(Level::new(measure, lowest).is_ok());
            assert!(Level::new(measure, highest).is_ok());
            for refused in [lowest - 0.1, highest + 0.1, f64::NAN, f64::INFINITY] {
                let refused = Level::new(measure, refused).unwrap_err();
                assert_eq!(refused.to_string(), told);
            }
            assert!(Level::from_tenths(measure, 1001).is_err());
        }
    }

    #[test]
    fn a_measure_is_found_by_its_name() {
        for (name, measure) in [
            ("temperature", Measure::Temperature),
            ("humidity", Measure::Humidity),
            ("battery", Measure::Battery),
        ] {
            assert_eq!(measure.name(), name);
            assert_eq!(Measure::named(name), Some(measure));
        }
        assert_eq!(Measure::named("pressure"), None);
    }

    #[test]
    fn a_threshold_is_crossed_only_by_going_past_it() {
        let crossed = |crossing: Crossing, from, to| {
            let moved = Moved {
                device: DeviceId::new("bedroom"),
                from: level(Measure::Temperature, from),
                to: level(Measure::Temperature, to),
            };
            crossing.crossed(level(Measure::Temperature, 25.0), &moved)
        };

        assert!(crossed(Crossing::Above, 24.0, 25.1));
        assert!(crossed(Crossing::Above, 25.0, 25.1));
        assert!(!crossed(Crossing::Above, 24.0, 25.0));
        assert!(!crossed(Crossing::Above, 25.1, 26.0));
        assert!(!crossed(Crossing::Above, 26.0, 24.0));
        assert!(crossed(Crossing::Below, 26.0, 24.9));
        assert!(crossed(Crossing::Below, 25.0, 24.9));
        assert!(!crossed(Crossing::Below, 26.0, 25.0));
        assert!(!crossed(Crossing::Below, 24.9, 24.0));
        assert!(!crossed(Crossing::Below, 24.0, 26.0));
    }
}
