//! Runs the Gherkin scenarios against the real server, through its public API.
//! "The dashboard" is a client of the live feed, exactly like the web page.

#[path = "acceptance/zigbee.rs"]
mod zigbee;

use cucumber::{World as _, given, then, when};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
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
    automation: Option<u64>,
    automation_sentence: String,
    with_porch: bool,
    zigbee: Option<zigbee::FakeZigbee2Mqtt>,
    own_names: Vec<String>,
    session: Option<String>,
    other_session: Option<String>,
    access_by_hand: bool,
    service: Option<std::net::TcpListener>,
    porch_connects: Vec<u16>,
    minutes_gone: i64,
    phones: Option<Phones>,
    weather_service: Option<String>,
    /// The folder of the backups, on the "USB drive", and where it is moved when unplugged.
    drive: Option<TempDir>,
    backup_folders: Vec<PathBuf>,
    downloaded: Option<Vec<u8>>,
    /// The folder of the backup file that is restored.
    backup_file: Option<TempDir>,
    restored: Option<Result<(), String>>,
}

#[derive(Debug, Clone)]
struct Phones {
    address: String,
    received: Arc<Mutex<Vec<Value>>>,
}

fn install(folder: &Path, name: &str, program: &Path) {
    fs::create_dir_all(folder).unwrap();
    let installed = folder.join(name);
    if !installed.exists() {
        std::os::unix::fs::symlink(program, installed).unwrap();
    }
}

