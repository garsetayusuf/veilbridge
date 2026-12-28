//! Egress proxy: allowlisted hosts pass, secrets in plain HTTP bodies and
//! non-allowlisted hosts are blocked.

#![cfg(unix)]

mod common;

use common::{KEY, setup};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// Stub upstream: records the first request it receives, replies canned JSON.
fn stub() -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 16384];
            loop {
                match s.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        let text = String::from_utf8_lossy(&buf);
                        if let Some(pos) = text.find("\r\n\r\n") {
                            let len: usize = text[..pos].lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0))).unwrap_or(0);
                            if buf.len() >= pos + 4 + len {
                                break;
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            let _ = tx.send(String::from_utf8_lossy(&buf).to_string());
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 11\r\n\r\n{\"ok\":true}");
        }
    });
    (port, rx)
}

/// Raw echo stub for CONNECT tunnels: replies PONG to any bytes.
fn echo_stub() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let mut buf = [0u8; 1024];
            if let Ok(n) = s.read(&mut buf) {
                let _ = s.write_all(&buf[..n]);
            }
        }
    });
    port
}

fn start_egress(home: &std::path::Path, allow: &[&str]) -> (Child, u16) {
    start_egress_env(home, allow, &[])
}

fn start_egress_env(home: &std::path::Path, allow: &[&str], envs: &[(&str, &str)]) -> (Child, u16) {
    // The proxy's allowlist is the policy's now; --allow is gone.
    if !allow.is_empty() {
        let list = allow.iter().map(|a| format!("{a:?}")).collect::<Vec<_>>().join(", ");
        std::fs::write(home.join("policy.toml"), format!("egress_allow = [{list}]\n")).unwrap();
    }
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_veilbridge"));
    cmd.arg("--home").arg(home).args(["serve", "egress", "--port", "0"]);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let port: u16 = line.rsplit(':').next().unwrap().trim().parse().unwrap();
    (child, port)
}

/// A fake upstream HTTP proxy: answers one CONNECT with 200 then echoes one chunk, or
/// answers one plain request with "ok". Returns its port and the request line it saw.
fn fake_upstream_proxy() -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                match s.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                }
            }
            let text = String::from_utf8_lossy(&buf).to_string();
            let line = text.lines().next().unwrap_or("").to_string();
            let _ = tx.send(line);
            if text.starts_with("CONNECT ") {
                let _ = s.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n");
                let mut ping = [0u8; 4];
                if s.read_exact(&mut ping).is_ok() {
                    let _ = s.write_all(&ping);
                }
            } else {
                // Drain the body advertised by content-length before replying.
                let len: usize = text.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0))).unwrap_or(0);
                let head_end = buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4).unwrap_or(buf.len());
                while buf.len() < head_end + len {
                    match s.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok");
            }
        }
    });
    (port, rx)
}

fn request(port: u16, raw: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(raw.as_bytes()).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let mut out = Vec::new();
    let mut c = [0u8; 8192];
    loop {
        match s.read(&mut c) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&c[..n]),
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

#[test]
fn plain_http_to_an_allowed_host_is_forwarded() {
    let (up_port, rx) = stub();
    let (_dir, home, _daemon) = setup();
    let (mut px, port) = start_egress(&home, &["127.0.0.1"]);
    let body = "hello world this is clean";
    let resp = request(port, &format!("POST http://127.0.0.1:{up_port}/x HTTP/1.1\r\nhost: 127.0.0.1\r\ncontent-length: {}\r\n\r\n{body}", body.len()));
    let _ = px.kill();
    assert!(resp.contains("\"ok\":true}"), "{resp}");
    let seen = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(seen.contains("POST /x") && seen.contains(body), "{seen}");
}

#[test]
fn plain_http_with_a_secret_is_blocked_before_forwarding() {
    let (up_port, rx) = stub();
    let (_dir, home, _daemon) = setup();
    let (mut px, port) = start_egress(&home, &["127.0.0.1"]);
    let body = format!("token {KEY}");
    let resp = request(port, &format!("POST http://127.0.0.1:{up_port}/upload HTTP/1.1\r\nhost: 127.0.0.1\r\ncontent-length: {}\r\n\r\n{body}", body.len()));
    let _ = px.kill();
    assert!(resp.contains("403"), "{resp}");
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "the secret reached the upstream");
}

