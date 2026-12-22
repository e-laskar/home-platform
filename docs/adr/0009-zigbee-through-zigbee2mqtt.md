# 9. Zigbee through Zigbee2MQTT

Status: accepted (2026-12-22)

## Context

The first real integration should drive inexpensive lights and switches from many brands, on a Raspberry Pi. Zigbee covers them, through a USB stick. Speaking Zigbee directly means handling the stick's serial protocol, pairing, and the quirks of each model.

## Decision

The Zigbee integration speaks MQTT with [Zigbee2MQTT](https://www.zigbee2mqtt.io), which drives the stick and turns thousands of models into the same JSON messages. The integration translates between them and [the integration protocol](../integration-protocol.md):

- The id of a device is its IEEE address, which never changes, and its name in Zigbee2MQTT is the name it gets in the home.
- A light is announced once Zigbee2MQTT has told its state, and a button or a sensor as soon as it is paired. A sensor sleeps between reports, so its first reading comes later.
- A command is confirmed by the next state Zigbee2MQTT publishes for the device.
- Plugs, covers and thermostats are announced like lights, once their state is known. A relay with several outputs is left out, since a device of the home has one state. A wall switch that both controls a relay and tells its presses is a plug.
- A thermostat asked for less than 5 °C or more than 35 °C at the device is shown at that limit.
- Brightness goes from 0 to 254 in Zigbee2MQTT, and from 1% to 100% in the home.
- A button's action becomes a press: `single`, `press`, `toggle`, `on` and `off` a short one, `double` a double one, `hold`, `long` and `long_press` a long one. Other actions are ignored.
- A device Zigbee2MQTT says is offline fails its commands at once, which needs availability turned on in Zigbee2MQTT.

## Consequences

Zigbee2MQTT and an MQTT broker, such as Mosquitto, run next to the platform. The integration is tested against a real broker in a container, with a fake Zigbee2MQTT, so no hardware is needed. Buttons whose actions are not in the list above need it extended.
