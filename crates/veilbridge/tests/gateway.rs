//! Gateway passthrough and sanitize pipeline, against a real daemon and a stub upstream.

#![cfg(unix)]

mod common;

use common::KEY;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

fn stub_upstream() -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            // Read headers, then exactly content-length body bytes.
            loop {
                let n = s.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf);
                if let Some(pos) = text.find("\r\n\r\n") {
                    let len: usize = text[..pos]
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0)))
                        .unwrap_or(0);
                    if buf.len() >= pos + 4 + len {
                        break;
                    }
                }
            }
            let _ = tx.send(String::from_utf8_lossy(&buf).to_string());
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 11\r\n\r\n{\"ok\":true}");
        }
    });
    (port, rx)
}

fn start_gateway(upstream_port: u16, home: &std::path::Path) -> (Child, u16) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_veilbridge"))
        .args([
            "--home",
            &home.display().to_string(),
            "serve",
            "gateway",
            "--port",
            "0",
            "--upstream-anthropic",
            &format!("http://127.0.0.1:{upstream_port}"),
            "--upstream-openai",
            &format!("http://127.0.0.1:{upstream_port}"),
            "--upstream-google",
            &format!("http://127.0.0.1:{upstream_port}"),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let port: u16 = line.rsplit(':').next().unwrap().trim().parse().unwrap();
    (child, port)
}

fn start_gateway_with(
    upstreams: [&str; 3],
    home: &std::path::Path,
    envs: &[(&str, &str)],
) -> (Child, u16) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_veilbridge"));
    cmd.args(["--home", &home.display().to_string(), "serve", "gateway", "--port", "0"]);
    for (flag, url) in ["--upstream-anthropic", "--upstream-openai", "--upstream-google"].iter().zip(upstreams) {
        cmd.arg(flag).arg(url);
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let port: u16 = line.rsplit(':').next().unwrap().trim().parse().unwrap();
    (child, port)
}

/// A fake HTTP proxy: records the request line and replies with a canned JSON body.
fn fake_http_proxy() -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let n = s.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf);
                if let Some(pos) = text.find("\r\n\r\n") {
                    let len: usize = text[..pos]
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0)))
                        .unwrap_or(0);
                    if buf.len() >= pos + 4 + len {
                        break;
                    }
                }
            }
            let text = String::from_utf8_lossy(&buf).to_string();
            let _ = tx.send(text);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 11\r\n\r\n{\"ok\":true}");
        }
    });
    (port, rx)
}

fn read_response(s: &mut TcpStream) -> String {
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match s.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn raw(port: u16, request: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(request.as_bytes()).unwrap();
    read_response(&mut s)
}

fn post(port: u16, path: &str, body: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(format!("POST {path} HTTP/1.1\r\nhost: x\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}", body.len()).as_bytes()).unwrap();
    read_response(&mut s)
}

fn post_bytes(port: u16, path: &str, headers: &str, body: &[u8]) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(format!("POST {path} HTTP/1.1\r\nhost: x\r\ncontent-type: application/json\r\n{headers}content-length: {}\r\n\r\n", body.len()).as_bytes()).unwrap();
    s.write_all(body).unwrap();
    read_response(&mut s)
}

fn gzip(text: &str) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(text.as_bytes()).unwrap();
    e.finish().unwrap()
}

#[test]
fn gateway_forwards_body_and_returns_upstream_reply() {
    let (up_port, rx) = stub_upstream();
    let (_dir, home, _daemon) = common::setup();
    let (mut gw, port) = start_gateway(up_port, &home);
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(b"POST /anthropic/v1/messages HTTP/1.1\r\nhost: x\r\ncontent-type: application/json\r\ncontent-length: 2\r\n\r\n{}").unwrap();
    let resp = read_response(&mut s);
    let _ = gw.kill();
    assert!(resp.contains("\"ok\":true}"), "{resp}");
    let seen = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(seen.contains("POST /v1/messages"), "{seen}");
}

