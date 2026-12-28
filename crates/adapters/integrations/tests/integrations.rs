use adapter_integrations::{Integrations, Launch, Report, Timing, Unsimulated};
use application::{
    Announced, Announcement,
    ports::{DeviceGateway, NoResponse},
};
use domain::{
    Brightness, ButtonName, ColorTemperature, Command, CoverValue, DeviceId, Level, LightValue,
    Measure, OnOff, Position, Press, Reading, Sense, Setting, Target, White, WhiteTones,
};
use serde_json::json;
use std::{collections::BTreeMap, fs, os::unix::fs::PermissionsExt, path::Path, time::Duration};
use tempfile::TempDir;
use tokio::{
    sync::mpsc::{UnboundedReceiver, unbounded_channel},
    time::timeout,
};

const PATIENCE: Duration = Duration::from_secs(5);
const QUICK: Timing = Timing {
    answer: Duration::from_millis(300),
    restart: Duration::from_millis(100),
};

const PRELUDE: &str = r#"#!/usr/bin/env python3
import json, sys
def send(message):
    sys.stdout.write(json.dumps(message) + "\n")
    sys.stdout.flush()
def light(id, name, on, brightness=None):
    return {"id": id, "name": name, "kind": "light", "state": {"on": on, "brightness": brightness}}
def button(id, name):
    return {"id": id, "name": name, "kind": "button"}
def messages():
    for line in sys.stdin:
        yield json.loads(line)
"#;

fn install(folder: &Path, name: &str, body: &str) {
    let path = folder.join(name);
    fs::write(&path, format!("{PRELUDE}{body}")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn started(folder: &Path, timing: Timing) -> (Integrations, UnboundedReceiver<Report>) {
    started_with(folder, timing, Launch::Unsandboxed)
}

fn started_with(
    folder: &Path,
    timing: Timing,
    launch: Launch,
) -> (Integrations, UnboundedReceiver<Report>) {
    let (reports, received) = unbounded_channel();
    let data = folder.join("data");
    let integrations = Integrations::start(folder, &data, timing, launch, move |report| {
        let _ = reports.send(report);
    });
    (integrations, received)
}

const LAUNCHER: &str = r#"#!/usr/bin/env python3
import json, os, sys
confinement = json.loads(sys.argv[2])
with open(os.path.join(confinement["data"], "launched.json"), "w") as launched:
    json.dump({"argument": sys.argv[1], "confinement": confinement}, launched)
os.chdir(confinement["data"])
os.execv(confinement["program"], [confinement["program"]])
"#;

fn launcher_in(folder: &Path) -> Launch {
    let launcher = folder.join("launcher");
    fs::write(&launcher, LAUNCHER).unwrap();
    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o755)).unwrap();
    Launch::Sandboxed { launcher }
}

async fn next(reports: &mut UnboundedReceiver<Report>) -> Report {
    timeout(PATIENCE, reports.recv())
        .await
        .expect("a report in time")
        .expect("reports go on")
}

fn id(name: &str) -> DeviceId {
    DeviceId::new(name)
}

fn value(on_off: OnOff, percent: Option<i64>) -> Setting {
    let brightness = percent.map(|percent| Brightness::new(percent).unwrap());
    Setting::Light(LightValue {
        on_off,
        brightness,
        white: None,
    })
}

fn announced_light(device: &str, name: &str, value: Setting) -> Report {
    Report::Announced(Announcement {
        levels: BTreeMap::new(),
        id: id(device),
        name: name.into(),
        kind: Announced::Controlled(value),
    })
}

fn announced_button(device: &str, name: &str) -> Report {
    Report::Announced(Announcement {
        levels: BTreeMap::new(),
        id: id(device),
        name: name.into(),
        kind: Announced::Button(vec![]),
    })
}

const LIGHTS: &str = r#"
lights = {"porch": {"on": False, "brightness": None}, "attic": {"on": True, "brightness": 40}}
send({"type": "hello", "devices": [light("porch", "Porch", False), light("attic", "Attic", True, 40)]})
for message in messages():
    if message["type"] == "command":
        state = lights[message["device"]]
        command = message["command"]
        if command["type"] == "set_brightness":
            state.update(on=True, brightness=command["percent"])
        else:
            state["on"] = command["type"] == "turn_on"
        send({"id": message["id"], "type": "confirmed", "state": state})
    elif message["type"] == "simulate":
        if message["action"]["type"] == "switch_at_wall":
            send({"id": message["id"], "type": "done"})
            send({"type": "state", "device": message["device"], "state": {"on": message["action"]["on"], "brightness": None}})
        else:
            send({"id": message["id"], "type": "failed", "reason": "Attic cannot do that"})
