//! Starts the real executable in a container, with the system libraries it was built against, and calls its REST API.

use serde_json::{Value, json};
use std::{path::Path, process::Command, time::Duration};
use testcontainers::{
    ContainerAsync, ContainerRequest, GenericBuildableImage, GenericImage, ImageExt,
    core::{ExecCommand, IntoContainerPort, WaitFor, wait::ExitWaitStrategy},
    runners::{AsyncBuilder, AsyncRunner},
};
use tokio::sync::OnceCell;

const PORT: u16 = 8080;
const BINARY: &str = env!("CARGO_BIN_EXE_server");
const SIMULATED: &str = env!("CARGO_BIN_EXE_simulated");

async fn empty_image() -> GenericImage {
    static IMAGE: OnceCell<GenericImage> = OnceCell::const_new();
    let build = || async {
        GenericBuildableImage::new("home-platform-server", "test")
            .with_dockerfile_string(
                r#"FROM scratch
WORKDIR /tmp
WORKDIR /data
ENV HOME_PLATFORM_ADDR=0.0.0.0:8080 HOME_PLATFORM_WEB=/web HOME_PLATFORM_DB=home.db
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/server"]
"#,
            )
            .build_image()
            .await
            .expect("the server image builds")
    };
    IMAGE.get_or_init(build).await.clone()
}

fn host_libraries_of(binary: &str) -> Vec<String> {
    let ldd = Command::new("ldd")
        .arg(binary)
        .output()
        .expect("these tests need Linux, where ldd lists the libraries");
    let listing = String::from_utf8(ldd.stdout).unwrap();
    let paths = listing
        .split_whitespace()
        .filter(|word| word.starts_with('/'));
    paths.map(str::to_owned).collect()
}

fn with_the_built_server(image: GenericImage) -> ContainerRequest<GenericImage> {
    let libraries = host_libraries_of(BINARY);
    let folders: Vec<_> = libraries
        .iter()
        .filter_map(|library| Path::new(library).parent()?.to_str())
        .collect();
    let web = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/web");
    let request = image
        .with_copy_to("/usr/local/bin/server", Path::new(BINARY).to_owned())
        .with_copy_to(
            "/data/integrations/simulated",
            Path::new(SIMULATED).to_owned(),
        )
        .with_copy_to("/web", Path::new(web).to_owned())
        .with_env_var("LD_LIBRARY_PATH", folders.join(":"));
    libraries.iter().fold(request, |request, library| {
        request.with_copy_to(library.as_str(), Path::new(library).to_owned())
    })
}

