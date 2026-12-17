//! The local web dashboard: a loopback-only page and API over the daemon's state.
//!
//! Every `/api/*` request needs the bearer token printed (once, in the URL) when the
//! dashboard starts; the page itself is open. The Host header must name this machine,
//! so a page that rebinds DNS to 127.0.0.1 cannot reach the API. Secret values never
//! pass through here: the daemon does not return them.

use std::collections::HashSet;
use std::fmt;
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use axum::body::Bytes;
use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use vb_ipc::{Body as IpcBody, Client, DiscoverData, SanitizeData, ScanData, SecretAddData, SecretImportData, SecretListData, StatusData};

pub struct DashboardConfig {
    pub port: u16,
    pub home: PathBuf,
    pub open: bool,
}

struct AppState {
    token: String,
    port: u16,
    home: PathBuf,
    daemon: Mutex<Option<Client>>,
    /// Live session tokens, in memory only: a restart logs everyone out.
    sessions: Mutex<HashSet<String>>,
    /// Failed logins since the last success, for the growing delay.
    login_failures: Mutex<u32>,
}

impl fmt::Debug for AppState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppState")
            .field("token", &"[hidden]")
            .field("port", &self.port)
            .field("home", &self.home)
            .field("daemon", &"[hidden]")
            .field("sessions", &"[hidden]")
            .field("login_failures", &self.login_failures.lock().map(|n| *n).unwrap_or(0))
            .finish()
    }
}

pub fn run(config: DashboardConfig) -> Result<()> {
    let token = random_token()?;
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", config.port)).await.context("binding the dashboard")?;
        let port = listener.local_addr()?.port();
        let url = format!("http://127.0.0.1:{port}/#token={token}");
        // The token is printed here, in the URL, and nowhere else: never in a log or an error.
        println!("veilbridge serve dashboard listening on 127.0.0.1:{port}");
        println!("{url}");
        if config.open {
            open_browser(&url);
        }
        let state = Arc::new(AppState {
            token,
            port,
            home: config.home,
            daemon: Mutex::new(None),
            sessions: Mutex::new(HashSet::new()),
            login_failures: Mutex::new(0),
        });
        let app = Router::new()
            .route("/api/status", get(api_status))
            .route("/api/secrets", get(api_secrets))
            .route("/api/activity", get(api_activity))
            .route("/api/agents", get(api_agents))
            .route("/api/setup", post(api_setup))
            .route("/api/login", post(api_login))
            .route("/api/logout", post(api_logout))
            .route("/api/session", get(api_session))
            .route("/api/secrets/add", post(api_secret_add))
            .route("/api/secrets/import", post(api_secret_import))
            .route("/api/discover", get(api_discover))
            .route("/api/display-policy", get(api_display_policy).put(api_set_display_policy))
            .route("/api/scan", post(api_scan))
            .route("/api/sanitize", post(api_sanitize))
            .route("/api/account/password", put(api_change_password))
            .route("/api/hooks/install", post(api_hooks_install))
            .route("/api/hooks/uninstall", post(api_hooks_uninstall))
            .fallback(index)
            .layer(middleware::from_fn_with_state(state.clone(), guard))
            .with_state(state);
        axum::serve(listener, app).await?;
        Ok(())
    })
}

/// `n` random bytes from the OS.
fn random_bytes(n: usize) -> Result<Vec<u8>> {
    // shortcut: the OS random device directly; add getrandom if this must run off Unix.
    let mut raw = vec![0u8; n];
    std::fs::File::open("/dev/urandom").context("no OS random source")?.read_exact(&mut raw).context("no OS random source")?;
    Ok(raw)
}

/// 32 random bytes as hex: the bearer token, and each session token.
fn random_token() -> Result<String> {
    Ok(random_bytes(32)?.iter().map(|b| format!("{b:02x}")).collect())
}

