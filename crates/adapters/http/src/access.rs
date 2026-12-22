use crate::devices::failure;
use application::{Access, AccessError, Token};
use axum::{
    Json, Router,
    extract::{Request, State, rejection::JsonRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use domain::SESSION_LIFETIME;
use serde::Deserialize;
use serde_json::json;
use std::{sync::Arc, time::Duration};

const COOKIE: &str = "home_session";
const GUESSING_DELAY: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub struct Gate {
    access: Arc<Access>,
    secure: bool,
}

impl Gate {
    pub fn new(access: Arc<Access>, behind_https: bool) -> Self {
        Self {
            access,
            secure: behind_https,
        }
    }

    fn cookie(&self, token: &str, max_age: u64) -> HeaderValue {
        let secure = if self.secure { "; Secure" } else { "" };
        let cookie = format!(
            "{COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={max_age}{secure}"
        );
        HeaderValue::from_str(&cookie).expect("a token is made of hexadecimal digits")
    }
}

#[derive(Deserialize)]
struct Entered {
    password: String,
}

pub(crate) fn router(gate: Gate) -> Router {
    Router::new()
        .route("/api/access", get(show))
        .route("/api/access/setup", post(set_up))
        .route("/api/access/login", post(log_in))
        .route("/api/access/logout", post(log_out))
        .with_state(gate)
}

pub(crate) fn protected(gate: Gate) -> Router {
    Router::new()
        .route("/api/access/logout-everywhere", post(log_out_everywhere))
        .with_state(gate)
}

pub async fn require_session(State(gate): State<Gate>, request: Request, next: Next) -> Response {
    match session_of(request.headers()).map(|token| gate.access.is_open(&token)) {
        Some(Ok(true)) => next.run(request).await,
        Some(Err(failed)) => failure(StatusCode::INTERNAL_SERVER_ERROR, &failed.to_string()),
        Some(Ok(false)) | None => failure(StatusCode::UNAUTHORIZED, "Log in first"),
    }
}

fn session_of(headers: &HeaderMap) -> Option<Token> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|cookies| cookies.to_str().ok())
        .flat_map(|cookies| cookies.split(';'))
        .find_map(|cookie| {
            cookie
                .trim()
                .strip_prefix(&format!("{COOKIE}="))
                .map(str::to_owned)
        })
        .map(Token)
}

async fn show(State(gate): State<Gate>, headers: HeaderMap) -> Response {
    let logged_in = match session_of(&headers).map(|token| gate.access.is_open(&token)) {
        Some(Ok(open)) => open,
        None => false,
        Some(Err(failed)) => {
            return failure(StatusCode::INTERNAL_SERVER_ERROR, &failed.to_string());
        }
    };
    match gate.access.has_password() {
        Ok(password) => {
            Json(json!({ "password": password, "loggedIn": logged_in })).into_response()
        }
        Err(failed) => failure(StatusCode::INTERNAL_SERVER_ERROR, &failed.to_string()),
    }
}

async fn set_up(
    State(gate): State<Gate>,
    entered: Result<Json<Entered>, JsonRejection>,
) -> Response {
    let Ok(Json(entered)) = entered else {
        return failure(StatusCode::UNPROCESSABLE_ENTITY, "A password is expected");
    };
    let set_up = gate.access.set_up(&entered.password);
    entered_with(&gate, set_up)
}

async fn log_in(
    State(gate): State<Gate>,
    entered: Result<Json<Entered>, JsonRejection>,
) -> Response {
    let Ok(Json(entered)) = entered else {
        return failure(StatusCode::UNPROCESSABLE_ENTITY, "A password is expected");
    };
    let logged_in = gate.access.log_in(&entered.password);
    if logged_in == Err(AccessError::WrongPassword) {
        tokio::time::sleep(GUESSING_DELAY).await;
    }
    entered_with(&gate, logged_in)
}

fn entered_with(gate: &Gate, entered: Result<Token, AccessError>) -> Response {
    let status = match entered {
        Ok(Token(token)) => {
            let cookie = gate.cookie(&token, SESSION_LIFETIME.as_secs());
            return (StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response();
        }
        Err(AccessError::InvalidPassword(_)) => StatusCode::UNPROCESSABLE_ENTITY,
        Err(AccessError::AlreadySetUp | AccessError::NotSetUp) => StatusCode::CONFLICT,
        Err(AccessError::WrongPassword) => StatusCode::UNAUTHORIZED,
        Err(AccessError::Storage(_)) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    failure(status, &entered.unwrap_err().to_string())
}

async fn log_out(State(gate): State<Gate>, headers: HeaderMap) -> Response {
    if let Some(token) = session_of(&headers)
        && let Err(failed) = gate.access.log_out(&token)
    {
        return failure(StatusCode::INTERNAL_SERVER_ERROR, &failed.to_string());
    }
    (
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, gate.cookie("", 0))],
    )
        .into_response()
}

