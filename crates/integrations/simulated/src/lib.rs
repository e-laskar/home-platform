//! Simulated lights, sensors and a button, an integration for development and tests without hardware.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufRead, Write},
    path::Path,
};

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Light {
    on: bool,
    brightness: Option<u8>,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    kitchen: Light,
    living_room: Light,
}

impl Kept {
    const FIRST: Self = Self {
        kitchen: Light {
            on: false,
            brightness: None,
        },
        living_room: Light {
            on: false,
            brightness: Some(100),
        },
    };

    fn read(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|kept| serde_json::from_str(&kept).ok())
            .unwrap_or(Self::FIRST)
    }
}

struct Home<'a, W> {
    output: W,
    kept: &'a Path,
    lights: BTreeMap<&'static str, (&'static str, Light, bool)>,
}

impl<W: Write> Home<'_, W> {
    fn say(&mut self, message: Value) -> io::Result<()> {
        writeln!(self.output, "{message}")?;
        self.output.flush()
    }

    fn keep(&self) -> io::Result<()> {
        let kept = Kept {
            kitchen: self.lights["kitchen"].1,
            living_room: self.lights["living-room"].1,
        };
        fs::write(self.kept, serde_json::to_string(&kept)?)
    }

    fn hello(&mut self) -> io::Result<()> {
        let light = |id: &str, (name, light, _): &(&str, Light, bool)| json!({ "id": id, "name": name, "kind": "light", "state": light });
        let devices = [
            light("kitchen", &self.lights["kitchen"]),
            light("living-room", &self.lights["living-room"]),
            json!({
                "id": "front-door", "name": "Front door", "kind": "contact", "reading": null,
                "levels": unknown(measured_by("front-door"))
            }),
            json!({
                "id": "hallway", "name": "Hallway", "kind": "motion", "reading": null,
                "levels": unknown(measured_by("hallway"))
            }),
            json!({
                "id": "bedroom", "name": "Bedroom", "kind": "climate",
                "levels": unknown(measured_by("bedroom"))
            }),
            json!({ "id": "hall-button", "name": "Hall button", "kind": "button" }),
        ];
        self.say(json!({ "type": "hello", "devices": devices }))
    }

    fn hear(&mut self, message: &Value) -> io::Result<()> {
        let Some(id) = message["id"].as_u64() else {
            return Ok(());
        };
        let device = message["device"].as_str().unwrap_or_default();
        let (mut answer, report) = match message["type"].as_str() {
            Some("command") => (self.command(device, &message["command"])?, None),
            Some("simulate") => self.simulate(device, &message["action"])?,
            _ => return Ok(()),
        };
        answer["id"] = json!(id);
        self.say(answer)?;
        match report {
            Some(report) => self.say(report),
            None => Ok(()),
        }
    }

    fn command(&mut self, device: &str, command: &Value) -> io::Result<Value> {
        let Some((name, light, reachable)) = self.lights.get_mut(device) else {
            return Ok(failed(&format!("{device} is not a light")));
        };
        if !*reachable {
            return Ok(failed(&format!("{name} did not answer")));
        }
        match (command["type"].as_str(), light.brightness) {
            (Some("turn_on"), _) => light.on = true,
            (Some("turn_off"), _) => light.on = false,
            (Some("set_brightness"), None) => {
                return Ok(failed(&format!("{device} cannot be dimmed")));
            }
            (Some("set_brightness"), Some(_)) => {
                light.on = true;
                light.brightness = command["percent"]
                    .as_u64()
                    .and_then(|p| u8::try_from(p).ok());
            }
            _ => return Ok(failed(&format!("{device} cannot do that"))),
        }
        let light = *light;
        self.keep()?;
        Ok(json!({ "type": "confirmed", "state": light }))
    }

    fn simulate(&mut self, device: &str, action: &Value) -> io::Result<(Value, Option<Value>)> {
        let kind = action["type"].as_str().unwrap_or_default();
        let done = json!({ "type": "done" });
        let cannot = || (failed(&format!("{device} cannot simulate {kind}")), None);
        if device == "hall-button" {
            return Ok(match action["press"].as_str().filter(|_| kind == "press") {
                Some(press) => (
                    done,
                    Some(json!({ "type": "pressed", "device": device, "press": press })),
                ),
                None => cannot(),
            });
        }
        let sensed = action["reading"]
            .as_str()
            .filter(|_| kind == "sense")
            .filter(|reading| match device {
                "front-door" => ["open", "closed"].contains(reading),
                "hallway" => ["motion", "no_motion"].contains(reading),
                _ => false,
            });
        if let Some(reading) = sensed {
            let report = json!({ "type": "sensed", "device": device, "reading": reading });
            return Ok((done, Some(report)));
        }
        let measured = action["levels"]
            .as_object()
            .filter(|levels| kind == "measure" && !levels.is_empty())
            .filter(|levels| {
                levels.iter().all(|(measure, value)| {
                    measured_by(device).contains(&measure.as_str()) && value.is_number()
                })
            });
        if let Some(levels) = measured {
            let report = json!({ "type": "measured", "device": device, "levels": levels });
            return Ok((done, Some(report)));
        }
        let Some((_, light, reachable)) = self.lights.get_mut(device) else {
            return Ok(cannot());
        };
        match (kind, action["on"].as_bool(), action["reachable"].as_bool()) {
            ("switch_at_wall", Some(on), _) => {
                light.on = on;
                let report = reachable
                    .then(|| json!({ "type": "state", "device": device, "state": *light }));
                self.keep()?;
                Ok((done, report))
            }
            ("set_reachable", _, Some(now)) => {
                *reachable = now;
                Ok((done, None))
            }
            _ => Ok(cannot()),
        }
    }
}

fn measured_by(device: &str) -> &'static [&'static str] {
    match device {
        "bedroom" => &["temperature", "humidity"],
        "front-door" | "hallway" => &["battery"],
        _ => &[],
    }
}

fn unknown(measures: &[&str]) -> Value {
    measures
        .iter()
        .map(|measure| ((*measure).to_owned(), Value::Null))
        .collect()
}

fn failed(reason: &str) -> Value {
    json!({ "type": "failed", "reason": reason })
}

pub fn run(input: impl BufRead, output: impl Write, kept: &Path) -> io::Result<()> {
    let first = Kept::read(kept);
    let mut home = Home {
        output,
        kept,
        lights: BTreeMap::from([
            ("kitchen", ("Kitchen", first.kitchen, true)),
            ("living-room", ("Living room", first.living_room, true)),
        ]),
    };
    home.hello()?;
    for line in input.lines() {
        if let Ok(message) = serde_json::from_str(&line?) {
            home.hear(&message)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
