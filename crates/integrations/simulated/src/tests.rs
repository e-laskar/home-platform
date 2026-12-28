use super::*;
use serde_json::json;
use std::{fs, io::Cursor};
use tempfile::TempDir;

fn said(folder: &TempDir, heard: &[Value]) -> Vec<Value> {
    let input: String = heard.iter().map(|message| format!("{message}\n")).collect();
    let mut output = Vec::new();
    run(
        Cursor::new(input),
        &mut output,
        &folder.path().join("lights.json"),
    )
    .unwrap();
    let output = String::from_utf8(output).unwrap();
    output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn hello(kitchen: Value, living_room: Value) -> Value {
    hello_with(kitchen, living_room, (false, 0, 19.0))
}

fn hello_with(kitchen: Value, living_room: Value, others: (bool, u8, f64)) -> Value {
    let (coffee_machine, shutters, heating) = others;
    json!({ "type": "hello", "devices": [
        { "id": "kitchen", "name": "Kitchen", "kind": "light", "state": kitchen },
        { "id": "living-room", "name": "Living room", "kind": "light", "state": living_room },
        { "id": "coffee-machine", "name": "Coffee machine", "kind": "plug",
          "state": { "on": coffee_machine } },
        { "id": "shutters", "name": "Shutters", "kind": "cover",
          "state": { "open": shutters > 0, "position": shutters } },
        { "id": "heating", "name": "Heating", "kind": "thermostat",
          "state": { "target": heating }, "levels": { "temperature": null } },
        { "id": "front-door", "name": "Front door", "kind": "contact", "reading": null,
          "levels": { "battery": null } },
        { "id": "hallway", "name": "Hallway", "kind": "motion", "reading": null,
          "levels": { "battery": null } },
        { "id": "bedroom", "name": "Bedroom", "kind": "climate",
          "levels": { "temperature": null, "humidity": null } },
        { "id": "hall-button", "name": "Hall button", "kind": "button" },
        { "id": "hall-switch", "name": "Hall switch", "kind": "button",
          "buttons": ["On", "Up", "Down", "Off"] }
    ]})
}

fn state(on: bool, brightness: Option<u8>) -> Value {
    json!({ "on": on, "brightness": brightness })
}

/// The state of Living room, which has white tones, at 4000 K unless set otherwise.
fn living(on: bool, brightness: Option<u8>) -> Value {
    white(on, brightness, 4000)
}

fn white(on: bool, brightness: Option<u8>, kelvin: u64) -> Value {
    let white = json!({ "kelvin": kelvin, "warmest": 2200, "coolest": 6500 });
    json!({ "on": on, "brightness": brightness, "white": white })
}

fn command(id: u64, device: &str, command: Value) -> Value {
    json!({ "id": id, "type": "command", "device": device, "command": command })
}

fn simulate(id: u64, device: &str, action: Value) -> Value {
    json!({ "id": id, "type": "simulate", "device": device, "action": action })
}

fn confirmed(id: u64, state: Value) -> Value {
    json!({ "id": id, "type": "confirmed", "state": state })
}

fn done(id: u64) -> Value {
    json!({ "id": id, "type": "done" })
}

fn failed(id: u64, reason: &str) -> Value {
    json!({ "id": id, "type": "failed", "reason": reason })
}

#[test]
fn it_announces_its_devices_the_first_time() {
    let folder = TempDir::new().unwrap();

    assert_eq!(
        said(&folder, &[]),
        [hello(state(false, None), living(false, Some(100)))]
    );
}

#[test]
fn commands_are_confirmed_and_the_lights_are_kept_for_the_next_start() {
    let folder = TempDir::new().unwrap();

    let first = said(
        &folder,
        &[
            command(1, "kitchen", json!({ "type": "turn_on" })),
            command(
                2,
                "living-room",
                json!({ "type": "set_brightness", "percent": 40 }),
            ),
            command(3, "living-room", json!({ "type": "turn_off" })),
            command(4, "living-room", json!({ "type": "turn_on" })),
        ],
    );

    assert_eq!(
        first[1..],
        [
            confirmed(1, state(true, None)),
            confirmed(2, living(true, Some(40))),
            confirmed(3, living(false, Some(40))),
            confirmed(4, living(true, Some(40))),
        ]
    );
    assert_eq!(
        said(&folder, &[]),
        [hello(state(true, None), living(true, Some(40)))]
    );
}

#[test]
fn a_switch_on_the_wall_is_reported_and_kept() {
    let folder = TempDir::new().unwrap();

    let switched = said(
        &folder,
        &[
            simulate(
                1,
                "kitchen",
                json!({ "type": "switch_at_wall", "on": true }),
            ),
            simulate(
                2,
                "living-room",
                json!({ "type": "switch_at_wall", "on": true }),
            ),
        ],
    );

    assert_eq!(
        switched[1..],
        [
            done(1),
            json!({ "type": "state", "device": "kitchen", "state": state(true, None) }),
            done(2),
            json!({ "type": "state", "device": "living-room", "state": living(true, Some(100)) }),
        ]
    );
    assert_eq!(
        said(&folder, &[]),
        [hello(state(true, None), living(true, Some(100)))]
    );
}

#[test]
fn a_light_out_of_reach_answers_nothing_reports_nothing_and_comes_back() {
    let folder = TempDir::new().unwrap();
    let reachable = |id, reachable| {
        simulate(
            id,
            "kitchen",
            json!({ "type": "set_reachable", "reachable": reachable }),
        )
    };

    let heard = said(
        &folder,
        &[
            reachable(1, false),
            command(2, "kitchen", json!({ "type": "turn_on" })),
            simulate(
                3,
                "kitchen",
                json!({ "type": "switch_at_wall", "on": true }),
            ),
            reachable(4, true),
            command(5, "kitchen", json!({ "type": "turn_off" })),
        ],
    );

    assert_eq!(
        heard[1..],
        [
            done(1),
            failed(2, "Kitchen did not answer"),
            done(3),
            done(4),
            confirmed(5, state(false, None)),
        ]
    );
}

#[test]
fn the_button_reports_each_press() {
    let folder = TempDir::new().unwrap();
    let press = |id, press| {
        simulate(
            id,
            "hall-button",
            json!({ "type": "press", "press": press }),
        )
    };

    let heard = said(
        &folder,
        &[press(1, "short"), press(2, "double"), press(3, "long")],
    );

    let pressed = |press| json!({ "type": "pressed", "device": "hall-button", "press": press });
    assert_eq!(
        heard[1..],
        [
            done(1),
            pressed("short"),
            done(2),
            pressed("double"),
            done(3),
            pressed("long")
        ]
    );
}

#[test]
fn the_switch_reports_which_button_was_pressed() {
    let folder = TempDir::new().unwrap();
    let act = |id, action| simulate(id, "hall-switch", action);

    let heard = said(
        &folder,
        &[
            act(
                1,
                json!({ "type": "press", "button": "Off", "press": "long" }),
            ),
            act(
                2,
                json!({ "type": "press", "button": "Left", "press": "long" }),
            ),
            act(3, json!({ "type": "press", "press": "short" })),
            act(
                4,
                json!({ "type": "sense", "button": "On", "press": "short" }),
            ),
        ],
    );

    let pressed =
        json!({ "type": "pressed", "device": "hall-switch", "button": "Off", "press": "long" });
    assert_eq!(
        heard[1..],
        [
            done(1),
            pressed,
            failed(2, "hall-switch cannot simulate press"),
            failed(3, "hall-switch cannot simulate press"),
            failed(4, "hall-switch cannot simulate sense"),
        ]
    );
}

#[test]
fn the_sensors_report_what_they_can_sense() {
    let folder = TempDir::new().unwrap();
    let sense =
        |id, device, reading| simulate(id, device, json!({ "type": "sense", "reading": reading }));

    let heard = said(
        &folder,
        &[
            sense(1, "front-door", "open"),
            sense(2, "front-door", "closed"),
            sense(3, "hallway", "motion"),
            sense(4, "hallway", "no_motion"),
            sense(5, "front-door", "motion"),
            sense(6, "hallway", "open"),
            sense(7, "kitchen", "open"),
            simulate(
                8,
                "hallway",
                json!({ "type": "press", "reading": "motion" }),
            ),
        ],
    );

    let sensed =
        |device, reading| json!({ "type": "sensed", "device": device, "reading": reading });
    assert_eq!(
        heard[1..],
        [
            done(1),
            sensed("front-door", "open"),
            done(2),
            sensed("front-door", "closed"),
            done(3),
            sensed("hallway", "motion"),
            done(4),
            sensed("hallway", "no_motion"),
            failed(5, "front-door cannot simulate sense"),
            failed(6, "hallway cannot simulate sense"),
            failed(7, "kitchen cannot simulate sense"),
            failed(8, "hallway cannot simulate press"),
        ]
    );
}

#[test]
fn devices_report_the_levels_they_measure() {
    let folder = TempDir::new().unwrap();
    let measure =
        |id, device, levels| simulate(id, device, json!({ "type": "measure", "levels": levels }));
    let climate = json!({ "temperature": 21.5, "humidity": 45 });
    let battery = json!({ "battery": 14 });

    let heard = said(
        &folder,
        &[
            measure(1, "bedroom", climate.clone()),
            measure(2, "front-door", battery.clone()),
            measure(3, "hallway", battery.clone()),
            measure(4, "bedroom", battery.clone()),
            measure(5, "front-door", json!({ "battery": 14, "humidity": 45 })),
            measure(6, "kitchen", battery.clone()),
            measure(7, "bedroom", json!({ "humidity": "wet" })),
            measure(8, "bedroom", json!({})),
            simulate(9, "bedroom", json!({ "type": "press", "levels": climate })),
        ],
    );

    let measured =
        |device, levels| json!({ "type": "measured", "device": device, "levels": levels });
    assert_eq!(
        heard[1..],
        [
            done(1),
            measured("bedroom", climate),
            done(2),
            measured("front-door", battery.clone()),
            done(3),
            measured("hallway", battery),
            failed(4, "bedroom cannot simulate measure"),
            failed(5, "front-door cannot simulate measure"),
            failed(6, "kitchen cannot simulate measure"),
            failed(7, "bedroom cannot simulate measure"),
            failed(8, "bedroom cannot simulate measure"),
            failed(9, "bedroom cannot simulate press"),
        ]
    );
}

#[test]
fn what_a_device_cannot_do_fails_and_what_is_not_understood_is_ignored() {
    let folder = TempDir::new().unwrap();

    let heard = said(
        &folder,
        &[
            simulate(1, "kitchen", json!({ "type": "press", "press": "short" })),
            simulate(
                2,
                "hall-button",
                json!({ "type": "switch_at_wall", "on": true }),
            ),
            simulate(3, "attic", json!({ "type": "switch_at_wall", "on": true })),
            simulate(4, "kitchen", json!({ "type": "fly" })),
            command(5, "hall-button", json!({ "type": "turn_on" })),
            command(6, "attic", json!({ "type": "turn_on" })),
            command(
                8,
                "kitchen",
                json!({ "type": "set_brightness", "percent": 50 }),
            ),
            json!({ "type": "weather" }),
            json!("not an object"),
            command(7, "kitchen", json!({ "type": "turn_on" })),
        ],
    );

    assert_eq!(
        heard[1..],
        [
            failed(1, "kitchen cannot simulate press"),
            failed(2, "hall-button cannot simulate switch_at_wall"),
            failed(3, "attic cannot simulate switch_at_wall"),
            failed(4, "kitchen cannot simulate fly"),
            failed(5, "hall-button cannot do that"),
            failed(6, "attic cannot do that"),
            failed(8, "kitchen cannot be dimmed"),
            confirmed(7, state(true, None)),
        ]
    );
}

#[test]
fn lights_that_cannot_be_read_back_start_off() {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("lights.json"), "{ not json").unwrap();

    assert_eq!(
        said(&folder, &[]),
        [hello(state(false, None), living(false, Some(100)))]
    );
}

