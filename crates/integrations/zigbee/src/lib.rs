//! Brings the Zigbee lights, buttons and sensors that Zigbee2MQTT has paired to the home.

use rumqttc::{AsyncClient, Event, MqttOptions, Packet, QoS};
use serde_json::{Value, json};
use std::{collections::VecDeque, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Stdout},
    sync::mpsc,
};

#[derive(Debug, PartialEq)]
pub enum Said {
    Home(Value),
    Mqtt { topic: String, payload: Value },
}

enum Kind {
    Light { dimmable: bool },
    Button,
    Contact,
    Motion { property: &'static str },
    Climate,
}

const MEASURES: [&str; 3] = ["temperature", "humidity", "battery"];

struct Device {
    ieee_address: String,
    name: String,
    kind: Kind,
    measures: Vec<&'static str>,
    online: bool,
    last: Option<Value>,
    waiting: VecDeque<u64>,
}

pub struct Translator {
    base_topic: String,
    devices: Vec<Device>,
}

impl Translator {
    pub fn new(base_topic: &str) -> Self {
        Self {
            base_topic: base_topic.to_owned(),
            devices: Vec::new(),
        }
    }

    pub fn started(&mut self) -> Vec<Said> {
        vec![Said::Home(json!({ "type": "hello", "devices": [] }))]
    }

    pub fn subscriptions(&self) -> Vec<String> {
        vec![format!("{}/#", self.base_topic)]
    }

    pub fn from_mqtt(&mut self, topic: &str, payload: &[u8]) -> Vec<Said> {
        let Some(rest) = topic
            .strip_prefix(&self.base_topic)
            .and_then(|rest| rest.strip_prefix('/'))
        else {
            return Vec::new();
        };
        let payload: Value = serde_json::from_slice(payload)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(payload).into_owned()));
        if rest == "bridge/devices" {
            return self.paired(&payload);
        }
        if let Some(name) = rest.strip_suffix("/availability") {
            let availability = payload.get("state").unwrap_or(&payload);
            if let Some(device) = self.named(name) {
                device.online = availability != "offline";
            }
            return Vec::new();
        }
        let Some(device) = self.named(rest) else {
            return Vec::new();
        };
        let mut said = match device.kind {
            Kind::Light { dimmable } => device.told(&payload, dimmable),
            Kind::Button => device.acted(&payload),
            Kind::Contact => device.sensed(&payload["contact"], "closed", "open"),
            Kind::Motion { property } => device.sensed(&payload[property], "motion", "no_motion"),
            Kind::Climate => Vec::new(),
        };
        said.extend(device.measured(&payload));
        said
    }

    pub fn from_home(&mut self, line: &str) -> Vec<Said> {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let Some(id) = message["id"].as_u64() else {
            return Vec::new();
        };
        let failed = |reason: String| {
            vec![Said::Home(
                json!({ "id": id, "type": "failed", "reason": reason }),
            )]
        };
        match message["type"].as_str() {
            Some("simulate") => failed("Zigbee devices cannot be simulated".to_owned()),
            Some("command") => {
                let ieee_address = message["device"].as_str().unwrap_or_default();
                let base_topic = self.base_topic.clone();
                let Some(device) = self
                    .devices
                    .iter_mut()
                    .find(|device| device.ieee_address == ieee_address)
                    .filter(|device| matches!(device.kind, Kind::Light { .. }))
                else {
                    return failed(format!("{ieee_address} is not a Zigbee light"));
                };
                if !device.online {
                    return failed(format!("{} is offline", device.name));
                }
                let command = &message["command"];
                let set = match (
                    command["type"].as_str(),
                    &device.kind,
                    command["percent"].as_u64(),
                ) {
                    (Some("turn_on"), _, _) => json!({ "state": "ON" }),
                    (Some("turn_off"), _, _) => json!({ "state": "OFF" }),
                    (Some("set_brightness"), Kind::Light { dimmable: false }, _) => {
                        return failed(format!("{} cannot be dimmed", device.name));
                    }
                    (Some("set_brightness"), _, Some(percent)) => {
                        json!({ "state": "ON", "brightness": brightness_of(percent) })
                    }
                    _ => return failed(format!("{} does not know this command", device.name)),
                };
                device.waiting.push_back(id);
                vec![Said::Mqtt {
                    topic: format!("{base_topic}/{}/set", device.name),
                    payload: set,
                }]
            }
            _ => Vec::new(),
        }
    }

    fn named(&mut self, name: &str) -> Option<&mut Device> {
        self.devices.iter_mut().find(|device| device.name == name)
    }

    fn paired(&mut self, list: &Value) -> Vec<Said> {
        let Some(list) = list.as_array() else {
            return Vec::new();
        };
        let usable: Vec<_> = list.iter().filter_map(usable).collect();
        self.devices.retain(|device| {
            usable
                .iter()
                .any(|(ieee_address, ..)| *ieee_address == device.ieee_address)
        });
        let mut said = Vec::new();
        let mut known_at_once = Vec::new();
        for (ieee_address, name, kind, measures) in usable {
            if let Some(known) = self
                .devices
                .iter_mut()
                .find(|device| device.ieee_address == ieee_address)
            {
                known.name = name;
                continue;
            }
            let device = Device {
                ieee_address,
                name,
                kind,
                measures,
                online: true,
                last: None,
                waiting: VecDeque::new(),
            };
            match device.kind {
                Kind::Light { .. } => said.push(Said::Mqtt {
                    topic: format!("{}/{}/get", self.base_topic, device.name),
                    payload: json!({ "state": "" }),
                }),
                Kind::Button => known_at_once.push(device.announced(json!({ "kind": "button" }))),
                Kind::Contact => known_at_once
                    .push(device.announced(json!({ "kind": "contact", "reading": null }))),
                Kind::Motion { .. } => known_at_once
                    .push(device.announced(json!({ "kind": "motion", "reading": null }))),
                Kind::Climate => known_at_once.push(device.announced(json!({ "kind": "climate" }))),
            }
            self.devices.push(device);
        }
        if !known_at_once.is_empty() {
            said.push(Said::Home(
                json!({ "type": "hello", "devices": known_at_once }),
            ));
        }
        said
    }
}

