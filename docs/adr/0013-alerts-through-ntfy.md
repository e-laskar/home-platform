# 13. Alerts through ntfy

Status: accepted (2026-12-22)

## Context

An automation should reach the phones of the home when nobody looks at the dashboard. A phone in someone's pocket is only reached through a service its system keeps a connection to. Web Push would need no app, but it goes through Google's, Apple's or Mozilla's servers, and a browser accepts it only from a page whose certificate it trusts. The home sends nothing to the cloud, and that should stay true unless its owner decides otherwise.

## Decision

- Alerts are published to a topic of [ntfy](https://ntfy.sh), an open source notification service with Android and iPhone apps, over its HTTP API.
- `HOME_PLATFORM_ALERTS` is the address of the topic. Without it, the home sends no alert, and refuses automations that would.
- On the Raspberry Pi, Docker Compose can run ntfy next to the home, behind Caddy, so alerts do not leave the local network. The public ntfy.sh works too, for those who choose it.
- An alert belongs to the action of an automation, next to its command. Its title is the name of the automation.
- Alerts are sent after the commands to lights, so a service that is slow or down delays no light. One that is not sent within 10 seconds is dropped, and the logs say why.

## Consequences

- With ntfy on the Raspberry Pi, a phone gets alerts while it is on the home's network, or connected to it through a VPN. Once back, it gets those it missed in the last 12 hours.
- ntfy lets anyone who knows a topic read and write it, so its name must be hard to guess.
- Apple lets only the publisher of an app wake it. For alerts to reach iPhones at once, a self-hosted ntfy has to tell ntfy.sh that a message is waiting, without its content.
