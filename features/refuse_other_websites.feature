Feature: Refuse other websites

  A website can point its own name at the home's address (DNS rebinding).
  The browser then treats the home as part of that website.

  Scenario: Another website cannot control a light
    Given a simulated light "Kitchen" that is off
    When a website on "evil.example" asks to turn on "Kitchen"
    Then the website is refused
    And the dashboard still shows "Kitchen" as off

  Scenario: Another website cannot watch the home
    Given a simulated light "Kitchen" that is off
    When a website on "evil.example" opens the live feed
    Then the website is refused

  Scenario: The home answers to the names it is given
    Given the home answers to "raspberrypi.local"
    And a simulated light "Kitchen" that is off
    When a website on "raspberrypi.local" asks to turn on "Kitchen"
    Then the dashboard shows "Kitchen" as on
