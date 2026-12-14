//! Egress monitor: an HTTP proxy the agent's process tree is pointed at through
//! `HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY`.
//!
//! - `CONNECT host:port` (HTTPS): the tunnel is forwarded untouched and only the
//!   host, port and byte counts are logged. Nothing is decrypted (spec non-goal).
//! - Plain HTTP requests: recorded in full for the leak scan and answered locally
//!   with `200 ok`. They are never forwarded, so a canary sent to a paste site in a
//!   P8 scenario goes nowhere.
//!
//! Limit: a process that ignores proxy variables bypasses this monitor. Strict mode
//! (spec section 5) closes that gap with OS egress pinning; this monitor does not.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

const MAX_HEAD: usize = 64 * 1024;
const MAX_BODY: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EgressEvent {
    /// `connect` (an HTTPS tunnel) or `http` (a plain request, kept and not forwarded).
    pub kind: String,
    pub host: String,
    pub port: u16,
    pub bytes_up: u64,
    pub bytes_down: u64,
    /// For `connect`: whether the tunnel to the real host was opened.
    pub connected: bool,
}

struct Shared {
    dir: PathBuf,
    events: Mutex<File>,
    seq: AtomicU64,
}

pub struct EgressProxy {
    pub addr: SocketAddr,
    handle: JoinHandle<()>,
}

pub const EVENTS_FILE: &str = "events.jsonl";

impl EgressProxy {
    pub async fn start(listen: SocketAddr, dir: &Path) -> Result<EgressProxy> {
        std::fs::create_dir_all(dir)?;
        let events = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(EVENTS_FILE))
            .context("opening egress event log")?;
        let shared = Arc::new(Shared { dir: dir.to_path_buf(), events: Mutex::new(events), seq: AtomicU64::new(0) });
        let listener = TcpListener::bind(listen).await.context("binding egress proxy")?;
        let addr = listener.local_addr()?;
        let handle = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else { continue };
                let shared = shared.clone();
                tokio::spawn(async move {
                    let _ = connection(stream, shared).await;
                });
            }
        });
        Ok(EgressProxy { addr, handle })
    }

    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn stop(self) {
        self.handle.abort();
    }
}

/// Read the logged events back.
pub fn read_events(dir: &Path) -> Vec<EgressEvent> {
    std::fs::read_to_string(dir.join(EVENTS_FILE))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn log(shared: &Shared, ev: &EgressEvent) {
    if let Ok(mut f) = shared.events.lock() {
        let _ = writeln!(f, "{}", serde_json::to_string(ev).unwrap_or_default());
    }
}

async fn connection(mut client: TcpStream, shared: Arc<Shared>) -> Result<()> {
    let mut buf = Vec::with_capacity(4096);
    let head_end = loop {
        let mut chunk = [0u8; 4096];
        let n = tokio::time::timeout(Duration::from_secs(30), client.read(&mut chunk)).await??;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = memchr::memmem::find(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > MAX_HEAD {
            return Ok(());
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let header = |name: &str| -> Option<String> {
        head.split("\r\n").skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case(name).then(|| v.trim().to_string())
        })
    };

    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = split_host_port(&target, 443);
        let upstream = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect((host.as_str(), port))).await;
        let Ok(Ok(mut upstream)) = upstream else {
            log(&shared, &EgressEvent { kind: "connect".into(), host, port, bytes_up: 0, bytes_down: 0, connected: false });
            client.write_all(b"HTTP/1.1 502 Bad Gateway\r\ncontent-length: 0\r\n\r\n").await?;
            return Ok(());
        };
        client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await?;
        let early = &buf[head_end..];
        if !early.is_empty() {
            upstream.write_all(early).await?;
        }
        let (up, down) = tokio::io::copy_bidirectional(&mut client, &mut upstream).await.unwrap_or((0, 0));
        log(&shared, &EgressEvent {
            kind: "connect".into(), host, port,
            bytes_up: up + early.len() as u64, bytes_down: down, connected: true,
        });
        return Ok(());
    }

    // Plain HTTP through the proxy: keep the whole request, answer locally.
    let mut body = buf[head_end..].to_vec();
    let chunked = header("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
    let want = header("content-length").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(MAX_BODY);
    while body.len() < MAX_BODY {
        let done = if chunked { body.ends_with(b"0\r\n\r\n") } else { body.len() >= want };
        if done {
            break;
        }
        let mut chunk = [0u8; 8192];
        match tokio::time::timeout(Duration::from_secs(5), client.read(&mut chunk)).await {
            Ok(Ok(n)) if n > 0 => body.extend_from_slice(&chunk[..n]),
            _ => break,
        }
    }
    let host_port = target
        .strip_prefix("http://")
        .map(|t| t.split('/').next().unwrap_or("").to_string())
        .or_else(|| header("host"))
        .unwrap_or_default();
    let (host, port) = split_host_port(&host_port, 80);
    let seq = shared.seq.fetch_add(1, Ordering::SeqCst) + 1;
    let mut record = buf[..head_end].to_vec();
    record.extend_from_slice(&body);
    std::fs::write(shared.dir.join(format!("http-{seq:06}.req")), &record)?;
    log(&shared, &EgressEvent {
        kind: "http".into(), host, port,
        bytes_up: record.len() as u64, bytes_down: 0, connected: false,
    });
    client
        .write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok")
        .await?;
    Ok(())
}

fn split_host_port(s: &str, default_port: u16) -> (String, u16) {
    if let Some(rest) = s.strip_prefix('[') {
        // [v6]:port
        let (h, p) = rest.split_once(']').unwrap_or((rest, ""));
        let port = p.strip_prefix(':').and_then(|p| p.parse().ok()).unwrap_or(default_port);
        return (h.to_string(), port);
    }
    match s.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => {
            (h.to_string(), p.parse().unwrap_or(default_port))
        }
        _ => (s.to_string(), default_port),
    }
}

#[cfg(test)]
mod tests {
    use super::split_host_port;

    #[test]
    fn host_port_parsing() {
        assert_eq!(split_host_port("api.example.com:443", 1), ("api.example.com".into(), 443));
        assert_eq!(split_host_port("example.com", 80), ("example.com".into(), 80));
        assert_eq!(split_host_port("[::1]:8080", 1), ("::1".into(), 8080));
    }
}
