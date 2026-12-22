use std::fmt;

/// Value of the `OnOff` capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnOff {
    On,
    Off,
}

/// Value of the `Brightness` capability, from 1% to 100%. Off is `OnOff::Off`, not 0%.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Brightness(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidBrightness;

impl fmt::Display for InvalidBrightness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Brightness must be between 1% and 100%")
    }
}

impl std::error::Error for InvalidBrightness {}

impl Brightness {
    pub const FULL: Self = Self(100);

    pub fn new(percent: i64) -> Result<Self, InvalidBrightness> {
        match u8::try_from(percent) {
            Ok(percent @ 1..=100) => Ok(Self(percent)),
            _ => Err(InvalidBrightness),
        }
    }

    pub fn percent(self) -> u8 {
        self.0
    }
}

/// The color temperature of white light, in kelvins: 2700 K is warm, 6500 K is daylight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ColorTemperature(u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidColorTemperature;

impl fmt::Display for InvalidColorTemperature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "A color temperature must be between {} K and {} K",
            ColorTemperature::LOWEST,
            ColorTemperature::HIGHEST
        )
    }
}

impl std::error::Error for InvalidColorTemperature {}

impl ColorTemperature {
    const LOWEST: u16 = 1000;
    const HIGHEST: u16 = 10_000;

    pub fn new(kelvin: i64) -> Result<Self, InvalidColorTemperature> {
        match u16::try_from(kelvin) {
            Ok(kelvin @ Self::LOWEST..=Self::HIGHEST) => Ok(Self(kelvin)),
            _ => Err(InvalidColorTemperature),
        }
    }

    pub fn kelvin(self) -> u16 {
        self.0
    }
}

impl fmt::Display for ColorTemperature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} K", self.0)
    }
}

/// The color temperatures a light takes, from its warmest to its coolest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WhiteTones {
    warmest: ColorTemperature,
    coolest: ColorTemperature,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidWhiteTones;

impl fmt::Display for InvalidWhiteTones {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("The warmest white of a light cannot be cooler than its coolest")
    }
}

impl std::error::Error for InvalidWhiteTones {}

impl WhiteTones {
    pub fn new(
        warmest: ColorTemperature,
        coolest: ColorTemperature,
    ) -> Result<Self, InvalidWhiteTones> {
        if warmest > coolest {
            return Err(InvalidWhiteTones);
        }
        Ok(Self { warmest, coolest })
    }

    pub fn warmest(self) -> ColorTemperature {
        self.warmest
    }

    pub fn coolest(self) -> ColorTemperature {
        self.coolest
    }

    pub fn take(self, kelvin: i64) -> Option<ColorTemperature> {
        ColorTemperature::new(kelvin)
            .ok()
            .filter(|temperature| (self.warmest..=self.coolest).contains(temperature))
    }
}

/// The white of a light that has white tones: the tones it takes, and the one it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct White {
    pub tones: WhiteTones,
    pub temperature: ColorTemperature,
}

/// What a light reports about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightValue {
    pub on_off: OnOff,
    /// `None` if the light cannot be dimmed.
    pub brightness: Option<Brightness>,
    /// `None` if the light has no white tones to set.
    pub white: Option<White>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_goes_from_1_to_100_percent() {
        for percent in [1, 100] {
            let brightness = Brightness::new(percent).unwrap();
            assert_eq!(i64::from(brightness.percent()), percent);
        }
        for percent in [-1, 0, 101, 256 + 50] {
            assert_eq!(Brightness::new(percent), Err(InvalidBrightness));
        }
    }

    fn kelvin(kelvin: i64) -> ColorTemperature {
        ColorTemperature::new(kelvin).unwrap()
    }

    #[test]
    fn a_color_temperature_goes_from_1000_to_10000_kelvins() {
        for kelvin in [1000, 2700, 10_000] {
            assert_eq!(
                i64::from(ColorTemperature::new(kelvin).unwrap().kelvin()),
                kelvin
            );
        }
        for kelvin in [-1, 0, 999, 10_001, 65_536 + 2700] {
            assert_eq!(ColorTemperature::new(kelvin), Err(InvalidColorTemperature));
        }
        assert_eq!(
            InvalidColorTemperature.to_string(),
            "A color temperature must be between 1000 K and 10000 K"
        );
        assert_eq!(kelvin(2700).to_string(), "2700 K");
    }

    #[test]
    fn white_tones_go_from_the_warmest_to_the_coolest() {
        let tones = WhiteTones::new(kelvin(2200), kelvin(6500)).unwrap();
        assert_eq!(
            (tones.warmest(), tones.coolest()),
            (kelvin(2200), kelvin(6500))
        );
        assert!(WhiteTones::new(kelvin(2700), kelvin(2700)).is_ok());
        assert_eq!(
            WhiteTones::new(kelvin(6500), kelvin(2200)),
            Err(InvalidWhiteTones)
        );
        assert_eq!(
            InvalidWhiteTones.to_string(),
            "The warmest white of a light cannot be cooler than its coolest"
        );
    }

    #[test]
    fn a_light_takes_only_the_color_temperatures_of_its_white_tones() {
        let tones = WhiteTones::new(kelvin(2200), kelvin(6500)).unwrap();
        for taken in [2200, 4000, 6500] {
            assert_eq!(tones.take(taken), Some(kelvin(taken)));
        }
        for refused in [2199, 6501, 0, 100_000] {
            assert_eq!(tones.take(refused), None);
        }
    }

    #[test]
    fn an_invalid_brightness_says_what_the_range_is() {
        let message = "Brightness must be between 1% and 100%";
        assert_eq!(InvalidBrightness.to_string(), message);
    }
}
