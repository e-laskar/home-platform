use super::*;
use serde_json::json;

const DESK: &str = "0x00158d0001a2b3c4";
const REMOTE: &str = "0x00158d0005d6e7f8";
const BULB: &str = "0x000b57fffe123456";

fn light_exposes(dimmable: bool) -> Value {
    let mut features = vec![json!({ "type": "binary", "name": "state", "property": "state" })];
    if dimmable {
        features.push(json!({ "type": "numeric", "name": "brightness", "property": "brightness" }));
    }
    json!([{ "type": "light", "features": features }])
}

fn device(ieee: &str, name: &str, exposes: Value) -> Value {
    json!({
        "ieee_address": ieee, "friendly_name": name, "type": "Router",
        "supported": true, "interview_completed": true,
        "definition": { "model": "M", "vendor": "V", "exposes": exposes }
    })
}

fn desk_lamp() -> Value {
    device(DESK, "Desk lamp", light_exposes(true))
}

fn remote() -> Value {
    let exposes = json!([
        { "type": "enum", "name": "action", "property": "action", "values": ["single", "double", "hold"] },
        { "type": "numeric", "name": "battery", "property": "battery" }
    ]);
    device(REMOTE, "Remote", exposes)
}

fn bulb() -> Value {
    device(BULB, "Bulb", light_exposes(false))
}

fn coordinator() -> Value {
    json!({ "ieee_address": "0x00124b0000000000", "friendly_name": "Coordinator", "type": "Coordinator", "definition": null })
}

fn mqtt(topic: &str, payload: Value) -> Said {
    Said::Mqtt {
        topic: topic.to_owned(),
        payload,
    }
}

fn home(message: Value) -> Said {
    Said::Home(message)
}

fn heard(translator: &mut Translator, topic: &str, payload: Value) -> Vec<Said> {
    translator.from_mqtt(topic, payload.to_string().as_bytes())
}

fn told(translator: &mut Translator, message: Value) -> Vec<Said> {
    translator.from_home(&message.to_string())
}

fn paired(devices: Value) -> (Translator, Vec<Said>) {
    let mut translator = Translator::new("zigbee2mqtt");
    let said = heard(&mut translator, "zigbee2mqtt/bridge/devices", devices);
    (translator, said)
}

fn with_desk_lamp_on_at_60() -> Translator {
    let (mut translator, _) = paired(json!([coordinator(), desk_lamp(), remote()]));
    heard(
        &mut translator,
        "zigbee2mqtt/Desk lamp",
        json!({ "state": "ON", "brightness": 152 }),
    );
    translator
}

fn light_hello(ieee: &str, name: &str, on: bool, brightness: Option<u8>) -> Said {
    home(json!({ "type": "hello", "devices": [
        { "id": ieee, "name": name, "kind": "light", "state": { "on": on, "brightness": brightness } }
    ]}))
}

fn command(id: u64, device: &str, command: Value) -> Value {
    json!({ "id": id, "type": "command", "device": device, "command": command })
}

#[test]
fn it_says_hello_with_no_devices_and_listens_to_everything_under_its_topic() {
    let mut translator = Translator::new("home/zigbee");

    assert_eq!(
        translator.started(),
        [home(json!({ "type": "hello", "devices": [] }))]
    );
    assert_eq!(translator.subscriptions(), ["home/zigbee/#"]);
}

#[test]
fn buttons_are_announced_at_once_and_lights_are_asked_their_state() {
    let (_, said) = paired(json!([coordinator(), desk_lamp(), remote(), bulb()]));

    assert_eq!(
        said,
        [
            mqtt("zigbee2mqtt/Desk lamp/get", json!({ "state": "" })),
            mqtt("zigbee2mqtt/Bulb/get", json!({ "state": "" })),
            home(json!({ "type": "hello", "devices": [
                { "id": REMOTE, "name": "Remote", "kind": "button", "levels": { "battery": null } }
            ]})),
        ]
    );
}

#[test]
fn a_light_is_announced_with_the_first_state_it_tells() {
    let (mut translator, _) = paired(json!([desk_lamp(), bulb()]));

    let desk = heard(
        &mut translator,
        "zigbee2mqtt/Desk lamp",
        json!({ "state": "ON", "brightness": 152, "linkquality": 80 }),
    );
    let bulb = heard(
        &mut translator,
        "zigbee2mqtt/Bulb",
        json!({ "state": "OFF" }),
    );

    assert_eq!(desk, [light_hello(DESK, "Desk lamp", true, Some(60))]);
    assert_eq!(bulb, [light_hello(BULB, "Bulb", false, None)]);
}

#[test]
fn devices_it_cannot_use_are_left_out() {
    let mut unsupported = device("0x1", "Odd", light_exposes(true));
    unsupported["supported"] = json!(false);
    let sensor = device(
        "0x2",
        "Sensor",
        json!([{ "type": "numeric", "name": "pressure", "property": "pressure" }]),
    );
    let unknown = json!({ "ieee_address": "0x3", "friendly_name": "New", "type": "EndDevice", "supported": true, "interview_completed": false });

    let (_, said) = paired(json!([coordinator(), unsupported, sensor, unknown]));

    assert_eq!(said, []);
}

