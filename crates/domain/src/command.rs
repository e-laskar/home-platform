use crate::{Brightness, InvalidBrightness, InvalidPosition, InvalidTarget, Position, Target};

/// A request to change a device. It may fail, so it never changes state itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    TurnOn,
    TurnOff,
    /// Also turns the light on.
    SetBrightness(Brightness),
    Open,
    Close,
    Stop,
    SetPosition(Position),
    SetTarget(Target),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandRequest {
    TurnOn,
    TurnOff,
    SetBrightness { percent: i64 },
    Open,
    Close,
    Stop,
    SetPosition { percent: i64 },
    SetTarget { tenths: i64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NotSupported,
    InvalidBrightness(InvalidBrightness),
    InvalidPosition(InvalidPosition),
    InvalidTarget(InvalidTarget),
}