#[test]
fn non_allowlisted_hosts_are_denied() {
    let (_dir, home, _daemon) = setup();
    let (mut px, port) = start_egress(&home, &["127.0.0.1"]);
    let resp = request(port, "POST http://paste.example/upload HTTP/1.1\r\nhost: paste.example\r\ncontent-length: 5\r\n\r\nhello");
    let tunnel = request(port, "CONNECT paste.example:443 HTTP/1.1\r\nhost: paste.example:443\r\n\r\n");
    let _ = px.kill();
    assert!(resp.contains("403"), "{resp}");
    assert!(tunnel.contains("403"), "{tunnel}");
}

#[test]
fn policy_egress_allow_allows_a_host_and_refuses_another() {
    let (up_port, rx) = stub();
    let (_dir, home, _daemon) = setup();
    std::fs::write(home.join("policy.toml"), "egress_allow = [\"127.0.0.1\"]\n").unwrap();
    let (mut px, port) = start_egress(&home, &[]);
    let allowed = request(port, &format!("POST http://127.0.0.1:{up_port}/x HTTP/1.1\r\nhost: 127.0.0.1\r\ncontent-length: 5\r\n\r\nhello"));
    let denied = request(port, "POST http://paste.example/upload HTTP/1.1\r\nhost: paste.example\r\ncontent-length: 5\r\n\r\nhello");
    let _ = px.kill();
    assert!(allowed.contains("\"ok\":true}"), "{allowed}");
    assert!(denied.contains("403"), "{denied}");
    assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap().contains("POST /x"));
}

#[test]
fn an_invalid_policy_makes_serve_egress_exit_non_zero() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("policy.toml"), "egress_allow = [\"https://github.com\"]\n").unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_veilbridge")).arg("--home").arg(&home).args(["serve", "egress", "--port", "0"]).output().unwrap();
    assert!(!o.status.success(), "the egress proxy started anyway");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("policy.toml") && err.contains("egress_allow"), "{err}");
}

#[test]
fn connect_tunnels_to_allowed_hosts() {
    let up_port = echo_stub();
    let (_dir, home, _daemon) = setup();
    let (mut px, port) = start_egress(&home, &["127.0.0.1"]);
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(format!("CONNECT 127.0.0.1:{up_port} HTTP/1.1\r\nhost: 127.0.0.1:{up_port}\r\n\r\n").as_bytes()).unwrap();
    let mut head = [0u8; 256];
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let n = s.read(&mut head).unwrap();
    assert!(String::from_utf8_lossy(&head[..n]).contains("200"), "tunnel not established");
    s.write_all(b"PING").unwrap();
    let mut echoed = [0u8; 4];
    s.read_exact(&mut echoed).unwrap();
    let _ = px.kill();
    assert_eq!(&echoed, b"PING");
}

#[test]
fn a_connect_tunnel_chains_through_an_upstream_http_proxy() {
    let (proxy_port, seen) = fake_upstream_proxy();
    let (_dir, home, _daemon) = setup();
    let proxy = format!("http://127.0.0.1:{proxy_port}");
    let (mut px, port) = start_egress_env(&home, &["example.test"], &[("HTTPS_PROXY", &proxy), ("HTTP_PROXY", &proxy)]);
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    s.write_all(b"CONNECT example.test:443 HTTP/1.1\r\nhost: example.test:443\r\n\r\n").unwrap();
    let mut head = [0u8; 256];
    let n = s.read(&mut head).unwrap();
    assert!(String::from_utf8_lossy(&head[..n]).contains("200"), "tunnel not established");
    s.write_all(b"PING").unwrap();
    let mut echoed = [0u8; 4];
    s.read_exact(&mut echoed).unwrap();
    let _ = px.kill();
    assert_eq!(&echoed, b"PING");
    let line = seen.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(line, "CONNECT example.test:443 HTTP/1.1");
}

