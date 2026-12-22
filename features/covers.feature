Feature: Control a cover

  A cover is a shutter, a blind or a curtain. It opens, closes, stops, and some of them move
  to a position, from 0% closed to 100% open.

  Scenario: Open and close a cover
    Given the dashboard shows "Shutters" as closed
    When I open "Shutters"
    Then the dashboard shows "Shutters" as open at 100%
    When I close "Shutters"
    Then the dashboard shows "Shutters" as closed

  Scenario: Move a cover to a position
    Given the dashboard shows "Shutters" as closed
    When I move "Shutters" to 40%
    Then the dashboard shows "Shutters" as open at 40%
    When I stop "Shutters"
    Then the command is accepted

  Scenario: A position is between 0% and 100%
    Given the dashboard shows "Shutters" as closed
    When I move "Shutters" to 101%
    Then I am told "A position must be between 0% and 100%"

  Scenario: A light does not open
    Given the dashboard shows "Kitchen" as off
    When I open "Kitchen"
    Then I am told "Kitchen does not support this command"

  Scenario: An automation moves a cover
    Given the dashboard shows "Shutters" as closed
    And the automation "when Hall button gets a short press, move Shutters to 40%"
    And the automation "when Hall button gets a double press, open Shutters"
    And the automation "when Hall button gets a long press, close Shutters"
    When "Hall button" gets a short press
    Then the dashboard shows "Shutters" as open at 40%
    When "Hall button" gets a double press
    Then the dashboard shows "Shutters" as open at 100%
    When "Hall button" gets a long press
    Then the dashboard shows "Shutters" as closed

  Scenario: A cover and the automation that moves it are remembered after a restart
    Given the dashboard shows "Shutters" as closed
    And the automation "when Hall button gets a short press, move Shutters to 40%"
    When I move "Shutters" to 70%
    And the server restarts
    Then the dashboard shows "Shutters" as open at 70%
    And the dashboard lists the automation "when Hall button gets a short press, move Shutters to 40%"
