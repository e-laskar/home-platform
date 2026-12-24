use crate::unreadable;
use domain::{
    Brightness, ColorTemperature, CoverValue, LightValue, OnOff, Position, Setting, Target, White,
    WhiteTones,
};
use rusqlite::Row;

#[derive(Default)]
pub(crate) struct SettingColumns {
    pub(crate) kind: &'static str,
    pub(crate) is_on: Option<bool>,
    pub(crate) brightness: Option<u8>,
    pub(crate) is_open: Option<bool>,
    pub(crate) position: Option<u8>,
    pub(crate) target: Option<i16>,
    pub(crate) kelvin: Option<u16>,
    pub(crate) warmest: Option<u16>,
    pub(crate) coolest: Option<u16>,
}

impl From<Setting> for SettingColumns {
    fn from(setting: Setting) -> Self {
        match setting {
            Setting::Light(LightValue {
                on_off,
                brightness,
                white,
            }) => Self {
                kind: "light",
                is_on: Some(on_off == OnOff::On),
                brightness: brightness.map(Brightness::percent),
                kelvin: white.map(|white| white.temperature.kelvin()),
                warmest: white.map(|white| white.tones.warmest().kelvin()),
                coolest: white.map(|white| white.tones.coolest().kelvin()),
                ..Self::default()
            },
            Setting::Plug(on_off) => Self {
                kind: "plug",
                is_on: Some(on_off == OnOff::On),
                ..Self::default()
            },
            Setting::Cover(CoverValue { open, position }) => Self {
                kind: "cover",
                is_open: Some(open),
                position: position.map(Position::percent),
                ..Self::default()
            },
            Setting::Thermostat(target) => Self {
                kind: "thermostat",
                target: Some(target.tenths()),
                ..Self::default()
            },
        }
    }
}

pub(crate) struct Places {
    pub(crate) is_on: usize,
    pub(crate) brightness: usize,
    pub(crate) is_open: usize,
    pub(crate) position: usize,
    pub(crate) target: usize,
    pub(crate) kelvin: usize,
    pub(crate) warmest: usize,
    pub(crate) coolest: usize,
}

pub(crate) fn setting_from(
    row: &Row,
    kind: &str,
    places: &Places,
) -> rusqlite::Result<Option<Setting>> {
    let on_off = || {
        let is_on = row.get(places.is_on)?;
        Ok::<_, rusqlite::Error>(if is_on { OnOff::On } else { OnOff::Off })
    };
    let setting = match kind {
        "light" => {
            let brightness = row
                .get::<_, Option<i64>>(places.brightness)?
                .map(Brightness::new)
                .transpose()
                .map_err(|invalid| unreadable(places.brightness, invalid))?;
            let on_off = on_off()?;
            let white = white_from(row, places)?;
            Setting::Light(LightValue {
                on_off,
                brightness,
                white,
            })
        }
        "plug" => Setting::Plug(on_off()?),
        "cover" => {
            let position = row
                .get::<_, Option<i64>>(places.position)?
                .map(Position::new)
                .transpose()
                .map_err(|invalid| unreadable(places.position, invalid))?;
            let open = row.get(places.is_open)?;
            Setting::Cover(CoverValue { open, position })
        }
        "thermostat" => {
            let target = Target::from_tenths(row.get(places.target)?)
                .map_err(|invalid| unreadable(places.target, invalid))?;
            Setting::Thermostat(target)
        }
        _ => return Ok(None),
    };
    Ok(Some(setting))
}

/// The white of a light, if it has white tones: its color temperature and the range it takes.
fn white_from(row: &Row, places: &Places) -> rusqlite::Result<Option<White>> {
    let Some(kelvin) = row.get::<_, Option<i64>>(places.kelvin)? else {
        return Ok(None);
    };
    let temperature_at = |place: usize, kelvin: i64| {
        ColorTemperature::new(kelvin).map_err(|invalid| unreadable(place, invalid))
    };
    let temperature = temperature_at(places.kelvin, kelvin)?;
    let warmest = temperature_at(places.warmest, row.get(places.warmest)?)?;
    let coolest = temperature_at(places.coolest, row.get(places.coolest)?)?;
    let tones =
        WhiteTones::new(warmest, coolest).map_err(|invalid| unreadable(places.warmest, invalid))?;
    Ok(Some(White { tones, temperature }))
}
