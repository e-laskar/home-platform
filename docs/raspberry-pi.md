# Install on a Raspberry Pi

The home runs with Docker Compose, next to [Mosquitto](https://mosquitto.org), an MQTT broker, [Zigbee2MQTT](https://www.zigbee2mqtt.io), which drives a Zigbee USB stick, and [Caddy](https://caddyserver.com), which serves them over HTTPS. [ADR 0010](adr/0010-docker-compose-on-a-raspberry-pi.md) and [ADR 0011](adr/0011-household-password.md) say why.

## What you need

- A Raspberry Pi 4 or 5 with 2 GB of memory or more, and Raspberry Pi OS Lite, 64-bit, based on Debian 13 "trixie": its Linux sandboxes the integrations.
- A Zigbee USB stick that Zigbee2MQTT supports, such as a Sonoff ZBDongle-E or ZBDongle-P. Plug it into a USB 2 port, or use a short extension cable: USB 3 ports disturb Zigbee.
- Zigbee lights, buttons, and contact, motion, temperature and humidity sensors. [The list of devices Zigbee2MQTT supports](https://www.zigbee2mqtt.io/supported-devices/) says which ones.

The home asks for a password, but it is meant for your home network: do not open its ports to the internet.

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

   Put its full path in `ZIGBEE_STICK`, in `.env`. If the Pi is not reached as `raspberrypi.local`, put its name in `HOME_PLATFORM_NAME`. Put a long password of your own in `ZIGBEE2MQTT_PASSWORD`: the Zigbee2MQTT page asks for it.

4. Zigbee2MQTT may need to be told which kind of stick it is. Its [adapter settings](https://www.zigbee2mqtt.io/guide/configuration/adapter-settings.html) say whether to add `adapter: ember` or `adapter: zstack` under `serial` in `zigbee2mqtt/configuration.yaml`.

5. Start everything:

   ```bash
   docker compose up -d
   ```

   The home is at <https://raspberrypi.local>, and Zigbee2MQTT at <https://raspberrypi.local:8443>.

6. Open the home right away and choose its password: until then, anyone on the network could choose it. Everyone in the household logs in with it, once per device.

## Trust the certificate

Caddy makes a certificate of its own for the Pi, which browsers do not know: they warn about it until its root certificate is installed. It is in `~/home-platform/caddy/caddy/pki/authorities/local/root.crt`. Copy it to each phone and computer, and install it as a trusted certificate authority:

- Android: Settings, Security, Encryption and credentials, Install a certificate, CA certificate.
- iPhone: send it to yourself, open it, install the profile in Settings, then turn on full trust in Settings, General, About, Certificate Trust Settings.
- Windows: open it, Install Certificate, Trusted Root Certification Authorities.
- macOS: open it in Keychain Access, in System, and set it to Always Trust.

## Forgot the password

```bash
cd ~/home-platform
docker compose exec home-platform server forget-password
```

Every device is logged out, and the home asks for a new password.

## Pair a device

In Zigbee2MQTT, at port 8443, click **Permit join**, then put the device in pairing mode, as its manual says. It appears in the home under the name Zigbee2MQTT gives it, which you can change in either place. A light appears once it has told its state.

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

If the logs say an integration is not started because this system cannot sandbox it, update the Pi and Docker: the sandbox needs Linux 6.7 or later, which Raspberry Pi OS "trixie" has.
