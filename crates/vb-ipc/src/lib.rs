//! Local IPC between the Veilbridge CLI (and later its hooks) and the daemon.
//!
//! The transport is a Unix domain socket in a private directory. Messages are JSON
//! frames with a 4-byte big-endian length, capped at [`MAX_MESSAGE`], and every request
//! carries a correlation ID that the reply echoes. The daemon accepts connections only
//! from its own user, checked with the kernel's peer credentials, and every read and
//! write has a timeout, so a stalled client cannot hold the daemon.
//!
//! Windows named pipes are not implemented yet: on Windows `Client::connect` and `bind`
//! return an "unsupported" error.

mod error;
mod frame;
mod protocol;
mod transport;

pub use error::IpcError;
pub use frame::{MAX_MESSAGE, read_frame, write_frame};
pub use protocol::*;
pub use transport::{Client, ServeConfig, Server, bind, peer_uid};