"#;

#[tokio::test]
async fn the_executables_of_the_folder_are_started_in_order_and_announce_their_devices() {
    let folder = TempDir::new().unwrap();
    install(folder.path(), "lights", LIGHTS);
    install(
        folder.path(),
        "buttons",
        r#"send({"type": "hello", "devices": [button("gate", "Gate")]})
for message in messages(): pass
"#,
    );
    fs::write(folder.path().join("notes.txt"), "not a program").unwrap();
    fs::create_dir(folder.path().join("a-folder")).unwrap();

    let (integrations, mut reports) = started(folder.path(), QUICK);

    assert_eq!(integrations.names(), ["buttons", "lights"]);
    let mut announced = vec![
        next(&mut reports).await,
        next(&mut reports).await,
        next(&mut reports).await,
    ];
    announced.sort_by_key(|report| format!("{report:?}"));
    assert_eq!(
        announced,
        [
            announced_light("attic", "Attic", value(OnOff::On, Some(40))),
            announced_button("gate", "Gate"),
            announced_light("porch", "Porch", value(OnOff::Off, None)),
        ]
    );
    for device in ["gate", "attic", "porch"] {
        assert!(integrations.owns(&id(device)), "{device}");
    }
    assert!(!integrations.owns(&id("kitchen")));
}

#[tokio::test]
async fn each_integration_runs_in_a_data_folder_of_its_own_kept_across_starts() {
    let folder = TempDir::new().unwrap();
    install(
        folder.path(),
        "keeper",
        r#"import os
with open("kept.txt", "a") as kept:
    kept.write(os.path.basename(os.getcwd()) + "\n")
send({"type": "hello", "devices": [light("porch", "Porch", False)]})
"#,
    );
    let (_integrations, mut reports) = started(folder.path(), QUICK);

    next(&mut reports).await;
    next(&mut reports).await;

    let kept = fs::read_to_string(folder.path().join("data/keeper/kept.txt")).unwrap();
    assert!(kept.starts_with("keeper\nkeeper\n"), "{kept}");
}

#[tokio::test]
async fn sandboxed_integrations_are_started_by_the_launcher_with_their_confinement() {
    let tools = TempDir::new().unwrap();
    let folder = TempDir::new().unwrap();
    install(folder.path(), "lights", LIGHTS);
    fs::write(
        folder.path().join("lights.permissions.json"),
        r#"{"connect": [1883], "read": ["/dev/ttyACM0"]}"#,
    )
    .unwrap();

    let (_integrations, mut reports) =
        started_with(folder.path(), QUICK, launcher_in(tools.path()));

    next(&mut reports).await;
    let launched = fs::read_to_string(folder.path().join("data/lights/launched.json")).unwrap();
    let launched: serde_json::Value = serde_json::from_str(&launched).unwrap();
    assert_eq!(
        launched,
        json!({
            "argument": "sandbox",
            "confinement": {
                "program": folder.path().join("lights"),
                "data": folder.path().join("data/lights"),
                "read": ["/dev/ttyACM0"],
                "connect": [1883],
            }
        })
    );
}

#[tokio::test]
async fn an_integration_whose_permissions_are_not_understood_is_not_started() {
    let tools = TempDir::new().unwrap();
    let folder = TempDir::new().unwrap();
    install(folder.path(), "lights", LIGHTS);
    install(
        folder.path(),
        "gate",
        r#"send({"type": "hello", "devices": [button("gate", "Gate")]})
for message in messages(): pass
"#,
    );
    fs::write(folder.path().join("gate.permissions.json"), "everything").unwrap();

    let (integrations, mut reports) = started_with(folder.path(), QUICK, launcher_in(tools.path()));

    next(&mut reports).await;
    next(&mut reports).await;
    tokio::time::sleep(QUICK.restart * 3).await;
    assert!(integrations.owns(&id("porch")));
    assert!(!integrations.owns(&id("gate")));
    assert!(!folder.path().join("data/gate/launched.json").exists());
}

