use application::ports::Calendar;
use domain::{Date, LocalMoment, TimeOfDay};
use jiff::{Timestamp, civil::DateTime, tz::TimeZone};
use std::time::SystemTime;

pub(crate) struct ZonedCalendar;

impl Calendar for ZonedCalendar {
    fn local_moment(&self, time_zone: Option<&str>, at: SystemTime) -> Option<LocalMoment> {
        let zoned = Timestamp::try_from(at)
            .ok()?
            .to_zoned_datetime(zone(time_zone)?);
        let date = Date::new(
            i32::from(zoned.year()),
            zoned.month() as u8,
            zoned.day() as u8,
        )
        .ok()?;
        let time = TimeOfDay::new(zoned.hour() as u8, zoned.minute() as u8).ok()?;
        Some(LocalMoment {
            date,
            time,
            utc_offset_minutes: zoned.offset().seconds() / 60,
        })
    }
}

pub(crate) fn instant_of(local: DateTime, time_zone: Option<&str>) -> Option<SystemTime> {
    let zoned = local.to_zoned_datetime(zone(time_zone)?).ok()?;
    SystemTime::try_from(zoned.timestamp()).ok()
}

fn zone(time_zone: Option<&str>) -> Option<TimeZone> {
    match time_zone {
        Some(name) => TimeZone::get(name).ok(),
        None => Some(TimeZone::system()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn utc(date: &str) -> SystemTime {
        let timestamp: jiff::Timestamp = date.parse().unwrap();
        SystemTime::try_from(timestamp).unwrap()
    }

    fn moment(time_zone: Option<&str>, at: &str) -> Option<LocalMoment> {
        ZonedCalendar.local_moment(time_zone, utc(at))
    }

    fn local(month: u8, day: u8, hour: u8, minute: u8, utc_offset_minutes: i32) -> LocalMoment {
        LocalMoment {
            date: Date::new(2026, month, day).unwrap(),
            time: TimeOfDay::new(hour, minute).unwrap(),
            utc_offset_minutes,
        }
    }

    #[test]
    fn an_instant_is_seen_in_the_time_zone_of_the_home_with_its_summer_time() {
        let at = |time_zone, instant| moment(Some(time_zone), instant);
        assert_eq!(
            at("Europe/Paris", "2026-12-21T06:30:59Z"),
            Some(local(12, 21, 7, 30, 60))
        );
        assert_eq!(
            at("Europe/Paris", "2026-06-21T05:30:00Z"),
            Some(local(6, 21, 7, 30, 120))
        );
        assert_eq!(
            at("Australia/Sydney", "2026-12-20T20:30:00Z"),
            Some(local(12, 21, 7, 30, 660))
        );
        assert_eq!(
            at("America/New_York", "2026-12-22T04:59:00Z"),
            Some(local(12, 21, 23, 59, -300))
        );
        assert_eq!(
            at("UTC", "2026-12-21T07:30:00Z"),
            Some(local(12, 21, 7, 30, 0))
        );
    }

    #[test]
    fn a_time_zone_that_does_not_exist_is_not_known() {
        assert_eq!(
            moment(Some("Europe/Atlantis"), "2026-12-21T07:30:00Z"),
            None
        );
        assert_eq!(moment(Some(""), "2026-12-21T07:30:00Z"), None);
    }

    #[test]
    fn without_a_time_zone_the_system_one_is_used() {
        let at = utc("2026-12-21T07:30:00Z");
        let system = ZonedCalendar.local_moment(None, at).unwrap();
        let named = jiff::tz::TimeZone::system().iana_name().map(str::to_owned);
        if let Some(named) = named {
            assert_eq!(ZonedCalendar.local_moment(Some(&named), at), Some(system));
        }
        assert_eq!(
            ZonedCalendar
                .local_moment(None, at + Duration::from_secs(60))
                .unwrap()
                .time
                .minutes_since_midnight(),
            (system.time.minutes_since_midnight() + 1) % (24 * 60)
        );
    }

    #[test]
    fn a_local_time_in_the_home_becomes_an_instant() {
        let at = |time_zone: &str, local: &str| {
            let local: jiff::civil::DateTime = local.parse().unwrap();
            instant_of(local, Some(time_zone))
        };
        assert_eq!(
            at("Europe/Paris", "2026-12-21T07:30"),
            Some(utc("2026-12-21T06:30:00Z"))
        );
        assert_eq!(
            at("Europe/Paris", "2026-06-21T07:30"),
            Some(utc("2026-06-21T05:30:00Z"))
        );
        assert_eq!(at("Europe/Atlantis", "2026-06-21T07:30"), None);
    }
}
