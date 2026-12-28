Feature: Switches with several buttons

  A switch may have several buttons, each with its own name.
  Each one gets short and long presses, and starts its own automations.

  Scenario: See which button was pressed
    Given a simulated switch "Hall switch" with the buttons On, Up, Down and Off
    When On of "Hall switch" gets a short press
    Then the dashboard shows the last press of "Hall switch" as short on On

  Scenario: Each button starts its own automation
    Given a simulated switch "Hall switch" with the buttons On, Up, Down and Off
    And the automation "when On of Hall switch gets a short press, turn on Kitchen"
    And the automation "when Off of Hall switch gets a short press, turn off Kitchen"
    When On of "Hall switch" gets a short press
    Then the dashboard shows "Kitchen" as on
    When Off of "Hall switch" gets a short press
    Then the dashboard shows "Kitchen" as off

  Scenario: An automation names the button of a switch that has several
    Given a simulated switch "Hall switch" with the buttons On, Up, Down and Off
    When I add the automation "when Hall switch gets a short press, turn on Kitchen"
    Then I am told "Hall switch has several buttons: choose one"

  Scenario: Refuse a button the switch does not have
    Given a simulated switch "Hall switch" with the buttons On, Up, Down and Off
    When I add the automation "when Left of Hall switch gets a short press, turn on Kitchen"
    Then I am told "Hall switch has no button Left"

  Scenario: The history tells which button was pressed, even after a restart
    Given a simulated switch "Hall switch" with the buttons On, Up, Down and Off
    And the automation "when Off of Hall switch gets a long press, turn off Kitchen"
    When Off of "Hall switch" gets a long press
    Then the history shows "Hall switch" got a long press on Off
    When the server restarts
    Then the history shows "Hall switch" got a long press on Off
    And the dashboard shows the last press of "Hall switch" as long on Off
    And the dashboard lists the automation "when Off of Hall switch gets a long press, turn off Kitchen"

  Scenario: A Philips Hue dimmer switch, through Zigbee2MQTT
    Given Zigbee2MQTT has paired a Hue dimmer switch "Stairs switch"
    When On of "Stairs switch" is pressed and released
    Then the dashboard shows the last press of "Stairs switch" as short on On
    When Off of "Stairs switch" is held for 3 seconds
    Then "Stairs switch" got a single long press on Off