impl Device {
    fn announced(&self, mut device: Value) -> Value {
        device["id"] = json!(self.ieee_address);
        device["name"] = json!(self.name);
        if !self.measures.is_empty() {
            let unknown = self.measures.iter().map(|measure| (*measure, Value::Null));
            device["levels"] = unknown.collect();
        }
        device
    }

    fn measured(&self, payload: &Value) -> Vec<Said> {
        self.measures
            .iter()
            .filter(|measure| payload[**measure].is_number())
            .map(|measure| {
                let levels = json!({ *measure: payload[*measure] });
                Said::Home(
                    json!({ "type": "measured", "device": self.ieee_address, "levels": levels }),
                )
            })
            .collect()
    }

    fn told(&mut self, payload: &Value, dimmable: bool) -> Vec<Said> {
        let on = match payload["state"].as_str() {
            Some("ON") => true,
            Some("OFF") => false,
            _ => return Vec::new(),
        };
        let brightness = dimmable.then(|| {
            payload["brightness"]
                .as_u64()
                .map(percent_of)
                .or_else(|| {
                    self.last.as_ref()?["brightness"]
                        .as_u64()
                        .and_then(|percent| u8::try_from(percent).ok())
                })
                .unwrap_or(100)
        });
        let state = json!({ "on": on, "brightness": brightness });
        let first = self.last.is_none();
        let changed = self.last.as_ref() != Some(&state);
        self.last = Some(state.clone());
        if first {
            let device = self.announced(json!({ "kind": "light", "state": state }));
            return vec![Said::Home(json!({ "type": "hello", "devices": [device] }))];
        }
        if let Some(id) = self.waiting.pop_front() {
            return vec![Said::Home(
                json!({ "id": id, "type": "confirmed", "state": state }),
            )];
        }
        if changed {
            return vec![Said::Home(
                json!({ "type": "state", "device": self.ieee_address, "state": state }),
            )];
        }
        Vec::new()
    }

    fn acted(&self, payload: &Value) -> Vec<Said> {
        let press = match payload["action"].as_str() {
            Some("single" | "press" | "toggle" | "on" | "off") => "short",
            Some("double") => "double",
            Some("hold" | "long" | "long_press") => "long",
            _ => return Vec::new(),
        };
        vec![Said::Home(
            json!({ "type": "pressed", "device": self.ieee_address, "press": press }),
        )]
    }

    fn sensed(&self, told: &Value, when_true: &str, when_false: &str) -> Vec<Said> {
        let Some(told) = told.as_bool() else {
            return Vec::new();
        };
        let reading = if told { when_true } else { when_false };
        vec![Said::Home(
            json!({ "type": "sensed", "device": self.ieee_address, "reading": reading }),
        )]
    }
}