#[test]
fn known_secret_and_pii_are_sanitized_before_forwarding() {
    let (up_port, rx) = stub_upstream();
    let (_dir, home, _daemon) = common::setup();
    let (mut gw, port) = start_gateway(up_port, &home);
    let body = format!(r#"{{"messages":[{{"role":"user","content":"key {KEY} mail jane.doe@acme-corp.io"}}]}}"#);
    let resp = post(port, "/anthropic/v1/messages", &body);
    let _ = gw.kill();
    assert!(resp.contains("\"ok\":true}"), "{resp}");
    let seen = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!seen.contains(KEY), "known secret reached upstream: {seen}");
    assert!(!seen.contains("jane.doe@acme-corp.io"), "PII reached upstream: {seen}");
    assert!(seen.contains("<S1>") && seen.contains("REDACTED"), "{seen}");
}

#[test]
fn unknown_pattern_key_is_sanitized_before_forwarding() {
    let (up_port, rx) = stub_upstream();
    let (_dir, home, _daemon) = common::setup();
    let (mut gw, port) = start_gateway(up_port, &home);
    // Digit-less tail: the corpus-found miss from 2026-12-16.
    let raw = "sk-proj-MCRIolrGBOmgPafHinJlDZhvfJUB-bZrsKYvZbrcWU-wrZvP";
    let body = format!(r#"{{"input":"{raw}"}}"#);
    let resp = post(port, "/openai/v1/responses", &body);
    let _ = gw.kill();
    assert!(resp.contains("\"ok\":true}"), "{resp}");
    let seen = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!seen.contains(raw), "unknown key reached upstream: {seen}");
}

#[test]
fn a_secret_in_the_query_or_a_header_is_blocked_but_the_credential_is_not() {
    let (up_port, _rx) = stub_upstream();
    let (_dir, home, _daemon) = common::setup();
    let (mut gw, port) = start_gateway(up_port, &home);
    let body = r#"{"messages":[{"role":"user","content":"hello there world"}]}"#;
    let q = post(port, &format!("/anthropic/v1/messages?key={KEY}"), body);
    assert!(q.contains("403") && q.contains("veilbridge_blocked"), "{q}");
    let h = raw(port, &format!("POST /anthropic/v1/messages HTTP/1.1\r\nhost: x\r\nx-custom: {KEY}\r\ncontent-length: {}\r\n\r\n{body}", body.len()));
    assert!(h.contains("403"), "{h}");
    let auth = raw(port, &format!("POST /anthropic/v1/messages HTTP/1.1\r\nhost: x\r\nauthorization: Bearer {KEY}\r\ncontent-length: {}\r\n\r\n{body}", body.len()));
    let _ = gw.kill();
    assert!(auth.contains("200"), "the agent's own credential must pass: {auth}");
}

#[test]
fn providers_allow_restricts_routes_before_the_body_is_read() {
    let (up_port, rx) = stub_upstream();
    let (_dir, home, _daemon) = common::setup();
    std::fs::write(home.join("policy.toml"), "providers_allow = [\"anthropic\"]\n").unwrap();
    let (mut gw, port) = start_gateway(up_port, &home);
    let body = r#"{"messages":[{"role":"user","content":"hello there world"}]}"#;
    let refused = post(port, "/openai/v1/responses", body);
    assert!(refused.contains("403") && refused.contains("veilbridge_blocked"), "{refused}");
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "the refused route reached the upstream");
    let allowed = post(port, "/anthropic/v1/messages", body);
    let _ = gw.kill();
    assert!(allowed.contains("\"ok\":true}"), "{allowed}");
    assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap().contains("POST /v1/messages"));
}

#[test]
fn an_invalid_policy_makes_serve_gateway_fail_to_start() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("policy.toml"), "providers_allow = [\"Anthropic\"]\n").unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_veilbridge")).arg("--home").arg(&home).args(["serve", "gateway", "--port", "0"]).output().unwrap();
    assert!(!o.status.success(), "the gateway started anyway");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("policy.toml") && err.contains("providers_allow"), "{err}");
}