#[test]
fn the_plug_the_shutters_and_the_heating_are_controlled_and_kept() {
    let folder = TempDir::new().unwrap();

    let heard = said(
        &folder,
        &[
            command(1, "coffee-machine", json!({ "type": "turn_on" })),
            command(2, "shutters", json!({ "type": "open" })),
            command(3, "shutters", json!({ "type": "close" })),
            command(
                4,
                "shutters",
                json!({ "type": "set_position", "percent": 40 }),
            ),
            command(5, "shutters", json!({ "type": "stop" })),
            command(
                6,
                "heating",
                json!({ "type": "set_target", "target": 21.5 }),
            ),
            command(7, "shutters", json!({ "type": "turn_on" })),
            command(8, "heating", json!({ "type": "open" })),
            command(9, "kitchen", json!({ "type": "open" })),
        ],
    );

    let moved = |open, position| json!({ "open": open, "position": position });
    assert_eq!(
        heard[1..],
        [
            confirmed(1, state(true, None)),
            confirmed(2, moved(true, 100)),
            confirmed(3, moved(false, 0)),
            confirmed(4, moved(true, 40)),
            confirmed(5, moved(true, 40)),
            confirmed(6, json!({ "target": 21.5 })),
            failed(7, "shutters cannot do that"),
            failed(8, "heating cannot do that"),
            failed(9, "kitchen cannot do that"),
        ]
    );
    let others = (true, 40, 21.5);
    assert_eq!(
        said(&folder, &[]),
        [hello_with(
            state(false, None),
            living(false, Some(100)),
            others
        )]
    );
}