#[test]
fn a_device_removed_from_zigbee2mqtt_is_no_longer_controlled() {
    let mut translator = with_desk_lamp_on_at_60();

    heard(
        &mut translator,
        "zigbee2mqtt/bridge/devices",
        json!([coordinator(), remote()]),
    );
    let said = told(
        &mut translator,
        command(1, DESK, json!({ "type": "turn_on" })),
    );

    let reason = format!("{DESK} is not a Zigbee device that takes commands");
    assert_eq!(
        said,
        [home(json!({ "id": 1, "type": "failed", "reason": reason }))]
    );
}

#[test]
fn a_list_that_is_not_understood_changes_nothing() {
    let (mut translator, _) = paired(json!("not a list"));

    assert_eq!(
        heard(
            &mut translator,
            "zigbee2mqtt/bridge/devices",
            json!({ "devices": [] })
        ),
        []
    );
    let not_json = translator.from_mqtt("zigbee2mqtt/bridge/devices", b"{ not json");
    assert_eq!(not_json, []);
}

#[test]
fn only_the_devices_paired_since_are_announced_when_the_list_changes() {
    let (mut translator, _) = paired(json!([desk_lamp(), remote()]));

    let said = heard(
        &mut translator,
        "zigbee2mqtt/bridge/devices",
        json!([desk_lamp(), remote(), bulb()]),
    );

    assert_eq!(said, [mqtt("zigbee2mqtt/Bulb/get", json!({ "state": "" }))]);
}

#[test]
fn a_device_renamed_in_zigbee2mqtt_keeps_its_id_and_is_heard_under_its_new_name() {
    let mut translator = with_desk_lamp_on_at_60();
    let renamed = device(DESK, "Office lamp", light_exposes(true));
    heard(
        &mut translator,
        "zigbee2mqtt/bridge/devices",
        json!([renamed, remote()]),
    );

    let old = heard(
        &mut translator,
        "zigbee2mqtt/Desk lamp",
        json!({ "state": "OFF", "brightness": 152 }),
    );
    let new = heard(
        &mut translator,
        "zigbee2mqtt/Office lamp",
        json!({ "state": "OFF", "brightness": 152 }),
    );

    assert_eq!(old, []);
    assert_eq!(
        new,
        [home(
            json!({ "type": "state", "device": DESK, "state": { "on": false, "brightness": 60 } })
        )]
    );
}

#[test]
fn commands_are_published_and_confirmed_by_the_next_state() {
    let mut translator = with_desk_lamp_on_at_60();

    let off = told(
        &mut translator,
        command(1, DESK, json!({ "type": "turn_off" })),
    );
    let on = told(
        &mut translator,
        command(2, DESK, json!({ "type": "turn_on" })),
    );
    let dim = told(
        &mut translator,
        command(3, DESK, json!({ "type": "set_brightness", "percent": 25 })),
    );
    let first = heard(
        &mut translator,
        "zigbee2mqtt/Desk lamp",
        json!({ "state": "OFF", "brightness": 152 }),
    );
    let second = heard(
        &mut translator,
        "zigbee2mqtt/Desk lamp",
        json!({ "state": "ON", "brightness": 152 }),
    );
    let third = heard(
        &mut translator,
        "zigbee2mqtt/Desk lamp",
        json!({ "state": "ON", "brightness": 64 }),
    );

    assert_eq!(
        off,
        [mqtt("zigbee2mqtt/Desk lamp/set", json!({ "state": "OFF" }))]
    );
    assert_eq!(
        on,
        [mqtt("zigbee2mqtt/Desk lamp/set", json!({ "state": "ON" }))]
    );
    assert_eq!(
        dim,
        [mqtt(
            "zigbee2mqtt/Desk lamp/set",
            json!({ "state": "ON", "brightness": 64 })
        )]
    );
    assert_eq!(
        first,
        [home(
            json!({ "id": 1, "type": "confirmed", "state": { "on": false, "brightness": 60 } })
        )]
    );
    assert_eq!(
        second,
        [home(
            json!({ "id": 2, "type": "confirmed", "state": { "on": true, "brightness": 60 } })
        )]
    );
    assert_eq!(
        third,
        [home(
            json!({ "id": 3, "type": "confirmed", "state": { "on": true, "brightness": 25 } })
        )]
    );
}

