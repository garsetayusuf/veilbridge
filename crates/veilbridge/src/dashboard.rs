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
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use vb_ipc::{Body as IpcBody, Client, SecretListData, StatusData};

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
    let open = matches!(req.uri().path(), "/api/setup" | "/api/login" | "/api/session");
    if req.uri().path().starts_with("/api/") && !open && !bearer_matches(req.headers(), &state.token) && !session_matches(req.headers(), &state) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    next.run(req).await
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
    use std::io::Write;
    std::fs::create_dir_all(home)?;
    let path = account_path(home);
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    file.write_all(&serde_json::to_vec_pretty(account)?)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, &path)?;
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
    Json(serde_json::json!({ "registered": account.is_some(), "authenticated": authenticated, "name": name })).into_response()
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
    const AGENTS: [&str; 7] = ["claude-code", "codex", "gemini-cli", "copilot-cli", "cursor", "opencode", "omp"];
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
    match tokio::task::spawn_blocking(move || daemon_call::<T>(&state, body)).await {
        Ok(Ok(data)) => Json(data).into_response(),
        Ok(Err(response)) => response,
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "internal error"),
    }
}

fn daemon_call<T: DeserializeOwned>(state: &AppState, body: IpcBody) -> Result<T, Response> {
    let mut daemon = state.daemon.lock().unwrap_or_else(|e| e.into_inner());
    for attempt in 0..2 {
        if daemon.is_none() {
            match Client::connect(&crate::socket_path(&state.home)) {
                Ok(client) => *daemon = Some(client),
                Err(_) => return Err(error(StatusCode::SERVICE_UNAVAILABLE, "daemon not running")),
            }
        }
        let reply = daemon.as_mut().expect("just connected").call(body.clone());
        match reply {
            Ok(outcome) => return outcome.into_data::<T>().map_err(|_| error(StatusCode::BAD_GATEWAY, "daemon error")),
            Err(_) => {
                // The daemon closes connections it has not heard from in a while, so the
                // cached one can be stale: drop it and retry once on a fresh connection.
                *daemon = None;
                if attempt == 1 {
                    return Err(error(StatusCode::SERVICE_UNAVAILABLE, "daemon not running"));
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
