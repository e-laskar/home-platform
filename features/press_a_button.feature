Feature: Press a button

  A button is a device of its own that reports how it was pressed.
  Each press is an event, even the same press twice, so a press can trigger an automation.

  Scenario Outline: See a press without a refresh
    Given the dashboard shows "Hall button" as never pressed
    When "Hall button" gets a <press> press
    Then the dashboard shows the last press of "Hall button" as <press> without a refresh

    Examples:
      | press  |
      | short  |
      | double |
      | long   |

  Scenario: The same press twice is two presses
    Given "Hall button" got a short press
    When "Hall button" gets a short press
    Then the dashboard shows a new short press of "Hall button"

  Scenario: A button cannot be turned on
    Given the dashboard shows "Hall button" as never pressed
    When I turn on "Hall button"
    Then I am told "Hall button" does not support this command

  Scenario: A button keeps its last press after a restart
    Given "Hall button" got a long press
    When the server restarts
    Then the dashboard shows the last press of "Hall button" as long

  Scenario: Rename a button
    Given the dashboard shows "Hall button" as never pressed
    When I rename "Hall button" to "Porch button"
    Then the dashboard shows "Porch button" as never pressed without a refresh
