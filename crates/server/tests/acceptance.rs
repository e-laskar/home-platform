//! Runs the Gherkin scenarios against the real server, through its public API.
//! "The dashboard" is a client of the live feed, exactly like the web page.

use cucumber::{World as _, given, then, when};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    time::timeout,
};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Debug, Default, cucumber::World)]
struct World {
    address: String,
    feed: Option<WebSocketStream<MaybeTlsStream<TcpStream>>>,
    shown: Value,
    reply: Option<(u16, Value)>,
}

impl World {
    async fn open_dashboard(&mut self) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        self.address = listener.local_addr().unwrap().to_string();
        let app = server::app(Path::new("no-dashboard-files"));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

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

    fn shows(&self, name: &str, value: &str) -> bool {
        let devices = self.shown.as_array().unwrap();
        let device = devices.iter().find(|device| device["name"] == name);
        device.expect("the device is listed")["on"] == json!(value == "on")
    }

    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let response = reqwest::Client::new()
            .post(format!("http://{}{path}", self.address))
            .json(&body)
            .send()
            .await
            .unwrap();
        let status = response.status().as_u16();
        (status, response.json().await.unwrap_or(Value::Null))
    }

    async fn simulate(&self, name: &str, action: Value) {
        let path = format!("/api/simulator/{}", name.to_lowercase());
        assert_eq!(self.post(&path, action).await.0, 204);
    }
}

#[given(expr = "a simulated light {string} that is off")]
#[given(expr = "the dashboard shows {string} as off")]
async fn light_is_off(world: &mut World, name: String) {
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
    let path = format!("/api/devices/{}/commands", name.to_lowercase());
    world.reply = Some(world.post(&path, json!({ "type": "turn_on" })).await);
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
    let feed = world.feed.as_mut().expect("the dashboard is open");
    let update = timeout(Duration::from_millis(200), feed.next()).await;
    assert!(update.is_err(), "unexpected update: {update:?}");
    assert!(world.shows(&name, "off"));
}

#[tokio::main]
async fn main() {
    World::cucumber()
        .fail_on_skipped()
        .run_and_exit(concat!(env!("CARGO_MANIFEST_DIR"), "/../../features"))
        .await;
}
