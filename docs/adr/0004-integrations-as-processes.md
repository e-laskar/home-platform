# 4. Integrations are separate programs

Status: accepted (2026-12-17)

## Context

Community integrations should be possible in any language, and one crash must not stop the home.

## Decision

Run integrations as separate processes speaking a documented JSON protocol, defined in step 5.

## Consequences

Blocking their internet access requires OS-level sandboxing, planned for step 7.
