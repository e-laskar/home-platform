use crate::{
    Api,
    devices::{failure, status_of},
    dto::{PressDto, ReadingDto, millis_since_epoch, shown_button},
};
use application::ports::HistoryQuery;
use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use domain::{Cause, Change, DeviceId, Entry, OnOff, Setting};
use serde::{Deserialize, Serialize};

const PAGE: usize = 50;
const LARGEST_PAGE: usize = 200;

#[derive(Deserialize)]
pub(crate) struct HistoryParams {
    device: Option<String>,
    before: Option<u64>,
    limit: Option<usize>,
}

#[derive(Serialize)]
pub(crate) struct HistoryDto {
    entries: Vec<EntryDto>,
}

#[derive(Serialize)]
struct EntryDto {
    id: u64,
    device: String,
    at: u64,
    change: ChangeDto,
    cause: CauseDto,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ChangeDto {
    Light {
        on: bool,
        brightness: Option<u8>,
        /// The color temperature in kelvins, or null if the light has no white tones.
        kelvin: Option<u16>,
    },
    Plug {
        on: bool,
    },
    Cover {
        open: bool,
        position: Option<u8>,
    },
    Thermostat {
        target: f64,
    },
    Press {
        press: PressDto,
        #[serde(skip_serializing_if = "Option::is_none")]
        button: Option<String>,
    },
    Reading {
        reading: ReadingDto,
    },
    Level {
        measure: &'static str,
        value: f64,
    },
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum CauseDto {
    Dashboard,
    Device,
    Automation { id: u64, name: String },
}

pub(crate) async fn list_history(
    State(api): State<Api>,
    params: Result<Query<HistoryParams>, QueryRejection>,
) -> Response {
    let params = match params {
        Ok(Query(params)) => params,
        Err(rejection) => {
            return failure(rejection.status(), "This history query is not understood");
        }
    };
    let query = match query_of(params) {
        Ok(query) => query,
        Err(reason) => return failure(StatusCode::UNPROCESSABLE_ENTITY, reason),
    };
    match api.home.history(&query) {
        Ok(entries) => Json(HistoryDto::from(entries)).into_response(),
        Err(error) => failure(status_of(&error), &error.to_string()),
    }
}

fn query_of(params: HistoryParams) -> Result<HistoryQuery, &'static str> {
    let limit = params.limit.unwrap_or(PAGE);
    if !(1..=LARGEST_PAGE).contains(&limit) {
        return Err("A page of history has between 1 and 200 entries");
    }
    Ok(HistoryQuery {
        device: params.device.map(DeviceId::new),
        before: params.before,
        limit,
    })
}

impl From<Vec<(u64, Entry)>> for HistoryDto {
    fn from(entries: Vec<(u64, Entry)>) -> Self {
        let entries = entries.into_iter().map(EntryDto::from).collect();
        Self { entries }
    }
}

impl From<(u64, Entry)> for EntryDto {
    fn from((id, entry): (u64, Entry)) -> Self {
        let change = match entry.change {
            Change::Setting(Setting::Light(value)) => ChangeDto::Light {
                on: value.on_off == OnOff::On,
                brightness: value.brightness.map(|brightness| brightness.percent()),
                kelvin: value.white.map(|white| white.temperature.kelvin()),
            },
            Change::Setting(Setting::Plug(on_off)) => ChangeDto::Plug {
                on: on_off == OnOff::On,
            },
            Change::Setting(Setting::Cover(value)) => ChangeDto::Cover {
                open: value.open,
                position: value.position.map(|position| position.percent()),
            },
            Change::Setting(Setting::Thermostat(target)) => ChangeDto::Thermostat {
                target: target.degrees(),
            },
            Change::Press(press, which) => ChangeDto::Press {
                press: press.into(),
                button: which.as_ref().map(shown_button),
            },
            Change::Reading(reading) => ChangeDto::Reading {
                reading: reading.into(),
            },
            Change::Level(level) => ChangeDto::Level {
                measure: level.measure().name(),
                value: level.value(),
            },
        };
        let cause = match entry.cause {
            Cause::Dashboard => CauseDto::Dashboard,
            Cause::Device => CauseDto::Device,
            Cause::Automation { id, name } => CauseDto::Automation {
                id: id.value(),
                name,
            },
        };
        Self {
            id,
            device: entry.device.as_str().to_owned(),
            at: millis_since_epoch(entry.at),
            change,
            cause,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::api_whose_storage_fails_with;
    use axum::body::to_bytes;
    use domain::{
        AutomationId, Brightness, CoverValue, Level, LightValue, Measure, Position, Press, Reading,
        Target,
    };
    use serde_json::{Value, json};
    use std::time::{Duration, SystemTime};

    async fn status_and_body(response: Response) -> (StatusCode, Value) {
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    fn params(device: Option<&str>, before: Option<u64>, limit: Option<usize>) -> HistoryParams {
        HistoryParams {
            device: device.map(str::to_owned),
            before,
            limit,
        }
    }

    #[test]
    fn what_plugs_covers_and_thermostats_did_is_shown() {
        let position = Position::new(40).ok();
        for (setting, expected) in [
            (
                Setting::Plug(OnOff::On),
                json!({ "type": "plug", "on": true }),
            ),
            (
                Setting::Cover(CoverValue {
                    open: true,
                    position,
                }),
                json!({ "type": "cover", "open": true, "position": 40 }),
            ),
            (
                Setting::Thermostat(Target::from_tenths(195).unwrap()),
                json!({ "type": "thermostat", "target": 19.5 }),
            ),
        ] {
            let entry = Entry {
                device: DeviceId::new("device"),
                at: SystemTime::UNIX_EPOCH,
                change: Change::Setting(setting),
                cause: Cause::Device,
            };
            let shown = serde_json::to_value(EntryDto::from((1, entry))).unwrap();
            assert_eq!(shown["change"], expected);
        }
    }

    #[test]
    fn entries_are_shown_with_their_change_and_cause() {
        let at = |millis| SystemTime::UNIX_EPOCH + Duration::from_millis(millis);
        let dimmed = Setting::Light(LightValue {
            on_off: OnOff::On,
            brightness: Some(Brightness::new(40).unwrap()),
            white: Some(domain::White {
                tones: domain::WhiteTones::new(
                    domain::ColorTemperature::new(2200).unwrap(),
                    domain::ColorTemperature::new(6500).unwrap(),
                )
                .unwrap(),
                temperature: domain::ColorTemperature::new(2700).unwrap(),
            }),
        });
        let off = Setting::Light(LightValue {
            on_off: OnOff::Off,
            brightness: None,
            white: None,
        });
        let entries = vec![
            (
                9,
                Entry {
                    device: DeviceId::new("living-room"),
                    at: at(1_797_548_000_123),
                    change: Change::Setting(dimmed),
                    cause: Cause::Automation {
                        id: AutomationId::new(3),
                        name: "Hall light".into(),
                    },
                },
            ),
            (
                8,
                Entry {
                    device: DeviceId::new("hall-button"),
                    at: at(1_797_548_000_100),
                    change: Change::Press(Press::Double, None),
                    cause: Cause::Device,
                },
            ),
            (
                12,
                Entry {
                    device: DeviceId::new("hall-switch"),
                    at: at(1_797_548_000_090),
                    change: Change::Press(Press::Long, domain::ButtonName::new("Off").ok()),
                    cause: Cause::Device,
                },
            ),
            (
                10,
                Entry {
                    device: DeviceId::new("front-door"),
                    at: at(1_797_548_000_050),
                    change: Change::Reading(Reading::Open),
                    cause: Cause::Device,
                },
            ),
            (
                11,
                Entry {
                    device: DeviceId::new("bedroom"),
                    at: at(1_797_548_000_040),
                    change: Change::Level(Level::new(Measure::Temperature, 21.5).unwrap()),
                    cause: Cause::Device,
                },
            ),
            (
                7,
                Entry {
                    device: DeviceId::new("kitchen"),
                    at: at(1_797_548_000_000),
                    change: Change::Setting(off),
                    cause: Cause::Dashboard,
                },
            ),
        ];

        let shown = serde_json::to_value(HistoryDto::from(entries)).unwrap();

        let expected = json!({ "entries": [
            {
                "id": 9,
                "device": "living-room",
                "at": 1_797_548_000_123_u64,
                "change": { "type": "light", "on": true, "brightness": 40, "kelvin": 2700 },
                "cause": { "type": "automation", "id": 3, "name": "Hall light" }
            },
            {
                "id": 8,
                "device": "hall-button",
                "at": 1_797_548_000_100_u64,
                "change": { "type": "press", "press": "double" },
                "cause": { "type": "device" }
            },
            {
                "id": 12,
                "device": "hall-switch",
                "at": 1_797_548_000_090_u64,
                "change": { "type": "press", "press": "long", "button": "Off" },
                "cause": { "type": "device" }
            },
            {
                "id": 10,
                "device": "front-door",
                "at": 1_797_548_000_050_u64,
                "change": { "type": "reading", "reading": "open" },
                "cause": { "type": "device" }
            },
            {
                "id": 11,
                "device": "bedroom",
                "at": 1_797_548_000_040_u64,
                "change": { "type": "level", "measure": "temperature", "value": 21.5 },
                "cause": { "type": "device" }
            },
            {
                "id": 7,
                "device": "kitchen",
                "at": 1_797_548_000_000_u64,
                "change": { "type": "light", "on": false, "brightness": null, "kelvin": null },
                "cause": { "type": "dashboard" }
            }
        ]});
        assert_eq!(shown, expected);
    }

    #[test]
    fn a_query_asks_for_one_page_of_50_entries_unless_told_otherwise() {
        assert_eq!(
            query_of(params(None, None, None)),
            Ok(HistoryQuery {
                device: None,
                before: None,
                limit: 50,
            })
        );
        assert_eq!(
            query_of(params(Some("kitchen"), Some(12), Some(200))),
            Ok(HistoryQuery {
                device: Some(DeviceId::new("kitchen")),
                before: Some(12),
                limit: 200,
            })
        );
        assert_eq!(
            query_of(params(None, None, Some(1))).map(|query| query.limit),
            Ok(1)
        );
    }

    #[tokio::test]
    async fn a_page_out_of_range_or_a_query_not_understood_is_refused() {
        let api = || State(api_whose_storage_fails_with("disk is full"));
        let between = (
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "message": "A page of history has between 1 and 200 entries" }),
        );
        for limit in [0, 201] {
            let asked = list_history(api(), Ok(Query(params(None, None, Some(limit))))).await;
            assert_eq!(status_and_body(asked).await, between);
        }

        let not_understood =
            Query::<HistoryParams>::try_from_uri(&"/api/history?limit=many".parse().unwrap());
        let asked = list_history(api(), not_understood).await;
        let expected = (
            StatusCode::BAD_REQUEST,
            json!({ "message": "This history query is not understood" }),
        );
        assert_eq!(status_and_body(asked).await, expected);
    }

    #[tokio::test]
    async fn a_storage_failure_is_a_server_error_with_its_reason() {
        let api = State(api_whose_storage_fails_with("disk is full"));

        let asked = list_history(api, Ok(Query(params(None, None, None)))).await;

        let expected = (
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "message": "Storage failed: disk is full" }),
        );
        assert_eq!(status_and_body(asked).await, expected);
    }
}
