//! The core of the Veilbridge daemon: one request in, one answer out, no sockets, so it
//! can be tested directly. [`Core`] owns the registry (the machine's secrets), the
//! detection engine and the vault (token + per-session alias). Its most important
//! operation is `sanitize`, which fails closed: never the raw text.

pub mod broker;
mod core;
mod display;
mod error;
mod keyfile;
pub mod pii;
pub mod policy;
mod sanitize;
mod sessions;

pub use core::Core;
pub use core::APPROVAL_KEY_FILE;
pub use core::APPROVALS_FILE;
pub use display::DISPLAY_POLICY_FILE;
pub use error::CoreError;
pub use keyfile::load_or_create_root_key;
pub use vb_detect::RulePolicy;
