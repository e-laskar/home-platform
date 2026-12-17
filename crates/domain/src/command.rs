use crate::Brightness;

/// A request to change a device. It may fail, so it never changes state itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    TurnOn,
    TurnOff,
    /// Also turns the light on.
    SetBrightness(Brightness),
}
