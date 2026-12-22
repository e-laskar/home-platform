Feature: Control a plug

  Scenario: Turn a plug on and off
    Given the dashboard shows "Coffee machine" as off
    When I turn on "Coffee machine"
    Then the dashboard shows "Coffee machine" as on
    When I turn off "Coffee machine"
    Then the dashboard shows "Coffee machine" as off

  Scenario: A plug has no brightness
    Given the dashboard shows "Coffee machine" as off
    When I set the brightness of "Coffee machine" to 40%
    Then I am told "Coffee machine does not support this command"

  Scenario: An automation turns on a light and a plug
    Given the dashboard shows "Coffee machine" as off
    And the automation "when Hall button gets a short press, turn on Kitchen and Coffee machine"
    When "Hall button" gets a short press
    Then the dashboard shows "Kitchen" as on
    And the dashboard shows "Coffee machine" as on

  Scenario: An automation runs only if a plug is on
    Given the dashboard shows "Coffee machine" as off
    And the automation "when Hall button gets a short press, turn on Kitchen, only if Coffee machine is on"
    When I turn on "Coffee machine"
    Then the dashboard shows "Coffee machine" as on
    When "Hall button" gets a short press
    Then the dashboard shows "Kitchen" as on

  Scenario: A plug is remembered after a restart
    Given the dashboard shows "Coffee machine" as off
    When I turn on "Coffee machine"
    And the server restarts
    Then the dashboard shows "Coffee machine" as on