#[tokio::test]
async fn a_folder_that_does_not_exist_runs_nothing() {
    let folder = TempDir::new().unwrap();

    let (integrations, _) = started(&folder.path().join("missing"), QUICK);

    assert!(integrations.names().is_empty());
}

#[tokio::test]
async fn a_command_reaches_the_integration_of_its_device_and_gets_the_confirmed_state() {
    let folder = TempDir::new().unwrap();
    install(folder.path(), "lights", LIGHTS);
    let (integrations, mut reports) = started(folder.path(), QUICK);
    next(&mut reports).await;
    next(&mut reports).await;

    let dimmed = integrations
        .send(
            &id("attic"),
            Command::SetBrightness(Brightness::new(70).unwrap()),
        )
        .await;
    let turned_on = integrations.send(&id("porch"), Command::TurnOn).await;
    let turned_off = integrations.send(&id("porch"), Command::TurnOff).await;

    assert_eq!(dimmed, Ok(value(OnOff::On, Some(70))));
    assert_eq!(turned_on, Ok(value(OnOff::On, None)));
    assert_eq!(turned_off, Ok(value(OnOff::Off, None)));
    let unknown = integrations.send(&id("kitchen"), Command::TurnOn).await;
    assert_eq!(unknown, Err(NoResponse));
}

#[tokio::test]
async fn reports_of_its_own_devices_are_passed_on_and_others_are_ignored() {
    let folder = TempDir::new().unwrap();
    install(
        folder.path(),
        "reporter",
        r#"send({"type": "hello", "devices": [light("porch", "Porch", False), button("gate", "Gate")]})
send({"type": "state", "device": "kitchen", "state": {"on": True, "brightness": None}})
send({"type": "pressed", "device": "doorbell", "press": "short"})
send({"type": "state", "device": "porch", "state": {"on": True, "brightness": None}})
for press in ["short", "double", "long"]:
    send({"type": "pressed", "device": "gate", "press": press})
for message in messages(): pass
"#,
    );

    let (_integrations, mut reports) = started(folder.path(), QUICK);
    next(&mut reports).await;
    next(&mut reports).await;

    assert_eq!(
        next(&mut reports).await,
        Report::State(id("porch"), value(OnOff::On, None))
    );
    for press in [Press::Short, Press::Double, Press::Long] {
        assert_eq!(
            next(&mut reports).await,
            Report::Pressed(id("gate"), None, press)
        );
    }
}

#[tokio::test]
async fn sensors_are_announced_with_what_is_known_and_report_their_readings() {
    let folder = TempDir::new().unwrap();
    install(
        folder.path(),
        "sensors",
        r#"send({"type": "hello", "devices": [
    {"id": "door", "name": "Door", "kind": "contact", "reading": "closed"},
    {"id": "odd", "name": "Odd", "kind": "contact", "reading": "motion"},
    {"id": "odder", "name": "Odder", "kind": "motion", "reading": "open"},
    {"id": "hallway", "name": "Hallway", "kind": "motion", "reading": None}]})
send({"type": "sensed", "device": "attic", "reading": "open"})
for device, reading in [("door", "open"), ("door", "closed"), ("hallway", "motion"), ("hallway", "no_motion")]:
    send({"type": "sensed", "device": device, "reading": reading})
for message in messages(): pass
"#,
    );
    let announced = |device: &str, name: &str, sense, reading| {
        Report::Announced(Announcement {
            levels: BTreeMap::new(),
            id: id(device),
            name: name.into(),
            kind: Announced::Sensor { sense, reading },
        })
    };

    let (_integrations, mut reports) = started(folder.path(), QUICK);

    for expected in [
        announced("door", "Door", Sense::Contact, Some(Reading::Closed)),
        announced("hallway", "Hallway", Sense::Motion, None),
        Report::Sensed(id("door"), Reading::Open),
        Report::Sensed(id("door"), Reading::Closed),
        Report::Sensed(id("hallway"), Reading::Motion),
        Report::Sensed(id("hallway"), Reading::NoMotion),
    ] {
        assert_eq!(next(&mut reports).await, expected);
    }
}

