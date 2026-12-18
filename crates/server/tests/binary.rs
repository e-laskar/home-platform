//! Starts the real executable, as a user would, and calls its REST API.

use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
};
use tempfile::TempDir;

struct Server {
    process: Child,
    url: String,
    announced_storage: String,
    storage: TempDir,
}

impl Server {
    fn start() -> Self {
        let web = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/web");
        let storage = TempDir::new().unwrap();
        let mut process = Command::new(env!("CARGO_BIN_EXE_server"))
            .env("HOME_PLATFORM_ADDR", "127.0.0.1:0")
            .env("HOME_PLATFORM_WEB", web)
            .env("HOME_PLATFORM_DB", "home.db")
            .current_dir(storage.path())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = BufReader::new(process.stdout.take().unwrap()).lines();
        let mut next_line = || output.next().unwrap().unwrap();
        let announced_storage = next_line();
        let line = next_line();
        let url = line.strip_prefix("Listening on ");
        let url = url.expect("the server announces its address").to_owned();
        Self {
            process,
            url,
            announced_storage,
            storage,
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[test]
fn it_says_where_it_keeps_the_home() {
    let server = Server::start();

    let database = server.storage.path().join("home.db");
    let expected = format!("Keeping the home in {}", database.display());
    assert_eq!(server.announced_storage, expected);
}

#[tokio::test]
async fn it_lists_devices_and_serves_the_dashboard() {
    let server = Server::start();

    let response = reqwest::get(format!("{}/api/devices", server.url)).await;
    let mut devices: Value = response.unwrap().json().await.unwrap();
    for device in devices.as_array_mut().unwrap() {
        assert!(device["reportedAt"].take().as_u64().unwrap() > 0);
    }
    assert_eq!(
        devices,
        json!([
            { "id": "kitchen", "name": "Kitchen", "on": false, "brightness": null, "reportedAt": null },
            { "id": "living-room", "name": "Living room", "on": false, "brightness": 100, "reportedAt": null }
        ])
    );

    let page = reqwest::get(&server.url).await.unwrap();
    assert_eq!(page.text().await.unwrap().trim(), "dashboard");
}

#[tokio::test]
async fn it_rejects_a_command_for_an_unknown_device() {
    let server = Server::start();

    let response = reqwest::Client::new()
        .post(format!("{}/api/devices/attic/commands", server.url))
        .json(&json!({ "type": "turn_on" }))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), 404);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body, json!({ "message": "Unknown device attic" }));
}

#[tokio::test]
async fn it_rejects_dimming_a_light_that_cannot_be_dimmed() {
    let server = Server::start();

    let response = reqwest::Client::new()
        .post(format!("{}/api/devices/kitchen/commands", server.url))
        .json(&json!({ "type": "set_brightness", "percent": 40 }))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    let message = "Kitchen does not support this command";
    assert_eq!(body, json!({ "message": message }));
}

#[tokio::test]
async fn it_answers_only_to_its_own_addresses() {
    let server = Server::start();
    let port = server.url.rsplit_once(':').unwrap().1;
    let status = |host: String, path: &'static str| {
        let url = format!("{}{path}", server.url);
        async move {
            let request = reqwest::Client::new().get(url).header("host", host);
            request.send().await.unwrap().status()
        }
    };

    for path in ["/api/devices", "/"] {
        assert_eq!(status(format!("evil.example:{port}"), path).await, 403);
        assert_eq!(status(format!("localhost:{port}"), path).await, 200);
    }
}

#[tokio::test]
async fn it_checks_the_device_before_the_brightness() {
    let server = Server::start();
    let dim_to_150 = |id: &'static str| {
        let url = format!("{}/api/devices/{id}/commands", server.url);
        async move {
            let request = reqwest::Client::new().post(url);
            let body = json!({ "type": "set_brightness", "percent": 150 });
            let response = request.json(&body).send().await.unwrap();
            let status = response.status().as_u16();
            (status, response.json::<Value>().await.unwrap())
        }
    };

    let unknown = json!({ "message": "Unknown device attic" });
    assert_eq!(dim_to_150("attic").await, (404, unknown));
    let not_dimmable = json!({ "message": "Kitchen does not support this command" });
    assert_eq!(dim_to_150("kitchen").await, (422, not_dimmable));
    let out_of_range = json!({ "message": "Brightness must be between 1% and 100%" });
    assert_eq!(dim_to_150("living-room").await, (422, out_of_range));
}

#[tokio::test]
async fn it_explains_a_command_it_does_not_understand() {
    let server = Server::start();
    let url = format!("{}/api/devices/living-room/commands", server.url);
    let send = |body: &'static str| {
        let request = reqwest::Client::new().post(&url);
        let request = request
            .header("content-type", "application/json")
            .body(body);
        async move {
            let response = request.send().await.unwrap();
            let status = response.status().as_u16();
            (status, response.json::<Value>().await.ok())
        }
    };

    let message = Some(json!({ "message": "This command is not understood" }));
    let fractional = r#"{"type":"set_brightness","percent":40.5}"#;
    assert_eq!(send(fractional).await, (422, message.clone()));
    assert_eq!(send(r#"{"type":"explode"}"#).await, (422, message.clone()));
    assert_eq!(send("not json").await, (400, message));
}

#[test]
fn it_stops_with_the_reason_when_the_database_cannot_be_opened() {
    let storage = TempDir::new().unwrap();
    let unreachable = storage.path().join("missing-folder").join("home.db");

    let output = Command::new(env!("CARGO_BIN_EXE_server"))
        .env("HOME_PLATFORM_ADDR", "127.0.0.1:0")
        .env("HOME_PLATFORM_DB", &unreachable)
        .output()
        .unwrap();

    assert!(!output.status.success());
    let expected = format!(
        "Storage failed: unable to open database file: {}\n",
        unreachable.display()
    );
    assert_eq!(String::from_utf8_lossy(&output.stderr), expected);
}
