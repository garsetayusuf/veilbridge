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
    /// The long-lived bearer token, for API tooling.
    token: String,
    /// The one-time launch token from the printed URL.
    launch: String,
}

impl Drop for Dashboard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start_dashboard(home: &Path) -> Dashboard {
    start_dashboard_with(home, &[])
}

fn start_dashboard_with(home: &Path, envs: &[(&str, &str)]) -> Dashboard {
    start_dashboard_env(home, envs, &[])
}

/// Start with the agent folder variables removed first, for a test that must not see
/// whatever the outer environment has set; `envs` are applied after.
fn start_dashboard_clean(home: &Path, envs: &[(&str, &str)]) -> Dashboard {
    start_dashboard_env(
        home,
        envs,
        &["CLAUDE_CONFIG_DIR", "CODEX_HOME", "GEMINI_CLI_HOME", "COPILOT_HOME", "CURSOR_CONFIG_DIR", "OPENCODE_CONFIG_DIR", "PI_CODING_AGENT_DIR", "XDG_CONFIG_HOME"],
    )
}

fn start_dashboard_env(home: &Path, envs: &[(&str, &str)], remove: &[&str]) -> Dashboard {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_veilbridge"));
    cmd.arg("--home")
        .arg(home)
        .args(["serve", "dashboard", "--port", "0", "--no-open"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for name in remove {
        cmd.env_remove(name);
    }
    for (name, value) in envs {
        cmd.env(name, value);
    }
    let mut child = cmd.spawn().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let port: u16 = line.rsplit(':').next().unwrap().trim().parse().unwrap();
    let mut url = String::new();
    reader.read_line(&mut url).unwrap();
    let launch = url.trim().split("#token=").nth(1).unwrap().to_string();
    let mut bearer_line = String::new();
    reader.read_line(&mut bearer_line).unwrap();
    let token = bearer_line.trim().rsplit(' ').next().unwrap().to_string();
    Dashboard { child, port, token, launch }
}

/// A fake daemon on `home`'s socket, answering status, the secret list, add, remove and the token list.
fn fake_daemon(home: &Path) -> vb_ipc::Server {
    let socket = home.join("daemon.sock");
    let listener = vb_ipc::bind(&socket).unwrap();
    // Mutable so an add or remove shows in the next list, like the real daemon.
    let secrets = std::sync::Arc::new(std::sync::Mutex::new(vec![vb_ipc::SecretView {
        name: "OPENAI_API_KEY".into(),
        class: "use_only".into(),
        verdict: "stored".into(),
        reason: "added by hand".into(),
        sources: vec!["test".into()],
    }]));
    let store = secrets.clone();
    let approvals = std::sync::Arc::new(std::sync::Mutex::new(vec![vb_ipc::ApprovalView {
        id: 7,
        project: "/tmp/project".into(),
        session: "s1".into(),
        command: "/bin/sh -c echo <S1>".into(),
        env: vec!["TOKEN".into()],
        status: "pending".into(),
        created_at: 1_700_000_000,
    }]));
    let approval_store = approvals.clone();
    vb_ipc::Server::start(listener, socket, vb_ipc::ServeConfig::default(), move |req| vb_ipc::Response {
        v: vb_ipc::PROTOCOL_VERSION,
        id: req.id,
        outcome: match req.body {
            vb_ipc::Body::Status => vb_ipc::Outcome::ok(&vb_ipc::StatusData {
                version: "9.9.9".into(),
                uptime_secs: 7,
                secrets: 3,
                tokens: 4,
                requests: 5,
                requests_failed: 1,
                latency_ms_p50: 2,
                latency_ms_p99: 9,
                memory_rss_bytes: 1024,
                projects: 2,
                vault_bytes: 4096,
                sessions: Some(1),
                policy_mode: Some("policy".into()),
                policy_strict: Some("preferred".into()),
                policy_errors: Some(0),
                approvals_pending: Some(0),
                report_only: None,
            }),
            vb_ipc::Body::SecretList => vb_ipc::Outcome::ok(&vb_ipc::SecretListData { secrets: store.lock().unwrap().clone() }),
            vb_ipc::Body::TokenList { project } => {
                let view = |project: &str, revoked: bool| vb_ipc::TokenView {
                    project: project.into(),
                    entity_type: "api_key".into(),
                    class: "use_only".into(),
                    created_at: 7,
                    revoked,
                };
                let tokens = match project.as_deref() {
                    Some("no-such-project") => vec![],
                    Some(p) => vec![view(p, false)],
                    None => vec![view("proj-b", true), view("proj-a", false)],
                };
                vb_ipc::Outcome::ok(&vb_ipc::TokenListData { tokens })
            }
            vb_ipc::Body::SecretAdd { name, value, .. } => {
                if name == "REFUSED" {
                    vb_ipc::Outcome::err("bad_request", "name must be 1 to 64 bytes")
                } else {
                    store.lock().unwrap().push(vb_ipc::SecretView {
                        name: name.clone(),
                        class: "use_only".into(),
                        verdict: "stored".into(),
                        reason: "added by hand".into(),
                        sources: vec!["manual".into()],
                    });
                    vb_ipc::Outcome::ok(&vb_ipc::SecretAddData { name, indexed: value.len() >= 12 })
                }
            }
            vb_ipc::Body::SecretRemove { name } => {
                let mut secrets = store.lock().unwrap();
                let before = secrets.len();
                secrets.retain(|s| s.name != name);
                if secrets.len() == before {
                    vb_ipc::Outcome::err("not_found", format!("no secret named {name:?}"))
                } else {
                    vb_ipc::Outcome::ok(&vb_ipc::SecretRemoveData { name, removed: true })
                }
            }
            vb_ipc::Body::SecretImport { path } => {
                if path.ends_with("missing.env") {
                    vb_ipc::Outcome::err("not_found", "no such file")
                } else if path.ends_with(".env") {
                    vb_ipc::Outcome::ok(&vb_ipc::SecretImportData { entries: 2, secrets: 1, uncertain: 0, ignored: 1, indexed: 1, unindexable: vec![] })
                } else {
                    vb_ipc::Outcome::err("bad_request", "not a known credential file name (.env, .npmrc, .pypirc, .git-credentials, ...)")
                }
            }
            vb_ipc::Body::Discover { root, home } => {
                let mut candidates = vec![vb_ipc::CandidateView { path: root, kind: "Env".into() }];
                if let Some(home) = home {
                    candidates.push(vb_ipc::CandidateView { path: home, kind: "Home".into() });
                }
                vb_ipc::Outcome::ok(&vb_ipc::DiscoverData { candidates })
            }
            vb_ipc::Body::PolicyGet { project } => vb_ipc::Outcome::ok(&vb_ipc::PolicyData {
                entries: vec![vb_ipc::PolicyEntry { key: "project".into(), value: serde_json::json!(project), source: "project".into(), locked: false }],
                errors: vec![],
            }),
            vb_ipc::Body::SessionList => vb_ipc::Outcome::ok(&vb_ipc::SessionListData {
                sessions: vec![vb_ipc::SessionView { session: "sess-1".into(), project: "proj-a".into(), first_seen: 10, last_seen: 20, requests: 2 }],
            }),
            vb_ipc::Body::Display { text, .. } => vb_ipc::Outcome::ok(&vb_ipc::DisplayData { text: format!("{text} restored"), restored: 1 }),
            vb_ipc::Body::ApprovalList => vb_ipc::Outcome::ok(&vb_ipc::ApprovalListData { approvals: approval_store.lock().unwrap().clone() }),
            vb_ipc::Body::ApprovalStatus { approval_id: id } => match approval_store.lock().unwrap().iter().find(|a| a.id == id) {
                Some(a) => vb_ipc::Outcome::ok(&vb_ipc::ApprovalData { id: a.id, status: a.status.clone() }),
                None => vb_ipc::Outcome::err("not_found", format!("no approval request {id}")),
            },
            vb_ipc::Body::ApprovalDecide { approval_id: id, approve, capability } => {
                // Like the real daemon: an approval needs the key from the sealed home.
                if approve && capability != "dashboard-test-capability" {
                    vb_ipc::Outcome::err("not_permitted", "an approval must come from the dashboard or from `veilbridge approvals approve` in a terminal")
                } else {
                    let mut list = approval_store.lock().unwrap();
                    match list.iter_mut().find(|a| a.id == id) {
                        Some(a) => {
                            if a.status == "pending" {
                                a.status = if approve { "approved".into() } else { "denied".into() };
                            }
                            vb_ipc::Outcome::ok(&vb_ipc::ApprovalData { id: a.id, status: a.status.clone() })
                        }
                        None => vb_ipc::Outcome::err("not_found", format!("no approval request {id}")),
                    }
                }
            }
            _ => vb_ipc::Outcome::err("not_supported", "the dashboard only asks for status, the secret list and the token list"),
        },
    })
    .unwrap()
}

/// One HTTP/1.1 request; returns the status, the raw header block and the body.
fn send(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\n");
    let mut has_host = false;
    for (name, value) in headers {
        has_host |= name.eq_ignore_ascii_case("host");
        req.push_str(&format!("{name}: {value}\r\n"));
    }
    if !has_host {
        req.push_str(&format!("host: 127.0.0.1:{port}\r\n"));
    }
    if !body.is_empty() {
        req.push_str(&format!("content-length: {}\r\n", body.len()));
    }
    req.push_str("connection: close\r\n\r\n");
    req.push_str(body);
    stream.write_all(req.as_bytes()).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, head.to_string(), body.to_string())
}

fn request_raw(port: u16, path: &str, headers: &[(&str, &str)]) -> (u16, String, String) {
    send(port, "GET", path, headers, "")
}

/// One HTTP/1.1 request; returns the status and the body.
fn request(port: u16, path: &str, headers: &[(&str, &str)]) -> (u16, String) {
    let (status, _, body) = request_raw(port, path, headers);
    (status, body)
}

/// A JSON POST; returns the status, the raw header block and the body.
fn post_json(port: u16, path: &str, body: &str, headers: &[(&str, &str)]) -> (u16, String, String) {
    json(port, "POST", path, body, headers)
}

/// A JSON PUT; returns the status, the raw header block and the body.
fn put_json(port: u16, path: &str, body: &str, headers: &[(&str, &str)]) -> (u16, String, String) {
    json(port, "PUT", path, body, headers)
}

fn json(port: u16, method: &str, path: &str, body: &str, headers: &[(&str, &str)]) -> (u16, String, String) {
    let mut all = vec![("content-type", "application/json")];
    all.extend_from_slice(headers);
    send(port, method, path, &all, body)
}

/// Setup creates the one account, so it needs a credential only the terminal's user has.
/// The bearer is the easy one; `setup_needs_a_credential_from_the_terminal` covers the
/// launch-token exchange that mints a session for the page.
fn setup_account(dashboard: &Dashboard, name: &str, email: &str, password: &str) -> (u16, String, String) {
    let auth = bearer(&dashboard.token);
    post_json(dashboard.port, "/api/setup", &serde_json::json!({ "name": name, "email": email, "password": password }).to_string(), &[("authorization", &auth)])
}

fn login(port: u16, email: &str, password: &str) -> (u16, String, String) {
    post_json(port, "/api/login", &serde_json::json!({ "email": email, "password": password }).to_string(), &[])
}

/// The `vb_session` value a response set, if any.
fn session_cookie(headers: &str) -> Option<String> {
    headers
        .lines()
        .find(|l| l.to_ascii_lowercase().starts_with("set-cookie: vb_session="))
        .and_then(|l| l.split_once('='))
        .map(|(_, rest)| rest.split(';').next().unwrap().trim().to_string())
        .filter(|v| !v.is_empty())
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

/// The CSRF token a setup, login or exchange response body carries.
fn csrf_of(body: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(body).unwrap();
    v["csrf"].as_str().unwrap().to_string()
}

#[test]
fn api_requires_the_token_and_rejects_a_wrong_one() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _daemon = fake_daemon(&home);
    let dashboard = start_dashboard(&home);
    let wrong = bearer(&"0".repeat(64));
    for path in ["/api/status", "/api/tokens", "/api/policy?project=x", "/api/sessions"] {
        let (status, body) = request(dashboard.port, path, &[]);
        assert_eq!(status, 401, "{path}: {body}");
        assert!(body.contains("unauthorized"), "{path}: {body}");
        let (status, body) = request(dashboard.port, path, &[("authorization", &wrong)]);
        assert_eq!(status, 401, "{path}: {body}");
    }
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
    let (status, body) = request(dashboard.port, "/api/tokens", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let tokens = v["tokens"].as_array().unwrap();
    assert_eq!(tokens.len(), 2);
    assert_eq!((tokens[0]["project"].as_str(), tokens[0]["revoked"].as_bool()), (Some("proj-b"), Some(true)));
    for token in tokens {
        let mut keys: Vec<&str> = token.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["class", "created_at", "entity_type", "project", "revoked"], "metadata only: {token}");
    }
    let (status, body) = request(dashboard.port, "/api/tokens?project=proj-a", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["tokens"].as_array().unwrap().len(), 1);
    assert_eq!(v["tokens"][0]["project"], "proj-a");
}

#[test]
fn policy_and_sessions_are_proxied_from_the_daemon() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _daemon = fake_daemon(&home);
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);

    let proj = dir.path().join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    let (status, body) = request(dashboard.port, &format!("/api/policy?project={}", proj.display()), &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["entries"][0]["key"], "project");
    assert_eq!(v["entries"][0]["value"], proj.display().to_string(), "an explicit folder reaches the daemon as written");
    assert_eq!((v["entries"][0]["source"].as_str(), v["entries"][0]["locked"].as_bool()), (Some("project"), Some(false)));
    assert_eq!(v["errors"], serde_json::json!([]));

    // No project: the dashboard's own current folder, canonicalized.
    let (status, body) = request(dashboard.port, "/api/policy", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let cwd = std::fs::canonicalize(std::env::current_dir().unwrap()).unwrap();
    assert_eq!(v["entries"][0]["value"], cwd.display().to_string(), "{body}");
    let (status, body) = request(dashboard.port, "/api/policy?project=", &[("authorization", &auth)]);
    assert_eq!(status, 200, "an empty project means the default too: {body}");

    // Only an explicitly bad folder is refused.
    let (status, body) = request(dashboard.port, "/api/policy?project=/definitely/not/here", &[("authorization", &auth)]);
    assert_eq!(status, 400, "{body}");
    assert!(body.contains("not an existing folder"), "{body}");

    let (status, body) = request(dashboard.port, "/api/sessions", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["sessions"][0]["session"], "sess-1");
    assert_eq!(v["sessions"][0]["requests"], 2);
}

