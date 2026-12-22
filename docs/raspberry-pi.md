# Install on a Raspberry Pi

The home runs with Docker Compose, next to [Mosquitto](https://mosquitto.org), an MQTT broker, and [Zigbee2MQTT](https://www.zigbee2mqtt.io), which drives a Zigbee USB stick. [ADR 0010](adr/0010-docker-compose-on-a-raspberry-pi.md) says why.

## What you need

- A Raspberry Pi 4 or 5 with 2 GB of memory or more, and Raspberry Pi OS Lite, 64-bit.
- A Zigbee USB stick that Zigbee2MQTT supports, such as a Sonoff ZBDongle-E or ZBDongle-P. Plug it into a USB 2 port, or use a short extension cable: USB 3 ports disturb Zigbee.
- Zigbee lights and buttons. [The list of devices Zigbee2MQTT supports](https://www.zigbee2mqtt.io/supported-devices/) says which ones.

There is no login yet: anyone on your network can control the home. Do not open its port to the internet.

## Install

1. Install Docker:

   ```bash
   curl -fsSL https://get.docker.com | sh
   sudo usermod -aG docker $USER
   ```

   Log out and back in, so the second line takes effect.

2. Copy the `deploy` folder of this repository to the Pi, as `~/home-platform`:

   ```bash
   git clone https://github.com/e-laskar/home-platform.git /tmp/home-platform
   cp -r /tmp/home-platform/deploy ~/home-platform
   cd ~/home-platform
   mkdir data
   cp .env.example .env
   ```

   `data` holds the home, its history and what the integrations keep. Create it yourself, so the home can write to it.

3. Find the stick:

   ```bash
   ls /dev/serial/by-id/
   ```

   Put its full path in `ZIGBEE_STICK`, in `.env`. If the Pi is not reached as `raspberrypi.local`, put its name in `HOME_PLATFORM_HOSTS`; several names are separated by commas. Its IP address always works.

4. Zigbee2MQTT may need to be told which kind of stick it is. Its [adapter settings](https://www.zigbee2mqtt.io/guide/configuration/adapter-settings.html) say whether to add `adapter: ember` or `adapter: zstack` under `serial` in `zigbee2mqtt/configuration.yaml`.

5. Start everything:

   ```bash
   docker compose up -d
   ```

   The home is at <http://raspberrypi.local:8080>, and Zigbee2MQTT at <http://raspberrypi.local:8081>.

## Pair a device

In Zigbee2MQTT, at port 8081, click **Permit join**, then put the device in pairing mode, as its manual says. It appears in the home under the name Zigbee2MQTT gives it, which you can change in either place. A light appears once it has told its state.

## Update

```bash
cd ~/home-platform
docker compose pull
docker compose up -d
```

## When something goes wrong

```bash
docker compose logs home-platform
docker compose logs zigbee2mqtt
```

Logs are kept to 30 MB a service, so they do not fill the SD card.
