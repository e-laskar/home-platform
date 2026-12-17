# 2. Hexagonal architecture

Status: accepted (2026-12-17)

## Context

Devices, storage and the UI will change more often than the business rules.

## Decision

`domain` has no project dependencies. `application` holds use cases and ports and depends only on `domain`. Adapters depend inwards. `server` wires them together.

## Consequences

Cargo rejects imports that are not declared, and CI checks the declared dependencies of the two inner crates.
