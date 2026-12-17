# 6. Show confirmed state only

Status: accepted (2026-12-17)

## Context

A device may be unreachable when a command is sent.

## Decision

Change state only when the device reports it. A command without a timely confirmation is reported as "did not respond".

## Consequences

The dashboard may lag a command slightly but never claims something that has not been confirmed.
