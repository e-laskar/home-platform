Feature: Control light brightness

  Scenario: Dim a light
    Given a simulated dimmable light "Living room" that is on at 100%
    When I set the brightness of "Living room" to 40%
    Then the dashboard shows "Living room" as on at 40%

  Scenario: Refuse an impossible brightness
    Given a simulated dimmable light "Living room" that is on at 100%
    When I set the brightness of "Living room" to 150%
    Then I am told brightness must be between 1% and 100%
    And the dashboard still shows "Living room" as on at 100%

  Scenario: A light that cannot be dimmed
    Given a simulated light "Kitchen" that only turns on and off
    When I open the dashboard
    Then the dashboard offers no brightness control for "Kitchen"
