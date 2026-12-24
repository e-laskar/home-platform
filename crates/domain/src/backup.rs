//! Nightly backups: when they are made, how their files are named, which are kept.

use crate::time::{Date, LocalMoment};

/// How many nightly backups are kept on the drive.
pub const KEPT_BACKUPS: usize = 14;

/// The file of the nightly backup of a day, named `home-YYYY-MM-DD.tar.gz`.
/// Files named otherwise are not backups, and the home leaves them alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct BackupName(Date);

const PREFIX: &str = "home-";
const SUFFIX: &str = ".tar.gz";

impl BackupName {
    pub fn of(date: Date) -> Self {
        Self(date)
    }

    pub fn parse(file: &str) -> Option<Self> {
        let date = file.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
        Date::parse(date).ok().map(Self)
    }

    pub fn date(self) -> Date {
        self.0
    }

    pub fn file(self) -> String {
        format!("{PREFIX}{}{SUFFIX}", self.0)
    }
}

/// Nightly backups are made at 03:00, in the home's time zone.
pub fn is_backup_time(moment: &LocalMoment) -> bool {
    (moment.time.hour(), moment.time.minute()) == (3, 0)
}

/// The backups to delete so only the newest [`KEPT_BACKUPS`] remain, oldest first.
pub fn backups_to_forget(backups: impl IntoIterator<Item = BackupName>) -> Vec<BackupName> {
    let mut backups: Vec<_> = backups.into_iter().collect();
    backups.sort_unstable();
    backups.dedup();
    let extra = backups.len().saturating_sub(KEPT_BACKUPS);
    backups.truncate(extra);
    backups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::TimeOfDay;

    fn day(day: u8) -> Date {
        Date::new(2026, 12, day).unwrap()
    }

    #[test]
    fn a_backup_is_named_after_its_day() {
        let name = BackupName::of(day(8));
        assert_eq!(name.file(), "home-2026-12-08.tar.gz");
        assert_eq!(BackupName::parse("home-2026-12-08.tar.gz"), Some(name));
        assert_eq!(name.date(), day(8));
    }

    #[test]
    fn other_files_are_not_backups() {
        for file in [
            "photos.zip",
            "home-2026-12-08.tar",
            "home-2026-12-08.tar.gz.partial",
            ".home-2026-12-08.tar.gz",
            "home-2026-12-32.tar.gz",
            "house-2026-12-08.tar.gz",
            "home-.tar.gz",
        ] {
            assert_eq!(BackupName::parse(file), None, "{file}");
        }
    }

    #[test]
    fn backups_are_made_at_three_in_the_morning() {
        let at = |hour, minute| LocalMoment {
            date: day(22),
            time: TimeOfDay::new(hour, minute).unwrap(),
            utc_offset_minutes: 60,
        };
        assert!(is_backup_time(&at(3, 0)));
        for (hour, minute) in [(2, 59), (3, 1), (15, 0), (0, 0), (4, 0)] {
            assert!(!is_backup_time(&at(hour, minute)), "{hour}:{minute}");
        }
    }

    #[test]
    fn only_the_newest_fourteen_are_kept() {
        let names = |days: std::ops::RangeInclusive<u8>| days.map(day).map(BackupName::of);

        assert_eq!(backups_to_forget(names(8..=21)), []);
        assert_eq!(
            backups_to_forget(names(8..=22).rev()),
            [BackupName::of(day(8))]
        );
        assert_eq!(
            backups_to_forget(names(1..=17)),
            [1, 2, 3].map(|old| BackupName::of(day(old)))
        );
        assert_eq!(backups_to_forget([]), []);
    }

    #[test]
    fn the_same_backup_listed_twice_counts_once() {
        let mut backups: Vec<_> = (8..=21).map(day).map(BackupName::of).collect();
        backups.push(BackupName::of(day(21)));
        assert_eq!(backups_to_forget(backups), []);
    }
}
