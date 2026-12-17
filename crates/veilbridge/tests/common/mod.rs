//! Helpers shared by the integration tests: the real `veilbridge` binary, a real daemon, and the
//! planted values the tests look for. Each test file includes this with `mod common;`.

#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

pub const BIN: &str = env!("CARGO_BIN_EXE_veilbridge");
pub const KEY: &str = "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP";
pub const GH: &str = "ghp_aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6";

/// A daemon running in the background, stopped when this is dropped.
pub struct Daemon {
    child: Child,
}

impl Daemon {
    pub fn start(home: &Path) -> Daemon {
        let child = Command::new(BIN).arg("--home").arg(home).args(["serve", "daemon"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !home.join("daemon.sock").exists() {
            assert!(Instant::now() < deadline, "the daemon did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
        Daemon { child }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Run `veilbridge --home HOME ARGS` with `stdin`, and wait for it.
pub fn run(home: &Path, args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(BIN).arg("--home").arg(home).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    // A command that exits without reading its input closes the pipe; that is not an error here.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    child.wait_with_output().unwrap()
}

/// A `veilbridge --home HOME` command to add arguments to.
pub fn vb(home: &Path) -> Command {
    let mut c = Command::new(BIN);
    c.arg("--home").arg(home);
    c
}

/// A fresh home, a running daemon, and one registered secret (`OPENAI_API_KEY`).
pub fn setup() -> (tempfile::TempDir, PathBuf, Daemon) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let daemon = Daemon::start(&home);
    assert!(run(&home, &["secret", "add", "OPENAI_API_KEY"], KEY).status.success());
    (dir, home, daemon)
}

/// Standard output and error of a finished command, joined.
pub fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}