/// Open `url` in the browser, best effort: `open` on macOS, `xdg-open` elsewhere. Only
/// from a terminal, so a piped run (tests, scripts) never pops one up, and with no
/// opener installed it just prints.
pub fn open_browser(url: &str) {
    if !std::io::stderr().is_terminal() {
        return;
    }
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = Command::new(opener).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// Refuse any Host but this machine's (a DNS-rebinding guard), then require either the
/// bearer token or a session cookie on the API. First setup, login and the session probe
/// are open: they exist precisely for callers who have no credential yet.
async fn guard(State(state): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if host != format!("127.0.0.1:{}", state.port) && host != format!("localhost:{}", state.port) {
        return error(StatusCode::FORBIDDEN, "forbidden");
    }
    if req.uri().path().starts_with("/api/") {
        let open = matches!(req.uri().path(), "/api/setup" | "/api/login" | "/api/session");
        let bearer = bearer_matches(req.headers(), &state.token);
        let session = session_matches(req.headers(), &state);
        if !open && !bearer && !session {
            return error(StatusCode::UNAUTHORIZED, "unauthorized");
        }
        // A browser attaches the session cookie by itself, so a cookie-authenticated
        // write must prove it came from our own page. The bearer token is never
        // attached automatically, so it needs no such proof.
        let write = req.method() == Method::POST || req.method() == Method::PUT;
        if write && !bearer && session && !same_origin(req.headers(), state.port) {
            return error(StatusCode::FORBIDDEN, "cross-origin request refused");
        }
    }
    next.run(req).await
}

/// The request came from the dashboard's own page: an Origin naming this server or,
/// when the browser sent none, a Sec-Fetch-Site that cannot be another site.
fn same_origin(headers: &HeaderMap, port: u16) -> bool {
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        return origin == format!("http://127.0.0.1:{port}") || origin == format!("http://localhost:{port}");
    }
    matches!(headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()), Some("same-origin" | "none"))
}

fn bearer_matches(headers: &HeaderMap, token: &str) -> bool {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split_once(' '))
        .is_some_and(|(scheme, given)| scheme.eq_ignore_ascii_case("bearer") && token_matches(given.trim(), token))
}

fn token_matches(given: &str, expected: &str) -> bool {
    // No early exit on the first differing byte.
    given.len() == expected.len() && given.bytes().zip(expected.bytes()).fold(0, |acc, (a, b)| acc | (a ^ b)) == 0
}

const SESSION_COOKIE: &str = "vb_session";

/// The agents whose hooks Veilbridge knows, in the order the dashboard lists them.
const AGENTS: [&str; 7] = ["claude-code", "codex", "gemini-cli", "copilot-cli", "cursor", "opencode", "omp"];

fn session_cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .filter_map(|c| c.trim().split_once('='))
        .find(|(name, _)| *name == SESSION_COOKIE)
        .map(|(_, value)| value)
}

fn session_matches(headers: &HeaderMap, state: &AppState) -> bool {
    let Some(token) = session_cookie(headers) else { return false };
    state.sessions.lock().map(|s| s.contains(token)).unwrap_or(false)
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(serde_json::json!({ "error": message }))).into_response()
}

async fn api_status(State(state): State<Arc<AppState>>) -> Response {
    proxy::<StatusData>(state, IpcBody::Status).await
}

async fn api_secrets(State(state): State<Arc<AppState>>) -> Response {
    proxy::<SecretListData>(state, IpcBody::SecretList).await
}

/// The dashboard's one account, in <home>/dashboard-account.json (mode 0600). It is
/// sealed from the agent like the key and the vault.
#[derive(Clone, Serialize, Deserialize)]
struct Account {
    name: String,
    email: String,
    password_hash: String,
}

impl fmt::Debug for Account {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Account").field("name", &self.name).field("email", &self.email).field("password_hash", &"[hidden]").finish()
    }
}

pub(crate) const ACCOUNT_FILE: &str = "dashboard-account.json";

fn account_path(home: &Path) -> PathBuf {
    home.join(ACCOUNT_FILE)
}

