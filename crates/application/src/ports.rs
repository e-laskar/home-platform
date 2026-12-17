//! What the application needs from the outside world (driven ports).

use domain::{Command, Device, DeviceId, Event, LightValue};
use std::{future::Future, pin::Pin, time::SystemTime};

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
    ) -> BoxFuture<'a, Result<LightValue, NoResponse>>;
}

pub trait DeviceRepository: Send + Sync {
    /// All devices, in a stable order.
    fn all(&self) -> Vec<Device>;
    fn find(&self, id: &DeviceId) -> Option<Device>;
    fn save(&self, device: Device);
}

pub trait EventPublisher: Send + Sync {
    fn publish(&self, event: Event);
}

pub trait Clock: Send + Sync {
    fn now(&self) -> SystemTime;
}
