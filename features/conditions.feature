Feature: Conditions

  An automation can check conditions before it acts: the time of day, the state of a
  light, or the day of the week. It acts only when all of them hold.

  Scenario: An automation acts only within its time window, which can cross midnight
    Given the home is in Paris
    And the automation "at 07:30, turn on Kitchen, only between 22:00 and 06:00"
    And the automation "at 23:30, turn on Living room, only between 22:00 and 06:00"
    When the clock runs from 07:00 to 07:45 on 2026-12-21
    Then the dashboard still shows "Kitchen" as off
    When the clock runs from 23:00 to 23:45 on 2026-12-21
    Then the dashboard shows "Living room" as on at 100%

  Scenario: An automation acts only if a light is in the state it expects
    Given the automation "when Hall button gets a short press, turn on Kitchen, only if Living room is on"
    When "Hall button" gets a short press
    Then the dashboard shows the last press of "Hall button" as short
    And the dashboard still shows "Kitchen" as off
    When I turn on "Living room"
    And "Hall button" gets a short press
    Then the dashboard shows "Kitchen" as on

  Scenario: An automation acts only on its days of the week
    Given the home is in Paris
    And the automation "at 09:00, turn on Kitchen, only on saturday and sunday"
    When the clock runs from 08:59 to 09:01 on 2026-12-21
    Then the dashboard still shows "Kitchen" as off
    When the clock runs from 08:59 to 09:01 on 2026-12-26
    Then the dashboard shows "Kitchen" as on

  Scenario: An automation acts only when all its conditions hold
    Given the home is in Paris
    And the automation "at 23:30, turn on Kitchen, only between 22:00 and 06:00, only on saturday"
    When the clock runs from 23:29 to 23:31 on 2026-12-21
    Then the dashboard still shows "Kitchen" as off
    When the clock runs from 23:29 to 23:31 on 2026-12-26
    Then the dashboard shows "Kitchen" as on

  Scenario: Conditions are listed and kept after a restart
    Given the automation "at 23:30, turn on Living room, only between 22:00 and 06:00, only if Kitchen is off, only on monday and friday"
    When the server restarts
    Then the dashboard lists the automation "at 23:30, turn on Living room, only between 22:00 and 06:00, only if Kitchen is off, only on monday and friday"

  Scenario: Only a light can be checked
    Given the dashboard shows "Kitchen" as off
    When I add the automation "at 07:30, turn on Kitchen, only if Hall button is on"
    Then I am told "Hall button is not a light"

  Scenario: A time window ends at another time than it starts
    Given the dashboard shows "Kitchen" as off
    When I add the automation "at 07:30, turn on Kitchen, only between 22:00 and 22:00"
    Then I am told "A time window must end at another time than it starts"
