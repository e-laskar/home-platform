use rumqttc::{AsyncClient, Event, MqttOptions, Packet, QoS};
use serde_json::{Value, json};
use std::{
    fmt,
    sync::{Arc, Mutex},
    time::Duration,
};
use testcontainers::{
    ContainerAsync, GenericImage, ImageExt,
    core::{IntoContainerPort, WaitFor},
    runners::AsyncRunner,
};

const MQTT: u16 = 1883;

struct Paired {
    name: String,
    ieee_address: String,
    exposes: Value,
    state: Value,
    online: bool,
}

pub struct FakeZigbee2Mqtt {
    _broker: ContainerAsync<GenericImage>,
    pub port: u16,
    client: AsyncClient,
    paired: Arc<Mutex<Vec<Paired>>>,
}

impl fmt::Debug for FakeZigbee2Mqtt {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Zigbee2MQTT on port {}", self.port)
    }
}

pub fn light(name: &str, state: Value) -> (String, Value, Value) {
    let features = json!([
        { "type": "binary", "name": "state", "property": "state", "value_on": "ON", "value_off": "OFF" },
        { "type": "numeric", "name": "brightness", "property": "brightness", "value_min": 0, "value_max": 254 }
    ]);
    let exposes = json!([{ "type": "light", "features": features }]);
    (name.to_owned(), exposes, state)
}

/// A light with white tones, in mireds as Zigbee2MQTT tells them: the coolest is the fewest.
pub fn white_light(name: &str, coolest: u32, warmest: u32, state: Value) -> (String, Value, Value) {
    let features = json!([
        { "type": "binary", "name": "state", "property": "state", "value_on": "ON", "value_off": "OFF" },
        { "type": "numeric", "name": "brightness", "property": "brightness", "value_min": 0, "value_max": 254 },
        { "type": "numeric", "name": "color_temp", "property": "color_temp", "unit": "mired", "value_min": coolest, "value_max": warmest }
    ]);
    let exposes = json!([{ "type": "light", "features": features }]);
    (name.to_owned(), exposes, state)
}

pub fn button(name: &str) -> (String, Value, Value) {
    let exposes = json!([
        { "type": "enum", "name": "action", "property": "action", "values": ["single", "double", "hold"] },
        { "type": "numeric", "name": "battery", "property": "battery" }
    ]);
    (name.to_owned(), exposes, json!({}))
}

pub fn hue_dimmer_switch(name: &str) -> (String, Value, Value) {
    let actions: Vec<_> = ["on", "up", "down", "off"]
        .iter()
        .flat_map(|button| {
            ["press", "press_release", "hold", "hold_release"]
                .map(|happens| format!("{button}_{happens}"))
        })
        .collect();
    let exposes = json!([
        { "type": "numeric", "name": "battery", "property": "battery" },
        { "type": "enum", "name": "action", "property": "action", "values": actions }
    ]);
    (name.to_owned(), exposes, json!({}))
}

pub fn sensor(name: &str, reports: &str) -> (String, Value, Value) {
    let exposes = json!([
        { "type": "numeric", "name": "battery", "property": "battery" },
        { "type": "binary", "name": reports, "property": reports }
    ]);
    (name.to_owned(), exposes, json!({ "battery": 90 }))
}

pub fn climate_sensor(name: &str) -> (String, Value, Value) {
    let measured = ["battery", "temperature", "humidity"]
        .map(|level| json!({ "type": "numeric", "name": level, "property": level }));
    (name.to_owned(), json!(measured), json!({}))
}

pub fn controlled(name: &str, kind: &str, state: Value) -> (String, Value, Value) {
    let features: Vec<_> = state
        .as_object()
        .unwrap()
        .keys()
        .map(|name| json!({ "name": name, "property": name }))
        .collect();
    let exposes = json!([{ "type": kind, "features": features }]);
    (name.to_owned(), exposes, state)
}

fn bridge_devices(paired: &[Paired]) -> Value {
    let coordinator = json!({
        "ieee_address": "0x00124b0000000000", "friendly_name": "Coordinator",
        "type": "Coordinator", "supported": true, "interview_completed": true, "definition": null
    });
    let devices = paired.iter().map(|device| {
        json!({
            "ieee_address": device.ieee_address, "friendly_name": device.name,
            "type": "Router", "supported": true, "interview_completed": true,
            "definition": { "model": "FAKE", "vendor": "Fake", "exposes": device.exposes }
        })
    });
    Value::Array(std::iter::once(coordinator).chain(devices).collect())
}

