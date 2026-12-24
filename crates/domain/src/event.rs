use crate::{AutomationId, DeviceId, Level, Pressed, SceneId, Sensed, State};
use std::time::SystemTime;

/// A fact that already happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    StateChanged {
        device: DeviceId,
        state: State,
    },
    Renamed {
        device: DeviceId,
        name: String,
    },
    Moved {
        device: DeviceId,
        room: Option<String>,
    },
    Pressed {
        device: DeviceId,
        pressed: Pressed,
    },
    Sensed {
        device: DeviceId,
        sensed: Sensed,
    },
    Measured {
        device: DeviceId,
        level: Level,
        at: SystemTime,
        notable: bool,
    },
    AutomationSaved {
        id: AutomationId,
    },
    AutomationRemoved {
        id: AutomationId,
    },
    SceneSaved {
        id: SceneId,
    },
    SceneRemoved {
        id: SceneId,
    },
    PlaceChanged,
    /// A backup was made, or failed.
    BackupChanged,
    Appeared {
        device: DeviceId,
    },
}