impl World {
    async fn start_server(&mut self) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        self.address = listener.local_addr().unwrap().to_string();
        let storage = self.storage.get_or_insert_with(|| TempDir::new().unwrap());
        let integrations = storage.path().join("integrations");
        install(
            &integrations,
            "simulated",
            Path::new(env!("CARGO_BIN_EXE_simulated")),
        );
        if self.with_porch {
            let porch = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../testing/integrations/porch"
            );
            install(&integrations, "porch", Path::new(porch));
            let permissions = json!({ "connect": self.porch_connects });
            fs::write(
                integrations.join("porch.permissions.json"),
                permissions.to_string(),
            )
            .unwrap();
        }
        if let Some(zigbee) = &self.zigbee {
            let script = integrations.join("zigbee");
            let program = env!("CARGO_BIN_EXE_zigbee");
            let port = zigbee.port;
            fs::write(
                &script,
                format!("#!/bin/sh\nHOME_PLATFORM_MQTT=mqtt://127.0.0.1:{port} exec {program}\n"),
            )
            .unwrap();
            fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755))
                .unwrap();
            let permissions = json!({ "connect": [port], "read": [program] });
            fs::write(
                integrations.join("zigbee.permissions.json"),
                permissions.to_string(),
            )
            .unwrap();
        }
        let settings = self.settings(integrations);
        let app = server::app(&settings).unwrap().router;
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        self.server = Some(server);
        if self.access_by_hand {
            return;
        }
        if self.session.is_none() {
            self.session = self
                .enter("/api/access/setup", "the household password")
                .await;
            self.reply = None;
        }
        self.wait_for_the_simulated_devices().await;
    }

    fn settings(&self, integrations: PathBuf) -> server::Settings {
        let storage = self.storage.as_ref().expect("a folder for the home");
        let alerts = self.phones.as_ref().map(|phones| phones.address.as_str());
        server::Settings {
            alerts: server::alerts_from(alerts, None).unwrap(),
            weather: server::weather_from(self.weather_service.as_deref()).unwrap(),
            dashboard: PathBuf::from("no-dashboard-files"),
            database: storage.path().join("home.db"),
            integrations,
            retention: domain::Retention::DEFAULT,
            backups: self.drive.as_ref().map(|drive| drive.path().join("home")),
            backup_folders: self.backup_folders.clone(),
            own_names: self.own_names.clone(),
            behind_https: false,
            launch: adapter_integrations::Launch::Sandboxed {
                launcher: PathBuf::from(env!("CARGO_BIN_EXE_server")),
            },
        }
    }

    /// Restores a backup into the home, stopped, as `server restore` does, then starts it.
    async fn restore(&mut self, archive: &[u8]) -> Result<(), String> {
        self.stop_server().await;
        let folder = TempDir::new().unwrap();
        let file = folder.path().join("home-2026-12-21.tar.gz");
        fs::write(&file, archive).unwrap();
        self.backup_file = Some(folder);
        let settings = self.settings(PathBuf::from("no-integrations"));
        let restored = server::restore(&settings, &file)
            .map(|_| ())
            .map_err(|refused| refused.to_string());
        let by_hand = std::mem::replace(&mut self.access_by_hand, true);
        self.start_server().await;
        self.access_by_hand = by_hand;
        if !self.sees_the_home(self.session.as_deref()).await {
            // The backup is of another home: its own password, or none yet.
            self.session = self
                .enter("/api/access/login", "the household password")
                .await;
            if self.session.is_none() {
                self.session = self
                    .enter("/api/access/setup", "the household password")
                    .await;
            }
            self.reply = None;
        }
        self.wait_for_the_simulated_devices().await;
        self.open_dashboard().await;
        restored
    }

    async fn wait_for_the_simulated_devices(&self) {
        let announced = async {
            loop {
                let (_, devices) = self
                    .send(reqwest::Method::GET, "/api/devices", Value::Null)
                    .await;
                let ids: Vec<_> = devices
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|device| &device["id"])
                    .collect();
                if ids.contains(&&json!("hall-button")) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        timeout(Duration::from_secs(10), announced)
            .await
            .expect("the simulated integration announces its devices");
    }

    async fn stop_server(&mut self) {
        self.feed = None;
        if let Some(server) = self.server.take() {
            server.abort();
            let _ = server.await;
        }
    }

    async fn restart_server(&mut self) {
        self.stop_server().await;
        self.start_server().await;
    }

    async fn open_dashboard(&mut self) {
        let mut request = format!("ws://{}/api/live", self.address)
            .into_client_request()
            .unwrap();
        if let Some(session) = &self.session {
            request
                .headers_mut()
                .insert("cookie", session.parse().unwrap());
        }
        let (feed, _) = connect_async(request).await.unwrap();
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
        let devices = self.shown["devices"].as_array().unwrap();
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

    async fn put_in_room(&mut self, name: &str, room: Option<&str>) {
        let path = format!("/api/devices/{}/room", id(name));
        let body = json!({ "room": room });
        self.reply = Some(self.send(reqwest::Method::PUT, &path, body).await);
    }

    async fn sees_in_room(&mut self, name: &str, room: Option<&str>) {
        while self
            .listed(name)
            .is_none_or(|device| device["room"].as_str() != room)
        {
            self.next_update().await;
        }
    }

    fn shows(&self, name: &str, value: &str) -> bool {
        self.device(name)["on"] == json!(value == "on")
    }

    fn automations_shown(&self) -> Vec<(String, String)> {
        let automations = self.shown["automations"]
            .as_array()
            .expect("automations are shown");
        let named = |automation: &Value| {
            let name = automation["name"]
                .as_str()
                .expect("an automation has a name");
            (name.to_owned(), self.describe(automation))
        };
        automations.iter().map(named).collect()
    }

    fn sentences_shown(&self) -> Vec<String> {
        let shown = self.automations_shown().into_iter();
        shown.map(|(_, sentence)| sentence).collect()
    }

    fn describe(&self, automation: &Value) -> String {
        let name_of = |id: &Value| {
            let devices = self.shown["devices"].as_array().unwrap();
            let device = devices.iter().find(|device| &device["id"] == id).unwrap();
            device["name"].as_str().unwrap().to_owned()
        };
        let action = &automation["action"];
        let lights: Vec<_> = action["devices"]
            .as_array()
            .unwrap()
            .iter()
            .map(name_of)
            .collect();
        let light = lights.join(" and ");
        let command = &action["command"];
        let mut steps = vec![];
        if !lights.is_empty() {
            steps.push(spoken(command, &light));
        }
        if let Some(scene) = action["scene"].as_u64() {
            let scenes = self.shown["scenes"].as_array().unwrap();
            let applied = scenes.iter().find(|shown| shown["id"] == scene).unwrap();
            steps.push(format!("apply {}", applied["name"].as_str().unwrap()));
        }
        if let Some(alert) = action["alert"].as_str() {
            steps.push(format!("send '{alert}'"));
        }
        let then = steps.join(" and ");
        let when_one = |trigger: &Value| match trigger["type"].as_str().unwrap() {
            "press" => {
                let button = name_of(&trigger["device"]);
                let press = trigger["press"].as_str().unwrap();
                let of = match trigger["button"].as_str() {
                    Some(which) => format!("{which} of "),
                    None => String::new(),
                };
                format!("when {of}{button} gets a {press} press")
            }
            "sensor" => {
                let sensor = name_of(&trigger["device"]);
                let known = |(_, reading): &&(&str, &str)| *reading == trigger["reading"];
                format!("when {sensor}{}", READINGS.iter().find(known).unwrap().0)
            }
            "lasting" => {
                let known = |(_, reading): &&(&str, &str)| trigger["reading"] == *reading;
                let (lasts, _) = LASTING.iter().find(known).unwrap();
                let minutes = trigger["minutes"].as_u64().unwrap();
                let unit = if minutes == 1 { "minute" } else { "minutes" };
                format!(
                    "when {}{lasts}{minutes} {unit}",
                    name_of(&trigger["device"])
                )
            }
            "level" => format!(
                "when {} {} {} {}",
                name_of(&trigger["device"]),
                trigger["measure"].as_str().unwrap(),
                if trigger["crossing"] == "above" {
                    "rises above"
                } else {
                    "falls below"
                },
                trigger["threshold"].as_f64().unwrap()
            ),
            "time" => format!("at {}", trigger["at"].as_str().unwrap()),
            "sun" => {
                let event = trigger["event"].as_str().unwrap();
                match trigger["offsetMinutes"].as_i64().unwrap() {
                    0 => format!("at {event}"),
                    before if before < 0 => format!("{} minutes before {event}", -before),
                    after => format!("{after} minutes after {event}"),
                }
            }
            other => panic!("unexpected trigger {other}"),
        };
        let triggers = automation["triggers"].as_array().unwrap();
        let when = triggers
            .iter()
            .map(when_one)
            .collect::<Vec<_>>()
            .join(" or ");
        let mut sentence = format!("{when}, {then}");
        for condition in automation["conditions"].as_array().unwrap() {
            let only = match condition["type"].as_str().unwrap() {
                "between" => format!(
                    "only between {} and {}",
                    condition["from"].as_str().unwrap(),
                    condition["to"].as_str().unwrap()
                ),
                "light" => {
                    let light = name_of(&condition["device"]);
                    let state = if condition["on"].as_bool().unwrap() {
                        "on"
                    } else {
                        "off"
                    };
                    format!("only if {light} is {state}")
                }
                "sensor" => {
                    let known = |(_, reading): &&(&str, &str)| condition["reading"] == *reading;
                    let (state, _) = EXPECTED_READINGS.iter().find(known).unwrap();
                    format!("only if {}{state}", name_of(&condition["device"]))
                }
                "level" => format!(
                    "only if {} {} is {} {}",
                    name_of(&condition["device"]),
                    condition["measure"].as_str().unwrap(),
                    condition["side"].as_str().unwrap(),
                    condition["threshold"].as_f64().unwrap()
                ),
                "days" => {
                    let days: Vec<_> = condition["days"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|day| day.as_str().unwrap())
                        .collect();
                    format!("only on {}", days.join(" and "))
                }
                other => panic!("unexpected condition {other}"),
            };
            sentence = format!("{sentence}, {only}");
        }
        sentence
    }

    async fn save_automation(
        &mut self,
        method: reqwest::Method,
        path: &str,
        name: &str,
        sentence: &str,
    ) {
        self.automation_sentence = sentence.to_owned();
        let mut automation = automation_from(name, sentence);
        if let Some(scene) = automation["action"]["scene"].as_str() {
            automation["action"]["scene"] = self.scene_id(scene).into();
        }
        let reply = self.send(method, path, automation).await;
        if let Some(id) = reply.1["id"].as_u64() {
            self.automation = Some(id);
        }
        self.reply = Some(reply);
    }

    fn scenes_shown(&self) -> Vec<(String, String)> {
        let name_of = |id: &Value| {
            let devices = self.shown["devices"].as_array().unwrap();
            let device = devices.iter().find(|device| &device["id"] == id).unwrap();
            device["name"].as_str().unwrap()
        };
        let told = |scene: &Value| {
            let steps = scene["steps"].as_array().unwrap().iter();
            let steps: Vec<_> = steps
                .map(|step| spoken(&step["command"], name_of(&step["device"])))
                .collect();
            (scene["name"].as_str().unwrap().to_owned(), steps.join(", "))
        };
        let scenes = self.shown["scenes"].as_array().expect("scenes are shown");
        scenes.iter().map(told).collect()
    }

    fn scene_id(&self, name: &str) -> u64 {
        let scenes = self.shown["scenes"].as_array().expect("scenes are shown");
        let scene = scenes.iter().find(|scene| scene["name"] == name);
        scene.expect("the scene is listed")["id"].as_u64().unwrap()
    }

    async fn at_scene(&mut self, method: reqwest::Method, name: &str, rest: &str, body: Value) {
        let path = format!("/api/scenes/{}{rest}", self.scene_id(name));
        self.reply = Some(self.send(method, &path, body).await);
    }

    fn automation_path(&self) -> String {
        let id = self.automation.expect("an automation was added");
        format!("/api/automations/{id}")
    }

    fn last_press(&self, name: &str) -> Value {
        let device = self.device(name);
        assert_eq!(device["kind"], "button");
        device["lastPress"].clone()
    }

    /// Whether the light is on at this color temperature, and at this brightness if given.
    /// False until the device is listed: a Zigbee light is, only once it has told its state.
    fn shows_white(&self, name: &str, percent: Option<i64>, kelvin: i64) -> bool {
        let Some(device) = self.listed(name) else {
            return false;
        };
        self.shows(name, "on")
            && percent.is_none_or(|percent| device["brightness"] == json!(percent))
            && device["white"]["kelvin"] == json!(kelvin)
    }

    fn white_tones(&self, name: &str) -> (Value, Value) {
        let white = &self.device(name)["white"];
        (white["warmest"].clone(), white["coolest"].clone())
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
        let (status, body, _) = self
            .send_as(self.session.as_deref(), method, path, body)
            .await;
        (status, body)
    }

    async fn send_as(
        &self,
        session: Option<&str>,
        method: reqwest::Method,
        path: &str,
        body: Value,
    ) -> (u16, Value, Option<String>) {
        let mut request = reqwest::Client::new()
            .request(method, format!("http://{}{path}", self.address))
            .json(&body);
        if let Some(session) = session {
            request = request.header("cookie", session);
        }
        let response = request.send().await.unwrap();
        let status = response.status().as_u16();
        let cookie = response
            .headers()
            .get("set-cookie")
            .and_then(|cookie| cookie.to_str().ok())
            .and_then(|cookie| cookie.split(';').next())
            .map(str::to_owned);
        (status, response.json().await.unwrap_or(Value::Null), cookie)
    }

    async fn download(&self, path: &str) -> (u16, Vec<u8>) {
        let mut request = reqwest::Client::new().get(format!("http://{}{path}", self.address));
        if let Some(session) = &self.session {
            request = request.header("cookie", session);
        }
        let response = request.send().await.unwrap();
        let status = response.status().as_u16();
        (status, response.bytes().await.unwrap().to_vec())
    }

    fn backup_folder(&self) -> PathBuf {
        self.drive
            .as_ref()
            .expect("a USB drive")
            .path()
            .join("home")
    }

    fn files_on_the_drive(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(self.backup_folder())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    async fn enter(&mut self, path: &str, password: &str) -> Option<String> {
        let body = json!({ "password": password });
        let (status, reply, cookie) = self.send_as(None, reqwest::Method::POST, path, body).await;
        self.reply = Some((status, reply));
        cookie.filter(|_| status == 204)
    }

    async fn sees_the_home(&self, session: Option<&str>) -> bool {
        let (status, ..) = self
            .send_as(session, reqwest::Method::GET, "/api/devices", Value::Null)
            .await;
        status == 200
    }

    fn as_seen_from(&self, website: &str) -> (String, String) {
        let port = self.address.rsplit_once(':').unwrap().1;
        let host = format!("{website}:{port}");
        let origin = format!("http://{host}");
        (host, origin)
    }

    async fn history_shown(&self, device: Option<&str>) -> Vec<Vec<String>> {
        let query = device.map(|name| format!("?device={}", id(name)));
        let path = format!("/api/history{}", query.unwrap_or_default());
        let (status, history) = self.send(reqwest::Method::GET, &path, Value::Null).await;
        assert_eq!(status, 200, "{history}");
        let entries = history["entries"].as_array().expect("entries are listed");
        entries.iter().map(|entry| self.told(entry)).collect()
    }

    async fn wait_for_history(&self, device: Option<&str>, expected: Vec<Vec<String>>) {
        let mut shown = self.history_shown(device).await;
        let deadline = tokio::time::Instant::now() + PATIENCE;
        while shown != expected && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
            shown = self.history_shown(device).await;
        }
        assert_eq!(shown, expected);
    }

    fn told(&self, entry: &Value) -> Vec<String> {
        let devices = self.shown["devices"].as_array().unwrap();
        let device = devices
            .iter()
            .find(|device| device["id"] == entry["device"])
            .expect("the device of an entry is listed");
        let change = &entry["change"];
        let what = match change["type"].as_str().unwrap() {
            "press" => {
                let press = change["press"].as_str().unwrap();
                match change["button"].as_str() {
                    Some(which) => format!("{press} press on {which}"),
                    None => format!("{press} press"),
                }
            }
            "level" => format!(
                "{} {}",
                change["measure"].as_str().unwrap(),
                change["value"].as_f64().unwrap()
            ),
            "reading" => change["reading"].as_str().unwrap().to_owned(),
            _ if change["on"] == json!(false) => "off".to_owned(),
            _ if change["brightness"].is_null() => "on".to_owned(),
            _ => format!("on at {}%", change["brightness"]),
        };
        let cause = &entry["cause"];
        let cause = match cause["type"].as_str().unwrap() {
            "dashboard" => "the dashboard".to_owned(),
            "device" => "the device".to_owned(),
            _ => format!("automation {}", cause["name"].as_str().unwrap()),
        };
        vec![device["name"].as_str().unwrap().to_owned(), what, cause]
    }

    async fn porch_tries(&mut self, attempt: Value) {
        let mut action = json!({ "type": "try" });
        action
            .as_object_mut()
            .unwrap()
            .extend(attempt.as_object().unwrap().clone());
        self.reply = Some(self.post("/api/simulator/porch", action).await);
    }

    async fn simulate(&self, name: &str, action: Value) {
        let path = format!("/api/simulator/{}", id(name));
        assert_eq!(self.post(&path, action).await.0, 204);
    }
}

fn id(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

const READINGS: [(&str, &str); 4] = [
    (" opens", "open"),
    (" closes", "closed"),
    (" stops detecting motion", "no_motion"),
    (" detects motion", "motion"),
];

const EXPECTED_READINGS: [(&str, &str); 4] = [
    (" is open", "open"),
    (" is closed", "closed"),
    (" detects no motion", "no_motion"),
    (" detects motion", "motion"),
];

fn level_condition_from(expected: &str) -> Option<Value> {
    let (level, side, threshold) = ["above", "below"].into_iter().find_map(|side| {
        let (level, threshold) = expected.split_once(&format!(" is {side} "))?;
        Some((level, side, threshold.parse::<f64>().ok()?))
    })?;
    let (device, measure) = level.rsplit_once(' ')?;
    Some(json!({
        "type": "level", "device": id(device), "measure": measure,
        "side": side, "threshold": threshold
    }))
}

fn triggers_from(when: &str) -> Value {
    when.split(" or ").map(trigger_from).collect()
}

fn level_from(when: &str) -> Option<Value> {
    let (level, threshold, crossing) = [("rises above", "above"), ("falls below", "below")]
        .into_iter()
        .find_map(|(crosses, crossing)| {
            let (level, threshold) = when.split_once(crosses)?;
            Some((level.trim(), threshold.trim(), crossing))
        })?;
    let (device, measure) = level.strip_prefix("when ")?.rsplit_once(' ')?;
    let threshold: f64 = threshold.parse().ok()?;
    Some(json!({
        "type": "level", "device": id(device), "measure": measure,
        "crossing": crossing, "threshold": threshold
    }))
}

const LASTING: [(&str, &str); 4] = [
    (" has been open for ", "open"),
    (" has been closed for ", "closed"),
    (" has detected no motion for ", "no_motion"),
    (" has detected motion for ", "motion"),
];

fn lasting_from(when: &str) -> Option<Value> {
    let (sensor, reading, duration) = LASTING.into_iter().find_map(|(lasts, reading)| {
        let (sensor, duration) = when.split_once(lasts)?;
        Some((sensor.strip_prefix("when ")?, reading, duration))
    })?;
    let minutes: u64 = duration.split_once(' ')?.0.parse().ok()?;
    Some(json!({
        "type": "lasting", "device": id(sensor), "reading": reading, "minutes": minutes
    }))
}

fn trigger_from(when: &str) -> Value {
    if let Some(lasting) = lasting_from(when) {
        return lasting;
    }
    if let Some(level) = level_from(when) {
        return level;
    }
    for (happens, reading) in READINGS {
        if let Some(sensor) = when.strip_suffix(happens) {
            let sensor = sensor.strip_prefix("when ").unwrap();
            return json!({ "type": "sensor", "device": id(sensor), "reading": reading });
        }
    }
    if let Some(rest) = when.strip_prefix("when ") {
        let (button, press) = rest.split_once(" gets a ").unwrap();
        let press = press.strip_suffix(" press").unwrap();
        return match button.split_once(" of ") {
            Some((which, switch)) => {
                json!({ "type": "press", "device": id(switch), "button": which, "press": press })
            }
            None => json!({ "type": "press", "device": id(button), "press": press }),
        };
    }
    if let Some(event) = when.strip_prefix("at sun") {
        return json!({ "type": "sun", "event": format!("sun{event}"), "offsetMinutes": 0 });
    }
    if let Some(time) = when.strip_prefix("at ") {
        return json!({ "type": "time", "at": time });
    }
    let (minutes, rest) = when.split_once(" minutes ").unwrap();
    let minutes: i64 = minutes.parse().unwrap();
    let (direction, event) = rest.split_once(' ').unwrap();
    let offset = if direction == "before" {
        -minutes
    } else {
        minutes
    };
    json!({ "type": "sun", "event": event, "offsetMinutes": offset })
}

fn condition_from(only: &str) -> Value {
    if let Some(window) = only.strip_prefix("only between ") {
        let (from, to) = window.split_once(" and ").unwrap();
        return json!({ "type": "between", "from": from, "to": to });
    }
    if let Some(light) = only.strip_prefix("only if ") {
        if let Some(level) = level_condition_from(light) {
            return level;
        }
        for (state, reading) in EXPECTED_READINGS {
            if let Some(sensor) = light.strip_suffix(state) {
                return json!({ "type": "sensor", "device": id(sensor), "reading": reading });
            }
        }
        let (light, state) = light.rsplit_once(" is ").unwrap();
        return json!({ "type": "light", "device": id(light), "on": state == "on" });
    }
    let days = only.strip_prefix("only on ").unwrap();
    let days: Vec<_> = days.split(" and ").collect();
    json!({ "type": "days", "days": days })
}

fn spoken(command: &Value, devices: &str) -> String {
    match command["type"].as_str().unwrap() {
        "turn_on" => format!("turn on {devices}"),
        "turn_off" => format!("turn off {devices}"),
        "set_brightness" => format!("set the brightness of {devices} to {}%", command["percent"]),
        step @ ("brighten" | "dim") => format!("{step} {devices} by {}%", command["percent"]),
        "open" => format!("open {devices}"),
        "close" => format!("close {devices}"),
        "set_position" => format!("move {devices} to {}%", command["percent"]),
        "set_target" => format!(
            "set {devices} to {} °C",
            command["target"].as_f64().unwrap()
        ),
        "set_color_temperature" => match command["percent"].as_i64() {
            Some(percent) => format!("set {devices} to {percent}% at {} K", command["kelvin"]),
            None => format!("set {devices} to {} K", command["kelvin"]),
        },
        other => panic!("unexpected command {other}"),
    }
}

fn command_from(words: &str) -> (&str, Value) {
    if let Some(light) = words.strip_prefix("turn on ") {
        (light, json!({ "type": "turn_on" }))
    } else if let Some(light) = words.strip_prefix("turn off ") {
        (light, json!({ "type": "turn_off" }))
    } else if let Some(cover) = words.strip_prefix("open ") {
        (cover, json!({ "type": "open" }))
    } else if let Some(cover) = words.strip_prefix("close ") {
        (cover, json!({ "type": "close" }))
    } else if let Some((step @ ("brighten" | "dim"), rest)) = words.split_once(' ') {
        let (light, percent) = rest.split_once(" by ").unwrap();
        let percent: i64 = percent.trim_end_matches('%').parse().unwrap();
        (light, json!({ "type": step, "percent": percent }))
    } else if let Some(rest) = words.strip_prefix("move ") {
        let (cover, percent) = rest.split_once(" to ").unwrap();
        let percent: i64 = percent.trim_end_matches('%').parse().unwrap();
        (cover, json!({ "type": "set_position", "percent": percent }))
    } else if let Some(rest) = words.strip_suffix(" K") {
        let (light, setting) = rest["set ".len()..].split_once(" to ").unwrap();
        let (percent, kelvin) = match setting.split_once("% at ") {
            Some((percent, kelvin)) => (Some(percent.parse::<i64>().unwrap()), kelvin),
            None => (None, setting),
        };
        let kelvin: i64 = kelvin.parse().unwrap();
        let mut command = json!({ "type": "set_color_temperature", "kelvin": kelvin });
        if let Some(percent) = percent {
            command["percent"] = json!(percent);
        }
        (light, command)
    } else if let Some(rest) = words.strip_suffix(" °C") {
        let (thermostat, target) = rest["set ".len()..].split_once(" to ").unwrap();
        let target: f64 = target.parse().unwrap();
        (
            thermostat,
            json!({ "type": "set_target", "target": target }),
        )
    } else {
        let rest = words.strip_prefix("set the brightness of ").unwrap();
        let (light, percent) = rest.split_once(" to ").unwrap();
        let percent: i64 = percent.trim_end_matches('%').parse().unwrap();
        (
            light,
            json!({ "type": "set_brightness", "percent": percent }),
        )
    }
}

fn scene_from(name: &str, steps: &str) -> Value {
    let steps = steps.split(", ").filter(|step| !step.is_empty());
    let steps: Vec<_> = steps
        .map(|step| {
            let (device, command) = command_from(step);
            json!({ "device": id(device), "command": command })
        })
        .collect();
    json!({ "name": name, "steps": steps })
}

fn automation_from(name: &str, sentence: &str) -> Value {
    let mut parts = sentence.split(", ");
    let when = parts.next().unwrap();
    let then = parts.next().unwrap();
    let conditions: Vec<_> = parts.map(condition_from).collect();
    let (then, alert) = match then.split_once("send '") {
        Some((then, alert)) => (then, Some(alert.trim_end_matches('\''))),
        None => (then, None),
    };
    let then = then.trim_end_matches(" and ");
    let (lights, command, scene) = if let Some(scene) = then.strip_prefix("apply ") {
        ("", json!({ "type": "turn_on" }), Some(scene))
    } else if then.is_empty() {
        ("", json!({ "type": "turn_on" }), None)
    } else {
        let (lights, command) = command_from(then);
        (lights, command, None)
    };
    let lights = lights.split(" and ").filter(|light| !light.is_empty());
    let devices: Vec<_> = lights.map(id).collect();
    json!({
        "name": name,
        "triggers": triggers_from(when),
        "action": { "devices": devices, "command": command, "alert": alert, "scene": scene },
        "conditions": conditions
    })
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
    world.next_update().await;
    while !world.shows(&name, "on") {
        world.next_update().await;
    }
}

#[when(expr = "{string} is switched off at the wall")]
async fn switched_off_at_the_wall(world: &mut World, name: String) {
    let action = json!({ "type": "switch_at_wall", "on": false });
    world.simulate(&name, action).await;
    world.next_update().await;
    while !world.shows(&name, "off") {
        world.next_update().await;
    }
}

#[then(expr = "the dashboard shows {string} as on")]
#[then(expr = "the dashboard shows {string} as on without a refresh")]
async fn shown_as_on(world: &mut World, name: String) {
    while world.listed(&name).is_none() || !world.shows(&name, "on") {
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

#[given(
    expr = "a simulated light {string} with white tones from {int} K to {int} K, on at {int}% and {int} K"
)]
async fn white_light_is_on(
    world: &mut World,
    name: String,
    warmest: i64,
    coolest: i64,
    percent: i64,
    kelvin: i64,
) {
    light_is_off(world, name.clone()).await;
    switched_on_at_the_wall(world, name.clone()).await;
    shown_white(world, name.clone(), percent, kelvin).await;
    assert_eq!(world.white_tones(&name), (json!(warmest), json!(coolest)));
}

#[given(expr = "a simulated light {string} with white tones from {int} K to {int} K, off")]
async fn white_light_is_off(world: &mut World, name: String, warmest: i64, coolest: i64) {
    light_is_off(world, name.clone()).await;
    assert_eq!(world.white_tones(&name), (json!(warmest), json!(coolest)));
}

#[when(expr = "I set the color temperature of {string} to {int} K")]
async fn set_color_temperature(world: &mut World, name: String, kelvin: i64) {
    let command = json!({ "type": "set_color_temperature", "kelvin": kelvin });
    world.command(&name, command).await;
}

#[then(expr = "the dashboard shows {string} as on at {int}% and {int} K")]
async fn shown_white(world: &mut World, name: String, percent: i64, kelvin: i64) {
    while !world.shows_white(&name, Some(percent), kelvin) {
        world.next_update().await;
    }
}

#[then(expr = "the dashboard shows {string} as on and {int} K")]
async fn shown_white_at_any_brightness(world: &mut World, name: String, kelvin: i64) {
    while !world.shows_white(&name, None, kelvin) {
        world.next_update().await;
    }
}

#[then(expr = "the dashboard still shows {string} as on at {int}% and {int} K")]
async fn still_shown_white(world: &mut World, name: String, percent: i64, kelvin: i64) {
    world.expect_no_update().await;
    assert!(world.shows_white(&name, Some(percent), kelvin));
}

#[then(expr = "the dashboard offers no color temperature control for {string}")]
async fn no_color_temperature_control(world: &mut World, name: String) {
    assert_eq!(world.device(&name).get("white"), Some(&Value::Null));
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

#[when(expr = "I brighten {string} by {int}%")]
async fn brighten(world: &mut World, name: String, percent: i64) {
    let command = json!({ "type": "brighten", "percent": percent });
    world.command(&name, command).await;
}

#[when(expr = "I dim {string} by {int}%")]
async fn dim(world: &mut World, name: String, percent: i64) {
    let command = json!({ "type": "dim", "percent": percent });
    world.command(&name, command).await;
}

#[then(expr = "the dashboard shows {string} as on at {int}%")]
#[then(expr = "the dashboard shows {string} as on at {int}% without a refresh")]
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

#[when(expr = "I open {string}")]
async fn open_cover(world: &mut World, name: String) {
    world.command(&name, json!({ "type": "open" })).await;
}

#[when(expr = "I close {string}")]
async fn close_cover(world: &mut World, name: String) {
    world.command(&name, json!({ "type": "close" })).await;
}

#[when(expr = "I stop {string}")]
async fn stop_cover(world: &mut World, name: String) {
    world.command(&name, json!({ "type": "stop" })).await;
}

#[when(expr = "I move {string} to {int}%")]
async fn move_cover(world: &mut World, name: String, percent: i64) {
    let command = json!({ "type": "set_position", "percent": percent });
    world.command(&name, command).await;
}

#[when(expr = "I set {string} to {float} °C")]
async fn set_thermostat(world: &mut World, name: String, target: f64) {
    let command = json!({ "type": "set_target", "target": target });
    world.command(&name, command).await;
}

#[then("the command is accepted")]
async fn command_is_accepted(world: &mut World) {
    assert_eq!(world.reply.as_ref().map(|(status, _)| *status), Some(200));
}

#[given(expr = "the dashboard shows {string} as closed")]
async fn cover_is_closed(world: &mut World, name: String) {
    world.start_server().await;
    world.open_dashboard().await;
    assert_eq!(world.device(&name)["open"], false);
}

#[then(expr = "the dashboard shows {string} as closed")]
async fn shown_as_closed(world: &mut World, name: String) {
    while world.device(&name)["open"] != false {
        world.next_update().await;
    }
}

#[then(expr = "the dashboard shows {string} as open at {int}%")]
async fn shown_as_open_at(world: &mut World, name: String, percent: i64) {
    while world.device(&name)["position"] != percent || world.device(&name)["open"] != true {
        world.next_update().await;
    }
}

#[given(expr = "the dashboard shows {string} set to {float} °C")]
async fn thermostat_is_set(world: &mut World, name: String, target: f64) {
    world.start_server().await;
    world.open_dashboard().await;
    shown_set_to(world, name, target).await;
}

#[then(expr = "the dashboard shows {string} set to {float} °C")]
async fn shown_set_to(world: &mut World, name: String, target: f64) {
    while world.device(&name)["target"] != target {
        world.next_update().await;
    }
}

#[when(expr = "a website on {string} asks to turn on {string}")]
async fn website_turns_on(world: &mut World, website: String, name: String) {
    let (host, origin) = world.as_seen_from(&website);
    let path = format!("/api/devices/{}/commands", id(&name));
    let response = reqwest::Client::new()
        .post(format!("http://{}{path}", world.address))
        .header("host", host)
        .header("origin", origin)
        .header("cookie", world.session.clone().unwrap_or_default())
        .json(&json!({ "type": "turn_on" }))
        .send()
        .await
        .unwrap();
    world.website_status = Some(response.status().as_u16());
}

#[given("the home has no password yet")]
async fn no_password_yet(world: &mut World) {
    world.access_by_hand = true;
    world.start_server().await;
}

#[given(expr = "the home's password is {string}")]
async fn password_is(world: &mut World, password: String) {
    world.access_by_hand = true;
    world.start_server().await;
    world.enter("/api/access/setup", &password).await;
    world.reply = None;
}

#[given("I am logged in")]
async fn logged_in(world: &mut World) {
    password_is(world, "correct horse battery".to_owned()).await;
    world.session = world
        .enter("/api/access/login", "correct horse battery")
        .await;
}

#[given("I am logged in on another device too")]
async fn logged_in_elsewhere(world: &mut World) {
    world.other_session = world
        .enter("/api/access/login", "correct horse battery")
        .await;
}

#[when(expr = "I choose the password {string}")]
async fn choose_password(world: &mut World, password: String) {
    world.session = world.enter("/api/access/setup", &password).await;
}

#[when(expr = "I log in with {string}")]
async fn log_in(world: &mut World, password: String) {
    world.session = world.enter("/api/access/login", &password).await;
}

#[when("I log out")]
async fn log_out(world: &mut World) {
    world.reply = Some(world.post("/api/access/logout", Value::Null).await);
}

#[when("I log out everywhere")]
async fn log_out_everywhere(world: &mut World) {
    world.reply = Some(
        world
            .post("/api/access/logout-everywhere", Value::Null)
            .await,
    );
}

#[when(expr = "someone who has not logged in asks to turn on {string}")]
async fn stranger_turns_on(world: &mut World, name: String) {
    let path = format!("/api/devices/{}/commands", id(&name));
    let body = json!({ "type": "turn_on" });
    let (status, reply, _) = world
        .send_as(None, reqwest::Method::POST, &path, body)
        .await;
    world.reply = Some((status, reply));
}

#[when("someone who has not logged in opens the live feed")]
async fn stranger_opens_the_live_feed(world: &mut World) {
    let status = match connect_async(format!("ws://{}/api/live", world.address)).await {
        Ok((_, response)) => response.status().as_u16(),
        Err(tungstenite::Error::Http(response)) => {
            let body = response.body().clone().unwrap_or_default();
            let reply = serde_json::from_slice(&body).unwrap_or(Value::Null);
            world.reply = Some((response.status().as_u16(), reply));
            return;
        }
        Err(error) => panic!("the live feed could not be reached: {error}"),
    };
    world.reply = Some((status, Value::Null));
}

#[then("I can see the home")]
async fn can_see(world: &mut World) {
    assert!(world.sees_the_home(world.session.as_deref()).await);
}

#[then("I cannot see the home")]
async fn cannot_see(world: &mut World) {
    assert!(!world.sees_the_home(world.session.as_deref()).await);
}

#[then("the other device cannot see the home")]
async fn other_cannot_see(world: &mut World) {
    assert!(!world.sees_the_home(world.other_session.as_deref()).await);
}

#[then("I am told the password is not the right one")]
async fn told_wrong_password(world: &mut World) {
    let expected = json!({ "message": "This is not the password of the home" });
    assert_eq!(world.reply, Some((401, expected)));
}

#[then("I am told the home already has a password")]
async fn told_already_set_up(world: &mut World) {
    let expected = json!({ "message": "The home already has a password" });
    assert_eq!(world.reply, Some((409, expected)));
}

#[then("they are told to log in first")]
async fn told_to_log_in(world: &mut World) {
    let expected = json!({ "message": "Log in first" });
    assert_eq!(world.reply, Some((401, expected)));
}

#[given(expr = "the home answers to {string}")]
async fn home_answers_to(world: &mut World, name: String) {
    world.own_names.push(name);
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
    if let Some(session) = &world.session {
        request
            .headers_mut()
            .insert("cookie", session.parse().unwrap());
    }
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
    while world.listed(&name).is_none() || !world.shows(&name, "off") {
        world.next_update().await;
    }
}

#[given(expr = "I put {string} in the room {string}")]
#[when(expr = "I put {string} in the room {string}")]
async fn put_in_room(world: &mut World, name: String, room: String) {
    world.put_in_room(&name, Some(&room)).await;
}

#[when(expr = "I take {string} out of its room")]
async fn take_out_of_its_room(world: &mut World, name: String) {
    world.put_in_room(&name, None).await;
}

#[when(expr = "I put {string} in a room whose name has {int} characters")]
async fn put_in_a_long_room(world: &mut World, name: String, length: usize) {
    world.put_in_room(&name, Some(&"a".repeat(length))).await;
}

#[given(expr = "the dashboard shows {string} in the room {string}")]
#[then(expr = "the dashboard shows {string} in the room {string}")]
#[then(expr = "the dashboard shows {string} in the room {string} without a refresh")]
async fn shown_in_room(world: &mut World, name: String, room: String) {
    world.sees_in_room(&name, Some(&room)).await;
}

#[when(expr = "I turn on the lights of {string}")]
async fn turn_on_the_lights_of(world: &mut World, room: String) {
    let lights = json!({ "room": room, "on": true });
    world.reply = Some(world.post("/api/rooms/lights", lights).await);
}

#[when(expr = "I turn off the lights of {string}")]
async fn turn_off_the_lights_of(world: &mut World, room: String) {
    let lights = json!({ "room": room, "on": false });
    world.reply = Some(world.post("/api/rooms/lights", lights).await);
}

#[then(expr = "I am told there is no light in {string}")]
async fn told_no_light_in(world: &mut World, room: String) {
    let expected = json!({ "message": format!("There is no light in {room}") });
    assert_eq!(world.reply, Some((404, expected)));
}

#[then(expr = "the dashboard shows {string} in no room")]
async fn shown_in_no_room(world: &mut World, name: String) {
    world.sees_in_room(&name, None).await;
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

#[then(expr = "the dashboard shows {string} as never pressed")]
async fn shown_as_never_pressed(world: &mut World, name: String) {
    assert_eq!(world.last_press(&name), Value::Null);
}

#[given("the porch integration is installed")]
async fn porch_integration_installed(world: &mut World) {
    world.with_porch = true;
    world.start_server().await;
    world.open_dashboard().await;
    while world.listed("Porch").is_none() || world.listed("Gate button").is_none() {
        world.next_update().await;
    }
}

#[given("a service listens on the home's machine")]
async fn a_service_listens(world: &mut World) {
    world.service = Some(std::net::TcpListener::bind("127.0.0.1:0").unwrap());
}

#[given("the porch integration is allowed to connect to it")]
async fn porch_allowed_to_connect(world: &mut World) {
    let service = world.service.as_ref().unwrap();
    world
        .porch_connects
        .push(service.local_addr().unwrap().port());
}

#[when("the porch integration writes a file in its own folder")]
async fn porch_writes_in_its_folder(world: &mut World) {
    world.porch_tries(json!({ "write": "note.txt" })).await;
}

#[when("the porch integration writes a file next to the home's database")]
async fn porch_writes_next_to_database(world: &mut World) {
    let path = world.storage.as_ref().unwrap().path().join("taken.txt");
    world.porch_tries(json!({ "write": path })).await;
}

#[when("the porch integration reads the home's database")]
async fn porch_reads_database(world: &mut World) {
    let path = world.storage.as_ref().unwrap().path().join("home.db");
    world.porch_tries(json!({ "read": path })).await;
}

#[when("the porch integration connects to the service")]
async fn porch_connects(world: &mut World) {
    let service = world.service.as_ref().unwrap();
    let port = service.local_addr().unwrap().port();
    world.porch_tries(json!({ "connect": port })).await;
}

#[then("it is allowed")]
async fn it_is_allowed(world: &mut World) {
    assert_eq!(world.reply.as_ref().unwrap().0, 204, "{:?}", world.reply);
}

#[then("it is refused")]
async fn it_is_refused(world: &mut World) {
    let (status, reply) = world.reply.as_ref().unwrap();
    assert_eq!(*status, 422, "{reply}");
    assert_eq!(reply["message"], "Refused: Permission denied");
}

#[when(expr = "the porch integration pairs a light {string}")]
async fn porch_integration_pairs(world: &mut World, _name: String) {
    world.simulate("Porch", json!({ "type": "pair" })).await;
}

#[given(
    expr = "Zigbee2MQTT has paired a dimmable light {string} that is on at {int}% and a button {string}"
)]
async fn zigbee_paired(world: &mut World, light: String, percent: u32, button: String) {
    let brightness = (percent * 254 + 50) / 100;
    let state = json!({ "state": "ON", "brightness": brightness, "linkquality": 80 });
    let devices = vec![zigbee::light(&light, state), zigbee::button(&button)];
    world.zigbee = Some(zigbee::FakeZigbee2Mqtt::start(devices, id).await);
    world.start_server().await;
    world.open_dashboard().await;
    while world.listed(&light).is_none() || world.listed(&button).is_none() {
        world.next_update().await;
    }
}

#[given(
    expr = "Zigbee2MQTT has paired a light {string} with white tones from {int} K to {int} K, on at {int}% and {int} K"
)]
async fn zigbee_paired_white(
    world: &mut World,
    light: String,
    warmest: u32,
    coolest: u32,
    percent: u32,
    kelvin: u32,
) {
    let brightness = (percent * 254 + 50) / 100;
    let mired = |kelvin: u32| (1_000_000 + kelvin / 2) / kelvin;
    let state = json!({ "state": "ON", "brightness": brightness, "color_temp": mired(kelvin) });
    let device = zigbee::white_light(&light, mired(coolest), mired(warmest), state);
    world.zigbee = Some(zigbee::FakeZigbee2Mqtt::start(vec![device], id).await);
    world.start_server().await;
    world.open_dashboard().await;
    shown_white(world, light, i64::from(percent), i64::from(kelvin)).await;
}

