Feature: Automations

  An automation has a name, and sends a command to one or more lights when one of its
  triggers happens, such as a button getting a given press. Each light still has to confirm
  the command before the dashboard shows it.

  Scenario: A press turns on a light
    Given the automation "when Hall button gets a double press, turn on Kitchen"
    When "Hall button" gets a double press
    Then the dashboard shows "Kitchen" as on without a refresh

  Scenario: Another press does nothing
    Given the automation "when Hall button gets a double press, turn on Kitchen"
    When "Hall button" gets a short press
    Then the dashboard shows the last press of "Hall button" as short
    And the dashboard still shows "Kitchen" as off

  Scenario: An automation can dim a light
    Given the automation "when Hall button gets a long press, set the brightness of Living room to 40%"
    When "Hall button" gets a long press
    Then the dashboard shows "Living room" as on at 40% without a refresh

  Scenario: The dashboard lists a new automation by its name without a refresh
    Given the dashboard shows "Kitchen" as off
    When I add the automation "Hall light" doing "when Hall button gets a short press, turn on Kitchen"
    Then the dashboard lists "Hall light" doing "when Hall button gets a short press, turn on Kitchen"

  Scenario: Rename an automation
    Given the automation "when Hall button gets a double press, turn on Kitchen"
    When I rename it to "Night light"
    Then the dashboard lists "Night light" doing "when Hall button gets a double press, turn on Kitchen"

  Scenario: An automation needs a name
    Given the dashboard shows "Kitchen" as off
    When I add the automation "   " doing "when Hall button gets a short press, turn on Kitchen"
    Then I am told a name must have between 1 and 40 characters

  Scenario: Change an automation
    Given the automation "when Hall button gets a double press, turn on Kitchen"
    When I change it to "when Hall button gets a long press, turn on Kitchen"
    And "Hall button" gets a double press
    Then the dashboard shows the last press of "Hall button" as double
    And the dashboard still shows "Kitchen" as off
    When "Hall button" gets a long press
    Then the dashboard shows "Kitchen" as on

  Scenario: Delete an automation
    Given the automation "when Hall button gets a double press, turn on Kitchen"
    When I delete it
    Then the dashboard lists no automation
    When "Hall button" gets a double press
    Then the dashboard shows the last press of "Hall button" as double
    And the dashboard still shows "Kitchen" as off

  Scenario: Automations are kept after a restart
    Given the automation "when Hall button gets a double press, turn on Kitchen"
    When the server restarts
    And "Hall button" gets a double press
    Then the dashboard shows "Kitchen" as on

  Scenario: Only a button can trigger an automation
    Given the dashboard shows "Kitchen" as off
    When I add the automation "when Kitchen gets a short press, turn on Living room"
    Then I am told "Kitchen is not a button"

  Scenario: The light must support the command
    Given the dashboard shows "Kitchen" as off
    When I add the automation "when Hall button gets a short press, set the brightness of Kitchen to 40%"
    Then I am told "Kitchen does not support this command"

  Scenario: One press turns on several lights
    Given the automation "when Hall button gets a short press, turn on Kitchen and Living room"
    When "Hall button" gets a short press
    Then the dashboard shows "Kitchen" as on without a refresh
    And the dashboard shows "Living room" as on without a refresh

  Scenario: Any of its triggers runs an automation
    Given the automation "when Hall button gets a short press or when Hall button gets a long press, turn on Kitchen"
    When "Hall button" gets a long press
    Then the dashboard shows "Kitchen" as on without a refresh

  Scenario: The dashboard lists every trigger and every light of an automation
    Given the dashboard shows "Kitchen" as off
    When I add the automation "Evening" doing "when Hall button gets a double press or at 19:00, turn off Kitchen and Living room"
    Then the dashboard lists "Evening" doing "when Hall button gets a double press or at 19:00, turn off Kitchen and Living room"

  Scenario: Every light must support the command
    Given the dashboard shows "Kitchen" as off
    When I add the automation "when Hall button gets a short press, set the brightness of Living room and Kitchen to 40%"
    Then I am told "Kitchen does not support this command"
