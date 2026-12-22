//! Hashes the household password with Argon2 and makes session tokens.

use application::ports::Secrets;
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier},
};
use sha2::{Digest, Sha256};

pub struct Argon2Secrets;

impl Secrets for Argon2Secrets {
    fn hash(&self, password: &str) -> String {
        Argon2::default()
            .hash_password(password.as_bytes())
            .expect("the system gives random numbers for the salt")
            .to_string()
    }

    fn matches(&self, password: &str, hash: &str) -> bool {
        Argon2::default()
            .verify_password(password.as_bytes(), hash)
            .is_ok()
    }

    fn new_token(&self) -> String {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).expect("the system gives random numbers for tokens");
        hex::encode(bytes)
    }

    fn digest(&self, token: &str) -> String {
        hex::encode(Sha256::digest(token.as_bytes()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_is_kept_as_a_salted_argon2id_hash_that_only_it_matches() {
        let first = Argon2Secrets.hash("correct horse battery");
        let second = Argon2Secrets.hash("correct horse battery");

        assert!(first.starts_with("$argon2id$"), "{first}");
        assert!(!first.contains("correct horse battery"));
        assert_ne!(first, second);
        assert!(Argon2Secrets.matches("correct horse battery", &first));
        assert!(Argon2Secrets.matches("correct horse battery", &second));
        assert!(!Argon2Secrets.matches("wrong horse battery", &first));
    }

    #[test]
    fn a_hash_that_is_not_understood_matches_nothing() {
        assert!(!Argon2Secrets.matches("correct horse battery", "not a hash"));
        assert!(!Argon2Secrets.matches("", ""));
    }

    #[test]
    fn tokens_are_256_random_bits_in_hexadecimal() {
        let first = Argon2Secrets.new_token();
        let second = Argon2Secrets.new_token();

        assert_eq!(first.len(), 64);
        assert!(
            first.chars().all(|digit| digit.is_ascii_hexdigit()),
            "{first}"
        );
        assert_ne!(first, second);
    }

    #[test]
    fn the_digest_of_a_token_is_its_sha_256() {
        assert_eq!(
            Argon2Secrets.digest("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
