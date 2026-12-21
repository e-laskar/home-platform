//! Lets developers and tests act on the simulated devices from the outside.

use adapter_simulated::SimulatedDevices;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::post,
};
use domain::{DeviceId, OnOff, Press};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Action {
    SwitchAtWall { on: bool },
    SetReachable { reachable: bool },
    Press { press: PressDto },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum PressDto {
    Short,
    Double,
    Long,
}

impl From<PressDto> for Press {
    fn from(press: PressDto) -> Self {
        match press {
            PressDto::Short => Self::Short,
            PressDto::Double => Self::Double,
            PressDto::Long => Self::Long,
        }
    }
}

pub fn router(devices: Arc<SimulatedDevices>) -> Router {
    Router::new()
        .route("/api/simulator/{id}", post(act))
        .with_state(devices)
}

async fn act(
    State(devices): State<Arc<SimulatedDevices>>,
    Path(id): Path<String>,
    Json(action): Json<Action>,
) -> StatusCode {
    let id = DeviceId::new(id);
    let found = match action {
        Action::SwitchAtWall { on } => {
            devices.switch_at_wall(&id, if on { OnOff::On } else { OnOff::Off })
        }
        Action::SetReachable { reachable } => devices.set_reachable(&id, reachable),
        Action::Press { press } => devices.press(&id, press.into()),
    };
    if found {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}
