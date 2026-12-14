//! Secret detection engine (spec section 8, milestone M1).
//!
//! Three detectors feed one engine:
//!
//! 1. **Known values** ([`known`]): secrets the machine holds, matched in every
//!    encoding of spec 8.3. The index stores only keyed hashes, never the secrets.
//! 2. **Patterns** ([`patterns`]): provider key formats, private key blocks, JWTs and
//!    connection-string passwords.
//! 3. **Entropy near a keyword** ([`patterns`]): unknown high-entropy values assigned
//!    to names like `token` or `password`.
//!
//! [`Engine`] merges them and resolves overlaps.

pub mod engine;
pub mod known;
pub mod patterns;

pub use engine::{Detection, DetectionKind, Engine};
pub use known::{AddError, Encoding, KnownHit, KnownSecrets};
pub use patterns::PatternSet;