#[test]
fn daemon_down_blocks_and_forwards_nothing() {
    let (up_port, rx) = stub_upstream();
    let home = tempfile::tempdir().unwrap();
    let (mut gw, port) = start_gateway(up_port, home.path());
    let resp = post(port, "/anthropic/v1/messages", r#"{"messages":[{"role":"user","content":"hello there world"}]}"#);
    let _ = gw.kill();
    assert!(resp.contains("403") && resp.contains("veilbridge_blocked"), "{resp}");
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "upstream received a request while the daemon was down");
}

#[test]
fn connection_string_password_is_redacted_not_blocked() {
    let (up_port, rx) = stub_upstream();
    let (_dir, home, _daemon) = common::setup();
    let (mut gw, port) = start_gateway(up_port, &home);
    let body = r#"{"input":"DATABASE_URL=postgres://app:s3cretpass@db.internal:5432/prod OTHER=hello world this is long"}"#;
    let resp = post(port, "/openai/v1/responses", body);
    let _ = gw.kill();
    assert!(resp.contains("\"ok\":true}"), "{resp}");
    let seen = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!seen.contains("s3cretpass"), "password reached upstream: {seen}");
}

#[test]
fn raw_text_with_a_known_secret_is_blocked_by_the_residual_scan() {
    let (up_port, rx) = stub_upstream();
    let (_dir, home, _daemon) = common::setup();
    let (mut gw, port) = start_gateway(up_port, &home);
    let resp = post(port, "/anthropic/v1/messages", &format!("token {KEY}"));
    let _ = gw.kill();
    assert!(resp.contains("403") && resp.contains("veilbridge_blocked"), "{resp}");
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "upstream received the raw secret");
}

#[test]
fn a_gzip_request_body_is_decoded_sanitized_and_forwarded_plain() {
    let (up_port, rx) = stub_upstream();
    let (_dir, home, _daemon) = common::setup();
    let (mut gw, port) = start_gateway(up_port, &home);
    let body = format!(r#"{{"messages":[{{"role":"user","content":"key {KEY}"}}]}}"#);
    let resp = post_bytes(port, "/anthropic/v1/messages", "content-encoding: gzip\r\n", &gzip(&body));
    let _ = gw.kill();
    assert!(resp.contains("\"ok\":true}"), "{resp}");
    let seen = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!seen.contains(KEY), "the secret reached upstream compressed or raw: {seen}");
    assert!(seen.contains("<S1>"), "the body was not sanitized: {seen}");
    assert!(!seen.to_ascii_lowercase().contains("content-encoding"), "the upstream would decode it twice: {seen}");
}

#[test]
fn a_content_encoding_it_cannot_decode_is_refused_and_not_forwarded() {
    let (up_port, rx) = stub_upstream();
    let (_dir, home, _daemon) = common::setup();
    let (mut gw, port) = start_gateway(up_port, &home);
    let body = format!(r#"{{"messages":[{{"role":"user","content":"key {KEY}"}}]}}"#);
    for enc in ["br", "zstd"] {
        let resp = post_bytes(port, "/anthropic/v1/messages", &format!("content-encoding: {enc}\r\n"), body.as_bytes());
        assert!(resp.contains("415") && resp.contains(enc), "{enc}: {resp}");
        assert!(resp.contains("not forwarded"), "{enc}: {resp}");
    }
    let _ = gw.kill();
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "upstream received a body the gateway could not scan");
}

#[test]
fn the_gateway_honors_an_upstream_http_proxy_from_the_environment() {
    let (proxy_port, seen) = fake_http_proxy();
    let (_d, home, _daemon) = common::setup();
    let proxy = format!("http://127.0.0.1:{proxy_port}");
    let (mut gw, port) = start_gateway_with(
        ["http://upstream.example", "http://upstream.example", "http://upstream.example"],
        &home,
        &[("HTTP_PROXY", &proxy), ("http_proxy", &proxy), ("NO_PROXY", ""), ("no_proxy", "")],
    );
    let resp = post(port, "/anthropic/v1/messages", "{\"messages\":[]}");
    let _ = gw.kill();
    assert!(resp.contains("\"ok\":true"), "{resp}");
    let got = seen.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(got.starts_with("POST http://upstream.example/v1/messages HTTP/1.1"), "{got}");
}
