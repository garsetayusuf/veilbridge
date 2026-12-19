//! M0 canary harness (roadmap milestone M0).
//!
//! Runs an agent, unprotected, through one scripted task per leak path, and
//! records which canaries reached the provider or any other host. The result is
//! the baseline that later milestones are measured against.

pub mod capture;
pub mod config;
pub mod egress;
pub mod gate;
pub mod mcp;
pub mod protect;
pub mod report;
pub mod run;
