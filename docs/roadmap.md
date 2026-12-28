# Roadmap

Each step ends with something a user can try from the dashboard. Steps are done in order.

| Step | Goal | Status |
|---|---|---|
| 1 | Control a simulated light from the dashboard | Done |
| 2 | Brightness, storage, device names | Done |
| 3 | Switches and automations | Done |
| 4 | History | Done |
| 5 | Integrations as separate programs | Done |
| 6 | A first real integration, on a Raspberry Pi | Done |
| 7 | Login and sandboxed integrations | Done |
| 8 | Sensors | Done |
| 9 | Finer automations | Done |
| 10 | Alerts on the phone | Done |
| 11 | More devices to control | Done |
| 12 | Rooms and scenes | Done |
| 13 | Backups | Done |
| 14 | Color temperature | Done |

## 1. A simulated light

One simulated light, turned on and off from the dashboard, which shows only the state the light confirmed ([ADR 0006](adr/0006-confirmed-state.md)).

## 2. Brightness, storage, device names

1. Dim a light that supports it. Done.
2. Remember devices and their last confirmed state across restarts, in SQLite ([ADR 0007](adr/0007-sqlite-storage.md)). Done.
3. Rename a device from the dashboard. Done.

## 3. Switches and automations

1. Buttons, such as wall switches and remotes: simulated devices of their own, separate from the lights, that report a short, double or long press. Each press is an event, even the same press twice, so it can trigger an automation. Done.
2. Automations triggered by a button: when a button gets a given press, send a command to one or more lights. An automation can have several triggers, and any of them starts it. They are stored, and created, changed and deleted from the dashboard. Done.
3. Times of day as triggers: a time, or sunrise or sunset moved by up to twelve hours, in the home's time zone. Sunrise and sunset are computed from the home's location, set from the dashboard, by hand or from where the browser is. Done.
4. Conditions ([glossary](glossary.md)) an automation checks before it acts: a time window such as "only between 22:00 and 06:00", the state of a light such as "only if Kitchen is off", and days of the week such as "only on Saturday and Sunday". An automation acts only when all its conditions hold. Done.

## 4. History

Device events are kept in SQLite with their cause, the dashboard, an automation or the device itself, and shown on a History page of the dashboard, for the home or one device. They are kept for 30 days unless `HOME_PLATFORM_HISTORY_DAYS` says otherwise, so the SD card does not fill up. Done.

## 5. Integrations as separate programs

Integrations run as separate processes and speak a documented JSON protocol ([ADR 0004](adr/0004-integrations-as-processes.md)). When an integration starts, it reports the actual state of its devices, which replaces the stored one. The simulated lights become the first integration. Done: [the integration protocol](integration-protocol.md) says what an integration reads and writes, and each one keeps its own data in a folder of its own.

## 6. A first real integration, on a Raspberry Pi

One integration with real hardware, such as Zigbee or MQTT, built on the protocol from step 5. The platform installs and runs on a Raspberry Pi.

1. Zigbee lights and buttons, through Zigbee2MQTT and an MQTT broker ([ADR 0009](adr/0009-zigbee-through-zigbee2mqtt.md)). Done.
2. A Docker image for the Raspberry Pi, published by CI, and a Docker Compose file that runs it with Mosquitto and Zigbee2MQTT ([ADR 0010](adr/0010-docker-compose-on-a-raspberry-pi.md), [installation guide](raspberry-pi.md)). Done.

## 7. Login and sandboxed integrations

The dashboard and the API ask for a login, so the server can listen on the local network. Integrations are sandboxed by the operating system, so they cannot reach the internet unless allowed ([ADR 0004](adr/0004-integrations-as-processes.md)).

1. A household password, chosen in the dashboard, and HTTPS through Caddy on the Raspberry Pi ([ADR 0011](adr/0011-household-password.md)). Done.
2. Integrations sandboxed with Landlock: each writes only in its folder and connects only to the TCP ports it is allowed ([ADR 0012](adr/0012-integrations-sandboxed-with-landlock.md)). Done.

