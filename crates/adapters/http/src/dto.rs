use application::{Error, Home};
use domain::{Brightness, CommandRequest, Device, OnOff};
use serde::{Deserialize, Serialize};
use std::time::UNIX_EPOCH;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeviceDto {
    id: String,
    name: String,
    on: bool,
    /// Percentage, or null if the light cannot be dimmed.
    brightness: Option<u8>,
    /// Milliseconds since the Unix epoch.
    reported_at: u64,
}

impl From<Device> for DeviceDto {
    fn from(device: Device) -> Self {
        let domain::State { value, reported_at } = device.state();
        let since_epoch = reported_at.duration_since(UNIX_EPOCH);
        Self {
            id: device.id().as_str().to_owned(),
            name: device.name().to_owned(),
            on: value.on_off == OnOff::On,
            brightness: value.brightness.map(Brightness::percent),
            reported_at: since_epoch.map_or(0, |elapsed| elapsed.as_millis() as u64),
        }
    }
}

pub(crate) fn snapshot(home: &Home) -> Result<Vec<DeviceDto>, Error> {
    Ok(home.devices()?.into_iter().map(DeviceDto::from).collect())
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum CommandDto {
    TurnOn,
    TurnOff,
    SetBrightness { percent: i64 },
}

impl From<CommandDto> for CommandRequest {
    fn from(command: CommandDto) -> Self {
        match command {
            CommandDto::TurnOn => Self::TurnOn,
            CommandDto::TurnOff => Self::TurnOff,
            CommandDto::SetBrightness { percent } => Self::SetBrightness { percent },
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct NameDto {
    pub(crate) name: String,
}
