use crate::ports::{Clock, Keys, Secrets, StorageFailed};
use domain::{InvalidPassword, Password, session_is_open};
use std::{fmt, sync::Arc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessError {
    InvalidPassword(InvalidPassword),
    AlreadySetUp,
    NotSetUp,
    WrongPassword,
    Storage(StorageFailed),
}

impl fmt::Display for AccessError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPassword(invalid) => invalid.fmt(formatter),
            Self::AlreadySetUp => formatter.write_str("The home already has a password"),
            Self::NotSetUp => formatter.write_str("The home has no password yet"),
            Self::WrongPassword => formatter.write_str("This is not the password of the home"),
            Self::Storage(failed) => failed.fmt(formatter),
        }
    }
}

impl From<StorageFailed> for AccessError {
    fn from(failed: StorageFailed) -> Self {
        Self::Storage(failed)
    }
}

pub struct Access {
    keys: Arc<dyn Keys>,
    secrets: Arc<dyn Secrets>,
    clock: Arc<dyn Clock>,
}

impl Access {
    pub fn new(keys: Arc<dyn Keys>, secrets: Arc<dyn Secrets>, clock: Arc<dyn Clock>) -> Self {
        Self {
            keys,
            secrets,
            clock,
        }
    }

    pub fn has_password(&self) -> Result<bool, StorageFailed> {
        Ok(self.keys.password_hash()?.is_some())
    }

    pub fn set_up(&self, password: &str) -> Result<Token, AccessError> {
        let password = Password::new(password).map_err(AccessError::InvalidPassword)?;
        let hash = self.secrets.hash(password.as_str());
        if !self.keys.keep_first_password(&hash)? {
            return Err(AccessError::AlreadySetUp);
        }
        self.open_session()
    }

    pub fn log_in(&self, password: &str) -> Result<Token, AccessError> {
        let hash = self.keys.password_hash()?.ok_or(AccessError::NotSetUp)?;
        if !self.secrets.matches(password, &hash) {
            return Err(AccessError::WrongPassword);
        }
        self.open_session()
    }

    pub fn is_open(&self, token: &Token) -> Result<bool, StorageFailed> {
        let started = self.keys.session_started(&self.secrets.digest(&token.0))?;
        Ok(started.is_some_and(|started| session_is_open(started, self.clock.now())))
    }

    pub fn log_out(&self, token: &Token) -> Result<(), StorageFailed> {
        self.keys.end_session(&self.secrets.digest(&token.0))
    }

    pub fn log_out_everywhere(&self) -> Result<(), StorageFailed> {
        self.keys.end_all_sessions()
    }

    pub fn forget_password(&self) -> Result<(), StorageFailed> {
        self.keys.forget_password()
    }

    fn open_session(&self) -> Result<Token, AccessError> {
        let token = self.secrets.new_token();
        self.keys
            .start_session(&self.secrets.digest(&token), self.clock.now())?;
        Ok(Token(token))
    }
}
