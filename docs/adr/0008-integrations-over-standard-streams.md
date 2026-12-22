# 8. Integrations speak JSON lines over their standard streams

Status: accepted (2026-12-22)

## Context

[ADR 0004](0004-integrations-as-processes.md) runs integrations as separate programs. They need a way to talk to the server that any language offers, that needs no setup from the user, and that lets the server sandbox them in step 7.

Options considered:

- Standard input and output, one JSON object per line: every language reads and writes lines, the server starts the program and knows when it stops, and no port is opened. Language servers and MCP servers work this way.
- A local WebSocket the integration connects to: the integration could run on another machine, but it would need to be started apart and to prove who it is.
- gRPC: typed, but needs generated code and a library in each language.

## Decision

The server starts every executable of the integrations folder and talks to it over its standard input and output, one JSON object per line, as [the integration protocol](../integration-protocol.md) describes. It starts it again one second after it stops.

When an integration starts, it announces its devices with their actual state, which replaces the stored one.

## Consequences

An integration runs on the same machine as the server. The server owns its process, so step 7 can sandbox it when starting it.
Writing an integration needs no library: a program that reads and writes lines of JSON is enough.
