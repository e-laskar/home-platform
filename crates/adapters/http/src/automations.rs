use crate::{
    Api,
    devices::{failure, status_of},
    dto::{AutomationDto, SavedAutomationDto},
};
use application::Error;
use axum::{
    Json,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use domain::{Automation, AutomationId};

pub(crate) async fn list_automations(State(api): State<Api>) -> Response {
    match api.home.automations() {
        Ok(automations) => {
            let automations: Vec<_> = automations
                .into_iter()
                .map(SavedAutomationDto::from)
                .collect();
            Json(automations).into_response()
        }
        Err(error) => refused(&error),
    }
}

pub(crate) async fn add_automation(
    State(api): State<Api>,
    automation: Result<Json<AutomationDto>, JsonRejection>,
) -> Response {
    let automation = match understood(automation) {
        Ok(automation) => automation,
        Err(response) => return response,
    };
    match api.home.add_automation(automation) {
        Ok(saved) => (StatusCode::CREATED, Json(SavedAutomationDto::from(saved))).into_response(),
        Err(error) => refused(&error),
    }
}

pub(crate) async fn change_automation(
    State(api): State<Api>,
    Path(id): Path<u64>,
    automation: Result<Json<AutomationDto>, JsonRejection>,
) -> Response {
    let automation = match understood(automation) {
        Ok(automation) => automation,
        Err(response) => return response,
    };
    match api
        .home
        .change_automation(AutomationId::new(id), automation)
    {
        Ok(saved) => Json(SavedAutomationDto::from(saved)).into_response(),
        Err(error) => refused(&error),
    }
}

pub(crate) async fn remove_automation(State(api): State<Api>, Path(id): Path<u64>) -> Response {
    match api.home.remove_automation(AutomationId::new(id)) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => refused(&error),
    }
}

fn understood(
    automation: Result<Json<AutomationDto>, JsonRejection>,
) -> Result<Automation, Response> {
    automation
        .map(|Json(automation)| automation.into())
        .map_err(|rejection| failure(rejection.status(), "This automation is not understood"))
}

fn refused(error: &Error) -> Response {
    failure(status_of(error), &error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::api_whose_storage_fails_with;
    use axum::body::to_bytes;
    use domain::{Action, Automation, AutomationId, CommandRequest, DeviceId, Press, Trigger};
    use serde_json::{Value, json};

    fn dim_living_room_on_long_press() -> Automation {
        Automation {
            trigger: Trigger {
                button: DeviceId::new("hall-button"),
                press: Press::Long,
            },
            action: Action {
                device: DeviceId::new("living-room"),
                command: CommandRequest::SetBrightness { percent: 40 },
            },
        }
    }

    fn dim_living_room_json() -> Value {
        json!({
            "trigger": { "device": "hall-button", "press": "long" },
            "action": {
                "device": "living-room",
                "command": { "type": "set_brightness", "percent": 40 }
            }
        })
    }

    #[test]
    fn an_automation_is_read_from_and_shown_as_json_with_its_id() {
        let read: AutomationDto = serde_json::from_value(dim_living_room_json()).unwrap();
        assert_eq!(Automation::from(read), dim_living_room_on_long_press());

        let id = AutomationId::new(7);
        let shown = SavedAutomationDto::from((id, dim_living_room_on_long_press()));
        let mut expected = dim_living_room_json();
        expected["id"] = json!(7);
        assert_eq!(serde_json::to_value(shown).unwrap(), expected);

        for (press, name) in [(Press::Short, "short"), (Press::Double, "double")] {
            for (command, json) in [
                (CommandRequest::TurnOn, json!({ "type": "turn_on" })),
                (CommandRequest::TurnOff, json!({ "type": "turn_off" })),
            ] {
                let mut automation = dim_living_room_on_long_press();
                automation.trigger.press = press;
                automation.action.command = command;
                let shown = serde_json::to_value(SavedAutomationDto::from((id, automation)));
                let shown = shown.unwrap();
                assert_eq!(shown["trigger"]["press"], name);
                assert_eq!(shown["action"]["command"], json);
            }
        }
    }

    async fn status_and_body(response: Response) -> (StatusCode, Value) {
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    #[tokio::test]
    async fn a_storage_failure_is_a_server_error_with_its_reason() {
        let api = || State(api_whose_storage_fails_with("disk is full"));
        let read = || {
            let automation = serde_json::from_value(dim_living_room_json()).unwrap();
            Ok(Json(automation))
        };
        let expected = (
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "message": "Storage failed: disk is full" }),
        );

        let listed = list_automations(api()).await;
        assert_eq!(status_and_body(listed).await, expected);
        let added = add_automation(api(), read()).await;
        assert_eq!(status_and_body(added).await, expected);
        let changed = change_automation(api(), Path(1), read()).await;
        assert_eq!(status_and_body(changed).await, expected);
        let removed = remove_automation(api(), Path(1)).await;
        assert_eq!(status_and_body(removed).await, expected);
    }
}
