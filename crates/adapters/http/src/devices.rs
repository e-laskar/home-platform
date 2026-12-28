use crate::{
    Api,
    dto::{CommandDto, DeviceDto, NameDto, RoomDto, snapshot},
};
use application::Error;
use axum::{
    Json,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use domain::{Cause, DeviceId};

pub(crate) async fn list_devices(State(api): State<Api>) -> Response {
    match snapshot(&api.home) {
        Ok(devices) => Json(devices).into_response(),
        Err(error) => failure(status_of(&error), &error.to_string()),
    }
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
    let id = DeviceId::new(id);
    match api.home.send_command(&id, request, Cause::Dashboard).await {
        Ok(device) => Json(DeviceDto::from(device)).into_response(),
        Err(error) => failure(status_of(&error), &error.to_string()),
    }
}

pub(crate) async fn rename_device(
    State(api): State<Api>,
    Path(id): Path<String>,
    name: Result<Json<NameDto>, JsonRejection>,
) -> Response {
    let name = match name {
        Ok(Json(NameDto { name })) => name,
        Err(rejection) => return failure(rejection.status(), "This name is not understood"),
    };
    match api.home.rename(&DeviceId::new(id), &name) {
        Ok(device) => Json(DeviceDto::from(device)).into_response(),
        Err(error) => failure(status_of(&error), &error.to_string()),
    }
}

pub(crate) async fn move_device(
    State(api): State<Api>,
    Path(id): Path<String>,
    room: Result<Json<RoomDto>, JsonRejection>,
) -> Response {
    let room = match room {
        Ok(Json(RoomDto { room })) => room,
        Err(rejection) => return failure(rejection.status(), "This room is not understood"),
    };
    match api.home.move_to_room(&DeviceId::new(id), room.as_deref()) {
        Ok(device) => Json(DeviceDto::from(device)).into_response(),
        Err(error) => failure(status_of(&error), &error.to_string()),
    }
}

pub(crate) fn status_of(error: &Error) -> StatusCode {
    match error {
        Error::UnknownDevice(_)
        | Error::UnknownAutomation(_)
        | Error::UnknownScene(_)
        | Error::NoLightIn { .. } => StatusCode::NOT_FOUND,
        Error::NotSupported { .. }
        | Error::NotAButton { .. }
        | Error::SeveralButtons { .. }
        | Error::NoSuchButton { .. }
        | Error::NeitherOnNorOff { .. }
        | Error::NeverReports { .. }
        | Error::InvalidBrightness(_)
        | Error::InvalidPosition(_)
        | Error::InvalidTarget(_)
        | Error::OutOfWhiteTones { .. }
        | Error::InvalidName(_)
        | Error::UnknownTimeZone(_)
        | Error::NoPlace
        | Error::NoTrigger
        | Error::SceneInUse { .. }
        | Error::TwiceInScene { .. }
        | Error::EmptyScene
        | Error::NoAlerts
        | Error::NoWeather
        | Error::WeatherNeedsPlace
        | Error::NoAction => StatusCode::UNPROCESSABLE_ENTITY,
        Error::AlertFailed(_) | Error::WeatherFailed(_) => StatusCode::BAD_GATEWAY,
        Error::DidNotRespond { .. } => StatusCode::GATEWAY_TIMEOUT,
        Error::StorageFailed(_) | Error::BackupFailed(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

pub(crate) fn failure(status: StatusCode, message: &str) -> Response {
    let body = serde_json::json!({ "message": message });
    (status, Json(body)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::api_whose_storage_fails_with;

    #[test]
    fn an_alert_the_service_does_not_take_is_a_bad_gateway() {
        let failed = Error::AlertFailed("the phone is off".into());
        assert_eq!(status_of(&failed), StatusCode::BAD_GATEWAY);
        assert_eq!(
            status_of(&Error::NoAlerts),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    #[test]
    fn an_automation_that_can_never_run_cannot_be_processed() {
        let never_reports = Error::NeverReports {
            name: "Kitchen".into(),
        };
        let twice = Error::TwiceInScene {
            name: "Kitchen".into(),
        };
        let unknown = Error::UnknownScene(domain::SceneId::new(1));
        assert_eq!(status_of(&unknown), StatusCode::NOT_FOUND);
        for refused in [Error::NoTrigger, Error::NoAction, never_reports, twice] {
            assert_eq!(status_of(&refused), StatusCode::UNPROCESSABLE_ENTITY);
        }
    }
    use axum::body::to_bytes;
    use serde_json::{Value, json};

    async fn status_and_body(response: Response) -> (StatusCode, Value) {
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    #[tokio::test]
    async fn a_storage_failure_is_a_server_error_with_its_reason() {
        let api = || State(api_whose_storage_fails_with("disk is full"));
        let expected = (
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "message": "Storage failed: disk is full" }),
        );

        assert_eq!(status_and_body(list_devices(api()).await).await, expected);
        let turn_on = Ok(Json(CommandDto::TurnOn));
        let sent = send_command(api(), Path("kitchen".into()), turn_on).await;
        assert_eq!(status_and_body(sent).await, expected);
        let pantry = Ok(Json(NameDto {
            name: "Pantry".into(),
        }));
        let renamed = rename_device(api(), Path("kitchen".into()), pantry).await;
        assert_eq!(status_and_body(renamed).await, expected);
        let no_room = Ok(Json(RoomDto { room: None }));
        let moved = move_device(api(), Path("kitchen".into()), no_room).await;
        assert_eq!(status_and_body(moved).await, expected);
    }
}
