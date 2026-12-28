Feature: Brighten and dim by steps

  Scenario: Brighten a light from a button
    Given "Living room" was dimmed to 40%
    And the automation "when Up of Hall switch gets a short press, brighten Living room by 20%"
    When Up of "Hall switch" gets a short press
    Then the dashboard shows "Living room" as on at 60%

  Scenario: Brightening stops at 100%
    Given "Living room" was dimmed to 90%
    When I brighten "Living room" by 20%
    Then the dashboard shows "Living room" as on at 100%

  Scenario: Dimming never turns a light off
    Given "Living room" was dimmed to 10%
    When I dim "Living room" by 20%
    Then the dashboard shows "Living room" as on at 1%

  Scenario: A light that is off stays off
    Given a simulated light "Living room" that is off
    When I brighten "Living room" by 20%
    Then the dashboard still shows "Living room" as off

  Scenario: Only a light that can be dimmed is brightened by steps
    Given a simulated switch "Hall switch" with the buttons On, Up, Down and Off
    When I add the automation "when Up of Hall switch gets a short press, brighten Kitchen by 20%"
    Then I am told "Kitchen" does not support this command
