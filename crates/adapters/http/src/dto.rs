use application::{Error, Home};
use domain::{Brightness, CommandRequest, Device, Kind, OnOff, Press, Pressed};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize)]
pub(crate) struct DeviceDto {
    id: String,
    name: String,
    #[serde(flatten)]
    kind: KindDto,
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
        /// Milliseconds since the Unix epoch.
        reported_at: u64,
    },
    Button {
        last_press: Option<PressedDto>,
    },
}

#[derive(Serialize)]
struct PressedDto {
    press: PressDto,
    at: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum PressDto {
    Short,
    Double,
    Long,
}

impl From<Device> for DeviceDto {
    fn from(device: Device) -> Self {
        let kind = match device.kind() {
            Kind::Light(domain::State { value, reported_at }) => KindDto::Light {
                on: value.on_off == OnOff::On,
                brightness: value.brightness.map(Brightness::percent),
                reported_at: millis_since_epoch(reported_at),
            },
            Kind::Button(last_press) => KindDto::Button {
                last_press: last_press.map(PressedDto::from),
            },
        };
        Self {
            id: device.id().as_str().to_owned(),
            name: device.name().to_owned(),
            kind,
        }
    }
}

impl From<Pressed> for PressedDto {
    fn from(Pressed { press, at }: Pressed) -> Self {
        let press = match press {
            Press::Short => PressDto::Short,
            Press::Double => PressDto::Double,
            Press::Long => PressDto::Long,
        };
        let at = millis_since_epoch(at);
        Self { press, at }
    }
}

fn millis_since_epoch(time: SystemTime) -> u64 {
    let since_epoch = time.duration_since(UNIX_EPOCH);
    since_epoch.map_or(0, |elapsed| elapsed.as_millis() as u64)
}

pub(crate) fn snapshot(home: &Home) -> Result<Vec<DeviceDto>, Error> {
    Ok(home.devices()?.into_iter().map(DeviceDto::from).collect())
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum CommandDto {
    TurnOn,
    TurnOff,
    SetBrightness { percent: i64 },
}

impl From<CommandDto> for CommandRequest {
    fn from(command: CommandDto) -> Self {
        match command {
            CommandDto::TurnOn => Self::TurnOn,
            CommandDto::TurnOff => Self::TurnOff,
            CommandDto::SetBrightness { percent } => Self::SetBrightness { percent },
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct NameDto {
    pub(crate) name: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{DeviceId, LightValue, Press, Pressed, State};
    use serde_json::json;
    use std::time::{Duration, SystemTime};

    fn json_of(device: Device) -> serde_json::Value {
        serde_json::to_value(DeviceDto::from(device)).unwrap()
    }

    fn at_millis(millis: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_millis(millis)
    }

    #[test]
    fn a_light_shows_its_state_and_when_it_reported_it() {
        let value = LightValue {
            on_off: OnOff::On,
            brightness: Some(Brightness::new(40).unwrap()),
        };
        let reported_at = at_millis(1_797_548_000_123);
        let id = DeviceId::new("living-room");
        let light = Device::light(id, "Living room", State { value, reported_at });

        let expected = json!({
            "id": "living-room",
            "name": "Living room",
            "kind": "light",
            "on": true,
            "brightness": 40,
            "reportedAt": 1_797_548_000_123_u64
        });
        assert_eq!(json_of(light), expected);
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
            let pressed = Device::button(hall.clone(), "Hall button", Some(Pressed { press, at }));
            let last_press = json!({ "press": name, "at": 1_797_548_000_456_u64 });
            assert_eq!(json_of(pressed)["lastPress"], last_press);
        }
    }
}