impl FakeZigbee2Mqtt {
    pub async fn start(devices: Vec<(String, Value, Value)>, id: fn(&str) -> String) -> Self {
        let broker = GenericImage::new("eclipse-mosquitto", "2")
            .with_exposed_port(MQTT.tcp())
            .with_wait_for(WaitFor::message_on_either_std("running"))
            .with_cmd(["mosquitto", "-c", "/mosquitto-no-auth.conf"])
            .start()
            .await
            .expect("Mosquitto starts");
        let port = broker.get_host_port_ipv4(MQTT).await.unwrap();
        let paired = devices
            .into_iter()
            .map(|(name, exposes, state)| Paired {
                ieee_address: id(&name),
                name,
                exposes,
                state,
                online: true,
            })
            .collect();
        let mut options = MqttOptions::new("fake-zigbee2mqtt", "127.0.0.1", port);
        options.set_keep_alive(Duration::from_secs(5));
        options.set_max_packet_size(1024 * 1024, 1024 * 1024);
        let (client, mut events) = AsyncClient::new(options, 64);
        let fake = Self {
            _broker: broker,
            port,
            client: client.clone(),
            paired: Arc::new(Mutex::new(paired)),
        };
        let paired = fake.paired.clone();
        let (connected, mut ready) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok(event) = events.poll().await {
                match event {
                    Event::Incoming(Packet::ConnAck(_)) => {
                        let _ = connected.send(());
                    }
                    Event::Incoming(Packet::Publish(message)) => {
                        let payload =
                            serde_json::from_slice(&message.payload).unwrap_or(Value::Null);
                        heard(&client, &paired, &message.topic, payload).await;
                    }
                    _ => {}
                }
            }
        });
        ready.recv().await.expect("the fake Zigbee2MQTT connects");
        for topic in ["zigbee2mqtt/+/set", "zigbee2mqtt/+/get"] {
            fake.client
                .subscribe(topic, QoS::AtLeastOnce)
                .await
                .unwrap();
        }
        let names: Vec<String> = lock(&fake.paired)
            .iter()
            .map(|device| device.name.clone())
            .collect();
        fake.publish_definitions().await;
        fake.publish_devices().await;
        for name in names {
            fake.publish(
                &format!("zigbee2mqtt/{name}/availability"),
                json!({ "state": "online" }),
                true,
            )
            .await;
        }
        fake
    }

    async fn publish(&self, topic: &str, payload: Value, retain: bool) {
        self.client
            .publish(topic, QoS::AtLeastOnce, retain, payload.to_string())
            .await
            .unwrap();
    }

    /// As large as the one the real Zigbee2MQTT publishes before any device is paired.
    async fn publish_definitions(&self) {
        let definitions = json!({ "clusters": "x".repeat(230_000) });
        self.publish("zigbee2mqtt/bridge/definitions", definitions, true)
            .await;
    }

    async fn publish_devices(&self) {
        let devices = bridge_devices(&lock(&self.paired));
        self.publish("zigbee2mqtt/bridge/devices", devices, true)
            .await;
    }

    pub async fn report(&self, name: &str, change: Value) {
        let state = {
            let mut paired = lock(&self.paired);
            let device = paired
                .iter_mut()
                .find(|device| device.name == name)
                .unwrap();
            merge(&mut device.state, &change);
            device.state.clone()
        };
        self.publish(&format!("zigbee2mqtt/{name}"), state, false)
            .await;
    }

    pub async fn act(&self, name: &str, action: &str) {
        let payload = json!({ "action": action, "battery": 90, "linkquality": 120 });
        self.publish(&format!("zigbee2mqtt/{name}"), payload, false)
            .await;
    }

    pub async fn go_offline(&self, name: &str) {
        for device in lock(&self.paired)
            .iter_mut()
            .filter(|device| device.name == name)
        {
            device.online = false;
        }
        let topic = format!("zigbee2mqtt/{name}/availability");
        self.publish(&topic, json!({ "state": "offline" }), true)
            .await;
    }

    pub async fn pair(
        &self,
        (name, exposes, state): (String, Value, Value),
        id: fn(&str) -> String,
    ) {
        lock(&self.paired).push(Paired {
            ieee_address: id(&name),
            name: name.clone(),
            exposes,
            state,
            online: true,
        });
        let topic = format!("zigbee2mqtt/{name}/availability");
        self.publish(&topic, json!({ "state": "online" }), true)
            .await;
        self.publish_devices().await;
    }
}

fn lock(paired: &Mutex<Vec<Paired>>) -> std::sync::MutexGuard<'_, Vec<Paired>> {
    paired.lock().unwrap()
}

fn merge(state: &mut Value, change: &Value) {
    if let (Some(state), Some(change)) = (state.as_object_mut(), change.as_object()) {
        for (key, value) in change {
            state.insert(key.clone(), value.clone());
        }
    }
}

async fn heard(client: &AsyncClient, paired: &Mutex<Vec<Paired>>, topic: &str, payload: Value) {
    let Some((name, verb)) = topic
        .strip_prefix("zigbee2mqtt/")
        .and_then(|rest| rest.rsplit_once('/'))
    else {
        return;
    };
    let state = {
        let mut paired = lock(paired);
        let Some(device) = paired
            .iter_mut()
            .find(|device| device.name == name && device.online)
        else {
            return;
        };
        if verb == "set" {
            merge(&mut device.state, &payload);
        }
        device.state.clone()
    };
    client
        .publish(
            format!("zigbee2mqtt/{name}"),
            QoS::AtLeastOnce,
            false,
            state.to_string(),
        )
        .await
        .unwrap();
}
