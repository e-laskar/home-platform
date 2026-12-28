# Glossary

Code, scenarios and the dashboard use these words with exactly these meanings.

| Term | Meaning |
|---|---|
| **Device** | A physical or simulated thing: a light, a plug, a cover, a thermostat, a button or a sensor |
| **Plug** | A device that is on or off, such as a smart plug or a relay |
| **Cover** | A shutter, a blind or a curtain: open or closed, some of them at a position from 0%, closed, to 100%, open |
| **Thermostat** | A device set to a temperature to reach, its target, between 5 °C and 35 °C |
| **Room** | Where a device is, such as "Ground floor". A device is in one room at most, and a room exists as long as a device is in it. Its lights are turned on or off together from the dashboard, which leaves its plugs as they are |
| **Color temperature** | How warm or cool the white of a light is, in kelvins: about 2200 K for the orange of a candle, 2700 K for a usual bulb at home, 6500 K for daylight |
| **White tones** | The color temperatures a light takes, from its warmest to its coolest, such as 2200 K to 4000 K. A light without them has one white only |
| **Capability** | What it can do or report, such as being on or off, or its brightness |
| **State** | Last known value of a capability, with its timestamp |
| **Command** | A request to change something; it may fail |
| **Event** | A fact that already happened, such as "light turned on" or "button pressed twice" |
| **Automation** | One or more triggers, any of which starts it, + conditions + an action |
| **Level** | What a device measures: a temperature, a humidity, or how much battery is left. Any kind of device may measure levels, and a climate sensor does nothing else |
| **Trigger** | What starts an automation: a button getting a given press, on a switch with several buttons a given one of them, a sensor reporting a given reading such as "Front door opens", what a sensor reports having lasted such as "Front door has been open for 10 minutes", a level crossing a threshold such as "Bedroom temperature rises above 25 °C", a time of day such as 07:30, or sunrise or sunset moved by an offset such as "15 minutes after sunset" |
| **Location** | Where the home is: a latitude, a longitude and a time zone. Times of day are in its time zone, and sunrise and sunset are computed from it |
| **Condition** | What must hold for an automation to act, checked in the home's local time: a time window such as "only between 22:00 and 06:00", which can cross midnight, the state of a light or a plug such as "only if Kitchen is off", what a sensor last reported such as "only if Front door is closed", a level such as "only if Bedroom temperature is below 18 °C", or days of the week such as "only on Saturday and Sunday" |
| **Action** | A command an automation sends to one or more devices that take it, such as "turn on Kitchen and Living room" or "set Heating to 19.5 °C", a scene it applies, an alert, or several of these |
| **Scene** | A named set of commands, one per device at most, applied at once from the dashboard or by an automation, such as "Evening": set Living room to 40% at 2700 K, turn off Kitchen |
| **Alert** | A message an automation sends to the phones of the home, such as "Close the door" |
| **Weather** | What it is like outside where the home is, now and hour by hour for a week, as a service on the internet tells it. What devices measure in the home are levels |
| **History** | What happened to the devices: a light that changed or a button that got a press, with when and its cause. Kept for 30 days unless set otherwise |
| **Cause** | What made a device change: the dashboard, an automation (kept with its name at that time), or the device itself, such as a switch on the wall |
| **Integration** | A program of its own that brings devices to the home and translates for them, such as simulated lights or a Zigbee stick. It speaks [the integration protocol](integration-protocol.md) |
| **Zigbee2MQTT** | The program that drives a Zigbee USB stick and talks about its devices over MQTT. The Zigbee integration speaks with it |
| **Household password** | The one password of the home, which every member logs in with, once per device |
| **Permissions** | What an integration's sandbox allows besides its own folder: TCP ports to connect to and paths to read |
| **Session** | What keeps a device logged in, for a year or until logging out |
| **Backup** | One file, `home-YYYY-MM-DD.tar.gz`, that holds the home: its devices, automations, scenes, history and password, what the integrations keep, and Zigbee2MQTT's folder. Made every night at 03:00 to a USB drive, or downloaded from the dashboard |
| **Restore** | Putting a backup in place of the home, from the command line with the home stopped. The home as it was is saved first, as `before-restore-<time>.tar.gz` |
| **Announce** | What an integration does when it starts: list its devices with their actual state, which replaces the stored one |

State is always *confirmed* by the device. Sending a command never changes state by itself.
