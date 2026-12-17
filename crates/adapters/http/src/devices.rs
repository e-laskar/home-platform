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
    match api.home.send_command(&DeviceId::new(id), request).await {
        Ok(device) => Json(DeviceDto::from(device)).into_response(),
        Err(error) => failure(status_of(&error), &error.to_string()),
    }
}

fn status_of(error: &Error) -> StatusCode {
    match error {
        Error::UnknownDevice(_) => StatusCode::NOT_FOUND,
        Error::NotSupported { .. } | Error::InvalidBrightness(_) => {
            StatusCode::UNPROCESSABLE_ENTITY
        }
        Error::DidNotRespond { .. } => StatusCode::GATEWAY_TIMEOUT,
        Error::StorageFailed(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

fn failure(status: StatusCode, message: &str) -> Response {
    let body = serde_json::json!({ "message": message });
    (status, Json(body)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LiveFeed;
    use application::{
        Home,
        ports::{BoxFuture, Clock, DeviceGateway, DeviceRepository, NoResponse, StorageFailed},
    };
    use axum::body::to_bytes;
    use domain::{Command, Device, LightValue};
    use serde_json::{Value, json};
    use std::{sync::Arc, time::SystemTime};

    struct Unused;

    impl DeviceGateway for Unused {
        fn send<'a>(
            &'a self,
            _: &'a DeviceId,
            _: Command,
        ) -> BoxFuture<'a, Result<LightValue, NoResponse>> {
            unreachable!("no command reaches a device when storage fails")
        }
    }

    impl Clock for Unused {
        fn now(&self) -> SystemTime {
            SystemTime::UNIX_EPOCH
        }
    }

    struct FailingStorage;

    impl DeviceRepository for FailingStorage {
        fn all(&self) -> Result<Vec<Device>, StorageFailed> {
            Err(StorageFailed("disk is full".into()))
        }
        fn find(&self, _: &DeviceId) -> Result<Option<Device>, StorageFailed> {
            Err(StorageFailed("disk is full".into()))
        }
        fn save(&self, _: Device) -> Result<(), StorageFailed> {
            Err(StorageFailed("disk is full".into()))
        }
    }

    fn api() -> State<Api> {
        let feed = LiveFeed::default();
        let home = Home::new(
            Arc::new(Unused),
            Arc::new(FailingStorage),
            Arc::new(feed.clone()),
            Arc::new(Unused),
        );
        State(Api {
            home: Arc::new(home),
            feed,
        })
    }

    async fn status_and_body(response: Response) -> (StatusCode, Value) {
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    #[tokio::test]
    async fn a_storage_failure_is_a_server_error_with_its_reason() {
        let expected = (
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "message": "Storage failed: disk is full" }),
        );

        assert_eq!(status_and_body(list_devices(api()).await).await, expected);
        let turn_on = Ok(Json(CommandDto::TurnOn));
        let sent = send_command(api(), Path("kitchen".into()), turn_on).await;
        assert_eq!(status_and_body(sent).await, expected);
    }
}
