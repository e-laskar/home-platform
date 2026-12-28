# 17. Weather from Open-Meteo

Status: accepted (2026-12-28)

## Context

The dashboard should show the weather next to the temperatures of the home. Sensors tell the temperature inside, but a forecast only comes from a service on the internet, which has to be told where the home is. The home sends nothing to the cloud, and that should stay true unless its owner decides otherwise.

## Decision

- The weather comes from [Open-Meteo](https://open-meteo.com), an open source service that needs no account and no key, free for non-commercial use.
- `HOME_PLATFORM_WEATHER` is the address of the service, such as `https://api.open-meteo.com`, or one's own Open-Meteo. Without it, the home asks nothing.
- The server asks, not the browser, so the service never sees the phones of the home.
- It is told the location rounded to two decimals, about a kilometer, and the time zone.
- A weather is kept for 15 minutes, and asked again only when someone looks at the Weather page.

## Consequences

- The service sees the internet address of the home and roughly where it is.
- Without internet, the Weather page says so, and still shows the temperatures inside.
- The page credits Open-Meteo, as the license of its data asks.
- Automations cannot use the weather yet.
