use crate::{
    Api,
    devices::{failure, status_of},
};
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};

pub(crate) async fn send_test_alert(State(api): State<Api>) -> Response {
    match api.home.send_test_alert().await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => failure(status_of(&error), &error.to_string()),
    }
}
