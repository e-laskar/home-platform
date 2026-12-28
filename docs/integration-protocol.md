# Integration protocol

An integration connects the home to one kind of device, such as simulated lights or a Zigbee stick. It is a program of its own, in any language ([ADR 0004](adr/0004-integrations-as-processes.md), [ADR 0008](adr/0008-integrations-over-standard-streams.md)).

## Running

The server runs every executable file in the integrations folder: `integrations` in the folder the server starts from, or the folder `HOME_PLATFORM_INTEGRATIONS` names. It starts them when it starts and starts one again one second after it stops, whatever the reason.

An integration reads messages on its standard input and writes messages on its standard output. Each message is one JSON object on one line, ended by `\n`. What it writes on its standard error goes to the server's standard error, for its logs.

A message the server does not understand is logged and ignored. So is a reply to no request.

## Starting: announce the devices

The first message of an integration lists its devices, with their actual state:

```json
{"type":"hello","devices":[
  {"id":"porch","name":"Porch","kind":"light","state":{"on":false,"brightness":null}},
  {"id":"porch-dimmer","name":"Porch dimmer","kind":"light","state":{"on":true,"brightness":40}},
  {"id":"desk","name":"Desk","kind":"light","state":{"on":true,"brightness":60,"white":{"kelvin":2700,"warmest":2200,"coolest":4000}}},
  {"id":"coffee-machine","name":"Coffee machine","kind":"plug","state":{"on":false}},
  {"id":"shutters","name":"Shutters","kind":"cover","state":{"open":true,"position":40}},
  {"id":"heating","name":"Heating","kind":"thermostat","state":{"target":19.5},"levels":{"temperature":18.2}},
  {"id":"gate-button","name":"Gate button","kind":"button"},
  {"id":"hall-switch","name":"Hall switch","kind":"button","buttons":["On","Up","Down","Off"]},
  {"id":"front-door","name":"Front door","kind":"contact","reading":"closed"},
  {"id":"hallway","name":"Hallway","kind":"motion","reading":null,"levels":{"battery":80}},
  {"id":"bedroom","name":"Bedroom","kind":"climate","levels":{"temperature":21.5,"humidity":null}}
]}
```

- `id` names the device for good. It is kept with its automations and history, so it must not change.
- `name` is used only for a device the home does not know yet. Once known, the device keeps the name it has, which may have been changed from the dashboard.
- `brightness` is between 1 and 100 for a light that can be dimmed, and `null` for one that cannot.
- `white` is told by a light whose white can go from warm to cool, and left out by the others. `kelvin` is its color temperature, and `warmest` and `coolest` the range it takes, all in kelvins between 1000 and 10000, with `warmest` no higher than `coolest`. The integration tells a `kelvin` within that range.
- A `cover` is a shutter, a blind or a curtain. `position` goes from 0, closed, to 100, open, and is `null` for a cover that only opens, closes and stops.
- `target` is the temperature a `thermostat` is set to, in °C, between 5 and 35.
- `buttons` names the buttons of a switch that has several, each with a name of its own, and is left out by a `button` that has only one.
- `reading` is what a sensor last reported: `open` or `closed` for a `contact` sensor, `motion` or `no_motion` for a `motion` sensor. It is `null` when the integration does not know it yet, as with a battery sensor that sleeps between reports: the home then keeps the last reading it has. Announcing a reading runs no automation.
- `levels` lists what a device of any kind measures: `temperature` in °C, between -100 and 100, and `humidity` and `battery` in %, between 0 and 100. A level is `null` when the integration does not know it yet: the home then keeps the last one it has. Levels are kept to the nearest tenth. A `climate` device only measures.
- The state replaces the one the home kept: the integration knows what the device is doing now.

An integration may send `hello` again at any time, listing only the devices it has to announce, for example a light it has just paired. The home takes in each of them the same way.

A device another integration already announced is refused and logged. A device that is not announced again stays in the home, and commands to it fail until an integration announces it.

## Commands: server to integration

The server sends a command with an `id` it never reuses while it runs:

```json
{"id":7,"type":"command","device":"porch","command":{"type":"turn_on"}}
{"id":8,"type":"command","device":"porch-dimmer","command":{"type":"set_brightness","percent":40}}
{"id":9,"type":"command","device":"porch","command":{"type":"turn_off"}}
{"id":10,"type":"command","device":"shutters","command":{"type":"set_position","percent":40}}
{"id":11,"type":"command","device":"heating","command":{"type":"set_target","target":21.5}}
{"id":12,"type":"command","device":"desk","command":{"type":"set_color_temperature","kelvin":4000}}
{"id":13,"type":"command","device":"desk","command":{"type":"set_color_temperature","kelvin":2700,"percent":30}}
```

A light and a plug take `turn_on` and `turn_off`, a light that can be dimmed `set_brightness`, a light with white tones `set_color_temperature`, which also turns it on, with a `percent` too when it can be dimmed and a scene sets both at once, a cover `open`, `close` and `stop`, a cover that has a position `set_position`, and a thermostat `set_target`.

The integration answers with the same `id` and the state the device confirmed:

```json
{"id":7,"type":"confirmed","state":{"on":true,"brightness":null}}
```

or says why it could not:

```json
{"id":7,"type":"failed","reason":"Porch did not answer"}
```

The server waits 5 seconds for an answer. Without one, or with `failed`, the command failed and the state the home keeps does not change. An integration answers in any order, and may handle several commands at once. A cover takes longer than that to move: its integration confirms once the cover has started, with the position it has by then, and reports the next ones.

## Reports: integration to server

When something changes without a command, the integration says so:

```json
{"type":"state","device":"porch","state":{"on":true,"brightness":null}}
{"type":"pressed","device":"gate-button","press":"short"}
{"type":"pressed","device":"hall-switch","button":"Off","press":"long"}
{"type":"sensed","device":"front-door","reading":"open"}
{"type":"measured","device":"bedroom","levels":{"temperature":22.5}}
```

`press` is `short`, `double` or `long`. `button` tells which button was pressed on a switch announced with several, and a press that names none, or one the switch does not have, is refused and logged. A press runs the automations it triggers. So does a reading, but only when it is not the one the home already has. A level runs an automation when it crosses its threshold, so the first level ever told runs none. It then runs none again until the level has moved back past the threshold by 1 °C, or 2%.

`measured` tells one or more of the levels the device was announced with. If one of them is out of range, the whole message is ignored. The history keeps a level once it is 1 °C, or 5%, away from the last one it kept.

## Data

Each integration starts in a folder of its own, `integration-data/<its name>` next to the database, created for it and kept across restarts. The simulated integration keeps the state of its lights there.

It runs in a sandbox: it can write only in that folder, and connect only to the TCP ports that `<its name>.permissions.json` allows. [The README](../README.md#sandbox) says how.

## Simulating

For tests and development, `POST /api/simulator/{device}` asks the integration of the device to act as if something happened at the device:

```json
{"id":10,"type":"simulate","device":"porch","action":{"type":"switch_at_wall","on":true}}
```

The integration answers `{"id":10,"type":"done"}`, then reports what changed as usual. One that cannot simulate answers `{"id":10,"type":"failed","reason":"..."}`, and the API answers 422 with the reason.
