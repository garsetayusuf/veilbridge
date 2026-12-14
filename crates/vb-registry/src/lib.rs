//! The Secret Discovery Registry: finds the secrets a machine already
//! holds, decides which values really are secrets, remembers where each came from,
//! and hands them to the detection engine and the vault.
//!
//! The registry reads only the sources it is given. [`discover::candidates`] lists
//! files that could be sources, but listing is not reading: the caller, on behalf of
//! the user, decides which to pass to [`Registry::scan_source`].
#![forbid(unsafe_code)]

pub mod classify;
pub mod discover;
pub mod formats;
mod registry;

pub use classify::{Classification, Classifier, Overrides, Reason, Verdict};
pub use discover::{Source, SourceKind, candidates};
pub use registry::{Error, IndexReport, Item, Provenance, Registry, ScanReport, Unindexable};
