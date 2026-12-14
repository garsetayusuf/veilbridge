//! Key hierarchy (spec 11.2): a root key per version, from which a data key and a
//! separate fingerprint key are derived with HKDF-SHA-256. Rotation is by version: a
//! new root key becomes current, and older ones stay available to open old envelopes.
//!
//! Where the root key comes from, the OS keychain in production, is outside this
//! crate: the caller hands it over, so nothing here depends on one operating system.

use std::collections::BTreeMap;
use std::fmt;

use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

pub struct Keys {
    current: u32,
    roots: BTreeMap<u32, Zeroizing<[u8; 32]>>,
}

impl Keys {
    /// A key set whose current (and only) root key is `root`, at `version`.
    pub fn new(version: u32, root: [u8; 32]) -> Keys {
        Keys { current: version, roots: BTreeMap::from([(version, Zeroizing::new(root))]) }
    }

    /// A fresh random root key at version 1. For tests and first-run setup.
    pub fn generate() -> Keys {
        let mut root = [0u8; 32];
        getrandom::fill(&mut root).expect("OS random source unavailable");
        Keys::new(1, root)
    }

    /// Keep an older root key so envelopes sealed under it still open.
    pub fn with_previous(mut self, version: u32, root: [u8; 32]) -> Keys {
        self.roots.insert(version, Zeroizing::new(root));
        self
    }

    /// Make a newer root key current. Earlier ones are kept for opening.
    pub fn rotated(mut self, version: u32, root: [u8; 32]) -> Keys {
        assert!(version > self.current, "a rotated key must have a higher version");
        self.roots.insert(version, Zeroizing::new(root));
        self.current = version;
        self
    }

    pub fn current_version(&self) -> u32 {
        self.current
    }

    /// The AEAD key for `version`, or `None` if this key set does not hold that version.
    pub(crate) fn data_key(&self, version: u32) -> Option<Zeroizing<[u8; 32]>> {
        self.roots.get(&version).map(|r| derive(r, format!("veilbridge/data/v{version}")))
    }

    /// The fingerprint key of the current version. It never leaves this process.
    pub(crate) fn fingerprint_key(&self) -> Zeroizing<[u8; 32]> {
        let root = &self.roots[&self.current];
        derive(root, format!("veilbridge/fingerprint/v{}", self.current))
    }

    /// The version the fingerprint key belongs to.
    pub(crate) fn fingerprint_version(&self) -> u32 {
        self.current
    }
}

fn derive(root: &[u8; 32], info: String) -> Zeroizing<[u8; 32]> {
    let mut out = Zeroizing::new([0u8; 32]);
    Hkdf::<Sha256>::new(None, root).expand(info.as_bytes(), &mut out[..]).expect("32 bytes is a valid HKDF output length");
    out
}

impl fmt::Debug for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Keys {{ current: {}, versions: {:?} }}", self.current, self.roots.keys().collect::<Vec<_>>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_and_fingerprint_keys_are_separate_and_versioned() {
        let k = Keys::new(1, [5u8; 32]);
        let data = k.data_key(1).unwrap();
        assert_ne!(&data[..], &k.fingerprint_key()[..]);
        let k2 = Keys::new(2, [5u8; 32]);
        assert_ne!(&data[..], &k2.data_key(2).unwrap()[..], "the version is part of the derivation");
        assert!(k.data_key(9).is_none());
    }

    #[test]
    fn rotation_keeps_old_versions_for_opening() {
        let k = Keys::new(1, [1u8; 32]).rotated(2, [2u8; 32]);
        assert_eq!(k.current_version(), 2);
        assert!(k.data_key(1).is_some() && k.data_key(2).is_some());
    }

    #[test]
    fn debug_shows_versions_not_keys() {
        let s = format!("{:?}", Keys::new(3, [0xAB; 32]));
        assert!(s.contains("current: 3") && !s.contains("171") && !s.to_lowercase().contains("ab, ab"));
    }
}
