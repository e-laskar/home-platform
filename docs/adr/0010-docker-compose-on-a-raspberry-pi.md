# 10. Docker Compose on a Raspberry Pi

Status: accepted (2026-12-22)

## Context

On a Raspberry Pi the home runs next to an MQTT broker and Zigbee2MQTT ([ADR 0009](0009-zigbee-through-zigbee2mqtt.md)), which publish their own Docker images. Compiling Rust on a Pi takes long, and installing three programs by hand is error-prone.

## Decision

- CI builds a Docker image of the home on native amd64 and arm64 runners, checks it with the simulated integration, and on `main` publishes both as `ghcr.io/e-laskar/home-platform:latest`.
- The image holds the server, the dashboard and the integrations. The server runs as a user of its own and keeps everything in `/data`.
- `deploy/compose.yaml` runs it with Mosquitto and Zigbee2MQTT. Only Zigbee2MQTT gets the USB stick, and Mosquitto is reached only inside Compose.
- Logs are limited, so they do not wear out or fill the SD card.

## Consequences

Updating is `docker compose pull`. Docker takes some memory, a few tens of megabytes, which a Pi with 2 GB can spare. Integrations still run inside the image of the home: isolating them is for step 7.
