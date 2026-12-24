Feature: Restore the home from a backup

  A backup is restored from the command line, with the home stopped, such as on a new
  SD card. It brings back the devices with their names and rooms, the automations, the
  scenes, the history, the household password, what the integrations keep and the folders
  it holds, such as Zigbee2MQTT's. The home as it was is saved first, and a backup that
  cannot be restored changes nothing.

  Scenario: Restore a home on a new SD card
    Given the home also backs up the folder "zigbee2mqtt"
    And the automation "at 22:30, turn on Kitchen"
    And "Kitchen" was renamed to "Cooking corner"
    When I download a backup from the dashboard
    And I restore that backup on a new home
    Then the dashboard of the new home shows "Cooking corner" as off
    And the new home has the automation "at 22:30, turn on Cooking corner"
    And the new home asks for the same household password
    And the folder "zigbee2mqtt" of the new home is the one in the backup

  Scenario: The home as it was is saved before a restore
    Given the home keeps its backups on a USB drive
    And the dashboard shows "Kitchen" as off
    And I have a backup of another home
    When I restore that backup
    Then a backup of the home as it was is on the USB drive

  Scenario: A backup from a newer version is refused
    Given "Kitchen" was renamed to "Cooking corner"
    And I have a backup made by a newer version of the home
    When I restore that backup
    Then the restore is refused with "This backup was made by a newer version of the home: update it first"
    And the dashboard still shows "Cooking corner" as off

  Scenario: A damaged backup is refused
    Given "Kitchen" was renamed to "Cooking corner"
    And I have a backup whose end is cut off
    When I restore that backup
    Then the restore is refused with "This backup is damaged and cannot be restored"
    And the dashboard still shows "Cooking corner" as off

  Scenario: A backup from an older version is brought up to date
    Given I have a backup made by an older version of the home, with a light "Desk lamp"
    When I restore that backup on a new home
    Then the dashboard of the new home shows "Desk lamp" as on
