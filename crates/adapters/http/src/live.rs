use crate::{Api, dto::snapshot};
use application::ports::EventPublisher;
use axum::{
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use domain::Event;
use tokio::sync::broadcast::{self, error::RecvError};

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

pub(crate) async fn live(
    State(api): State<Api>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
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
        let Ok(devices) = snapshot(&api.home) else {
            return;
        };
        let Ok(json) = serde_json::to_string(&devices) else {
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
