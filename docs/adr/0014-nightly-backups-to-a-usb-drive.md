# 14. Nightly backups to a USB drive

Status: accepted (2026-12-22)

## Context

An SD card wears out, and a Raspberry Pi can be lost or broken. Its owner should not have to name every device, write every automation and pair every Zigbee device again. A copy kept on the same SD card would be lost with it, and one sent to the cloud would break the promise that nothing leaves the home.

## Decision

- Every night at 03:00, in the home's time zone, the home writes one file, `home-YYYY-MM-DD.tar.gz`, to the folder `HOME_PLATFORM_BACKUPS` names: a folder on a USB drive. It keeps the 14 newest backups and removes older ones, and never touches the other files of the folder.
- The home never creates that folder. When it is missing, because the drive is not plugged in, the backup fails, the dashboard says so, and the phones get an alert, instead of a copy landing on the SD card.
- A backup holds a manifest with its format and database schema, a copy of the database made with `VACUUM INTO` while the home runs, what the integrations keep in `integration-data`, and the folders `HOME_PLATFORM_BACKUP_FOLDERS` lists, such as Zigbee2MQTT's, which knows the paired devices and the network key.
- The dashboard tells when the last backup was made, and can download a backup of the home as it is now, with or without a drive.
- Backups are not encrypted. The file is written as the account the home runs as, so only it and root can read it.

## Consequences

- The household password, stored hashed, comes back with a backup, and so does the Zigbee network key, so devices need no pairing again on a new card.
- Anyone who gets hold of the drive or of a downloaded backup can read the Zigbee network key, the alert topic and the history: the drive should stay at home.
- Caddy's certificate authority is not backed up: its key can only be read by root. After a restore on a new card, phones and computers trust the new certificate again.
- The nightly backup reads and writes while the home works, for a few seconds at 03:00.
- Restoring a backup is done from the command line ([ADR 0015](0015-restore-from-the-command-line.md)).
