//! Local IPC between the Veilbridge CLI/hooks and the daemon: a Unix socket in a private
//! directory, JSON frames with a 4-byte length prefix capped at [`MAX_MESSAGE`], a
//! correlation ID on every request, kernel peer-credential checks (same user only) and
//! timeouts on every read and write. Windows named pipes are not implemented yet.

mod error;
mod frame;
mod protocol;
mod transport;

pub use error::IpcError;
pub use frame::{MAX_MESSAGE, read_frame, write_frame};
pub use protocol::*;
pub use transport::{Client, ServeConfig, Server, bind, peer_uid};
