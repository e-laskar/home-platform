//! Restores the home from a backup, with the home stopped.

use crate::Settings;
use std::path::{Path, PathBuf};

/// What a restore did.
#[derive(Debug)]
pub struct Restored {
    /// The backup of the home as it was, if there was a home.
    pub saved: Option<PathBuf>,
}

#[derive(Debug)]
pub enum RestoreRefused {
    Failed(String),
}

impl std::fmt::Display for RestoreRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Failed(reason) => write!(f, "The backup could not be restored: {reason}"),
        }
    }
}

impl std::error::Error for RestoreRefused {}

pub fn restore(_settings: &Settings, _backup: &Path) -> Result<Restored, RestoreRefused> {
    Err(RestoreRefused::Failed("not yet".into()))
}