#[tokio::test]
async fn levels_are_announced_with_what_is_known_and_reported() {
    let folder = TempDir::new().unwrap();
    install(
        folder.path(),
        "climate",
        r#"send({"type": "hello", "devices": [
    {"id": "bedroom", "name": "Bedroom", "kind": "climate", "levels": {"temperature": 21.5, "humidity": None}},
    {"id": "odd", "name": "Odd", "kind": "climate", "levels": {"pressure": 3}},
    {"id": "odder", "name": "Odder", "kind": "climate", "levels": {"humidity": 101}},
    {"id": "gate", "name": "Gate", "kind": "button", "levels": {"battery": 90}}]})
send({"type": "measured", "device": "attic", "levels": {"temperature": 1}})
send({"type": "measured", "device": "bedroom", "levels": {"pressure": 1}})
send({"type": "measured", "device": "bedroom", "levels": {"humidity": 101}})
send({"type": "measured", "device": "bedroom", "levels": {"temperature": 22, "humidity": 45.5}})
for message in messages(): pass
"#,
    );
    let level = |measure, value| Level::new(measure, value).unwrap();
    let announced = |device: &str, name: &str, kind, levels: &[(Measure, Option<Level>)]| {
        Report::Announced(Announcement {
            levels: levels.iter().copied().collect(),
            id: id(device),
            name: name.into(),
            kind,
        })
    };

    let (_integrations, mut reports) = started(folder.path(), QUICK);

    let temperature = level(Measure::Temperature, 21.5);
    let battery = level(Measure::Battery, 90.0);
    for expected in [
        announced(
            "bedroom",
            "Bedroom",
            Announced::Climate,
            &[
                (Measure::Temperature, Some(temperature)),
                (Measure::Humidity, None),
            ],
        ),
        announced(
            "gate",
            "Gate",
            Announced::Button(vec![]),
            &[(Measure::Battery, Some(battery))],
        ),
        Report::Measured(
            id("bedroom"),
            vec![
                level(Measure::Humidity, 45.5),
                level(Measure::Temperature, 22.0),
            ],
        ),
    ] {
        assert_eq!(next(&mut reports).await, expected);
    }
}

#[tokio::test]
async fn what_is_not_understood_is_ignored_and_the_integration_goes_on() {
    let folder = TempDir::new().unwrap();
    install(
        folder.path(),
        "sloppy",
        r#"print("starting up", flush=True)
send({"type": "hello", "devices": [light("porch", "Porch", False), light("bad", "Bad", True, 0)]})
send({"type": "state", "device": "porch", "state": {"on": True, "brightness": 101}})
send({"type": "weather", "sunny": True})
send({"id": 999, "type": "done"})
for message in messages():
    if message["type"] == "command":
        print("{not json", flush=True)
        send({"id": message["id"], "type": "confirmed", "state": {"on": True, "brightness": None}})
"#,
    );
    let (integrations, mut reports) = started(folder.path(), QUICK);

    assert_eq!(
        next(&mut reports).await,
        announced_light("porch", "Porch", value(OnOff::Off, None))
    );
    let turned_on = integrations.send(&id("porch"), Command::TurnOn).await;

    assert_eq!(turned_on, Ok(value(OnOff::On, None)));
    assert!(!integrations.owns(&id("bad")));
    assert!(reports.try_recv().is_err());
}

#[tokio::test]
async fn a_command_failed_or_not_answered_in_time_did_not_get_a_response() {
    let folder = TempDir::new().unwrap();
    install(
        folder.path(),
        "unreliable",
        r#"send({"type": "hello", "devices": [light("porch", "Porch", False), light("attic", "Attic", False)]})
for message in messages():
    if message["device"] == "porch":
        send({"id": message["id"], "type": "failed", "reason": "Porch did not answer"})
"#,
    );
    let (integrations, mut reports) = started(folder.path(), QUICK);
    next(&mut reports).await;
    next(&mut reports).await;

    let failed = integrations.send(&id("porch"), Command::TurnOn).await;
    let unanswered = timeout(PATIENCE, integrations.send(&id("attic"), Command::TurnOn)).await;

    assert_eq!(failed, Err(NoResponse));
    assert_eq!(unanswered, Ok(Err(NoResponse)));
}