#[given(expr = "Zigbee2MQTT has paired a Hue dimmer switch {string}")]
async fn zigbee_paired_hue_switch(world: &mut World, name: String) {
    let devices = vec![zigbee::hue_dimmer_switch(&name)];
    world.zigbee = Some(zigbee::FakeZigbee2Mqtt::start(devices, id).await);
    world.start_server().await;
    world.open_dashboard().await;
    while world.listed(&name).is_none() {
        world.next_update().await;
    }
}

#[when(expr = "{word} of {string} is pressed and released")]
async fn pressed_and_released(world: &mut World, which: String, name: String) {
    let zigbee = world.zigbee.as_ref().unwrap();
    let which = which.to_lowercase();
    for happens in ["press", "press_release"] {
        zigbee.act(&name, &format!("{which}_{happens}")).await;
    }
}

/// The switch says again, about every second, that its button is still held.
#[when(expr = "{word} of {string} is held for {int} seconds")]
async fn held(world: &mut World, which: String, name: String, seconds: usize) {
    let zigbee = world.zigbee.as_ref().unwrap();
    let which = which.to_lowercase();
    zigbee.act(&name, &format!("{which}_press")).await;
    for _ in 0..seconds {
        zigbee.act(&name, &format!("{which}_hold")).await;
    }
    zigbee.act(&name, &format!("{which}_hold_release")).await;
    // Whatever was said before this press was heard once it is shown.
    pressed_and_released(world, "Up".to_owned(), name.clone()).await;
    shown_last_pressed_on(world, name, "short".to_owned(), "Up".to_owned()).await;
}

