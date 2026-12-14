//! Canary secrets for the Veilbridge verification harness (spec section 13.1).
//!
//! A canary is a fake, unique, high-entropy secret planted in a scratch project.
//! The harness drives an agent, captures everything that leaves it, and searches
//! the captured bytes for each canary in every encoding listed in spec 8.3.

pub mod canary;
pub mod encode;
pub mod scan;
pub mod scratch;

pub use canary::{Canary, Placement};
pub use encode::{Encoding, Needle};
pub use scan::{Finding, Signatures};
pub use scratch::ScratchProject;