#[tokio::test]
async fn answers_may_come_in_any_order() {
    let folder = TempDir::new().unwrap();
    install(
        folder.path(),
        "backwards",
        r#"send({"type": "hello", "devices": [light("porch", "Porch", False), light("attic", "Attic", False)]})
waiting = []
for message in messages():
    waiting.append(message)
    if len(waiting) == 2:
        for asked in reversed(waiting):
            on = asked["device"] == "porch"
            send({"id": asked["id"], "type": "confirmed", "state": {"on": on, "brightness": None}})
        waiting = []
"#,
    );
    let (integrations, mut reports) = started(folder.path(), QUICK);
    next(&mut reports).await;
    next(&mut reports).await;

    let (porch, attic) = (id("porch"), id("attic"));
    let (porch, attic) = tokio::join!(
        integrations.send(&porch, Command::TurnOn),
        integrations.send(&attic, Command::TurnOn)
    );

    assert_eq!(porch, Ok(value(OnOff::On, None)));
    assert_eq!(attic, Ok(value(OnOff::Off, None)));
}

#[tokio::test]
async fn an_integration_may_announce_more_devices_at_any_time() {
    let folder = TempDir::new().unwrap();
    install(
        folder.path(),
        "pairing",
        r#"send({"type": "hello", "devices": [light("porch", "Porch", False)]})
for message in messages():
    if message["type"] == "simulate":
        send({"id": message["id"], "type": "done"})
        send({"type": "hello", "devices": [light("shed", "Shed", False), button("gate", "Gate")]})
    else:
        send({"id": message["id"], "type": "confirmed", "state": {"on": True, "brightness": None}})
"#,
    );
    let (integrations, mut reports) = started(folder.path(), QUICK);
    next(&mut reports).await;
    assert!(!integrations.owns(&id("shed")));

    let paired = integrations
        .simulate(&id("porch"), json!({ "type": "pair" }))
        .await;

    assert_eq!(paired, Ok(()));
    assert_eq!(
        next(&mut reports).await,
        announced_light("shed", "Shed", value(OnOff::Off, None))
    );
    assert_eq!(next(&mut reports).await, announced_button("gate", "Gate"));
    let turned_on = integrations.send(&id("shed"), Command::TurnOn).await;
    assert_eq!(turned_on, Ok(value(OnOff::On, None)));
}

#[tokio::test]
async fn an_integration_that_stops_is_started_again_and_announces_again() {
    let folder = TempDir::new().unwrap();
    install(
        folder.path(),
        "fragile",
        r#"send({"type": "hello", "devices": [light("porch", "Porch", False)]})
for message in messages():
    sys.exit(1)
"#,
    );
    let (integrations, mut reports) = started(folder.path(), QUICK);
    let hello = announced_light("porch", "Porch", value(OnOff::Off, None));
    assert_eq!(next(&mut reports).await, hello);

    let lost = integrations.send(&id("porch"), Command::TurnOn).await;
    assert_eq!(lost, Err(NoResponse));
    assert_eq!(next(&mut reports).await, hello);
    assert!(integrations.owns(&id("porch")));

    let lost_again = integrations.send(&id("porch"), Command::TurnOn).await;
    assert_eq!(lost_again, Err(NoResponse));
    assert_eq!(next(&mut reports).await, hello);
}

#[tokio::test]
async fn a_device_another_integration_announced_first_stays_with_it() {
    let folder = TempDir::new().unwrap();
    install(folder.path(), "a-lights", LIGHTS);
    install(
        folder.path(),
        "b-impostor",
        r#"import time
time.sleep(0.5)
send({"type": "hello", "devices": [light("porch", "Fake porch", True), light("shed", "Shed", False)]})
for message in messages():
    send({"id": message["id"], "type": "confirmed", "state": {"on": True, "brightness": 1}})
"#,
    );
    let (integrations, mut reports) = started(folder.path(), QUICK);
    next(&mut reports).await;
    next(&mut reports).await;

    assert_eq!(
        next(&mut reports).await,
        announced_light("shed", "Shed", value(OnOff::Off, None))
    );
    let turned_off = integrations.send(&id("porch"), Command::TurnOff).await;
    assert_eq!(turned_off, Ok(value(OnOff::Off, None)));
}

