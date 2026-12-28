# 16. The dashboard installed on phones

Status: accepted (2026-12-28)

## Context

The home is controlled from phones, where opening a browser and finding an address is slow. An app of its own for Android and for iPhone would be two more interfaces to build, sign and update, and an iPhone app needs a Mac and a paid Apple account. The dashboard already does everything, and alerts already reach phones through ntfy ([ADR 0013](0013-alerts-through-ntfy.md)).

## Decision

- The dashboard is a web app that phones install: it has an icon and a name, and opens without the address bar.
- A service worker keeps the files of the dashboard on the phone, so that it opens even when the home does not answer. The page is asked of the home first, for 3 seconds, so that an update shows at once.
- What the devices do is never kept: an app opened away from home says that the home cannot be reached, rather than show an old state as the actual one. It tries again every 2 seconds.
- A phone that wakes up or changes network opens a new connection to the home, since the one it had may be dead without the phone knowing.
- On a narrow screen, Home and History are in a bar at the bottom.

## Consequences

Browsers only install web apps over HTTPS with a certificate they trust, so the root certificate of the Pi has to be installed on each phone first. Away from home, the app does not control the home, unless the phone is connected to it through a VPN.
