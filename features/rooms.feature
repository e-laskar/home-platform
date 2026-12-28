Feature: Rooms

  Scenario: Put a device in a room
    Given a simulated light "Kitchen" that is off
    When I put "Kitchen" in the room "Ground floor"
    Then the dashboard shows "Kitchen" in the room "Ground floor" without a refresh

  Scenario: A device stays in its room after a restart
    Given a simulated light "Kitchen" that is off
    And I put "Kitchen" in the room "Ground floor"
    When the server restarts
    Then the dashboard shows "Kitchen" in the room "Ground floor"

  Scenario: Take a device out of its room
    Given a simulated light "Kitchen" that is off
    And I put "Kitchen" in the room "Ground floor"
    And the dashboard shows "Kitchen" in the room "Ground floor"
    When I take "Kitchen" out of its room
    Then the dashboard shows "Kitchen" in no room

  Scenario: Refuse a room whose name is too long
    Given a simulated light "Kitchen" that is off
    When I put "Kitchen" in a room whose name has 41 characters
    Then I am told a name must have between 1 and 40 characters
    And the dashboard still shows "Kitchen" as off

  Scenario: Turn on the lights of a room, and nothing else
    Given a simulated light "Kitchen" that is off
    And I put "Kitchen" in the room "Ground floor"
    And I put "Living room" in the room "Ground floor"
    And I put "Coffee machine" in the room "Ground floor"
    When I turn on the lights of "Ground floor"
    Then the dashboard shows "Kitchen" as on
    And the dashboard shows "Living room" as on
    And the dashboard shows "Coffee machine" as off

  Scenario: Turn off the lights of a room
    Given a simulated dimmable light "Living room" that is on at 100%
    And I put "Living room" in the room "Ground floor"
    When I turn off the lights of "Ground floor"
    Then the dashboard shows "Living room" as off

  Scenario: The lights of a room turn on even when one of them does not respond
    Given a simulated light "Kitchen" that is off and unreachable
    And I put "Kitchen" in the room "Ground floor"
    And I put "Living room" in the room "Ground floor"
    When I turn on the lights of "Ground floor"
    Then I am told "Kitchen" did not respond
    And the dashboard shows "Living room" as on

  Scenario: Refuse to turn on the lights of a room that has none
    Given a simulated light "Kitchen" that is off
    When I turn on the lights of "Cellar"
    Then I am told there is no light in "Cellar"
