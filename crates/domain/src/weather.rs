use crate::Date;

/// The weather where the home is, now and for the next days.
#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    pub now: Conditions,
    pub days: Vec<DayForecast>,
}

/// Temperatures are in °C, the humidity in % and the wind in km/h.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conditions {
    pub temperature: f64,
    pub feels_like: f64,
    pub humidity: f64,
    pub wind: f64,
    pub sky: Sky,
    pub is_day: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DayForecast {
    pub date: Date,
    pub sky: Sky,
    pub lowest: f64,
    pub highest: f64,
    /// How likely rain or snow is, in %, if the service tells.
    pub rain: Option<f64>,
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
