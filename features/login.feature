Feature: Log in with the household password

  The home has one password, chosen the first time the dashboard opens. Nothing
  can be seen or controlled without logging in with it.

  Scenario: The password is chosen the first time
    Given the home has no password yet
    When I choose the password "correct horse battery"
    Then I can see the home

  Scenario: A password that is too short is refused
    Given the home has no password yet
    When I choose the password "short"
    Then I am told "A password has between 8 and 128 characters"
    And I cannot see the home

  Scenario: The password is chosen only once
    Given the home's password is "correct horse battery"
    When I choose the password "another password"
    Then I am told the home already has a password

  Scenario: Logging in with the password
    Given the home's password is "correct horse battery"
    When I log in with "correct horse battery"
    Then I can see the home

  Scenario: A wrong password is refused
    Given the home's password is "correct horse battery"
    When I log in with "wrong horse battery"
    Then I am told the password is not the right one
    And I cannot see the home

  Scenario: Nothing can be controlled without logging in
    Given the home's password is "correct horse battery"
    When someone who has not logged in asks to turn on "Kitchen"
    Then they are told to log in first

  Scenario: The live feed cannot be watched without logging in
    Given the home's password is "correct horse battery"
    When someone who has not logged in opens the live feed
    Then they are told to log in first

  Scenario: Logging out
    Given I am logged in
    When I log out
    Then I cannot see the home

  Scenario: Logging out everywhere
    Given I am logged in
    And I am logged in on another device too
    When I log out everywhere
    Then I cannot see the home
    And the other device cannot see the home

  Scenario: The login is remembered when the server restarts
    Given I am logged in
    When the server restarts
    Then I can see the home
