use crate::{
    Brightness, CommandRequest, InvalidBrightness, LightValue, OnOff, Refusal, command::Command,
};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Light(LightValue),
    Plug(OnOff),
    Cover(CoverValue),
    Thermostat(Target),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverValue {
    pub open: bool,
    pub position: Option<Position>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPosition;

impl fmt::Display for InvalidPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("A position must be between 0% and 100%")
    }
}

impl std::error::Error for InvalidPosition {}

impl Position {
    pub fn new(percent: i64) -> Result<Self, InvalidPosition> {
        match u8::try_from(percent) {
            Ok(percent @ 0..=100) => Ok(Self(percent)),
            _ => Err(InvalidPosition),
        }
    }

    pub fn percent(self) -> u8 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    tenths: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidTarget;

const LOWEST_TARGET: i16 = 5;
const HIGHEST_TARGET: i16 = 35;

impl fmt::Display for InvalidTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "A thermostat must be set between {LOWEST_TARGET} °C and {HIGHEST_TARGET} °C"
        )
    }
}

impl std::error::Error for InvalidTarget {}

impl Target {
    pub fn from_tenths(tenths: i64) -> Result<Self, InvalidTarget> {
        match i16::try_from(tenths) {
            Ok(tenths) if (LOWEST_TARGET * 10..=HIGHEST_TARGET * 10).contains(&tenths) => {
                Ok(Self { tenths })
            }
            _ => Err(InvalidTarget),
        }
    }

    pub fn tenths(self) -> i16 {
        self.tenths
    }

    pub fn degrees(self) -> f64 {
        f64::from(self.tenths) / 10.0
    }
}

pub fn tenths_of(degrees: f64) -> i64 {
    (degrees * 10.0).round() as i64
}

impl From<LightValue> for Setting {
    fn from(value: LightValue) -> Self {
        Self::Light(value)
    }
}

impl Setting {
    pub fn on_off(self) -> Option<OnOff> {
        match self {
            Self::Light(LightValue { on_off, .. }) | Self::Plug(on_off) => Some(on_off),
            Self::Cover(_) | Self::Thermostat(_) => None,
        }
    }

