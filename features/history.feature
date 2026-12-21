Feature: History

  What happens to the devices is kept, with what caused it: the dashboard, an
  automation, or the device itself. It is kept for 30 days, so the SD card does not
  fill up.

  Scenario: The history tells what changed each device, newest first
    Given the dashboard shows "Kitchen" as off
    When I add the automation "Hall light" doing "when Hall button gets a short press, turn on Kitchen"
    And I turn on "Kitchen"
    And "Kitchen" is switched off at the wall
    And "Hall button" gets a short press
    Then the dashboard shows "Kitchen" as on
    And the history shows, newest first:
      | Kitchen     | on          | automation Hall light |
      | Hall button | short press | the device            |
      | Kitchen     | off         | the device            |
      | Kitchen     | on          | the dashboard         |

  Scenario: The history of one device, with its brightness
    Given a simulated dimmable light "Living room" that is on at 100%
    When I set the brightness of "Living room" to 40%
    And I turn on "Kitchen"
    Then the dashboard shows "Kitchen" as on
    And the history of "Living room" shows, newest first:
      | Living room | on at 40%  | the dashboard |
      | Living room | on at 100% | the device    |

  Scenario: What does not change a device is not kept
    Given the dashboard shows "Kitchen" as off
    When I turn on "Kitchen"
    And I turn on "Kitchen"
    Then the history shows, newest first:
      | Kitchen | on | the dashboard |

  Scenario: The history is kept after a restart
    Given the dashboard shows "Kitchen" as off
    When I turn on "Kitchen"
    And the server restarts
    Then the history shows, newest first:
      | Kitchen | on | the dashboard |

  Scenario: The history is forgotten after 30 days
    Given the dashboard shows "Kitchen" as off
    When I turn on "Kitchen"
    And 29 days have passed
    Then the history shows, newest first:
      | Kitchen | on | the dashboard |
    When 31 days have passed
    Then the history is empty
