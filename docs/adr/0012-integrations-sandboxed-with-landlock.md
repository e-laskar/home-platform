# 12. Integrations are sandboxed with Landlock

Status: accepted (2026-12-22)

## Context

[ADR 0004](0004-integrations-as-processes.md) lets anyone write an integration, so the home may run one it should not trust. Unsandboxed, an integration can read the home's database, with its password hash and sessions, write anywhere the home can, and send what it finds to the internet.

The repository forbids `unsafe` code, so the server cannot restrict a program between starting and running it.

## Decision

Integrations run inside [Landlock](https://landlock.io), the sandbox Linux offers to any program without privileges:

- The server starts each one through `server sandbox`. That command restricts itself and then runs the integration, which cannot undo it.
- An integration may read and run the system's programs and libraries (`/usr`, `/lib`, `/lib64`, `/bin`, `/sbin`, `/etc`) and its own program. It may read and write only its data folder and `/dev/null`.
- It may open TCP connections only to the ports it is allowed, and listen on none. A file next to the program, `<name>.permissions.json`, allows them, and may allow reading more paths: `{"connect": [1883], "read": ["/dev/ttyACM0"]}`. Without the file, it has no network.
- It cannot send signals to the server or to other programs, when Linux 6.12 or later allows it.
- Landlock restricts TCP from Linux 6.7. On an older Linux, an integration is not started, and the logs say why. `HOME_PLATFORM_SANDBOX=off` runs them unsandboxed, at the user's risk. So it is on Raspberry Pi OS, whose Linux is built without Landlock.

## Consequences

- A broken or hostile integration cannot take the home's data, nor reach the internet over TCP except on its allowed ports, to any address: Landlock knows ports, not addresses.
- Landlock does not restrict UDP yet. An integration can still send UDP, which DNS needs. Restricting it would take a seccomp filter, and DNS over TCP, if it turns out to matter.
- Docker allows Landlock by default, so the image needs no change of profile, as long as its libseccomp knows Landlock: 2.5.2 or later. Ubuntu 20.04's does not, and hides Landlock from containers.
