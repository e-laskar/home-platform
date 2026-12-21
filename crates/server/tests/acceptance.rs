//! Runs the Gherkin scenarios against the real server, through its public API.
//! "The dashboard" is a client of the live feed, exactly like the web page.

use cucumber::{World as _, given, then, when};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
use tempfile::TempDir;
use tokio::{
    net::{TcpListener, TcpStream},
    task::JoinHandle,
    time::timeout,
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{self, client::IntoClientRequest},
};

const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Debug, Default, cucumber::World)]
struct World {
    address: String,
    feed: Option<WebSocketStream<MaybeTlsStream<TcpStream>>>,
    shown: Value,
    reply: Option<(u16, Value)>,
    website_status: Option<u16>,
    server: Option<JoinHandle<()>>,
    storage: Option<TempDir>,
}

impl World {
    async fn start_server(&mut self) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        self.address = listener.local_addr().unwrap().to_string();
        let storage = self.storage.get_or_insert_with(|| TempDir::new().unwrap());
        let database = storage.path().join("home.db");
        let app = server::app(Path::new("no-dashboard-files"), &database).unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        self.server = Some(server);
    }

    async fn restart_server(&mut self) {
        self.feed = None;
        if let Some(server) = self.server.take() {
            server.abort();
            let _ = server.await;
        }
        self.start_server().await;
    }

    async fn open_dashboard(&mut self) {
        let (feed, _) = connect_async(format!("ws://{}/api/live", self.address))
            .await
            .unwrap();
        self.feed = Some(feed);
        self.next_update().await;
    }

    async fn next_update(&mut self) {
        let feed = self.feed.as_mut().expect("the dashboard is open");
        let message = timeout(PATIENCE, feed.next())
            .await
            .expect("the dashboard was not updated in time")
            .expect("the live feed closed")
            .unwrap();
        self.shown = serde_json::from_str(message.to_text().unwrap()).unwrap();
    }

    fn listed(&self, name: &str) -> Option<&Value> {
        let devices = self.shown.as_array().unwrap();
        devices.iter().find(|device| device["name"] == name)
    }

    fn device(&self, name: &str) -> &Value {
        self.listed(name).expect("the device is listed")
    }

    async fn rename(&mut self, name: &str, new_name: &str) {
        let path = format!("/api/devices/{}/name", id(name));
        let body = json!({ "name": new_name });
        self.reply = Some(self.send(reqwest::Method::PUT, &path, body).await);
    }

    fn shows(&self, name: &str, value: &str) -> bool {
        self.device(name)["on"] == json!(value == "on")
    }

    fn last_press(&self, name: &str) -> Value {
        let device = self.device(name);
        assert_eq!(device["kind"], "button");
        device["lastPress"].clone()
    }

    fn shows_on_at(&self, name: &str, percent: i64) -> bool {
        self.shows(name, "on") && self.device(name)["brightness"] == json!(percent)
    }

    async fn expect_no_update(&mut self) {
        let feed = self.feed.as_mut().expect("the dashboard is open");
        let update = timeout(Duration::from_millis(200), feed.next()).await;
        assert!(update.is_err(), "unexpected update: {update:?}");
    }

    async fn command(&mut self, name: &str, command: Value) {
        let path = format!("/api/devices/{}/commands", id(name));
        self.reply = Some(self.post(&path, command).await);
    }

    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        self.send(reqwest::Method::POST, path, body).await
    }

    async fn send(&self, method: reqwest::Method, path: &str, body: Value) -> (u16, Value) {
        let response = reqwest::Client::new()
            .request(method, format!("http://{}{path}", self.address))
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = response.status().as_u16();
        (status, response.json().await.unwrap_or(Value::Null))
    }

    fn as_seen_from(&self, website: &str) -> (String, String) {
        let port = self.address.rsplit_once(':').unwrap().1;
        let host = format!("{website}:{port}");
        let origin = format!("http://{host}");
        (host, origin)
    }

    async fn simulate(&self, name: &str, action: Value) {
        let path = format!("/api/simulator/{}", id(name));
        assert_eq!(self.post(&path, action).await.0, 204);
    }
}

