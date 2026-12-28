//! Simulated lights, sensors, buttons and other devices, an integration for development and tests without hardware.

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    white: Option<White>,
}

/// The white of a light with white tones, in kelvins.
#[derive(Clone, Copy, Serialize, Deserialize)]
struct White {
    kelvin: u64,
    warmest: u64,
    coolest: u64,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    kitchen: Light,
    living_room: Light,
    #[serde(default = "off")]
    coffee_machine: Light,
    #[serde(default)]
    shutters: u64,
    #[serde(default = "mild")]
    heating: f64,
}

fn off() -> Light {
    Kept::FIRST.coffee_machine
}

fn mild() -> f64 {
    Kept::FIRST.heating
}

impl Kept {
    const FIRST: Self = Self {
        kitchen: Light {
            on: false,
            brightness: None,
            white: None,
        },
        living_room: Light {
            on: false,
            brightness: Some(100),
            white: Some(White {
                kelvin: 4000,
                warmest: 2200,
                coolest: 6500,
            }),
        },
        coffee_machine: Light {
            on: false,
            brightness: None,
            white: None,
        },
        shutters: 0,
        heating: 19.0,
    };

    fn read(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|kept| serde_json::from_str(&kept).ok())
            .map(|mut kept: Self| {
                // Kept by a version whose Living room had no white tones yet.
                if kept.living_room.white.is_none() {
                    kept.living_room.white = Self::FIRST.living_room.white;
                }
                kept
            })
            .unwrap_or(Self::FIRST)
    }
}

const SWITCH_BUTTONS: [&str; 4] = ["On", "Up", "Down", "Off"];

struct Home<'a, W> {
    output: W,
    kept: &'a Path,
    lights: BTreeMap<&'static str, (&'static str, Light, bool)>,
    shutters: u64,
    heating: f64,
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
            coffee_machine: self.lights["coffee-machine"].1,
            shutters: self.shutters,
            heating: self.heating,
        };
        fs::write(self.kept, serde_json::to_string(&kept)?)
    }

    fn hello(&mut self) -> io::Result<()> {
        let light = |id: &str, (name, light, _): &(&str, Light, bool)| json!({ "id": id, "name": name, "kind": "light", "state": light });
        let devices = [
            light("kitchen", &self.lights["kitchen"]),
            light("living-room", &self.lights["living-room"]),
            json!({
                "id": "coffee-machine", "name": "Coffee machine", "kind": "plug",
                "state": { "on": self.lights["coffee-machine"].1.on }
            }),
            json!({
                "id": "shutters", "name": "Shutters", "kind": "cover", "state": moved_to(self.shutters)
            }),
            json!({
                "id": "heating", "name": "Heating", "kind": "thermostat",
                "state": { "target": self.heating }, "levels": unknown(measured_by("heating"))
            }),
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
            json!({
                "id": "hall-switch", "name": "Hall switch", "kind": "button",
                "buttons": SWITCH_BUTTONS
            }),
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
        let kind = command["type"].as_str().unwrap_or_default();
        let state = match (device, kind, command["percent"].as_u64()) {
            ("shutters", "open", _) => self.move_shutters(100),
            ("shutters", "close", _) => self.move_shutters(0),
            ("shutters", "stop", _) => self.move_shutters(self.shutters),
            ("shutters", "set_position", Some(percent)) => self.move_shutters(percent),
            ("heating", "set_target", _) => command["target"].as_f64().map(|target| {
                self.heating = target;
                json!({ "target": target })
            }),
            _ => None,
        };
        if let Some(state) = state {
            self.keep()?;
            return Ok(json!({ "type": "confirmed", "state": state }));
        }
        let Some((name, light, reachable)) = self.lights.get_mut(device) else {
            return Ok(failed(&format!("{device} cannot do that")));
        };
        if !*reachable {
            return Ok(failed(&format!("{name} did not answer")));
        }
        if kind == "set_color_temperature" {
            let kelvin = command["kelvin"].as_u64();
            let percent = command["percent"]
                .as_u64()
                .and_then(|p| u8::try_from(p).ok());
            let taken = |white: &White| {
                kelvin.filter(|kelvin| (white.warmest..=white.coolest).contains(kelvin))
            };
            let Some((white, kelvin)) = light
                .white
                .as_mut()
                .and_then(|white| taken(white).map(|kelvin| (white, kelvin)))
            else {
                return Ok(failed(&format!("{name} cannot take that white")));
            };
            white.kelvin = kelvin;
            light.on = true;
            if let (Some(percent), Some(brightness)) = (percent, light.brightness.as_mut()) {
                *brightness = percent;
            }
            let light = *light;
            self.keep()?;
            return Ok(json!({ "type": "confirmed", "state": light }));
        }
        match (kind, light.brightness) {
            ("turn_on", _) => light.on = true,
            ("turn_off", _) => light.on = false,
            ("set_brightness", None) => {
                return Ok(failed(&format!("{device} cannot be dimmed")));
            }
            ("set_brightness", Some(_)) => {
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

    fn move_shutters(&mut self, percent: u64) -> Option<Value> {
        self.shutters = percent;
        Some(moved_to(percent))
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
        if device == "hall-switch" {
            let press = action["press"].as_str().filter(|_| kind == "press");
            let button = action["button"]
                .as_str()
                .filter(|button| SWITCH_BUTTONS.contains(button));
            let (Some(press), Some(button)) = (press, button) else {
                return Ok(cannot());
            };
            let report =
                json!({ "type": "pressed", "device": device, "button": button, "press": press });
            return Ok((done, Some(report)));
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
        "heating" => &["temperature"],
        _ => &[],
    }
}

fn unknown(measures: &[&str]) -> Value {
    measures
        .iter()
        .map(|measure| ((*measure).to_owned(), Value::Null))
        .collect()
}

fn moved_to(position: u64) -> Value {
    json!({ "open": position > 0, "position": position })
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
            (
                "coffee-machine",
                ("Coffee machine", first.coffee_machine, true),
            ),
        ]),
        shutters: first.shutters,
        heating: first.heating,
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