#[test]
fn a_change_at_the_device_is_reported_once() {
    let mut translator = with_desk_lamp_on_at_60();

    let off = heard(
        &mut translator,
        "zigbee2mqtt/Desk lamp",
        json!({ "state": "OFF", "brightness": 152 }),
    );
    let again = heard(
        &mut translator,
        "zigbee2mqtt/Desk lamp",
        json!({ "state": "OFF", "brightness": 152, "linkquality": 40 }),
    );
    let no_state = heard(
        &mut translator,
        "zigbee2mqtt/Desk lamp",
        json!({ "linkquality": 30 }),
    );

    assert_eq!(
        off,
        [home(
            json!({ "type": "state", "device": DESK, "state": { "on": false, "brightness": 60 } })
        )]
    );
    assert_eq!(again, []);
    assert_eq!(no_state, []);
}

#[test]
fn a_dimmable_light_that_does_not_tell_its_brightness_keeps_the_last_one() {
    let mut translator = with_desk_lamp_on_at_60();

    let off = heard(
        &mut translator,
        "zigbee2mqtt/Desk lamp",
        json!({ "state": "OFF" }),
    );

    assert_eq!(
        off,
        [home(
            json!({ "type": "state", "device": DESK, "state": { "on": false, "brightness": 60 } })
        )]
    );
}

#[test]
fn what_a_light_cannot_do_fails_at_once() {
    let (mut translator, _) = paired(json!([desk_lamp(), remote(), bulb()]));
    heard(
        &mut translator,
        "zigbee2mqtt/Bulb",
        json!({ "state": "OFF" }),
    );

    let dim_bulb = told(
        &mut translator,
        command(1, BULB, json!({ "type": "set_brightness", "percent": 50 })),
    );
    let remote = told(
        &mut translator,
        command(2, REMOTE, json!({ "type": "turn_on" })),
    );
    let unknown = told(
        &mut translator,
        command(3, "0xdead", json!({ "type": "turn_on" })),
    );
    let strange = told(
        &mut translator,
        command(4, BULB, json!({ "type": "blink" })),
    );

    let failed = |id, reason: &str| home(json!({ "id": id, "type": "failed", "reason": reason }));
    assert_eq!(dim_bulb, [failed(1, "Bulb cannot be dimmed")]);
    assert_eq!(
        remote,
        [failed(
            2,
            "0x00158d0005d6e7f8 is not a Zigbee device that takes commands"
        )]
    );
    assert_eq!(
        unknown,
        [failed(
            3,
            "0xdead is not a Zigbee device that takes commands"
        )]
    );
    assert_eq!(strange, [failed(4, "Bulb does not know this command")]);
}

#[test]
fn a_device_zigbee2mqtt_says_is_offline_fails_its_commands_until_it_is_back() {
    let mut translator = with_desk_lamp_on_at_60();

    heard(
        &mut translator,
        "zigbee2mqtt/Desk lamp/availability",
        json!({ "state": "offline" }),
    );
    let offline = told(
        &mut translator,
        command(1, DESK, json!({ "type": "turn_on" })),
    );
    translator.from_mqtt("zigbee2mqtt/Desk lamp/availability", b"online");
    let back = told(
        &mut translator,
        command(2, DESK, json!({ "type": "turn_on" })),
    );
    translator.from_mqtt("zigbee2mqtt/Desk lamp/availability", b"offline");
    let legacy = told(
        &mut translator,
        command(3, DESK, json!({ "type": "turn_on" })),
    );

    assert_eq!(
        offline,
        [home(
            json!({ "id": 1, "type": "failed", "reason": "Desk lamp is offline" })
        )]
    );
    assert_eq!(
        back,
        [mqtt("zigbee2mqtt/Desk lamp/set", json!({ "state": "ON" }))]
    );
    assert_eq!(
        legacy,
        [home(
            json!({ "id": 3, "type": "failed", "reason": "Desk lamp is offline" })
        )]
    );
}

#[test]
fn button_actions_become_presses_and_the_others_are_ignored() {
    let (mut translator, _) = paired(json!([remote()]));
    let pressed =
        |press: &str| home(json!({ "type": "pressed", "device": REMOTE, "press": press }));

    for (action, press) in [
        ("single", "short"),
        ("press", "short"),
        ("toggle", "short"),
        ("on", "short"),
        ("off", "short"),
        ("double", "double"),
        ("hold", "long"),
        ("long", "long"),
        ("long_press", "long"),
    ] {
        let said = heard(
            &mut translator,
            "zigbee2mqtt/Remote",
            json!({ "action": action, "linkquality": 90 }),
        );
        assert_eq!(said, [pressed(press)], "{action}");
    }
    for ignored in [
        json!({ "action": "release" }),
        json!({ "action": "" }),
        json!({ "linkquality": 80 }),
        json!({ "action": 3 }),
    ] {
        assert_eq!(
            heard(&mut translator, "zigbee2mqtt/Remote", ignored.clone()),
            [],
            "{ignored}"
        );
    }
}

#[test]
fn what_is_not_for_a_known_device_is_ignored() {
    let mut translator = with_desk_lamp_on_at_60();

    for topic in [
        "zigbee2mqtt/Desk lamp/set",
        "zigbee2mqtt/Attic",
        "other/Desk lamp",
        "zigbee2mqtt/bridge/state",
    ] {
        assert_eq!(
            heard(&mut translator, topic, json!({ "state": "OFF" })),
            [],
            "{topic}"
        );
    }
    assert_eq!(translator.from_mqtt("zigbee2mqtt/Desk lamp", b"OFF"), []);
    assert_eq!(translator.from_home("not json"), []);
    assert_eq!(told(&mut translator, json!({ "type": "state" })), []);
}

