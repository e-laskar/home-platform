Feature: Remember the home after a restart

  Scenario: Lights are shown as they were before the restart
    Given "Living room" was dimmed to 40%
    When the server restarts
    Then the dashboard shows "Living room" as on at 40%
