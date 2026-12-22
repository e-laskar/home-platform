Feature: Control a thermostat

  Scenario: Set the temperature to reach
    Given the dashboard shows "Heating" set to 19 °C
    When I set "Heating" to 21.5 °C
    Then the dashboard shows "Heating" set to 21.5 °C

  Scenario: A thermostat has limits
    Given the dashboard shows "Heating" set to 19 °C
    When I set "Heating" to 35.5 °C
    Then I am told "A thermostat must be set between 5 °C and 35 °C"

  Scenario: A thermostat measures the temperature
    Given the dashboard shows "Heating" set to 19 °C
    When "Heating" measures a temperature of 18.4
    Then the dashboard shows a temperature of 18.4 for "Heating"

  Scenario: An automation sets a thermostat
    Given the dashboard shows "Heating" set to 19 °C
    And the automation "when Front door opens, set Heating to 16.5 °C"
    When "Front door" reports open
    Then the dashboard shows "Heating" set to 16.5 °C

  Scenario: A thermostat and the automation that sets it are remembered after a restart
    Given the dashboard shows "Heating" set to 19 °C
    And the automation "when Front door opens, set Heating to 16.5 °C"
    When I set "Heating" to 21.5 °C
    And the server restarts
    Then the dashboard shows "Heating" set to 21.5 °C
    And the dashboard lists the automation "when Front door opens, set Heating to 16.5 °C"