#[when(expr = "Zigbee2MQTT reports {string} as off")]
async fn zigbee_reports_off(world: &mut World, name: String) {
    world
        .zigbee
        .as_ref()
        .unwrap()
        .report(&name, json!({ "state": "OFF" }))
        .await;
}

#[when(expr = "{string} sends the action {string}")]
async fn zigbee_action(world: &mut World, name: String, action: String) {
    world.zigbee.as_ref().unwrap().act(&name, &action).await;
}

#[when(expr = "Zigbee2MQTT says {string} is offline")]
async fn zigbee_offline(world: &mut World, name: String) {
    world.zigbee.as_ref().unwrap().go_offline(&name).await;
}

#[when(regex = r#"^Zigbee2MQTT reports "([^"]+)" as (\{.+\})$"#)]
async fn zigbee_reports(world: &mut World, name: String, change: String) {
    let change = serde_json::from_str(&change).unwrap();
    world.zigbee.as_ref().unwrap().report(&name, change).await;
}

#[when(expr = "Zigbee2MQTT pairs a contact sensor {string} and a motion sensor {string}")]
async fn zigbee_pairs_sensors(world: &mut World, contact: String, motion: String) {
    let zigbee = world.zigbee.as_ref().unwrap();
    zigbee.pair(zigbee::sensor(&contact, "contact"), id).await;
    zigbee.pair(zigbee::sensor(&motion, "occupancy"), id).await;
    while world.listed(&contact).is_none() || world.listed(&motion).is_none() {
        world.next_update().await;
    }
}