fn id(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

#[given(expr = "a simulated light {string} that is off")]
#[given(expr = "the dashboard shows {string} as off")]
async fn light_is_off(world: &mut World, name: String) {
    world.start_server().await;
    world.open_dashboard().await;
    assert!(world.shows(&name, "off"));
}

#[given(expr = "a simulated light {string} that is off and unreachable")]
async fn light_is_unreachable(world: &mut World, name: String) {
    light_is_off(world, name.clone()).await;
    let action = json!({ "type": "set_reachable", "reachable": false });
    world.simulate(&name, action).await;
}

#[when(expr = "I turn on {string}")]
async fn turn_on(world: &mut World, name: String) {
    world.command(&name, json!({ "type": "turn_on" })).await;
}

#[when(expr = "{string} is switched on at the wall")]
async fn switched_on_at_the_wall(world: &mut World, name: String) {
    let action = json!({ "type": "switch_at_wall", "on": true });
    world.simulate(&name, action).await;
}

#[then(expr = "the dashboard shows {string} as on")]
#[then(expr = "the dashboard shows {string} as on without a refresh")]
async fn shown_as_on(world: &mut World, name: String) {
    while !world.shows(&name, "on") {
        world.next_update().await;
    }
}

#[then(expr = "I am told {string} did not respond")]
async fn told_no_response(world: &mut World, name: String) {
    let expected = json!({ "message": format!("{name} did not respond") });
    assert_eq!(world.reply, Some((504, expected)));
}

#[then(expr = "the dashboard still shows {string} as off")]
async fn still_shown_as_off(world: &mut World, name: String) {
    world.expect_no_update().await;
    assert!(world.shows(&name, "off"));
}

#[given(expr = "a simulated dimmable light {string} that is on at {int}%")]
async fn dimmable_light_is_on(world: &mut World, name: String, percent: i64) {
    light_is_off(world, name.clone()).await;
    switched_on_at_the_wall(world, name.clone()).await;
    shown_as_on_at(world, name, percent).await;
}

#[given(expr = "a simulated light {string} that only turns on and off")]
async fn light_only_turns_on_and_off(world: &mut World, _name: String) {
    world.start_server().await;
}

#[when("I open the dashboard")]
async fn open_the_dashboard(world: &mut World) {
    world.open_dashboard().await;
}

#[when(expr = "I set the brightness of {string} to {int}%")]
async fn set_brightness(world: &mut World, name: String, percent: i64) {
    let command = json!({ "type": "set_brightness", "percent": percent });
    world.command(&name, command).await;
}

#[then(expr = "the dashboard shows {string} as on at {int}%")]
async fn shown_as_on_at(world: &mut World, name: String, percent: i64) {
    while !world.shows_on_at(&name, percent) {
        world.next_update().await;
    }
}

#[then(expr = "the dashboard still shows {string} as on at {int}%")]
async fn still_shown_as_on_at(world: &mut World, name: String, percent: i64) {
    world.expect_no_update().await;
    assert!(world.shows_on_at(&name, percent));
}

#[then("I am told brightness must be between 1% and 100%")]
async fn told_the_brightness_range(world: &mut World) {
    let expected = json!({ "message": "Brightness must be between 1% and 100%" });
    assert_eq!(world.reply, Some((422, expected)));
}

#[then(expr = "the dashboard offers no brightness control for {string}")]
async fn no_brightness_control(world: &mut World, name: String) {
    assert_eq!(world.device(&name).get("brightness"), Some(&Value::Null));
}

#[when(expr = "a website on {string} asks to turn on {string}")]
async fn website_turns_on(world: &mut World, website: String, name: String) {
    let (host, origin) = world.as_seen_from(&website);
    let path = format!("/api/devices/{}/commands", id(&name));
    let response = reqwest::Client::new()
        .post(format!("http://{}{path}", world.address))
        .header("host", host)
        .header("origin", origin)
        .json(&json!({ "type": "turn_on" }))
        .send()
        .await
        .unwrap();
    world.website_status = Some(response.status().as_u16());
}

#[when(expr = "a website on {string} opens the live feed")]
async fn website_opens_the_live_feed(world: &mut World, website: String) {
    let (host, origin) = world.as_seen_from(&website);
    let url = format!("ws://{}/api/live", world.address);
    let mut request = url.into_client_request().unwrap();
    request.headers_mut().insert("host", host.parse().unwrap());
    request
        .headers_mut()
        .insert("origin", origin.parse().unwrap());
    world.website_status = Some(match connect_async(request).await {
        Ok((_, response)) => response.status().as_u16(),
        Err(tungstenite::Error::Http(response)) => response.status().as_u16(),
        Err(error) => panic!("the live feed could not be reached: {error}"),
    });
}

#[then("the website is refused")]
async fn website_is_refused(world: &mut World) {
    assert_eq!(world.website_status, Some(403));
}

#[given(expr = "{string} was dimmed to {int}%")]
async fn was_dimmed(world: &mut World, name: String, percent: i64) {
    world.start_server().await;
    world.open_dashboard().await;
    set_brightness(world, name.clone(), percent).await;
    shown_as_on_at(world, name, percent).await;
}

#[when("the server restarts")]
async fn server_restarts(world: &mut World) {
    world.restart_server().await;
    world.open_dashboard().await;
}

#[when(expr = "I rename {string} to {string}")]
async fn rename(world: &mut World, name: String, new_name: String) {
    world.rename(&name, &new_name).await;
}

#[then(expr = "the dashboard shows {string} as off")]
#[then(expr = "the dashboard shows {string} as off without a refresh")]
async fn shown_as_off(world: &mut World, name: String) {
    while world.listed(&name).is_none() {
        world.next_update().await;
    }
    assert!(world.shows(&name, "off"));
}

#[then(expr = "the dashboard no longer lists {string}")]
async fn no_longer_listed(world: &mut World, name: String) {
    assert_eq!(world.listed(&name), None);
}

#[given(expr = "{string} was renamed to {string}")]
async fn was_renamed(world: &mut World, name: String, new_name: String) {
    light_is_off(world, name.clone()).await;
    rename(world, name, new_name.clone()).await;
    shown_as_off(world, new_name).await;
}

#[then("I am told a name must have between 1 and 40 characters")]
async fn told_the_name_length(world: &mut World) {
    let expected = json!({ "message": "A name must have between 1 and 40 characters" });
    assert_eq!(world.reply, Some((422, expected)));
}

#[given(expr = "the dashboard shows {string} as never pressed")]
async fn button_never_pressed(world: &mut World, name: String) {
    world.start_server().await;
    world.open_dashboard().await;
    assert_eq!(world.last_press(&name), Value::Null);
}

#[when(expr = "{string} gets a {word} press")]
async fn gets_a_press(world: &mut World, name: String, press: String) {
    let action = json!({ "type": "press", "press": press });
    world.simulate(&name, action).await;
}

#[then(expr = "the dashboard shows the last press of {string} as {word}")]
#[then(expr = "the dashboard shows the last press of {string} as {word} without a refresh")]
async fn shown_last_pressed(world: &mut World, name: String, press: String) {
    while world.last_press(&name)["press"] != press {
        world.next_update().await;
    }
}

#[given(expr = "{string} got a {word} press")]
async fn got_a_press(world: &mut World, name: String, press: String) {
    button_never_pressed(world, name.clone()).await;
    gets_a_press(world, name.clone(), press.clone()).await;
    shown_last_pressed(world, name, press).await;
}

#[then(expr = "the dashboard shows a new {word} press of {string}")]
async fn shown_a_new_press(world: &mut World, press: String, name: String) {
    world.next_update().await;
    assert_eq!(world.last_press(&name)["press"], press);
}

#[then(expr = "I am told {string} does not support this command")]
async fn told_not_supported(world: &mut World, name: String) {
    let expected = json!({ "message": format!("{name} does not support this command") });
    assert_eq!(world.reply, Some((422, expected)));
}

#[then(expr = "the dashboard shows {string} as never pressed without a refresh")]
async fn shown_never_pressed(world: &mut World, name: String) {
    while world.listed(&name).is_none() {
        world.next_update().await;
    }
    assert_eq!(world.last_press(&name), Value::Null);
}

#[tokio::main]
async fn main() {
    World::cucumber()
        .fail_on_skipped()
        .run_and_exit(concat!(env!("CARGO_MANIFEST_DIR"), "/../../features"))
        .await;
}
