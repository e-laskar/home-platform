Feature: Temperature, humidity and battery levels

  Some devices measure levels: a climate sensor its room, and anything on a battery
  how much is left. An automation can start when a level crosses a threshold.

  Scenario: A level is unknown before its first report
    Given the dashboard shows "Kitchen" as off
    Then the dashboard shows no temperature for "Bedroom"
    And the dashboard shows no battery for "Front door"

  Scenario: See levels without a refresh
    Given the dashboard shows "Kitchen" as off
    When "Bedroom" measures a temperature of 21.5
    Then the dashboard shows a temperature of 21.5 for "Bedroom"
    When "Bedroom" measures a humidity of 45
    Then the dashboard shows a humidity of 45 for "Bedroom"
    And the dashboard shows a temperature of 21.5 for "Bedroom"

  Scenario: A temperature that rises above a threshold turns on a light
    Given the automation "when Bedroom temperature rises above 25, turn on Kitchen"
    When "Bedroom" measures a temperature of 24.9
    And "Bedroom" measures a temperature of 25.1
    Then the dashboard shows "Kitchen" as on without a refresh

  Scenario: A battery that falls below a threshold turns on a light
    Given the automation "when Front door battery falls below 15, turn on Kitchen"
    When "Front door" measures a battery of 15
    And "Front door" measures a battery of 14
    Then the dashboard shows "Kitchen" as on without a refresh

  Scenario: A level that stays above its threshold starts nothing again
    Given the automation "when Bedroom temperature rises above 25, turn on Kitchen"
    When "Bedroom" measures a temperature of 24
    And "Bedroom" measures a temperature of 26
    Then the dashboard shows "Kitchen" as on
    When I turn off "Kitchen"
    And "Bedroom" measures a temperature of 27
    And "Bedroom" measures a temperature of 20
    Then the dashboard shows a temperature of 20 for "Bedroom"
    And the dashboard still shows "Kitchen" as off

  Scenario: A level that wavers around its threshold starts nothing again
    Given the automation "when Bedroom temperature rises above 25, turn on Kitchen"
    When "Bedroom" measures a temperature of 24
    And "Bedroom" measures a temperature of 25.1
    Then the dashboard shows "Kitchen" as on
    When I turn off "Kitchen"
    And "Bedroom" measures a temperature of 24.9
    And the server restarts
    And "Bedroom" measures a temperature of 25.2
    Then the dashboard shows a temperature of 25.2 for "Bedroom"
    And the dashboard still shows "Kitchen" as off
    When "Bedroom" measures a temperature of 24
    And "Bedroom" measures a temperature of 25.1
    Then the dashboard shows "Kitchen" as on

  Scenario: Levels are kept after a restart
    Given the dashboard shows "Kitchen" as off
    When "Bedroom" measures a temperature of -3.5
    Then the dashboard shows a temperature of -3.5 for "Bedroom"
    When the server restarts
    Then the dashboard shows a temperature of -3.5 for "Bedroom"

  Scenario: The history keeps only the changes that matter
    Given the dashboard shows "Kitchen" as off
    When "Bedroom" measures a temperature of 20
    And "Bedroom" measures a temperature of 20.9
    And "Bedroom" measures a temperature of 21
    And "Front door" measures a battery of 90
    And "Front door" measures a battery of 86
    And "Front door" measures a battery of 85
    Then the history shows, newest first:
      | Front door | battery 85     | the device |
      | Front door | battery 90     | the device |
      | Bedroom    | temperature 21 | the device |
      | Bedroom    | temperature 20 | the device |

  Scenario Outline: An automation expects only a level its device measures, within reach
    Given the dashboard shows "Kitchen" as off
    When I add the automation "when <level>, turn on Living room"
    Then I am told "<reason>"

    Examples:
      | level                              | reason                                             |
      | Kitchen temperature rises above 25 | Kitchen does not report this                       |
      | Front door humidity falls below 30 | Front door does not report this                    |
      | Bedroom humidity rises above 120   | A humidity must be between 0% and 100%             |
      | Bedroom temperature rises above 200 | A temperature must be between -100 °C and 100 °C  |
