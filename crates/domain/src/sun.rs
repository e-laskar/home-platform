use crate::Date;
use std::{f64::consts::PI, fmt};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SunEvent {
    Sunrise,
    Sunset,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Location {
    latitude: f64,
    longitude: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidLocation;

impl fmt::Display for InvalidLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("A latitude must be between -90 and 90, and a longitude between -180 and 180")
    }
}

impl std::error::Error for InvalidLocation {}

impl Location {
    pub fn new(latitude: f64, longitude: f64) -> Result<Self, InvalidLocation> {
        if (-90.0..=90.0).contains(&latitude) && (-180.0..=180.0).contains(&longitude) {
            Ok(Self {
                latitude,
                longitude,
            })
        } else {
            Err(InvalidLocation)
        }
    }

    pub fn latitude(self) -> f64 {
        self.latitude
    }

    pub fn longitude(self) -> f64 {
        self.longitude
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SunOffset(i16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidOffset;

impl fmt::Display for InvalidOffset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "An offset must be between -{MAX_OFFSET_MINUTES} and {MAX_OFFSET_MINUTES} minutes"
        )
    }
}

impl std::error::Error for InvalidOffset {}

const MAX_OFFSET_MINUTES: i16 = 12 * 60;

impl SunOffset {
    pub fn new(minutes: i16) -> Result<Self, InvalidOffset> {
        if (-MAX_OFFSET_MINUTES..=MAX_OFFSET_MINUTES).contains(&minutes) {
            Ok(Self(minutes))
        } else {
            Err(InvalidOffset)
        }
    }

    pub fn minutes(self) -> i16 {
        self.0
    }
}

const SUN_BELOW_THE_HORIZON_DEGREES: f64 = 90.833;