#[when(expr = "{string} reports {word}")]
async fn sensor_reports(world: &mut World, name: String, reading: String) {
    let action = json!({ "type": "sense", "reading": reading });
    world.simulate(&name, action).await;
}

#[when(expr = "Zigbee2MQTT pairs a climate sensor {string}")]
async fn zigbee_pairs_climate_sensor(world: &mut World, name: String) {
    let zigbee = world.zigbee.as_ref().unwrap();
    zigbee.pair(zigbee::climate_sensor(&name), id).await;
    while world.listed(&name).is_none() {
        world.next_update().await;
    }
}

#[when(expr = "Zigbee2MQTT pairs a plug {string}, a cover {string} and a thermostat {string}")]
async fn zigbee_pairs_controlled(
    world: &mut World,
    plug: String,
    cover: String,
    thermostat: String,
) {
    let closed = json!({ "state": "CLOSE", "position": 0 });
    let mild = json!({ "current_heating_setpoint": 19, "local_temperature": 18.2 });
    let zigbee = world.zigbee.as_ref().unwrap();
    for (name, kind, state) in [
        (&plug, "switch", json!({ "state": "OFF" })),
        (&cover, "cover", closed),
        (&thermostat, "climate", mild),
    ] {
        zigbee.pair(zigbee::controlled(name, kind, state), id).await;
    }
    for name in [plug, cover, thermostat] {
        while world.listed(&name).is_none() {
            world.next_update().await;
        }
    }
}

