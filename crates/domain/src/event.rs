use crate::{AutomationId, DeviceId, Pressed, Sensed, State};

/// A fact that already happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    StateChanged { device: DeviceId, state: State },
    Renamed { device: DeviceId, name: String },
    Pressed { device: DeviceId, pressed: Pressed },
    Sensed { device: DeviceId, sensed: Sensed },
    AutomationSaved { id: AutomationId },
    AutomationRemoved { id: AutomationId },
    PlaceChanged,
    Appeared { device: DeviceId },
}
