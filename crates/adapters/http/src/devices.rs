use crate::{
    Api,
    dto::{CommandDto, DeviceDto, snapshot},
};
use application::Error;
use axum::{
    Json,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use domain::DeviceId;

pub(crate) async fn list_devices(State(api): State<Api>) -> Json<Vec<DeviceDto>> {
    Json(snapshot(&api.home))
}

pub(crate) async fn send_command(
    State(api): State<Api>,
    Path(id): Path<String>,
    command: Result<Json<CommandDto>, JsonRejection>,
) -> Response {
    let request = match command {
        Ok(Json(command)) => command.into(),
        Err(rejection) => return failure(rejection.status(), "This command is not understood"),
    };
    match api.home.send_command(&DeviceId::new(id), request).await {
        Ok(device) => Json(DeviceDto::from(device)).into_response(),
        Err(error) => {
            let status = match error {
                Error::UnknownDevice(_) => StatusCode::NOT_FOUND,
                Error::NotSupported { .. } | Error::InvalidBrightness(_) => {
                    StatusCode::UNPROCESSABLE_ENTITY
                }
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