## 8. Sensors

Devices that only report. Their reports are kept in the history.

1. Contact and motion sensors: whether a door is open, or something moves. A change can trigger an automation. Simulated, and through Zigbee2MQTT. Done.
2. Temperature, humidity and battery levels. An automation can start when one crosses a threshold. Done.

## 9. Finer automations

1. A margin around thresholds: once a level has crossed one, it starts nothing again until it has moved back past it by 1 °C, or 2%. Conditions on what a sensor last reported, such as "only if Front door is closed", and on a level, such as "only if Bedroom temperature is below 18 °C". Done.
2. Durations as triggers, such as "when Hallway has detected no motion for 5 minutes". They are checked every minute, so an automation may start up to a minute late. Done.

## 10. Alerts on the phone

An automation can send a notification to the phones of the home, such as "Front door has been open for 10 minutes", on its own or along with a command to lights. Alerts go through ntfy, which can run on the Raspberry Pi ([ADR 0013](adr/0013-alerts-through-ntfy.md)). Done.

## 11. More devices to control

Plugs, covers such as shutters, and thermostats, simulated and through Zigbee2MQTT, controlled from the dashboard and by automations. A thermostat is set to a temperature; its modes and schedules stay on the device. Done.

## 12. Rooms and scenes

1. Devices grouped by room on the dashboard. A device is put in a room from its card, and a room exists as long as a device is in it. The lights of a room are turned on or off together, and when one does not respond, the others still are. Plugs are left as they are, since one may power a fridge. Done.
2. Scenes: several settings applied at once, such as "Evening": Living room at 40%, Kitchen off. From the dashboard, and by automations. When a device of a scene does not respond, the others are still set. Done.

## 13. Backups

1. Every night at 03:00, the home is backed up to a USB drive, and the 14 newest backups are kept. The dashboard tells when the last one was made, or why it failed, and downloads one on demand. A failed backup is sent to the phones ([ADR 0014](adr/0014-nightly-backups-to-a-usb-drive.md)). Done.
2. A backup restored from the command line, such as on a new SD card: the devices keep their names, and Zigbee devices need no pairing again. The home as it was is saved first, and a backup that is damaged or from a newer version changes nothing ([ADR 0015](adr/0015-restore-from-the-command-line.md)). Done.

## 14. Color temperature

A light whose white goes from warm to cool shows its color temperature on the dashboard, with a slider over the range it takes, such as 2200 K to 6500 K. Automations and scenes set it too, as in "at 21:00, set Living room to 2200 K" or "set Living room to 40% at 2700 K". The simulated Living room has white tones, and Zigbee lights tell theirs in mireds, turned into kelvins to the nearest 50 K. Done.

## 15. Switches with several buttons

1. A switch such as the Philips Hue dimmer is one device with several buttons, On, Up, Down and Off, and each starts its own automations with a short or a long press, as in "when Off of Hall switch gets a long press, turn off Kitchen". The history and the dashboard tell which button was pressed. Simulated, and through Zigbee2MQTT for the switches that tell when each button is released and held. A short press counts once the button is released, so that a long press never starts as a short one. Done.
2. Brighten and dim by steps, as in "when Up of Hall switch gets a short press, brighten Living room by 20%", from 1% to 100%. Dimming never turns a light off, and a light that is off stays off. Only automations do it: the dashboard has its slider, and a scene always sets the same thing. Done.

## 16. The dashboard as an app

Phones install the dashboard as an app, with an icon and without the address bar ([ADR 0016](adr/0016-dashboard-installed-on-phones.md)). It opens even when the home cannot be reached, says so, and connects again on its own. Done.

## 17. Weather

A Weather page shows the temperature and the weather outside, where the home is, now and for the week ahead: a chart of the temperature, and for each day its sky, rain, wind, UV index, sunrise and sunset, and its hours. The weather comes from Open-Meteo, only if the home is told to ask it ([ADR 0017](adr/0017-weather-from-open-meteo.md)). Done.
