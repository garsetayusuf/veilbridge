use std::path::PathBuf;

use thiserror::Error;

/// Errors never carry message contents, only sizes and codes.
#[derive(Debug, Error)]
pub enum IpcError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("message of {0} bytes is over the {max} byte limit", max = crate::MAX_MESSAGE)]
    TooLarge(usize),
    #[error("malformed message: {0}")]
    Malformed(String),
    #[error("timed out")]
    Timeout,
    #[error("connection closed")]
    Closed,
    /// Nothing is listening at the socket path.
    #[error("the daemon is not running (no socket at {0})")]
    DaemonNotRunning(PathBuf),
    #[error("a daemon is already running at {0}")]
    AlreadyRunning(PathBuf),
    #[error("connection from another user was refused")]
    PeerRejected,
    #[error("local IPC is not supported on this platform yet")]
    Unsupported,
}