fn load_account(home: &Path) -> Option<Account> {
    serde_json::from_str(&std::fs::read_to_string(account_path(home)).ok()?).ok()
}

/// Write the account file atomically: a temp file with the final mode, then a rename.
fn save_account(home: &Path, account: &Account) -> Result<()> {
    write_private(&account_path(home), &serde_json::to_vec_pretty(account)?)
}

/// Write `contents` to `path` atomically and privately: a temp file with mode 0600, then
/// a rename. A failure leaves the old file in place.
fn write_private(path: &Path, contents: &[u8]) -> Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    file.write_all(contents)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::encode_b64(&random_bytes(16)?).map_err(|e| anyhow::anyhow!("cannot make a salt: {e}"))?;
    Argon2::default().hash_password(password.as_bytes(), &salt).map(|h| h.to_string()).map_err(|e| anyhow::anyhow!("cannot hash the password: {e}"))
}

fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).ok().is_some_and(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
}

/// One @ and a dot in the domain: enough to catch typos, not an RFC check.
fn valid_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else { return false };
    !local.is_empty() && !domain.contains('@') && domain.contains('.')
}

/// Refuse a body a cross-site HTML form could have sent (browsers label those
/// text/plain, urlencoded or multipart), so setup and login cannot be driven by one.
fn is_json(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|t| t.trim().eq_ignore_ascii_case("application/json"))
}

#[derive(Deserialize)]
struct SetupRequest {
    name: String,
    email: String,
    password: String,
}

#[derive(Deserialize)]
struct LoginRequest {
    email: String,
    password: String,
}

/// First setup: create the one account and sign it in, so registration lands in the
/// console instead of bouncing to the login page.
async fn api_setup(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<SetupRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return error(StatusCode::BAD_REQUEST, "name must be 1 to 100 characters");
    }
    let email = req.email.trim();
    if !valid_email(email) {
        return error(StatusCode::BAD_REQUEST, "email must have one @ and a dot in its domain");
    }
    if !(8..=1024).contains(&req.password.chars().count()) {
        return error(StatusCode::BAD_REQUEST, "password must be 8 to 1024 characters");
    }
    if load_account(&state.home).is_some() {
        return error(StatusCode::CONFLICT, "an account already exists");
    }
    let password = req.password;
    let Ok(Ok(hash)) = tokio::task::spawn_blocking(move || hash_password(&password)).await else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "internal error");
    };
    let account = Account { name: name.to_string(), email: email.to_string(), password_hash: hash };
    if save_account(&state.home, &account).is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "could not save the account");
    }
    session_response(&state, &account, StatusCode::CREATED)
}

/// Log in and set the session cookie. Unknown email and wrong password look the same.
async fn api_login(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<LoginRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    let account = load_account(&state.home);
    // Verify even when the email is unknown (against the real hash, when there is one),
    // so the argon2 cost does not tell the two cases apart.
    let hash = account.as_ref().map(|a| a.password_hash.clone()).unwrap_or_default();
    let password = req.password;
    let verified = if hash.is_empty() {
        false
    } else {
        tokio::task::spawn_blocking(move || verify_password(&password, &hash)).await.unwrap_or(false)
    };
    let email_matches = account.as_ref().is_some_and(|a| a.email.eq_ignore_ascii_case(req.email.trim()));
    if !(verified && email_matches) {
        let failures = {
            let mut f = state.login_failures.lock().unwrap_or_else(|e| e.into_inner());
            *f = f.saturating_add(1);
            *f
        };
        // A light, growing delay on top of argon2, capped so a user is not locked out long.
        tokio::time::sleep(Duration::from_millis(200 * u64::from(failures.min(5)))).await;
        return error(StatusCode::UNAUTHORIZED, "invalid email or password");
    }
    *state.login_failures.lock().unwrap_or_else(|e| e.into_inner()) = 0;
    session_response(&state, account.as_ref().expect("verified only with an account"), StatusCode::OK)
}

