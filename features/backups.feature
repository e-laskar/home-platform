Feature: Back up the home

  Every night at 03:00, in the home's time zone, the home writes a backup to its folder
  on a USB drive. A backup holds the database, the data of the integrations and the
  folders it is told to add, such as Zigbee2MQTT's. The 14 newest nightly backups are
  kept. The home never creates the folder itself, so an unplugged drive is noticed.

  Scenario: A backup is made every night
    Given the home keeps its backups on a USB drive
    And the home also backs up the folder "zigbee2mqtt"
    And the dashboard shows "Kitchen" as off
    When the clock runs from 02:58 to 03:01 on 2026-12-22
    Then a backup dated 2026-12-22 is on the USB drive
    And that backup holds the devices of the home
    And that backup holds the folder "zigbee2mqtt"
    And the dashboard shows the last backup was made on 2026-12-22

  Scenario: Back up now from the dashboard
    Given the dashboard shows "Kitchen" as off
    When I download a backup from the dashboard
    Then that backup holds the devices of the home

  Scenario: Only recent backups are kept
    Given the home keeps its backups on a USB drive
    And 14 nightly backups from 2026-12-08 to 2026-12-21 are on the USB drive
    And the file "photos.zip" is on the USB drive
    And the dashboard shows "Kitchen" as off
    When the clock runs from 03:00 to 03:00 on 2026-12-22
    Then a backup dated 2026-12-22 is on the USB drive
    And the backup dated 2026-12-08 is no longer on the USB drive
    And 14 backups are on the USB drive
    And the file "photos.zip" is still on the USB drive

  Scenario: A failed backup is reported
    Given the home keeps its backups on a USB drive
    And 1 nightly backups from 2026-12-21 to 2026-12-21 are on the USB drive
    And the phones of the home get its alerts
    And the USB drive is unplugged
    When the clock runs from 03:00 to 03:00 on 2026-12-22
    Then the dashboard shows the last backup failed, and the last good one was made on 2026-12-21
    And the phones get "The nightly backup failed: its folder is missing. Is the USB drive plugged in?"

  Scenario: The dashboard says when backups are not set up
    Given the dashboard shows "Kitchen" as off
    Then the dashboard shows nightly backups are not set up
