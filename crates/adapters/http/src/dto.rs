use application::{BackupStatus, Error, Home, Place};
use domain::{
    Action, AlertText, Automation, AutomationId, Brightness, ButtonName, CommandRequest, Condition,
    CoverValue, Crossing, Days, Device, DeviceId, InvalidName, InvalidOffset, InvalidTime, Kind,
    Lasting, Level, LightValue, Location, Measure, OnOff, Position, Press, Pressed, Reading, Scene,
    SceneId, SceneStep, Sense, Sensed, Setting, SunEvent, SunOffset, TimeOfDay, TimeWindow,
    Trigger, Weekday, tenths_of,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize)]
pub(crate) struct DeviceDto {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    room: Option<String>,
    #[serde(flatten)]
    kind: KindDto,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    levels: BTreeMap<&'static str, Option<f64>>,
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
enum KindDto {
    Light {
        on: bool,
        /// Percentage, or null if the light cannot be dimmed.
        brightness: Option<u8>,
        /// Its white, or null if it has no white tones to set.
        white: Option<WhiteDto>,
        /// Milliseconds since the Unix epoch.
        reported_at: u64,
    },
    Plug {
        on: bool,
        reported_at: u64,
    },
    Cover {
        open: bool,
        position: Option<u8>,
        reported_at: u64,
    },
    Thermostat {
        target: f64,
        reported_at: u64,
    },
    Button {
        last_press: Option<PressedDto>,
        /// The names of its buttons, left out if it has only one.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        buttons: Vec<String>,
    },
    Contact {
        last_reading: Option<SensedDto>,
    },
    Motion {
        last_reading: Option<SensedDto>,
    },
    Climate,
}

#[derive(Serialize)]
struct PressedDto {
    press: PressDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    button: Option<String>,
    at: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PressDto {
    Short,
    Double,
    Long,
}

#[derive(Serialize)]
struct SensedDto {
    reading: ReadingDto,
    at: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReadingDto {
    Open,
    Closed,
    Motion,
    NoMotion,
}

impl From<Reading> for ReadingDto {
    fn from(reading: Reading) -> Self {
        match reading {
            Reading::Open => Self::Open,
            Reading::Closed => Self::Closed,
            Reading::Motion => Self::Motion,
            Reading::NoMotion => Self::NoMotion,
        }
    }
}

impl From<ReadingDto> for Reading {
    fn from(reading: ReadingDto) -> Self {
        match reading {
            ReadingDto::Open => Self::Open,
            ReadingDto::Closed => Self::Closed,
            ReadingDto::Motion => Self::Motion,
            ReadingDto::NoMotion => Self::NoMotion,
        }
    }
}

impl From<Sensed> for SensedDto {
    fn from(Sensed { reading, at }: Sensed) -> Self {
        Self {
            reading: reading.into(),
            at: millis_since_epoch(at),
        }
    }
}

impl From<Device> for DeviceDto {
    fn from(device: Device) -> Self {
        let kind = match device.kind() {
            Kind::Controlled(domain::State { value, reported_at }) => {
                let reported_at = millis_since_epoch(reported_at);
                match value {
                    Setting::Light(LightValue {
                        on_off,
                        brightness,
                        white,
                    }) => KindDto::Light {
                        on: on_off == OnOff::On,
                        brightness: brightness.map(Brightness::percent),
                        white: white.map(WhiteDto::from),
                        reported_at,
                    },
                    Setting::Plug(on_off) => KindDto::Plug {
                        on: on_off == OnOff::On,
                        reported_at,
                    },
                    Setting::Cover(CoverValue { open, position }) => KindDto::Cover {
                        open,
                        position: position.map(Position::percent),
                        reported_at,
                    },
                    Setting::Thermostat(target) => KindDto::Thermostat {
                        target: target.degrees(),
                        reported_at,
                    },
                }
            }
            Kind::Button(last_press) => KindDto::Button {
                last_press: last_press.map(PressedDto::from),
                buttons: device.buttons().iter().map(shown_button).collect(),
            },
            Kind::Sensor { sense, last } => {
                let last_reading = last.map(SensedDto::from);
                match sense {
                    Sense::Contact => KindDto::Contact { last_reading },
                    Sense::Motion => KindDto::Motion { last_reading },
                }
            }
            Kind::Climate => KindDto::Climate,
        };
        let levels = device
            .levels()
            .iter()
            .map(|(measure, measured)| {
                (
                    measure.name(),
                    measured.map(|measured| measured.last.value()),
                )
            })
            .collect();
        Self {
            levels,
            id: device.id().as_str().to_owned(),
            name: device.name().to_owned(),
            room: device.room().map(str::to_owned),
            kind,
        }
    }
}

impl From<Pressed> for PressedDto {
    fn from(Pressed { press, which, at }: Pressed) -> Self {
        Self {
            press: press.into(),
            button: which.as_ref().map(shown_button),
            at: millis_since_epoch(at),
        }
    }
}

pub(crate) fn shown_button(name: &ButtonName) -> String {
    name.as_str().to_owned()
}

impl From<Press> for PressDto {
    fn from(press: Press) -> Self {
        match press {
            Press::Short => Self::Short,
            Press::Double => Self::Double,
            Press::Long => Self::Long,
        }
    }
}

impl From<PressDto> for Press {
    fn from(press: PressDto) -> Self {
        match press {
            PressDto::Short => Self::Short,
            PressDto::Double => Self::Double,
            PressDto::Long => Self::Long,
        }
    }
}

pub(crate) fn millis_since_epoch(time: SystemTime) -> u64 {
    let since_epoch = time.duration_since(UNIX_EPOCH);
    since_epoch.map_or(0, |elapsed| elapsed.as_millis() as u64)
}

pub(crate) fn snapshot(home: &Home) -> Result<Vec<DeviceDto>, Error> {
    Ok(home.devices()?.into_iter().map(DeviceDto::from).collect())
}

#[derive(Serialize)]
pub(crate) struct HomeDto {
    devices: Vec<DeviceDto>,
    automations: Vec<SavedAutomationDto>,
    scenes: Vec<SavedSceneDto>,
    place: Option<PlaceDto>,
    alerts: bool,
    backups: BackupsDto,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BackupsDto {
    /// Whether nightly backups have a folder to go to.
    drive: bool,
    /// The day of the newest nightly backup, as YYYY-MM-DD.
    last_good: Option<String>,
    last_failure: Option<BackupFailureDto>,
}

#[derive(Serialize)]
struct BackupFailureDto {
    /// Milliseconds since the Unix epoch.
    at: u64,
    reason: String,
}

impl From<BackupStatus> for BackupsDto {
    fn from(status: BackupStatus) -> Self {
        Self {
            drive: status.drive,
            last_good: status.last_good.map(|date| date.to_string()),
            last_failure: status.last_failure.map(|failure| BackupFailureDto {
                at: millis_since_epoch(failure.at),
                reason: failure.reason,
            }),
        }
    }
}

pub(crate) fn home_snapshot(home: &Home) -> Result<HomeDto, Error> {
    let devices = snapshot(home)?;
    let automations = home.automations()?;
    let automations = automations
        .into_iter()
        .map(SavedAutomationDto::from)
        .collect();
    let scenes = home.scenes()?.into_iter().map(SavedSceneDto::from);
    let scenes = scenes.collect();
    let place = home.place()?.map(PlaceDto::from);
    Ok(HomeDto {
        devices,
        automations,
        scenes,
        place,
        alerts: home.can_send_alerts(),
        backups: home.backup_status().into(),
    })
}

#[derive(Serialize, Deserialize)]
pub(crate) struct AutomationDto {
    name: String,
    triggers: Vec<TriggerDto>,
    action: ActionDto,
    #[serde(default)]
    conditions: Vec<ConditionDto>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ConditionDto {
    Between {
        from: String,
        to: String,
    },
    Light {
        device: String,
        on: bool,
    },
    Sensor {
        device: String,
        reading: ReadingDto,
    },
    Level {
        device: String,
        measure: String,
        side: CrossingDto,
        threshold: f64,
    },
    Days {
        days: Vec<WeekdayDto>,
    },
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum WeekdayDto {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

const WEEKDAYS: [(WeekdayDto, Weekday); 7] = [
    (WeekdayDto::Monday, Weekday::Monday),
    (WeekdayDto::Tuesday, Weekday::Tuesday),
    (WeekdayDto::Wednesday, Weekday::Wednesday),
    (WeekdayDto::Thursday, Weekday::Thursday),
    (WeekdayDto::Friday, Weekday::Friday),
    (WeekdayDto::Saturday, Weekday::Saturday),
    (WeekdayDto::Sunday, Weekday::Sunday),
];

impl TryFrom<ConditionDto> for Condition {
    type Error = String;

    fn try_from(condition: ConditionDto) -> Result<Self, String> {
        match condition {
            ConditionDto::Between { from, to } => {
                let window = TimeWindow::new(time_from(&from)?, time_from(&to)?);
                Ok(Self::Between(
                    window.map_err(|invalid| invalid.to_string())?,
                ))
            }
            ConditionDto::Light { device, on } => Ok(Self::Light {
                device: DeviceId::new(device),
                on_off: if on { OnOff::On } else { OnOff::Off },
            }),
            ConditionDto::Sensor { device, reading } => Ok(Self::Sensor {
                sensor: DeviceId::new(device),
                reading: reading.into(),
            }),
            ConditionDto::Level {
                device,
                measure,
                side,
                threshold,
            } => Ok(Self::Level {
                device: DeviceId::new(device),
                side: side.into(),
                threshold: level_from(&measure, threshold)?,
            }),
            ConditionDto::Days { days } => {
                let days: Vec<_> = days
                    .into_iter()
                    .map(|day| WEEKDAYS[day as usize].1)
                    .collect();
                let days = Days::new(&days).map_err(|invalid| invalid.to_string())?;
                Ok(Self::Days(days))
            }
        }
    }
}

impl From<Condition> for ConditionDto {
    fn from(condition: Condition) -> Self {
        match condition {
            Condition::Between(window) => Self::Between {
                from: shown(window.from()),
                to: shown(window.to()),
            },
            Condition::Light { device, on_off } => Self::Light {
                device: device.as_str().to_owned(),
                on: on_off == OnOff::On,
            },
            Condition::Sensor { sensor, reading } => Self::Sensor {
                device: sensor.as_str().to_owned(),
                reading: reading.into(),
            },
            Condition::Level {
                device,
                side,
                threshold,
            } => Self::Level {
                device: device.as_str().to_owned(),
                measure: threshold.measure().name().to_owned(),
                side: side.into(),
                threshold: threshold.value(),
            },
            Condition::Days(days) => Self::Days {
                days: days
                    .list()
                    .into_iter()
                    .map(|day| WEEKDAYS[day as usize].0)
                    .collect(),
            },
        }
    }
}

fn level_from(measure: &str, value: f64) -> Result<Level, String> {
    let measure = Measure::named(measure).ok_or_else(|| format!("Unknown measure {measure}"))?;
    Level::new(measure, value).map_err(|invalid| invalid.to_string())
}

impl From<CrossingDto> for Crossing {
    fn from(crossing: CrossingDto) -> Self {
        match crossing {
            CrossingDto::Above => Self::Above,
            CrossingDto::Below => Self::Below,
        }
    }
}

impl From<Crossing> for CrossingDto {
    fn from(crossing: Crossing) -> Self {
        match crossing {
            Crossing::Above => Self::Above,
            Crossing::Below => Self::Below,
        }
    }
}

fn time_from(text: &str) -> Result<TimeOfDay, String> {
    text.split_once(':')
        .and_then(|(hour, minute)| Some((hour.parse().ok()?, minute.parse().ok()?)))
        .ok_or(InvalidTime)
        .and_then(|(hour, minute)| TimeOfDay::new(hour, minute))
        .map_err(|invalid| invalid.to_string())
}

fn shown(time: TimeOfDay) -> String {
    format!("{:02}:{:02}", time.hour(), time.minute())
}

#[derive(Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
enum TriggerDto {
    Press {
        device: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        button: Option<String>,
        press: PressDto,
    },
    Sensor {
        device: String,
        reading: ReadingDto,
    },
    Lasting {
        device: String,
        reading: ReadingDto,
        minutes: i64,
    },
    Level {
        device: String,
        measure: String,
        crossing: CrossingDto,
        threshold: f64,
    },
    Time {
        at: String,
    },
    Sun {
        event: SunEventDto,
        offset_minutes: i16,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CrossingDto {
    Above,
    Below,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SunEventDto {
    Sunrise,
    Sunset,
}

impl TryFrom<TriggerDto> for Trigger {
    type Error = String;

    fn try_from(trigger: TriggerDto) -> Result<Self, String> {
        match trigger {
            TriggerDto::Press {
                device,
                button,
                press,
            } => Ok(Self::Press {
                button: DeviceId::new(device),
                which: button
                    .map(|name| ButtonName::new(&name))
                    .transpose()
                    .map_err(|invalid| invalid.to_string())?,
                press: press.into(),
            }),
            TriggerDto::Sensor { device, reading } => Ok(Self::Sensor {
                sensor: DeviceId::new(device),
                reading: reading.into(),
            }),
            TriggerDto::Lasting {
                device,
                reading,
                minutes,
            } => Ok(Self::Lasting {
                sensor: DeviceId::new(device),
                reading: reading.into(),
                lasting: Lasting::new(minutes).map_err(|invalid| invalid.to_string())?,
            }),
            TriggerDto::Level {
                device,
                measure,
                crossing,
                threshold,
            } => Ok(Self::Level {
                device: DeviceId::new(device),
                crossing: crossing.into(),
                threshold: level_from(&measure, threshold)?,
            }),
            TriggerDto::Time { at } => Ok(Self::At(time_from(&at)?)),
            TriggerDto::Sun {
                event,
                offset_minutes,
            } => {
                let event = match event {
                    SunEventDto::Sunrise => SunEvent::Sunrise,
                    SunEventDto::Sunset => SunEvent::Sunset,
                };
                let offset = SunOffset::new(offset_minutes)
                    .map_err(|invalid: InvalidOffset| invalid.to_string())?;
                Ok(Self::Sun { event, offset })
            }
        }
    }
}

impl From<Trigger> for TriggerDto {
    fn from(trigger: Trigger) -> Self {
        match trigger {
            Trigger::Press {
                button,
                which,
                press,
            } => Self::Press {
                device: button.as_str().to_owned(),
                button: which.as_ref().map(shown_button),
                press: press.into(),
            },
            Trigger::Sensor { sensor, reading } => Self::Sensor {
                device: sensor.as_str().to_owned(),
                reading: reading.into(),
            },
            Trigger::Lasting {
                sensor,
                reading,
                lasting,
            } => Self::Lasting {
                device: sensor.as_str().to_owned(),
                reading: reading.into(),
                minutes: lasting.minutes().into(),
            },
            Trigger::Level {
                device,
                crossing,
                threshold,
            } => Self::Level {
                device: device.as_str().to_owned(),
                measure: threshold.measure().name().to_owned(),
                crossing: crossing.into(),
                threshold: threshold.value(),
            },
            Trigger::At(time) => Self::Time { at: shown(time) },
            Trigger::Sun { event, offset } => Self::Sun {
                event: match event {
                    SunEvent::Sunrise => SunEventDto::Sunrise,
                    SunEvent::Sunset => SunEventDto::Sunset,
                },
                offset_minutes: offset.minutes(),
            },
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlaceDto {
    latitude: f64,
    longitude: f64,
    time_zone: String,
}

impl TryFrom<PlaceDto> for Place {
    type Error = String;

    fn try_from(place: PlaceDto) -> Result<Self, String> {
        let location = Location::new(place.latitude, place.longitude)
            .map_err(|invalid| invalid.to_string())?;
        Ok(Self {
            location,
            time_zone: place.time_zone,
        })
    }
}

impl From<Place> for PlaceDto {
    fn from(place: Place) -> Self {
        Self {
            latitude: place.location.latitude(),
            longitude: place.location.longitude(),
            time_zone: place.time_zone,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct ActionDto {
    devices: Vec<String>,
    command: CommandDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    alert: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scene: Option<u64>,
}

#[derive(Serialize)]
pub(crate) struct SavedAutomationDto {
    id: u64,
    #[serde(flatten)]
    automation: AutomationDto,
}

impl TryFrom<AutomationDto> for Automation {
    type Error = String;

    fn try_from(automation: AutomationDto) -> Result<Self, String> {
        let AutomationDto {
            name,
            triggers,
            action,
            conditions,
        } = automation;
        let triggers = triggers
            .into_iter()
            .map(Trigger::try_from)
            .collect::<Result<_, _>>()?;
        let action = Action {
            devices: action.devices.into_iter().map(DeviceId::new).collect(),
            command: action.command.into(),
            alert: action
                .alert
                .map(|text| AlertText::new(&text))
                .transpose()
                .map_err(|invalid| invalid.to_string())?,
            scene: action.scene.map(SceneId::new),
        };
        let conditions = conditions
            .into_iter()
            .map(Condition::try_from)
            .collect::<Result<_, _>>()?;
        let automation =
            Self::new(&name, triggers, action).map_err(|invalid| invalid.to_string())?;
        Ok(automation.only_when(conditions))
    }
}

impl From<(AutomationId, Automation)> for SavedAutomationDto {
    fn from((id, automation): (AutomationId, Automation)) -> Self {
        let name = automation.name().to_owned();
        let Automation {
            triggers,
            action,
            conditions,
            ..
        } = automation;
        let automation = AutomationDto {
            name,
            triggers: triggers.into_iter().map(TriggerDto::from).collect(),
            action: ActionDto {
                devices: action
                    .devices
                    .iter()
                    .map(|light| light.as_str().to_owned())
                    .collect(),
                command: action.command.into(),
                alert: action.alert.map(|alert| alert.as_str().to_owned()),
                scene: action.scene.map(SceneId::value),
            },
            conditions: conditions.into_iter().map(ConditionDto::from).collect(),
        };
        Self {
            id: id.value(),
            automation,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct SceneDto {
    name: String,
    steps: Vec<StepDto>,
}

#[derive(Serialize, Deserialize)]
struct StepDto {
    device: String,
    command: CommandDto,
}

#[derive(Serialize)]
pub(crate) struct SavedSceneDto {
    id: u64,
    #[serde(flatten)]
    scene: SceneDto,
}

impl TryFrom<SceneDto> for Scene {
    type Error = InvalidName;

    fn try_from(SceneDto { name, steps }: SceneDto) -> Result<Self, InvalidName> {
        let steps = steps.into_iter().map(|step| SceneStep {
            device: DeviceId::new(step.device),
            command: step.command.into(),
        });
        Self::new(&name, steps.collect())
    }
}

impl From<(SceneId, Scene)> for SavedSceneDto {
    fn from((id, scene): (SceneId, Scene)) -> Self {
        let steps = scene.steps().iter().map(|step| StepDto {
            device: step.device.as_str().to_owned(),
            command: step.command.into(),
        });
        Self {
            id: id.value(),
            scene: SceneDto {
                name: scene.name().to_owned(),
                steps: steps.collect(),
            },
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum CommandDto {
    TurnOn,
    TurnOff,
    SetBrightness {
        percent: i64,
    },
    Brighten {
        percent: i64,
    },
    Dim {
        percent: i64,
    },
    Open,
    Close,
    Stop,
    SetPosition {
        percent: i64,
    },
    SetTarget {
        target: f64,
    },
    SetColorTemperature {
        kelvin: i64,
        /// The brightness to set too, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        percent: Option<i64>,
    },
}

/// The white of a light: its color temperature and the range it takes, in kelvins.
#[derive(Serialize)]
pub(crate) struct WhiteDto {
    kelvin: u16,
    warmest: u16,
    coolest: u16,
}

impl From<domain::White> for WhiteDto {
    fn from(white: domain::White) -> Self {
        Self {
            kelvin: white.temperature.kelvin(),
            warmest: white.tones.warmest().kelvin(),
            coolest: white.tones.coolest().kelvin(),
        }
    }
}

impl From<CommandDto> for CommandRequest {
    fn from(command: CommandDto) -> Self {
        match command {
            CommandDto::TurnOn => Self::TurnOn,
            CommandDto::TurnOff => Self::TurnOff,
            CommandDto::SetBrightness { percent } => Self::SetBrightness { percent },
            CommandDto::Brighten { percent } => Self::Brighten { percent },
            CommandDto::Dim { percent } => Self::Dim { percent },
            CommandDto::Open => Self::Open,
            CommandDto::Close => Self::Close,
            CommandDto::Stop => Self::Stop,
            CommandDto::SetPosition { percent } => Self::SetPosition { percent },
            CommandDto::SetTarget { target } => Self::SetTarget {
                tenths: tenths_of(target),
            },
            CommandDto::SetColorTemperature { kelvin, percent } => {
                Self::SetColorTemperature { kelvin, percent }
            }
        }
    }
}

impl From<CommandRequest> for CommandDto {
    fn from(command: CommandRequest) -> Self {
        match command {
            CommandRequest::TurnOn => Self::TurnOn,
            CommandRequest::TurnOff => Self::TurnOff,
            CommandRequest::SetBrightness { percent } => Self::SetBrightness { percent },
            CommandRequest::Brighten { percent } => Self::Brighten { percent },
            CommandRequest::Dim { percent } => Self::Dim { percent },
            CommandRequest::Open => Self::Open,
            CommandRequest::Close => Self::Close,
            CommandRequest::Stop => Self::Stop,
            CommandRequest::SetPosition { percent } => Self::SetPosition { percent },
            CommandRequest::SetTarget { tenths } => Self::SetTarget {
                target: tenths as f64 / 10.0,
            },
            CommandRequest::SetColorTemperature { kelvin, percent } => {
                Self::SetColorTemperature { kelvin, percent }
            }
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct NameDto {
    pub(crate) name: String,
}

#[derive(Deserialize)]
pub(crate) struct RoomDto {
    pub(crate) room: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct RoomLightsDto {
    pub(crate) room: String,
    pub(crate) on: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{DeviceId, Press, Pressed, State, Target};
    use serde_json::json;
    use std::time::{Duration, SystemTime};

    fn json_of(device: Device) -> serde_json::Value {
        serde_json::to_value(DeviceDto::from(device)).unwrap()
    }

    fn at_millis(millis: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_millis(millis)
    }

    #[test]
    fn a_device_shows_its_room_only_when_it_has_one() {
        let shown = |room: Option<&str>| {
            let climate = Device::climate(DeviceId::new("bedroom"), "Bedroom");
            serde_json::to_value(DeviceDto::from(climate.in_room(room.map(str::to_owned)))).unwrap()
        };
        assert_eq!(
            shown(Some("Upstairs")),
            json!({ "id": "bedroom", "name": "Bedroom", "room": "Upstairs", "kind": "climate" })
        );
        assert_eq!(
            shown(None),
            json!({ "id": "bedroom", "name": "Bedroom", "kind": "climate" })
        );
    }

    #[test]
    fn a_light_shows_its_state_and_when_it_reported_it() {
        let value = Setting::Light(LightValue {
            on_off: OnOff::On,
            brightness: Some(Brightness::new(40).unwrap()),
            white: None,
        });
        let reported_at = at_millis(1_797_548_000_123);
        let id = DeviceId::new("living-room");
        let light = Device::controlled(id, "Living room", State { value, reported_at });

        let expected = json!({
            "id": "living-room",
            "name": "Living room",
            "kind": "light",
            "on": true,
            "brightness": 40,
            "white": null,
            "reportedAt": 1_797_548_000_123_u64
        });
        assert_eq!(json_of(light), expected);
    }

    #[test]
    fn a_light_with_white_tones_shows_its_white() {
        let temperature = |kelvin| domain::ColorTemperature::new(kelvin).unwrap();
        let value = Setting::Light(LightValue {
            on_off: OnOff::Off,
            brightness: None,
            white: Some(domain::White {
                tones: domain::WhiteTones::new(temperature(2200), temperature(6500)).unwrap(),
                temperature: temperature(2700),
            }),
        });
        let reported_at = at_millis(1_797_548_000_123);
        let lamp = Device::controlled(DeviceId::new("lamp"), "Lamp", State { value, reported_at });

        let shown = json_of(lamp);

        let white = json!({ "kelvin": 2700, "warmest": 2200, "coolest": 6500 });
        assert_eq!(shown["white"], white);
        assert_eq!(shown["brightness"], serde_json::Value::Null);
    }

    #[test]
    fn a_color_temperature_is_set_with_a_brightness_or_without() {
        let commands = [
            (
                json!({ "type": "set_color_temperature", "kelvin": 2700 }),
                CommandRequest::SetColorTemperature {
                    kelvin: 2700,
                    percent: None,
                },
            ),
            (
                json!({ "type": "set_color_temperature", "kelvin": 2200, "percent": 40 }),
                CommandRequest::SetColorTemperature {
                    kelvin: 2200,
                    percent: Some(40),
                },
            ),
        ];
        for (json, request) in commands {
            let read: CommandDto = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(CommandRequest::from(read), request);
            assert_eq!(
                serde_json::to_value(CommandDto::from(request)).unwrap(),
                json
            );
        }
    }

    #[test]
    fn plugs_covers_and_thermostats_show_their_state() {
        let reported_at = at_millis(1_797_548_000_123);
        let position = Position::new(40).ok();
        for (value, expected) in [
            (
                Setting::Plug(OnOff::On),
                json!({ "kind": "plug", "on": true }),
            ),
            (
                Setting::Cover(CoverValue {
                    open: true,
                    position,
                }),
                json!({ "kind": "cover", "open": true, "position": 40 }),
            ),
            (
                Setting::Thermostat(Target::from_tenths(195).unwrap()),
                json!({ "kind": "thermostat", "target": 19.5 }),
            ),
        ] {
            let mut expected = expected;
            expected["id"] = json!("device");
            expected["name"] = json!("Device");
            expected["reportedAt"] = json!(1_797_548_000_123_u64);
            let state = State { value, reported_at };
            let device = Device::controlled(DeviceId::new("device"), "Device", state);
            assert_eq!(json_of(device), expected);
        }
    }

    #[test]
    fn commands_are_read_from_and_shown_as_json() {
        for (json, request) in [
            (json!({ "type": "turn_on" }), CommandRequest::TurnOn),
            (json!({ "type": "turn_off" }), CommandRequest::TurnOff),
            (json!({ "type": "open" }), CommandRequest::Open),
            (json!({ "type": "close" }), CommandRequest::Close),
            (json!({ "type": "stop" }), CommandRequest::Stop),
            (
                json!({ "type": "brighten", "percent": 20 }),
                CommandRequest::Brighten { percent: 20 },
            ),
            (
                json!({ "type": "dim", "percent": 20 }),
                CommandRequest::Dim { percent: 20 },
            ),
            (
                json!({ "type": "set_position", "percent": 40 }),
                CommandRequest::SetPosition { percent: 40 },
            ),
            (
                json!({ "type": "set_target", "target": 19.5 }),
                CommandRequest::SetTarget { tenths: 195 },
            ),
        ] {
            let read: CommandDto = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(CommandRequest::from(read), request);
            let shown = serde_json::to_value(CommandDto::from(request)).unwrap();
            assert_eq!(shown, json);
        }
    }

    #[test]
    fn a_button_shows_its_last_press_and_when_it_happened() {
        let hall = DeviceId::new("hall-button");
        let never_pressed = Device::button(hall.clone(), "Hall button", None);
        let expected = json!({
            "id": "hall-button",
            "name": "Hall button",
            "kind": "button",
            "lastPress": null
        });
        assert_eq!(json_of(never_pressed), expected);

        for (press, name) in [
            (Press::Short, "short"),
            (Press::Double, "double"),
            (Press::Long, "long"),
        ] {
            let at = at_millis(1_797_548_000_456);
            let pressed = Device::button(
                hall.clone(),
                "Hall button",
                Some(Pressed {
                    press,
                    which: None,
                    at,
                }),
            );
            let last_press = json!({ "press": name, "at": 1_797_548_000_456_u64 });
            assert_eq!(json_of(pressed)["lastPress"], last_press);
        }
    }

    #[test]
    fn a_sensor_is_shown_with_its_last_reading() {
        let at = UNIX_EPOCH + Duration::from_millis(1_797_548_000_123);
        let shown = |sense, reading: Option<Reading>| {
            let last = reading.map(|reading| Sensed { reading, at });
            let sensor = Device::sensor(DeviceId::new("sensor"), "Sensor", sense, last);
            serde_json::to_value(DeviceDto::from(sensor)).unwrap()
        };

        assert_eq!(
            shown(Sense::Contact, None),
            json!({ "id": "sensor", "name": "Sensor", "kind": "contact", "lastReading": null })
        );
        assert_eq!(
            shown(Sense::Motion, Some(Reading::NoMotion)),
            json!({
                "id": "sensor",
                "name": "Sensor",
                "kind": "motion",
                "lastReading": { "reading": "no_motion", "at": 1_797_548_000_123_u64 }
            })
        );
    }

    #[test]
    fn a_switch_shows_its_buttons_and_which_was_pressed_last() {
        let named = |name| ButtonName::new(name).unwrap();
        let last_press = Pressed {
            press: Press::Long,
            which: Some(named("Off")),
            at: at_millis(1_797_548_000_456),
        };
        let switch = Device::button(
            DeviceId::new("hall-switch"),
            "Hall switch",
            Some(last_press),
        )
        .with_buttons(vec![named("On"), named("Off")]);
        let expected = json!({
            "id": "hall-switch",
            "name": "Hall switch",
            "kind": "button",
            "lastPress": { "press": "long", "button": "Off", "at": 1_797_548_000_456_u64 },
            "buttons": ["On", "Off"]
        });
        assert_eq!(json_of(switch), expected);
    }
}
