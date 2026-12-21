//! Lets developers and tests act on the simulated devices from the outside.

use crate::{calendar::instant_of, schedule::tick};
use adapter_simulated::SimulatedDevices;
use application::Home;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::post,
};
use domain::{DeviceId, OnOff, Press, Retention};
use jiff::{ToSpan, civil::DateTime};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Clone)]
struct Simulator {
    devices: Arc<SimulatedDevices>,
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

pub fn router(devices: Arc<SimulatedDevices>, home: Arc<Home>, retention: Retention) -> Router {
    Router::new()
        .route("/api/simulator/clock", post(run_clock))
        .route("/api/simulator/{id}", post(act))
        .with_state(Simulator {
            devices,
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
    State(Simulator { devices, .. }): State<Simulator>,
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
