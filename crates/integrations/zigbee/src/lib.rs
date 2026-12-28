//! Brings the Zigbee devices that Zigbee2MQTT has paired to the home.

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
    Light {
        dimmable: bool,
        /// The warmest and coolest color temperatures, in kelvins, of a light with white tones.
        white: Option<(u64, u64)>,
    },
    Plug,
    Cover {
        positioned: bool,
    },
    Thermostat {
        setpoint: &'static str,
    },
    Button,
    /// A switch with several buttons, by the names its actions give them, such as `on`.
    Switch {
        buttons: Vec<String>,
        /// The button being held, which repeats its action until it is released.
        held: Option<String>,
    },
    Contact,
    Motion {
        property: &'static str,
    },
    Climate,
}

impl Kind {
    fn asked_with(&self) -> Option<Value> {
        match self {
            Self::Light { .. } | Self::Plug | Self::Cover { positioned: false } => {
                Some(json!({ "state": "" }))
            }
            Self::Cover { positioned: true } => Some(json!({ "position": "" })),
            Self::Thermostat { setpoint } => Some(json!({ *setpoint: "" })),
            _ => None,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Light { .. } => "light",
            Self::Plug => "plug",
            Self::Cover { .. } => "cover",
            Self::Thermostat { .. } => "thermostat",
            Self::Button | Self::Switch { .. } => "button",
            Self::Contact => "contact",
            Self::Motion { .. } => "motion",
            Self::Climate => "climate",
        }
    }
}

const MEASURES: [&str; 3] = ["temperature", "humidity", "battery"];
const SETPOINTS: [&str; 2] = ["current_heating_setpoint", "occupied_heating_setpoint"];
const LOWEST_TARGET: f64 = 5.0;
const HIGHEST_TARGET: f64 = 35.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Measured {
    measure: &'static str,
    property: &'static str,
}

