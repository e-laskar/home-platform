//! Lets developers and tests act on the simulated devices from the outside.

use crate::{calendar::instant_of, schedule::tick};
use adapter_integrations::{Integrations, Unsimulated};
use adapter_simulated::SimulatedDevices;
use application::Home;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
};
use domain::{DeviceId, OnOff, Press, Retention};
use jiff::{ToSpan, civil::DateTime};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Clone)]
struct Simulator {
    devices: Arc<SimulatedDevices>,
    integrations: Integrations,
    home: Arc<Home>,
    retention: Retention,
}

#[derive(Deserialize)]
struct ClockRun {
    date: String,
    from: String,
    to: String,
}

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

pub fn router(
    devices: Arc<SimulatedDevices>,
    integrations: Integrations,
    home: Arc<Home>,
    retention: Retention,
) -> Router {
    Router::new()
        .route("/api/simulator/clock", post(run_clock))
        .route("/api/simulator/{id}", post(act))
        .with_state(Simulator {
            devices,
            integrations,
            home,
            retention,
        })
}

async fn run_clock(State(simulator): State<Simulator>, Json(run): Json<ClockRun>) -> StatusCode {
    let local = |time: &str| format!("{}T{time}", run.date).parse::<DateTime>();
    let (Ok(mut minute), Ok(last)) = (local(&run.from), local(&run.to)) else {
        return StatusCode::UNPROCESSABLE_ENTITY;
    };
    let Ok(place) = simulator.home.place() else {
        return StatusCode::INTERNAL_SERVER_ERROR;
    };
    let time_zone = place.map(|place| place.time_zone);
    while minute <= last {
        let Some(at) = instant_of(minute, time_zone.as_deref()) else {
            return StatusCode::UNPROCESSABLE_ENTITY;
        };
        tick(&simulator.home, at, simulator.retention).await;
        let Ok(next) = minute.checked_add(1.minute()) else {
            break;
        };
        minute = next;
    }
    StatusCode::NO_CONTENT
}

async fn act(
    State(simulator): State<Simulator>,
    Path(id): Path<String>,
    Json(action): Json<Value>,
) -> Response {
    let id = DeviceId::new(id);
    if simulator.integrations.owns(&id) {
        return match simulator.integrations.simulate(&id, action).await {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(Unsimulated::UnknownDevice) => StatusCode::NOT_FOUND.into_response(),
            Err(Unsimulated::NoResponse) => told(
                StatusCode::GATEWAY_TIMEOUT,
                &format!("The integration of {} did not respond", id.as_str()),
            ),
            Err(Unsimulated::Failed(reason)) => told(StatusCode::UNPROCESSABLE_ENTITY, &reason),
        };
    }
    let Ok(action) = serde_json::from_value::<Action>(action) else {
        return told(
            StatusCode::UNPROCESSABLE_ENTITY,
            "This action is not understood",
        );
    };
    let devices = &simulator.devices;
    let found = match action {
        Action::SwitchAtWall { on } => {
            devices.switch_at_wall(&id, if on { OnOff::On } else { OnOff::Off })
        }
        Action::SetReachable { reachable } => devices.set_reachable(&id, reachable),
        Action::Press { press } => devices.press(&id, press.into()),
    };
    if found {
        StatusCode::NO_CONTENT.into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

fn told(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "message": message }))).into_response()
}