#[when(expr = "{string} measures a {word} of {float}")]
async fn device_measures(world: &mut World, name: String, measure: String, value: f64) {
    let action = json!({ "type": "measure", "levels": { measure: value } });
    world.simulate(&name, action).await;
}

#[then(expr = "the dashboard shows no {word} for {string}")]
async fn shown_no_level(world: &mut World, measure: String, name: String) {
    let levels = world.device(&name)["levels"].as_object().unwrap();
    assert_eq!(levels.get(&measure), Some(&Value::Null));
}

#[then(expr = "the dashboard shows a {word} of {float} for {string}")]
async fn shown_level(world: &mut World, measure: String, value: f64, name: String) {
    while world.device(&name)["levels"][&measure].as_f64() != Some(value) {
        world.next_update().await;
    }
}

#[then(expr = "the dashboard reads nothing yet for {string}")]
async fn shown_no_reading(world: &mut World, name: String) {
    let sensor = world.device(&name);
    assert!(["contact", "motion"].contains(&sensor["kind"].as_str().unwrap()));
    assert_eq!(sensor["lastReading"], Value::Null);
}

#[then(expr = "the dashboard shows {string} reads {word}")]
#[then(expr = "the dashboard shows {string} reads {word} without a refresh")]
async fn shown_reading(world: &mut World, name: String, reading: String) {
    while world.device(&name)["lastReading"]["reading"] != reading {
        world.next_update().await;
    }
}

#[when(expr = "I turn off {string}")]
async fn turn_off(world: &mut World, name: String) {
    world.command(&name, json!({ "type": "turn_off" })).await;
}

#[when(expr = "Zigbee2MQTT pairs a light {string} that is off")]
async fn zigbee_pairs(world: &mut World, name: String) {
    let state = json!({ "state": "OFF", "brightness": 254 });
    let zigbee = world.zigbee.as_ref().unwrap();
    zigbee.pair(zigbee::light(&name, state), id).await;
}

#[when("the porch integration stops")]
async fn porch_integration_stops(world: &mut World) {
    world.simulate("Porch", json!({ "type": "stop" })).await;
}

#[given(expr = "{string} cannot be reached")]
async fn cannot_be_reached(world: &mut World, name: String) {
    let action = json!({ "type": "set_reachable", "reachable": false });
    world.simulate(&name, action).await;
}

#[when(expr = "{string} gets a {word} press")]
async fn gets_a_press(world: &mut World, name: String, press: String) {
    let action = json!({ "type": "press", "press": press });
    world.simulate(&name, action).await;
}

#[given(expr = "a simulated switch {string} with the buttons On, Up, Down and Off")]
async fn simulated_switch(world: &mut World, name: String) {
    world.start_server().await;
    world.open_dashboard().await;
    let buttons = &world.device(&name)["buttons"];
    assert_eq!(buttons, &json!(["On", "Up", "Down", "Off"]));
}

#[when(expr = "{word} of {string} gets a {word} press")]
async fn button_of_switch_gets_a_press(
    world: &mut World,
    which: String,
    name: String,
    press: String,
) {
    let action = json!({ "type": "press", "press": press, "button": which });
    world.simulate(&name, action).await;
}

#[then(expr = "the dashboard shows the last press of {string} as {word} on {word}")]
async fn shown_last_pressed_on(world: &mut World, name: String, press: String, which: String) {
    let shown = |world: &World| {
        let last = world.last_press(&name);
        last["press"] == press && last["button"] == which
    };
    while !shown(world) {
        world.next_update().await;
    }
}

#[then(expr = "the history shows {string} got a {word} press on {word}")]
#[then(expr = "{string} got a single {word} press on {word}")]
async fn history_shows_one_press_on(world: &mut World, name: String, press: String, which: String) {
    let expected = vec![name.clone(), format!("{press} press on {which}")];
    let mut told = vec![];
    let deadline = tokio::time::Instant::now() + PATIENCE;
    while told.is_empty() && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
        told = world.history_shown(Some(&name)).await;
        told.retain(|entry| entry[..2] == expected);
    }
    assert_eq!(told.len(), 1, "{told:?}");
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

#[given(expr = "the automation {string}")]
async fn automation_exists(world: &mut World, sentence: String) {
    if world.server.is_none() {
        world.start_server().await;
        world.open_dashboard().await;
    }
    add_automation(world, sentence.clone()).await;
    let status = world.reply.as_ref().map(|(status, _)| *status);
    assert_eq!(status, Some(201), "{:?}", world.reply);
    listed_automation(world, sentence).await;
}

#[when(expr = "I add the automation {string}")]
async fn add_automation(world: &mut World, sentence: String) {
    add_named_automation(world, UNNAMED.to_owned(), sentence).await;
}

const UNNAMED: &str = "Automation";

#[when(expr = "I add the automation {string} doing {string}")]
async fn add_named_automation(world: &mut World, name: String, sentence: String) {
    world
        .save_automation(reqwest::Method::POST, "/api/automations", &name, &sentence)
        .await;
}

#[when(expr = "I change it to {string}")]
async fn change_automation(world: &mut World, sentence: String) {
    let path = world.automation_path();
    world
        .save_automation(reqwest::Method::PUT, &path, UNNAMED, &sentence)
        .await;
    assert_eq!(world.reply.as_ref().map(|(status, _)| *status), Some(200));
}

#[when(expr = "I rename it to {string}")]
async fn rename_automation(world: &mut World, name: String) {
    let path = world.automation_path();
    let sentence = world.automation_sentence.clone();
    world
        .save_automation(reqwest::Method::PUT, &path, &name, &sentence)
        .await;
    assert_eq!(world.reply.as_ref().map(|(status, _)| *status), Some(200));
}

#[then(expr = "the dashboard lists {string} doing {string}")]
async fn listed_named_automation(world: &mut World, name: String, sentence: String) {
    while !world
        .automations_shown()
        .contains(&(name.clone(), sentence.clone()))
    {
        world.next_update().await;
    }
}

#[given(expr = "the scene {string} doing {string}")]
async fn scene_exists(world: &mut World, name: String, steps: String) {
    if world.server.is_none() {
        world.start_server().await;
        world.open_dashboard().await;
    }
    add_scene(world, name.clone(), steps.clone()).await;
    assert_eq!(world.reply.as_ref().map(|(status, _)| *status), Some(201));
    listed_scene(world, name, steps).await;
}

#[when(expr = "I add the scene {string} doing {string}")]
async fn add_scene(world: &mut World, name: String, steps: String) {
    let scene = scene_from(&name, &steps);
    world.reply = Some(world.post("/api/scenes", scene).await);
}

#[when(expr = "I change the scene {string} into {string} doing {string}")]
async fn change_scene(world: &mut World, name: String, new_name: String, steps: String) {
    let scene = scene_from(&new_name, &steps);
    world.at_scene(reqwest::Method::PUT, &name, "", scene).await;
    assert_eq!(world.reply.as_ref().map(|(status, _)| *status), Some(200));
}

#[when(expr = "I apply the scene {string}")]
async fn apply_scene(world: &mut World, name: String) {
    world
        .at_scene(reqwest::Method::POST, &name, "/apply", Value::Null)
        .await;
}

#[when(expr = "I try to delete the scene {string}")]
async fn try_to_delete_scene(world: &mut World, name: String) {
    world
        .at_scene(reqwest::Method::DELETE, &name, "", Value::Null)
        .await;
}

#[when(expr = "I delete the scene {string}")]
async fn delete_scene(world: &mut World, name: String) {
    try_to_delete_scene(world, name).await;
    assert_eq!(world.reply.as_ref().map(|(status, _)| *status), Some(204));
}

#[then(expr = "the dashboard lists the scene {string} doing {string}")]
async fn listed_scene(world: &mut World, name: String, steps: String) {
    let expected = (name, steps);
    while !world.scenes_shown().contains(&expected) {
        world.next_update().await;
    }
}

#[then("the dashboard lists no scene")]
async fn no_scene_listed(world: &mut World) {
    while !world.scenes_shown().is_empty() {
        world.next_update().await;
    }
}

#[when("I delete it")]
async fn delete_automation(world: &mut World) {
    let path = world.automation_path();
    let (status, _) = world
        .send(reqwest::Method::DELETE, &path, Value::Null)
        .await;
    assert_eq!(status, 204);
}

#[then(expr = "the dashboard lists the automation {string}")]
async fn listed_automation(world: &mut World, sentence: String) {
    while !world.sentences_shown().contains(&sentence) {
        world.next_update().await;
    }
}

#[then("the dashboard lists no automation")]
async fn no_automation_listed(world: &mut World) {
    while !world.automations_shown().is_empty() {
        world.next_update().await;
    }
}

