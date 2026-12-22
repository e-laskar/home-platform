Feature: Sandboxed integrations

  An integration may write only in its own folder and connect only to the ports it is
  allowed, so a broken or hostile one cannot take the home's data or send it away.

  Scenario: An integration writes in its own folder
    Given the porch integration is installed
    When the porch integration writes a file in its own folder
    Then it is allowed

  Scenario: An integration cannot write outside its own folder
    Given the porch integration is installed
    When the porch integration writes a file next to the home's database
    Then it is refused

  Scenario: An integration cannot read the home's database
    Given the porch integration is installed
    When the porch integration reads the home's database
    Then it is refused

  Scenario: An integration connects to the ports it is allowed
    Given a service listens on the home's machine
    And the porch integration is allowed to connect to it
    And the porch integration is installed
    When the porch integration connects to the service
    Then it is allowed

  Scenario: An integration cannot connect to other ports
    Given a service listens on the home's machine
    And the porch integration is installed
    When the porch integration connects to the service
    Then it is refused