struct Device {
    ieee_address: String,
    name: String,
    kind: Kind,
    measures: Vec<Measured>,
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
            Kind::Light { .. } | Kind::Plug | Kind::Cover { .. } | Kind::Thermostat { .. } => {
                device.told(&payload)
            }
            Kind::Button => device.acted(&payload),
            Kind::Switch { .. } => device.switched(&payload),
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
                    .filter(|device| device.kind.asked_with().is_some())
                else {
                    return failed(format!(
                        "{ieee_address} is not a Zigbee device that takes commands"
                    ));
                };
                if !device.online {
                    return failed(format!("{} is offline", device.name));
                }
                let command = &message["command"];
                let kind = command["type"].as_str().unwrap_or_default();
                let percent = command["percent"].as_u64();
                let set = match (&device.kind, kind, percent) {
                    (Kind::Light { .. } | Kind::Plug, "turn_on", _) => json!({ "state": "ON" }),
                    (Kind::Light { .. } | Kind::Plug, "turn_off", _) => json!({ "state": "OFF" }),
                    (
                        Kind::Light {
                            dimmable: false, ..
                        },
                        "set_brightness",
                        _,
                    ) => {
                        return failed(format!("{} cannot be dimmed", device.name));
                    }
                    (Kind::Light { .. }, "set_brightness", Some(percent)) => {
                        json!({ "state": "ON", "brightness": brightness_of(percent) })
                    }
                    (Kind::Light { white: None, .. }, "set_color_temperature", _) => {
                        return failed(format!("{} has no white tones", device.name));
                    }
                    (Kind::Light { dimmable, .. }, "set_color_temperature", _)
                        if command["kelvin"].as_u64().is_some_and(|kelvin| kelvin > 0) =>
                    {
                        let kelvin = command["kelvin"].as_u64().unwrap_or(1);
                        let mut set = json!({ "state": "ON", "color_temp": mired_of(kelvin) });
                        if let (true, Some(percent)) = (*dimmable, percent) {
                            set["brightness"] = json!(brightness_of(percent));
                        }
                        set
                    }
                    (Kind::Cover { .. }, "open", _) => json!({ "state": "OPEN" }),
                    (Kind::Cover { .. }, "close", _) => json!({ "state": "CLOSE" }),
                    (Kind::Cover { .. }, "stop", _) => json!({ "state": "STOP" }),
                    (Kind::Cover { positioned: true }, "set_position", Some(percent)) => {
                        json!({ "position": percent })
                    }
                    (Kind::Thermostat { setpoint }, "set_target", _)
                        if command["target"].is_number() =>
                    {
                        json!({ *setpoint: command["target"] })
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
            let kind = device.kind.name();
            match (device.kind.asked_with(), &device.kind) {
                (Some(question), _) => said.push(Said::Mqtt {
                    topic: format!("{}/{}/get", self.base_topic, device.name),
                    payload: question,
                }),
                (None, Kind::Contact | Kind::Motion { .. }) => {
                    known_at_once.push(device.announced(json!({ "kind": kind, "reading": null })));
                }
                (None, Kind::Switch { buttons, .. }) => {
                    let buttons: Vec<_> = buttons.iter().map(|name| capitalized(name)).collect();
                    let announced = json!({ "kind": kind, "buttons": buttons });
                    known_at_once.push(device.announced(announced));
                }
                _ => known_at_once.push(device.announced(json!({ "kind": kind }))),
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
            let unknown = self.measures.iter();
            let unknown = unknown.map(|measured| (measured.measure, Value::Null));
            device["levels"] = unknown.collect();
        }
        device
    }

    fn measured(&self, payload: &Value) -> Vec<Said> {
        self.measures
            .iter()
            .filter(|measured| payload[measured.property].is_number())
            .map(|measured| {
                let levels = json!({ measured.measure: payload[measured.property] });
                Said::Home(
                    json!({ "type": "measured", "device": self.ieee_address, "levels": levels }),
                )
            })
            .collect()
    }

    fn state_in(&self, payload: &Value) -> Option<Value> {
        let last = |key: &str| self.last.as_ref()?[key].as_u64();
        let percent = |told: Option<u64>, key| told.or_else(|| last(key)).unwrap_or(100);
        let on = || match payload["state"].as_str() {
            Some("ON") => Some(true),
            Some("OFF") => Some(false),
            _ => None,
        };
        match self.kind {
            Kind::Light { dimmable, white } => {
                let on = on()?;
                let told = payload["brightness"]
                    .as_u64()
                    .map(percent_of)
                    .map(u64::from);
                let brightness = dimmable.then(|| percent(told, "brightness"));
                let mut light = json!({ "on": on, "brightness": brightness });
                if let Some((warmest, coolest)) = white {
                    let last_kelvin = || self.last.as_ref()?["white"]["kelvin"].as_u64();
                    let kelvin = payload["color_temp"]
                        .as_u64()
                        .filter(|mired| *mired > 0)
                        .map(kelvin_of)
                        .or_else(last_kelvin)
                        .unwrap_or(coolest)
                        .clamp(warmest, coolest);
                    light["white"] =
                        json!({ "kelvin": kelvin, "warmest": warmest, "coolest": coolest });
                }
                Some(light)
            }
            Kind::Plug => Some(json!({ "on": on()? })),
            Kind::Cover { positioned: true } => {
                let position = payload["position"].as_u64()?.min(100);
                Some(json!({ "open": position > 0, "position": position }))
            }
            Kind::Cover { positioned: false } => {
                let open = match payload["state"].as_str()? {
                    "CLOSE" => false,
                    "OPEN" | "STOP" => true,
                    _ => return None,
                };
                Some(json!({ "open": open, "position": null }))
            }
            Kind::Thermostat { setpoint } => {
                let target = payload[setpoint].as_f64()?;
                Some(json!({ "target": target.clamp(LOWEST_TARGET, HIGHEST_TARGET) }))
            }
            _ => None,
        }
    }

    fn told(&mut self, payload: &Value) -> Vec<Said> {
        let Some(state) = self.state_in(payload) else {
            return Vec::new();
        };
        let first = self.last.is_none();
        let changed = self.last.as_ref() != Some(&state);
        self.last = Some(state.clone());
        if first {
            let device = self.announced(json!({ "kind": self.kind.name(), "state": state }));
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

    /// A short press counts once released, so that a long one does not start as a short one.
    fn switched(&mut self, payload: &Value) -> Vec<Said> {
        let Kind::Switch { buttons, held } = &mut self.kind else {
            return Vec::new();
        };
        let Some((button, happened)) = payload["action"]
            .as_str()
            .and_then(|action| action.split_once('_'))
            .filter(|(button, _)| buttons.iter().any(|known| known == button))
        else {
            return Vec::new();
        };
        held.take_if(|held| happened != "hold" || held != button);
        let press = match happened {
            "press_release" => "short",
            "hold" if held.is_none() => {
                *held = Some(button.to_owned());
                "long"
            }
            _ => return Vec::new(),
        };
        vec![Said::Home(json!({
            "type": "pressed", "device": self.ieee_address,
            "button": capitalized(button), "press": press
        }))]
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

fn usable(device: &Value) -> Option<(String, String, Kind, Vec<Measured>)> {
    if device["supported"] == false {
        return None;
    }
    let exposes = device["definition"]["exposes"].as_array()?;
    let named = |features: &Value, name: &str| {
        features
            .as_array()
            .is_some_and(|features| features.iter().any(|feature| feature["name"] == name))
    };
    let of_type = |name: &str| exposes.iter().find(|expose| expose["type"] == name);
    let climate = of_type("climate").map(|climate| &climate["features"]);
    let mut measures: Vec<_> = MEASURES
        .into_iter()
        .filter(|measure| named(&device["definition"]["exposes"], measure))
        .map(|measure| Measured {
            measure,
            property: measure,
        })
        .collect();
    let kind = if let Some(light) = of_type("light") {
        Kind::Light {
            dimmable: named(&light["features"], "brightness"),
            white: white_tones_of(&light["features"]),
        }
    } else if let Some(cover) = of_type("cover") {
        Kind::Cover {
            positioned: named(&cover["features"], "position"),
        }
    } else if let Some((features, setpoint)) = climate.and_then(|features| {
        let setpoint = SETPOINTS.into_iter().find(|name| named(features, name))?;
        Some((features, setpoint))
    }) {
        let measured = measures.iter().any(|known| known.measure == "temperature");
        if !measured && named(features, "local_temperature") {
            measures.push(Measured {
                measure: "temperature",
                property: "local_temperature",
            });
        }
        Kind::Thermostat { setpoint }
    } else if of_type("switch").is_some_and(|switch| {
        let features = switch["features"].as_array();
        features.is_some_and(|features| features.iter().any(|one| one["property"] == "state"))
    }) {
        Kind::Plug
    } else if named(&device["definition"]["exposes"], "action") {
        match buttons_of(exposes) {
            buttons if buttons.is_empty() => Kind::Button,
            buttons => Kind::Switch {
                buttons,
                held: None,
            },
        }
    } else if named(&device["definition"]["exposes"], "contact") {
        Kind::Contact
    } else if let Some(property) = ["occupancy", "presence"]
        .into_iter()
        .find(|property| named(&device["definition"]["exposes"], property))
    {
        Kind::Motion { property }
    } else if measures.iter().any(|known| known.measure != "battery") {
        Kind::Climate
    } else {
        return None;
    };
    let ieee_address = device["ieee_address"].as_str()?.to_owned();
    let name = device["friendly_name"].as_str()?.to_owned();
    Some((ieee_address, name, kind, measures))
}

/// The buttons of a switch that tells, for each, when it is released and when it is held.
fn buttons_of(exposes: &[Value]) -> Vec<String> {
    let actions: Vec<_> = exposes
        .iter()
        .filter(|expose| expose["name"] == "action")
        .filter_map(|expose| expose["values"].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    actions
        .iter()
        .filter_map(|action| action.strip_suffix("_press_release"))
        .filter(|button| actions.contains(&format!("{button}_hold").as_str()))
        .map(str::to_owned)
        .collect()
}

fn capitalized(name: &str) -> String {
    let mut letters = name.chars();
    let first = letters.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

/// The warmest and coolest color temperatures of a light, in kelvins, from its `color_temp`
/// feature in mireds, where the warmest has the most.
fn white_tones_of(features: &Value) -> Option<(u64, u64)> {
    let features = features.as_array()?;
    let color_temp = features
        .iter()
        .find(|feature| feature["name"] == "color_temp")?;
    let fewest = color_temp["value_min"].as_u64().filter(|mired| *mired > 0);
    let most = color_temp["value_max"].as_u64().filter(|mired| *mired > 0);
    let (fewest, most) = (fewest.unwrap_or(150), most.unwrap_or(500));
    Some((kelvin_of(most.max(fewest)), kelvin_of(fewest.min(most))))
}

/// Kelvins from mireds, to the nearest 50 K, so that 2700 K, sent as 370 mireds, comes back
/// as 2700 K, not 2703 K.
pub fn kelvin_of(mired: u64) -> u64 {
    let kelvin = 1_000_000 / mired.max(1);
    ((kelvin + 25) / 50 * 50).clamp(1000, 10_000)
}

pub fn mired_of(kelvin: u64) -> u64 {
    (1_000_000 + kelvin / 2) / kelvin.max(1)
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

/// The largest message taken from the broker. Zigbee2MQTT tells everything it knows about its
/// devices at once, hundreds of kilobytes even before one is paired.
const LARGEST_MESSAGE: usize = 16 * 1024 * 1024;

pub fn connection_to(broker: &str) -> MqttOptions {
    let (host, port) = address_of(broker);
    let mut options = MqttOptions::new(format!("home-platform-{}", std::process::id()), host, port);
    options.set_keep_alive(Duration::from_secs(30));
    options.set_max_packet_size(LARGEST_MESSAGE, LARGEST_MESSAGE);
    options
}

enum Heard {
    Connected,
    Message(String, Vec<u8>),
}

pub async fn run(broker: &str, base_topic: &str) {
    let (client, mut events) = AsyncClient::new(connection_to(broker), 256);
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