#[then(expr = "I am told {string}")]
async fn told(world: &mut World, message: String) {
    let expected = json!({ "message": message });
    assert_eq!(world.reply, Some((422, expected)));
}

fn place(latitude: f64, longitude: f64, time_zone: &str) -> Value {
    json!({ "latitude": latitude, "longitude": longitude, "timeZone": time_zone })
}

const PARIS: (f64, f64, &str) = (48.8566, 2.3522, "Europe/Paris");

#[given("the home is in Paris")]
async fn home_in_paris(world: &mut World) {
    world.start_server().await;
    world.open_dashboard().await;
    say_home_is_in_paris(world).await;
    let (latitude, longitude, time_zone) = PARIS;
    shown_home_at(world, latitude, longitude, time_zone.to_owned()).await;
}

#[when("I say the home is in Paris")]
async fn say_home_is_in_paris(world: &mut World) {
    let (latitude, longitude, time_zone) = PARIS;
    say_home_is_at(world, latitude, longitude, time_zone.to_owned()).await;
    assert_eq!(world.reply.as_ref().map(|(status, _)| *status), Some(200));
}

#[when(expr = "I say the home is at {float}, {float} in {string}")]
async fn say_home_is_at(world: &mut World, latitude: f64, longitude: f64, time_zone: String) {
    let body = place(latitude, longitude, &time_zone);
    world.reply = Some(world.send(reqwest::Method::PUT, "/api/place", body).await);
}

#[then(expr = "the dashboard shows the home at {float}, {float} in {string}")]
async fn shown_home_at(world: &mut World, latitude: f64, longitude: f64, time_zone: String) {
    while world.shown["place"] != place(latitude, longitude, &time_zone) {
        world.next_update().await;
    }
}

#[when(expr = "the clock runs from {word} to {word} on {word}")]
async fn clock_runs(world: &mut World, from: String, to: String, date: String) {
    let body = json!({ "date": date, "from": from, "to": to });
    let (status, _) = world.post("/api/simulator/clock", body).await;
    assert_eq!(status, 204);
}

#[when(regex = r"^(\d+) minutes? go(?:es)? by$")]
async fn minutes_go_by(world: &mut World, minutes: i64) {
    let last_report = world.shown["devices"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|device| device["lastReading"]["at"].as_i64())
        .max()
        .expect("a sensor reported something");
    let next_minute = (last_report + 59_999) / 60_000 * 60;
    for _ in 0..minutes {
        world.minutes_gone += 1;
        let at = jiff::Timestamp::from_second(next_minute + world.minutes_gone * 60).unwrap();
        let local = at.in_tz("Europe/Paris").unwrap();
        let time = local.strftime("%H:%M").to_string();
        let date = local.strftime("%Y-%m-%d").to_string();
        let body = json!({ "date": date, "from": time, "to": time });
        let (status, _) = world.post("/api/simulator/clock", body).await;
        assert_eq!(status, 204);
    }
}

async fn weather_service(world: &mut World, answer: (u16, Value)) {
    let (status, told) = answer;
    let status = axum::http::StatusCode::from_u16(status).unwrap();
    let tell = move || async move { (status, axum::Json(told)) };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    world.weather_service = Some(format!("http://{}", listener.local_addr().unwrap()));
    let router = axum::Router::new().route("/v1/forecast", axum::routing::get(tell));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    world.start_server().await;
    world.open_dashboard().await;
}

#[given(expr = "a weather service that tells {float} °C and rain")]
async fn weather_service_tells(world: &mut World, temperature: f64) {
    let told = json!({
        "current": {
            "time": "2026-12-28T12:15", "temperature_2m": temperature,
            "apparent_temperature": 2.9, "relative_humidity_2m": 79, "weather_code": 61,
            "wind_speed_10m": 18.7, "wind_gusts_10m": 41.8, "is_day": 1
        },
        "daily": {
            "time": ["2026-12-28"], "weather_code": [61], "temperature_2m_max": [9.3],
            "temperature_2m_min": [4.3], "precipitation_probability_max": [100],
            "precipitation_sum": [3.3], "wind_speed_10m_max": [21.9],
            "wind_gusts_10m_max": [45.4], "uv_index_max": [0.7],
            "sunrise": ["2026-12-28T08:17"], "sunset": ["2026-12-28T15:58"]
        },
        "hourly": {
            "time": ["2026-12-28T12:00"], "temperature_2m": [8.5], "weather_code": [61],
            "is_day": [1], "precipitation_probability": [80], "precipitation": [1.2],
            "wind_speed_10m": [14.1]
        }
    });
    weather_service(world, (200, told)).await;
}

#[given("a weather service that is down")]
async fn weather_service_is_down(world: &mut World) {
    weather_service(world, (503, Value::Null)).await;
}

#[when("I look at the weather")]
async fn look_at_the_weather(world: &mut World) {
    let weather = world.send(reqwest::Method::GET, "/api/weather", Value::Null);
    world.reply = Some(weather.await);
}

#[then(expr = "it is {float} °C with rain")]
async fn it_rains(world: &mut World, temperature: f64) {
    let (status, weather) = world.reply.as_ref().unwrap();
    assert_eq!(*status, 200);
    assert_eq!(weather["temperature"], temperature);
    assert_eq!(weather["sky"], "rain");
    assert_eq!(weather["days"][0]["highest"], 9.3);
    assert_eq!(weather["days"][0]["hours"][0]["temperature"], 8.5);
}

#[then("I am told the weather is not known")]
async fn weather_not_known(world: &mut World) {
    let (status, told) = world.reply.as_ref().unwrap();
    assert_eq!(*status, 502);
    let message = told["message"].as_str().unwrap();
    assert!(
        message.starts_with("The weather is not known: "),
        "{message}"
    );
}

#[given("the phones of the home get its alerts")]
async fn phones_get_alerts(world: &mut World) {
    let received = Arc::new(Mutex::new(Vec::new()));
    let heard = received.clone();
    let hear = move |body: String| async move {
        let alert = serde_json::from_str(&body).unwrap();
        heard.lock().unwrap().push(alert);
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/my-home", listener.local_addr().unwrap());
    let router = axum::Router::new().route("/", axum::routing::post(hear));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    world.phones = Some(Phones { address, received });
    world.start_server().await;
    world.open_dashboard().await;
}

#[then(expr = "the phones get {string}")]
async fn phones_got(world: &mut World, message: String) {
    let received = world.phones.as_ref().unwrap().received.clone();
    let got = async {
        while !received
            .lock()
            .unwrap()
            .iter()
            .any(|alert| alert["message"] == message && alert["topic"] == "my-home")
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let in_time = tokio::time::timeout(Duration::from_secs(5), got).await;
    in_time.expect("the phones get the alert in time");
}

#[then("the dashboard can send alerts")]
async fn can_send_alerts(world: &mut World) {
    assert_eq!(world.shown["alerts"], true);
}

#[then("the dashboard cannot send alerts")]
async fn cannot_send_alerts(world: &mut World) {
    assert_eq!(world.shown["alerts"], false);
}

#[when("I send a test alert")]
async fn send_test_alert(world: &mut World) {
    world.reply = Some(world.post("/api/alerts/test", json!({})).await);
}

#[then(expr = "the history shows, newest first:")]
async fn history_shows(world: &mut World, step: &cucumber::gherkin::Step) {
    world.wait_for_history(None, rows_of(step)).await;
}

#[then(expr = "the history of {string} shows, newest first:")]
async fn history_of_shows(world: &mut World, name: String, step: &cucumber::gherkin::Step) {
    world.wait_for_history(Some(&name), rows_of(step)).await;
}

#[then("the history is empty")]
async fn history_is_empty(world: &mut World) {
    assert_eq!(world.history_shown(None).await, Vec::<Vec<String>>::new());
}

fn rows_of(step: &cucumber::gherkin::Step) -> Vec<Vec<String>> {
    step.table
        .as_ref()
        .expect("a table of entries")
        .rows
        .clone()
}

#[when(expr = "{int} days have passed")]
async fn days_have_passed(world: &mut World, days: i64) {
    let date = jiff::ZonedDateTime::now()
        .date()
        .checked_add(jiff::Span::new().days(days))
        .unwrap();
    clock_runs(
        world,
        "12:00".to_owned(),
        "12:00".to_owned(),
        date.to_string(),
    )
    .await;
}

fn backup_name(date: &str) -> String {
    format!("home-{date}.tar.gz")
}

/// Opens a backup and lists its files, keeping the database in a folder to read it.
fn unpack(archive: &[u8], into: &Path) -> Vec<String> {
    let mut entries = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    let mut names = Vec::new();
    for entry in entries.entries().unwrap() {
        let mut entry = entry.unwrap();
        let name = entry.path().unwrap().display().to_string();
        entry.unpack_in(into).unwrap();
        names.push(name);
    }
    names
}

#[given("the home keeps its backups on a USB drive")]
async fn backups_on_a_drive(world: &mut World) {
    let drive = TempDir::new().unwrap();
    fs::create_dir(drive.path().join("home")).unwrap();
    world.drive = Some(drive);
}

#[given(expr = "the home also backs up the folder {string}")]
async fn also_backs_up(world: &mut World, name: String) {
    let storage = world.storage.get_or_insert_with(|| TempDir::new().unwrap());
    let folder = storage.path().join(&name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("configuration.yaml"), ZIGBEE2MQTT_CONFIGURATION).unwrap();
    world.backup_folders.push(folder);
}

#[given(expr = "{int} nightly backups from {word} to {word} are on the USB drive")]
async fn nightly_backups_on_the_drive(world: &mut World, count: usize, from: String, to: String) {
    let mut date: jiff::civil::Date = from.parse().unwrap();
    let last: jiff::civil::Date = to.parse().unwrap();
    let mut made = 0;
    while date <= last {
        fs::write(
            world.backup_folder().join(backup_name(&date.to_string())),
            b"old",
        )
        .unwrap();
        made += 1;
        date = date.tomorrow().unwrap();
    }
    assert_eq!(made, count);
}

#[given(expr = "the file {string} is on the USB drive")]
async fn file_on_the_drive(world: &mut World, name: String) {
    fs::write(world.backup_folder().join(name), b"not a backup").unwrap();
}

#[given("the USB drive is unplugged")]
async fn drive_unplugged(world: &mut World) {
    let folder = world.backup_folder();
    fs::rename(&folder, folder.with_file_name("unplugged")).unwrap();
}

#[then(expr = "a backup dated {word} is on the USB drive")]
async fn backup_on_the_drive(world: &mut World, date: String) {
    let backup = world.backup_folder().join(backup_name(&date));
    world.downloaded = Some(fs::read(&backup).expect("the backup is on the drive"));
}

#[then(expr = "the backup dated {word} is no longer on the USB drive")]
async fn backup_gone(world: &mut World, date: String) {
    assert!(!world.files_on_the_drive().contains(&backup_name(&date)));
}

#[then(expr = "{int} backups are on the USB drive")]
async fn backups_on_the_drive(world: &mut World, count: usize) {
    let backups = world.files_on_the_drive();
    let backups = backups.iter().filter(|name| name.ends_with(".tar.gz"));
    assert_eq!(backups.count(), count);
}

#[then(expr = "the file {string} is still on the USB drive")]
async fn file_still_on_the_drive(world: &mut World, name: String) {
    assert!(world.files_on_the_drive().contains(&name));
}

#[when("I download a backup from the dashboard")]
async fn download_backup(world: &mut World) {
    let (status, archive) = world.download("/api/backups/download").await;
    assert_eq!(status, 200);
    world.downloaded = Some(archive);
}

#[then("that backup holds the devices of the home")]
async fn backup_holds_devices(world: &mut World) {
    let unpacked = TempDir::new().unwrap();
    let names = unpack(world.downloaded.as_ref().unwrap(), unpacked.path());
    assert!(names.contains(&"manifest.json".to_owned()), "{names:?}");
    let database = unpacked.path().join("home-platform.db");
    let devices = adapter_sqlite::SqliteDevices::open(&database).unwrap();
    let devices = application::ports::DeviceRepository::all(&devices).unwrap();
    assert!(devices.iter().any(|device| device.name() == "Kitchen"));
}

#[then(expr = "that backup holds the folder {string}")]
async fn backup_holds_folder(world: &mut World, name: String) {
    let unpacked = TempDir::new().unwrap();
    let names = unpack(world.downloaded.as_ref().unwrap(), unpacked.path());
    let file = format!("folders/{name}/configuration.yaml");
    assert!(names.contains(&file), "{names:?}");
}

#[then(expr = "the dashboard shows the last backup was made on {word}")]
async fn shown_last_backup(world: &mut World, date: String) {
    while world.shown["backups"]["lastGood"] != date {
        world.next_update().await;
    }
}

#[then(
    expr = "the dashboard shows the last backup failed, and the last good one was made on {word}"
)]
async fn shown_failed_backup(world: &mut World, date: String) {
    while world.shown["backups"]["lastFailure"].is_null() {
        world.next_update().await;
    }
    assert_eq!(world.shown["backups"]["lastGood"], date);
}