async fn logged_in(url: &str) -> reqwest::Client {
    let response = reqwest::Client::new()
        .post(format!("{url}/api/access/setup"))
        .json(&json!({ "password": "the household password" }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 204);
    let cookie = response.headers()["set-cookie"].to_str().unwrap();
    let session = cookie.split(';').next().unwrap().parse().unwrap();
    let headers = reqwest::header::HeaderMap::from_iter([(reqwest::header::COOKIE, session)]);
    reqwest::Client::builder()
        .default_headers(headers)
        .build()
        .unwrap()
}

struct Server {
    container: ContainerAsync<GenericImage>,
    url: String,
    client: reqwest::Client,
}

impl Server {
    async fn start() -> Self {
        let image = empty_image()
            .await
            .with_wait_for(WaitFor::message_on_stdout("Listening on"))
            .with_exposed_port(PORT.tcp());
        let container = with_the_built_server(image)
            .start()
            .await
            .expect("the server container starts");
        let port = container.get_host_port_ipv4(PORT).await.unwrap();
        let url = format!("http://127.0.0.1:{port}");
        let client = logged_in(&url).await;
        let server = Self {
            container,
            url,
            client,
        };
        server.wait_for_the_simulated_devices().await;
        server
    }

    async fn wait_for_the_simulated_devices(&self) {
        let devices = format!("{}/api/devices", self.url);
        let announced = async {
            while !self
                .client
                .get(&devices)
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap()
                .contains("hall-button")
            {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        if tokio::time::timeout(Duration::from_secs(10), announced)
            .await
            .is_err()
        {
            let stderr = self.container.stderr_to_vec().await.unwrap();
            let stderr = String::from_utf8_lossy(&stderr);
            panic!("the simulated integration did not announce its devices:\n{stderr}");
        }
    }

    async fn output(&self) -> String {
        let stdout = self.container.stdout_to_vec().await.unwrap();
        String::from_utf8(stdout).unwrap()
    }
}

#[tokio::test]
async fn it_says_where_it_keeps_the_home() {
    let server = Server::start().await;

    let output = server.output().await;
    assert_eq!(
        output.lines().next(),
        Some("Keeping the home in /data/home.db")
    );
}

#[tokio::test]
async fn it_lists_devices_and_serves_the_dashboard() {
    let server = Server::start().await;

    let response = server
        .client
        .get(format!("{}/api/devices", server.url))
        .send()
        .await;
    let mut devices: Value = response.unwrap().json().await.unwrap();
    let devices_shown = devices.as_array_mut().unwrap().iter_mut();
    for controlled in devices_shown.filter(|device| device.get("reportedAt").is_some()) {
        assert!(controlled["reportedAt"].take().as_u64().unwrap() > 0);
    }
    assert_eq!(
        devices,
        json!([
            {
                "id": "bedroom", "name": "Bedroom", "kind": "climate",
                "levels": { "temperature": null, "humidity": null }
            },
            { "id": "coffee-machine", "name": "Coffee machine", "kind": "plug", "on": false, "reportedAt": null },
            {
                "id": "front-door", "name": "Front door", "kind": "contact", "lastReading": null,
                "levels": { "battery": null }
            },
            { "id": "hall-button", "name": "Hall button", "kind": "button", "lastPress": null },
            { "id": "hall-switch", "name": "Hall switch", "kind": "button", "lastPress": null,
              "buttons": ["On", "Up", "Down", "Off"] },
            {
                "id": "hallway", "name": "Hallway", "kind": "motion", "lastReading": null,
                "levels": { "battery": null }
            },
            {
                "id": "heating", "name": "Heating", "kind": "thermostat", "target": 19.0, "reportedAt": null,
                "levels": { "temperature": null }
            },
            { "id": "kitchen", "name": "Kitchen", "kind": "light", "on": false, "brightness": null, "white": null, "reportedAt": null },
            { "id": "living-room", "name": "Living room", "kind": "light", "on": false, "brightness": 100,
              "white": { "kelvin": 4000, "warmest": 2200, "coolest": 6500 }, "reportedAt": null },
            { "id": "shutters", "name": "Shutters", "kind": "cover", "open": false, "position": 0, "reportedAt": null }
        ])
    );

    let page = reqwest::get(&server.url).await.unwrap();
    assert_eq!(page.text().await.unwrap().trim(), "dashboard");
}

#[tokio::test]
async fn it_rejects_a_command_for_an_unknown_device() {
    let server = Server::start().await;

    let response = server
        .client
        .clone()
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
    let server = Server::start().await;

    let response = server
        .client
        .clone()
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
    let server = Server::start().await;
    let port = server.url.rsplit_once(':').unwrap().1;
    let status = |host: String, path: &'static str| {
        let url = format!("{}{path}", server.url);
        let client = server.client.clone();
        async move {
            let request = client.get(url).header("host", host);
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
    let server = Server::start().await;
    let dim_to_150 = |id: &'static str| {
        let url = format!("{}/api/devices/{id}/commands", server.url);
        let client = server.client.clone();
        async move {
            let request = client.post(url);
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
    let server = Server::start().await;
    let url = format!("{}/api/devices/living-room/commands", server.url);
    let send = |body: &'static str| {
        let request = server.client.post(&url);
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

#[tokio::test]
async fn it_stops_with_the_reason_when_the_database_cannot_be_opened() {
    let unreachable = "/data/missing-folder/home.db";

    let image = empty_image()
        .await
        .with_wait_for(WaitFor::exit(ExitWaitStrategy::new().with_exit_code(1)));
    let container = with_the_built_server(image)
        .with_env_var("HOME_PLATFORM_DB", unreachable)
        .start()
        .await
        .expect("the server container runs");

    let stderr = container.stderr_to_vec().await.unwrap();
    let expected = format!("Storage failed: unable to open database file: {unreachable}\n");
    assert_eq!(String::from_utf8(stderr).unwrap(), expected);
}

#[tokio::test]
async fn it_says_how_long_it_keeps_the_history() {
    let server = Server::start().await;

    let output = server.output().await;
    assert_eq!(output.lines().nth(1), Some("Keeping 30 days of history"));
}

#[tokio::test]
async fn it_passes_on_why_an_integration_cannot_simulate_an_action() {
    let server = Server::start().await;

    let response = server
        .client
        .clone()
        .post(format!("{}/api/simulator/kitchen", server.url))
        .json(&json!({ "type": "fly" }))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status().as_u16(), 422);
    let expected = json!({ "message": "kitchen cannot simulate fly" });
    assert_eq!(response.json::<Value>().await.unwrap(), expected);
}

#[tokio::test]
async fn it_asks_for_a_login_and_forgets_its_password_when_told() {
    let server = Server::start().await;
    let devices = format!("{}/api/devices", server.url);

    let stranger = reqwest::get(&devices).await.unwrap();
    assert_eq!(stranger.status().as_u16(), 401);
    let forgot = server
        .container
        .exec(ExecCommand::new([
            "/usr/local/bin/server",
            "forget-password",
        ]))
        .await
        .unwrap()
        .stdout_to_vec()
        .await
        .unwrap();
    assert_eq!(
        String::from_utf8(forgot).unwrap(),
        "The home forgot its password: choose a new one in the dashboard\n"
    );

    let after = server.client.get(&devices).send().await.unwrap();
    assert_eq!(after.status().as_u16(), 401);
    logged_in(&server.url).await;
}

#[tokio::test]
async fn it_says_which_integrations_it_runs() {
    let server = Server::start().await;

    let output = server.output().await;
    let lines: Vec<_> = output.lines().collect();
    assert!(
        lines.contains(&"Running the integration simulated"),
        "{output}"
    );
    assert!(
        lines.contains(&"No nightly backups: set HOME_PLATFORM_BACKUPS to a folder on a USB drive"),
        "{output}"
    );
}

#[tokio::test]
async fn it_keeps_the_history_for_the_days_it_is_told() {
    let image = empty_image()
        .await
        .with_wait_for(WaitFor::message_on_stdout("Listening on"));
    let container = with_the_built_server(image)
        .with_env_var("HOME_PLATFORM_HISTORY_DAYS", "7")
        .start()
        .await
        .expect("the server container starts");

    let stdout = String::from_utf8(container.stdout_to_vec().await.unwrap()).unwrap();
    assert_eq!(stdout.lines().nth(1), Some("Keeping 7 days of history"));
}

#[tokio::test]
async fn it_stops_with_the_reason_when_the_days_of_history_are_not_understood() {
    for days in ["0", "3651", "a month"] {
        let image = empty_image()
            .await
            .with_wait_for(WaitFor::exit(ExitWaitStrategy::new().with_exit_code(1)));
        let container = with_the_built_server(image)
            .with_env_var("HOME_PLATFORM_HISTORY_DAYS", days)
            .start()
            .await
            .expect("the server container runs");

        let stderr = String::from_utf8(container.stderr_to_vec().await.unwrap()).unwrap();
        let expected = "HOME_PLATFORM_HISTORY_DAYS: History must be kept between 1 and 3650 days\n";
        assert_eq!(stderr, expected, "with {days}");
    }
}

#[tokio::test]
async fn it_stops_with_the_reason_when_the_address_of_alerts_is_not_understood() {
    let image = empty_image()
        .await
        .with_wait_for(WaitFor::exit(ExitWaitStrategy::new().with_exit_code(1)));
    let container = with_the_built_server(image)
        .with_env_var("HOME_PLATFORM_ALERTS", "my-home")
        .start()
        .await
        .expect("the server container runs");

    let stderr = String::from_utf8(container.stderr_to_vec().await.unwrap()).unwrap();
    let expected = "HOME_PLATFORM_ALERTS: \
        it must be a server and a topic, such as https://ntfy.sh/my-home\n";
    assert_eq!(stderr, expected);
}

#[tokio::test]
async fn it_stops_with_the_reason_when_the_sandbox_setting_is_not_understood() {
    let image = empty_image()
        .await
        .with_wait_for(WaitFor::exit(ExitWaitStrategy::new().with_exit_code(1)));
    let container = with_the_built_server(image)
        .with_env_var("HOME_PLATFORM_SANDBOX", "maybe")
        .start()
        .await
        .expect("the server container runs");

    let stderr = String::from_utf8(container.stderr_to_vec().await.unwrap()).unwrap();
    assert_eq!(stderr, "HOME_PLATFORM_SANDBOX is on or off, not maybe\n");
}

#[tokio::test]
async fn it_explains_a_history_query_it_does_not_understand() {
    let server = Server::start().await;
    let ask = |query: &'static str| {
        let url = format!("{}/api/history{query}", server.url);
        let client = server.client.clone();
        async move {
            let response = client.get(url).send().await.unwrap();
            let status = response.status().as_u16();
            (status, response.json::<Value>().await.unwrap())
        }
    };

    let (status, history) = ask("").await;
    assert_eq!(
        (status, history["entries"].as_array().map(Vec::len)),
        (200, Some(0))
    );
    let not_understood = json!({ "message": "This history query is not understood" });
    assert_eq!(ask("?before=yesterday").await, (400, not_understood));
    let unknown = json!({ "message": "Unknown device cellar" });
    assert_eq!(ask("?device=cellar").await, (404, unknown));
    let too_many = json!({ "message": "A page of history has between 1 and 200 entries" });
    assert_eq!(ask("?limit=500").await, (422, too_many));
}

#[tokio::test]
async fn it_explains_a_name_it_does_not_understand() {
    let server = Server::start().await;
    let url = format!("{}/api/devices/kitchen/name", server.url);
    let send = |body: &'static str| {
        let request = server.client.put(&url);
        let request = request
            .header("content-type", "application/json")
            .body(body);
        async move {
            let response = request.send().await.unwrap();
            let status = response.status().as_u16();
            (status, response.json::<Value>().await.ok())
        }
    };

    let message = Some(json!({ "message": "This name is not understood" }));
    assert_eq!(send(r#"{"name":42}"#).await, (422, message.clone()));
    assert_eq!(send("not json").await, (400, message));
}

#[tokio::test]
async fn it_explains_an_automation_it_does_not_understand_or_does_not_know() {
    let server = Server::start().await;
    let client = server.client.clone();
    let post = |body: &'static str| {
        let request = client
            .post(format!("{}/api/automations", server.url))
            .header("content-type", "application/json")
            .body(body);
        async move {
            let response = request.send().await.unwrap();
            (
                response.status().as_u16(),
                response.json::<Value>().await.ok(),
            )
        }
    };

    let not_understood = Some(json!({ "message": "This automation is not understood" }));
    let triple_press = r#"{"name":"Hall light",
        "triggers":[{"type":"press","device":"hall-button","press":"triple"}],
        "action":{"devices":["kitchen"],"command":{"type":"turn_on"}}}"#;
    assert_eq!(post(triple_press).await, (422, not_understood.clone()));
    assert_eq!(post("not json").await, (400, not_understood));

    let removed = client
        .delete(format!("{}/api/automations/7", server.url))
        .send()
        .await
        .unwrap();
    assert_eq!(removed.status().as_u16(), 404);
    let unknown = json!({ "message": "Unknown automation 7" });
    assert_eq!(removed.json::<Value>().await.unwrap(), unknown);
}

#[tokio::test]
async fn it_explains_a_place_it_does_not_understand() {
    let server = Server::start().await;
    let client = server.client.clone();
    let put = |body: &'static str| {
        let request = client
            .put(format!("{}/api/place", server.url))
            .header("content-type", "application/json")
            .body(body);
        async move {
            let response = request.send().await.unwrap();
            (
                response.status().as_u16(),
                response.json::<Value>().await.ok(),
            )
        }
    };

    let not_understood = Some(json!({ "message": "This place is not understood" }));
    let latitude_in_words = r#"{"latitude":"north","longitude":2.3522,"timeZone":"Europe/Paris"}"#;
    assert_eq!(put(latitude_in_words).await, (422, not_understood.clone()));
    assert_eq!(put("not json").await, (400, not_understood));
}
