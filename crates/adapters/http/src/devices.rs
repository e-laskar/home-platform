use crate::{
    Api,
    dto::{CommandDto, DeviceDto, snapshot},
};
use application::Error;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use domain::{Command, DeviceId};

pub(crate) async fn list_devices(State(api): State<Api>) -> Json<Vec<DeviceDto>> {
    Json(snapshot(&api.home))
}

pub(crate) async fn send_command(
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
