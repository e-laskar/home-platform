use application::{Announced, Announcement};
use domain::{
    Brightness, Command, DeviceId, Level, LightValue, Measure, OnOff, Press, Reading, Sense,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    Confirmed(LightValue),
    Done,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Raw")]
pub(crate) enum Incoming {
    Hello(Vec<Result<Announcement, String>>),
    State(DeviceId, LightValue),
    Pressed(DeviceId, Press),
    Sensed(DeviceId, Reading),
    Measured(DeviceId, Vec<Level>),
    Answer(u64, Answer),
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Raw {
    Hello {
        devices: Vec<Value>,
    },
    State {
        device: String,
        state: StateDto,
    },
    Pressed {
        device: String,
        press: PressDto,
    },
    Sensed {
        device: String,
        reading: ReadingDto,
    },
    Measured {
        device: String,
        levels: BTreeMap<String, f64>,
    },
    Confirmed {
        id: u64,
        state: StateDto,
    },
    Done {
        id: u64,
    },
    Failed {
        id: u64,
        reason: String,
    },
}

#[derive(Deserialize)]
struct StateDto {
    on: bool,
    brightness: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum PressDto {
    Short,
    Double,
    Long,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ReadingDto {
    Open,
    Closed,
    Motion,
    NoMotion,
}

#[derive(Deserialize)]
struct AnnouncedDto {
    #[serde(flatten)]
    device: DeviceDto,
    #[serde(default)]
    levels: BTreeMap<String, Option<f64>>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum DeviceDto {
    Light {
        id: String,
        name: String,
        state: StateDto,
    },
    Button {
        id: String,
        name: String,
    },
    Contact {
        id: String,
        name: String,
        reading: Option<ReadingDto>,
    },
    Motion {
        id: String,
        name: String,
        reading: Option<ReadingDto>,
    },
    Climate {
        id: String,
        name: String,
    },
}

impl TryFrom<StateDto> for LightValue {
    type Error = String;

    fn try_from(state: StateDto) -> Result<Self, String> {
        let brightness = match state.brightness {
            Some(percent) => Some(Brightness::new(percent).map_err(|invalid| invalid.to_string())?),
            None => None,
        };
        let on_off = if state.on { OnOff::On } else { OnOff::Off };
        Ok(Self { on_off, brightness })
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

impl TryFrom<Raw> for Incoming {
    type Error = String;

    fn try_from(raw: Raw) -> Result<Self, String> {
        Ok(match raw {
            Raw::Hello { devices } => Self::Hello(devices.into_iter().map(announcement).collect()),
            Raw::State { device, state } => Self::State(DeviceId::new(device), state.try_into()?),
            Raw::Pressed { device, press } => Self::Pressed(DeviceId::new(device), press.into()),
            Raw::Sensed { device, reading } => Self::Sensed(DeviceId::new(device), reading.into()),
            Raw::Measured { device, levels } => {
                let levels = levels
                    .into_iter()
                    .map(|(name, value)| level(measure(&name)?, value))
                    .collect::<Result<_, _>>()?;
                Self::Measured(DeviceId::new(device), levels)
            }
            Raw::Confirmed { id, state } => Self::Answer(id, Answer::Confirmed(state.try_into()?)),
            Raw::Done { id } => Self::Answer(id, Answer::Done),
            Raw::Failed { id, reason } => Self::Answer(id, Answer::Failed(reason)),
        })
    }
}

fn measure(name: &str) -> Result<Measure, String> {
    Measure::named(name).ok_or_else(|| format!("unknown measure: {name}"))
}

fn level(measure: Measure, value: f64) -> Result<Level, String> {
    Level::new(measure, value).map_err(|invalid| invalid.to_string())
}

fn announcement(device: Value) -> Result<Announcement, String> {
    let not_understood = |_| device.to_string();
    let sensor = |sense, reading: Option<ReadingDto>| {
        let reading = reading.map(Reading::from);
        match reading {
            Some(reading) if reading.sense() != sense => Err(device.to_string()),
            _ => Ok(Announced::Sensor { sense, reading }),
        }
    };
    let AnnouncedDto {
        device: announced,
        levels,
    } = serde_json::from_value(device.clone()).map_err(not_understood)?;
    let (id, name, kind) = match announced {
        DeviceDto::Light { id, name, state } => {
            let value = LightValue::try_from(state).map_err(|_| device.to_string())?;
            (id, name, Announced::Light(value))
        }
        DeviceDto::Button { id, name } => (id, name, Announced::Button),
        DeviceDto::Contact { id, name, reading } => (id, name, sensor(Sense::Contact, reading)?),
        DeviceDto::Motion { id, name, reading } => (id, name, sensor(Sense::Motion, reading)?),
        DeviceDto::Climate { id, name } => (id, name, Announced::Climate),
    };
    let levels = levels
        .into_iter()
        .map(|(name, value)| {
            let measure = measure(&name)?;
            let known = value.map(|value| level(measure, value)).transpose()?;
            Ok((measure, known))
        })
        .collect::<Result<_, String>>()
        .map_err(|_| device.to_string())?;
    let id = DeviceId::new(id);
    Ok(Announcement {
        id,
        name,
        kind,
        levels,
    })
}

pub(crate) fn command_json(id: u64, device: &DeviceId, command: Command) -> Value {
    let command = match command {
        Command::TurnOn => json!({ "type": "turn_on" }),
        Command::TurnOff => json!({ "type": "turn_off" }),
        Command::SetBrightness(brightness) => {
            json!({ "type": "set_brightness", "percent": brightness.percent() })
        }
    };
    json!({ "id": id, "type": "command", "device": device.as_str(), "command": command })
}
