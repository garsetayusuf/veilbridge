//! Secret detection engine (milestone M1).
//!
//! Three detectors feed one engine:
//!
//! 1. **Known values** ([`known`]): secrets the machine holds, matched in every
//!    encoding. The index stores only keyed hashes, never the secrets.
//! 2. **Patterns** ([`patterns`]): provider key formats, private key blocks, JWTs and
//!    connection-string passwords.
//! 3. **Entropy near a keyword** ([`patterns`]): unknown high-entropy values assigned
//!    to names like `token` or `password`.
//!
//! [`Engine`] merges them and resolves overlaps.
#![forbid(unsafe_code)]

pub mod engine;
pub mod known;
pub mod patterns;
pub mod pii;

pub use engine::{Detection, DetectionKind, Engine};
pub use pii::{PiiHit, PiiSet};
pub use known::{AddError, Encoding, KnownHit, KnownSecrets};
pub use patterns::{PatternSet, looks_like_placeholder, shannon_entropy};
