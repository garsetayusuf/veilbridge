//! The vault and token store.
//!
//! SQLite holds metadata and ciphertext. Every original is sealed in a versioned
//! envelope whose associated data binds the token ID, project and value class, so a
//! ciphertext moved to another row fails to open. Tokens are 128-bit random IDs; the
//! same scoped identity always gets the same token, found through a keyed HMAC
//! fingerprint so the database never holds a hash an attacker could test guesses
//! against without the key. The model sees short per-session aliases, and an alias
//! resolves only for the session that was given it.
#![forbid(unsafe_code)]

mod envelope;
mod error;
mod keys;
mod types;
mod vault;

pub use envelope::{AEAD, Envelope, FORMAT_VERSION};
pub use error::Error;
pub use keys::Keys;
pub use types::{TokenId, ValueClass};
pub use vault::{LoadReport, Resolved, Vault};
