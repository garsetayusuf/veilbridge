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
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_veilbridge"));
    cmd.arg("--home").arg(home).args(["serve", "egress", "--port", "0"]);
    for a in allow {
        cmd.arg("--allow").arg(a);
    }
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let port: u16 = line.rsplit(':').next().unwrap().trim().parse().unwrap();
    (child, port)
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
