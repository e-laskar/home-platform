Feature: Weather

  The weather where the home is comes from a service on the internet, asked only if the
  home is told which one.

  Scenario: See the weather where the home is
    Given a weather service that tells 7.1 °C and rain
    When I say the home is in Paris
    And I look at the weather
    Then it is 7.1 °C with rain

  Scenario: The weather needs the home's location
    Given a weather service that tells 7.1 °C and rain
    When I look at the weather
    Then I am told "Set where the home is to know its weather"

  Scenario: The home asks no service unless told to
    Given the home is in Paris
    When I look at the weather
    Then I am told "Set HOME_PLATFORM_WEATHER to know the weather"

  Scenario: The weather service is down
    Given a weather service that is down
    When I say the home is in Paris
    And I look at the weather
    Then I am told the weather is not known
