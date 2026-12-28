use application::{
    Place,
    ports::{BoxFuture, WeatherFailed, WeatherService},
};
use domain::{Conditions, Date, DayForecast, HourForecast, Sky, TimeOfDay, Weather};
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

const NOW: &str = "temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,\
    wind_gusts_10m,weather_code,is_day";
const DAILY: &str = "weather_code,temperature_2m_min,temperature_2m_max,\
    precipitation_probability_max,precipitation_sum,wind_speed_10m_max,wind_gusts_10m_max,\
    uv_index_max,sunrise,sunset";
const HOURLY: &str = "temperature_2m,weather_code,is_day,precipitation_probability,\
    precipitation,wind_speed_10m";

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
            .query("forecast_days", "7")
            .query("current", NOW)
            .query("daily", DAILY)
            .query("hourly", HOURLY);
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
    hourly: Hourly,
}

#[derive(Deserialize)]
struct Current {
    time: String,
    temperature_2m: f64,
    apparent_temperature: f64,
    relative_humidity_2m: f64,
    wind_speed_10m: f64,
    wind_gusts_10m: f64,
    weather_code: u8,
    is_day: u8,
}

/// One value per day in each list.
#[derive(Deserialize)]
struct Daily {
    time: Vec<String>,
    weather_code: Vec<u8>,
    temperature_2m_min: Vec<f64>,
    temperature_2m_max: Vec<f64>,
    precipitation_probability_max: Vec<Option<f64>>,
    precipitation_sum: Vec<f64>,
    wind_speed_10m_max: Vec<f64>,
    wind_gusts_10m_max: Vec<f64>,
    uv_index_max: Vec<Option<f64>>,
    sunrise: Vec<String>,
    sunset: Vec<String>,
}

/// One value per hour in each list, over all the days.
#[derive(Deserialize)]
struct Hourly {
    time: Vec<String>,
    temperature_2m: Vec<f64>,
    weather_code: Vec<u8>,
    is_day: Vec<u8>,
    precipitation_probability: Vec<Option<f64>>,
    precipitation: Vec<f64>,
    wind_speed_10m: Vec<f64>,
}

fn read(told: &str) -> Result<Weather, WeatherFailed> {
    let forecast: Option<Forecast> = serde_json::from_str(told).ok();
    let weather = forecast.and_then(|forecast| {
        Some(Weather {
            now: now(&forecast.current)?,
            days: (0..forecast.daily.time.len())
                .map(|index| day(&forecast.daily, &forecast.hourly, index))
                .collect::<Option<_>>()?,
        })
    });
    weather.ok_or_else(|| WeatherFailed("the service told something else".into()))
}

fn now(current: &Current) -> Option<Conditions> {
    Some(Conditions {
        at: time_in(&current.time)?,
        temperature: current.temperature_2m,
        feels_like: current.apparent_temperature,
        humidity: current.relative_humidity_2m,
        wind: current.wind_speed_10m,
        gusts: current.wind_gusts_10m,
        sky: sky_of(current.weather_code),
        is_day: current.is_day == 1,
    })
}

fn day(daily: &Daily, hourly: &Hourly, index: usize) -> Option<DayForecast> {
    let date = daily.time.get(index)?;
    let hours = hourly.time.iter().enumerate();
    let hours = hours.filter(|(_, time)| time.starts_with(date.as_str()));
    Some(DayForecast {
        date: Date::parse(date).ok()?,
        sky: sky_of(*daily.weather_code.get(index)?),
        lowest: *daily.temperature_2m_min.get(index)?,
        highest: *daily.temperature_2m_max.get(index)?,
        rain_chance: *daily.precipitation_probability_max.get(index)?,
        rain: *daily.precipitation_sum.get(index)?,
        wind: *daily.wind_speed_10m_max.get(index)?,
        gusts: *daily.wind_gusts_10m_max.get(index)?,
        uv: *daily.uv_index_max.get(index)?,
        sunrise: time_in(daily.sunrise.get(index)?)?,
        sunset: time_in(daily.sunset.get(index)?)?,
        hours: hours
            .map(|(index, _)| hour(hourly, index))
            .collect::<Option<_>>()?,
    })
}

fn hour(hourly: &Hourly, index: usize) -> Option<HourForecast> {
    Some(HourForecast {
        at: time_in(hourly.time.get(index)?)?,
        temperature: *hourly.temperature_2m.get(index)?,
        sky: sky_of(*hourly.weather_code.get(index)?),
        is_day: *hourly.is_day.get(index)? == 1,
        rain_chance: *hourly.precipitation_probability.get(index)?,
        rain: *hourly.precipitation.get(index)?,
        wind: *hourly.wind_speed_10m.get(index)?,
    })
}

