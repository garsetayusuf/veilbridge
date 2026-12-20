//! Secret detection engine: [`known`] values in every encoding (keyed hashes
//! only, never the secrets), [`patterns`] for provider formats and unknown
//! high-entropy values, and optional personal data ([`pii`]). [`Engine`] merges
//! them and resolves overlaps.

pub mod engine;
pub mod known;
pub mod patterns;
pub mod pii;

pub use engine::{Detection, DetectionKind, Engine, RulePolicy};
pub use pii::{PiiHit, PiiSet};
pub use known::{AddError, Encoding, KnownHit, KnownSecrets};
pub use patterns::{PatternSet, looks_like_placeholder, shannon_entropy};
