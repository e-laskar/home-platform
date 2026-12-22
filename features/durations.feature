Feature: Durations

  An automation can start when a sensor has reported the same thing for some minutes,
  such as a door left open, or a hallway where nothing moves any more.

  Scenario: A door left open turns on a light
    Given the home is in Paris
    And the automation "when Front door has been open for 5 minutes, turn on Kitchen"
    When "Front door" reports open
    Then the dashboard shows "Front door" reads open
    When 4 minutes go by
    Then the dashboard still shows "Kitchen" as off
    When 1 minute goes by
    Then the dashboard shows "Kitchen" as on without a refresh

  Scenario: It starts once, however long it lasts
    Given the home is in Paris
    And the automation "when Hallway has detected no motion for 2 minutes, turn on Kitchen"
    When "Hallway" reports no_motion
    Then the dashboard shows "Hallway" reads no_motion
    When 2 minutes go by
    Then the dashboard shows "Kitchen" as on
    When I turn off "Kitchen"
    Then the dashboard shows "Kitchen" as off
    When 5 minutes go by
    Then the dashboard still shows "Kitchen" as off

  Scenario: A change in the meantime starts it over
    Given the home is in Paris
    And the automation "when Front door has been open for 5 minutes, turn on Kitchen"
    When "Front door" reports open
    Then the dashboard shows "Front door" reads open
    When 4 minutes go by
    And "Front door" reports closed
    Then the dashboard shows "Front door" reads closed
    When 3 minutes go by
    Then the dashboard still shows "Kitchen" as off

  Scenario: A duration is listed and kept after a restart
    Given the automation "when Hallway has detected motion for 1 minute or when Front door has been closed for 30 minutes, turn on Kitchen"
    When the server restarts
    Then the dashboard lists the automation "when Hallway has detected motion for 1 minute or when Front door has been closed for 30 minutes, turn on Kitchen"

  Scenario Outline: A duration needs a sensor that reports it, and a day at most
    Given the dashboard shows "Kitchen" as off
    When I add the automation "when <expected>, turn on Living room"
    Then I am told "<reason>"

    Examples:
      | expected                              | reason                                           |
      | Hallway has been open for 5 minutes   | Hallway does not report this                     |
      | Front door has been open for 0 minutes | A duration must be between 1 and 1440 minutes   |
      | Front door has been open for 1441 minutes | A duration must be between 1 and 1440 minutes |
