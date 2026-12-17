//! REST and WebSocket API, plus the static files of the dashboard.

use application::{Error, Home, ports::EventPublisher};
use axum::{
    Json, Router,
    extract::{
        Path, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use domain::{Brightness, Command, Device, DeviceId, Event, InvalidBrightness, OnOff};
use serde::{Deserialize, Serialize};
use std::{path::Path as FilePath, sync::Arc, time::UNIX_EPOCH};
use tokio::sync::broadcast::{self, error::RecvError};
use tower_http::services::ServeDir;

/// Tells open dashboards that something changed.
#[derive(Clone)]
pub struct LiveFeed(broadcast::Sender<()>);

impl Default for LiveFeed {
    fn default() -> Self {
        Self(broadcast::channel(16).0)
    }
}

impl EventPublisher for LiveFeed {
    fn publish(&self, _: Event) {
        // Fails only when no dashboard is open.
        let _ = self.0.send(());
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceDto {
    id: String,
    name: String,
    on: bool,
    /// Percentage, or null if the light cannot be dimmed.
    brightness: Option<u8>,
    /// Milliseconds since the Unix epoch.
    reported_at: u64,
}

impl From<Device> for DeviceDto {
    fn from(device: Device) -> Self {
        let domain::State { value, reported_at } = device.state();
        let since_epoch = reported_at.duration_since(UNIX_EPOCH);
        Self {
            id: device.id().as_str().to_owned(),
            name: device.name().to_owned(),
            on: value.on_off == OnOff::On,
            brightness: value.brightness.map(Brightness::percent),
            reported_at: since_epoch.map_or(0, |elapsed| elapsed.as_millis() as u64),
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum CommandDto {
    TurnOn,
    TurnOff,
    SetBrightness { percent: i64 },
}

impl TryFrom<CommandDto> for Command {
    type Error = InvalidBrightness;

    fn try_from(command: CommandDto) -> Result<Self, InvalidBrightness> {
        Ok(match command {
            CommandDto::TurnOn => Self::TurnOn,
            CommandDto::TurnOff => Self::TurnOff,
            CommandDto::SetBrightness { percent } => Self::SetBrightness(Brightness::new(percent)?),
        })
    }
}

#[derive(Clone)]
struct Api {
    home: Arc<Home>,
    feed: LiveFeed,
}

pub fn router(home: Arc<Home>, feed: LiveFeed, dashboard: &FilePath) -> Router {
    Router::new()
        .route("/api/devices", get(list_devices))
        .route("/api/devices/{id}/commands", post(send_command))
        .route("/api/live", get(live))
        .with_state(Api { home, feed })
        .fallback_service(ServeDir::new(dashboard))
}

fn snapshot(home: &Home) -> Vec<DeviceDto> {
    home.devices().into_iter().map(DeviceDto::from).collect()
}

async fn list_devices(State(api): State<Api>) -> Json<Vec<DeviceDto>> {
    Json(snapshot(&api.home))
}

async fn send_command(
    State(api): State<Api>,
    Path(id): Path<String>,
    Json(command): Json<CommandDto>,
) -> Response {
    let Ok(command) = Command::try_from(command) else {
        let message = "Brightness must be between 1% and 100%";
        return failure(StatusCode::UNPROCESSABLE_ENTITY, message);
    };
    match api.home.send_command(&DeviceId::new(id), command).await {
        Ok(device) => Json(DeviceDto::from(device)).into_response(),
        Err(error) => {
            let status = match error {
                Error::UnknownDevice(_) => StatusCode::NOT_FOUND,
                Error::NotSupported { .. } => StatusCode::UNPROCESSABLE_ENTITY,
                Error::DidNotRespond { .. } => StatusCode::GATEWAY_TIMEOUT,
            };
            failure(status, &error.to_string())
        }
    }
}

fn failure(status: StatusCode, message: &str) -> Response {
    let body = serde_json::json!({ "message": message });
    (status, Json(body)).into_response()
}

async fn live(State(api): State<Api>, headers: HeaderMap, upgrade: WebSocketUpgrade) -> Response {
    if !same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    upgrade.on_upgrade(move |socket| stream_devices(socket, api))
}

/// Browsers do not apply the same-origin policy to WebSockets, so without this
/// check any website open on the local network could read the state of the home.
fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true; // Not a browser.
    };
    let authority = origin.to_str().ok().and_then(|o| o.split_once("://"));
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    matches!((authority, host), (Some((_, a)), Some(h)) if a == h)
}

/// Sends every device on connection and after each change, so a client that
/// missed an update is always corrected by the next message.
async fn stream_devices(mut socket: WebSocket, api: Api) {
    // Subscribe before the first snapshot, so no change falls in between.
    let mut changes = api.feed.0.subscribe();
    loop {
        let Ok(json) = serde_json::to_string(&snapshot(&api.home)) else {
            return;
        };
        if socket.send(Message::Text(json.into())).await.is_err() {
            return;
        }
        loop {
            tokio::select! {
                change = changes.recv() => match change {
                    Ok(()) | Err(RecvError::Lagged(_)) => break,
                    Err(RecvError::Closed) => return,
                },
                incoming = socket.recv() => match incoming {
                    Some(Ok(_)) => {}
                    Some(Err(_)) | None => return,
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(origin: Option<&'static str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, "home.local:8080".parse().unwrap());
        if let Some(origin) = origin {
            headers.insert(header::ORIGIN, origin.parse().unwrap());
        }
        headers
    }

    #[test]
    fn only_our_own_pages_and_non_browsers_may_open_the_live_feed() {
        assert!(same_origin(&headers(Some("http://home.local:8080"))));
        assert!(same_origin(&headers(None)));
        assert!(!same_origin(&headers(Some("https://example.com"))));
        assert!(!same_origin(&headers(Some("null"))));
    }
}
