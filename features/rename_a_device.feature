Feature: Rename a device

  Scenario: Rename a light
    Given a simulated light "Kitchen" that is off
    When I rename "Kitchen" to "Pantry"
    Then the dashboard shows "Pantry" as off without a refresh
    And the dashboard no longer lists "Kitchen"

  Scenario: A renamed light keeps its name after a restart
    Given "Kitchen" was renamed to "Pantry"
    When the server restarts
    Then the dashboard shows "Pantry" as off

  Scenario: Refuse an empty name
    Given a simulated light "Kitchen" that is off
    When I rename "Kitchen" to "   "
    Then I am told a name must have between 1 and 40 characters
    And the dashboard still shows "Kitchen" as off
