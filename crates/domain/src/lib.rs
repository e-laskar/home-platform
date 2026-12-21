//! Business rules. No I/O and no dependency on other project crates.

mod automation;
mod button;
mod command;
mod device;
mod event;
mod light;

pub use automation::{Action, Automation, AutomationId, AutomationRefusal, Trigger};
pub use button::{Press, Pressed};
pub use command::{Command, CommandRequest, Refusal};
pub use device::{Device, DeviceId, InvalidName, Kind, State};
pub use event::Event;
pub use light::{Brightness, InvalidBrightness, LightValue, OnOff};
