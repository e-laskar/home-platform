use crate::{
    access::{Access, AccessError, Token},
    ports::{Clock, Keys, Secrets, StorageFailed},
};
use domain::{InvalidPassword, SESSION_LIFETIME};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

#[derive(Default)]
struct MemoryKeys {
    password: Mutex<Option<String>>,
    sessions: Mutex<BTreeMap<String, SystemTime>>,
}

impl Keys for MemoryKeys {
    fn password_hash(&self) -> Result<Option<String>, StorageFailed> {
        Ok(self.password.lock().unwrap().clone())
    }

    fn keep_first_password(&self, hash: &str) -> Result<bool, StorageFailed> {
        let mut password = self.password.lock().unwrap();
        if password.is_some() {
            return Ok(false);
        }
        *password = Some(hash.to_owned());
        Ok(true)
    }

    fn start_session(&self, digest: &str, started_at: SystemTime) -> Result<(), StorageFailed> {
        self.sessions
            .lock()
            .unwrap()
            .insert(digest.to_owned(), started_at);
        Ok(())
    }

    fn session_started(&self, digest: &str) -> Result<Option<SystemTime>, StorageFailed> {
        Ok(self.sessions.lock().unwrap().get(digest).copied())
    }

    fn end_session(&self, digest: &str) -> Result<(), StorageFailed> {
        self.sessions.lock().unwrap().remove(digest);
        Ok(())
    }

    fn end_all_sessions(&self) -> Result<(), StorageFailed> {
        self.sessions.lock().unwrap().clear();
        Ok(())
    }

    fn forget_password(&self) -> Result<(), StorageFailed> {
        *self.password.lock().unwrap() = None;
        self.end_all_sessions()
    }
}

struct BrokenKeys;

impl Keys for BrokenKeys {
    fn password_hash(&self) -> Result<Option<String>, StorageFailed> {
        Err(StorageFailed("disk full".to_owned()))
    }

    fn keep_first_password(&self, _hash: &str) -> Result<bool, StorageFailed> {
        Err(StorageFailed("disk full".to_owned()))
    }

    fn start_session(&self, _digest: &str, _started_at: SystemTime) -> Result<(), StorageFailed> {
        Err(StorageFailed("disk full".to_owned()))
    }

    fn session_started(&self, _digest: &str) -> Result<Option<SystemTime>, StorageFailed> {
        Err(StorageFailed("disk full".to_owned()))
    }

    fn end_session(&self, _digest: &str) -> Result<(), StorageFailed> {
        Err(StorageFailed("disk full".to_owned()))
    }

    fn end_all_sessions(&self) -> Result<(), StorageFailed> {
        Err(StorageFailed("disk full".to_owned()))
    }

    fn forget_password(&self) -> Result<(), StorageFailed> {
        Err(StorageFailed("disk full".to_owned()))
    }
}

#[derive(Default)]
struct CountingSecrets {
    tokens: Mutex<u32>,
}

impl Secrets for CountingSecrets {
    fn hash(&self, password: &str) -> String {
        format!("hashed {password}")
    }

    fn matches(&self, password: &str, hash: &str) -> bool {
        hash == format!("hashed {password}")
    }

    fn new_token(&self) -> String {
        let mut tokens = self.tokens.lock().unwrap();
        *tokens += 1;
        format!("token {tokens}")
    }

    fn digest(&self, token: &str) -> String {
        format!("digest of {token}")
    }
}

struct MovableClock(Mutex<SystemTime>);

impl Clock for MovableClock {
    fn now(&self) -> SystemTime {
        *self.0.lock().unwrap()
    }
}

const PASSWORD: &str = "correct horse battery";

struct Home {
    access: Access,
    keys: Arc<MemoryKeys>,
    clock: Arc<MovableClock>,
}

fn home() -> Home {
    let keys = Arc::new(MemoryKeys::default());
    let clock = Arc::new(MovableClock(Mutex::new(
        SystemTime::UNIX_EPOCH + Duration::from_secs(1000),
    )));
    let access = Access::new(
        keys.clone(),
        Arc::new(CountingSecrets::default()),
        clock.clone(),
    );
    Home {
        access,
        keys,
        clock,
    }
}

fn set_up() -> (Home, Token) {
    let home = home();
    let token = home.access.set_up(PASSWORD).unwrap();
    (home, token)
}

#[test]
fn choosing_the_first_password_keeps_its_hash_and_opens_a_session() {
    let home = home();
    assert_eq!(home.access.has_password(), Ok(false));

    let token = home.access.set_up(PASSWORD);

    assert_eq!(token, Ok(Token("token 1".to_owned())));
    assert_eq!(home.access.has_password(), Ok(true));
    assert_eq!(
        *home.keys.password.lock().unwrap(),
        Some(format!("hashed {PASSWORD}"))
    );
    let started = home
        .keys
        .sessions
        .lock()
        .unwrap()
        .get("digest of token 1")
        .copied();
    assert_eq!(started, Some(home.clock.now()));
    assert_eq!(home.access.is_open(&Token("token 1".to_owned())), Ok(true));
}

