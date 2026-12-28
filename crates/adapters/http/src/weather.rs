use crate::{
    Api,
    devices::{failure, status_of},
};
use axum::{
    Json,
    extract::State,
    response::{IntoResponse, Response},
};
use domain::{Conditions, DayForecast, Sky, Weather};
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
    temperature: f64,
    feels_like: f64,
    humidity: f64,
    wind: f64,
    sky: &'static str,
    is_day: bool,
    days: Vec<DayDto>,
}

#[derive(Serialize)]
struct DayDto {
    date: String,
    sky: &'static str,
    lowest: f64,
    highest: f64,
    rain: Option<f64>,
}

impl From<Weather> for WeatherDto {
    fn from(Weather { now, days }: Weather) -> Self {
        let Conditions {
            temperature,
            feels_like,
            humidity,
            wind,
            sky,
            is_day,
        } = now;
        Self {
            temperature,
            feels_like,
            humidity,
            wind,
            sky: name_of(sky),
            is_day,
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
            rain: day.rain,
        }
    }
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
    use domain::Date;
    use serde_json::json;

    #[test]
    fn the_weather_is_shown_as_json() {
        let weather = Weather {
            now: Conditions {
                temperature: 7.1,
                feels_like: 2.9,
                humidity: 79.0,
                wind: 18.7,
                sky: Sky::PartlyCloudy,
                is_day: true,
            },
            days: vec![DayForecast {
                date: Date::new(2026, 12, 28).unwrap(),
                sky: Sky::Rain,
                lowest: 4.3,
                highest: 9.3,
                rain: Some(60.0),
            }],
        };
        assert_eq!(
            serde_json::to_value(WeatherDto::from(weather)).unwrap(),
            json!({
                "temperature": 7.1, "feelsLike": 2.9, "humidity": 79.0, "wind": 18.7,
                "sky": "partly_cloudy", "isDay": true,
                "days": [{
                    "date": "2026-12-28", "sky": "rain", "lowest": 4.3, "highest": 9.3, "rain": 60.0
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