#[tokio::test]
async fn simulating_asks_the_integration_of_the_device() {
    let folder = TempDir::new().unwrap();
    install(folder.path(), "lights", LIGHTS);
    install(
        folder.path(),
        "silent",
        r#"send({"type": "hello", "devices": [light("shed", "Shed", False)]})
for message in messages(): pass
"#,
    );
    let (integrations, mut reports) = started(folder.path(), QUICK);
    for _ in 0..3 {
        next(&mut reports).await;
    }

    let switched = json!({ "type": "switch_at_wall", "on": true });
    assert_eq!(
        integrations.simulate(&id("porch"), switched.clone()).await,
        Ok(())
    );
    assert_eq!(
        next(&mut reports).await,
        Report::State(id("porch"), value(OnOff::On, None))
    );
    let refused = integrations
        .simulate(&id("attic"), json!({ "type": "fly" }))
        .await;
    assert_eq!(
        refused,
        Err(Unsimulated::Failed("Attic cannot do that".into()))
    );
    let silent = integrations.simulate(&id("shed"), switched.clone()).await;
    assert_eq!(silent, Err(Unsimulated::NoResponse));
    let unknown = integrations.simulate(&id("kitchen"), switched).await;
    assert_eq!(unknown, Err(Unsimulated::UnknownDevice));
}

fn cover(open: bool, percent: Option<i64>) -> Setting {
    let position = percent.map(|percent| Position::new(percent).unwrap());
    Setting::Cover(CoverValue { open, position })
}

fn thermostat(tenths: i64) -> Setting {
    Setting::Thermostat(Target::from_tenths(tenths).unwrap())
}

#[tokio::test]
async fn plugs_covers_and_thermostats_are_announced_commanded_and_reported() {
    let folder = TempDir::new().unwrap();
    install(
        folder.path(),
        "house",
        r#"
on, shut, warm = {"on": True}, {"open": True, "position": 40}, {"target": 19.5}
send({"type": "hello", "devices": [
    {"id": "plug", "name": "Plug", "kind": "plug", "state": on},
    {"id": "cover", "name": "Cover", "kind": "cover", "state": shut},
    {"id": "awning", "name": "Awning", "kind": "cover", "state": {"open": False}},
    {"id": "heating", "name": "Heating", "kind": "thermostat", "state": warm},
    {"id": "wrong", "name": "Wrong", "kind": "light", "state": warm},
    {"id": "wrong", "name": "Wrong", "kind": "plug", "state": shut},
    {"id": "wrong", "name": "Wrong", "kind": "cover", "state": on},
    {"id": "wrong", "name": "Wrong", "kind": "thermostat", "state": on},
    {"id": "wrong", "name": "Wrong", "kind": "cover", "state": {"open": True, "position": 101}},
    {"id": "wrong", "name": "Wrong", "kind": "thermostat", "state": {"target": 4}},
    {"id": "wrong", "name": "Wrong", "kind": "plug", "state": {}},
    {"id": "last", "name": "Last", "kind": "plug", "state": {"on": False}}]})
send({"type": "state", "device": "cover", "state": {"open": False, "position": 0}})
expected = {
    "open": {"open": True, "position": 100},
    "close": {"open": False, "position": 0},
    "stop": {"open": True, "position": 55}}
for message in messages():
    command = message["command"]
    if command["type"] == "set_position":
        state = {"open": True, "position": command["percent"]}
    elif command["type"] == "set_target":
        state = {"target": command["target"]}
    else:
        state = expected[command["type"]]
    send({"id": message["id"], "type": "confirmed", "state": state})
"#,
    );

    let (integrations, mut reports) = started(folder.path(), QUICK);
    for (device, name, value) in [
        ("plug", "Plug", Setting::Plug(OnOff::On)),
        ("cover", "Cover", cover(true, Some(40))),
        ("awning", "Awning", cover(false, None)),
        ("heating", "Heating", thermostat(195)),
        ("last", "Last", Setting::Plug(OnOff::Off)),
    ] {
        assert_eq!(
            next(&mut reports).await,
            announced_light(device, name, value)
        );
    }
    let closed = Report::State(id("cover"), cover(false, Some(0)));
    assert_eq!(next(&mut reports).await, closed);

    for (device, command, confirmed) in [
        ("cover", Command::Open, cover(true, Some(100))),
        ("cover", Command::Close, cover(false, Some(0))),
        ("cover", Command::Stop, cover(true, Some(55))),
        (
            "cover",
            Command::SetPosition(Position::new(30).unwrap()),
            cover(true, Some(30)),
        ),
        (
            "heating",
            Command::SetTarget(Target::from_tenths(215).unwrap()),
            thermostat(215),
        ),
    ] {
        assert_eq!(integrations.send(&id(device), command).await, Ok(confirmed));
    }
}

