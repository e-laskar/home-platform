Feature: Control a light

  Scenario: Turn on a light
    Given a simulated light "Kitchen" that is off
    When I turn on "Kitchen"
    Then the dashboard shows "Kitchen" as on

  Scenario: See a change made elsewhere
    Given the dashboard shows "Kitchen" as off
    When "Kitchen" is switched on at the wall
    Then the dashboard shows "Kitchen" as on without a refresh

  Scenario: The light does not respond
    Given a simulated light "Kitchen" that is off and unreachable
    When I turn on "Kitchen"
    Then I am told "Kitchen" did not respond
    And the dashboard still shows "Kitchen" as off