/// The body and the session cookie shared by login and first setup.
fn session_response(state: &AppState, account: &Account, status: StatusCode) -> Response {
    let Ok(token) = random_token() else { return error(StatusCode::INTERNAL_SERVER_ERROR, "internal error") };
    state.sessions.lock().unwrap_or_else(|e| e.into_inner()).insert(token.clone());
    let mut response = (status, Json(serde_json::json!({ "registered": true, "authenticated": true, "name": account.name }))).into_response();
    // No `Secure`: the dashboard is plain HTTP on loopback, and a Secure cookie would
    // never be sent back. SameSite=Strict keeps other sites from riding the session.
    let cookie = format!("{SESSION_COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/");
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

async fn api_logout(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Some(token) = session_cookie(&headers) {
        state.sessions.lock().unwrap_or_else(|e| e.into_inner()).remove(token);
    }
    let mut response = Json(serde_json::json!({ "ok": true })).into_response();
    response.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_static("vb_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0"));
    response
}

/// The SPA's probe. `authenticated` means a session cookie: the bearer token is a
/// credential for tools and the launcher URL, not a signed-in person.
async fn api_session(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let account = load_account(&state.home);
    let authenticated = session_matches(&headers, &state);
    let name = if authenticated { account.as_ref().map(|a| a.name.clone()) } else { None };
    let email = if authenticated { account.as_ref().map(|a| a.email.clone()) } else { None };
    Json(serde_json::json!({ "registered": account.is_some(), "authenticated": authenticated, "name": name, "email": email })).into_response()
}

#[derive(Deserialize)]
struct AddSecretRequest {
    name: String,
    class: String,
    value: String,
}

#[derive(Deserialize)]
struct ImportSecretRequest {
    path: String,
}

#[derive(Deserialize)]
struct DiscoverQuery {
    dir: Option<String>,
    include_home: Option<String>,
}

#[derive(Deserialize)]
struct DisplayPolicyRequest {
    restore_in_responses: String,
}

/// Add a secret by value. The value goes to the daemon and is never echoed or logged.
async fn api_secret_add(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<AddSecretRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    if req.name.trim().is_empty() {
        return error(StatusCode::BAD_REQUEST, "name must not be empty");
    }
    if req.value.is_empty() {
        return error(StatusCode::BAD_REQUEST, "value must not be empty");
    }
    if !matches!(req.class.as_str(), "use_only" | "reversible" | "redact") {
        return error(StatusCode::BAD_REQUEST, "class must be use_only, reversible or redact");
    }
    match daemon_reply::<SecretAddData>(state, IpcBody::SecretAdd { name: req.name, value: req.value, class: req.class }).await {
        Ok(data) => Json(data).into_response(),
        Err(response) => response,
    }
}

/// Import one credential file the user named. The daemon reads it and never returns its
/// contents; a missing file is a 404 and a non-credential one a 400, from its own codes.
async fn api_secret_import(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<ImportSecretRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    if req.path.trim().is_empty() {
        return error(StatusCode::BAD_REQUEST, "path must not be empty");
    }
    match daemon_reply::<SecretImportData>(state, IpcBody::SecretImport { path: req.path }).await {
        Ok(data) => Json(data).into_response(),
        Err(response) => response,
    }
}

/// List credential files under a folder (the process's own by default) without reading
/// them. `include_home` also looks in the user's home folder.
async fn api_discover(State(state): State<Arc<AppState>>, Query(q): Query<DiscoverQuery>) -> Response {
    let include_home = match q.include_home.as_deref() {
        None | Some("" | "0" | "false") => false,
        Some("1" | "true") => true,
        Some(other) => return error(StatusCode::BAD_REQUEST, &format!("include_home must be true or false, not {other:?}")),
    };
    let dir = match q.dir {
        Some(d) => d,
        None => match std::env::current_dir() {
            Ok(d) => d.display().to_string(),
            Err(e) => return error(StatusCode::BAD_REQUEST, &format!("cannot find the current folder: {e}")),
        },
    };
    let Ok(root) = std::fs::canonicalize(&dir) else { return error(StatusCode::BAD_REQUEST, &format!("cannot find {dir}")) };
    let home = if include_home { std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|h| h.to_string_lossy().into_owned()) } else { None };
    match daemon_reply::<DiscoverData>(state, IpcBody::Discover { root: root.display().to_string(), home }).await {
        Ok(data) => Json(data).into_response(),
        Err(response) => response,
    }
}

