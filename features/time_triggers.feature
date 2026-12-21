Feature: Time triggers

  An automation can start at a time of day, or at sunrise or sunset with an offset,
  in the home's time zone. Sunrise and sunset need the home's location.

  Scenario: An automation starts at a time of day
    Given the home is in Paris
    And the automation "at 07:30, turn on Kitchen"
    When the clock runs from 07:00 to 07:29 on 2026-12-21
    Then the dashboard still shows "Kitchen" as off
    When the clock runs from 07:30 to 07:31 on 2026-12-21
    Then the dashboard shows "Kitchen" as on

  Scenario: An automation starts after sunset
    Given the home is in Paris
    And the automation "15 minutes after sunset, turn on Kitchen"
    When the clock runs from 16:00 to 17:05 on 2026-12-21
    Then the dashboard still shows "Kitchen" as off
    When the clock runs from 17:05 to 17:20 on 2026-12-21
    Then the dashboard shows "Kitchen" as on

  Scenario: An automation starts before sunrise
    Given the home is in Paris
    And the automation "30 minutes before sunrise, set the brightness of Living room to 40%"
    When the clock runs from 07:55 to 08:20 on 2026-12-21
    Then the dashboard shows "Living room" as on at 40%

  Scenario: The dashboard shows where the home is
    Given the dashboard shows "Kitchen" as off
    When I say the home is in Paris
    Then the dashboard shows the home at 48.8566, 2.3522 in "Europe/Paris"

  Scenario: Sunrise and sunset need the home's location
    Given the dashboard shows "Kitchen" as off
    When I add the automation "at sunset, turn on Kitchen"
    Then I am told "Set where the home is to use sunrise or sunset"

  Scenario: Refuse a time zone that does not exist
    Given the dashboard shows "Kitchen" as off
    When I say the home is at 48.8566, 2.3522 in "Europe/Atlantis"
    Then I am told "Unknown time zone Europe/Atlantis"

  Scenario: The location is kept after a restart
    Given the home is in Paris
    When the server restarts
    Then the dashboard shows the home at 48.8566, 2.3522 in "Europe/Paris"
