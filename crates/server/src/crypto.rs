//! Random secrets, digests, and encryption of what the database must not know in the clear.
//! The key comes from the operator (`ROUTE_PLANNER_DATA_KEY`), never from the database.

use crate::error::{Error, Result};
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use rand::Rng;
use sha2::{Digest, Sha256};

const NONCE: usize = 12;

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    rand::rng().fill_bytes(&mut b);
    b
}

/// 32 random bytes, safe in an address (43 characters).
pub fn secret() -> String {
    URL_SAFE_NO_PAD.encode(random_bytes::<32>())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What is stored of a random secret. Guessable values (codes) go through `DataKey::digest` instead.
pub fn digest(secret: &str) -> String {
    hex(&Sha256::digest(secret.as_bytes()))
}

#[derive(Clone)]
pub struct DataKey {
    encrypt: [u8; 32],
    digest: [u8; 32],
}

fn mac(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(key).expect("any length");
    mac.update(message);
    mac.finalize().into_bytes().into()
}

impl DataKey {
    /// 64 hex characters (32 bytes).
    pub fn parse(text: &str) -> std::result::Result<Self, String> {
        let text = text.trim();
        if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("ROUTE_PLANNER_DATA_KEY must be 64 hex characters".into());
        }
        let master: Vec<u8> = (0..64)
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("checked above"))
            .collect();
        Ok(Self {
            encrypt: mac(&master, b"route-planner/encrypt"),
            digest: mac(&master, b"route-planner/digest"),
        })
    }

    /// Keyed digest, for values short enough to be guessed from a stolen database.
    pub fn digest(&self, purpose: &str, value: &str) -> String {
        hex(&mac(&self.digest, format!("{purpose}\0{value}").as_bytes()))
    }

    /// Nonce followed by the ciphertext; `place` ties it to where it is stored.
    pub fn encrypt(&self, place: &str, plain: &[u8]) -> Result<Vec<u8>> {
        let nonce = random_bytes::<NONCE>();
        let payload = Payload {
            msg: plain,
            aad: place.as_bytes(),
        };
        let sealed = Aes256Gcm::new(&self.encrypt.into())
            .encrypt(&nonce.into(), payload)
            .map_err(|_| Error::Internal("encryption failed".into()))?;
        Ok([nonce.as_slice(), &sealed].concat())
    }

    pub fn decrypt(&self, place: &str, sealed: &[u8]) -> Result<Vec<u8>> {
        let unreadable = || Error::Internal(format!("{place}: not readable with this data key"));
        let (nonce, sealed) = sealed.split_first_chunk::<NONCE>().ok_or_else(unreadable)?;
        let payload = Payload {
            msg: sealed,
            aad: place.as_bytes(),
        };
        Aes256Gcm::new(&self.encrypt.into())
            .decrypt(&(*nonce).into(), payload)
            .map_err(|_| unreadable())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(c: char) -> DataKey {
        DataKey::parse(&c.to_string().repeat(64)).unwrap()
    }

    #[test]
    fn sealed_values_open_only_with_their_key_and_at_their_place() {
        let sealed = key('a').encrypt("totp:1", b"secret").unwrap();
        assert_eq!(key('a').decrypt("totp:1", &sealed).unwrap(), b"secret");
        assert!(key('a').decrypt("totp:2", &sealed).is_err());
        assert!(key('b').decrypt("totp:1", &sealed).is_err());
        assert!(key('a').decrypt("totp:1", b"short").is_err());
        assert_ne!(sealed, key('a').encrypt("totp:1", b"secret").unwrap());
    }

    #[test]
    fn digests_depend_on_key_and_purpose() {
        assert_ne!(
            key('a').digest("mail", "123456"),
            key('b').digest("mail", "123456")
        );
        assert_ne!(
            key('a').digest("mail", "123456"),
            key('a').digest("login", "123456")
        );
    }

    #[test]
    fn a_key_is_64_hex_characters() {
        for bad in ["", "abc", &"g".repeat(64), &"a".repeat(63)] {
            assert!(DataKey::parse(bad).is_err());
        }
    }
}
