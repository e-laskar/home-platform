Feature: Alerts on the phone

  An automation can send an alert to the phones of the home, on its own or along with a
  command to lights.

  Scenario: A door that opens sends an alert
    Given the phones of the home get its alerts
    And the automation "when Front door opens, send 'Front door is open'"
    When "Front door" reports open
    Then the dashboard shows "Front door" reads open
    And the phones get "Front door is open"
    And the dashboard still shows "Kitchen" as off

  Scenario: An automation commands lights and sends an alert
    Given the phones of the home get its alerts
    And the automation "when Hallway detects motion, turn on Kitchen and send 'Someone is in the hallway'"
    When "Hallway" reports motion
    Then the dashboard shows "Kitchen" as on
    And the phones get "Someone is in the hallway"

  Scenario: Alerts are kept after a restart
    Given the phones of the home get its alerts
    And the automation "when Front door has been open for 10 minutes, send 'Close the door'"
    When the server restarts
    Then the dashboard lists the automation "when Front door has been open for 10 minutes, send 'Close the door'"

  Scenario: Check that alerts reach the phones
    Given the phones of the home get its alerts
    Then the dashboard can send alerts
    When I send a test alert
    Then the phones get "Alerts from the home work"

  Scenario: Alerts need to be set up
    Given the dashboard shows "Kitchen" as off
    Then the dashboard cannot send alerts
    When I add the automation "when Front door opens, send 'Front door is open'"
    Then I am told "Set HOME_PLATFORM_ALERTS to send alerts"
    When I send a test alert
    Then I am told "Set HOME_PLATFORM_ALERTS to send alerts"

  Scenario: An alert says something
    Given the phones of the home get its alerts
    When I add the automation "when Front door opens, send ' '"
    Then I am told "An alert must have between 1 and 200 characters"
