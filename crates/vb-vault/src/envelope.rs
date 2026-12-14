//! The versioned envelope of spec 11.3. Every encrypted record carries its format
//! version, algorithm and key version, so an algorithm can change later without
//! rewriting the vault, and an envelope naming anything this build does not accept
//! is rejected rather than downgraded.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::Error;
use crate::keys::Keys;

pub const FORMAT_VERSION: u32 = 2;
pub const AEAD: &str = "XChaCha20-Poly1305";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Envelope {
    pub format_version: u32,
    pub aead: String,
    pub key_version: u32,
    /// 192-bit random nonce, base64.
    pub nonce: String,
    pub ciphertext: String,
    /// `token_id|project_id|value_class`, bound as associated data.
    pub aad: String,
}

/// Seal `plaintext` with the current data key. `aad` is authenticated, not encrypted.
pub fn seal(keys: &Keys, aad: &str, plaintext: &[u8]) -> Result<String, Error> {
    let version = keys.current_version();
    let key = keys.data_key(version).ok_or(Error::MissingKey(version))?;
    let cipher = XChaCha20Poly1305::new_from_slice(&key[..]).map_err(|_| Error::Decrypt)?;
    let mut nonce = [0u8; 24];
    getrandom::fill(&mut nonce).expect("OS random source unavailable");
    let ciphertext = cipher
        .encrypt(&XNonce::from(nonce), Payload { msg: plaintext, aad: aad.as_bytes() })
        .map_err(|_| Error::Decrypt)?;
    let env = Envelope {
        format_version: FORMAT_VERSION,
        aead: AEAD.to_string(),
        key_version: version,
        nonce: STANDARD.encode(nonce),
        ciphertext: STANDARD.encode(ciphertext),
        aad: aad.to_string(),
    };
    Ok(serde_json::to_string(&env).expect("envelope serializes"))
}

/// Open an envelope. `expected_aad` comes from the row it was read from, never from
/// the envelope, so one moved to another row fails here.
pub fn open(keys: &Keys, expected_aad: &str, json: &str) -> Result<Zeroizing<Vec<u8>>, Error> {
    let env: Envelope = serde_json::from_str(json).map_err(|e| Error::Corrupt(format!("envelope: {e}")))?;
    if env.format_version != FORMAT_VERSION {
        return Err(Error::UnsupportedEnvelope(format!("format version {}", env.format_version)));
    }
    if env.aead != AEAD {
        return Err(Error::UnsupportedEnvelope(format!("algorithm {}", env.aead)));
    }
    if env.aad != expected_aad {
        return Err(Error::Decrypt);
    }
    let key = keys.data_key(env.key_version).ok_or(Error::MissingKey(env.key_version))?;
    let nonce = STANDARD.decode(&env.nonce).map_err(|_| Error::Corrupt("nonce".into()))?;
    let ciphertext = STANDARD.decode(&env.ciphertext).map_err(|_| Error::Corrupt("ciphertext".into()))?;
    let nonce: [u8; 24] = nonce.try_into().map_err(|_| Error::Corrupt("nonce length".into()))?;
    let cipher = XChaCha20Poly1305::new_from_slice(&key[..]).map_err(|_| Error::Decrypt)?;
    let plain = cipher
        .decrypt(&XNonce::from(nonce), Payload { msg: &ciphertext, aad: expected_aad.as_bytes() })
        .map_err(|_| Error::Decrypt)?;
    Ok(Zeroizing::new(plain))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AAD: &str = "tok|proj|use_only";

    #[test]
    fn round_trip_and_fresh_nonces() {
        let k = Keys::new(1, [7u8; 32]);
        let a = seal(&k, AAD, b"postgres://u:p@h/db").unwrap();
        let b = seal(&k, AAD, b"postgres://u:p@h/db").unwrap();
        assert_ne!(a, b, "nonces are random, so equal plaintexts seal differently");
        assert_eq!(&open(&k, AAD, &a).unwrap()[..], b"postgres://u:p@h/db");
        assert!(!a.contains("postgres"));
    }

    #[test]
    fn envelope_names_its_version_and_algorithm() {
        let k = Keys::new(3, [7u8; 32]);
        let env: Envelope = serde_json::from_str(&seal(&k, AAD, b"x").unwrap()).unwrap();
        assert_eq!((env.format_version, env.aead.as_str(), env.key_version), (2, "XChaCha20-Poly1305", 3));
    }

    #[test]
    fn wrong_aad_wrong_key_and_tampering_all_fail() {
        let k = Keys::new(1, [7u8; 32]);
        let sealed = seal(&k, AAD, b"secret").unwrap();
        assert!(matches!(open(&k, "other|proj|use_only", &sealed), Err(Error::Decrypt)));
        assert!(matches!(open(&Keys::new(1, [8u8; 32]), AAD, &sealed), Err(Error::Decrypt)));
        let mut env: Envelope = serde_json::from_str(&sealed).unwrap();
        let mut ct = STANDARD.decode(&env.ciphertext).unwrap();
        ct[0] ^= 1;
        env.ciphertext = STANDARD.encode(ct);
        assert!(matches!(open(&k, AAD, &serde_json::to_string(&env).unwrap()), Err(Error::Decrypt)));
    }

    #[test]
    fn a_forged_aad_field_does_not_help() {
        let k = Keys::new(1, [7u8; 32]);
        let sealed = seal(&k, AAD, b"secret").unwrap();
        let mut env: Envelope = serde_json::from_str(&sealed).unwrap();
        env.aad = "other|proj|use_only".into();
        let moved = serde_json::to_string(&env).unwrap();
        assert!(matches!(open(&k, "other|proj|use_only", &moved), Err(Error::Decrypt)));
    }

    #[test]
    fn unknown_algorithms_and_formats_are_rejected_not_downgraded() {
        let k = Keys::new(1, [7u8; 32]);
        let mut env: Envelope = serde_json::from_str(&seal(&k, AAD, b"x").unwrap()).unwrap();
        env.aead = "ROT13".into();
        assert!(matches!(open(&k, AAD, &serde_json::to_string(&env).unwrap()), Err(Error::UnsupportedEnvelope(_))));
        env.aead = AEAD.into();
        env.format_version = 1;
        assert!(matches!(open(&k, AAD, &serde_json::to_string(&env).unwrap()), Err(Error::UnsupportedEnvelope(_))));
    }

    #[test]
    fn old_key_versions_still_open_after_rotation_and_missing_ones_say_so() {
        let v1 = Keys::new(1, [1u8; 32]);
        let sealed = seal(&v1, AAD, b"old").unwrap();
        let rotated = Keys::new(1, [1u8; 32]).rotated(2, [2u8; 32]);
        assert_eq!(&open(&rotated, AAD, &sealed).unwrap()[..], b"old");
        let new = seal(&rotated, AAD, b"new").unwrap();
        assert_eq!(serde_json::from_str::<Envelope>(&new).unwrap().key_version, 2);
        assert!(matches!(open(&Keys::new(2, [2u8; 32]), AAD, &sealed), Err(Error::MissingKey(1))));
    }
}
