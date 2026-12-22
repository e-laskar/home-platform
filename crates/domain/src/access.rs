use std::{
    fmt,
    time::{Duration, SystemTime},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Password(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPassword;

impl fmt::Display for InvalidPassword {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("A password has between 8 and 128 characters")
    }
}

impl Password {
    pub fn new(password: &str) -> Result<Self, InvalidPassword> {
        match password.chars().count() {
            8..=128 => Ok(Self(password.to_owned())),
            _ => Err(InvalidPassword),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub const SESSION_LIFETIME: Duration = Duration::from_secs(365 * 24 * 60 * 60);

pub fn session_is_open(started_at: SystemTime, now: SystemTime) -> bool {
    now.duration_since(started_at)
        .is_ok_and(|open_for| open_for < SESSION_LIFETIME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_has_between_8_and_128_characters_whatever_they_are() {
        for password in [
            "12345678",
            "correct horse battery",
            "éèàçùâêî",
            &"a".repeat(128),
        ] {
            assert_eq!(
                Password::new(password).map(|p| p.as_str().to_owned()),
                Ok(password.to_owned())
            );
        }
        for password in ["", "1234567", "éèàçùâê", &"a".repeat(129)] {
            assert_eq!(Password::new(password), Err(InvalidPassword), "{password}");
        }
    }

    #[test]
    fn a_session_is_open_for_a_year_from_when_it_started() {
        let started = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let year = SESSION_LIFETIME;

        assert!(session_is_open(started, started));
        assert!(session_is_open(
            started,
            started + year - Duration::from_secs(1)
        ));
        assert!(!session_is_open(started, started + year));
        assert!(!session_is_open(started, started - Duration::from_secs(1)));
        assert_eq!(year, Duration::from_secs(31_536_000));
    }

    #[test]
    fn the_rule_is_told_in_words() {
        assert_eq!(
            InvalidPassword.to_string(),
            "A password has between 8 and 128 characters"
        );
    }
}