/// The effective policy, read the way the daemon reads it: a missing, invalid or
/// not-private file means never.
fn read_display_policy(home: &Path) -> &'static str {
    let file = home.join(vb_core::DISPLAY_POLICY_FILE);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match std::fs::metadata(&file) {
            Ok(m) if m.permissions().mode() & 0o077 == 0 => {}
            _ => return "never",
        }
    }
    match std::fs::read_to_string(&file).ok().and_then(|t| t.parse::<toml_edit::DocumentMut>().ok()) {
        Some(doc) if doc.get("restore_in_responses").and_then(|i| i.as_str()) == Some("display_only") => "display_only",
        _ => "never",
    }
}

async fn api_display_policy(State(state): State<Arc<AppState>>) -> Response {
    Json(serde_json::json!({ "restore_in_responses": read_display_policy(&state.home) })).into_response()
}

/// Change the one policy key, keeping anything else the file holds, in a private atomic
/// rewrite: the daemon reads it on its next display.
async fn api_set_display_policy(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<DisplayPolicyRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    if !matches!(req.restore_in_responses.as_str(), "never" | "display_only") {
        return error(StatusCode::BAD_REQUEST, "restore_in_responses must be never or display_only");
    }
    let file = state.home.join(vb_core::DISPLAY_POLICY_FILE);
    let mut doc = match std::fs::read_to_string(&file) {
        Ok(text) => match text.parse::<toml_edit::DocumentMut>() {
            Ok(doc) => doc,
            Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "the display policy file is not valid TOML"),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => toml_edit::DocumentMut::new(),
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "cannot read the display policy file"),
    };
    doc["restore_in_responses"] = toml_edit::value(req.restore_in_responses.clone());
    if write_private(&file, doc.to_string().as_bytes()).is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "cannot write the display policy file");
    }
    Json(serde_json::json!({ "restore_in_responses": req.restore_in_responses })).into_response()
}

#[derive(Deserialize)]
struct ScanRequest {
    text: String,
}

#[derive(Deserialize)]
struct SanitizeRequest {
    text: String,
    session: Option<String>,
}

#[derive(Deserialize)]
struct PasswordChangeRequest {
    current: String,
    new: String,
}

/// 1 MiB: the daemon itself takes up to 4 MiB, but a scan is a keystroke-scale request.
const MAX_SCAN_BYTES: usize = 1024 * 1024;

/// Find secrets in text and describe them. Only the daemon's value-free views come back.
async fn api_scan(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<ScanRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    if req.text.is_empty() {
        return error(StatusCode::BAD_REQUEST, "text must not be empty");
    }
    if req.text.len() > MAX_SCAN_BYTES {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "text must be at most 1 MiB");
    }
    proxy::<ScanData>(state, IpcBody::Scan { project: "dashboard".into(), text: req.text }).await
}

/// Replace every secret in text with its placeholder. The sanitized text is the point;
/// the text that was sent is never echoed back or logged.
async fn api_sanitize(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<SanitizeRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    let session = req.session.unwrap_or_else(|| "dashboard".into());
    if session.is_empty() || session.len() > 128 {
        return error(StatusCode::BAD_REQUEST, "session must be 1 to 128 bytes");
    }
    proxy::<SanitizeData>(state, IpcBody::Sanitize { project: "dashboard".into(), session, text: req.text }).await
}