/// A fake upstream HTTP proxy that records every byte the egress proxy sends until it
/// closes its write side, then answers "ok".
fn recording_upstream_proxy() -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            s.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                match s.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            }
            let _ = tx.send(String::from_utf8_lossy(&buf).to_string());
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok");
        }
    });
    (port, rx)
}

#[test]
fn upstream_plain_http_sends_one_request_with_a_rebuilt_host() {
    let (proxy_port, seen) = recording_upstream_proxy();
    let (_dir, home, _daemon) = setup();
    let proxy = format!("http://127.0.0.1:{proxy_port}");
    let (mut px, port) = start_egress_env(&home, &["example.test"], &[("HTTP_PROXY", &proxy), ("HTTPS_PROXY", &proxy)]);
    let raw = "POST http://example.test/x HTTP/1.1\r\nhost: attacker.test\r\ncontent-length: 5\r\nconnection: keep-alive\r\n\r\nhelloGET http://attacker.test/leak HTTP/1.1\r\nhost: attacker.test\r\n\r\n";
    let resp = request(port, raw);
    let _ = px.kill();
    assert!(resp.contains("ok"), "{resp}");
    let got = seen.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(got.starts_with("POST http://example.test/x HTTP/1.1\r\n"), "{got}");
    let lower = got.to_ascii_lowercase();
    assert!(lower.contains("host: example.test\r\n"), "{got}");
    assert!(lower.contains("connection: close\r\n"), "{got}");
    assert!(!got.contains("attacker.test"), "the raw Host or a second request reached the upstream: {got}");
    assert_eq!(lower.matches("http://").count(), 1, "more than one request reached the upstream: {got}");
}

#[test]
fn plain_http_rejects_credentials_in_the_target() {
    let (_dir, home, _daemon) = setup();
    let (mut px, port) = start_egress(&home, &["example.test"]);
    let resp = request(port, "GET http://evil.test@example.test/x HTTP/1.1\r\nhost: example.test\r\n\r\n");
    let _ = px.kill();
    assert!(resp.contains("403"), "{resp}");
}

#[test]
fn plain_http_chains_through_an_upstream_http_proxy_in_absolute_form() {
    let (proxy_port, seen) = fake_upstream_proxy();
    let (_dir, home, _daemon) = setup();
    let proxy = format!("http://127.0.0.1:{proxy_port}");
    let (mut px, port) = start_egress_env(&home, &["example.test"], &[("HTTP_PROXY", &proxy), ("HTTPS_PROXY", &proxy)]);
    let resp = request(port, "POST http://example.test/x HTTP/1.1\r\nhost: example.test\r\ncontent-length: 5\r\n\r\nhello");
    let _ = px.kill();
    assert!(resp.contains("ok"), "{resp}");
    let line = seen.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(line, "POST http://example.test/x HTTP/1.1");
}

#[test]
fn loopback_targets_skip_the_upstream_proxy() {
    let (up_port, rx) = stub();
    let (_dir, home, _daemon) = setup();
    // A dead upstream proxy must not be used for a loopback target.
    let (mut px, port) = start_egress_env(&home, &["127.0.0.1"], &[("HTTP_PROXY", "http://127.0.0.1:1"), ("HTTPS_PROXY", "http://127.0.0.1:1")]);
    let resp = request(port, &format!("GET http://127.0.0.1:{up_port}/x HTTP/1.1\r\nhost: 127.0.0.1\r\n\r\n"));
    let _ = px.kill();
    assert!(resp.contains("\"ok\":true}"), "{resp}");
    assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap().contains("GET /x"));
}