/// The time in a local moment written as YYYY-MM-DDTHH:MM.
fn time_in(moment: &str) -> Option<TimeOfDay> {
    let (_, time) = moment.split_once('T')?;
    let (hour, minute) = time.split_once(':')?;
    TimeOfDay::new(hour.parse().ok()?, minute.parse().ok()?).ok()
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
                "time": "2026-12-28T22:15", "temperature_2m": 7.1, "apparent_temperature": 2.9,
                "relative_humidity_2m": 79, "weather_code": 3, "wind_speed_10m": 18.7,
                "wind_gusts_10m": 41.8, "is_day": 0
            },
            "daily": {
                "time": ["2026-12-28", "2026-12-29"], "weather_code": [80, 0],
                "temperature_2m_max": [9.3, 7.7], "temperature_2m_min": [4.3, -6.4],
                "precipitation_probability_max": [100, null], "precipitation_sum": [3.3, 0],
                "wind_speed_10m_max": [21.9, 21.6], "wind_gusts_10m_max": [45.4, 45.3],
                "uv_index_max": [0.7, null],
                "sunrise": ["2026-12-28T08:17", "2026-12-29T08:18"],
                "sunset": ["2026-12-28T15:58", "2026-12-29T15:59"]
            },
            "hourly": {
                "time": ["2026-12-28T11:00", "2026-12-28T23:00", "2026-12-29T00:00"],
                "temperature_2m": [8.5, 4.4, -1.5], "weather_code": [2, 61, 71],
                "is_day": [1, 0, 0], "precipitation_probability": [5, 80, null],
                "precipitation": [0, 1.2, 0.4], "wind_speed_10m": [13.5, 14.1, 9]
            }
        })
    }

    fn time(hour: u8, minute: u8) -> TimeOfDay {
        TimeOfDay::new(hour, minute).unwrap()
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
                at: time(22, 15),
                temperature: 7.1,
                feels_like: 2.9,
                humidity: 79.0,
                wind: 18.7,
                gusts: 41.8,
                sky: Sky::Cloudy,
                is_day: false,
            },
            days: vec![
                DayForecast {
                    date: Date::new(2026, 12, 28).unwrap(),
                    sky: Sky::Rain,
                    lowest: 4.3,
                    highest: 9.3,
                    rain_chance: Some(100.0),
                    rain: 3.3,
                    wind: 21.9,
                    gusts: 45.4,
                    uv: Some(0.7),
                    sunrise: time(8, 17),
                    sunset: time(15, 58),
                    hours: vec![
                        HourForecast {
                            at: time(11, 0),
                            temperature: 8.5,
                            sky: Sky::PartlyCloudy,
                            is_day: true,
                            rain_chance: Some(5.0),
                            rain: 0.0,
                            wind: 13.5,
                        },
                        HourForecast {
                            at: time(23, 0),
                            temperature: 4.4,
                            sky: Sky::Rain,
                            is_day: false,
                            rain_chance: Some(80.0),
                            rain: 1.2,
                            wind: 14.1,
                        },
                    ],
                },
                DayForecast {
                    date: Date::new(2026, 12, 29).unwrap(),
                    sky: Sky::Clear,
                    lowest: -6.4,
                    highest: 7.7,
                    rain_chance: None,
                    rain: 0.0,
                    wind: 21.6,
                    gusts: 45.3,
                    uv: None,
                    sunrise: time(8, 18),
                    sunset: time(15, 59),
                    hours: vec![HourForecast {
                        at: time(0, 0),
                        temperature: -1.5,
                        sky: Sky::Snow,
                        is_day: false,
                        rain_chance: None,
                        rain: 0.4,
                        wind: 9.0,
                    }],
                },
            ],
        };
        assert_eq!(weather, expected);
        let expected = [
            ("latitude", "52.52"),
            ("longitude", "-13.38"),
            ("timezone", "Europe/Berlin"),
            ("forecast_days", "7"),
            ("current", NOW),
            ("daily", DAILY),
            ("hourly", HOURLY),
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
        let mut an_hour_short = told();
        an_hour_short["hourly"]["temperature_2m"] = json!([8.5]);
        let mut at_no_time = told();
        at_no_time["current"]["time"] = json!("2026-12-28");
        for told in [
            "<html>".to_owned(),
            a_day_short.to_string(),
            an_hour_short.to_string(),
            at_no_time.to_string(),
        ] {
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
