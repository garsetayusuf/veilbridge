//! The vault and token store. SQLite holds metadata and ciphertext; each original is
//! sealed in an envelope bound to its token ID, project and class, so a moved
//! ciphertext fails to open. Tokens are 128-bit random IDs found through a keyed HMAC
//! fingerprint (no offline-testable hash in the database). The model sees short
//! per-session aliases, resolvable only by the session that was given them.

mod envelope;
mod error;
mod keys;
mod types;
mod vault;

pub use envelope::{AEAD, Envelope, FORMAT_VERSION};
pub use error::Error;
pub use keys::Keys;
pub use types::{TokenId, ValueClass};
pub use vault::{LoadReport, PlaceholderRequest, Resolved, TOKEN_LIST_CAP, TokenMeta, Vault};
