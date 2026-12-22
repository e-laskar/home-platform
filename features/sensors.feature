Feature: Sensors that see a door open or someone move

  A contact sensor tells whether a door or window is open, and a motion sensor
  whether something moves. They only report, and a change can trigger an automation.

  Scenario: A sensor has nothing to show before its first report
    Given the dashboard shows "Kitchen" as off
    Then the dashboard reads nothing yet for "Front door"
    And the dashboard reads nothing yet for "Hallway"

  Scenario Outline: See a reading without a refresh
    Given the dashboard shows "Kitchen" as off
    When "<sensor>" reports <reading>
    Then the dashboard shows "<sensor>" reads <reading> without a refresh

    Examples:
      | sensor     | reading   |
      | Front door | open      |
      | Front door | closed    |
      | Hallway    | motion    |
      | Hallway    | no_motion |

  Scenario: Opening a door turns on a light
    Given the automation "when Front door opens, turn on Kitchen"
    When "Front door" reports open
    Then the dashboard shows "Kitchen" as on without a refresh

  Scenario: Another reading does nothing
    Given the automation "when Front door opens, turn on Kitchen"
    When "Front door" reports closed
    Then the dashboard shows "Front door" reads closed without a refresh
    And the dashboard still shows "Kitchen" as off

  Scenario: Motion or a press turns on the same light
    Given the automation "when Hallway detects motion or when Hall button gets a short press, turn on Kitchen"
    When "Hallway" reports motion
    Then the dashboard shows "Kitchen" as on without a refresh

  Scenario: A reading told again is not a change
    Given the automation "when Front door opens, turn on Kitchen"
    When "Front door" reports open
    Then the dashboard shows "Kitchen" as on
    When I turn off "Kitchen"
    And "Front door" reports open
    And "Hallway" reports motion
    Then the dashboard shows "Hallway" reads motion without a refresh
    And the dashboard still shows "Kitchen" as off

  Scenario: A sensor keeps its last reading after a restart
    Given the dashboard shows "Kitchen" as off
    When "Front door" reports open
    Then the dashboard shows "Front door" reads open
    When the server restarts
    Then the dashboard shows "Front door" reads open

  Scenario: The history tells what sensors reported
    Given the dashboard shows "Kitchen" as off
    When "Front door" reports open
    And "Hallway" reports motion
    And "Front door" reports closed
    Then the history shows, newest first:
      | Front door | closed | the device |
      | Hallway    | motion | the device |
      | Front door | open   | the device |

  Scenario Outline: An automation expects only what its sensor reports
    Given the dashboard shows "Kitchen" as off
    When I add the automation "when <device> <reads>, turn on Living room"
    Then I am told "<device> does not report this"

    Examples:
      | device     | reads          |
      | Front door | detects motion |
      | Hallway    | opens          |
      | Kitchen    | opens          |

  Scenario: A sensor cannot be turned on
    Given the dashboard shows "Kitchen" as off
    When I turn on "Front door"
    Then I am told "Front door" does not support this command