async fn log_out_everywhere(State(gate): State<Gate>) -> Response {
    match gate.access.log_out_everywhere() {
        Ok(()) => (
            StatusCode::NO_CONTENT,
            [(header::SET_COOKIE, gate.cookie("", 0))],
        )
            .into_response(),
        Err(failed) => failure(StatusCode::INTERNAL_SERVER_ERROR, &failed.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use application::ports::{Clock, Keys, Secrets, StorageFailed};
    use axum::body::to_bytes;
    use serde_json::Value;
    use std::{
        collections::HashMap,
        sync::Mutex,
        time::{Instant, SystemTime},
    };

    #[derive(Default)]
    struct MemoryKeys {
        hash: Mutex<Option<String>>,
        sessions: Mutex<HashMap<String, SystemTime>>,
    }

    impl Keys for MemoryKeys {
        fn password_hash(&self) -> Result<Option<String>, StorageFailed> {
            Ok(self.hash.lock().unwrap().clone())
        }
        fn keep_first_password(&self, hash: &str) -> Result<bool, StorageFailed> {
            let mut kept = self.hash.lock().unwrap();
            let first = kept.is_none();
            kept.get_or_insert_with(|| hash.to_owned());
            Ok(first)
        }
        fn start_session(&self, digest: &str, started_at: SystemTime) -> Result<(), StorageFailed> {
            self.sessions
                .lock()
                .unwrap()
                .insert(digest.to_owned(), started_at);
            Ok(())
        }
        fn session_started(&self, digest: &str) -> Result<Option<SystemTime>, StorageFailed> {
            Ok(self.sessions.lock().unwrap().get(digest).copied())
        }
        fn end_session(&self, digest: &str) -> Result<(), StorageFailed> {
            self.sessions.lock().unwrap().remove(digest);
            Ok(())
        }
        fn end_all_sessions(&self) -> Result<(), StorageFailed> {
            self.sessions.lock().unwrap().clear();
            Ok(())
        }
        fn forget_password(&self) -> Result<(), StorageFailed> {
            *self.hash.lock().unwrap() = None;
            self.end_all_sessions()
        }
    }

    struct PlainSecrets;

    impl Secrets for PlainSecrets {
        fn hash(&self, password: &str) -> String {
            password.to_owned()
        }
        fn matches(&self, password: &str, hash: &str) -> bool {
            password == hash
        }
        fn new_token(&self) -> String {
            "0123abcd".to_owned()
        }
        fn digest(&self, token: &str) -> String {
            token.to_owned()
        }
    }

    struct Now;

    impl Clock for Now {
        fn now(&self) -> SystemTime {
            SystemTime::now()
        }
    }

    fn gate() -> Gate {
        let access = Access::new(
            Arc::new(MemoryKeys::default()),
            Arc::new(PlainSecrets),
            Arc::new(Now),
        );
        Gate::new(Arc::new(access), false)
    }

    fn with_session(token: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        let cookie = format!("theme=dark; {COOKIE}={token}");
        headers.insert(header::COOKIE, HeaderValue::from_str(&cookie).unwrap());
        headers
    }

    fn entered(password: &str) -> Result<Json<Entered>, JsonRejection> {
        Ok(Json(Entered {
            password: password.to_owned(),
        }))
    }

    async fn body_of(response: Response) -> (StatusCode, Value) {
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    #[tokio::test]
    async fn it_tells_whether_a_password_is_chosen_and_this_device_logged_in() {
        let gate = gate();
        let shown = |headers| show(State(gate.clone()), headers);
        let access = |password: bool, logged_in: bool| {
            (
                StatusCode::OK,
                json!({ "password": password, "loggedIn": logged_in }),
            )
        };

        assert_eq!(
            body_of(shown(HeaderMap::new()).await).await,
            access(false, false)
        );
        set_up(State(gate.clone()), entered("correct horse battery")).await;

        assert_eq!(
            body_of(shown(HeaderMap::new()).await).await,
            access(true, false)
        );
        assert_eq!(
            body_of(shown(with_session("ffff")).await).await,
            access(true, false)
        );
        assert_eq!(
            body_of(shown(with_session("0123abcd")).await).await,
            access(true, true)
        );
    }

    #[tokio::test]
    async fn only_a_wrong_password_is_answered_a_second_later() {
        let gate = gate();
        set_up(State(gate.clone()), entered("correct horse battery")).await;

        let started = Instant::now();
        let right = log_in(State(gate.clone()), entered("correct horse battery")).await;
        let right_took = started.elapsed();
        let started = Instant::now();
        let wrong = log_in(State(gate.clone()), entered("wrong horse battery")).await;
        let wrong_took = started.elapsed();

        assert_eq!(right.status(), StatusCode::NO_CONTENT);
        assert!(right_took < GUESSING_DELAY / 2, "{right_took:?}");
        assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
        assert!(wrong_took >= GUESSING_DELAY, "{wrong_took:?}");
    }
}
