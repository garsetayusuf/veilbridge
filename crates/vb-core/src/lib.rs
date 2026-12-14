//! The core of the Veilbridge daemon: everything the daemon does with a request, with no
//! sockets in sight, so it can be tested directly.
//!
//! [`Core`] owns the three pieces built so far. The registry holds the secrets the machine
//! has, the detection engine finds them (and unknown ones) in text, and the vault gives
//! each a token and a per-session alias. [`Core::handle`] answers one request, and its most
//! important operation is `sanitize`: replace every secret in a text with its placeholder,
//! and fail closed, never returning the raw text, if anything goes wrong.
#![forbid(unsafe_code)]

mod core;
mod error;
mod keyfile;
mod sanitize;

pub use core::Core;
pub use error::CoreError;
pub use keyfile::load_or_create_root_key;
