use crate::{Api, devices::failure, dto::RoomLightsDto, scenes::outcome};
use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
    response::Response,
};
use domain::{Cause, OnOff};

pub(crate) async fn switch_lights(
    State(api): State<Api>,
    lights: Result<Json<RoomLightsDto>, JsonRejection>,
) -> Response {
    let RoomLightsDto { room, on } = match lights {
        Ok(Json(lights)) => lights,
        Err(rejection) => return failure(rejection.status(), "This command is not understood"),
    };
    let on_off = if on { OnOff::On } else { OnOff::Off };
    outcome(&api.home.light_room(&room, on_off, &Cause::Dashboard).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::api_whose_storage_fails_with;
    use axum::http::StatusCode;

    #[tokio::test]
    async fn a_storage_failure_is_a_server_error() {
        let lights = Ok(Json(RoomLightsDto {
            room: "Upstairs".into(),
            on: true,
        }));
        let api = State(api_whose_storage_fails_with("disk is full"));
        let response = switch_lights(api, lights).await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }
}