#[test]
fn a_password_too_short_or_too_long_is_not_kept() {
    let home = home();

    assert_eq!(
        home.access.set_up("short"),
        Err(AccessError::InvalidPassword(InvalidPassword))
    );
    assert_eq!(home.access.has_password(), Ok(false));
    assert!(home.keys.sessions.lock().unwrap().is_empty());
}

#[test]
fn the_password_is_chosen_only_once() {
    let (home, _) = set_up();

    assert_eq!(
        home.access.set_up("another password"),
        Err(AccessError::AlreadySetUp)
    );
    assert_eq!(
        home.access.log_in("another password"),
        Err(AccessError::WrongPassword)
    );
    assert_eq!(home.keys.sessions.lock().unwrap().len(), 1);
}

#[test]
fn logging_in_opens_a_session_of_its_own_for_the_right_password_only() {
    let (home, first) = set_up();

    let second = home.access.log_in(PASSWORD).unwrap();
    let wrong = home.access.log_in("wrong horse battery");

    assert_ne!(first, second);
    assert_eq!(wrong, Err(AccessError::WrongPassword));
    assert_eq!(home.access.is_open(&second), Ok(true));
    assert_eq!(home.keys.sessions.lock().unwrap().len(), 2);
}

#[test]
fn there_is_no_logging_in_before_a_password_is_chosen() {
    let home = home();

    assert_eq!(home.access.log_in(PASSWORD), Err(AccessError::NotSetUp));
}

#[test]
fn a_session_is_open_for_a_year_and_unknown_tokens_never_are() {
    let (home, token) = set_up();

    *home.clock.0.lock().unwrap() += SESSION_LIFETIME - Duration::from_secs(1);
    assert_eq!(home.access.is_open(&token), Ok(true));
    *home.clock.0.lock().unwrap() += Duration::from_secs(1);
    assert_eq!(home.access.is_open(&token), Ok(false));
    assert_eq!(home.access.is_open(&Token("token 9".to_owned())), Ok(false));
}

#[test]
fn logging_out_ends_only_the_session_of_the_device() {
    let (home, first) = set_up();
    let second = home.access.log_in(PASSWORD).unwrap();

    home.access.log_out(&first).unwrap();

    assert_eq!(home.access.is_open(&first), Ok(false));
    assert_eq!(home.access.is_open(&second), Ok(true));
}

#[test]
fn logging_out_everywhere_ends_every_session() {
    let (home, first) = set_up();
    let second = home.access.log_in(PASSWORD).unwrap();

    home.access.log_out_everywhere().unwrap();

    assert_eq!(home.access.is_open(&first), Ok(false));
    assert_eq!(home.access.is_open(&second), Ok(false));
}

#[test]
fn forgetting_the_password_ends_every_session_and_lets_a_new_one_be_chosen() {
    let (home, first) = set_up();

    home.access.forget_password().unwrap();

    assert_eq!(home.access.has_password(), Ok(false));
    assert_eq!(home.access.is_open(&first), Ok(false));
    assert!(home.access.set_up("a brand new password").is_ok());
}

#[test]
fn storage_failures_are_passed_on() {
    let failed = StorageFailed("disk full".to_owned());
    let clock = Arc::new(MovableClock(Mutex::new(SystemTime::UNIX_EPOCH)));
    let access = Access::new(
        Arc::new(BrokenKeys),
        Arc::new(CountingSecrets::default()),
        clock,
    );
    let token = Token("token 1".to_owned());

    assert_eq!(access.has_password(), Err(failed.clone()));
    assert_eq!(
        access.set_up(PASSWORD),
        Err(AccessError::Storage(failed.clone()))
    );
    assert_eq!(
        access.log_in(PASSWORD),
        Err(AccessError::Storage(failed.clone()))
    );
    assert_eq!(access.is_open(&token), Err(failed.clone()));
    assert_eq!(access.log_out(&token), Err(failed.clone()));
    assert_eq!(access.log_out_everywhere(), Err(failed.clone()));
    assert_eq!(access.forget_password(), Err(failed));
}

#[test]
fn what_went_wrong_is_told_in_words() {
    let told = |error: AccessError| error.to_string();

    assert_eq!(
        told(AccessError::InvalidPassword(InvalidPassword)),
        "A password has between 8 and 128 characters"
    );
    assert_eq!(
        told(AccessError::AlreadySetUp),
        "The home already has a password"
    );
    assert_eq!(told(AccessError::NotSetUp), "The home has no password yet");
    assert_eq!(
        told(AccessError::WrongPassword),
        "This is not the password of the home"
    );
    assert_eq!(
        told(AccessError::Storage(StorageFailed("disk full".to_owned()))),
        StorageFailed("disk full".to_owned()).to_string()
    );
}