/// Change the account's password: the current one must verify, and every session ends so
/// the user signs in again with the new one.
async fn api_change_password(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<PasswordChangeRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    let Some(mut account) = load_account(&state.home) else { return error(StatusCode::CONFLICT, "no account exists yet") };
    if !(8..=1024).contains(&req.new.chars().count()) {
        return error(StatusCode::BAD_REQUEST, "the new password must be 8 to 1024 characters");
    }
    let hash = account.password_hash.clone();
    let current = req.current;
    let verified = tokio::task::spawn_blocking(move || verify_password(&current, &hash)).await.unwrap_or(false);
    if !verified {
        // One message, whether the password is wrong or the account changed under us.
        return error(StatusCode::UNAUTHORIZED, "invalid password");
    }
    let new = req.new;
    let Ok(Ok(hash)) = tokio::task::spawn_blocking(move || hash_password(&new)).await else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "internal error");
    };
    account.password_hash = hash;
    if save_account(&state.home, &account).is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "could not save the account");
    }
    state.sessions.lock().unwrap_or_else(|e| e.into_inner()).clear();
    let mut response = Json(serde_json::json!({ "ok": true })).into_response();
    response.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_static("vb_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0"));
    response
}

#[derive(Deserialize)]
struct HooksRequest {
    agent: String,
    #[serde(default)]
    managed: bool,
}

/// What both hook endpoints refuse before doing anything: a managed install (root's
/// job, not the dashboard's) and an agent whose hooks we do not know.
fn hook_request(headers: &HeaderMap, body: &Bytes) -> Result<HooksRequest, Response> {
    if !is_json(headers) {
        return Err(error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json"));
    }
    let Ok(req) = serde_json::from_slice::<HooksRequest>(body) else { return Err(error(StatusCode::BAD_REQUEST, "invalid request body")) };
    if req.managed {
        return Err(error(StatusCode::FORBIDDEN, &format!("a managed install needs root: run veilbridge hooks install {} --managed", req.agent)));
    }
    if !AGENTS.contains(&req.agent.as_str()) {
        return Err(error(StatusCode::BAD_REQUEST, &format!("unknown agent {:?} ({})", req.agent, AGENTS.join(", "))));
    }
    Ok(req)
}

/// Install the agent's user-level hooks, the same code path as
/// `veilbridge hooks install <agent>`; this runs as the dashboard's user.
async fn api_hooks_install(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    let req = match hook_request(&headers, &body) {
        Ok(req) => req,
        Err(response) => return response,
    };
    let result = (|| -> Result<usize> {
        let settings = crate::agent_settings(&req.agent, None)?;
        let exe = std::env::current_exe().context("cannot find this program's own path")?;
        let home = std::fs::canonicalize(&state.home).unwrap_or_else(|_| state.home.clone());
        crate::install::install_for(&req.agent, &settings, &exe, &home)
    })();
    match result {
        Ok(n) => Json(serde_json::json!({ "hooked": n })).into_response(),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, &format!("{e:#}")),
    }
}

/// Remove them again, the same code path as `veilbridge hooks uninstall <agent>`.
async fn api_hooks_uninstall(headers: HeaderMap, body: Bytes) -> Response {
    let req = match hook_request(&headers, &body) {
        Ok(req) => req,
        Err(response) => return response,
    };
    match crate::agent_settings(&req.agent, None).and_then(|settings| crate::install::uninstall_for(&req.agent, &settings)) {
        Ok(n) => Json(serde_json::json!({ "removed": n })).into_response(),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, &format!("{e:#}")),
    }
}