#[test]
fn zigbee_devices_cannot_be_simulated() {
    let mut translator = with_desk_lamp_on_at_60();

    let said = told(
        &mut translator,
        json!({ "id": 9, "type": "simulate", "device": DESK, "action": { "type": "press" } }),
    );

    assert_eq!(
        said,
        [home(
            json!({ "id": 9, "type": "failed", "reason": "Zigbee devices cannot be simulated" })
        )]
    );
}

#[test]
fn brightness_goes_from_0_to_254_and_every_percent_comes_back_the_same() {
    assert_eq!(percent_of(0), 1);
    assert_eq!(percent_of(1), 1);
    assert_eq!(percent_of(254), 100);
    assert_eq!(percent_of(255), 100);
    assert_eq!(brightness_of(1), 3);
    assert_eq!(brightness_of(100), 254);
    for percent in 1..=100 {
        assert_eq!(u64::from(percent_of(brightness_of(percent))), percent);
    }
}

#[test]
fn the_broker_is_found_at_its_address_or_on_the_mqtt_port() {
    assert_eq!(
        address_of("mqtt://mosquitto:1884"),
        ("mosquitto".to_owned(), 1884)
    );
    assert_eq!(
        address_of("mqtt://mosquitto/"),
        ("mosquitto".to_owned(), 1883)
    );
    assert_eq!(
        address_of("192.168.1.2:1885"),
        ("192.168.1.2".to_owned(), 1885)
    );
    assert_eq!(
        address_of("mqtt://broker:port"),
        ("broker".to_owned(), 1883)
    );
}

fn sensor(ieee: &str, name: &str, reports: &str) -> Value {
    let exposes = json!([
        { "type": "numeric", "name": "battery", "property": "battery" },
        { "type": "binary", "name": reports, "property": reports }
    ]);
    device(ieee, name, exposes)
}

#[test]
fn sensors_are_announced_at_once_without_a_reading() {
    let (_, said) = paired(json!([
        sensor("0x1", "Door", "contact"),
        sensor("0x2", "Hallway", "occupancy"),
        sensor("0x3", "Office", "presence"),
    ]));

    assert_eq!(
        said,
        [home(json!({ "type": "hello", "devices": [
            { "id": "0x1", "name": "Door", "kind": "contact", "reading": null, "levels": { "battery": null } },
            { "id": "0x2", "name": "Hallway", "kind": "motion", "reading": null, "levels": { "battery": null } },
            { "id": "0x3", "name": "Office", "kind": "motion", "reading": null, "levels": { "battery": null } }
        ]}))]
    );
}

#[test]
fn sensors_report_their_readings() {
    let (mut translator, _) = paired(json!([
        sensor("0x1", "Door", "contact"),
        sensor("0x2", "Hallway", "occupancy"),
        sensor("0x3", "Office", "presence"),
    ]));

    for (name, id, told, reading) in [
        ("Door", "0x1", json!({ "contact": false }), "open"),
        (
            "Door",
            "0x1",
            json!({ "contact": true, "linkquality": 90 }),
            "closed",
        ),
        ("Hallway", "0x2", json!({ "occupancy": true }), "motion"),
        ("Hallway", "0x2", json!({ "occupancy": false }), "no_motion"),
        ("Office", "0x3", json!({ "presence": true }), "motion"),
    ] {
        let said = heard(&mut translator, &format!("zigbee2mqtt/{name}"), told);
        let sensed = json!({ "type": "sensed", "device": id, "reading": reading });
        assert_eq!(said, [home(sensed)]);
    }
    for name in ["Door", "Hallway", "Office"] {
        let quality = json!({ "linkquality": 90 });
        let said = heard(&mut translator, &format!("zigbee2mqtt/{name}"), quality);
        assert_eq!(said, []);
    }
}

fn measuring(ieee: &str, name: &str, measures: &[&str]) -> Value {
    let exposes: Vec<_> = measures
        .iter()
        .map(|measure| json!({ "type": "numeric", "name": measure, "property": measure }))
        .collect();
    device(ieee, name, json!(exposes))
}

#[test]
fn a_device_that_only_measures_is_a_climate_sensor_unless_it_has_just_a_battery() {
    let (_, said) = paired(json!([
        measuring("0x1", "Cellar", &["battery", "temperature", "humidity"]),
        measuring("0x2", "Attic", &["humidity"]),
        measuring("0x3", "Freezer", &["temperature", "pressure"]),
        measuring("0x4", "Leak", &["battery"]),
    ]));

    assert_eq!(
        said,
        [home(json!({ "type": "hello", "devices": [
            { "id": "0x1", "name": "Cellar", "kind": "climate",
              "levels": { "temperature": null, "humidity": null, "battery": null } },
            { "id": "0x2", "name": "Attic", "kind": "climate", "levels": { "humidity": null } },
            { "id": "0x3", "name": "Freezer", "kind": "climate", "levels": { "temperature": null } }
        ]}))]
    );
}

