use crate::{Date, TimeOfDay};

/// The weather where the home is, now and for the week that starts today.
/// Temperatures are in °C, humidity and chances in %, wind in km/h and rain in mm.
#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    pub now: Conditions,
    pub days: Vec<DayForecast>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conditions {
    /// When it was so, in the time zone of the home.
    pub at: TimeOfDay,
    pub temperature: f64,
    pub feels_like: f64,
    pub humidity: f64,
    pub wind: f64,
    pub gusts: f64,
    pub sky: Sky,
    pub is_day: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DayForecast {
    pub date: Date,
    pub sky: Sky,
    pub lowest: f64,
    pub highest: f64,
    /// How likely rain or snow is, if the service tells.
    pub rain_chance: Option<f64>,
    pub rain: f64,
    pub wind: f64,
    pub gusts: f64,
    /// The highest UV index, if the service tells.
    pub uv: Option<f64>,
    pub sunrise: TimeOfDay,
    pub sunset: TimeOfDay,
    pub hours: Vec<HourForecast>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HourForecast {
    pub at: TimeOfDay,
    pub temperature: f64,
    pub sky: Sky,
    pub is_day: bool,
    pub rain_chance: Option<f64>,
    pub rain: f64,
    pub wind: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}
