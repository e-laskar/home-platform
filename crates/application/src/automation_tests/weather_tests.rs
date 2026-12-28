use super::*;
use domain::{Conditions, Sky, Weather};
use ports::{WeatherFailed, WeatherService};

/// Tells a temperature one degree higher each time it is asked.
#[derive(Default)]
struct Warming {
    asked: Mutex<Vec<Place>>,
    down: bool,
}

impl WeatherService for Warming {
    fn weather_at<'a>(&'a self, place: &'a Place) -> BoxFuture<'a, Result<Weather, WeatherFailed>> {
        let mut asked = self.asked.lock().unwrap();
        asked.push(place.clone());
        let now = Conditions {
            at: TimeOfDay::new(12, 0).unwrap(),
            temperature: asked.len() as f64,
            feels_like: 0.0,
            humidity: 80.0,
            wind: 10.0,
            gusts: 20.0,
            sky: Sky::Clear,
            is_day: true,
        };
        let weather = Weather { now, days: vec![] };
        let told = if self.down {
            Err(WeatherFailed("no answer".into()))
        } else {
            Ok(weather)
        };
        Box::pin(std::future::ready(told))
    }
}

struct ClockAt(SystemTime);

impl Clock for ClockAt {
    fn now(&self) -> SystemTime {
        self.0
    }
}

fn temperature(home: &Home) -> Result<f64, Error> {
    run(home.weather()).map(|weather| weather.now.temperature)
}

#[test]
fn the_weather_is_asked_again_only_once_it_is_15_minutes_old_or_the_home_moved() {
    let service = Arc::new(Warming::default());
    let mut home = fixture().home.with_weather(Some(service.clone()));
    home.set_place(paris()).unwrap();
    let mut at = |seconds| home_at(&mut home, seconds);

    assert_eq!(at(3600), Ok(1.0));
    assert_eq!(at(3600 + 899), Ok(1.0));
    assert_eq!(at(3600 + 900), Ok(2.0));
    // The clock was set back.
    assert_eq!(at(0), Ok(3.0));

    let elsewhere = Place {
        location: Location::new(45.0, 5.0).unwrap(),
        ..paris()
    };
    home.set_place(elsewhere.clone()).unwrap();
    assert_eq!(temperature(&home), Ok(4.0));
    assert_eq!(service.asked.lock().unwrap().last(), Some(&elsewhere));
}

fn home_at(home: &mut Home, seconds: u64) -> Result<f64, Error> {
    home.clock = Arc::new(ClockAt(
        SystemTime::UNIX_EPOCH + Duration::from_secs(seconds),
    ));
    temperature(home)
}

#[test]
fn why_the_weather_is_not_known_is_told() {
    let told = |home: &Home| temperature(home).unwrap_err().to_string();
    let home = fixture().home;
    assert_eq!(told(&home), "Set HOME_PLATFORM_WEATHER to know the weather");

    let down = Warming {
        down: true,
        ..Warming::default()
    };
    let home = home.with_weather(Some(Arc::new(down)));
    assert_eq!(told(&home), "Set where the home is to know its weather");

    home.set_place(paris()).unwrap();
    assert_eq!(told(&home), "The weather is not known: no answer");
}
