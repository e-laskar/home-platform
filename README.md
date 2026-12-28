# home-platform

Local-first home automation. It runs on your own server or Raspberry Pi and sends nothing to the cloud, unless you turn on what needs it, such as the weather.

Status: step 17 of the [roadmap](docs/roadmap.md) done: devices come from integrations, programs of their own that the server runs, Zigbee lights, plugs, covers, thermostats, buttons and sensors work through Zigbee2MQTT, and [the platform installs on a Raspberry Pi](docs/raspberry-pi.md) with Docker Compose. The dashboard asks for the household password, and integrations run in a sandbox. Two simulated lights are controlled and renamed from the dashboard, one can be dimmed and set from warm to cool white, and they are remembered across restarts. A simulated button reports short, double and long presses, a simulated switch tells which of its four buttons was pressed, a plug, shutters and a thermostat are controlled the same way, devices are grouped by room, whose lights turn on or off together, scenes apply several settings at once, and automations created from the dashboard command devices or apply scenes when it is pressed, at a time of day, or before or after sunrise or sunset at the home's location. Conditions limit them to a time window, a light's state or some days of the week, a sensor's report or a level. They can also send alerts to phones. Phones install the dashboard as an app. A Weather page shows the weather outside, with the next days, and the temperatures inside. A History page lists what happened to each device and what caused it: the dashboard, an automation or the device itself.

## Run

To install it at home, on a Raspberry Pi, follow [the installation guide](docs/raspberry-pi.md). To work on it:

You need Rust, a C toolchain (`sudo apt install build-essential` on Debian or Ubuntu) and Node 26.

```bash
(cd web && npm ci && npm run build)
cargo build -p server
mkdir -p integrations && ln -sf ../target/debug/simulated integrations/
cargo run -p server
```

The second line also builds `simulated`, the integration of the simulated devices, and the third installs it.

Open <http://127.0.0.1:8080> and choose the password of the home: every device logs in with it. `server forget-password` makes the home forget it, and logs every device out.
The server listens on this machine only; `HOME_PLATFORM_ADDR` changes that, behind HTTPS so the password does not travel in clear. Set `HOME_PLATFORM_HTTPS=true` there, so the session cookie is sent over HTTPS only. `HOME_PLATFORM_WEB` sets the dashboard folder.
It answers only when reached by IP address or `localhost`, so a website cannot reach it under its own name (DNS rebinding).
Devices are kept in `home-platform.db`, in the folder the server starts from. `HOME_PLATFORM_DB` sets another file. The server prints its full path when it starts.

The history is kept for 30 days, so the SD card of a Raspberry Pi does not fill up. `HOME_PLATFORM_HISTORY_DAYS` sets between 1 and 3650 days.

