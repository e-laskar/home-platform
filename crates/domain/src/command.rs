use crate::{Brightness, InvalidBrightness};

/// A request to change a device. It may fail, so it never changes state itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    TurnOn,
    TurnOff,
    /// Also turns the light on.
    SetBrightness(Brightness),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandRequest {
    TurnOn,
    TurnOff,
    SetBrightness { percent: i64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NotSupported,
    InvalidBrightness(InvalidBrightness),
}
