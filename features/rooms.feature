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
