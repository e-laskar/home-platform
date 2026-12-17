# 7. Store devices in SQLite

Status: accepted (2026-12-18)

## Context

Devices are kept in memory, so a restart forgets them. The platform runs on a Raspberry Pi, as one binary, with no other server.
History and automations will come later, and they will need to be filtered and sorted.

Options considered:

- SQLite: embedded, transactional, survives power cuts, queried in SQL, one file to back up
- redb: embedded and pure Rust, but key-value only, so history queries would be written by hand
- A JSON file: simplest, but rewritten whole at every change, which wears SD cards, and cannot be queried
- sled: its development has mostly stopped and its file format is not stable

## Decision

Store devices in one SQLite file through `rusqlite`, with SQLite compiled in (`bundled`).
`HOME_PLATFORM_DB` sets the file, `home-platform.db` by default.
The file uses write-ahead logging with `synchronous = NORMAL`, which writes less and still survives a crash of the program.
`PRAGMA user_version` records which schema changes have been applied.

A device is stored with its last confirmed state and when it was reported.
A real light keeps its state while the server restarts, so the simulated lights start again from the stored state.
From step 5, integrations report the actual state when they start, and that report replaces the stored one.

Storing can fail, for example when the disk is full. The storage port reports such failures, so the user is told instead of the server stopping.

## Consequences

The build needs a C compiler, which it already needed.
Queries run synchronously on a single connection behind a lock. They are small; if they ever slow requests down, they can move to a blocking thread pool.
The in-memory adapter is removed.
