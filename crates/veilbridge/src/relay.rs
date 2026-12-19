//! Tiny byte relays that bridge a sealed network namespace to the host.
//!
//! - `run_bridge`: inside the namespace, listens on `127.0.0.1:<port>` and forwards
//!   each connection to a Unix socket owned by the host-side gateway or egress proxy.
//! - `run_forward`: in the host namespace, listens on a Unix socket and forwards each
//!   connection to a host loopback TCP port (the `--net-allow PORT` escape hatch).
//!
//! Both print a `ready` line on stdout after binding so the caller can wait before
//! starting the agent. On Linux they ask the kernel for SIGTERM when their parent
//! exits, so they do not outlive the launcher or agent. They carry bytes only and
//! make no policy decisions.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use anyhow::{Context, Result, bail};

fn die_with_parent() {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: prctl(PR_SET_PDEATHSIG) only sets a per-process signal number.
        #[allow(unsafe_code)]
        unsafe {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
        }
    }
}

fn ready() -> Result<()> {
    let mut out = std::io::stdout().lock();
    out.write_all(b"ready\n")?;
    out.flush()?;
    Ok(())
}

/// Copy bytes both ways between a TCP stream and a Unix stream, closing each write
/// side when the other ends.
fn duplex(tcp: TcpStream, unix: UnixStream) {
    let Ok(mut tcp_r) = tcp.try_clone() else { return };
    let Ok(mut unix_r) = unix.try_clone() else { return };
    let mut tcp_w = tcp;
    let mut unix_w = unix;
    let up = std::thread::spawn(move || {
        let _ = std::io::copy(&mut tcp_r, &mut unix_w);
        let _ = unix_w.shutdown(Shutdown::Write);
    });
    let _ = std::io::copy(&mut unix_r, &mut tcp_w);
    let _ = tcp_w.shutdown(Shutdown::Write);
    let _ = up.join();
}

/// Inside the network namespace: listen on loopback `port`, forward to the host's
/// Unix socket at `unix`.
pub fn run_bridge(port: u16, unix: PathBuf) -> Result<()> {
    die_with_parent();
    let listener = TcpListener::bind(("127.0.0.1", port)).with_context(|| format!("binding the relay on 127.0.0.1:{port}"))?;
    ready()?;
    for stream in listener.incoming() {
        let Ok(tcp) = stream else { continue };
        let path = unix.clone();
        std::thread::spawn(move || {
            match UnixStream::connect(&path) {
                Ok(unix) => duplex(tcp, unix),
                Err(_) => {
                    // The host-side gateway/egress is gone: close, never fall through.
                    drop(tcp);
                }
            }
        });
    }
    Ok(())
}

/// In the host namespace: listen on a private Unix socket and forward to a host
/// loopback TCP port (`--net-allow`).
pub fn run_forward(unix: PathBuf, target: String) -> Result<()> {
    die_with_parent();
    let _ = std::fs::remove_file(&unix);
    let listener = UnixListener::bind(&unix).with_context(|| format!("binding {}", unix.display()))?;
    std::fs::set_permissions(&unix, std::fs::Permissions::from_mode(0o600))?;
    ready()?;
    for stream in listener.incoming() {
        let Ok(unix_stream) = stream else { continue };
        let target = target.clone();
        std::thread::spawn(move || {
            match TcpStream::connect(&target) {
                Ok(tcp) => duplex(tcp, unix_stream),
                Err(_) => {
                    drop(unix_stream);
                }
            }
        });
    }
    Ok(())
}

/// Start a hidden `relay`/`forward` child process and wait for its `ready` line.
fn spawn_ready(exe: &Path, home: &Path, command: &str, args: &[String]) -> Result<Child> {
    let mut cmd = Command::new(exe);
    cmd.arg("--home").arg(home).arg(command);
    for a in args {
        cmd.arg(a);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::inherit());
    let mut child = cmd.spawn().with_context(|| format!("starting the {command} helper"))?;
    let mut line = String::new();
    let read = child.stdout.take().map(BufReader::new).map(|mut r| r.read_line(&mut line));
    let ok = matches!(read, Some(Ok(n)) if n > 0 && line.trim() == "ready");
    if !ok {
        let _ = child.kill();
        let _ = child.wait();
        bail!("the {command} helper did not become ready");
    }
    Ok(child)
}

/// Spawn a `relay` (TCP loopback inside the namespace -> host Unix socket).
pub fn spawn_bridge(exe: &Path, home: &Path, port: u16, unix: &Path) -> Result<Child> {
    spawn_ready(exe, home, "relay", &["--port".into(), port.to_string(), "--unix".into(), unix.display().to_string()])
}

/// Spawn a `forward` (host Unix socket -> host loopback TCP port).
pub fn spawn_forward(exe: &Path, home: &Path, unix: &Path, target: &str) -> Result<Child> {
    spawn_ready(exe, home, "forward", &["--unix".into(), unix.display().to_string(), "--target".into(), target.to_string()])
}
