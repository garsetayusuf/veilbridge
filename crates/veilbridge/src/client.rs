//! The CLI's side of the daemon connection.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use vb_ipc::{Body, Client, IpcError, Outcome};

use crate::hook;
use crate::paths::socket_path;

pub(crate) fn call<T: for<'de> serde::Deserialize<'de>>(home: &Path, body: Body) -> Result<T> {
    let mut client = match Client::connect(&socket_path(home)) {
        Ok(c) => c,
        Err(IpcError::DaemonNotRunning(p)) => bail!("the daemon is not running (nothing is listening at {})", p.display()),
        Err(e) => return Err(e.into()),
    };
    match client.call(body)? {
        Outcome::Err { code, message } => bail!("{message} ({code})"),
        ok => ok.into_data().map_err(|(code, message)| anyhow::anyhow!("{message} ({code})")),
    }
}

/// Talks to the daemon for the hook. One connection, opened on first use.
pub(crate) struct IpcDaemon {
    pub(crate) socket: PathBuf,
    pub(crate) client: Option<Client>,
}

impl hook::Daemon for IpcDaemon {
    fn call(&mut self, body: Body) -> Result<Outcome, String> {
        let retry = !matches!(body, Body::Exec { .. } | Body::ExecApproved { .. });
        for attempt in 0..2 {
            if self.client.is_none() {
                self.client = Some(Client::connect(&self.socket).map_err(|e| match e {
                    IpcError::DaemonNotRunning(_) => "the daemon is not running".to_string(),
                    other => other.to_string(),
                })?);
            }
            let client = self.client.as_mut().expect("just connected");
            // Broker commands and scrubs can take time; everything else answers in milliseconds.
            let _ = client.set_timeouts(if matches!(body, Body::Exec { .. } | Body::ExecApproved { .. } | Body::Scrub { .. }) { std::time::Duration::from_secs(600) } else { std::time::Duration::from_secs(2) });
            match client.call(body.clone()) {
                Ok(outcome) => return Ok(outcome),
                Err(_) if attempt == 0 && retry => {
                    // The daemon closes a connection that has been idle for a few seconds, so a
                    // cached one (MCP server, launcher at agent exit) can be stale: reconnect once.
                    self.client = None;
                }
                Err(e) => {
                    self.client = None;
                    return Err(e.to_string());
                }
            }
        }
        unreachable!("the loop returns on every path")
    }
}

/// The request id the daemon puts in an `approval_required` error message.
pub(crate) fn approval_request_id(message: &str) -> Option<u64> {
    message.split("approval_id=").nth(1).and_then(|s| s.split_whitespace().next()).and_then(|s| s.parse().ok())
}

/// Whether the daemon answers on this home's socket.
pub(crate) fn daemon_answers(home: &Path) -> bool {
    Client::connect(&socket_path(home)).ok().and_then(|mut c| c.call(Body::Status).ok()).is_some()
}
