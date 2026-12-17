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

/// What a light reports about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightValue {
    pub on_off: OnOff,
    /// `None` if the light cannot be dimmed.
    pub brightness: Option<Brightness>,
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

    #[test]
    fn an_invalid_brightness_says_what_the_range_is() {
        let message = "Brightness must be between 1% and 100%";
        assert_eq!(InvalidBrightness.to_string(), message);
    }
}
