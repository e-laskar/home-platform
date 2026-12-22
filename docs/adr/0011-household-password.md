# 11. A household password, behind HTTPS

Status: accepted (2026-12-22)

## Context

The home listens on the local network ([ADR 0010](0010-docker-compose-on-a-raspberry-pi.md)), where anyone could control it. A household shares its devices, and its members do not need different rights yet. Passkeys need a domain name the browser trusts, which a home network rarely has.

## Decision

- The home has one password, chosen in the dashboard the first time it opens. It has between 8 and 128 characters and is kept as an Argon2 hash.
- Logging in creates a session for the device, kept for a year in a cookie the page's scripts cannot read (`HttpOnly`), sent only by the home's own pages (`SameSite=Strict`), and only over HTTPS when `HOME_PLATFORM_HTTPS` says the home is behind it (`Secure`). Only a hash of the session's token is stored.
- Every API route and the live feed ask for a session, except the ones to choose the password, log in and log out. The dashboard's files are served to anyone, so it can show the login page.
- A wrong password is answered a second later, to slow down guessing.
- Logging out ends the session of the device; logging out everywhere ends all of them.
- On the Raspberry Pi, [Caddy](https://caddyserver.com) serves the home over HTTPS with a certificate of its own, so the password does not cross the Wi-Fi in clear.

## Consequences

Until the password is chosen, anyone on the network can choose it: the installation guide says to choose it right after starting the home. A forgotten password is reset by stopping the home and running `server forget-password`, which also ends every session. Each device shows a warning about Caddy's certificate until its root certificate is installed on it.