    pub fn same_kind(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    pub(crate) fn once_told(self, told: Self) -> Option<Self> {
        match (self, told) {
            (Self::Light(known), Self::Light(told)) => {
                let brightness = known
                    .brightness
                    .map(|known| told.brightness.unwrap_or(known));
                let white = known.white.map(|known| told.white.unwrap_or(known));
                Some(Self::Light(LightValue {
                    brightness,
                    white,
                    ..told
                }))
            }
            (Self::Plug(_), Self::Light(told)) => Some(Self::Plug(told.on_off)),
            (Self::Cover(known), Self::Cover(told)) => {
                let position = known.position.map(|known| told.position.unwrap_or(known));
                Some(Self::Cover(CoverValue { position, ..told }))
            }
            (Self::Plug(_), Self::Plug(_)) | (Self::Thermostat(_), Self::Thermostat(_)) => {
                Some(told)
            }
            _ => None,
        }
    }

    pub(crate) fn command_for(self, request: CommandRequest) -> Result<Command, Refusal> {
        match (self, request) {
            (Self::Light(_) | Self::Plug(_), CommandRequest::TurnOn) => Ok(Command::TurnOn),
            (Self::Light(_) | Self::Plug(_), CommandRequest::TurnOff) => Ok(Command::TurnOff),
            (
                Self::Light(LightValue {
                    brightness: Some(_),
                    ..
                }),
                CommandRequest::SetBrightness { percent },
            ) => Brightness::new(percent)
                .map(Command::SetBrightness)
                .map_err(|InvalidBrightness| Refusal::InvalidBrightness(InvalidBrightness)),
            (
                Self::Light(LightValue {
                    brightness: Some(actual),
                    ..
                }),
                CommandRequest::Brighten { percent } | CommandRequest::Dim { percent },
            ) => {
                let step = Brightness::new(percent).map_err(Refusal::InvalidBrightness)?;
                let step = i64::from(step.percent());
                let actual = i64::from(actual.percent());
                let next = match request {
                    CommandRequest::Dim { .. } => actual - step,
                    _ => actual + step,
                };
                Brightness::new(next.clamp(1, 100))
                    .map(Command::SetBrightness)
                    .map_err(Refusal::InvalidBrightness)
            }
            (
                Self::Light(LightValue {
                    white: Some(white),
                    brightness: dimmable,
                    ..
                }),
                CommandRequest::SetColorTemperature { kelvin, percent },
            ) => {
                let brightness = match percent {
                    None => None,
                    Some(_) if dimmable.is_none() => return Err(Refusal::NotSupported),
                    Some(percent) => {
                        Some(Brightness::new(percent).map_err(Refusal::InvalidBrightness)?)
                    }
                };
                let temperature = white
                    .tones
                    .take(kelvin)
                    .ok_or(Refusal::OutOfWhiteTones(white.tones))?;
                Ok(Command::SetColorTemperature {
                    temperature,
                    brightness,
                })
            }
            (Self::Cover(_), CommandRequest::Open) => Ok(Command::Open),
            (Self::Cover(_), CommandRequest::Close) => Ok(Command::Close),
            (Self::Cover(_), CommandRequest::Stop) => Ok(Command::Stop),
            (
                Self::Cover(CoverValue {
                    position: Some(_), ..
                }),
                CommandRequest::SetPosition { percent },
            ) => Position::new(percent)
                .map(Command::SetPosition)
                .map_err(Refusal::InvalidPosition),
            (Self::Thermostat(_), CommandRequest::SetTarget { tenths }) => {
                Target::from_tenths(tenths)
                    .map(Command::SetTarget)
                    .map_err(Refusal::InvalidTarget)
            }
            _ => Err(Refusal::NotSupported),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ColorTemperature, WhiteTones};

    fn cover(open: bool, position: Option<i64>) -> Setting {
        let position = position.map(|percent| Position::new(percent).unwrap());
        Setting::Cover(CoverValue { open, position })
    }

    fn light(on_off: OnOff, brightness: Option<i64>) -> Setting {
        let brightness = brightness.map(|percent| Brightness::new(percent).unwrap());
        Setting::Light(LightValue {
            on_off,
            brightness,
            white: None,
        })
    }

    fn white(kelvin: i64) -> crate::White {
        let tones = WhiteTones::new(
            ColorTemperature::new(2200).unwrap(),
            ColorTemperature::new(6500).unwrap(),
        )
        .unwrap();
        crate::White {
            tones,
            temperature: ColorTemperature::new(kelvin).unwrap(),
        }
    }

    fn white_light(brightness: Option<i64>, kelvin: i64) -> Setting {
        let brightness = brightness.map(|percent| Brightness::new(percent).unwrap());
        Setting::Light(LightValue {
            on_off: OnOff::On,
            brightness,
            white: Some(white(kelvin)),
        })
    }

    fn warm(kelvin: i64, percent: Option<i64>) -> CommandRequest {
        CommandRequest::SetColorTemperature { kelvin, percent }
    }

    #[test]
    fn a_light_with_white_tones_takes_a_color_temperature_and_maybe_a_brightness() {
        let dimmable = white_light(Some(100), 4000);
        let temperature = ColorTemperature::new(2700).unwrap();
        assert_eq!(
            dimmable.command_for(warm(2700, None)),
            Ok(Command::SetColorTemperature {
                temperature,
                brightness: None
            })
        );
        assert_eq!(
            dimmable.command_for(warm(2700, Some(40))),
            Ok(Command::SetColorTemperature {
                temperature,
                brightness: Some(Brightness::new(40).unwrap())
            })
        );
        assert_eq!(
            dimmable.command_for(warm(2700, Some(0))),
            Err(Refusal::InvalidBrightness(InvalidBrightness))
        );
        let tones = white(4000).tones;
        for out_of_range in [2199, 6501] {
            assert_eq!(
                dimmable.command_for(warm(out_of_range, None)),
                Err(Refusal::OutOfWhiteTones(tones))
            );
        }
        let not_dimmable = white_light(None, 4000);
        assert!(not_dimmable.command_for(warm(2700, None)).is_ok());
        assert_eq!(
            not_dimmable.command_for(warm(2700, Some(40))),
            Err(Refusal::NotSupported)
        );
        for without_white in [light(OnOff::On, Some(40)), Setting::Plug(OnOff::On)] {
            assert_eq!(
                without_white.command_for(warm(2700, None)),
                Err(Refusal::NotSupported)
            );
        }
    }

    #[test]
    fn a_light_with_white_tones_keeps_its_white_when_a_report_leaves_it_out() {
        let known = white_light(Some(40), 4000);
        assert_eq!(
            known.once_told(white_light(Some(60), 2700)),
            Some(white_light(Some(60), 2700))
        );
        let without_white = light(OnOff::On, Some(60));
        assert_eq!(
            known.once_told(without_white),
            Some(white_light(Some(60), 4000))
        );
        assert_eq!(
            light(OnOff::On, Some(40)).once_told(white_light(Some(60), 2700)),
            Some(light(OnOff::On, Some(60)))
        );
    }

    fn thermostat(tenths: i64) -> Setting {
        Setting::Thermostat(Target::from_tenths(tenths).unwrap())
    }

    #[test]
    fn settings_are_of_the_same_kind_whatever_their_values() {
        let kinds = [
            [light(OnOff::On, None), light(OnOff::Off, Some(40))],
            [Setting::Plug(OnOff::On), Setting::Plug(OnOff::Off)],
            [cover(true, Some(40)), cover(false, None)],
            [thermostat(190), thermostat(215)],
        ];
        for (row, [setting, _]) in kinds.into_iter().enumerate() {
            for (other_row, [_, other]) in kinds.into_iter().enumerate() {
                assert_eq!(setting.same_kind(other), row == other_row);
            }
        }
    }

    #[test]
    fn a_position_goes_from_0_to_100_percent() {
        for percent in [0, 100] {
            assert_eq!(
                i64::from(Position::new(percent).unwrap().percent()),
                percent
            );
        }
        for percent in [-1, 101, 256] {
            assert_eq!(Position::new(percent), Err(InvalidPosition));
        }
        assert_eq!(
            InvalidPosition.to_string(),
            "A position must be between 0% and 100%"
        );
    }

    #[test]
    fn a_target_goes_from_5_to_35_degrees() {
        for (tenths, degrees) in [(50, 5.0), (195, 19.5), (350, 35.0)] {
            let target = Target::from_tenths(tenths).unwrap();
            assert_eq!(i64::from(target.tenths()), tenths);
            assert_eq!(target.degrees(), degrees);
            assert_eq!(tenths_of(degrees), tenths);
        }
        for tenths in [49, 351, 65_536 + 200] {
            assert_eq!(Target::from_tenths(tenths), Err(InvalidTarget));
        }
        assert_eq!(
            InvalidTarget.to_string(),
            "A thermostat must be set between 5 °C and 35 °C"
        );
    }

    #[test]
    fn each_kind_takes_its_own_commands() {
        let on_off = [
            (CommandRequest::TurnOn, Command::TurnOn),
            (CommandRequest::TurnOff, Command::TurnOff),
        ];
        let moves = [
            (CommandRequest::Open, Command::Open),
            (CommandRequest::Close, Command::Close),
            (CommandRequest::Stop, Command::Stop),
        ];
        let position = (
            CommandRequest::SetPosition { percent: 40 },
            Command::SetPosition(Position::new(40).unwrap()),
        );
        let brightness = (
            CommandRequest::SetBrightness { percent: 40 },
            Command::SetBrightness(Brightness::new(40).unwrap()),
        );
        let target = (
            CommandRequest::SetTarget { tenths: 195 },
            Command::SetTarget(Target::from_tenths(195).unwrap()),
        );
        let every = [&on_off[..], &moves[..], &[position, brightness, target]].concat();
        for (setting, supported) in [
            (light(OnOff::On, None), on_off.to_vec()),
            (
                light(OnOff::On, Some(10)),
                [&on_off[..], &[brightness]].concat(),
            ),
            (Setting::Plug(OnOff::On), on_off.to_vec()),
            (cover(true, None), moves.to_vec()),
            (cover(true, Some(10)), [&moves[..], &[position]].concat()),
            (thermostat(190), vec![target]),
        ] {
            for known in &every {
                let expected = if supported.contains(known) {
                    Ok(known.1)
                } else {
                    Err(Refusal::NotSupported)
                };
                assert_eq!(setting.command_for(known.0), expected, "{setting:?}");
            }
        }
    }

    #[test]
    fn a_light_is_brightened_and_dimmed_from_its_brightness_between_1_and_100() {
        let brighten = |percent| CommandRequest::Brighten { percent };
        let dim = |percent| CommandRequest::Dim { percent };
        for (actual, request, expected) in [
            (40, brighten(20), 60),
            (90, brighten(20), 100),
            (40, dim(20), 20),
            (10, dim(20), 1),
        ] {
            let brightness = Brightness::new(expected).unwrap();
            assert_eq!(
                light(OnOff::On, Some(actual)).command_for(request),
                Ok(Command::SetBrightness(brightness))
            );
        }
        for request in [brighten(0), dim(101)] {
            assert_eq!(
                light(OnOff::On, Some(40)).command_for(request),
                Err(Refusal::InvalidBrightness(InvalidBrightness))
            );
        }
        for other in [light(OnOff::On, None), Setting::Plug(OnOff::On)] {
            assert_eq!(other.command_for(dim(20)), Err(Refusal::NotSupported));
        }
    }

    #[test]
    fn a_command_out_of_range_is_refused_with_the_range() {
        assert_eq!(
            cover(true, Some(10)).command_for(CommandRequest::SetPosition { percent: 101 }),
            Err(Refusal::InvalidPosition(InvalidPosition))
        );
        assert_eq!(
            thermostat(190).command_for(CommandRequest::SetTarget { tenths: 351 }),
            Err(Refusal::InvalidTarget(InvalidTarget))
        );
    }

    #[test]
    fn what_a_device_tells_updates_what_is_known_of_it() {
        for (known, told, expected) in [
            (light(OnOff::On, Some(40)), Setting::Plug(OnOff::Off), None),
            (
                Setting::Plug(OnOff::On),
                Setting::Plug(OnOff::Off),
                Some(Setting::Plug(OnOff::Off)),
            ),
            (
                Setting::Plug(OnOff::On),
                light(OnOff::Off, None),
                Some(Setting::Plug(OnOff::Off)),
            ),
            (
                cover(false, Some(0)),
                cover(true, Some(40)),
                Some(cover(true, Some(40))),
            ),
            (
                cover(false, Some(0)),
                cover(true, None),
                Some(cover(true, Some(0))),
            ),
            (
                cover(false, None),
                cover(true, Some(40)),
                Some(cover(true, None)),
            ),
            (thermostat(190), thermostat(215), Some(thermostat(215))),
            (thermostat(190), cover(true, None), None),
        ] {
            assert_eq!(known.once_told(told), expected, "{known:?} then {told:?}");
        }
    }

    #[test]
    fn only_lights_and_plugs_are_on_or_off() {
        assert_eq!(light(OnOff::On, None).on_off(), Some(OnOff::On));
        assert_eq!(Setting::Plug(OnOff::Off).on_off(), Some(OnOff::Off));
        assert_eq!(cover(true, None).on_off(), None);
        assert_eq!(thermostat(190).on_off(), None);
    }
}
