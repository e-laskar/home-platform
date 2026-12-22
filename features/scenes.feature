Feature: Scenes

  A scene applies several settings at once.

  Scenario: Apply a scene from the dashboard
    Given a simulated dimmable light "Living room" that is on at 100%
    And the scene "Evening" doing "set the brightness of Living room to 40%, turn on Kitchen"
    When I apply the scene "Evening"
    Then the dashboard shows "Living room" as on at 40%
    And the dashboard shows "Kitchen" as on

  Scenario: Scenes are kept after a restart
    Given the scene "Evening" doing "turn on Kitchen, close Shutters"
    When the server restarts
    Then the dashboard lists the scene "Evening" doing "turn on Kitchen, close Shutters"

  Scenario: Change a scene
    Given the scene "Evening" doing "turn on Kitchen"
    When I change the scene "Evening" into "Night" doing "turn off Kitchen, set Heating to 17 °C"
    Then the dashboard lists the scene "Night" doing "turn off Kitchen, set Heating to 17 °C"

  Scenario: Delete a scene
    Given the scene "Evening" doing "turn on Kitchen"
    When I delete the scene "Evening"
    Then the dashboard lists no scene

  Scenario: An automation applies a scene
    Given the scene "Evening" doing "turn on Kitchen, turn on Coffee machine"
    And the automation "when Hall button gets a double press, apply Evening"
    When "Hall button" gets a double press
    Then the dashboard shows "Kitchen" as on
    And the dashboard shows "Coffee machine" as on

  Scenario: A scene goes on when one of its devices does not respond
    Given a simulated light "Kitchen" that is off and unreachable
    And the scene "Evening" doing "turn on Kitchen, turn on Coffee machine"
    When I apply the scene "Evening"
    Then I am told "Kitchen" did not respond
    And the dashboard shows "Coffee machine" as on

  Scenario: A scene used by an automation cannot be deleted
    Given the scene "Evening" doing "turn on Kitchen"
    And the automation "when Hall button gets a double press, apply Evening"
    When I try to delete the scene "Evening"
    Then I am told "The automation Automation uses this scene"

  Scenario: Refuse a scene without devices
    Given the dashboard shows "Kitchen" as off
    When I add the scene "Evening" doing ""
    Then I am told "A scene needs a device"

  Scenario: Refuse a scene that sets a device twice
    Given the dashboard shows "Kitchen" as off
    When I add the scene "Evening" doing "turn on Kitchen, turn off Kitchen"
    Then I am told "Kitchen is in this scene twice"

  Scenario: Refuse a setting the device does not have
    Given the dashboard shows "Kitchen" as off
    When I add the scene "Evening" doing "close Kitchen"
    Then I am told "Kitchen" does not support this command
