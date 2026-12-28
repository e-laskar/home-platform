use application::{Announced, Announcement};
use domain::{
    Brightness, ButtonName, ColorTemperature, Command, CoverValue, DeviceId, Level, LightValue,
    Measure, OnOff, Position, Press, Reading, Sense, Setting, Target, White, WhiteTones, tenths_of,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    Confirmed(Setting),
    Done,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Raw")]
pub(crate) enum Incoming {
    Hello(Vec<Result<Announcement, String>>),
    State(DeviceId, Setting),
    Pressed(DeviceId, Option<ButtonName>, Press),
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
        button: Option<String>,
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
    on: Option<bool>,
    brightness: Option<i64>,
    open: Option<bool>,
    position: Option<i64>,
    target: Option<f64>,
    white: Option<WhiteDto>,
}

#[derive(Deserialize)]
struct WhiteDto {
    kelvin: i64,
    warmest: i64,
    coolest: i64,
}

impl TryFrom<WhiteDto> for White {
    type Error = String;

    fn try_from(white: WhiteDto) -> Result<Self, String> {
        let temperature =
            |kelvin| ColorTemperature::new(kelvin).map_err(|invalid| invalid.to_string());
        let tones = WhiteTones::new(temperature(white.warmest)?, temperature(white.coolest)?)
            .map_err(|invalid| invalid.to_string())?;
        Ok(Self {
            tones,
            temperature: temperature(white.kelvin)?,
        })
    }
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
    Plug {
        id: String,
        name: String,
        state: StateDto,
    },
    Cover {
        id: String,
        name: String,
        state: StateDto,
    },
    Thermostat {
        id: String,
        name: String,
        state: StateDto,
    },
    Button {
        id: String,
        name: String,
        #[serde(default)]
        buttons: Vec<String>,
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

impl TryFrom<StateDto> for Setting {
    type Error = String;

    fn try_from(state: StateDto) -> Result<Self, String> {
        match (state.on, state.open, state.target) {
            (Some(on), None, None) => {
                let brightness = state
                    .brightness
                    .map(Brightness::new)
                    .transpose()
                    .map_err(|invalid| invalid.to_string())?;
                let white = state.white.map(White::try_from).transpose()?;
                let on_off = if on { OnOff::On } else { OnOff::Off };
                Ok(Self::Light(LightValue {
                    on_off,
                    brightness,
                    white,
                }))
            }
            (None, Some(open), None) => {
                let position = state
                    .position
                    .map(Position::new)
                    .transpose()
                    .map_err(|invalid| invalid.to_string())?;
                Ok(Self::Cover(CoverValue { open, position }))
            }
            (None, None, Some(target)) => Target::from_tenths(tenths_of(target))
                .map(Self::Thermostat)
                .map_err(|invalid| invalid.to_string()),
            _ => Err("a state is on, open or a target".to_owned()),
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
            Raw::Pressed {
                device,
                button,
                press,
            } => {
                let which = button.as_deref().map(button_name).transpose()?;
                Self::Pressed(DeviceId::new(device), which, press.into())
            }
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

fn button_name(name: &str) -> Result<ButtonName, String> {
    ButtonName::new(name).map_err(|invalid| invalid.to_string())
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
    let setting = |state| Setting::try_from(state).map_err(|_| device.to_string());
    let (id, name, kind) = match announced {
        DeviceDto::Light { id, name, state } => match setting(state)? {
            light @ Setting::Light(_) => (id, name, Announced::Controlled(light)),
            _ => return Err(device.to_string()),
        },
        DeviceDto::Plug { id, name, state } => match setting(state)? {
            Setting::Light(LightValue { on_off, .. }) => {
                (id, name, Announced::Controlled(Setting::Plug(on_off)))
            }
            _ => return Err(device.to_string()),
        },
        DeviceDto::Cover { id, name, state } => match setting(state)? {
            cover @ Setting::Cover(_) => (id, name, Announced::Controlled(cover)),
            _ => return Err(device.to_string()),
        },
        DeviceDto::Thermostat { id, name, state } => match setting(state)? {
            thermostat @ Setting::Thermostat(_) => (id, name, Announced::Controlled(thermostat)),
            _ => return Err(device.to_string()),
        },
        DeviceDto::Button { id, name, buttons } => {
            let buttons = buttons
                .iter()
                .map(|name| button_name(name).map_err(|_| device.to_string()))
                .collect::<Result<Vec<_>, _>>()?;
            if (1..buttons.len()).any(|index| buttons[..index].contains(&buttons[index])) {
                return Err(device.to_string());
            }
            (id, name, Announced::Button(buttons))
        }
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
        Command::Open => json!({ "type": "open" }),
        Command::Close => json!({ "type": "close" }),
        Command::Stop => json!({ "type": "stop" }),
        Command::SetPosition(position) => {
            json!({ "type": "set_position", "percent": position.percent() })
        }
        Command::SetTarget(target) => {
            json!({ "type": "set_target", "target": target.degrees() })
        }
        Command::SetColorTemperature {
            temperature,
            brightness,
        } => {
            let mut command =
                json!({ "type": "set_color_temperature", "kelvin": temperature.kelvin() });
            if let Some(brightness) = brightness {
                command["percent"] = json!(brightness.percent());
            }
            command
        }
    };
    json!({ "id": id, "type": "command", "device": device.as_str(), "command": command })
}
