//! Nightly backups, and backups downloaded from the dashboard.

use crate::{
    Error, Home,
    ports::{Archiver, BackupDrive, BackupFailed},
};
use domain::{BackupName, Date, Event, backups_to_forget, is_backup_time};
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::SystemTime,
};

/// What the home backs up, and where nightly backups go, if anywhere.
pub struct Backups {
    archiver: Arc<dyn Archiver>,
    drive: Option<Arc<dyn BackupDrive>>,
    /// Remembered, so the dashboard can still tell them once the drive is unplugged.
    known: Mutex<BackupStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupFailure {
    pub at: SystemTime,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BackupStatus {
    /// Whether nightly backups have a folder to go to.
    pub drive: bool,
    /// The day of the newest nightly backup on the drive.
    pub last_good: Option<Date>,
    /// The last nightly backup, if it failed.
    pub last_failure: Option<BackupFailure>,
}

impl Backups {
    pub fn new(archiver: Arc<dyn Archiver>, drive: Option<Arc<dyn BackupDrive>>) -> Self {
        let known = Mutex::new(BackupStatus {
            drive: drive.is_some(),
            ..BackupStatus::default()
        });
        Self {
            archiver,
            drive,
            known,
        }
    }

    fn known(&self) -> MutexGuard<'_, BackupStatus> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn newest_on(drive: &dyn BackupDrive) -> Result<Option<Date>, BackupFailed> {
        let files = drive.files()?;
        let backups = files.iter().filter_map(|file| BackupName::parse(file));
        Ok(backups.max().map(BackupName::date))
    }

    /// Writes the backup of a day, then deletes the oldest ones.
    fn back_up(
        &self,
        drive: &dyn BackupDrive,
        made_at: SystemTime,
        date: Date,
    ) -> Result<(), BackupFailed> {
        let archive = self.archiver.archive(made_at)?;
        drive.keep(&BackupName::of(date).file(), &archive)?;
        let files = drive.files()?;
        let backups = files.iter().filter_map(|file| BackupName::parse(file));
        for old in backups_to_forget(backups) {
            drive.forget(&old.file())?;
        }
        Ok(())
    }
}

impl Home {
    pub fn with_backups(self, backups: Backups) -> Self {
        Self {
            backups: Some(backups),
            ..self
        }
    }

    /// What the dashboard shows about backups.
    pub fn backup_status(&self) -> BackupStatus {
        let Some(backups) = &self.backups else {
            return BackupStatus::default();
        };
        if let Some(drive) = &backups.drive
            && let Ok(newest) = Backups::newest_on(drive.as_ref())
        {
            backups.known().last_good = newest;
        }
        backups.known().clone()
    }

    /// An archive of the home as it is now, to download, with the name of its file.
    pub fn archive_now(&self) -> Result<(String, Vec<u8>), Error> {
        let backups = self
            .backups
            .as_ref()
            .ok_or_else(|| Error::BackupFailed("this home was started without backups".into()))?;
        let now = self.clock.now();
        let today = self.local_moment(self.place.get()?.as_ref(), now)?.date;
        let archive = backups.archiver.archive(now);
        let archive = archive.map_err(|BackupFailed(reason)| Error::BackupFailed(reason))?;
        Ok((BackupName::of(today).file(), archive))
    }

    /// Makes the nightly backup if it is time, and tells the phones if it failed.
    pub async fn back_up_if_due(&self, at: SystemTime) -> Vec<Error> {
        let Some(backups) = &self.backups else {
            return Vec::new();
        };
        let Some(drive) = &backups.drive else {
            return Vec::new();
        };
        let moment = match self
            .place
            .get()
            .map_err(Error::from)
            .and_then(|place| self.local_moment(place.as_ref(), at))
        {
            Ok(moment) => moment,
            Err(failure) => return vec![failure],
        };
        if !is_backup_time(&moment) {
            return Vec::new();
        }
        let made = backups.back_up(drive.as_ref(), at, moment.date);
        {
            let mut known = backups.known();
            match &made {
                Ok(()) => {
                    known.last_good = Some(moment.date);
                    known.last_failure = None;
                }
                Err(BackupFailed(reason)) => {
                    known.last_failure = Some(BackupFailure {
                        at,
                        reason: reason.clone(),
                    });
                }
            }
        }
        self.events.publish(Event::BackupChanged);
        let Err(BackupFailed(reason)) = made else {
            return Vec::new();
        };
        let mut failures = vec![Error::BackupFailed(reason.clone())];
        if self.can_send_alerts() {
            let message = format!("The nightly backup failed: {reason}");
            if let Err(failure) = self.send_alert("Backup", &message).await {
                failures.push(failure);
            }
        }
        failures
    }
}
