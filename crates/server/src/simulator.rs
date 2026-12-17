//! Lets developers and tests act on the simulated lights from the outside.

use adapter_simulated::SimulatedLights;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::post,
};
use domain::{DeviceId, OnOff};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Action {
    SwitchAtWall { on: bool },
    SetReachable { reachable: bool },
}

pub fn router(lights: Arc<SimulatedLights>) -> Router {
    Router::new()
        .route("/api/simulator/{id}", post(act))
        .with_state(lights)
}

async fn act(
    State(lights): State<Arc<SimulatedLights>>,
    Path(id): Path<String>,
    Json(action): Json<Action>,
) -> StatusCode {
    let id = DeviceId::new(id);
    let found = match action {
        Action::SwitchAtWall { on } => {
            lights.switch_at_wall(&id, if on { OnOff::On } else { OnOff::Off })
        }
        Action::SetReachable { reachable } => lights.set_reachable(&id, reachable),
    };
    if found {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}
