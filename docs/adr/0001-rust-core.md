# 1. Rust for the core

Status: accepted (2026-12-17)

## Context

The platform runs continuously on a Raspberry Pi 4 and needs a small footprint and strict domain modelling.

## Decision

Write the core in Rust and ship it as one binary.

## Consequences

Contributing to the core requires Rust. Integrations stay open to any language (see ADR 4).