#[test]
fn each_level_told_is_reported_on_its_own_after_what_happened() {
    let mut lamp = device("0x2", "Lamp", light_exposes(false));
    lamp["definition"]["exposes"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": "numeric", "name": "temperature", "property": "temperature" }));
    let (mut translator, _) = paired(json!([
        measuring("0x1", "Cellar", &["battery", "temperature", "humidity"]),
        remote(),
        lamp
    ]));
    let measured = |device: &str, levels: Value| {
        home(json!({ "type": "measured", "device": device, "levels": levels }))
    };

    let cellar = heard(
        &mut translator,
        "zigbee2mqtt/Cellar",
        json!({ "temperature": 12.34, "humidity": 71, "battery": null, "pressure": 1013 }),
    );
    let pressed = heard(
        &mut translator,
        "zigbee2mqtt/Remote",
        json!({ "action": "single", "battery": 80, "temperature": 20 }),
    );
    let lamp = heard(
        &mut translator,
        "zigbee2mqtt/Lamp",
        json!({ "state": "ON", "temperature": 40 }),
    );

    assert_eq!(
        cellar,
        [
            measured("0x1", json!({ "temperature": 12.34 })),
            measured("0x1", json!({ "humidity": 71 }))
        ]
    );
    let press = json!({ "type": "pressed", "device": REMOTE, "press": "short" });
    assert_eq!(
        pressed,
        [home(press), measured(REMOTE, json!({ "battery": 80 }))]
    );
    let hello = json!({ "type": "hello", "devices": [
        { "id": "0x2", "name": "Lamp", "kind": "light",
          "state": { "on": true, "brightness": null }, "levels": { "temperature": null } }
    ]});
    assert_eq!(
        lamp,
        [home(hello), measured("0x2", json!({ "temperature": 40 }))]
    );
}

fn of_type(ieee: &str, kind: &str, features: &[&str]) -> Value {
    let features: Vec<_> = features
        .iter()
        .map(|name| json!({ "name": name, "property": name }))
        .collect();
    device(ieee, kind, json!([{ "type": kind, "features": features }]))
}

fn hello_of(kind: &str, state: Value) -> Said {
    home(json!({ "type": "hello", "devices": [
        { "id": BULB, "name": kind, "kind": kind, "state": state }
    ]}))
}

fn known(kind: &str, features: &[&str], first: Value) -> (Translator, Vec<Said>, Vec<Said>) {
    let (mut translator, asked) = paired(json!([of_type(BULB, kind, features)]));
    let said = heard(&mut translator, &format!("zigbee2mqtt/{kind}"), first);
    (translator, asked, said)
}

#[test]
fn a_plug_is_announced_and_switched() {
    let exposes = json!([{ "type": "switch", "features": [
        { "name": "state", "property": "state" }
    ]}]);
    let (mut translator, asked) = paired(json!([device(BULB, "plug", exposes)]));
    let first = json!({ "state": "OFF" });
    let said = heard(&mut translator, "zigbee2mqtt/plug", first);
    assert_eq!(
        asked,
        [mqtt("zigbee2mqtt/plug/get", json!({ "state": "" }))]
    );
    assert_eq!(said, [hello_of("plug", json!({ "on": false }))]);

    for (id, kind, state, on) in [(1, "turn_on", "ON", true), (2, "turn_off", "OFF", false)] {
        assert_eq!(
            told(&mut translator, command(id, BULB, json!({ "type": kind }))),
            [mqtt("zigbee2mqtt/plug/set", json!({ "state": state }))]
        );
        assert_eq!(
            heard(
                &mut translator,
                "zigbee2mqtt/plug",
                json!({ "state": state })
            ),
            [home(
                json!({ "id": id, "type": "confirmed", "state": { "on": on } })
            )]
        );
    }
    assert_eq!(
        told(
            &mut translator,
            command(3, BULB, json!({ "type": "set_brightness", "percent": 4 }))
        ),
        [home(
            json!({ "id": 3, "type": "failed", "reason": "plug does not know this command" })
        )]
    );
}

#[test]
fn a_switch_with_several_ways_is_left_out() {
    let exposes = json!([{ "type": "switch", "endpoint": "l1", "features": [
        { "name": "state", "property": "state_l1", "endpoint": "l1" }
    ]}]);

    let (_, said) = paired(json!([device(BULB, "Two ways", exposes)]));

    assert_eq!(said, []);
}

#[test]
fn a_cover_is_announced_and_moved() {
    let first = json!({ "state": "OPEN", "position": 40 });
    let (mut translator, asked, said) = known("cover", &["state", "position"], first);
    assert_eq!(
        asked,
        [mqtt("zigbee2mqtt/cover/get", json!({ "position": "" }))]
    );
    assert_eq!(
        said,
        [hello_of("cover", json!({ "open": true, "position": 40 }))]
    );

    for (sent, set) in [
        (json!({ "type": "open" }), json!({ "state": "OPEN" })),
        (json!({ "type": "close" }), json!({ "state": "CLOSE" })),
        (json!({ "type": "stop" }), json!({ "state": "STOP" })),
        (
            json!({ "type": "set_position", "percent": 30 }),
            json!({ "position": 30 }),
        ),
    ] {
        assert_eq!(
            told(&mut translator, command(1, BULB, sent)),
            [mqtt("zigbee2mqtt/cover/set", set)]
        );
        heard(
            &mut translator,
            "zigbee2mqtt/cover",
            json!({ "position": 0 }),
        );
    }
    let report = |open, position| {
        home(
            json!({ "type": "state", "device": BULB, "state": { "open": open, "position": position } }),
        )
    };
    for (position, expected) in [
        (1, report(true, 1)),
        (0, report(false, 0)),
        (120, report(true, 100)),
    ] {
        assert_eq!(
            heard(
                &mut translator,
                "zigbee2mqtt/cover",
                json!({ "position": position })
            ),
            [expected]
        );
    }
    assert_eq!(
        heard(
            &mut translator,
            "zigbee2mqtt/cover",
            json!({ "state": "STOP" })
        ),
        []
    );
}

#[test]
fn a_cover_without_positions_only_opens_closes_and_stops() {
    let (mut translator, asked, said) = known("cover", &["state"], json!({ "state": "CLOSE" }));
    assert_eq!(
        asked,
        [mqtt("zigbee2mqtt/cover/get", json!({ "state": "" }))]
    );
    let state = |open| json!({ "open": open, "position": null });
    assert_eq!(said, [hello_of("cover", state(false))]);

    assert_eq!(
        told(
            &mut translator,
            command(1, BULB, json!({ "type": "set_position", "percent": 30 }))
        ),
        [home(
            json!({ "id": 1, "type": "failed", "reason": "cover does not know this command" })
        )]
    );
    let report = |open| json!({ "type": "state", "device": BULB, "state": state(open) });
    let mut hear = |state: &str| {
        heard(
            &mut translator,
            "zigbee2mqtt/cover",
            json!({ "state": state }),
        )
    };
    assert_eq!(hear("STOP"), [home(report(true))]);
    assert_eq!(hear("CLOSE"), [home(report(false))]);
    assert_eq!(hear("OPEN"), [home(report(true))]);
    assert_eq!(hear("???"), []);
}

#[test]
fn a_thermostat_is_announced_set_and_measures_the_temperature() {
    for setpoint in ["current_heating_setpoint", "occupied_heating_setpoint"] {
        let first = json!({ setpoint: 19.5, "local_temperature": 18.2 });
        let features = [setpoint, "local_temperature"];
        let (mut translator, asked, said) = known("climate", &features, first);
        assert_eq!(
            asked,
            [mqtt("zigbee2mqtt/climate/get", json!({ setpoint: "" }))]
        );
        assert_eq!(
            said,
            [
                home(json!({ "type": "hello", "devices": [{
                    "id": BULB, "name": "climate", "kind": "thermostat",
                    "state": { "target": 19.5 }, "levels": { "temperature": null }
                }]})),
                home(
                    json!({ "type": "measured", "device": BULB, "levels": { "temperature": 18.2 } })
                ),
            ]
        );

        let set = command(1, BULB, json!({ "type": "set_target", "target": 21.5 }));
        assert_eq!(
            told(&mut translator, set),
            [mqtt("zigbee2mqtt/climate/set", json!({ setpoint: 21.5 }))]
        );
        assert_eq!(
            heard(
                &mut translator,
                "zigbee2mqtt/climate",
                json!({ setpoint: 21.5 })
            ),
            [home(
                json!({ "id": 1, "type": "confirmed", "state": { "target": 21.5 } })
            )]
        );
        for (told, kept) in [(4.0, 5.0), (40.0, 35.0)] {
            assert_eq!(
                heard(
                    &mut translator,
                    "zigbee2mqtt/climate",
                    json!({ setpoint: told })
                ),
                [home(
                    json!({ "type": "state", "device": BULB, "state": { "target": kept } })
                )]
            );
        }
        let nowhere = command(2, BULB, json!({ "type": "set_target" }));
        assert_eq!(
            told(&mut translator, nowhere),
            [home(
                json!({ "id": 2, "type": "failed", "reason": "climate does not know this command" })
            )]
        );
    }
}

#[test]
fn a_thermostat_that_measures_the_temperature_by_itself_tells_it_once() {
    let mut thermostat = of_type(
        BULB,
        "climate",
        &["current_heating_setpoint", "local_temperature"],
    );
    let exposes = thermostat["definition"]["exposes"].as_array_mut().unwrap();
    exposes.push(json!({ "type": "numeric", "name": "temperature", "property": "temperature" }));
    let (mut translator, _) = paired(json!([thermostat]));

    let told = json!({ "temperature": 18.2, "local_temperature": 18.0 });
    assert_eq!(
        heard(&mut translator, "zigbee2mqtt/climate", told),
        [home(
            json!({ "type": "measured", "device": BULB, "levels": { "temperature": 18.2 } })
        )]
    );
}

const SPOT: &str = "0x0017880100aabbcc";

/// A light with white tones from 2200 K to 4000 K, told in mireds: 455 to 250.
fn spot(color_temp: Value) -> Value {
    let mut exposes = light_exposes(true);
    exposes[0]["features"]
        .as_array_mut()
        .unwrap()
        .push(color_temp);
    device(SPOT, "Spot", exposes)
}

fn white_tones(fewest: u64, most: u64) -> Value {
    json!({ "type": "numeric", "name": "color_temp", "property": "color_temp",
            "unit": "mired", "value_min": fewest, "value_max": most })
}

fn white_state(on: bool, brightness: u8, kelvin: u64) -> Value {
    let white = json!({ "kelvin": kelvin, "warmest": 2200, "coolest": 4000 });
    json!({ "on": on, "brightness": brightness, "white": white })
}

#[test]
fn a_light_with_white_tones_is_announced_with_its_range_in_kelvins() {
    let (mut translator, _) = paired(json!([spot(white_tones(250, 455))]));

    let said = heard(
        &mut translator,
        "zigbee2mqtt/Spot",
        json!({ "state": "ON", "brightness": 152, "color_temp": 370 }),
    );

    assert_eq!(
        said,
        [home(json!({ "type": "hello", "devices": [
            { "id": SPOT, "name": "Spot", "kind": "light", "state": white_state(true, 60, 2700) }
        ]}))]
    );
}

#[test]
fn a_light_with_white_tones_that_does_not_tell_one_keeps_the_last_or_its_coolest() {
    let (mut translator, _) = paired(json!([spot(white_tones(250, 455))]));

    let first = heard(
        &mut translator,
        "zigbee2mqtt/Spot",
        json!({ "state": "ON", "brightness": 152 }),
    );
    heard(
        &mut translator,
        "zigbee2mqtt/Spot",
        json!({ "state": "ON", "brightness": 152, "color_temp": 455 }),
    );
    let after = heard(
        &mut translator,
        "zigbee2mqtt/Spot",
        json!({ "state": "OFF", "color_temp": 0 }),
    );
    let beyond = heard(
        &mut translator,
        "zigbee2mqtt/Spot",
        json!({ "state": "OFF", "brightness": 152, "color_temp": 100 }),
    );

    let hello = home(json!({ "type": "hello", "devices": [
        { "id": SPOT, "name": "Spot", "kind": "light", "state": white_state(true, 60, 4000) }
    ]}));
    assert_eq!(first, [hello]);
    let state = |state| home(json!({ "type": "state", "device": SPOT, "state": state }));
    assert_eq!(after, [state(white_state(false, 60, 2200))]);
    assert_eq!(beyond, [state(white_state(false, 60, 4000))]);
}

#[test]
fn a_light_tells_its_white_tones_whichever_way_round_or_takes_common_ones() {
    for (color_temp, warmest, coolest) in [
        (white_tones(455, 250), 2200, 4000),
        (
            json!({ "type": "numeric", "name": "color_temp", "property": "color_temp" }),
            2000,
            6650,
        ),
        (white_tones(0, 0), 2000, 6650),
    ] {
        let (mut translator, _) = paired(json!([spot(color_temp)]));
        let said = heard(
            &mut translator,
            "zigbee2mqtt/Spot",
            json!({ "state": "ON", "brightness": 254, "color_temp": 300 }),
        );
        let white = json!({ "kelvin": 3350, "warmest": warmest, "coolest": coolest });
        assert_eq!(
            said,
            [home(json!({ "type": "hello", "devices": [
                { "id": SPOT, "name": "Spot", "kind": "light",
                  "state": { "on": true, "brightness": 100, "white": white } }
            ]}))]
        );
    }
}

#[test]
fn a_color_temperature_is_sent_in_mireds_with_a_brightness_if_asked() {
    let (mut translator, _) = paired(json!([spot(white_tones(250, 455)), bulb()]));
    heard(
        &mut translator,
        "zigbee2mqtt/Spot",
        json!({ "state": "ON", "brightness": 152, "color_temp": 370 }),
    );
    heard(
        &mut translator,
        "zigbee2mqtt/Bulb",
        json!({ "state": "OFF" }),
    );

    let warm = |id, command_said: Value| command(id, SPOT, command_said);
    let cool = told(
        &mut translator,
        warm(
            1,
            json!({ "type": "set_color_temperature", "kelvin": 4000 }),
        ),
    );
    let confirmed = heard(
        &mut translator,
        "zigbee2mqtt/Spot",
        json!({ "state": "ON", "brightness": 152, "color_temp": 250 }),
    );
    let dim = told(
        &mut translator,
        warm(
            2,
            json!({ "type": "set_color_temperature", "kelvin": 2700, "percent": 25 }),
        ),
    );
    let without_kelvin = told(
        &mut translator,
        warm(3, json!({ "type": "set_color_temperature", "kelvin": 0 })),
    );
    let bulb = told(
        &mut translator,
        command(
            4,
            BULB,
            json!({ "type": "set_color_temperature", "kelvin": 2700 }),
        ),
    );

    assert_eq!(
        cool,
        [mqtt(
            "zigbee2mqtt/Spot/set",
            json!({ "state": "ON", "color_temp": 250 })
        )]
    );
    assert_eq!(
        confirmed,
        [home(
            json!({ "id": 1, "type": "confirmed", "state": white_state(true, 60, 4000) })
        )]
    );
    assert_eq!(
        dim,
        [mqtt(
            "zigbee2mqtt/Spot/set",
            json!({ "state": "ON", "color_temp": 370, "brightness": 64 })
        )]
    );
    let failed = |id, reason: &str| home(json!({ "id": id, "type": "failed", "reason": reason }));
    assert_eq!(
        without_kelvin,
        [failed(3, "Spot does not know this command")]
    );
    assert_eq!(bulb, [failed(4, "Bulb has no white tones")]);
}

#[test]
fn a_light_with_white_tones_that_cannot_be_dimmed_takes_no_brightness_with_them() {
    let exposes = json!([{ "type": "light", "features": [
        { "type": "binary", "name": "state", "property": "state" },
        white_tones(250, 455)
    ]}]);
    let (mut translator, _) = paired(json!([device(SPOT, "Spot", exposes)]));
    heard(
        &mut translator,
        "zigbee2mqtt/Spot",
        json!({ "state": "OFF" }),
    );

    let said = told(
        &mut translator,
        command(
            1,
            SPOT,
            json!({ "type": "set_color_temperature", "kelvin": 2200, "percent": 40 }),
        ),
    );

    assert_eq!(
        said,
        [mqtt(
            "zigbee2mqtt/Spot/set",
            json!({ "state": "ON", "color_temp": 455 })
        )]
    );
}

#[test]
fn kelvins_and_mireds_are_turned_into_each_other_to_the_nearest_50_kelvins() {
    for (kelvin, mired) in [(2200, 455), (2700, 370), (4000, 250), (6500, 154)] {
        assert_eq!(mired_of(kelvin), mired);
        assert_eq!(kelvin_of(mired), kelvin);
    }
    assert_eq!(kelvin_of(0), 10_000);
    assert_eq!(kelvin_of(2000), 1000);
    assert_eq!(mired_of(0), 1_000_000);
}

#[test]
fn the_large_messages_of_zigbee2mqtt_are_taken() {
    let options = connection_to("mqtt://mosquitto:1884");

    assert_eq!(options.broker_address(), ("mosquitto".to_owned(), 1884));
    assert_eq!(options.keep_alive(), Duration::from_secs(30));
    assert_eq!(options.max_packet_size(), 16_777_216);
}

fn hue_switch(actions: &[&str]) -> Value {
    let exposes =
        json!([{ "type": "enum", "name": "action", "property": "action", "values": actions }]);
    device(REMOTE, "Remote", exposes)
}

#[test]
fn a_switch_with_several_buttons_tells_which_one_was_pressed() {
    let (mut translator, said) = paired(json!([hue_switch(&[
        "on_press",
        "on_press_release",
        "on_hold",
        "on_hold_release",
        "off_press",
        "off_press_release",
        "off_hold",
        "off_hold_release",
        "dial_press_release",
    ])]));
    let hello = json!({ "type": "hello", "devices": [
        { "id": REMOTE, "name": "Remote", "kind": "button", "buttons": ["On", "Off"] }
    ]});
    assert_eq!(said, [home(hello)]);

    for (action, expected) in [
        ("on_press", None),
        ("on_press_release", Some(("On", "short"))),
        ("off_press", None),
        ("off_hold", Some(("Off", "long"))),
        ("off_hold", None),
        ("off_hold", None),
        ("off_hold_release", None),
        ("off_hold", Some(("Off", "long"))),
        ("on_hold", Some(("On", "long"))),
        ("on_hold", None),
        ("on_press", None),
        ("on_hold", Some(("On", "long"))),
        ("dial_press_release", None),
        ("on", None),
        ("", None),
    ] {
        let said = heard(
            &mut translator,
            "zigbee2mqtt/Remote",
            json!({ "action": action }),
        );
        let expected: Vec<_> = expected
            .map(|(button, press)| {
                home(json!({
                    "type": "pressed", "device": REMOTE, "button": button, "press": press
                }))
            })
            .into_iter()
            .collect();
        assert_eq!(said, expected, "{action}");
    }
}
