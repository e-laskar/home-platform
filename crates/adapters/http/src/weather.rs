use crate::{
    Api,
    devices::{failure, status_of},
};
use axum::{
    Json,
    extract::State,
    response::{IntoResponse, Response},
};
use domain::{DayForecast, HourForecast, Sky, TimeOfDay, Weather};
use serde::Serialize;

pub(crate) async fn show_weather(State(api): State<Api>) -> Response {
    match api.home.weather().await {
        Ok(weather) => Json(WeatherDto::from(weather)).into_response(),
        Err(error) => failure(status_of(&error), &error.to_string()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WeatherDto {
    at: String,
    temperature: f64,
    feels_like: f64,
    humidity: f64,
    wind: f64,
    gusts: f64,
    sky: &'static str,
    is_day: bool,
    days: Vec<DayDto>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DayDto {
    date: String,
    sky: &'static str,
    lowest: f64,
    highest: f64,
    rain_chance: Option<f64>,
    rain: f64,
    wind: f64,
    gusts: f64,
    uv: Option<f64>,
    sunrise: String,
    sunset: String,
    hours: Vec<HourDto>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HourDto {
    at: String,
    temperature: f64,
    sky: &'static str,
    is_day: bool,
    rain_chance: Option<f64>,
    rain: f64,
    wind: f64,
}

impl From<Weather> for WeatherDto {
    fn from(Weather { now, days }: Weather) -> Self {
        Self {
            at: clock(now.at),
            temperature: now.temperature,
            feels_like: now.feels_like,
            humidity: now.humidity,
            wind: now.wind,
            gusts: now.gusts,
            sky: name_of(now.sky),
            is_day: now.is_day,
            days: days.into_iter().map(DayDto::from).collect(),
        }
    }
}

impl From<DayForecast> for DayDto {
    fn from(day: DayForecast) -> Self {
        Self {
            date: day.date.to_string(),
            sky: name_of(day.sky),
            lowest: day.lowest,
            highest: day.highest,
            rain_chance: day.rain_chance,
            rain: day.rain,
            wind: day.wind,
            gusts: day.gusts,
            uv: day.uv,
            sunrise: clock(day.sunrise),
            sunset: clock(day.sunset),
            hours: day.hours.into_iter().map(HourDto::from).collect(),
        }
    }
}

impl From<HourForecast> for HourDto {
    fn from(hour: HourForecast) -> Self {
        Self {
            at: clock(hour.at),
            temperature: hour.temperature,
            sky: name_of(hour.sky),
            is_day: hour.is_day,
            rain_chance: hour.rain_chance,
            rain: hour.rain,
            wind: hour.wind,
        }
    }
}

fn clock(time: TimeOfDay) -> String {
    format!("{:02}:{:02}", time.hour(), time.minute())
}

fn name_of(sky: Sky) -> &'static str {
    match sky {
        Sky::Clear => "clear",
        Sky::PartlyCloudy => "partly_cloudy",
        Sky::Cloudy => "cloudy",
        Sky::Fog => "fog",
        Sky::Rain => "rain",
        Sky::Snow => "snow",
        Sky::Storm => "storm",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use application::Error;
    use axum::http::StatusCode;
    use domain::{Conditions, Date};
    use serde_json::json;

    #[test]
    fn the_weather_is_shown_as_json() {
        let time = |hour, minute| TimeOfDay::new(hour, minute).unwrap();
        let weather = Weather {
            now: Conditions {
                at: time(9, 5),
                temperature: 7.1,
                feels_like: 2.9,
                humidity: 79.0,
                wind: 18.7,
                gusts: 41.8,
                sky: Sky::PartlyCloudy,
                is_day: true,
            },
            days: vec![DayForecast {
                date: Date::new(2026, 12, 28).unwrap(),
                sky: Sky::Rain,
                lowest: 4.3,
                highest: 9.3,
                rain_chance: Some(60.0),
                rain: 3.3,
                wind: 21.9,
                gusts: 45.4,
                uv: Some(0.7),
                sunrise: time(8, 17),
                sunset: time(15, 58),
                hours: vec![HourForecast {
                    at: time(23, 0),
                    temperature: 4.4,
                    sky: Sky::Snow,
                    is_day: false,
                    rain_chance: None,
                    rain: 1.2,
                    wind: 14.1,
                }],
            }],
        };
        assert_eq!(
            serde_json::to_value(WeatherDto::from(weather)).unwrap(),
            json!({
                "at": "09:05", "temperature": 7.1, "feelsLike": 2.9, "humidity": 79.0,
                "wind": 18.7, "gusts": 41.8, "sky": "partly_cloudy", "isDay": true,
                "days": [{
                    "date": "2026-12-28", "sky": "rain", "lowest": 4.3, "highest": 9.3,
                    "rainChance": 60.0, "rain": 3.3, "wind": 21.9, "gusts": 45.4, "uv": 0.7,
                    "sunrise": "08:17", "sunset": "15:58",
                    "hours": [{
                        "at": "23:00", "temperature": 4.4, "sky": "snow", "isDay": false,
                        "rainChance": null, "rain": 1.2, "wind": 14.1
                    }]
                }]
            })
        );
    }

    #[test]
    fn a_weather_service_that_fails_is_a_bad_gateway() {
        let failed = Error::WeatherFailed("no answer".into());
        assert_eq!(status_of(&failed), StatusCode::BAD_GATEWAY);
    }
}
