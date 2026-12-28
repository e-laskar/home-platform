use crate::{
    Brightness, ColorTemperature, InvalidBrightness, InvalidPosition, InvalidTarget, Position,
    Target, WhiteTones,
};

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
    /// Also turns the light on, and sets its brightness too if given.
    SetColorTemperature {
        temperature: ColorTemperature,
        brightness: Option<Brightness>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandRequest {
    TurnOn,
    TurnOff,
    SetBrightness {
        percent: i64,
    },
    /// By steps, up to 100%.
    Brighten {
        percent: i64,
    },
    /// By steps, down to 1%, so it never turns the light off.
    Dim {
        percent: i64,
    },
    Open,
    Close,
    Stop,
    SetPosition {
        percent: i64,
    },
    SetTarget {
        tenths: i64,
    },
    SetColorTemperature {
        kelvin: i64,
        percent: Option<i64>,
    },
}

impl CommandRequest {
    /// Whether what it does depends on the brightness the light has.
    pub(crate) fn is_a_step(self) -> bool {
        matches!(self, Self::Brighten { .. } | Self::Dim { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NotSupported,
    InvalidBrightness(InvalidBrightness),
    InvalidPosition(InvalidPosition),
    InvalidTarget(InvalidTarget),
    /// The light does not take this color temperature: these are the ones it takes.
    OutOfWhiteTones(WhiteTones),
}
