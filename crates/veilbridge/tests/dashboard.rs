//! The local web dashboard: token auth, the Host check, the daemon proxy and the
//! embedded SPA page, against the real binary and a fake daemon.

#![cfg(unix)]

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// A dashboard started from the real binary, on an ephemeral port.
struct Dashboard {
    child: Child,
    port: u16,
    token: String,
}

impl Drop for Dashboard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start_dashboard(home: &Path) -> Dashboard {
    let mut child = Command::new(env!("CARGO_BIN_EXE_veilbridge"))
        .arg("--home")
        .arg(home)
        .args(["serve", "dashboard", "--port", "0", "--no-open"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let port: u16 = line.rsplit(':').next().unwrap().trim().parse().unwrap();
    let mut url = String::new();
    reader.read_line(&mut url).unwrap();
    let token = url.trim().split("#token=").nth(1).unwrap().to_string();
    Dashboard { child, port, token }
}

/// A fake daemon on `home`'s socket, answering status and the secret list.
fn fake_daemon(home: &Path) -> vb_ipc::Server {
    let socket = home.join("daemon.sock");
    let listener = vb_ipc::bind(&socket).unwrap();
    vb_ipc::Server::start(listener, socket, vb_ipc::ServeConfig::default(), |req| vb_ipc::Response {
        v: vb_ipc::PROTOCOL_VERSION,
        id: req.id,
        outcome: match req.body {
            vb_ipc::Body::Status => vb_ipc::Outcome::ok(&vb_ipc::StatusData { version: "9.9.9".into(), uptime_secs: 7, secrets: 3, tokens: 4, requests: 5 }),
            vb_ipc::Body::SecretList => vb_ipc::Outcome::ok(&vb_ipc::SecretListData {
                secrets: vec![vb_ipc::SecretView {
                    name: "OPENAI_API_KEY".into(),
                    class: "use_only".into(),
                    verdict: "stored".into(),
                    reason: "added by hand".into(),
                    sources: vec!["test".into()],
                }],
            }),
            _ => vb_ipc::Outcome::err("not_supported", "the dashboard only asks for status and the secret list"),
        },
    })
    .unwrap()
}

/// One HTTP/1.1 request; returns the status, the raw header block and the body.
fn request_raw(port: u16, path: &str, headers: &[(&str, &str)]) -> (u16, String, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut req = format!("GET {path} HTTP/1.1\r\n");
    let mut has_host = false;
    for (name, value) in headers {
        has_host |= name.eq_ignore_ascii_case("host");
        req.push_str(&format!("{name}: {value}\r\n"));
    }
    if !has_host {
        req.push_str(&format!("host: 127.0.0.1:{port}\r\n"));
    }
    req.push_str("connection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, head.to_string(), body.to_string())
}

/// One HTTP/1.1 request; returns the status and the body.
fn request(port: u16, path: &str, headers: &[(&str, &str)]) -> (u16, String) {
    let (status, _, body) = request_raw(port, path, headers);
    (status, body)
}

/// The built SPA, when the frontend lane has built it.
fn dist() -> Option<std::path::PathBuf> {
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/dist");
    dist.is_dir().then_some(dist)
}

fn dist_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            dist_files(root, &path, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

#[test]
fn api_requires_the_token_and_rejects_a_wrong_one() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _daemon = fake_daemon(&home);
    let dashboard = start_dashboard(&home);
    let (status, body) = request(dashboard.port, "/api/status", &[]);
    assert_eq!(status, 401, "{body}");
    assert!(body.contains("unauthorized"), "{body}");
    let wrong = bearer(&"0".repeat(64));
    let (status, body) = request(dashboard.port, "/api/status", &[("authorization", &wrong)]);
    assert_eq!(status, 401, "{body}");
    let right = bearer(&dashboard.token);
    let (status, body) = request(dashboard.port, "/api/status", &[("authorization", &right)]);
    assert_eq!(status, 200, "{body}");
}

#[test]
fn the_host_check_refuses_an_evil_host_but_accepts_localhost() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _daemon = fake_daemon(&home);
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    let (status, _) = request(dashboard.port, "/", &[("host", "evil.example")]);
    assert_eq!(status, 403, "the page must be refused too");
    let (status, _) = request(dashboard.port, "/api/status", &[("host", "evil.example"), ("authorization", &auth)]);
    assert_eq!(status, 403, "a valid token must not excuse an evil host");
    let localhost = format!("localhost:{}", dashboard.port);
    let (status, body) = request(dashboard.port, "/api/status", &[("host", &localhost), ("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
}

#[test]
fn status_and_secrets_are_proxied_from_the_daemon() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _daemon = fake_daemon(&home);
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    let (status, body) = request(dashboard.port, "/api/status", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["version"], "9.9.9");
    assert_eq!(v["secrets"], 3);
    let (status, body) = request(dashboard.port, "/api/secrets", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["secrets"][0]["name"], "OPENAI_API_KEY");
    assert_eq!(v["secrets"][0]["sources"][0], "test");
}

#[test]
fn a_down_daemon_is_a_503() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    for path in ["/api/status", "/api/secrets"] {
        let (status, body) = request(dashboard.port, path, &[("authorization", &auth)]);
        assert_eq!(status, 503, "{path}: {body}");
        assert!(body.contains("daemon not running"), "{path}: {body}");
    }
}

#[test]
fn the_entry_page_is_served_without_a_token() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    for path in ["/", "/some/unknown/path"] {
        let (status, headers, body) = request_raw(dashboard.port, path, &[]);
        assert_eq!(status, 200, "{path}");
        assert!(headers.to_ascii_lowercase().contains("content-type: text/html"), "{path}: {headers}");
        if dist().is_none() {
            assert!(body.contains("Veilbridge dashboard"), "{path}: {body}");
        }
    }
}

#[test]
fn the_built_spa_is_served_when_it_exists() {
    let Some(dist) = dist() else {
        eprintln!("web/dist is not built here; skipping the SPA assertions");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let (status, headers, body) = request_raw(dashboard.port, "/", &[]);
    assert_eq!(status, 200);
    assert!(headers.to_ascii_lowercase().contains("content-type: text/html"), "{headers}");
    assert!(body.contains("id=\"root\""), "the SPA entry page was not served: {body}");
    let mut files = Vec::new();
    dist_files(&dist, &dist, &mut files);
    let js = files.iter().find(|f| f.ends_with(".js")).expect("the SPA build has a JS asset");
    let (status, headers, body) = request_raw(dashboard.port, &format!("/{js}"), &[]);
    assert_eq!(status, 200, "{js}");
    assert!(headers.to_ascii_lowercase().contains("content-type: text/javascript"), "{js}: {headers}");
    assert!(!body.is_empty(), "{js}");
    // An unknown non-API path is the SPA's own route: its entry page.
    let (status, _, body) = request_raw(dashboard.port, "/projects/1/secrets", &[]);
    assert_eq!(status, 200);
    assert!(body.contains("id=\"root\""), "{body}");
    // An unknown API path stays a JSON 404, not the page.
    let auth = bearer(&dashboard.token);
    let (status, body) = request(dashboard.port, "/api/nope", &[("authorization", &auth)]);
    assert_eq!(status, 404, "{body}");
    assert!(body.contains("not found"), "{body}");
}

#[test]
fn run_starts_the_dashboard_unless_asked_not_to() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let o = common::vb(&home).args(["run", "sh", "--", "-c", "true"]).output().unwrap();
    assert!(o.status.success(), "{}", common::text(&o));
    let err = String::from_utf8_lossy(&o.stderr).to_string();
    assert!(err.contains("dashboard http://127.0.0.1:"), "{err}");
    let token = err.split("#token=").nth(1).unwrap().split_whitespace().next().unwrap();
    assert_eq!(token.len(), 64, "the token is 32 random bytes as hex: {token}");
    let o = common::vb(&home).args(["run", "--no-dashboard", "sh", "--", "-c", "true"]).output().unwrap();
    assert!(o.status.success(), "{}", common::text(&o));
    assert!(!String::from_utf8_lossy(&o.stderr).contains("dashboard http://"), "{}", common::text(&o));
}
