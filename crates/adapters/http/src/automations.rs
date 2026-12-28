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
    let Json(automation) = automation
        .map_err(|rejection| failure(rejection.status(), "This automation is not understood"))?;
    Automation::try_from(automation)
        .map_err(|invalid| failure(StatusCode::UNPROCESSABLE_ENTITY, &invalid))
}

fn refused(error: &Error) -> Response {
    failure(status_of(error), &error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::api_whose_storage_fails_with;
    use axum::body::to_bytes;
    use domain::{
        Action, AlertText, Automation, AutomationId, CommandRequest, Condition, Crossing, Days,
        DeviceId, Lasting, Level, Measure, OnOff, Press, Reading, SunEvent, SunOffset, TimeOfDay,
        TimeWindow, Trigger, Weekday,
    };
    use serde_json::{Value, json};

    fn dim_living_room_on_long_press() -> Automation {
        let trigger = Trigger::Press {
            which: None,
            button: DeviceId::new("hall-button"),
            press: Press::Long,
        };
        let action = Action {
            devices: vec![DeviceId::new("living-room")],
            command: CommandRequest::SetBrightness { percent: 40 },
            alert: None,
            scene: None,
        };
        Automation::new("Reading light", vec![trigger], action).unwrap()
    }

    fn dim_living_room_json() -> Value {
        json!({
            "name": "Reading light",
            "triggers": [{ "type": "press", "device": "hall-button", "press": "long" }],
            "action": {
                "devices": ["living-room"],
                "command": { "type": "set_brightness", "percent": 40 }
            },
            "conditions": []
        })
    }

    #[test]
    fn an_automation_is_read_from_and_shown_as_json_with_its_id() {
        let read: AutomationDto = serde_json::from_value(dim_living_room_json()).unwrap();
        assert_eq!(
            Automation::try_from(read),
            Ok(dim_living_room_on_long_press())
        );

        let id = AutomationId::new(7);
        let shown = SavedAutomationDto::from((id, dim_living_room_on_long_press()));
        let mut expected = dim_living_room_json();
        expected["id"] = json!(7);
        assert_eq!(serde_json::to_value(shown).unwrap(), expected);

        let mut on_a_switch = dim_living_room_json();
        on_a_switch["triggers"][0]["button"] = json!("Off");
        let read: AutomationDto = serde_json::from_value(on_a_switch.clone()).unwrap();
        let read = Automation::try_from(read).unwrap();
        let Trigger::Press { which, .. } = &read.triggers[0] else {
            panic!("a press starts it");
        };
        assert_eq!(which, &domain::ButtonName::new("Off").ok());
        let shown = serde_json::to_value(SavedAutomationDto::from((id, read))).unwrap();
        assert_eq!(shown["triggers"], on_a_switch["triggers"]);
        on_a_switch["triggers"][0]["button"] = json!(" ");
        let blank: AutomationDto = serde_json::from_value(on_a_switch).unwrap();
        let refused = "A name must have between 1 and 40 characters";
        assert_eq!(Automation::try_from(blank), Err(refused.to_owned()));

        for (press, name) in [(Press::Short, "short"), (Press::Double, "double")] {
            for (command, json) in [
                (CommandRequest::TurnOn, json!({ "type": "turn_on" })),
                (CommandRequest::TurnOff, json!({ "type": "turn_off" })),
            ] {
                let mut automation = dim_living_room_on_long_press();
                automation.triggers = vec![Trigger::Press {
                    which: None,
                    button: DeviceId::new("hall-button"),
                    press,
                }];
                automation.action.command = command;
                let shown = serde_json::to_value(SavedAutomationDto::from((id, automation)));
                let shown = shown.unwrap();
                assert_eq!(shown["triggers"][0]["press"], name);
                assert_eq!(shown["action"]["command"], json);
            }
        }
    }

    #[test]
    fn a_time_or_sun_trigger_is_read_from_and_shown_as_json() {
        let sun = |event, minutes| Trigger::Sun {
            event,
            offset: SunOffset::new(minutes).unwrap(),
        };
        let triggers = [
            (
                Trigger::At(TimeOfDay::new(7, 5).unwrap()),
                json!({ "type": "time", "at": "07:05" }),
            ),
            (
                Trigger::At(TimeOfDay::new(23, 59).unwrap()),
                json!({ "type": "time", "at": "23:59" }),
            ),
            (
                sun(SunEvent::Sunrise, -30),
                json!({ "type": "sun", "event": "sunrise", "offsetMinutes": -30 }),
            ),
            (
                sun(SunEvent::Sunset, 15),
                json!({ "type": "sun", "event": "sunset", "offsetMinutes": 15 }),
            ),
        ];

        for (trigger, json) in triggers {
            let mut automation = dim_living_room_on_long_press();
            automation.triggers = vec![trigger];
            let mut read = dim_living_room_json();
            read["triggers"] = json!([json]);
            let read: AutomationDto = serde_json::from_value(read).unwrap();
            assert_eq!(Automation::try_from(read), Ok(automation.clone()));
            let shown = SavedAutomationDto::from((AutomationId::new(7), automation));
            assert_eq!(
                serde_json::to_value(shown).unwrap()["triggers"],
                json!([json])
            );
        }
    }

    #[test]
    fn an_alert_is_read_from_and_shown_as_json() {
        let mut automation = dim_living_room_on_long_press();
        automation.action.alert = AlertText::new("Good night").ok();
        let mut json = dim_living_room_json();
        json["action"]["alert"] = json!("Good night");

        let read: AutomationDto = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(Automation::try_from(read), Ok(automation.clone()));
        let shown = SavedAutomationDto::from((AutomationId::new(7), automation));
        json["id"] = json!(7);
        assert_eq!(serde_json::to_value(shown).unwrap(), json);
    }

    #[test]
    fn a_duration_is_read_from_and_shown_as_json() {
        let json = json!({
            "type": "lasting", "device": "front-door", "reading": "open", "minutes": 10
        });
        let mut automation = dim_living_room_on_long_press();
        automation.triggers = vec![Trigger::Lasting {
            sensor: DeviceId::new("front-door"),
            reading: Reading::Open,
            lasting: Lasting::new(10).unwrap(),
        }];
        let mut read = dim_living_room_json();
        read["triggers"] = json!([json]);

        let read: AutomationDto = serde_json::from_value(read).unwrap();
        assert_eq!(Automation::try_from(read), Ok(automation.clone()));
        let shown = SavedAutomationDto::from((AutomationId::new(7), automation));
        assert_eq!(
            serde_json::to_value(shown).unwrap()["triggers"],
            json!([json])
        );
    }

    #[test]
    fn a_level_trigger_is_read_from_and_shown_as_json() {
        for (crossing, name) in [(Crossing::Above, "above"), (Crossing::Below, "below")] {
            let json = json!({
                "type": "level", "device": "bedroom", "measure": "temperature",
                "crossing": name, "threshold": 25.5
            });
            let mut automation = dim_living_room_on_long_press();
            automation.triggers = vec![Trigger::Level {
                device: DeviceId::new("bedroom"),
                crossing,
                threshold: Level::new(Measure::Temperature, 25.5).unwrap(),
            }];
            let mut read = dim_living_room_json();
            read["triggers"] = json!([json]);

            let read: AutomationDto = serde_json::from_value(read).unwrap();
            assert_eq!(Automation::try_from(read), Ok(automation.clone()));
            let shown = SavedAutomationDto::from((AutomationId::new(7), automation));
            assert_eq!(
                serde_json::to_value(shown).unwrap()["triggers"],
                json!([json])
            );
        }
    }

    #[test]
    fn a_sensor_trigger_is_read_from_and_shown_as_json() {
        for (reading, name) in [
            (Reading::Open, "open"),
            (Reading::Closed, "closed"),
            (Reading::Motion, "motion"),
            (Reading::NoMotion, "no_motion"),
        ] {
            let json = json!({ "type": "sensor", "device": "front-door", "reading": name });
            let mut automation = dim_living_room_on_long_press();
            let sensor = DeviceId::new("front-door");
            automation.triggers = vec![Trigger::Sensor { sensor, reading }];
            let mut read = dim_living_room_json();
            read["triggers"] = json!([json]);

            let read: AutomationDto = serde_json::from_value(read).unwrap();
            assert_eq!(Automation::try_from(read), Ok(automation.clone()));
            let shown = SavedAutomationDto::from((AutomationId::new(7), automation));
            assert_eq!(
                serde_json::to_value(shown).unwrap()["triggers"],
                json!([json])
            );
        }
    }

    #[test]
    fn every_trigger_and_light_is_read_from_and_shown_as_json_in_their_order() {
        let mut automation = dim_living_room_on_long_press();
        automation
            .triggers
            .push(Trigger::At(TimeOfDay::new(19, 0).unwrap()));
        automation.action.devices.push(DeviceId::new("attic"));
        let mut json = dim_living_room_json();
        json["triggers"] = json!([
            { "type": "press", "device": "hall-button", "press": "long" },
            { "type": "time", "at": "19:00" }
        ]);
        json["action"]["devices"] = json!(["living-room", "attic"]);

        let read: AutomationDto = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(Automation::try_from(read), Ok(automation.clone()));
        let shown = SavedAutomationDto::from((AutomationId::new(7), automation));
        json["id"] = json!(7);
        assert_eq!(serde_json::to_value(shown).unwrap(), json);
    }

    #[test]
    fn conditions_are_read_from_and_shown_as_json_in_their_order() {
        let at = |hour, minute| TimeOfDay::new(hour, minute).unwrap();
        let conditions = vec![
            Condition::Between(TimeWindow::new(at(22, 0), at(6, 5)).unwrap()),
            Condition::Light {
                device: DeviceId::new("kitchen"),
                on_off: OnOff::Off,
            },
            Condition::Light {
                device: DeviceId::new("attic"),
                on_off: OnOff::On,
            },
            Condition::Days(Days::new(&Weekday::ALL).unwrap()),
            Condition::Sensor {
                sensor: DeviceId::new("front-door"),
                reading: Reading::Closed,
            },
            Condition::Level {
                device: DeviceId::new("bedroom"),
                side: Crossing::Below,
                threshold: Level::new(Measure::Temperature, 18.5).unwrap(),
            },
        ];
        let json = json!([
            { "type": "between", "from": "22:00", "to": "06:05" },
            { "type": "light", "device": "kitchen", "on": false },
            { "type": "light", "device": "attic", "on": true },
            {
                "type": "days",
                "days": ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"]
            },
            { "type": "sensor", "device": "front-door", "reading": "closed" },
            {
                "type": "level", "device": "bedroom", "measure": "temperature",
                "side": "below", "threshold": 18.5
            }
        ]);
        let automation = dim_living_room_on_long_press().only_when(conditions);
        let mut read = dim_living_room_json();
        read["conditions"] = json.clone();

        let read: AutomationDto = serde_json::from_value(read).unwrap();
        assert_eq!(Automation::try_from(read), Ok(automation.clone()));
        let shown = SavedAutomationDto::from((AutomationId::new(7), automation));
        assert_eq!(serde_json::to_value(shown).unwrap()["conditions"], json);

        let mut without_conditions = dim_living_room_json();
        without_conditions
            .as_object_mut()
            .unwrap()
            .remove("conditions");
        let read: AutomationDto = serde_json::from_value(without_conditions).unwrap();
        assert_eq!(
            Automation::try_from(read),
            Ok(dim_living_room_on_long_press())
        );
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

    #[tokio::test]
    async fn a_blank_name_is_refused_before_anything_is_stored() {
        let api = || State(api_whose_storage_fails_with("disk is full"));
        let unnamed = || {
            let mut automation = dim_living_room_json();
            automation["name"] = json!("  ");
            Ok(Json(serde_json::from_value(automation).unwrap()))
        };
        let expected = (
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "message": "A name must have between 1 and 40 characters" }),
        );

        let added = add_automation(api(), unnamed()).await;
        assert_eq!(status_and_body(added).await, expected);
        let changed = change_automation(api(), Path(1), unnamed()).await;
        assert_eq!(status_and_body(changed).await, expected);
    }

    #[tokio::test]
    async fn a_time_or_offset_out_of_range_is_refused_before_anything_is_stored() {
        let api = || State(api_whose_storage_fails_with("disk is full"));
        let out_of_range = [
            (
                json!({ "type": "time", "at": "24:00" }),
                "A time must be between 00:00 and 23:59",
            ),
            (
                json!({ "type": "time", "at": "07:60" }),
                "A time must be between 00:00 and 23:59",
            ),
            (
                json!({ "type": "time", "at": "7h30" }),
                "A time must be between 00:00 and 23:59",
            ),
            (
                json!({ "type": "sun", "event": "sunset", "offsetMinutes": 721 }),
                "An offset must be between -720 and 720 minutes",
            ),
            (
                json!({ "type": "level", "device": "bedroom", "measure": "humidity",
                        "crossing": "above", "threshold": 101 }),
                "A humidity must be between 0% and 100%",
            ),
            (
                json!({ "type": "level", "device": "bedroom", "measure": "pressure",
                        "crossing": "above", "threshold": 1 }),
                "Unknown measure pressure",
            ),
        ];

        for (trigger, message) in out_of_range {
            let read = || {
                let mut automation = dim_living_room_json();
                automation["triggers"] = json!([trigger]);
                Ok(Json(serde_json::from_value(automation).unwrap()))
            };
            let expected = (
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({ "message": message }),
            );
            let added = add_automation(api(), read()).await;
            assert_eq!(status_and_body(added).await, expected);
            let changed = change_automation(api(), Path(1), read()).await;
            assert_eq!(status_and_body(changed).await, expected);
        }
    }

    #[tokio::test]
    async fn a_condition_out_of_range_is_refused_before_anything_is_stored() {
        let api = || State(api_whose_storage_fails_with("disk is full"));
        let out_of_range = [
            (
                json!({ "type": "between", "from": "22:00", "to": "22:00" }),
                "A time window must end at another time than it starts",
            ),
            (
                json!({ "type": "between", "from": "22:00", "to": "24:00" }),
                "A time must be between 00:00 and 23:59",
            ),
            (
                json!({ "type": "between", "from": "noon", "to": "06:00" }),
                "A time must be between 00:00 and 23:59",
            ),
            (
                json!({ "type": "days", "days": [] }),
                "Choose at least one day",
            ),
        ];

        for (condition, message) in out_of_range {
            let read = || {
                let mut automation = dim_living_room_json();
                automation["conditions"] = json!([condition.clone()]);
                Ok(Json(serde_json::from_value(automation).unwrap()))
            };
            let expected = (
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({ "message": message }),
            );
            let added = add_automation(api(), read()).await;
            assert_eq!(status_and_body(added).await, expected);
        }
    }
}