fn usable(device: &Value) -> Option<(String, String, Kind, Vec<&'static str>)> {
    if device["supported"] == false {
        return None;
    }
    let exposes = device["definition"]["exposes"].as_array()?;
    let named = |features: &Value, name: &str| {
        features
            .as_array()
            .is_some_and(|features| features.iter().any(|feature| feature["name"] == name))
    };
    let measures: Vec<_> = MEASURES
        .into_iter()
        .filter(|measure| named(&device["definition"]["exposes"], measure))
        .collect();
    let kind = if let Some(light) = exposes.iter().find(|expose| expose["type"] == "light") {
        Kind::Light {
            dimmable: named(&light["features"], "brightness"),
        }
    } else if named(&device["definition"]["exposes"], "action") {
        Kind::Button
    } else if named(&device["definition"]["exposes"], "contact") {
        Kind::Contact
    } else if let Some(property) = ["occupancy", "presence"]
        .into_iter()
        .find(|property| named(&device["definition"]["exposes"], property))
    {
        Kind::Motion { property }
    } else if measures.iter().any(|measure| *measure != "battery") {
        Kind::Climate
    } else {
        return None;
    };
    let ieee_address = device["ieee_address"].as_str()?.to_owned();
    let name = device["friendly_name"].as_str()?.to_owned();
    Some((ieee_address, name, kind, measures))
}

pub fn percent_of(brightness: u64) -> u8 {
    let percent = (brightness.min(254) * 100 + 127) / 254;
    u8::try_from(percent.clamp(1, 100)).unwrap_or(100)
}

pub fn brightness_of(percent: u64) -> u64 {
    (percent.min(100) * 254 + 50) / 100
}

pub fn address_of(broker: &str) -> (String, u16) {
    let address = broker.strip_prefix("mqtt://").unwrap_or(broker);
    let address = address.trim_end_matches('/');
    match address.rsplit_once(':') {
        Some((host, port)) => (host.to_owned(), port.parse().unwrap_or(1883)),
        None => (address.to_owned(), 1883),
    }
}

enum Heard {
    Connected,
    Message(String, Vec<u8>),
}

pub async fn run(broker: &str, base_topic: &str) {
    let (host, port) = address_of(broker);
    let mut options = MqttOptions::new(format!("home-platform-{}", std::process::id()), host, port);
    options.set_keep_alive(Duration::from_secs(30));
    let (client, mut events) = AsyncClient::new(options, 256);
    let (heard, mut hearing) = mpsc::unbounded_channel();
    let broker = broker.to_owned();
    tokio::spawn(async move {
        let mut reached = true;
        loop {
            let event = match events.poll().await {
                Ok(Event::Incoming(Packet::ConnAck(_))) => Heard::Connected,
                Ok(Event::Incoming(Packet::Publish(message))) => {
                    Heard::Message(message.topic, message.payload.to_vec())
                }
                Ok(_) => continue,
                Err(error) => {
                    if reached {
                        eprintln!("zigbee: the MQTT broker {broker} cannot be reached: {error}");
                    }
                    reached = false;
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
            };
            reached = true;
            if heard.send(event).is_err() {
                return;
            }
        }
    });
    let mut translator = Translator::new(base_topic);
    let mut output = tokio::io::stdout();
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let started = translator.started();
    say(&client, &mut output, started).await;
    loop {
        let said = tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) => translator.from_home(&line),
                _ => return,
            },
            Some(event) = hearing.recv() => match event {
                Heard::Connected => {
                    for topic in translator.subscriptions() {
                        if let Err(error) = client.try_subscribe(topic, QoS::AtLeastOnce) {
                            eprintln!("zigbee: could not listen to Zigbee2MQTT: {error}");
                        }
                    }
                    Vec::new()
                }
                Heard::Message(topic, payload) => translator.from_mqtt(&topic, &payload),
            },
        };
        say(&client, &mut output, said).await;
    }
}

async fn say(client: &AsyncClient, output: &mut Stdout, said: Vec<Said>) {
    for said in said {
        match said {
            Said::Home(message) => {
                let line = format!("{message}\n");
                let written = output.write_all(line.as_bytes()).await;
                if written.and(output.flush().await).is_err() {
                    std::process::exit(1);
                }
            }
            Said::Mqtt { topic, payload } => {
                if let Err(error) =
                    client.try_publish(topic, QoS::AtLeastOnce, false, payload.to_string())
                {
                    eprintln!("zigbee: could not tell Zigbee2MQTT: {error}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