#[test]
fn a_down_daemon_is_a_503() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    for path in ["/api/status", "/api/secrets", "/api/tokens", "/api/discover", "/api/policy", "/api/sessions"] {
        let (status, body) = request(dashboard.port, path, &[("authorization", &auth)]);
        assert_eq!(status, 503, "{path}: {body}");
        assert!(body.contains("daemon not running"), "{path}: {body}");
    }
    let add = serde_json::json!({ "name": "K", "class": "use_only", "value": "value-123456789" }).to_string();
    let (status, _, body) = post_json(dashboard.port, "/api/secrets/add", &add, &[("authorization", &auth)]);
    assert_eq!(status, 503, "{body}");
    assert!(body.contains("daemon not running"), "{body}");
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
        assert!(headers.to_ascii_lowercase().contains("cache-control: no-store"), "{path}: {headers}");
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
fn cache_headers_keep_index_fresh_and_hashed_assets_forever() {
    let Some(dist) = dist() else {
        eprintln!("web/dist is not built here; skipping the cache header assertions");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    for path in ["/", "/projects/1/secrets"] {
        let (status, headers, _) = request_raw(dashboard.port, path, &[]);
        assert_eq!(status, 200, "{path}");
        assert!(headers.to_ascii_lowercase().contains("cache-control: no-store"), "{path}: {headers}");
    }
    let mut files = Vec::new();
    dist_files(&dist, &dist, &mut files);
    let js = files.iter().find(|f| f.ends_with(".js")).expect("the SPA build has a JS asset");
    let (status, headers, _) = request_raw(dashboard.port, &format!("/{js}"), &[]);
    assert_eq!(status, 200, "{js}");
    assert!(headers.to_ascii_lowercase().contains("cache-control: public, max-age=31536000, immutable"), "{js}: {headers}");
}

#[test]
fn a_stale_daemon_connection_is_reconnected() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _daemon = fake_daemon(&home);
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    let (status, body) = request(dashboard.port, "/api/status", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    // The daemon drops connections idle past its 2 s read timeout. The next request
    // must reconnect instead of reporting the daemon down.
    std::thread::sleep(Duration::from_millis(2500));
    let (status, body) = request(dashboard.port, "/api/status", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
}

#[test]
fn scan_and_sanitize_against_the_daemon_never_return_the_value() {
    let (_dir, home, _daemon) = common::setup();
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    let text = format!("my key is {}", common::KEY);
    let (status, _, body) = post_json(dashboard.port, "/api/scan", &serde_json::json!({ "text": text }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let known = v["detections"].as_array().unwrap().iter().find(|d| d["kind"] == "known").expect("the known secret is reported");
    assert_eq!(known["detail"], "OPENAI_API_KEY", "{body}");
    assert!(!body.contains(common::KEY), "the scan echoed the secret: {body}");
    let (status, _, body) = post_json(dashboard.port, "/api/sanitize", &serde_json::json!({ "text": text }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(!body.contains(common::KEY), "the original text came back: {body}");
    assert!(v["text"].as_str().unwrap().contains("<S1>"), "{body}");
    assert!(!v["replacements"].as_array().unwrap().is_empty(), "{body}");
}

#[test]
fn scan_and_sanitize_refuse_empty_oversized_or_bad_input() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    let (status, _, _) = post_json(dashboard.port, "/api/scan", &serde_json::json!({ "text": "" }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 400);
    let over = "x".repeat(1024 * 1024 + 1);
    let (status, _, _) = post_json(dashboard.port, "/api/scan", &serde_json::json!({ "text": over }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 413);
    // Exactly the cap passes the size check (and then the daemon is down here).
    let at_cap = "x".repeat(1024 * 1024);
    let (status, _, body) = post_json(dashboard.port, "/api/scan", &serde_json::json!({ "text": at_cap }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 503, "the cap is inclusive: {body}");
    for session in ["", &"s".repeat(129)] {
        let (status, _, _) = post_json(
            dashboard.port,
            "/api/sanitize",
            &serde_json::json!({ "text": "hi", "session": session }).to_string(),
            &[("authorization", &auth)],
        );
        assert_eq!(status, 400, "{session:?}");
    }
}

#[test]
fn changing_the_password_ends_the_session_and_swaps_the_hash() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    let change = |current: &str, new: &str| {
        put_json(dashboard.port, "/api/account/password", &serde_json::json!({ "current": current, "new": new }).to_string(), &[("authorization", &auth)])
    };
    // No account yet.
    let (status, _, _) = change("whatever", "newpassword123");
    assert_eq!(status, 409);
    let (status, headers, body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{body}");
    let cookie = format!("vb_session={}", session_cookie(&headers).unwrap());
    // Wrong current password, then a new one that is too short.
    let (status, _, body) = change("wrong password", "newpassword123");
    assert_eq!(status, 401, "{body}");
    assert!(body.contains("invalid password"), "{body}");
    let (status, _, _) = change("correct horse battery", "short");
    assert_eq!(status, 400);
    // Success: the session is gone, the cookie cleared, the old password dead.
    let (status, headers, body) = change("correct horse battery", "newpassword123");
    assert_eq!(status, 200, "{body}");
    assert!(headers.to_ascii_lowercase().contains("max-age=0"), "{headers}");
    let (status, _) = request(dashboard.port, "/api/status", &[("cookie", &cookie)]);
    assert_eq!(status, 401, "the old session must be invalidated");
    let (status, _, _) = login(dashboard.port, "ada@example.com", "correct horse battery");
    assert_eq!(status, 401);
    let (status, _, body) = login(dashboard.port, "ada@example.com", "newpassword123");
    assert_eq!(status, 200, "{body}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(home.join("dashboard-account.json")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn hooks_install_and_uninstall_through_the_dashboard() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let cfg = dir.path().join("cfg");
    let user_home = dir.path().join("user");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&user_home).unwrap();
    let dashboard = start_dashboard_with(&home, &[("HOME", user_home.to_str().unwrap()), ("CLAUDE_CONFIG_DIR", cfg.to_str().unwrap())]);
    let auth = bearer(&dashboard.token);
    // A managed install is root's job, not the dashboard's.
    let (status, _, body) = post_json(dashboard.port, "/api/hooks/install", &serde_json::json!({ "agent": "claude-code", "managed": true }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 403, "{body}");
    assert!(body.contains("--managed"), "{body}");
    // An agent with no hooks is a bad request.
    let (status, _, body) = post_json(dashboard.port, "/api/hooks/install", &serde_json::json!({ "agent": "bogus" }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 400, "{body}");
    // Install: the settings file gets the entries and the agents endpoint sees the layer.
    let (status, _, body) = post_json(dashboard.port, "/api/hooks/install", &serde_json::json!({ "agent": "claude-code" }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(v["hooked"].as_u64().unwrap() > 0, "{body}");
    assert!(std::fs::read_to_string(cfg.join("settings.json")).unwrap().contains("hook claude-code"), "the hooks were not written");
    let layer_of = || -> serde_json::Value {
        let (_, body) = request(dashboard.port, "/api/agents", &[("authorization", &auth)]);
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        v["agents"].as_array().unwrap().iter().find(|a| a["agent"] == "claude-code").unwrap().clone()
    };
    assert_eq!(layer_of()["layer"], "user");
    // Uninstall: the entries go and there is no layer any more.
    let (status, _, body) = post_json(dashboard.port, "/api/hooks/uninstall", &serde_json::json!({ "agent": "claude-code" }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(v["removed"].as_u64().unwrap() > 0, "{body}");
    assert!(layer_of()["layer"].is_null());
}

#[test]
fn run_starts_the_dashboard() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let o = common::vb(&home).args(["run", "sh", "--", "-c", "true"]).output().unwrap();
    assert!(o.status.success(), "{}", common::text(&o));
    let err = String::from_utf8_lossy(&o.stderr).to_string();
    assert!(err.contains("dashboard http://127.0.0.1:"), "{err}");
    let token = err.split("#token=").nth(1).unwrap().split_whitespace().next().unwrap();
    assert_eq!(token.len(), 64, "the token is 32 random bytes as hex: {token}");
    // There is no flag to turn it off any more: asking gives the removal notice.
    let o = common::vb(&home).args(["run", "--no-dashboard", "sh", "--", "-c", "true"]).output().unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", common::text(&o));
    assert!(String::from_utf8_lossy(&o.stderr).contains("--no-dashboard was removed."), "{}", common::text(&o));
}

#[test]
fn setup_validates_input_refuses_twice_and_writes_a_private_file() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    for (name, email, password) in [("", "ada@example.com", "password123"), ("Ada", "not-an-email", "password123"), ("Ada", "ada@example", "password123"), ("Ada", "ada@example.com", "short")] {
        let (status, _, body) = setup_account(&dashboard, name, email, password);
        assert_eq!(status, 400, "{name:?} {email:?} {password:?}: {body}");
    }
    assert!(!home.join("dashboard-account.json").exists(), "a refused setup wrote the account");
    let (status, headers, body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{body}");
    // Registration signs the user in: the same cookie login would set.
    let cookie = session_cookie(&headers).expect("setup sets the session cookie");
    let cookie_header = format!("vb_session={cookie}");
    let (status, body) = request(dashboard.port, "/api/session", &[("cookie", &cookie_header)]);
    assert_eq!(status, 200);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["registered"], true);
    assert_eq!(v["authenticated"], true);
    assert_eq!(v["name"], "Ada");
    assert_eq!(v["email"], "ada@example.com");
    assert_eq!(v["csrf"].as_str().unwrap().len(), 64);
    let (status, _, body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 409, "{body}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(home.join("dashboard-account.json")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let file = std::fs::read_to_string(home.join("dashboard-account.json")).unwrap();
    assert!(!file.contains("correct horse battery"), "the password must never be stored");
}

#[test]
fn login_answers_the_same_for_a_wrong_password_and_an_unknown_email() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let (status, _, body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{body}");
    let (wrong_status, _, wrong) = login(dashboard.port, "ada@example.com", "wrong password");
    let (unknown_status, _, unknown) = login(dashboard.port, "nobody@example.com", "wrong password");
    assert_eq!(wrong_status, 401, "{wrong}");
    assert_eq!(unknown_status, 401, "{unknown}");
    assert_eq!(wrong, unknown, "the two cases must be indistinguishable");
    assert!(wrong.contains("invalid email or password"), "{wrong}");
}

#[test]
fn the_session_cookie_authenticates_and_the_bearer_token_still_does() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _daemon = fake_daemon(&home);
    let dashboard = start_dashboard(&home);
    let (status, _, body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{body}");
    let (status, _) = request(dashboard.port, "/api/status", &[]);
    assert_eq!(status, 401);
    let (status, headers, body) = login(dashboard.port, "ada@example.com", "correct horse battery");
    assert_eq!(status, 200, "{body}");
    let cookie = session_cookie(&headers).expect("login sets the session cookie");
    assert!(headers.to_ascii_lowercase().contains("httponly") && headers.to_ascii_lowercase().contains("samesite=strict"), "{headers}");
    let csrf = csrf_of(&body);
    let cookie_header = format!("vb_session={cookie}");
    let (status, body) = request(dashboard.port, "/api/status", &[("cookie", &cookie_header)]);
    assert_eq!(status, 200, "{body}");
    let bearer = bearer(&dashboard.token);
    let (status, body) = request(dashboard.port, "/api/status", &[("authorization", &bearer)]);
    assert_eq!(status, 200, "{body}");
    // Logout clears the cookie, server-side too; a browser sends its Origin and CSRF token.
    let origin = format!("http://127.0.0.1:{}", dashboard.port);
    let (status, headers, _) = post_json(dashboard.port, "/api/logout", "", &[("cookie", &cookie_header), ("origin", &origin), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 200);
    assert!(headers.to_ascii_lowercase().contains("max-age=0"), "{headers}");
    let (status, _) = request(dashboard.port, "/api/status", &[("cookie", &cookie_header)]);
    assert_eq!(status, 401);
}

#[test]
fn session_reports_registered_and_authenticated() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let probe = |cookie: Option<&str>| -> serde_json::Value {
        let header = cookie.map(|c| format!("vb_session={c}"));
        let headers: Vec<(&str, &str)> = header.as_deref().map(|h| vec![("cookie", h)]).unwrap_or_default();
        let (status, body) = request(dashboard.port, "/api/session", &headers);
        assert_eq!(status, 200, "{body}");
        serde_json::from_str(&body).unwrap()
    };
    assert_eq!(probe(None), serde_json::json!({ "registered": false, "authenticated": false, "name": null, "email": null, "csrf": null }));
    setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(probe(None), serde_json::json!({ "registered": true, "authenticated": false, "name": null, "email": null, "csrf": null }));
    let (_, headers, _) = login(dashboard.port, "ada@example.com", "correct horse battery");
    let cookie = session_cookie(&headers).unwrap();
    let v = probe(Some(&cookie));
    assert_eq!(v["registered"], true);
    assert_eq!(v["authenticated"], true);
    assert_eq!(v["name"], "Ada");
    assert_eq!(v["email"], "ada@example.com");
    // The CSRF token survives the page's memory: the probe hands it back for the cookie.
    let csrf = v["csrf"].as_str().expect("a cookie session gets its CSRF token back").to_string();
    assert_eq!(csrf.len(), 64);
    // A bearer token is not a person: no CSRF token (the writes it makes are exempt).
    let auth = bearer(&dashboard.token);
    let (status, body) = request(dashboard.port, "/api/session", &[("authorization", &auth)]);
    assert_eq!(status, 200);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(v["csrf"].is_null(), "{v}");
    // A write with the token from the probe succeeds.
    let cookie_header = format!("vb_session={cookie}");
    let origin = format!("http://127.0.0.1:{}", dashboard.port);
    let policy = serde_json::json!({ "restore_in_responses": "display_only" }).to_string();
    let (status, _, body) = put_json(dashboard.port, "/api/display-policy", &policy, &[("cookie", &cookie_header), ("origin", &origin), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 200, "{body}");
}

/// `veilbridge --home HOME dashboard reset-password` with `input` on standard input.
fn reset_password(home: &Path, input: &str) -> std::process::Output {
    let mut child = common::vb(home).args(["dashboard", "reset-password"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    // A refused password may already have ended the child, closing its stdin: that is
    // not an error here (the output is what the test checks).
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

#[test]
fn reset_password_refuses_bad_input_and_swaps_the_hash() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    // No account yet: a clear error, not a new file.
    let o = reset_password(&home, "newpassword123\nnewpassword123\n");
    assert_eq!(o.status.code(), Some(2), "{}", common::text(&o));
    assert!(String::from_utf8_lossy(&o.stderr).contains("no dashboard account"), "{}", common::text(&o));
    let (status, _, body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{body}");
    let o = reset_password(&home, "short\nshort\n");
    assert_eq!(o.status.code(), Some(2), "{}", common::text(&o));
    assert!(String::from_utf8_lossy(&o.stderr).contains("under 8 characters"), "{}", common::text(&o));
    let o = reset_password(&home, "newpassword123\nnewpassword124\n");
    assert_eq!(o.status.code(), Some(2), "{}", common::text(&o));
    assert!(String::from_utf8_lossy(&o.stderr).contains("differ"), "{}", common::text(&o));
    let o = reset_password(&home, "newpassword123\nnewpassword123\n");
    assert_eq!(o.status.code(), Some(0), "{}", common::text(&o));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(home.join("dashboard-account.json")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "the rewrite must keep the file private");
    }
    let file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(home.join("dashboard-account.json")).unwrap()).unwrap();
    assert_eq!(file["name"], "Ada");
    assert_eq!(file["email"], "ada@example.com");
    // The running dashboard reads the file per login: the old password no longer verifies.
    let (status, _, _) = login(dashboard.port, "ada@example.com", "correct horse battery");
    assert_eq!(status, 401);
    let (status, _, body) = login(dashboard.port, "ada@example.com", "newpassword123");
    assert_eq!(status, 200, "{body}");
}

#[test]
fn secrets_add_and_import_go_through_the_daemon_without_echoing_the_value() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _daemon = fake_daemon(&home);
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    let value = "sk-test-super-secret-value-1234";
    let (status, _, reply) = post_json(
        dashboard.port,
        "/api/secrets/add",
        &serde_json::json!({ "name": "OPENAI_API_KEY", "class": "use_only", "value": value }).to_string(),
        &[("authorization", &auth)],
    );
    assert_eq!(status, 200, "{reply}");
    let v: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(v["name"], "OPENAI_API_KEY");
    assert_eq!(v["indexed"], true);
    assert!(!reply.contains(value), "the value came back: {reply}");
    // An empty name, an empty value and an unknown class are refused here.
    for bad in [
        serde_json::json!({ "name": "", "class": "use_only", "value": value }),
        serde_json::json!({ "name": "K", "class": "use_only", "value": "" }),
        serde_json::json!({ "name": "K", "class": "show", "value": value }),
    ] {
        let (status, _, reply) = post_json(dashboard.port, "/api/secrets/add", &bad.to_string(), &[("authorization", &auth)]);
        assert_eq!(status, 400, "{bad}: {reply}");
        assert!(!reply.contains(value), "{bad}: the value came back: {reply}");
    }
    // A daemon refusal keeps its code's status and message, and still no value.
    let refused = serde_json::json!({ "name": "REFUSED", "class": "use_only", "value": value }).to_string();
    let (status, _, reply) = post_json(dashboard.port, "/api/secrets/add", &refused, &[("authorization", &auth)]);
    assert_eq!(status, 400, "{reply}");
    assert!(!reply.contains(value), "{reply}");
    // Import: the summary, a missing file and a file that is not a credential file.
    let (status, _, reply) = post_json(dashboard.port, "/api/secrets/import", &serde_json::json!({ "path": "/tmp/creds.env" }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 200, "{reply}");
    let v: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(v["entries"], 2);
    assert_eq!(v["secrets"], 1);
    let (status, _, reply) = post_json(dashboard.port, "/api/secrets/import", &serde_json::json!({ "path": "/tmp/missing.env" }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 404, "{reply}");
    let (status, _, reply) = post_json(dashboard.port, "/api/secrets/import", &serde_json::json!({ "path": "/tmp/notes.txt" }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 400, "{reply}");
}

#[test]
fn discover_lists_candidates_for_a_folder_and_the_home() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let user_home = dir.path().join("user-home");
    std::fs::create_dir_all(&user_home).unwrap();
    let _daemon = fake_daemon(&home);
    let dashboard = start_dashboard_with(&home, &[("HOME", user_home.to_str().unwrap())]);
    let auth = bearer(&dashboard.token);
    let cwd = std::fs::canonicalize(std::env::current_dir().unwrap()).unwrap();
    // No dir: the dashboard process's own folder, and no home unless asked.
    let (status, body) = request(dashboard.port, "/api/discover", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["candidates"][0]["path"], cwd.display().to_string());
    assert_eq!(v["candidates"][0]["kind"], "Env");
    assert_eq!(v["candidates"].as_array().unwrap().len(), 1);
    let workdir = std::fs::canonicalize(dir.path()).unwrap();
    let (status, body) = request(dashboard.port, &format!("/api/discover?dir={}&include_home=true", workdir.display()), &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["candidates"][0]["path"], workdir.display().to_string());
    assert_eq!(v["candidates"][1]["path"], user_home.display().to_string());
    assert_eq!(v["candidates"][1]["kind"], "Home");
    // A bad bool and a folder that does not exist are refused.
    let (status, _) = request(dashboard.port, "/api/discover?include_home=perhaps", &[("authorization", &auth)]);
    assert_eq!(status, 400);
    let (status, _) = request(dashboard.port, "/api/discover?dir=/definitely/not/here", &[("authorization", &auth)]);
    assert_eq!(status, 400);
}

#[test]
fn display_policy_round_trips_and_stays_private() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    let file = home.join("display-policy.toml");
    let get = || request(dashboard.port, "/api/display-policy", &[("authorization", &auth)]);
    let put = |body: &str| put_json(dashboard.port, "/api/display-policy", body, &[("authorization", &auth)]);
    // A missing file means never, and the dashboard may edit it.
    let (status, body) = get();
    assert_eq!(status, 200);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!((v["restore_in_responses"].as_str(), v["source"].as_str(), v["editable"].as_bool()), (Some("never"), Some("default"), Some(true)), "{body}");
    // An unknown value is refused and writes nothing.
    let (status, _, _) = put(&serde_json::json!({ "restore_in_responses": "always" }).to_string());
    assert_eq!(status, 400);
    assert!(!file.exists());
    // Turn it on.
    let (status, _, body) = put(&serde_json::json!({ "restore_in_responses": "display_only" }).to_string());
    assert_eq!(status, 200, "{body}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let (_, body) = get();
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!((v["restore_in_responses"].as_str(), v["source"].as_str(), v["editable"].as_bool()), (Some("display_only"), Some("display_file"), Some(true)), "{body}");
    // A key the dashboard does not own survives the next write.
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("{text}future_key = \"kept\"\n")).unwrap();
    let (status, _, _) = put(&serde_json::json!({ "restore_in_responses": "never" }).to_string());
    assert_eq!(status, 200);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("future_key = \"kept\""), "{text}");
    assert!(text.contains("restore_in_responses = \"never\""), "{text}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn a_policy_layer_setting_owns_restore_in_responses_and_blocks_dashboard_writes() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    let get = || request(dashboard.port, "/api/display-policy", &[("authorization", &auth)]);
    let put = |body: &str| put_json(dashboard.port, "/api/display-policy", body, &[("authorization", &auth)]);
    std::fs::write(home.join("policy.toml"), "restore_in_responses = \"never\"\n").unwrap();
    let (status, body) = get();
    assert_eq!(status, 200);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!((v["restore_in_responses"].as_str(), v["source"].as_str(), v["editable"].as_bool()), (Some("never"), Some("user"), Some(false)), "{body}");
    let (status, _, body) = put(&serde_json::json!({ "restore_in_responses": "display_only" }).to_string());
    assert_eq!(status, 409, "{body}");
    assert!(!home.join("display-policy.toml").exists(), "a blocked write must not create the display file");
    // A broken policy fails closed and is not editable from here either.
    std::fs::write(home.join("policy.toml"), "mode = \"bogus\"\n").unwrap();
    let (_, body) = get();
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!((v["restore_in_responses"].as_str(), v["source"].as_str(), v["editable"].as_bool()), (Some("never"), Some("error"), Some(false)), "{body}");
    let (status, _, _) = put(&serde_json::json!({ "restore_in_responses": "display_only" }).to_string());
    assert_eq!(status, 409);
}

#[test]
fn policy_settings_round_trip_and_stay_private() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    let file = home.join("policy.toml");
    let get = || request(dashboard.port, "/api/policy-settings", &[("authorization", &auth)]);
    let put = |body: serde_json::Value| put_json(dashboard.port, "/api/policy-settings", &body.to_string(), &[("authorization", &auth)]);
    // The defaults, editable, with nothing on disk.
    let (status, body) = get();
    assert_eq!(status, 200);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!((v["strict"]["value"].as_str(), v["strict"]["source"].as_str(), v["strict"]["editable"].as_bool()), (Some("off"), Some("default"), Some(true)), "{body}");
    assert_eq!((v["egress_allow"]["value"].clone(), v["egress_allow"]["editable"].as_bool()), (serde_json::json!([]), Some(true)), "{body}");
    // No account yet: the write is refused before anything is written.
    let (status, _, body) = put(serde_json::json!({ "strict": "preferred", "password": "whatever" }));
    assert_eq!(status, 409, "{body}");
    assert!(!file.exists());
    let (status, _, body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{body}");
    // A body with no key, an unknown strict value, a bad host: all refused, nothing written.
    for bad in [
        serde_json::json!({ "password": "correct horse battery" }),
        serde_json::json!({ "strict": "always", "password": "correct horse battery" }),
        serde_json::json!({ "egress_allow": ["https://github.com"], "password": "correct horse battery" }),
        serde_json::json!({ "egress_allow": [""], "password": "correct horse battery" }),
    ] {
        let (status, _, body) = put(bad.clone());
        assert_eq!(status, 400, "{bad}: {body}");
        assert!(!file.exists(), "{bad} wrote the file");
    }
    // The wrong password is a 401 with one message, and writes nothing.
    let (status, _, body) = put(serde_json::json!({ "strict": "required", "password": "wrong password" }));
    assert_eq!(status, 401, "{body}");
    assert!(body.contains("invalid password"), "{body}");
    assert!(!file.exists());
    // The right password writes both keys, privately, deduped in order.
    let (status, _, body) = put(serde_json::json!({ "strict": "required", "egress_allow": ["github.com", "github.com", "registry.npmjs.org"], "password": "correct horse battery" }));
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!((v["strict"]["value"].as_str(), v["strict"]["source"].as_str()), (Some("required"), Some("user")), "{body}");
    assert_eq!(v["egress_allow"]["value"], serde_json::json!(["github.com", "registry.npmjs.org"]), "{body}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    // Another key in the file survives the next write.
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("{text}[classes]\nFOO = \"redact\"\n")).unwrap();
    let (status, _, _) = put(serde_json::json!({ "strict": "off", "password": "correct horse battery" }));
    assert_eq!(status, 200);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("FOO = \"redact\""), "{text}");
    assert!(text.contains("strict = \"off\""), "{text}");
    assert!(text.contains("registry.npmjs.org"), "the untouched key must stay: {text}");
    assert!(!text.contains("correct horse battery"), "the password must never be stored: {text}");
    // The edited file still parses as the loader reads it: strict stays a root key.
    let (_, body) = get();
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["strict"]["value"].as_str(), Some("off"), "{body}");
    assert!(v["errors"].as_array().unwrap().is_empty(), "{body}");
    // Even when a table comes first in the file, a new root key is not swallowed by it.
    std::fs::write(&file, "[classes]\nFOO = \"redact\"\n").unwrap();
    let (status, _, body) = put(serde_json::json!({ "strict": "preferred", "egress_allow": ["github.com"], "password": "correct horse battery" }));
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["strict"]["value"].as_str(), Some("preferred"), "{body}");
    assert!(v["errors"].as_array().unwrap().is_empty(), "{body}");
    // An empty allowlist is a real value, not "leave it".
    let (status, _, body) = put(serde_json::json!({ "egress_allow": [], "password": "correct horse battery" }));
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["egress_allow"]["value"], serde_json::json!([]), "{body}");
}

#[test]
fn policy_settings_writes_need_a_same_origin_session_csrf_and_the_password() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let (status, headers, body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{body}");
    let cookie = format!("vb_session={}", session_cookie(&headers).unwrap());
    let csrf = csrf_of(&body);
    let origin = format!("http://127.0.0.1:{}", dashboard.port);
    let file = home.join("policy.toml");
    let policy = serde_json::json!({ "strict": "preferred", "password": "correct horse battery" }).to_string();
    // No credential at all.
    let (status, _, _) = put_json(dashboard.port, "/api/policy-settings", &policy, &[]);
    assert_eq!(status, 401);
    // Another site's page.
    let (status, _, body) = put_json(dashboard.port, "/api/policy-settings", &policy, &[("cookie", &cookie), ("origin", "https://evil.example"), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 403, "{body}");
    assert!(body.contains("cross-origin request refused"), "{body}");
    // No Origin, but a cross-site Sec-Fetch-Site.
    let (status, _, _) = put_json(dashboard.port, "/api/policy-settings", &policy, &[("cookie", &cookie), ("sec-fetch-site", "cross-site"), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 403);
    // Our own origin, but no CSRF token (or a wrong one).
    let (status, _, body) = put_json(dashboard.port, "/api/policy-settings", &policy, &[("cookie", &cookie), ("origin", &origin)]);
    assert_eq!(status, 403, "{body}");
    let (status, _, _) = put_json(dashboard.port, "/api/policy-settings", &policy, &[("cookie", &cookie), ("origin", &origin), ("x-vb-csrf", &"0".repeat(64))]);
    assert_eq!(status, 403);
    assert!(!file.exists(), "a refused write must not create the file");
    // All the signals, but the wrong password still stops it.
    let wrong = serde_json::json!({ "strict": "preferred", "password": "nope nope nope" }).to_string();
    let (status, _, body) = put_json(dashboard.port, "/api/policy-settings", &wrong, &[("cookie", &cookie), ("origin", &origin), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 401, "{body}");
    assert!(!file.exists());
    // The full, right request goes through.
    let (status, _, body) = put_json(dashboard.port, "/api/policy-settings", &policy, &[("cookie", &cookie), ("origin", &origin), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 200, "{body}");
    assert!(std::fs::read_to_string(&file).unwrap().contains("strict = \"preferred\""));
}

#[test]
fn a_managed_policy_file_locks_the_settings_the_dashboard_may_edit() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let managed = dir.path().join("managed");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&managed).unwrap();
    std::fs::write(managed.join("10-strict.toml"), "strict = \"required\"\n").unwrap();
    let dashboard = start_dashboard_with(&home, &[("VEILBRIDGE_POLICY_DIR", managed.to_str().unwrap())]);
    let auth = bearer(&dashboard.token);
    let (status, _, body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{body}");
    let get = || {
        let (_, body) = request(dashboard.port, "/api/policy-settings", &[("authorization", &auth)]);
        serde_json::from_str::<serde_json::Value>(&body).unwrap()
    };
    let put = |body: serde_json::Value| put_json(dashboard.port, "/api/policy-settings", &body.to_string(), &[("authorization", &auth)]);
    // The managed value wins and is shown as managed, not editable.
    let v = get();
    assert_eq!((v["strict"]["value"].as_str(), v["strict"]["source"].as_str(), v["strict"]["editable"].as_bool()), (Some("required"), Some("managed"), Some(false)), "{v}");
    assert_eq!(v["egress_allow"]["editable"].as_bool(), Some(true), "{v}");
    let file = home.join("policy.toml");
    let (status, _, body) = put(serde_json::json!({ "strict": "off", "password": "correct horse battery" }));
    assert_eq!(status, 409, "{body}");
    assert!(body.contains("managed"), "{body}");
    assert!(!file.exists(), "a refused write must not create the file");
    // The other key is still editable.
    let (status, _, body) = put(serde_json::json!({ "egress_allow": ["github.com"], "password": "correct horse battery" }));
    assert_eq!(status, 200, "{body}");
    assert!(std::fs::read_to_string(&file).unwrap().contains("github.com"));
    // A broken managed file makes the whole view untrusted and uneditable.
    std::fs::write(managed.join("20-bad.toml"), "strict = \"sometimes\"\n").unwrap();
    let v = get();
    assert!(!v["errors"].as_array().unwrap().is_empty(), "{v}");
    assert_eq!((v["strict"]["editable"].as_bool(), v["egress_allow"]["editable"].as_bool()), (Some(false), Some(false)), "{v}");
    let (status, _, body) = put(serde_json::json!({ "egress_allow": ["example.com"], "password": "correct horse battery" }));
    assert_eq!(status, 409, "{body}");
    assert!(!std::fs::read_to_string(&file).unwrap().contains("example.com"));
}

#[test]
fn cookie_writes_need_a_same_origin_signal_but_bearer_writes_do_not() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _daemon = fake_daemon(&home);
    let dashboard = start_dashboard(&home);
    let (status, headers, body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{body}");
    let cookie = session_cookie(&headers).unwrap();
    let csrf = csrf_of(&body);
    let cookie_header = format!("vb_session={cookie}");
    let origin = format!("http://127.0.0.1:{}", dashboard.port);
    let secret = serde_json::json!({ "name": "K", "class": "use_only", "value": "value-123456789" }).to_string();
    // A cookie-authenticated write from another site is refused...
    let (status, _, reply) = post_json(dashboard.port, "/api/secrets/add", &secret, &[("cookie", &cookie_header), ("origin", "https://evil.example"), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 403, "{reply}");
    assert!(reply.contains("cross-origin request refused"), "{reply}");
    // ...with no Origin but a cross-site Sec-Fetch-Site too...
    let (status, _, _) = post_json(dashboard.port, "/api/secrets/add", &secret, &[("cookie", &cookie_header), ("sec-fetch-site", "cross-site"), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 403);
    // ...and our own origin without the session's CSRF token is refused...
    let (status, _, reply) = post_json(dashboard.port, "/api/secrets/add", &secret, &[("cookie", &cookie_header), ("origin", &origin)]);
    assert_eq!(status, 403, "{reply}");
    assert!(reply.contains("CSRF"), "{reply}");
    let (status, _, _) = post_json(dashboard.port, "/api/secrets/add", &secret, &[("cookie", &cookie_header), ("origin", &origin), ("x-vb-csrf", &"0".repeat(64))]);
    assert_eq!(status, 403);
    // ...while our own page's signals are allowed.
    let (status, _, reply) = post_json(dashboard.port, "/api/secrets/add", &secret, &[("cookie", &cookie_header), ("origin", &origin), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 200, "{reply}");
    let (status, _, reply) = post_json(dashboard.port, "/api/secrets/add", &secret, &[("cookie", &cookie_header), ("sec-fetch-site", "same-origin"), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 200, "{reply}");
    // The bearer token is never attached by a browser, so it needs no origin or CSRF token.
    let auth = bearer(&dashboard.token);
    let (status, _, reply) = post_json(dashboard.port, "/api/secrets/add", &secret, &[("authorization", &auth)]);
    assert_eq!(status, 200, "{reply}");
    // PUT is guarded the same way.
    let policy = serde_json::json!({ "restore_in_responses": "display_only" }).to_string();
    let (status, _, _) = put_json(dashboard.port, "/api/display-policy", &policy, &[("cookie", &cookie_header), ("origin", "https://evil.example"), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 403);
    let (status, _, _) = put_json(dashboard.port, "/api/display-policy", &policy, &[("cookie", &cookie_header), ("origin", &origin)]);
    assert_eq!(status, 403);
    let (status, _, reply) = put_json(dashboard.port, "/api/display-policy", &policy, &[("cookie", &cookie_header), ("origin", &origin), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 200, "{reply}");
    let (status, _, reply) = put_json(dashboard.port, "/api/display-policy", &policy, &[("authorization", &auth)]);
    assert_eq!(status, 200, "{reply}");
    // The hook endpoints too.
    let hooks = serde_json::json!({ "agent": "claude-code" }).to_string();
    let (status, _, _) = post_json(dashboard.port, "/api/hooks/install", &hooks, &[("cookie", &cookie_header), ("origin", "https://evil.example"), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 403);
    let upload = serde_json::json!({ "name": ".env", "content": "A=1\n" }).to_string();
    let (status, _, _) = post_json(dashboard.port, "/api/secrets/import-content", &upload, &[("cookie", &cookie_header), ("origin", "https://evil.example"), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 403);
}

#[test]
fn agents_lists_all_seven_and_the_installed_one() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let cfg = dir.path().join("cfg");
    std::fs::create_dir_all(&home).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_veilbridge")).arg("--home").arg(&home).args(["agent", "install", "claude-code", "--config-dir"]).arg(&cfg).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    // An empty HOME, so the other agents cannot find the real user's hooks.
    let user_home = dir.path().join("user");
    std::fs::create_dir_all(&user_home).unwrap();
    // Empty system folders, so a machine with real system-wide hooks does not answer for the others.
    let sys = dir.path().join("sys");
    let managed = dir.path().join("managed");
    std::fs::create_dir_all(&sys).unwrap();
    std::fs::create_dir_all(&managed).unwrap();
    let dashboard = start_dashboard_with(&home, &[("HOME", user_home.to_str().unwrap()), ("CLAUDE_CONFIG_DIR", cfg.to_str().unwrap()), ("VEILBRIDGE_SYSTEM_DIR", sys.to_str().unwrap()), ("VEILBRIDGE_MANAGED_DIR", managed.to_str().unwrap())]);
    let auth = bearer(&dashboard.token);
    // The token and Host rules apply here too.
    let (status, _) = request(dashboard.port, "/api/agents", &[]);
    assert_eq!(status, 401);
    let (status, _) = request(dashboard.port, "/api/agents", &[("host", "evil.example"), ("authorization", &auth)]);
    assert_eq!(status, 403);
    let (status, body) = request(dashboard.port, "/api/agents", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let agents = v["agents"].as_array().unwrap();
    assert_eq!(agents.len(), 7, "{body}");
    let names: Vec<&str> = agents.iter().map(|a| a["agent"].as_str().unwrap()).collect();
    assert_eq!(names, ["claude-code", "codex", "gemini-cli", "copilot-cli", "cursor", "opencode", "omp"]);
    let installed = &agents[0];
    assert!(matches!(installed["layer"].as_str(), Some("user" | "managed")), "{installed}");
    for other in &agents[1..] {
        assert!(other["layer"].is_null(), "{other}");
        assert!(!other["problems"].as_array().unwrap().is_empty(), "{other}");
    }
}

#[test]
fn agents_report_whether_the_mcp_server_is_registered() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let claude_cfg = dir.path().join("claude");
    let codex_cfg = dir.path().join("codex");
    std::fs::create_dir_all(&home).unwrap();
    // Register Veilbridge's MCP server in fabricated config dirs: Claude Code's JSON
    // file and Codex's TOML.
    for (agent, cfg) in [("claude-code", &claude_cfg), ("codex", &codex_cfg)] {
        let o = Command::new(env!("CARGO_BIN_EXE_veilbridge")).arg("--home").arg(&home).args(["agent", "install", agent, "--config-dir"]).arg(cfg).output().unwrap();
        assert!(o.status.success(), "{agent}: {}", String::from_utf8_lossy(&o.stderr));
    }
    let user_home = dir.path().join("user");
    std::fs::create_dir_all(&user_home).unwrap();
    let dashboard = start_dashboard_with(
        &home,
        &[("HOME", user_home.to_str().unwrap()), ("CLAUDE_CONFIG_DIR", claude_cfg.to_str().unwrap()), ("CODEX_HOME", codex_cfg.to_str().unwrap())],
    );
    let auth = bearer(&dashboard.token);
    let mcp_of = |v: &serde_json::Value, agent: &str| v["agents"].as_array().unwrap().iter().find(|a| a["agent"] == agent).unwrap()["mcp"].as_bool();
    let (status, body) = request(dashboard.port, "/api/agents", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(mcp_of(&v, "claude-code"), Some(true), "{body}");
    assert_eq!(mcp_of(&v, "codex"), Some(true), "{body}");
    for agent in ["gemini-cli", "copilot-cli", "cursor", "opencode", "omp"] {
        assert_eq!(mcp_of(&v, agent), Some(false), "{agent}: {body}");
    }
    // Removing the registration flips the flag back.
    let o = Command::new(env!("CARGO_BIN_EXE_veilbridge")).arg("--home").arg(&home).args(["agent", "remove", "codex", "--config-dir"]).arg(&codex_cfg).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let (_, body) = request(dashboard.port, "/api/agents", &[("authorization", &auth)]);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(mcp_of(&v, "codex"), Some(false), "{body}");
}

#[test]
fn agents_report_their_folders_and_whether_an_env_var_moved_them() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let user_home = dir.path().join("user");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&user_home).unwrap();
    let paths_of = |v: &serde_json::Value, agent: &str| v["agents"].as_array().unwrap().iter().find(|a| a["agent"] == agent).unwrap()["paths"].clone();
    let all = |dashboard: &Dashboard| -> serde_json::Value {
        let auth = bearer(&dashboard.token);
        let (status, body) = request(dashboard.port, "/api/agents", &[("authorization", &auth)]);
        assert_eq!(status, 200, "{body}");
        serde_json::from_str(&body).unwrap()
    };

    // A plain environment: every path is the default under the (temp) HOME.
    let plain = start_dashboard_clean(&home, &[("HOME", user_home.to_str().unwrap())]);
    let v = all(&plain);
    let claude = paths_of(&v, "claude-code");
    assert_eq!(claude["config"]["path"], user_home.join(".claude").display().to_string(), "{claude}");
    assert_eq!(claude["settings"]["path"], user_home.join(".claude/settings.json").display().to_string(), "{claude}");
    assert_eq!(claude["mcp"]["path"], user_home.join(".claude.json").display().to_string(), "{claude}");
    assert_eq!(claude["instructions"]["path"], user_home.join(".claude/skills/veilbridge/SKILL.md").display().to_string(), "{claude}");
    for kind in ["config", "settings", "mcp", "instructions"] {
        assert_eq!(claude[kind]["source"], "default", "{kind}: {claude}");
    }
    assert_eq!(paths_of(&v, "codex")["config"]["path"], user_home.join(".codex").display().to_string());
    // Every agent answers all four kinds with an absolute path.
    for agent in v["agents"].as_array().unwrap() {
        for kind in ["config", "settings", "mcp", "instructions"] {
            let path = agent["paths"][kind]["path"].as_str().unwrap_or_else(|| panic!("{} {kind}: {agent}", agent["agent"]));
            assert!(path.starts_with('/'), "{} {kind}: {path}", agent["agent"]);
        }
    }

    // The variable moves the folder exactly as it would for a terminal command, and the
    // entry says where it came from.
    let cfg = dir.path().join("cfg");
    let xdg = dir.path().join("xdg");
    let custom = start_dashboard_clean(
        &home,
        &[("HOME", user_home.to_str().unwrap()), ("CLAUDE_CONFIG_DIR", cfg.to_str().unwrap()), ("XDG_CONFIG_HOME", xdg.to_str().unwrap())],
    );
    let v = all(&custom);
    let claude = paths_of(&v, "claude-code");
    assert_eq!(claude["config"]["path"], cfg.display().to_string(), "{claude}");
    assert_eq!(claude["settings"]["path"], cfg.join("settings.json").display().to_string(), "{claude}");
    assert_eq!(claude["mcp"]["path"], cfg.join(".claude.json").display().to_string(), "{claude}");
    assert_eq!(claude["instructions"]["path"], cfg.join("skills/veilbridge/SKILL.md").display().to_string(), "{claude}");
    for kind in ["config", "settings", "mcp", "instructions"] {
        assert_eq!(claude[kind]["source"], "env:CLAUDE_CONFIG_DIR", "{kind}: {claude}");
    }
    // OpenCode follows XDG_CONFIG_HOME, and the entry names that variable.
    let opencode = paths_of(&v, "opencode");
    assert_eq!(opencode["config"]["path"], xdg.join("opencode").display().to_string(), "{opencode}");
    assert_eq!(opencode["config"]["source"], "env:XDG_CONFIG_HOME", "{opencode}");
    // A variable another agent reads moves only that agent.
    assert_eq!(paths_of(&v, "codex")["config"]["source"], "default");
}

#[test]
fn activity_returns_the_log_tail_newest_first_and_is_empty_without_one() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    // The token and Host rules apply here too.
    let (status, _) = request(dashboard.port, "/api/activity", &[]);
    assert_eq!(status, 401);
    let (status, _) = request(dashboard.port, "/api/activity", &[("host", "evil.example"), ("authorization", &auth)]);
    assert_eq!(status, 403);
    // No log yet: an empty list.
    let (status, body) = request(dashboard.port, "/api/activity", &[("authorization", &auth)]);
    assert_eq!(status, 200);
    assert_eq!(body, r#"{"lines":[]}"#);
    // More than the byte window holds: only the newest 200 lines come back, newest first.
    let log: String = (0..10_000).map(|i| format!("{i} claude-code PreToolUse reason-{i}\n")).collect();
    std::fs::write(home.join("denials.log"), log).unwrap();
    let (_, body) = request(dashboard.port, "/api/activity", &[("authorization", &auth)]);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let lines = v["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 200, "{}", lines.len());
    assert_eq!(lines[0], "9999 claude-code PreToolUse reason-9999");
    assert_eq!(lines[199], "9800 claude-code PreToolUse reason-9800");
    // A single huge line is cut to the cap.
    let mut f = std::fs::OpenOptions::new().append(true).open(home.join("denials.log")).unwrap();
    f.write_all(format!("10000 codex Bash {}\n", "x".repeat(5000)).as_bytes()).unwrap();
    let (_, body) = request(dashboard.port, "/api/activity", &[("authorization", &auth)]);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["lines"][0].as_str().unwrap().chars().count(), 512);
}

#[test]
fn security_headers_are_on_every_response() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    for (path, headers) in [("/", vec![]), ("/api/status", vec![("authorization", auth.as_str())]), ("/api/status", vec![]), ("/api/nope", vec![])] {
        let (_, response_headers, _) = request_raw(dashboard.port, path, &headers);
        let h = response_headers.to_ascii_lowercase();
        assert!(h.contains("content-security-policy: default-src 'self'; script-src 'self'"), "{path}: {response_headers}");
        assert!(h.contains("frame-ancestors 'none'"), "{path}: {response_headers}");
        assert!(h.contains("x-content-type-options: nosniff"), "{path}: {response_headers}");
        assert!(h.contains("referrer-policy: no-referrer"), "{path}: {response_headers}");
    }
    // The Host refusal leaves with them too.
    let (status, headers, _) = request_raw(dashboard.port, "/", &[("host", "evil.example")]);
    assert_eq!(status, 403);
    assert!(headers.to_ascii_lowercase().contains("x-content-type-options: nosniff"), "{headers}");
}

#[test]
fn an_idle_session_expires_and_clears_the_cookie() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard_with(&home, &[("VEILBRIDGE_DASHBOARD_IDLE_SECS", "2")]);
    let (status, headers, body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{body}");
    let cookie = format!("vb_session={}", session_cookie(&headers).unwrap());
    // Each authenticated request slides the idle window: the second one is past the
    // original deadline and must still work.
    std::thread::sleep(Duration::from_millis(1200));
    let (status, _) = request(dashboard.port, "/api/session", &[("cookie", &cookie)]);
    assert_eq!(status, 200);
    std::thread::sleep(Duration::from_millis(1200));
    let (status, _) = request(dashboard.port, "/api/session", &[("cookie", &cookie)]);
    assert_eq!(status, 200, "the idle window must slide");
    // Idle past the window: 401, and the cookie is cleared.
    std::thread::sleep(Duration::from_millis(2200));
    let (status, headers, body) = request_raw(dashboard.port, "/api/session", &[("cookie", &cookie)]);
    assert_eq!(status, 401, "{body}");
    let h = headers.to_ascii_lowercase();
    assert!(h.contains("set-cookie: vb_session=;") && h.contains("max-age=0"), "{headers}");
}

#[test]
fn a_session_ends_at_its_absolute_lifetime() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard_with(&home, &[("VEILBRIDGE_DASHBOARD_MAX_SECS", "2")]);
    let (status, headers, body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{body}");
    let cookie = format!("vb_session={}", session_cookie(&headers).unwrap());
    std::thread::sleep(Duration::from_millis(1200));
    let (status, _) = request(dashboard.port, "/api/session", &[("cookie", &cookie)]);
    assert_eq!(status, 200);
    // Active a moment ago, but past the absolute maximum since creation.
    std::thread::sleep(Duration::from_millis(1200));
    let (status, _, body) = request_raw(dashboard.port, "/api/session", &[("cookie", &cookie)]);
    assert_eq!(status, 401, "{body}");
}

#[test]
fn the_launch_token_exchanges_once_and_expires() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let exchange = |port: u16, token: &str| post_json(port, "/api/session/exchange", &serde_json::json!({ "token": token }).to_string(), &[]);
    // The launch token is not a bearer: the page exchanges it instead.
    let launch_bearer = bearer(&dashboard.launch);
    let (status, _) = request(dashboard.port, "/api/status", &[("authorization", &launch_bearer)]);
    assert_eq!(status, 401);
    // A wrong token is refused without burning the real one.
    let (status, _, _) = exchange(dashboard.port, &"0".repeat(64));
    assert_eq!(status, 401);
    let (status, headers, body) = exchange(dashboard.port, &dashboard.launch);
    assert_eq!(status, 200, "{body}");
    let csrf = csrf_of(&body);
    assert_eq!(csrf.len(), 64);
    let cookie = format!("vb_session={}", session_cookie(&headers).expect("exchange sets the session cookie"));
    let (status, _) = request(dashboard.port, "/api/session", &[("cookie", &cookie)]);
    assert_eq!(status, 200);
    // Single use.
    let (status, _, _) = exchange(dashboard.port, &dashboard.launch);
    assert_eq!(status, 401);
    // And it expires: a fresh dashboard with a one-second launch token.
    let second = start_dashboard_with(&home, &[("VEILBRIDGE_DASHBOARD_LAUNCH_SECS", "1")]);
    std::thread::sleep(Duration::from_millis(1300));
    let (status, _, _) = exchange(second.port, &second.launch);
    assert_eq!(status, 401);
}

#[test]
fn setup_needs_a_credential_from_the_terminal() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let setup = serde_json::json!({ "name": "Ada", "email": "ada@example.com", "password": "correct horse battery" }).to_string();
    // Another local process has neither the launch token nor the bearer: it cannot
    // claim the one account.
    let (status, _, reply) = post_json(dashboard.port, "/api/setup", &setup, &[]);
    assert_eq!(status, 401, "{reply}");
    assert!(!home.join("dashboard-account.json").exists(), "a refused setup wrote the account");
    // A wrong launch token mints no session either.
    let (status, _, _) = post_json(dashboard.port, "/api/session/exchange", &serde_json::json!({ "token": "0".repeat(64) }).to_string(), &[]);
    assert_eq!(status, 401);
    // The launch token from the printed URL exchanges for the session setup accepts.
    let (status, headers, body) = post_json(dashboard.port, "/api/session/exchange", &serde_json::json!({ "token": dashboard.launch }).to_string(), &[]);
    assert_eq!(status, 200, "{body}");
    let cookie = format!("vb_session={}", session_cookie(&headers).expect("exchange sets the session cookie"));
    let csrf = csrf_of(&body);
    let origin = format!("http://127.0.0.1:{}", dashboard.port);
    // A cookie write still needs the same-origin signal and the CSRF token...
    let (status, _, _) = post_json(dashboard.port, "/api/setup", &setup, &[("cookie", &cookie), ("origin", &origin)]);
    assert_eq!(status, 403);
    // ...and with them the account is created and signed in.
    let (status, _, body) = post_json(dashboard.port, "/api/setup", &setup, &[("cookie", &cookie), ("origin", &origin), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 201, "{body}");
    assert!(home.join("dashboard-account.json").exists());
}

#[test]
fn audit_merges_the_auth_and_denial_logs_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    let audit = |query: &str| request(dashboard.port, &format!("/api/audit{query}"), &[("authorization", &auth)]);
    let (status, body) = audit("");
    assert_eq!(status, 200);
    assert_eq!(body, r#"{"lines":[]}"#);
    // Real auth events land in the log, without a password or a token.
    let (status, headers, setup_body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{setup_body}");
    let cookie = format!("vb_session={}", session_cookie(&headers).unwrap());
    let csrf = csrf_of(&setup_body);
    let origin = format!("http://127.0.0.1:{}", dashboard.port);
    let (status, _, _) = login(dashboard.port, "ada@example.com", "correct horse battery");
    assert_eq!(status, 200);
    let (status, _, _) = post_json(dashboard.port, "/api/logout", "", &[("cookie", &cookie), ("origin", &origin), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 200);
    let log = std::fs::read_to_string(home.join("auth.log")).unwrap();
    for event in ["setup", "login ok", "logout"] {
        assert!(log.lines().any(|l| l.ends_with(event)), "{event} missing: {log}");
    }
    assert!(!log.contains("correct horse battery") && !log.contains(&dashboard.token) && !log.contains(&cookie[10..]), "the audit log holds a secret: {log}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(home.join("auth.log")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    // A merged view of both logs, newest first, cut to the limit.
    std::fs::write(home.join("auth.log"), "1000 setup\n3000 logout\n").unwrap();
    std::fs::write(home.join("denials.log"), "2000 claude-code PreToolUse blocked a tool\n").unwrap();
    let (_, body) = audit("");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["lines"], serde_json::json!(["3000 logout", "2000 claude-code PreToolUse blocked a tool", "1000 setup"]));
    let (_, body) = audit("?limit=2");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["lines"], serde_json::json!(["3000 logout", "2000 claude-code PreToolUse blocked a tool"]));
    let (status, _) = audit("?limit=0");
    assert_eq!(status, 400);
}

#[test]
fn hooks_repair_reinstalls_the_agent() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let cfg = dir.path().join("cfg");
    std::fs::create_dir_all(&home).unwrap();
    let dashboard = start_dashboard_with(&home, &[("CLAUDE_CONFIG_DIR", cfg.to_str().unwrap())]);
    let auth = bearer(&dashboard.token);
    let (status, _, body) = post_json(dashboard.port, "/api/hooks/install", &serde_json::json!({ "agent": "claude-code" }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    // Break one event's entry, as a drifting install would.
    let file = cfg.join("settings.json");
    let mut settings: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    settings["hooks"].as_object_mut().unwrap().remove("PostToolUse");
    std::fs::write(&file, settings.to_string()).unwrap();
    let (status, _, body) = post_json(dashboard.port, "/api/hooks/repair", &serde_json::json!({ "agent": "claude-code" }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(v["hooked"].as_u64().unwrap() > 0, "{body}");
    let repaired: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert!(repaired["hooks"]["PostToolUse"].is_array(), "the missing event was not restored");
    // The same refusals as install.
    let (status, _, _) = post_json(dashboard.port, "/api/hooks/repair", &serde_json::json!({ "agent": "bogus" }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 400);
    let (status, _, _) = post_json(dashboard.port, "/api/hooks/repair", &serde_json::json!({ "agent": "claude-code", "managed": true }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 403);
}

#[test]
fn an_uploaded_credential_file_is_imported_and_the_temp_file_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let _daemon = fake_daemon(&home);
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    let left_behind = |home: &Path| -> Vec<String> {
        std::fs::read_dir(home).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("import-")).collect()
    };
    assert!(left_behind(&home).is_empty());
    let content = "APP_ENV=production\nOPENAI_API_KEY=sk-upload-marker-value\n";
    let upload = serde_json::json!({ "name": ".env", "content": content }).to_string();
    let (status, _, reply) = post_json(dashboard.port, "/api/secrets/import-content", &upload, &[("authorization", &auth)]);
    assert_eq!(status, 200, "{reply}");
    let v: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(v["entries"], 2);
    assert_eq!(v["secrets"], 1);
    assert!(!reply.contains("sk-upload-marker-value") && !reply.contains("OPENAI_API_KEY="), "the content came back: {reply}");
    // The scratch file is gone, and the home holds nothing new.
    assert!(left_behind(&home).is_empty(), "{:?}", left_behind(&home));
    // A name the registry does not know: the daemon refuses it, as a 400.
    let unknown = serde_json::json!({ "name": "notes.txt", "content": content }).to_string();
    let (status, _, reply) = post_json(dashboard.port, "/api/secrets/import-content", &unknown, &[("authorization", &auth)]);
    assert_eq!(status, 400, "{reply}");
    // A path, not a file name.
    let path = serde_json::json!({ "name": "../.env", "content": content }).to_string();
    let (status, _, _) = post_json(dashboard.port, "/api/secrets/import-content", &path, &[("authorization", &auth)]);
    assert_eq!(status, 400);
    // Too much content is refused before anything is written.
    let big = serde_json::json!({ "name": ".env", "content": "x".repeat(1024 * 1024 + 1) }).to_string();
    let (status, _, _) = post_json(dashboard.port, "/api/secrets/import-content", &big, &[("authorization", &auth)]);
    assert_eq!(status, 413);
    assert!(left_behind(&home).is_empty(), "{:?}", left_behind(&home));
}

#[test]
fn doctor_returns_structured_lines_to_the_dashboard_and_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let user_home = dir.path().join("user");
    let bin = dir.path().join("bin"); // an empty PATH: no agent programs
    std::fs::create_dir_all(&user_home).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(&home).unwrap();
    }
    let env = [("HOME", user_home.to_str().unwrap()), ("PATH", bin.to_str().unwrap())];
    let dashboard = start_dashboard_with(&home, &env);
    // The token rules apply.
    let (status, _) = request(dashboard.port, "/api/doctor", &[]);
    assert_eq!(status, 401);
    let auth = bearer(&dashboard.token);
    let (status, body) = request(dashboard.port, "/api/doctor", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    let lines = v["lines"].as_array().unwrap();
    let find = |what: &str| lines.iter().find(|l| l["what"] == what).unwrap_or_else(|| panic!("no {what} line: {body}")).clone();
    // The home folder is fine, the daemon is not running: at least one ok and one problem.
    assert_eq!(find("home folder")["level"], "ok", "{body}");
    assert_eq!(find("daemon")["level"], "problem", "{body}");
    assert!(lines.iter().any(|l| l["level"] == "ok"), "{body}");
    assert!(lines.iter().any(|l| l["level"] == "problem"), "{body}");
    for l in lines {
        assert!(l["what"].is_string() && l["detail"].is_string(), "{l}");
        assert!(l["fix"].is_string() || l["fix"].is_null(), "{l}");
    }
    // The CLI renders exactly the same lines (one helper, the same environment).
    let cli = common::vb(&home).arg("doctor").env("HOME", env[0].1).env("PATH", env[1].1).output().unwrap();
    let typed: Vec<veilbridge::doctor::Line> = lines
        .iter()
        .map(|l| veilbridge::doctor::Line {
            level: match l["level"].as_str().unwrap() {
                "ok" => veilbridge::doctor::Level::Ok,
                "warn" => veilbridge::doctor::Level::Warn,
                "problem" => veilbridge::doctor::Level::Problem,
                _ => veilbridge::doctor::Level::Info,
            },
            what: l["what"].as_str().unwrap().to_string(),
            detail: l["detail"].as_str().unwrap().to_string(),
            fix: l["fix"].as_str().map(str::to_string),
        })
        .collect();
    let (expected, bad) = veilbridge::doctor::render(&typed);
    assert!(bad, "the daemon is down, so there is a problem");
    assert_eq!(cli.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&cli.stdout), expected);
}

#[test]
fn settings_reports_and_manages_the_boot_service() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let user_home = dir.path().join("user");
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&user_home).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let unit = if cfg!(target_os = "macos") {
        user_home.join("Library/LaunchAgents/dev.veilbridge.daemon.plist")
    } else {
        user_home.join(".config/systemd/user/veilbridge.service")
    };
    // Fake service managers: they say the unit is active only while its file exists.
    let fake = |name: &str, body: &str| {
        let p = bin.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    fake("id", "echo 501");
    fake("systemctl", &format!("case \"$*\" in *is-active*) [ -f '{}' ] && echo active || echo inactive ;; *) exit 0 ;; esac", unit.display()));
    fake("launchctl", &format!("case \"$1\" in print) [ -f '{}' ] && exit 0 || exit 1 ;; *) exit 0 ;; esac", unit.display()));
    let xdg = user_home.join(".config");
    let env = [
        ("HOME", user_home.to_str().unwrap()),
        ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ("PATH", bin.to_str().unwrap()),
    ];
    let dashboard = start_dashboard_with(&home, &env);
    let auth = bearer(&dashboard.token);
    let settings = || -> serde_json::Value {
        let (status, body) = request(dashboard.port, "/api/settings", &[("authorization", &auth)]);
        assert_eq!(status, 200, "{body}");
        serde_json::from_str(&body).unwrap()
    };
    let v = settings();
    assert_eq!(v["home"], std::fs::canonicalize(&home).unwrap().display().to_string());
    let cli = Command::new(env!("CARGO_BIN_EXE_veilbridge")).arg("--version").output().unwrap();
    assert_eq!(v["version"], String::from_utf8_lossy(&cli.stdout).split_whitespace().nth(1).unwrap());
    let manager = if cfg!(target_os = "macos") { "launchd" } else { "systemd" };
    assert_eq!(v["service"]["manager"], manager);
    assert_eq!(v["service"]["installed"], false);
    assert_eq!(v["service"]["active"], false, "the fake manager is askable and says inactive: {v}");
    // Install writes the unit, and the status reflects it.
    let (status, _, body) = post_json(dashboard.port, "/api/service/install", "", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["installed"], true, "{v}");
    assert_eq!(v["active"], true, "{v}");
    assert!(unit.exists(), "no unit at {}", unit.display());
    // A manager that cannot be asked yields active: null, not an error.
    for name in ["systemctl", "launchctl", "id"] {
        let _ = std::fs::remove_file(bin.join(name));
    }
    let v = settings();
    assert_eq!(v["service"]["installed"], true, "{v}");
    assert!(v["service"]["active"].is_null(), "{v}");
    // Uninstall removes it again.
    let (status, _, body) = post_json(dashboard.port, "/api/service/uninstall", "", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["installed"], false, "{v}");
    assert!(!unit.exists());
    // Cookie writes need a same-origin signal and the CSRF token.
    let (status, headers, setup) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{setup}");
    let cookie = format!("vb_session={}", session_cookie(&headers).unwrap());
    let csrf = csrf_of(&setup);
    let (status, _, _) = post_json(dashboard.port, "/api/service/install", "", &[("cookie", &cookie), ("origin", "https://evil.example"), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 403);
    let origin = format!("http://127.0.0.1:{}", dashboard.port);
    let (status, _, _) = post_json(dashboard.port, "/api/service/install", "", &[("cookie", &cookie), ("origin", &origin)]);
    assert_eq!(status, 403, "the CSRF token is required too");
}

#[test]
fn secret_remove_is_guarded_validated_and_proxied() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _daemon = fake_daemon(&home);
    let dashboard = start_dashboard(&home);

    // No credential: the guard answers before the handler.
    let remove = serde_json::json!({ "name": "OPENAI_API_KEY" }).to_string();
    let (status, _, body) = post_json(dashboard.port, "/api/secrets/remove", &remove, &[]);
    assert_eq!(status, 401, "{body}");

    // A cookie session needs the same-origin signal and its CSRF token.
    let (status, headers, body) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{body}");
    let cookie_header = format!("vb_session={}", session_cookie(&headers).unwrap());
    let csrf = csrf_of(&body);
    let origin = format!("http://127.0.0.1:{}", dashboard.port);
    let (status, _, reply) = post_json(dashboard.port, "/api/secrets/remove", &remove, &[("cookie", &cookie_header), ("origin", &origin)]);
    assert_eq!(status, 403, "{reply}");
    assert!(reply.contains("CSRF"), "{reply}");
    let (status, _, _) =
        post_json(dashboard.port, "/api/secrets/remove", &remove, &[("cookie", &cookie_header), ("origin", &origin), ("x-vb-csrf", &"0".repeat(64))]);
    assert_eq!(status, 403);

    // The bearer token needs no origin or CSRF; the content type and the name are checked here.
    let auth = bearer(&dashboard.token);
    let (status, _, _) = send(dashboard.port, "POST", "/api/secrets/remove", &[("authorization", &auth)], &remove);
    assert_eq!(status, 415);
    let (status, _, reply) =
        post_json(dashboard.port, "/api/secrets/remove", &serde_json::json!({ "name": "  " }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 400, "{reply}");
    // A daemon refusal keeps its code's status and message.
    let (status, _, reply) =
        post_json(dashboard.port, "/api/secrets/remove", &serde_json::json!({ "name": "NOPE" }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 404, "{reply}");
    assert!(reply.contains("no secret named"), "{reply}");

    // Happy path through a cookie write, and the next list no longer has it.
    let (status, _, reply) =
        post_json(dashboard.port, "/api/secrets/remove", &remove, &[("cookie", &cookie_header), ("origin", &origin), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 200, "{reply}");
    let v: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert_eq!((v["name"].as_str(), v["removed"].as_bool()), (Some("OPENAI_API_KEY"), Some(true)));
    let (status, body) = request(dashboard.port, "/api/secrets", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["secrets"].as_array().unwrap().len(), 0, "{body}");
}

#[test]
fn approvals_are_listed_and_decided_through_the_dashboard_api() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _daemon = fake_daemon(&home);
    // The key the daemon writes into its sealed home; the dashboard reads it to approve.
    std::fs::write(home.join("approvals.key"), "dashboard-test-capability").unwrap();
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);

    // Unauthenticated reads are refused.
    let (status, _) = request(dashboard.port, "/api/approvals", &[]);
    assert_eq!(status, 401);

    let (status, body) = request(dashboard.port, "/api/approvals", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["approvals"][0]["id"], 7, "{body}");
    assert_eq!(v["approvals"][0]["status"], "pending", "{body}");
    assert_eq!(v["approvals"][0]["command"], "/bin/sh -c echo <S1>", "{body}");

    // The body must be JSON, and the request id must exist.
    let (status, _, _) = send(dashboard.port, "POST", "/api/approvals/decide", &[("authorization", &auth)], "approve=7");
    assert_eq!(status, 415);
    let (status, _, reply) = post_json(dashboard.port, "/api/approvals/decide", &serde_json::json!({ "id": 99, "approve": true }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 404, "{reply}");

    // Approving changes the state the list reports.
    let (status, _, reply) = post_json(dashboard.port, "/api/approvals/decide", &serde_json::json!({ "id": 7, "approve": true }).to_string(), &[("authorization", &auth)]);
    assert_eq!(status, 200, "{reply}");
    let v: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert_eq!((v["id"].as_u64(), v["status"].as_str()), (Some(7), Some("approved")));
    let (status, body) = request(dashboard.port, "/api/approvals", &[("authorization", &auth)]);
    assert_eq!(status, 200, "{body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["approvals"][0]["status"], "approved", "{body}");
}

#[test]
fn display_api_is_guarded_and_proxied_to_the_display_path() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _daemon = fake_daemon(&home);
    let dashboard = start_dashboard(&home);
    let auth = bearer(&dashboard.token);
    let body = serde_json::json!({ "text": "mail user-1@vb.invalid", "session": "s1" }).to_string();

    let (status, _, _) = post_json(dashboard.port, "/api/display", &body, &[]);
    assert_eq!(status, 401);
    let (status, _, _) = send(dashboard.port, "POST", "/api/display", &[("authorization", &auth)], &body);
    assert_eq!(status, 415);
    let (status, _, reply) = post_json(dashboard.port, "/api/display", &body, &[("authorization", &auth)]);
    assert_eq!(status, 200, "{reply}");
    let v: serde_json::Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(v["text"], "mail user-1@vb.invalid restored", "{reply}");
    assert_eq!(v["restored"], 1, "{reply}");
    // A cookie write needs the same-origin signal and CSRF token like every other write.
    let (status, headers, setup) = setup_account(&dashboard, "Ada", "ada@example.com", "correct horse battery");
    assert_eq!(status, 201, "{setup}");
    let cookie = format!("vb_session={}", session_cookie(&headers).unwrap());
    let csrf = csrf_of(&setup);
    let origin = format!("http://127.0.0.1:{}", dashboard.port);
    let (status, _, _) = post_json(dashboard.port, "/api/display", &body, &[("cookie", &cookie), ("origin", &origin)]);
    assert_eq!(status, 403);
    let (status, _, _) = post_json(dashboard.port, "/api/display", &body, &[("cookie", &cookie), ("origin", &origin), ("x-vb-csrf", &csrf)]);
    assert_eq!(status, 200);
}

#[test]
fn mcp_and_instructions_are_switched_from_the_dashboard_and_terminal_changes_show() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let cfg = dir.path().join("cfg");
    let user_home = dir.path().join("user");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&user_home).unwrap();
    let envs = [("HOME", user_home.to_str().unwrap()), ("CLAUDE_CONFIG_DIR", cfg.to_str().unwrap())];
    let dashboard = start_dashboard_with(&home, &envs);
    let auth = bearer(&dashboard.token);
    let get = |path: &str| -> serde_json::Value {
        let (status, body) = request(dashboard.port, path, &[("authorization", &auth)]);
        assert_eq!(status, 200, "{body}");
        serde_json::from_str(&body).unwrap()
    };
    let claude = || get("/api/agents")["agents"].as_array().unwrap().iter().find(|a| a["agent"] == "claude-code").unwrap().clone();
    let revision = || get("/api/changes")["revision"].as_str().unwrap().to_string();
    let post = |path: &str| {
        let (status, _, body) = post_json(dashboard.port, path, &serde_json::json!({ "agent": "claude-code" }).to_string(), &[("authorization", &auth)]);
        assert_eq!(status, 200, "{body}");
    };

    // Nothing changed, so the number stays.
    let before = revision();
    assert_eq!(revision(), before);
    for (kind, field) in [("mcp", "mcp"), ("instructions", "instructions")] {
        assert_eq!(claude()[field], false);
        let before = revision();
        post(&format!("/api/{kind}/install"));
        assert_eq!(claude()[field], true, "{kind}");
        assert_ne!(revision(), before, "{kind}");
        post(&format!("/api/{kind}/uninstall"));
        assert_eq!(claude()[field], false, "{kind}");
    }
    // A change made in the terminal moves it too.
    let before = revision();
    let mut cli = common::vb(&home);
    cli.args(["agent", "install", "claude-code"]);
    for (name, value) in envs {
        cli.env(name, value);
    }
    assert!(cli.output().unwrap().status.success());
    assert_ne!(revision(), before);
    assert_eq!(claude()["mcp"], true);
    // And the endpoint needs a credential like every other.
    assert_eq!(request(dashboard.port, "/api/changes", &[]).0, 401);
}