/// `veilbridge dashboard reset-password`: the new password comes from standard input
/// (twice), never from the command line, and only the argon2 hash in the account file
/// changes. Sessions live in the dashboard's memory, so they end at its next restart.
pub fn reset_password(home: &Path) -> Result<()> {
    let Some(mut account) = load_account(home) else {
        bail!("no dashboard account yet: start `veilbridge serve dashboard`, open it and register first");
    };
    if std::io::stdin().is_terminal() {
        eprintln!("Type the new password twice, one per line, then Ctrl-D. (It is shown as you type; pipe it in to avoid that.)");
    }
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let mut lines = input.lines();
    let (Some(first), Some(second)) = (lines.next(), lines.next()) else {
        bail!("the new password must be given twice, one per line");
    };
    if first != second {
        bail!("the two passwords differ");
    }
    if first.chars().count() < 8 {
        bail!("the password is under 8 characters");
    }
    account.password_hash = hash_password(first)?;
    save_account(home, &account)?;
    println!("password changed for {} <{}>", account.name, account.email);
    println!("sessions are kept in memory, so they all end when the dashboard restarts");
    Ok(())
}

/// Every agent Veilbridge knows, with its hook layer and problems. Only the verdict's own
/// strings are returned, never file contents.
async fn api_agents() -> Response {
    #[cfg(unix)]
    {
        match tokio::task::spawn_blocking(agents_report).await {
            Ok(report) => Json(serde_json::json!({ "agents": report })).into_response(),
            Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "internal error"),
        }
    }
    #[cfg(not(unix))]
    {
        error(StatusCode::NOT_IMPLEMENTED, "agent checks are only available on macOS and Linux")
    }
}

#[cfg(unix)]
fn agents_report() -> Vec<serde_json::Value> {
    use crate::integrity::Layer;
    // The same folders `hooks check` and the launcher use.
    let managed_dir = PathBuf::from("/opt/veilbridge/managed");
    AGENTS
        .iter()
        .map(|agent| {
            let (layer, problems) = match crate::where_for(agent, None, None, managed_dir.clone()) {
                Ok(where_) => {
                    let v = crate::integrity::check(agent, &where_);
                    let layer = v.layer.map(|l| match l {
                        Layer::Managed => "managed",
                        Layer::User => "user",
                    });
                    (layer, v.problems)
                }
                Err(e) => (None, vec![format!("{e:#}")]),
            };
            serde_json::json!({ "agent": agent, "layer": layer, "problems": problems })
        })
        .collect()
}

/// The tail of the denial log the hooks write, newest first. Each line was already
/// sanitized by the hook: a kind of secret, never a value.
async fn api_activity(State(state): State<Arc<AppState>>) -> Response {
    Json(serde_json::json!({ "lines": activity_lines(&state.home) })).into_response()
}

const MAX_ACTIVITY_BYTES: u64 = 256 * 1024;
const MAX_ACTIVITY_LINES: usize = 200;
const MAX_ACTIVITY_LINE: usize = 512;

/// Read only the end of the log, so a huge one costs no more than a small one.
fn activity_lines(home: &Path) -> Vec<String> {
    use std::io::{Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(home.join("denials.log")) else { return Vec::new() };
    let Ok(len) = file.metadata().map(|m| m.len()) else { return Vec::new() };
    let start = len.saturating_sub(MAX_ACTIVITY_BYTES);
    if start > 0 && file.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut raw = Vec::new();
    if file.take(MAX_ACTIVITY_BYTES).read_to_end(&mut raw).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&raw);
    let mut lines: Vec<&str> = text.lines().collect();
    if start > 0 && !lines.is_empty() {
        // The window may begin in the middle of a line.
        lines.remove(0);
    }
    if !raw.ends_with(b"\n") {
        // The writer may be halfway through appending one.
        lines.pop();
    }
    lines.iter().rev().take(MAX_ACTIVITY_LINES).map(|l| l.chars().take(MAX_ACTIVITY_LINE).collect()).collect()
}

/// Ask the daemon over its socket and return the reply's data as JSON.
async fn proxy<T>(state: Arc<AppState>, body: IpcBody) -> Response
where
    T: DeserializeOwned + Serialize + Send + 'static,
{
    match daemon_reply::<T>(state, body).await {
        Ok(data) => Json(data).into_response(),
        Err(response) => response,
    }
}