pub fn sun_time_in_utc_minutes(event: SunEvent, date: Date, location: Location) -> Option<f64> {
    let year_angle = 2.0 * PI / 365.0 * f64::from(date.day_of_year() - 1);
    let harmonic = |n: f64| ((n * year_angle).cos(), (n * year_angle).sin());
    let (cos1, sin1) = harmonic(1.0);
    let (cos2, sin2) = harmonic(2.0);
    let (cos3, sin3) = harmonic(3.0);
    let equation_of_time =
        229.18 * (0.000075 + 0.001868 * cos1 - 0.032077 * sin1 - 0.014615 * cos2 - 0.040849 * sin2);
    let declination = 0.006918 - 0.399912 * cos1 + 0.070257 * sin1 - 0.006758 * cos2
        + 0.000907 * sin2
        - 0.002697 * cos3
        + 0.00148 * sin3;
    let latitude = location.latitude.to_radians();
    let cos_hour_angle = SUN_BELOW_THE_HORIZON_DEGREES.to_radians().cos()
        / (latitude.cos() * declination.cos())
        - latitude.tan() * declination.tan();
    if !(-1.0..=1.0).contains(&cos_hour_angle) {
        return None;
    }
    let hour_angle = cos_hour_angle.acos().to_degrees();
    let hour_angle = match event {
        SunEvent::Sunrise => hour_angle,
        SunEvent::Sunset => -hour_angle,
    };
    Some(720.0 - 4.0 * (location.longitude + hour_angle) - equation_of_time)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paris() -> Location {
        Location::new(48.8566, 2.3522).unwrap()
    }

    fn utc_minutes(event: SunEvent, date: (i32, u8, u8), location: Location) -> Option<f64> {
        let (year, month, day) = date;
        sun_time_in_utc_minutes(event, Date::new(year, month, day).unwrap(), location)
    }

    fn assert_within_two_minutes(computed: Option<f64>, published: (i32, i32)) {
        let (hour, minute) = published;
        let published = f64::from(hour * 60 + minute);
        let computed = computed.expect("the sun rises and sets that day");
        assert!(
            (computed - published).abs() <= 2.0,
            "computed {computed} minutes, published {published}"
        );
    }

    #[test]
    fn sunrise_and_sunset_match_the_published_times_in_utc() {
        let winter = (2026, 12, 21);
        let summer = (2026, 6, 21);
        assert_within_two_minutes(utc_minutes(SunEvent::Sunrise, winter, paris()), (7, 42));
        assert_within_two_minutes(utc_minutes(SunEvent::Sunset, winter, paris()), (15, 56));
        assert_within_two_minutes(utc_minutes(SunEvent::Sunrise, summer, paris()), (3, 47));
        assert_within_two_minutes(utc_minutes(SunEvent::Sunset, summer, paris()), (19, 58));

        let sydney = Location::new(-33.8688, 151.2093).unwrap();
        assert_within_two_minutes(utc_minutes(SunEvent::Sunrise, winter, sydney), (-5, -18));
        assert_within_two_minutes(utc_minutes(SunEvent::Sunset, winter, sydney), (9, 5));
    }

    #[test]
    fn sunrise_and_sunset_stay_as_the_noaa_formulas_give_them_to_the_hundredth_of_a_minute() {
        let reykjavik = Location::new(64.1466, -21.9426).unwrap();
        let expected = [
            (paris(), (12, 21), 460.9973, 955.8440),
            (paris(), (3, 20), 355.8018, 1081.7088),
            (paris(), (6, 21), 226.4239, 1197.4150),
            (paris(), (9, 23), 336.7453, 1069.1531),
            (paris(), (2, 5), 436.3058, 1012.3498),
            (paris(), (11, 3), 399.3139, 989.1380),
            (reykjavik, (12, 21), 681.7732, 929.4266),
            (reykjavik, (3, 20), 452.0992, 1179.7698),
            (reykjavik, (6, 21), 174.3529, 1443.8444),
            (reykjavik, (9, 23), 430.4311, 1169.8257),
            (reykjavik, (2, 5), 598.7747, 1044.2393),
            (reykjavik, (11, 3), 554.5745, 1028.2357),
        ];

        for (location, (month, day), sunrise, sunset) in expected {
            for (event, minutes) in [(SunEvent::Sunrise, sunrise), (SunEvent::Sunset, sunset)] {
                let computed = utc_minutes(event, (2026, month, day), location).unwrap();
                assert!(
                    (computed - minutes).abs() < 0.01,
                    "{event:?} on {month}/{day}: computed {computed}, expected {minutes}"
                );
            }
        }
    }

    #[test]
    fn there_is_no_sunrise_in_the_polar_night_nor_sunset_under_the_midnight_sun() {
        let tromso = Location::new(69.6496, 18.956).unwrap();
        for event in [SunEvent::Sunrise, SunEvent::Sunset] {
            assert_eq!(utc_minutes(event, (2026, 12, 21), tromso), None);
            assert_eq!(utc_minutes(event, (2026, 6, 21), tromso), None);
        }
    }

    #[test]
    fn a_location_is_on_earth() {
        assert!(Location::new(90.0, 180.0).is_ok());
        assert!(Location::new(-90.0, -180.0).is_ok());
        let paris = paris();
        assert_eq!((paris.latitude(), paris.longitude()), (48.8566, 2.3522));
        for (latitude, longitude) in [
            (90.1, 0.0),
            (-90.1, 0.0),
            (0.0, 180.1),
            (0.0, -180.1),
            (f64::NAN, 0.0),
        ] {
            assert_eq!(Location::new(latitude, longitude), Err(InvalidLocation));
        }
        assert_eq!(
            InvalidLocation.to_string(),
            "A latitude must be between -90 and 90, and a longitude between -180 and 180"
        );
    }

    #[test]
    fn an_offset_is_at_most_twelve_hours() {
        assert_eq!(SunOffset::new(-720).map(SunOffset::minutes), Ok(-720));
        assert_eq!(SunOffset::new(720).map(SunOffset::minutes), Ok(720));
        for minutes in [-721, 721] {
            assert_eq!(SunOffset::new(minutes), Err(InvalidOffset));
        }
        assert_eq!(
            InvalidOffset.to_string(),
            "An offset must be between -720 and 720 minutes"
        );
    }
}