Automations can send alerts to phones through [ntfy](https://ntfy.sh) ([ADR 0013](docs/adr/0013-alerts-through-ntfy.md)). `HOME_PLATFORM_ALERTS` is the topic they go to, such as `https://ntfy.example.com/a-name-hard-to-guess`, and `HOME_PLATFORM_ALERTS_TOKEN` its access token, if it needs one. Without the first one, the home sends no alerts.

The Weather page asks [Open-Meteo](https://open-meteo.com) for the weather if `HOME_PLATFORM_WEATHER` is its address, `https://api.open-meteo.com` ([ADR 0017](docs/adr/0017-weather-from-open-meteo.md)). It is told where the home is to about a kilometer. Without it, the home asks nothing, and the page shows the temperatures inside only.

Every night at 03:00, the home can back itself up to a folder, such as one on a USB drive ([ADR 0014](docs/adr/0014-nightly-backups-to-a-usb-drive.md)). `HOME_PLATFORM_BACKUPS` names that folder, which the home does not create, so an unplugged drive is reported instead of filling the SD card. It keeps the 14 newest backups. `HOME_PLATFORM_BACKUP_FOLDERS` lists more folders to put in them, between commas, such as Zigbee2MQTT's. A backup can also be downloaded from the dashboard. `server restore home-2026-12-21.tar.gz`, with the server stopped, restores one ([ADR 0015](docs/adr/0015-restore-from-the-command-line.md)): it saves the home as it was first, and refuses a backup that is damaged or from a newer version.

The server runs every executable in the `integrations` folder, in the folder the server starts from, or in the folder `HOME_PLATFORM_INTEGRATIONS` names. An integration brings devices to the home, and can be written in any language: [the integration protocol](docs/integration-protocol.md) says what it reads and writes. [`testing/integrations/porch`](testing/integrations/porch) is a small one in Python.

### Zigbee

The `zigbee` integration, built with the server, brings the Zigbee lights, plugs, covers, thermostats, buttons, and contact, motion, temperature and humidity sensors that [Zigbee2MQTT](https://www.zigbee2mqtt.io) has paired. Zigbee2MQTT drives a Zigbee USB stick and talks through an MQTT broker, such as Mosquitto; [ADR 0009](docs/adr/0009-zigbee-through-zigbee2mqtt.md) says how its messages are translated.

```bash
ln -sf ../target/debug/zigbee ../crates/integrations/zigbee/zigbee.permissions.json integrations/
HOME_PLATFORM_MQTT=mqtt://localhost:1883 cargo run -p server
```

- `HOME_PLATFORM_MQTT` is the broker, `mqtt://localhost:1883` by default.
- `HOME_PLATFORM_ZIGBEE2MQTT_TOPIC` is the base topic of Zigbee2MQTT, `zigbee2mqtt` by default.
- Turn on `availability` in the configuration of Zigbee2MQTT, so a light that is unplugged fails its commands at once instead of after 5 seconds.
- A device is named in the home as in Zigbee2MQTT when it first appears, and keeps its id, its IEEE address, when renamed there.

`HOME_PLATFORM_HOSTS` lists, between commas, the names the home answers to besides its IP addresses and `localhost`, such as `raspberrypi.local`. Any other name is refused, so a website cannot reach the home under its own name.

Each integration runs in a folder of its own under `integration-data`, next to the database, where it can keep what it needs. The simulated integration keeps the state of its lights there.

### Sandbox

Integrations run in a [Landlock](https://landlock.io) sandbox ([ADR 0012](docs/adr/0012-integrations-sandboxed-with-landlock.md)). Each one can read the system's programs and libraries and its own program, write only in its folder, and open no TCP connection, unless `<its name>.permissions.json`, next to it, allows it:

```json
{"connect": [1883], "read": ["/dev/ttyACM0"]}
```

`connect` lists the TCP ports it may connect to, on any address, and `read` the paths it may also read. Zigbee's comes with it and allows port 1883.

The sandbox needs Linux 6.7 or later, built with Landlock, which the one of Raspberry Pi OS is not. In Docker, it also needs a libseccomp recent enough to know Landlock, 2.5.2 or later. Ubuntu 20.04's is too old. Without them, integrations are not started, and the logs say why. `HOME_PLATFORM_SANDBOX=off` runs them unsandboxed, at your own risk.

Act on the simulated devices from outside the dashboard, once logged in with the household password:

```bash
curl -c session -H 'content-type: application/json' -d '{"password":"your password"}' http://127.0.0.1:8080/api/access/login
curl -b session -H 'content-type: application/json' -d '{"type":"sense","reading":"open"}' http://127.0.0.1:8080/api/simulator/front-door
curl -b session -H 'content-type: application/json' -d '{"type":"sense","reading":"motion"}' http://127.0.0.1:8080/api/simulator/hallway
curl -b session -H 'content-type: application/json' -d '{"type":"measure","levels":{"temperature":26}}' http://127.0.0.1:8080/api/simulator/bedroom
curl -b session -H 'content-type: application/json' -d '{"type":"switch_at_wall","on":true}' http://127.0.0.1:8080/api/simulator/kitchen
curl -b session -H 'content-type: application/json' -d '{"type":"set_reachable","reachable":false}' http://127.0.0.1:8080/api/simulator/kitchen
```

## Test

```bash
cargo test --workspace
(cd web && npm run check && npm test)
```

The scenarios in [features](features) run against the real server through its public API.
The tests in `crates/server/tests/binary.rs` run the built server in a container with [testcontainers](https://rust.testcontainers.org), so they need Linux and Docker. The container is empty: the server and the system libraries it was built against are copied into it.

### Mutation testing

Mutation testing makes small deliberate bugs in the code and checks that a test fails for each one.
We use [cargo-mutants](https://mutants.rs) for Rust and [Stryker](https://stryker-mutator.io) for the dashboard.

```bash
cargo install --locked cargo-mutants
cargo mutants --workspace
(cd web && npm run mutants)
```

A `MISSED` (Rust) or `Survived` (Stryker) mutant is a bug no test would notice: improve a test, or remove the code if nothing needs it.
If the change truly makes no difference, ignore it with a comment that says why.

Stryker uses four workers, because more can overload a small machine and make tests time out, which counts as caught.
Rust builds go to the temporary folder. If `/tmp` is small, set `TMPDIR` to a folder on disk.
CI mutates the changed Rust lines, and what changed in the dashboard since the results it last kept. Every mutant is tried again each Monday, since a change can also weaken the tests of code it does not touch. The image is published without waiting for mutants, which each pull request has already caught for its own lines.

## Structure

- `crates/domain`: business rules, no I/O
- `crates/application`: use cases and ports
- `crates/adapters`: HTTP, SQLite storage, integrations
- `crates/integrations`: integrations, the simulated lights, sensors and button, and Zigbee through Zigbee2MQTT
- `crates/server`: wires everything into the `server` binary, and builds the `simulated` and `zigbee` integrations
- `web`: Svelte dashboard
- `docs`: [glossary](docs/glossary.md) and decision records

Licensed under AGPL-3.0-only.
