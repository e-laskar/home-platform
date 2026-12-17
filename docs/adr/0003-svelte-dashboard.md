# 3. Svelte dashboard served as static files

Status: accepted (2026-12-17)

## Context

The dashboard needs live updates and must not require a Node server on the Pi.

## Decision

Use Svelte and TypeScript with the static adapter. The Rust server serves the build.

## Consequences

The dashboard is one adapter using the public API and can be replaced.
