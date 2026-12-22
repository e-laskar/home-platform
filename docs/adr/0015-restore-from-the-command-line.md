# 15. Restore from the command line

Status: accepted (2026-12-22)

## Context

A backup is only worth something once it can be restored, most often on a new SD card after the old one has worn out. A restore replaces the whole home, so a mistake there costs more than one anywhere else: restoring the wrong file, a damaged one, or one made by a newer version should lose nothing. The database cannot be replaced while the home uses it.

## Decision

- A backup is restored with `server restore <file>`, with the home and Zigbee2MQTT stopped. The dashboard cannot restore one: that would stop the very server it talks to.
- The backup is unpacked into a folder next to the database and checked first: its manifest, the version of its format and schema, and a database that opens. A backup that is damaged or from a newer version is refused, and nothing changes.
- The home as it is is then saved as `before-restore-<time>.tar.gz`, on the USB drive if it is plugged in, or next to the database. Nightly backups do not count it, so it is never removed. If it cannot be saved, nothing is restored.
- The backup then replaces the database, what the integrations keep, and the folders listed in `HOME_PLATFORM_BACKUP_FOLDERS` with the same name, such as Zigbee2MQTT's. Their `log` folders are kept. Folders the backup holds but that are not listed are said and left.
- A database from an older version is brought up to date when the home starts, as after an update.

## Consequences

- Zigbee2MQTT's folder is mounted read-write in the home's container, so a restore can put it back.
- A restore that fails halfway, such as on a full SD card, can leave a mix: the message says where the home as it was is saved, to restore it in turn.
- Sessions come back with the database, so devices logged in to the restored home stay logged in, and the others log in with its password.
