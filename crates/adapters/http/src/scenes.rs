use crate::{
    Api,
    devices::{failure, status_of},
    dto::{SavedSceneDto, SceneDto},
};
use application::Error;
use axum::{
    Json,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use domain::{Cause, Scene, SceneId};

pub(crate) async fn list_scenes(State(api): State<Api>) -> Response {
    match api.home.scenes() {
        Ok(scenes) => {
            let scenes: Vec<_> = scenes.into_iter().map(SavedSceneDto::from).collect();
            Json(scenes).into_response()
        }
        Err(error) => refused(&error),
    }
}

pub(crate) async fn add_scene(
    State(api): State<Api>,
    scene: Result<Json<SceneDto>, JsonRejection>,
) -> Response {
    let scene = match understood(scene) {
        Ok(scene) => scene,
        Err(response) => return response,
    };
    match api.home.add_scene(scene) {
        Ok(saved) => (StatusCode::CREATED, Json(SavedSceneDto::from(saved))).into_response(),
        Err(error) => refused(&error),
    }
}

pub(crate) async fn change_scene(
    State(api): State<Api>,
    Path(id): Path<u64>,
    scene: Result<Json<SceneDto>, JsonRejection>,
) -> Response {
    let scene = match understood(scene) {
        Ok(scene) => scene,
        Err(response) => return response,
    };
    match api.home.change_scene(SceneId::new(id), scene) {
        Ok(saved) => Json(SavedSceneDto::from(saved)).into_response(),
        Err(error) => refused(&error),
    }
}

pub(crate) async fn remove_scene(State(api): State<Api>, Path(id): Path<u64>) -> Response {
    match api.home.remove_scene(SceneId::new(id)) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => refused(&error),
    }
}

pub(crate) async fn apply_scene(State(api): State<Api>, Path(id): Path<u64>) -> Response {
    let applied = api.home.apply_scene(SceneId::new(id), &Cause::Dashboard);
    outcome(&applied.await)
}

pub(crate) fn outcome(failures: &[Error]) -> Response {
    let Some(first) = failures.first() else {
        return StatusCode::NO_CONTENT.into_response();
    };
    let reasons: Vec<_> = failures.iter().map(Error::to_string).collect();
    failure(status_of(first), &reasons.join(", "))
}

fn understood(scene: Result<Json<SceneDto>, JsonRejection>) -> Result<Scene, Response> {
    let Json(scene) =
        scene.map_err(|rejection| failure(rejection.status(), "This scene is not understood"))?;
    Scene::try_from(scene)
        .map_err(|invalid| failure(StatusCode::UNPROCESSABLE_ENTITY, &invalid.to_string()))
}

fn refused(error: &Error) -> Response {
    failure(status_of(error), &error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::api_whose_storage_fails_with;
    use axum::body::to_bytes;
    use domain::{CommandRequest, DeviceId, SceneStep};
    use serde_json::{Value, json};

    async fn told(response: Response) -> (StatusCode, Value) {
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    fn evening() -> Value {
        json!({
            "name": "Evening",
            "steps": [
                { "device": "living-room", "command": { "type": "set_brightness", "percent": 40 } },
                { "device": "kitchen", "command": { "type": "turn_off" } }
            ]
        })
    }

    fn read(json: Value) -> Result<Json<SceneDto>, JsonRejection> {
        Ok(Json(serde_json::from_value(json).unwrap()))
    }

    #[test]
    fn a_scene_is_read_and_shown_as_the_same_json() {
        let scene = understood(read(evening())).unwrap();
        let step = |device: &str, command| SceneStep {
            device: DeviceId::new(device),
            command,
        };
        let steps = vec![
            step("living-room", CommandRequest::SetBrightness { percent: 40 }),
            step("kitchen", CommandRequest::TurnOff),
        ];
        assert_eq!(scene, Scene::new("Evening", steps).unwrap());

        let mut expected = evening();
        expected["id"] = json!(3);
        let shown = SavedSceneDto::from((SceneId::new(3), scene));
        assert_eq!(serde_json::to_value(shown).unwrap(), expected);
    }

    #[tokio::test]
    async fn a_scene_without_a_name_cannot_be_processed() {
        let nameless = read(json!({ "name": " ", "steps": [] }));
        let message = "A name must have between 1 and 40 characters";
        assert_eq!(
            told(understood(nameless).unwrap_err()).await,
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({ "message": message })
            )
        );
    }

    #[tokio::test]
    async fn every_device_that_failed_is_told() {
        assert_eq!(outcome(&[]).status(), StatusCode::NO_CONTENT);
        let silent = |name: &str| Error::DidNotRespond { name: name.into() };
        let message = "Kitchen did not respond, Porch did not respond";
        assert_eq!(
            told(outcome(&[silent("Kitchen"), silent("Porch")])).await,
            (StatusCode::GATEWAY_TIMEOUT, json!({ "message": message }))
        );
    }

    #[tokio::test]
    async fn a_storage_failure_is_a_server_error_with_its_reason() {
        let api = || State(api_whose_storage_fails_with("disk is full"));
        for response in [
            list_scenes(api()).await,
            add_scene(api(), read(evening())).await,
            change_scene(api(), Path(1), read(evening())).await,
            remove_scene(api(), Path(1)).await,
            apply_scene(api(), Path(1)).await,
        ] {
            let expected = json!({ "message": "Storage failed: disk is full" });
            assert_eq!(
                told(response).await,
                (StatusCode::INTERNAL_SERVER_ERROR, expected)
            );
        }
    }
}
