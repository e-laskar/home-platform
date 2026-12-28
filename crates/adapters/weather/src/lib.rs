use application::{
    Place,
    ports::{BoxFuture, WeatherFailed, WeatherService},
};
use domain::{Conditions, Date, DayForecast, Sky, Weather};
use serde::Deserialize;
use std::{fmt, time::Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidAddress;

impl fmt::Display for InvalidAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("it must be a server, such as https://api.open-meteo.com")
    }
}

impl std::error::Error for InvalidAddress {}

pub struct OpenMeteo {
    agent: ureq::Agent,
    forecast: String,
}

const NOW: &str =
    "temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day";
const DAILY: &str =
    "weather_code,temperature_2m_min,temperature_2m_max,precipitation_probability_max";

impl OpenMeteo {
    pub fn at(address: &str) -> Result<Self, InvalidAddress> {
        let server = address.trim_end_matches('/');
        let host = server
            .strip_prefix("https://")
            .or_else(|| server.strip_prefix("http://"));
        if host.is_none_or(str::is_empty) {
            return Err(InvalidAddress);
        }
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .build();
        Ok(Self {
            agent: config.into(),
            forecast: format!("{server}/v1/forecast"),
        })
    }
}

impl WeatherService for OpenMeteo {
    fn weather_at<'a>(&'a self, place: &'a Place) -> BoxFuture<'a, Result<Weather, WeatherFailed>> {
        // Two decimals are about a kilometer: enough for the weather, without telling the address.
        let request = self
            .agent
            .get(&self.forecast)
            .query("latitude", format!("{:.2}", place.location.latitude()))
            .query("longitude", format!("{:.2}", place.location.longitude()))
            .query("timezone", &place.time_zone)
            .query("forecast_days", "5")
            .query("current", NOW)
            .query("daily", DAILY);
        Box::pin(async move {
            let asked =
                tokio::task::spawn_blocking(move || request.call()?.body_mut().read_to_string());
            match asked.await {
                Ok(Ok(told)) => read(&told),
                Ok(Err(error)) => Err(WeatherFailed(error.to_string())),
                Err(error) => Err(WeatherFailed(error.to_string())),
            }
        })
    }
}

#[derive(Deserialize)]
struct Forecast {
    current: Current,
    daily: Daily,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f64,
    apparent_temperature: f64,
    relative_humidity_2m: f64,
    wind_speed_10m: f64,
    weather_code: u8,
    is_day: u8,
}

#[derive(Deserialize)]
struct Daily {
    time: Vec<String>,
    weather_code: Vec<u8>,
    temperature_2m_min: Vec<f64>,
    temperature_2m_max: Vec<f64>,
    precipitation_probability_max: Vec<Option<f64>>,
}

fn read(told: &str) -> Result<Weather, WeatherFailed> {
    let not_understood = || WeatherFailed("the service told something else".into());
    let Forecast { current, daily } = serde_json::from_str(told).map_err(|_| not_understood())?;
    let days = daily.time.iter().enumerate().map(|(index, date)| {
        Some(DayForecast {
            date: Date::parse(date).ok()?,
            sky: sky_of(*daily.weather_code.get(index)?),
            lowest: *daily.temperature_2m_min.get(index)?,
            highest: *daily.temperature_2m_max.get(index)?,
            rain: *daily.precipitation_probability_max.get(index)?,
        })
    });
    Ok(Weather {
        now: Conditions {
            temperature: current.temperature_2m,
            feels_like: current.apparent_temperature,
            humidity: current.relative_humidity_2m,
            wind: current.wind_speed_10m,
            sky: sky_of(current.weather_code),
            is_day: current.is_day == 1,
        },
        days: days.collect::<Option<_>>().ok_or_else(not_understood)?,
    })
}

