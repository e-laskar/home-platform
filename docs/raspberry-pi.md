# Install on a Raspberry Pi

The home runs with Docker Compose, next to [Mosquitto](https://mosquitto.org), an MQTT broker, [Zigbee2MQTT](https://www.zigbee2mqtt.io), which drives a Zigbee USB stick, and [Caddy](https://caddyserver.com), which serves them over HTTPS. [ADR 0010](adr/0010-docker-compose-on-a-raspberry-pi.md) and [ADR 0011](adr/0011-household-password.md) say why.

## What you need

- A Raspberry Pi 4 or 5 with 2 GB of memory or more, and Raspberry Pi OS Lite, 64-bit, based on Debian 13 "trixie".
- A Zigbee USB stick that Zigbee2MQTT supports, such as a Sonoff ZBDongle-E or ZBDongle-P. Plug it into a USB 2 port, or use a short extension cable: USB 3 ports disturb Zigbee.
- Zigbee lights, plugs, covers such as shutters, thermostats, buttons, and contact, motion, temperature and humidity sensors. [The list of devices Zigbee2MQTT supports](https://www.zigbee2mqtt.io/supported-devices/) says which ones. A switch with several buttons, such as the Philips Hue dimmer, has automations for each of them if Zigbee2MQTT tells when each is released and held; other remotes count as one button.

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

4. Zigbee2MQTT may need to be told which kind of stick it is. Its [adapter settings](https://www.zigbee2mqtt.io/guide/configuration/adapter-settings.html) say whether to add `adapter: ember`, `adapter: zstack` or, for a ConBee, `adapter: deconz` under `serial` in `zigbee2mqtt/configuration.yaml`.

5. The home runs integrations in a sandbox that needs Landlock, which the Linux of Raspberry Pi OS is built without. Check yours:

   ```bash
   grep LANDLOCK /boot/config-$(uname -r)
   ```

   If it says `CONFIG_SECURITY_LANDLOCK is not set`, integrations do not start unless you add `HOME_PLATFORM_SANDBOX=off` to `.env`. They can then read the home's data and reach the network freely, though still inside the container: run only integrations you trust.

6. Start everything:

   ```bash
   docker compose up -d
   ```

   The home is at <https://raspberrypi.local>, and Zigbee2MQTT at <https://raspberrypi.local:8443>.

7. Open the home right away and choose its password: until then, anyone on the network could choose it. Everyone in the household logs in with it, once per device.

## Trust the certificate

Caddy makes a certificate of its own for the Pi, which browsers do not know: they warn about it until its root certificate is installed. It is in `~/home-platform/caddy/caddy/pki/authorities/local/root.crt`. Copy it to each phone and computer, and install it as a trusted certificate authority:

- Android: Settings, Security, Encryption and credentials, Install a certificate, CA certificate.
- iPhone: send it to yourself, open it, install the profile in Settings, then turn on full trust in Settings, General, About, Certificate Trust Settings.
- Windows: open it, Install Certificate, Trusted Root Certification Authorities.
- macOS: open it in Keychain Access, in System, and set it to Always Trust.

## Install the app on the phones

The dashboard installs as an app, with its icon and without the address bar. Install the certificate of the Pi on the phone first, as above, then open the dashboard and log in:

- Android, in Chrome: the menu, **Add to home screen**, then **Install**.
- iPhone, in Safari: the share button, then **Add to Home Screen**. The app then asks for the password of the home once more.

Away from home, or when the Pi is off, the app says that the home cannot be reached, and opens it once it answers.

## See the weather

The Weather page shows the temperatures inside. For the weather outside, add this line to `.env`, then run `docker compose up -d`:

```bash
HOME_PLATFORM_WEATHER=https://api.open-meteo.com
```

[Open-Meteo](https://open-meteo.com) is then told where the home is, to about a kilometer. Set the location of the home on the dashboard first.

## Get alerts on the phones

Automations can send alerts to phones with the [ntfy](https://ntfy.sh) app, for Android and iPhone. ntfy runs on the Pi too, so alerts stay on your network: a phone gets them at home, or once it is back.

1. Make up a topic that is hard to guess, since whoever knows it can read the alerts and send some:

   ```bash
   echo "home-$(openssl rand -hex 8)"
   ```

2. Add these lines to `.env`, with your topic:

   ```bash
   COMPOSE_PROFILES=alerts
   HOME_PLATFORM_ALERTS=http://ntfy/home-0123456789abcdef
   ```

3. Start ntfy, and the home again:

   ```bash
   docker compose up -d
   ```

4. Install the certificate of the Pi on the phone, as above, then the ntfy app. In it, subscribe to your topic, with **Use another server** and `https://raspberrypi.local:8444`.

5. In the home, click **Send a test alert**.

On an iPhone, alerts may come hours late unless `.env` also has `NTFY_UPSTREAM_BASE_URL=https://ntfy.sh`: only that server may wake the app. It is told that an alert is waiting, not what it says.

To get alerts away from home without a VPN, use the public server instead: leave `COMPOSE_PROFILES` out, set `HOME_PLATFORM_ALERTS` to `https://ntfy.sh/` followed by your topic, and subscribe to it in the app without changing the server. Your alerts then go through ntfy.sh, which can read them.

## Back up the home

Every night at 03:00, the home can back itself up to a USB drive: its devices and their names, rooms, automations, scenes, history and password, and Zigbee2MQTT's folder, so Zigbee devices need no pairing again. It keeps the 14 newest backups, one file a night.

1. Plug a USB drive into the Pi, and find its partition, such as `sda1`, and its UUID:

   ```bash
   lsblk -f
   ```

2. Mount it at `/mnt/backups` on every start, even when it is missing, and make a folder the home can write to:

   ```bash
   sudo mkdir -p /mnt/backups
   echo "UUID=your-uuid /mnt/backups auto defaults,nofail 0 2" | sudo tee -a /etc/fstab
   sudo systemctl daemon-reload
   sudo mount /mnt/backups
   sudo mkdir /mnt/backups/home-platform
   sudo chown 1000:1000 /mnt/backups/home-platform
   sudo chmod 700 /mnt/backups/home-platform
   ```

   A drive formatted as FAT or exFAT does not keep owners: format it as ext4 instead, with `sudo mkfs.ext4 /dev/sda1`, which erases it.

3. Add this line to `.env`, and start the home again:

   ```bash
   BACKUP_DRIVE=/mnt/backups
   ```

   ```bash
   docker compose up -d
   ```

The dashboard tells when the last backup was made. If the drive is not plugged in, the backup fails, the dashboard says so, and phones get an alert if alerts are set up: nothing is written to the SD card. **Download a backup now**, on the dashboard, works without a drive too.

Backups are not encrypted: whoever has the drive or a downloaded backup can read the history and the Zigbee network key. Keep them at home.

Caddy's certificate is not in backups. After a restore on a new SD card, install the new root certificate on phones and computers again, as above.

## Restore a backup

To restore the home on a new SD card, install it first as above, with the USB drive. Then, or to go back to an earlier backup, stop the home and Zigbee2MQTT, and restore the backup of your choice:

```bash
cd ~/home-platform
ls /mnt/backups/home-platform
docker compose stop home-platform zigbee2mqtt
docker compose run --rm --no-deps home-platform restore /backups/home-platform/home-2026-12-21.tar.gz
docker compose up -d
```

For a backup downloaded from the dashboard, copy it into `~/home-platform/data` and restore `/data/home-2026-12-21.tar.gz` instead.

The devices come back with their names and rooms, and so do the automations, scenes, history and the household password. Zigbee2MQTT gets its folder back, with its network key and devices, so Zigbee devices need no pairing again.

The home as it was is saved first, as `before-restore-` followed by the date and time, on the USB drive or in `data`: restore it to undo. A backup that is damaged or made by a newer version is refused, and nothing changes: update the home with `docker compose pull` to restore a newer one.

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

If the logs say an integration is not started because this system cannot sandbox it, its Linux is older than 6.7 or built without Landlock, as Raspberry Pi OS is: see step 5 of the installation.
