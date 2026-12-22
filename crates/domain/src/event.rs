use crate::{AutomationId, DeviceId, Pressed, State};

/// A fact that already happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    StateChanged { device: DeviceId, state: State },
    Renamed { device: DeviceId, name: String },
    Pressed { device: DeviceId, pressed: Pressed },
    AutomationSaved { id: AutomationId },
    AutomationRemoved { id: AutomationId },
    PlaceChanged,
    Appeared { device: DeviceId },
}
