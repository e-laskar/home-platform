//! What the application needs from the outside world (driven ports).

use crate::Place;
use domain::{
    Automation, AutomationId, Command, Device, DeviceId, Entry, Event, LocalMoment, Scene, SceneId,
    Setting, Weather,
};
use std::{fmt, future::Future, pin::Pin, time::SystemTime};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The device did not confirm a command in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoResponse;

pub trait DeviceGateway: Send + Sync {
    /// Sends a command and resolves with the value the device confirmed.
    /// Only called with commands the device supports.
    /// Implementations must give up with `NoResponse` rather than wait forever.
    fn send<'a>(
        &'a self,
        device: &'a DeviceId,
        command: Command,
    ) -> BoxFuture<'a, Result<Setting, NoResponse>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageFailed(pub String);

impl fmt::Display for StorageFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Storage failed: {}", self.0)
    }
}

impl std::error::Error for StorageFailed {}

pub trait DeviceRepository: Send + Sync {
    /// All devices, in a stable order.
    fn all(&self) -> Result<Vec<Device>, StorageFailed>;
    fn find(&self, id: &DeviceId) -> Result<Option<Device>, StorageFailed>;
    fn save(&self, device: Device) -> Result<(), StorageFailed>;
}

pub trait AutomationRepository: Send + Sync {
    fn all(&self) -> Result<Vec<(AutomationId, Automation)>, StorageFailed>;
    fn add(&self, automation: Automation) -> Result<AutomationId, StorageFailed>;
    fn replace(&self, id: AutomationId, automation: Automation) -> Result<bool, StorageFailed>;
    fn remove(&self, id: AutomationId) -> Result<bool, StorageFailed>;
}

pub trait SceneRepository: Send + Sync {
    fn all(&self) -> Result<Vec<(SceneId, Scene)>, StorageFailed>;
    fn add(&self, scene: Scene) -> Result<SceneId, StorageFailed>;
    fn replace(&self, id: SceneId, scene: Scene) -> Result<bool, StorageFailed>;
    fn remove(&self, id: SceneId) -> Result<bool, StorageFailed>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryQuery {
    pub device: Option<DeviceId>,
    pub before: Option<u64>,
    pub limit: usize,
}

pub trait History: Send + Sync {
    fn record(&self, entry: Entry) -> Result<(), StorageFailed>;
    fn latest(&self, query: &HistoryQuery) -> Result<Vec<(u64, Entry)>, StorageFailed>;
    fn forget_before(&self, at: SystemTime) -> Result<(), StorageFailed>;
}

pub trait EventPublisher: Send + Sync {
    fn publish(&self, event: Event);
}

pub trait Clock: Send + Sync {
    fn now(&self) -> SystemTime;
}

pub trait PlaceRepository: Send + Sync {
    fn get(&self) -> Result<Option<Place>, StorageFailed>;
    fn set(&self, place: Place) -> Result<(), StorageFailed>;
}

pub trait Calendar: Send + Sync {
    fn local_moment(&self, time_zone: Option<&str>, at: SystemTime) -> Option<LocalMoment>;
}

pub trait Keys: Send + Sync {
    fn password_hash(&self) -> Result<Option<String>, StorageFailed>;
    fn keep_first_password(&self, hash: &str) -> Result<bool, StorageFailed>;
    fn start_session(&self, digest: &str, started_at: SystemTime) -> Result<(), StorageFailed>;
    fn session_started(&self, digest: &str) -> Result<Option<SystemTime>, StorageFailed>;
    fn end_session(&self, digest: &str) -> Result<(), StorageFailed>;
    fn end_all_sessions(&self) -> Result<(), StorageFailed>;
    fn forget_password(&self) -> Result<(), StorageFailed>;
}

pub trait Secrets: Send + Sync {
    fn hash(&self, password: &str) -> String;
    fn matches(&self, password: &str, hash: &str) -> bool;
    fn new_token(&self) -> String;
    fn digest(&self, token: &str) -> String;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertFailed(pub String);

pub trait Alerts: Send + Sync {
    fn send<'a>(
        &'a self,
        title: &'a str,
        message: &'a str,
    ) -> BoxFuture<'a, Result<(), AlertFailed>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeatherFailed(pub String);

pub trait WeatherService: Send + Sync {
    /// Implementations must give up with `WeatherFailed` rather than wait forever.
    fn weather_at<'a>(&'a self, place: &'a Place) -> BoxFuture<'a, Result<Weather, WeatherFailed>>;
}

/// Why a backup could not be made, in words for the people of the home.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupFailed(pub String);

/// Makes an archive of everything the home needs to be restored.
pub trait Archiver: Send + Sync {
    fn archive(&self, made_at: SystemTime) -> Result<Vec<u8>, BackupFailed>;
}

/// The folder nightly backups are kept in, such as on a USB drive.
pub trait BackupDrive: Send + Sync {
    /// The names of the files in the folder, backups or not.
    fn files(&self) -> Result<Vec<String>, BackupFailed>;
    /// Writes a backup so it is either complete or absent, never half written.
    fn keep(&self, file: &str, archive: &[u8]) -> Result<(), BackupFailed>;
    fn forget(&self, file: &str) -> Result<(), BackupFailed>;
}
