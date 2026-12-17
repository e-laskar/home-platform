//! Use cases. Depends only on `domain` and on the ports it defines.

pub mod ports;

use domain::{CommandRequest, Device, DeviceId, InvalidBrightness, LightValue, Refusal, State};
use ports::{Clock, DeviceGateway, DeviceRepository, EventPublisher, NoResponse, StorageFailed};
use std::{
    fmt,
    sync::{Arc, Mutex, PoisonError},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    UnknownDevice(DeviceId),
    NotSupported { name: String },
    InvalidBrightness(InvalidBrightness),
    DidNotRespond { name: String },
    StorageFailed(StorageFailed),
}

impl From<StorageFailed> for Error {
    fn from(failure: StorageFailed) -> Self {
        Self::StorageFailed(failure)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownDevice(id) => write!(f, "Unknown device {}", id.as_str()),
            Self::NotSupported { name } => write!(f, "{name} does not support this command"),
            Self::InvalidBrightness(invalid) => invalid.fmt(f),
            Self::DidNotRespond { name } => write!(f, "{name} did not respond"),
            Self::StorageFailed(StorageFailed(reason)) => write!(f, "Storage failed: {reason}"),
        }
    }
}

impl std::error::Error for Error {}

/// The application's use cases, called by driving adapters.
pub struct Home {
    gateway: Arc<dyn DeviceGateway>,
    devices: Arc<dyn DeviceRepository>,
    events: Arc<dyn EventPublisher>,
    clock: Arc<dyn Clock>,
    /// Keeps find + save + publish atomic, so events follow state order.
    recording: Mutex<()>,
}

impl Home {
    pub fn new(
        gateway: Arc<dyn DeviceGateway>,
        devices: Arc<dyn DeviceRepository>,
        events: Arc<dyn EventPublisher>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            gateway,
            devices,
            events,
            clock,
            recording: Mutex::new(()),
        }
    }

    pub fn devices(&self) -> Result<Vec<Device>, Error> {
        Ok(self.devices.all()?)
    }

    /// Sends a command, and records the new state only once the device confirms it.
    pub async fn send_command(
        &self,
        id: &DeviceId,
        request: CommandRequest,
    ) -> Result<Device, Error> {
        let device = self.find(id)?;
        let command = device
            .command_for(request)
            .map_err(|refusal| match refusal {
                Refusal::NotSupported => Error::NotSupported {
                    name: device.name().to_owned(),
                },
                Refusal::InvalidBrightness(invalid) => Error::InvalidBrightness(invalid),
            })?;
        let confirmed =
            self.gateway
                .send(id, command)
                .await
                .map_err(|NoResponse| Error::DidNotRespond {
                    name: device.name().to_owned(),
                })?;
        self.record_state(id, confirmed)
    }

    /// Records a value reported by a device, whatever caused the change.
    pub fn record_state(&self, id: &DeviceId, value: LightValue) -> Result<Device, Error> {
        let _guard = self
            .recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut device = self.find(id)?;
        let event = device.record(State {
            value,
            reported_at: self.clock.now(),
        });
        self.devices.save(device.clone())?;
        if let Some(event) = event {
            self.events.publish(event);
        }
        Ok(device)
    }

    fn find(&self, id: &DeviceId) -> Result<Device, Error> {
        self.devices
            .find(id)?
            .ok_or_else(|| Error::UnknownDevice(id.clone()))
    }
}

#[cfg(test)]
mod tests;