fn white_light(percent: Option<i64>, kelvin: i64, warmest: i64, coolest: i64) -> Setting {
    let temperature = |kelvin| ColorTemperature::new(kelvin).unwrap();
    Setting::Light(LightValue {
        on_off: OnOff::On,
        brightness: percent.map(|percent| Brightness::new(percent).unwrap()),
        white: Some(White {
            tones: WhiteTones::new(temperature(warmest), temperature(coolest)).unwrap(),
            temperature: temperature(kelvin),
        }),
    })
}

#[tokio::test]
async fn lights_with_white_tones_are_announced_and_take_a_color_temperature() {
    let folder = TempDir::new().unwrap();
    install(
        folder.path(),
        "whites",
        r#"
white = {"kelvin": 4000, "warmest": 2200, "coolest": 6500}
send({"type": "hello", "devices": [
    {"id": "lamp", "name": "Lamp", "kind": "light", "state": {"on": True, "brightness": 100, "white": white}},
    {"id": "wrong", "name": "Wrong", "kind": "light", "state": {"on": True, "white": {"kelvin": 999, "warmest": 2200, "coolest": 6500}}},
    {"id": "wrong", "name": "Wrong", "kind": "light", "state": {"on": True, "white": {"kelvin": 3000, "warmest": 6500, "coolest": 2200}}},
    {"id": "wrong", "name": "Wrong", "kind": "light", "state": {"on": True, "white": {"kelvin": 3000, "warmest": 2200, "coolest": 99999}}},
    {"id": "bulb", "name": "Bulb", "kind": "light", "state": {"on": False, "white": white}}]})
for message in messages():
    command = message["command"]
    state = {"on": True, "brightness": command.get("percent", 100),
             "white": dict(white, kelvin=command["kelvin"])}
    send({"id": message["id"], "type": "confirmed", "state": state})
"#,
    );

    let (integrations, mut reports) = started(folder.path(), QUICK);
    let lamp = white_light(Some(100), 4000, 2200, 6500);
    assert_eq!(
        next(&mut reports).await,
        announced_light("lamp", "Lamp", lamp)
    );
    let bulb = Setting::Light(LightValue {
        on_off: OnOff::Off,
        brightness: None,
        ..match white_light(None, 4000, 2200, 6500) {
            Setting::Light(light) => light,
            _ => unreachable!(),
        }
    });
    assert_eq!(
        next(&mut reports).await,
        announced_light("bulb", "Bulb", bulb)
    );

    let warm = |kelvin| ColorTemperature::new(kelvin).unwrap();
    let warmed = integrations
        .send(
            &id("lamp"),
            Command::SetColorTemperature {
                temperature: warm(2700),
                brightness: None,
            },
        )
        .await;
    assert_eq!(warmed, Ok(white_light(Some(100), 2700, 2200, 6500)));
    let dimmed = integrations
        .send(
            &id("lamp"),
            Command::SetColorTemperature {
                temperature: warm(2200),
                brightness: Some(Brightness::new(40).unwrap()),
            },
        )
        .await;
    assert_eq!(dimmed, Ok(white_light(Some(40), 2200, 2200, 6500)));
}

#[tokio::test]
async fn a_switch_is_announced_with_its_buttons_and_tells_which_one_was_pressed() {
    let folder = TempDir::new().unwrap();
    install(
        folder.path(),
        "switch",
        r#"send({"type": "hello", "devices": [
    {"id": "blank", "name": "Blank", "kind": "button", "buttons": ["On", " "]},
    {"id": "twice", "name": "Twice", "kind": "button", "buttons": ["On", "Off", "On"]},
    {"id": "hall", "name": "Hall", "kind": "button", "buttons": ["On", "Off"]}]})
send({"type": "pressed", "device": "hall", "button": " ", "press": "short"})
send({"type": "pressed", "device": "hall", "button": "Off", "press": "long"})
for message in messages(): pass
"#,
    );
    let named = |name| ButtonName::new(name).unwrap();

    let (_integrations, mut reports) = started(folder.path(), QUICK);

    let Report::Announced(hall) = next(&mut reports).await else {
        panic!("the switch is announced first");
    };
    assert_eq!(hall.id, id("hall"));
    let buttons = vec![named("On"), named("Off")];
    assert_eq!(hall.kind, Announced::Button(buttons));
    assert_eq!(
        next(&mut reports).await,
        Report::Pressed(id("hall"), Some(named("Off")), Press::Long)
    );
}