/// Like [`proxy`], but gives the handler the daemon's refusal so it can map its code to
/// an HTTP status (an import's missing file is a 404, for one).
async fn daemon_reply<T>(state: Arc<AppState>, body: IpcBody) -> Result<T, Response>
where
    T: DeserializeOwned + Send + 'static,
{
    match tokio::task::spawn_blocking(move || daemon_exchange::<T>(&state, body)).await {
        Ok(Ok(data)) => Ok(data),
        Ok(Err(DaemonError::Down)) => Err(error(StatusCode::SERVICE_UNAVAILABLE, "daemon not running")),
        Ok(Err(DaemonError::Refused { code, message })) => Err(match code.as_str() {
            "bad_request" => error(StatusCode::BAD_REQUEST, &message),
            "not_found" => error(StatusCode::NOT_FOUND, &message),
            "not_permitted" => error(StatusCode::FORBIDDEN, &message),
            _ => error(StatusCode::BAD_GATEWAY, "daemon error"),
        }),
        Err(_) => Err(error(StatusCode::INTERNAL_SERVER_ERROR, "internal error")),
    }
}

enum DaemonError {
    Down,
    Refused { code: String, message: String },
}

fn daemon_exchange<T: DeserializeOwned>(state: &AppState, body: IpcBody) -> Result<T, DaemonError> {
    let mut daemon = state.daemon.lock().unwrap_or_else(|e| e.into_inner());
    for attempt in 0..2 {
        if daemon.is_none() {
            match Client::connect(&crate::socket_path(&state.home)) {
                Ok(client) => *daemon = Some(client),
                Err(_) => return Err(DaemonError::Down),
            }
        }
        let reply = daemon.as_mut().expect("just connected").call(body.clone());
        match reply {
            Ok(outcome) => return outcome.into_data::<T>().map_err(|(code, message)| DaemonError::Refused { code, message }),
            Err(_) => {
                // The daemon closes connections it has not heard from in a while, so the
                // cached one can be stale: drop it and retry once on a fresh connection.
                *daemon = None;
                if attempt == 1 {
                    return Err(DaemonError::Down);
                }
            }
        }
    }
    unreachable!("the loop returns on every path")
}

async fn index(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match asset(path) {
        Some((content_type, bytes)) => file_response(path, content_type, bytes),
        None if path.starts_with("api/") => error(StatusCode::NOT_FOUND, "not found"),
        // Unknown non-API paths are the SPA's own routes: all of them get its entry page.
        None => match asset("index.html") {
            Some((content_type, bytes)) => file_response("index.html", content_type, bytes),
            None => error(StatusCode::NOT_FOUND, "not found"),
        },
    }
}

fn file_response(path: &str, content_type: &'static str, bytes: &'static [u8]) -> Response {
    // Vite puts a content hash in every asset name, so those never change and can be
    // cached forever. Everything else (index.html above all) must be re-read every
    // time, or a rebuilt dashboard keeps showing the old bundle.
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-store" };
    ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, cache)], bytes).into_response()
}

// The dashboard's files (or the placeholder), generated by build.rs from web/dist.
include!(concat!(env!("OUT_DIR"), "/assets.rs"));

fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    ASSETS.iter().find(|(p, _, _)| *p == path).map(|(_, content_type, bytes)| (*content_type, *bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_match_only_exactly() {
        assert!(token_matches("abcd", "abcd"));
        assert!(!token_matches("abce", "abcd"));
        assert!(!token_matches("abc", "abcd"));
        assert!(!token_matches("", "abcd"));
    }

    #[test]
    fn debug_never_shows_the_token() {
        let state = AppState { token: "SECRETSECRETSECRET".into(), port: 1, home: PathBuf::from("/h"), daemon: Mutex::new(None), sessions: Mutex::new(HashSet::new()), login_failures: Mutex::new(0) };
        assert!(!format!("{state:?}").contains("SECRET"));
    }
}
