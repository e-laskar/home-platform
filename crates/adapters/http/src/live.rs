use crate::{Api, dto::snapshot};
use application::ports::EventPublisher;
use axum::{
    extract::{
        State,
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade, close_code},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use domain::Event;
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};
use tokio::sync::broadcast::{self, error::RecvError};

/// Tells open dashboards that something changed.
#[derive(Clone)]
pub struct LiveFeed {
    changes: broadcast::Sender<()>,
    last_failure: Arc<Mutex<Option<LoggedFailure>>>,
}

struct LoggedFailure {
    reason: String,
    at: Instant,
}

const LOG_A_LASTING_FAILURE_EVERY: Duration = Duration::from_secs(10 * 60);

impl Default for LiveFeed {
    fn default() -> Self {
        Self {
            changes: broadcast::channel(16).0,
            last_failure: Arc::default(),
        }
    }
}

impl LiveFeed {
    fn failure_is_worth_logging(&self, reason: &str, now: Instant) -> bool {
        let mut last = self.last_failure();
        let already_logged = last.as_ref().is_some_and(|logged| {
            logged.reason == reason && now.duration_since(logged.at) < LOG_A_LASTING_FAILURE_EVERY
        });
        if !already_logged {
            *last = Some(LoggedFailure {
                reason: reason.to_owned(),
                at: now,
            });
        }
        !already_logged
    }

    fn works_again(&self) {
        *self.last_failure() = None;
    }

    fn last_failure(&self) -> MutexGuard<'_, Option<LoggedFailure>> {
        self.last_failure
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl EventPublisher for LiveFeed {
    fn publish(&self, _: Event) {
        // Fails only when no dashboard is open.
        let _ = self.changes.send(());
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
    let mut changes = api.feed.changes.subscribe();
    loop {
        let update = update_for(&api);
        let closing = matches!(update, Message::Close(_));
        if socket.send(update).await.is_err() || closing {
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

fn update_for(api: &Api) -> Message {
    let devices = snapshot(&api.home).map_err(|error| error.to_string());
    match devices.and_then(|devices| serde_json::to_string(&devices).map_err(|e| e.to_string())) {
        Ok(json) => {
            api.feed.works_again();
            Message::Text(json.into())
        }
        Err(reason) => {
            if api.feed.failure_is_worth_logging(&reason, Instant::now()) {
                eprintln!("closing live feeds until this is fixed: {reason}");
            }
            Message::Close(Some(CloseFrame {
                code: close_code::ERROR,
                reason: cut_to_fit(reason).into(),
            }))
        }
    }
}

fn cut_to_fit(mut reason: String) -> String {
    let mut end = reason.len().min(MAX_CLOSE_REASON_BYTES);
    while !reason.is_char_boundary(end) {
        end -= 1;
    }
    reason.truncate(end);
    reason
}

const MAX_CLOSE_REASON_BYTES: usize = 123;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::api_whose_storage_fails_with;

    fn closing_reason(reason: &str) -> (u16, String) {
        let api = api_whose_storage_fails_with(reason);
        let Message::Close(Some(frame)) = update_for(&api) else {
            panic!("a feed that cannot read the home closes");
        };
        (frame.code, frame.reason.to_string())
    }

    #[test]
    fn a_storage_failure_closes_the_feed_with_its_reason() {
        let expected = (1011, "Storage failed: disk is full".to_owned());
        assert_eq!(closing_reason("disk is full"), expected);
    }

    #[test]
    fn a_failure_is_logged_again_when_it_changes_lasts_or_comes_back() {
        let feed = LiveFeed::default();
        let start = Instant::now();
        let later = |minutes: u64| start + Duration::from_secs(60 * minutes);

        assert!(feed.failure_is_worth_logging("disk is full", start));
        assert!(!feed.failure_is_worth_logging("disk is full", later(9)));
        assert!(feed.failure_is_worth_logging("disk is full", later(10)));
        assert!(feed.failure_is_worth_logging("database is locked", later(11)));
        feed.works_again();
        assert!(feed.failure_is_worth_logging("database is locked", later(12)));
    }

    #[test]
    fn a_long_reason_is_cut_to_fit_in_a_close_frame() {
        let (_, reason) = closing_reason(&"é".repeat(100));

        assert_eq!(reason.len(), 122);
        assert!(reason.ends_with('é'));
    }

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