#[test]
fn lights_kept_before_there_were_other_devices_are_read_back() {
    let folder = TempDir::new().unwrap();
    let kept = json!({ "kitchen": state(true, None), "living_room": living(true, Some(40)) });
    fs::write(folder.path().join("lights.json"), kept.to_string()).unwrap();

    assert_eq!(
        said(&folder, &[]),
        [hello(state(true, None), living(true, Some(40)))]
    );
}

#[test]
fn living_room_takes_a_color_temperature_within_its_white_tones_and_keeps_it() {
    let folder = TempDir::new().unwrap();
    let warm = |id, said: Value| command(id, "living-room", said);

    let said_first = said(
        &folder,
        &[
            warm(
                1,
                json!({ "type": "set_color_temperature", "kelvin": 2700 }),
            ),
            warm(
                2,
                json!({ "type": "set_color_temperature", "kelvin": 2200, "percent": 40 }),
            ),
            warm(
                3,
                json!({ "type": "set_color_temperature", "kelvin": 2199 }),
            ),
            warm(
                4,
                json!({ "type": "set_color_temperature", "kelvin": 6501 }),
            ),
            warm(5, json!({ "type": "set_color_temperature" })),
            command(
                6,
                "kitchen",
                json!({ "type": "set_color_temperature", "kelvin": 2700 }),
            ),
            warm(
                7,
                json!({ "type": "set_color_temperature", "kelvin": 6500, "percent": 300 }),
            ),
        ],
    );

    assert_eq!(
        said_first[1..],
        [
            confirmed(1, white(true, Some(100), 2700)),
            confirmed(2, white(true, Some(40), 2200)),
            failed(3, "Living room cannot take that white"),
            failed(4, "Living room cannot take that white"),
            failed(5, "Living room cannot take that white"),
            failed(6, "Kitchen cannot take that white"),
            confirmed(7, white(true, Some(40), 6500)),
        ]
    );
    assert_eq!(
        said(&folder, &[]),
        [hello(state(false, None), white(true, Some(40), 6500))]
    );
}

#[test]
fn living_room_gets_its_white_tones_back_from_lights_kept_without_them() {
    let folder = TempDir::new().unwrap();
    let light = json!({ "on": true, "brightness": 40 });
    let kept = json!({ "kitchen": { "on": false, "brightness": null }, "living_room": light });
    fs::write(folder.path().join("lights.json"), kept.to_string()).unwrap();

    assert_eq!(
        said(&folder, &[]),
        [hello(state(false, None), living(true, Some(40)))]
    );
}
