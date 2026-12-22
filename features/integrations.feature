Feature: Integrations

  An integration is a program of its own that brings devices to the home. The server
  starts it, sends it commands, and hears what its devices report.

  Scenario: The devices an integration announces are shown
    Given the porch integration is installed
    Then the dashboard shows "Porch" as off
    And the dashboard shows "Gate button" as never pressed

  Scenario: A device an integration pairs later is shown and controlled
    Given the porch integration is installed
    When the porch integration pairs a light "Shed"
    Then the dashboard shows "Shed" as off
    When I turn on "Shed"
    Then the dashboard shows "Shed" as on

  Scenario: A command goes to the integration of its device
    Given the porch integration is installed
    When I turn on "Porch"
    Then the dashboard shows "Porch" as on

  Scenario: What an integration reports is shown and runs automations
    Given the porch integration is installed
    When I add the automation "when Gate button gets a long press, turn on Porch"
    And "Gate button" gets a long press
    Then the dashboard shows the last press of "Gate button" as long
    And the dashboard shows "Porch" as on

  Scenario: An integration that stops is started again, with the actual state of its devices
    Given the porch integration is installed
    When I turn on "Porch"
    Then the dashboard shows "Porch" as on
    When the porch integration stops
    Then the dashboard shows "Porch" as off
    When I turn on "Porch"
    Then the dashboard shows "Porch" as on

  Scenario: A renamed device keeps its name when its integration starts again
    Given the porch integration is installed
    When I turn on "Porch"
    Then the dashboard shows "Porch" as on
    When I rename "Porch" to "Front door"
    And the porch integration stops
    Then the dashboard shows "Front door" as off
    And the dashboard no longer lists "Porch"

  Scenario: A device its integration cannot reach did not respond
    Given the porch integration is installed
    And "Porch" cannot be reached
    When I turn on "Porch"
    Then I am told "Porch" did not respond
    And the dashboard still shows "Porch" as off