#[then("the dashboard shows nightly backups are not set up")]
async fn shown_no_backups(world: &mut World) {
    assert_eq!(world.shown["backups"]["drive"], false);
}

/// What Zigbee2MQTT keeps once it has made a network: its key, among others.
const ZIGBEE2MQTT_CONFIGURATION: &str = "network_key: [1, 2, 3, 4]\n";

/// Makes a backup as an older or newer version of the home would.
fn backup_of(manifest: Value, database: &Path) -> Vec<u8> {
    let compressed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut archive = tar::Builder::new(compressed);
    let manifest = manifest.to_string().into_bytes();
    let mut header = tar::Header::new_gnu();
    header.set_size(manifest.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    archive
        .append_data(&mut header, "manifest.json", manifest.as_slice())
        .unwrap();
    archive
        .append_path_with_name(database, "home-platform.db")
        .unwrap();
    archive.into_inner().unwrap().finish().unwrap()
}

#[when("I restore that backup on a new home")]
async fn restore_on_a_new_home(world: &mut World) {
    world.stop_server().await;
    let new_card = TempDir::new().unwrap();
    for folder in &mut world.backup_folders {
        let name = folder.file_name().unwrap().to_owned();
        *folder = new_card.path().join(name);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("configuration.yaml"), "network_key: GENERATE\n").unwrap();
    }
    world.storage = Some(new_card);
    let archive = world.downloaded.take().expect("a backup");
    world
        .restore(&archive)
        .await
        .expect("the backup is restored");
}

#[when("I restore that backup")]
async fn restore_backup(world: &mut World) {
    let archive = world.downloaded.take().expect("a backup");
    world.restored = Some(world.restore(&archive).await);
}

#[then(expr = "the dashboard of the new home shows {string} as off")]
async fn new_home_shows_off(world: &mut World, name: String) {
    shown_as_off(world, name).await;
}

#[then(expr = "the dashboard of the new home shows {string} as on")]
async fn new_home_shows_on(world: &mut World, name: String) {
    shown_as_on(world, name).await;
}

#[then(expr = "the new home has the automation {string}")]
async fn new_home_has_automation(world: &mut World, sentence: String) {
    listed_automation(world, sentence).await;
}

#[then("the new home asks for the same household password")]
async fn same_password(world: &mut World) {
    world.enter("/api/access/setup", "another password").await;
    told_already_set_up(world).await;
    let session = world
        .enter("/api/access/login", "the household password")
        .await;
    assert!(session.is_some(), "{:?}", world.reply);
}

#[then(expr = "the folder {string} of the new home is the one in the backup")]
async fn folder_restored(world: &mut World, name: String) {
    let folder = world
        .backup_folders
        .iter()
        .find(|folder| folder.ends_with(&name))
        .expect("the folder is backed up");
    let configuration = fs::read_to_string(folder.join("configuration.yaml")).unwrap();
    assert_eq!(configuration, ZIGBEE2MQTT_CONFIGURATION);
}

#[given("I have a backup of another home")]
async fn backup_of_another_home(world: &mut World) {
    let other = TempDir::new().unwrap();
    let devices = adapter_sqlite::SqliteDevices::open(&other.path().join("home.db")).unwrap();
    let snapshot: adapter_backups::Snapshot =
        Box::new(move |file| devices.snapshot_into(file).map_err(|failed| failed.0));
    let archiver =
        adapter_backups::TarArchiver::new(snapshot, other.path().join("integration-data"), vec![]);
    let archive = application::ports::Archiver::archive(&archiver, std::time::SystemTime::now());
    world.downloaded = Some(archive.unwrap());
}

#[given("I have a backup made by a newer version of the home")]
async fn backup_from_a_newer_version(world: &mut World) {
    let newer = TempDir::new().unwrap();
    let database = newer.path().join("home.db");
    fs::write(&database, b"a database this version cannot read").unwrap();
    let manifest = json!({ "format": 1, "schema": 999, "madeAt": 1797897600 });
    world.downloaded = Some(backup_of(manifest, &database));
}

#[given("I have a backup whose end is cut off")]
async fn cut_off_backup(world: &mut World) {
    let (status, mut archive) = world.download("/api/backups/download").await;
    assert_eq!(status, 200);
    archive.truncate(archive.len() / 2);
    world.downloaded = Some(archive);
}

#[given(expr = "I have a backup made by an older version of the home, with a light {string}")]
async fn backup_from_an_older_version(world: &mut World, name: String) {
    let older = TempDir::new().unwrap();
    let database = older.path().join("home.db");
    let first_version = rusqlite::Connection::open(&database).unwrap();
    first_version
        .execute_batch(
            "CREATE TABLE devices (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                is_on INTEGER NOT NULL,
                brightness INTEGER,
                reported_at_ms INTEGER NOT NULL
            ) STRICT;
            PRAGMA user_version = 1;",
        )
        .unwrap();
    first_version
        .execute(
            "INSERT INTO devices VALUES (?1, ?2, 1, 40, 1797548000123)",
            [id(&name), name],
        )
        .unwrap();
    drop(first_version);
    let manifest = json!({ "format": 1, "schema": 1, "madeAt": 1797548000 });
    world.downloaded = Some(backup_of(manifest, &database));
}

#[then(expr = "the restore is refused with {string}")]
async fn restore_refused(world: &mut World, message: String) {
    let refused = world.restored.clone().expect("a restore").unwrap_err();
    assert!(refused.starts_with(&message), "{refused}");
}

#[then("a backup of the home as it was is on the USB drive")]
async fn saved_before_restoring(world: &mut World) {
    assert_eq!(world.restored, Some(Ok(())));
    let saved = world
        .files_on_the_drive()
        .into_iter()
        .find(|name| name.starts_with("before-restore-") && name.ends_with(".tar.gz"))
        .expect("the home as it was is saved");
    world.downloaded = Some(fs::read(world.backup_folder().join(saved)).unwrap());
    backup_holds_devices(world).await;
}

#[tokio::main]
async fn main() {
    World::cucumber()
        .fail_on_skipped()
        .run_and_exit(concat!(env!("CARGO_MANIFEST_DIR"), "/../../features"))
        .await;
}
