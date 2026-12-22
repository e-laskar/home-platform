Feature: Light color temperature

  A light with white tones is set from warm to cool, in kelvins: 2700 K is the warm
  white of a bulb at home, 6500 K is daylight. Each light says the range it takes,
  since bulbs differ. Setting the color temperature turns a light on.

  Scenario: Warm up a light
    Given a simulated light "Living room" with white tones from 2200 K to 6500 K, on at 100% and 4000 K
    When I set the color temperature of "Living room" to 2700 K
    Then the dashboard shows "Living room" as on at 100% and 2700 K

  Scenario: Refuse a color temperature the light does not take
    Given a simulated light "Living room" with white tones from 2200 K to 6500 K, on at 100% and 4000 K
    When I set the color temperature of "Living room" to 1800 K
    Then I am told "Living room takes a color temperature between 2200 K and 6500 K"
    And the dashboard still shows "Living room" as on at 100% and 4000 K

  Scenario: A light without white tones
    Given a simulated light "Kitchen" that only turns on and off
    When I open the dashboard
    Then the dashboard offers no color temperature control for "Kitchen"

  Scenario: Setting the color temperature turns a light on
    Given a simulated light "Living room" with white tones from 2200 K to 6500 K, off
    When I set the color temperature of "Living room" to 3000 K
    Then the dashboard shows "Living room" as on and 3000 K

  Scenario: An automation warms the light in the evening
    Given a simulated light "Living room" with white tones from 2200 K to 6500 K, on at 100% and 4000 K
    And the automation "at 21:00, set Living room to 2200 K"
    When the clock runs from 20:59 to 21:00 on 2026-12-23
    Then the dashboard shows "Living room" as on at 100% and 2200 K

  Scenario: A scene sets brightness and color temperature at once
    Given a simulated light "Living room" with white tones from 2200 K to 6500 K, on at 100% and 4000 K
    And the scene "Evening" doing "set Living room to 40% at 2700 K, turn off Kitchen"
    When I apply the scene "Evening"
    Then the dashboard shows "Living room" as on at 40% and 2700 K

  Scenario: Refuse a color temperature for a light without white tones
    Given the dashboard shows "Kitchen" as off
    When I add the scene "Evening" doing "set Kitchen to 2700 K"
    Then I am told "Kitchen" does not support this command

  Scenario: A Zigbee light is set through Zigbee2MQTT
    Given Zigbee2MQTT has paired a light "Desk lamp" with white tones from 2200 K to 4000 K, on at 60% and 2700 K
    When I set the color temperature of "Desk lamp" to 4000 K
    Then the dashboard shows "Desk lamp" as on at 60% and 4000 K
