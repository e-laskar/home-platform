Feature: Zigbee devices through Zigbee2MQTT

  Zigbee2MQTT drives a Zigbee USB stick and speaks MQTT. The Zigbee integration
  brings the lights, buttons and sensors it has paired to the home.

  Scenario: The devices Zigbee2MQTT has paired are shown with their state
    Given Zigbee2MQTT has paired a dimmable light "Desk lamp" that is on at 60% and a button "Remote"
    Then the dashboard shows "Desk lamp" as on at 60%
    And the dashboard shows "Remote" as never pressed

  Scenario: A command goes to Zigbee2MQTT and the light confirms it
    Given Zigbee2MQTT has paired a dimmable light "Desk lamp" that is on at 60% and a button "Remote"
    When I set the brightness of "Desk lamp" to 25%
    Then the dashboard shows "Desk lamp" as on at 25%

  Scenario: A light switched off at the wall is shown off
    Given Zigbee2MQTT has paired a dimmable light "Desk lamp" that is on at 60% and a button "Remote"
    When Zigbee2MQTT reports "Desk lamp" as off
    Then the dashboard shows "Desk lamp" as off

  Scenario: A Zigbee button runs automations
    Given Zigbee2MQTT has paired a dimmable light "Desk lamp" that is on at 60% and a button "Remote"
    When I add the automation "when Remote gets a double press, turn off Desk lamp"
    And "Remote" sends the action "double"
    Then the dashboard shows the last press of "Remote" as double
    And the dashboard shows "Desk lamp" as off

  Scenario: A light Zigbee2MQTT says is offline did not respond
    Given Zigbee2MQTT has paired a dimmable light "Desk lamp" that is on at 60% and a button "Remote"
    When Zigbee2MQTT says "Desk lamp" is offline
    And I set the brightness of "Desk lamp" to 25%
    Then I am told "Desk lamp" did not respond
    And the dashboard still shows "Desk lamp" as on at 60%

  Scenario: A light paired later is shown and controlled
    Given Zigbee2MQTT has paired a dimmable light "Desk lamp" that is on at 60% and a button "Remote"
    When Zigbee2MQTT pairs a light "Shed" that is off
    Then the dashboard shows "Shed" as off
    When I turn on "Shed"
    Then the dashboard shows "Shed" as on

  Scenario: Zigbee sensors run automations from their first report
    Given Zigbee2MQTT has paired a dimmable light "Desk lamp" that is on at 60% and a button "Remote"
    When Zigbee2MQTT pairs a contact sensor "Gate" and a motion sensor "Porch motion"
    Then the dashboard reads nothing yet for "Gate"
    And the dashboard reads nothing yet for "Porch motion"
    When I add the automation "when Gate opens, turn off Desk lamp"
    And Zigbee2MQTT reports "Porch motion" as {"occupancy": true}
    And Zigbee2MQTT reports "Gate" as {"contact": false}
    Then the dashboard shows "Gate" reads open
    And the dashboard shows "Porch motion" reads motion
    And the dashboard shows "Desk lamp" as off

  Scenario: Zigbee devices tell their levels
    Given Zigbee2MQTT has paired a dimmable light "Desk lamp" that is on at 60% and a button "Remote"
    When Zigbee2MQTT pairs a climate sensor "Cellar"
    Then the dashboard shows no temperature for "Cellar"
    And the dashboard shows no battery for "Remote"
    When Zigbee2MQTT reports "Cellar" as {"temperature": 12.34, "humidity": 71.2, "battery": 80}
    Then the dashboard shows a temperature of 12.3 for "Cellar"
    And the dashboard shows a humidity of 71.2 for "Cellar"
    And the dashboard shows a battery of 80 for "Cellar"
    When "Remote" sends the action "double"
    Then the dashboard shows a battery of 90 for "Remote"
    And the dashboard shows the last press of "Remote" as double

  Scenario: Zigbee plugs, covers and thermostats are controlled
    Given Zigbee2MQTT has paired a dimmable light "Desk lamp" that is on at 60% and a button "Remote"
    When Zigbee2MQTT pairs a plug "Kettle", a cover "Blind" and a thermostat "Radiator"
    Then the dashboard shows "Kettle" as off
    And the dashboard shows "Blind" as closed
    And the dashboard shows "Radiator" set to 19 °C
    When I turn on "Kettle"
    Then the dashboard shows "Kettle" as on
    When I move "Blind" to 40%
    Then the dashboard shows "Blind" as open at 40%
    When I set "Radiator" to 21.5 °C
    Then the dashboard shows "Radiator" set to 21.5 °C