/// The codes of the World Meteorological Organization that Open-Meteo uses.
fn sky_of(code: u8) -> Sky {
    match code {
        0 => Sky::Clear,
        1 | 2 => Sky::PartlyCloudy,
        45 | 48 => Sky::Fog,
        51..=67 | 80..=82 => Sky::Rain,
        71..=77 | 85 | 86 => Sky::Snow,
        95..=99 => Sky::Storm,
        _ => Sky::Cloudy,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, extract::Query, http::StatusCode, routing::get};
    use domain::Location;
    use serde_json::{Value, json};
    use std::collections::BTreeMap;
    use tokio::{net::TcpListener, sync::mpsc};

    fn told() -> Value {
        json!({
            "current": {
                "temperature_2m": 7.1, "apparent_temperature": 2.9, "relative_humidity_2m": 79,
                "weather_code": 3, "wind_speed_10m": 18.7, "is_day": 0
            },
            "daily": {
                "time": ["2026-12-28", "2026-12-29"], "weather_code": [80, 0],
                "temperature_2m_max": [9.3, 7.7], "temperature_2m_min": [4.3, -6.4],
                "precipitation_probability_max": [100, null]
            }
        })
    }

    type Asked = mpsc::UnboundedReceiver<BTreeMap<String, String>>;

    async fn service_telling(status: StatusCode, told: String) -> (OpenMeteo, Asked) {
        let (asked, receiver) = mpsc::unbounded_channel();
        let tell = move |Query(query): Query<BTreeMap<String, String>>| async move {
            asked.send(query).unwrap();
            (status, told)
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        let router = Router::new().route("/v1/forecast", get(tell));
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (OpenMeteo::at(&address).unwrap(), receiver)
    }

    fn home() -> Place {
        Place {
            location: Location::new(52.5163, -13.3777).unwrap(),
            time_zone: "Europe/Berlin".into(),
        }
    }

    #[tokio::test]
    async fn the_weather_is_asked_for_about_a_kilometer_around_the_home() {
        let (service, mut asked) = service_telling(StatusCode::OK, told().to_string()).await;

        let weather = service.weather_at(&home()).await.unwrap();

        let expected = Weather {
            now: Conditions {
                temperature: 7.1,
                feels_like: 2.9,
                humidity: 79.0,
                wind: 18.7,
                sky: Sky::Cloudy,
                is_day: false,
            },
            days: vec![
                DayForecast {
                    date: Date::new(2026, 12, 28).unwrap(),
                    sky: Sky::Rain,
                    lowest: 4.3,
                    highest: 9.3,
                    rain: Some(100.0),
                },
                DayForecast {
                    date: Date::new(2026, 12, 29).unwrap(),
                    sky: Sky::Clear,
                    lowest: -6.4,
                    highest: 7.7,
                    rain: None,
                },
            ],
        };
        assert_eq!(weather, expected);
        let expected = [
            ("latitude", "52.52"),
            ("longitude", "-13.38"),
            ("timezone", "Europe/Berlin"),
            ("forecast_days", "5"),
            ("current", NOW),
            ("daily", DAILY),
        ];
        let expected = expected.map(|(name, value)| (name.to_owned(), value.to_owned()));
        assert_eq!(asked.recv().await, Some(expected.into()));
    }

    #[tokio::test]
    async fn a_service_that_fails_or_tells_something_else_is_reported() {
        let (service, _asked) =
            service_telling(StatusCode::SERVICE_UNAVAILABLE, String::new()).await;
        let Err(WeatherFailed(reason)) = service.weather_at(&home()).await else {
            panic!("the service is down");
        };
        assert!(reason.contains("503"), "{reason}");

        let mut a_day_short = told();
        a_day_short["daily"]["weather_code"] = json!([80]);
        for told in ["<html>".to_owned(), a_day_short.to_string()] {
            let expected = Err(WeatherFailed("the service told something else".into()));
            assert_eq!(read(&told), expected);
        }
    }

    #[test]
    fn it_is_day_when_the_service_says_so() {
        let mut by_day = told();
        by_day["current"]["is_day"] = json!(1);
        assert!(read(&by_day.to_string()).unwrap().now.is_day);
    }

    #[test]
    fn the_sky_is_read_from_its_code() {
        for (codes, sky) in [
            (&[0][..], Sky::Clear),
            (&[1, 2], Sky::PartlyCloudy),
            (&[3, 42], Sky::Cloudy),
            (&[45, 48], Sky::Fog),
            (&[51, 57, 61, 67, 80, 82], Sky::Rain),
            (&[71, 77, 85, 86], Sky::Snow),
            (&[95, 99], Sky::Storm),
        ] {
            for code in codes {
                assert_eq!(sky_of(*code), sky, "{code}");
            }
        }
    }

    #[test]
    fn an_address_is_a_server() {
        for address in ["https://api.open-meteo.com", "http://weather:8080/"] {
            assert!(OpenMeteo::at(address).is_ok(), "{address}");
        }
        for address in ["", "api.open-meteo.com", "https://", "ftp://weather"] {
            assert_eq!(
                OpenMeteo::at(address).err(),
                Some(InvalidAddress),
                "{address}"
            );
        }
        assert_eq!(
            InvalidAddress.to_string(),
            "it must be a server, such as https://api.open-meteo.com"
        );
    }
}
