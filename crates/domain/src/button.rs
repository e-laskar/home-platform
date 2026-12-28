use crate::{InvalidName, device::checked_name};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Short,
    Double,
    Long,
}

/// The name of one of the buttons of a switch that has several, such as "On".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ButtonName(String);

impl ButtonName {
    pub fn new(name: &str) -> Result<Self, InvalidName> {
        Ok(Self(checked_name(name)?.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pressed {
    pub press: Press,
    /// Which button, on a switch that has several.
    pub which: Option<ButtonName>,
    pub at: SystemTime,
}
