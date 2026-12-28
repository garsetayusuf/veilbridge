//! The local web dashboard: a loopback-only page and API over the daemon's state.
//!
//! Every `/api/*` request needs the bearer token printed (once, in the URL) when the
//! dashboard starts; the page itself is open. The Host header must name this machine,
//! so a page that rebinds DNS to 127.0.0.1 cannot reach the API. Secret values never
//! pass through here: the daemon does not return them.

use std::collections::HashMap;
use std::fmt;
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
use vb_ipc::{
    Body as IpcBody, Client, DiscoverData, PolicyData, SanitizeData, ScanData, SecretAddData, SecretImportData, SecretListData, SecretRemoveData, SessionListData,
    StatusData, TokenListData,
};

use crate::service;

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
    /// Live sessions by cookie token, in memory only: a restart logs everyone out.
    sessions: Mutex<HashMap<String, Session>>,
    /// The one-time launch token from the printed URL, stored only as a hash.
    launch: Mutex<Option<Launch>>,
    /// Failed logins since the last success, for the growing delay.
    login_failures: Mutex<u32>,
    /// Failed launch-token exchanges since the last success.
    exchange_failures: Mutex<u32>,
    /// How long a session may sit idle, and how long it may live at all.
    idle: Duration,
    max: Duration,
}

struct Session {
    /// The per-session CSRF token a cookie-authenticated write must send.
    csrf: String,
    created: Instant,
    last_seen: Instant,
}

struct Launch {
    hash: String,
    expires: Instant,
}

impl fmt::Debug for AppState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppState")
            .field("token", &"[hidden]")
            .field("port", &self.port)
            .field("home", &self.home)
            .field("daemon", &"[hidden]")
            .field("sessions", &"[hidden]")
            .field("launch", &"[hidden]")
            .field("login_failures", &self.login_failures.lock().map(|n| *n).unwrap_or(0))
            .field("exchange_failures", &self.exchange_failures.lock().map(|n| *n).unwrap_or(0))
            .field("idle", &self.idle)
            .field("max", &self.max)
            .finish()
    }
}

pub fn run(config: DashboardConfig) -> Result<()> {
    let token = random_token()?;
    let launch = random_token()?;
    let launch_hash = token_hash(&launch);
    let idle = env_secs("VEILBRIDGE_DASHBOARD_IDLE_SECS", 15 * 60);
    let max = env_secs("VEILBRIDGE_DASHBOARD_MAX_SECS", 8 * 60 * 60);
    let launch_ttl = env_secs("VEILBRIDGE_DASHBOARD_LAUNCH_SECS", 60);
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", config.port)).await.context("binding the dashboard")?;
        let port = listener.local_addr()?.port();
        // The URL's token is one-time: the page exchanges it for a session cookie. The
        // long-lived bearer stays accepted for API tooling and is printed on its own
        // line; neither token ever goes to a log or an error message.
        println!("veilbridge serve dashboard listening on 127.0.0.1:{port}");
        println!("http://127.0.0.1:{port}/#token={launch}");
        println!("veilbridge dashboard api bearer: {token}");
        if config.open {
            open_browser(&format!("http://127.0.0.1:{port}/#token={launch}"));
        }
        let state = Arc::new(AppState {
            token,
            port,
            home: config.home,
            daemon: Mutex::new(None),
            sessions: Mutex::new(HashMap::new()),
            launch: Mutex::new(Some(Launch { hash: launch_hash, expires: Instant::now() + launch_ttl })),
            login_failures: Mutex::new(0),
            exchange_failures: Mutex::new(0),
            idle,
            max,
        });
        let app = Router::new()
            .route("/api/status", get(api_status))
            .route("/api/secrets", get(api_secrets))
            .route("/api/tokens", get(api_tokens))
            .route("/api/policy", get(api_policy))
            .route("/api/sessions", get(api_sessions))
            .route("/api/activity", get(api_activity))
            .route("/api/audit", get(api_audit))
            .route("/api/agents", get(api_agents))
            .route("/api/doctor", get(api_doctor))
            .route("/api/settings", get(api_settings))
            .route("/api/service/install", post(api_service_install))
            .route("/api/service/uninstall", post(api_service_uninstall))
            .route("/api/setup", post(api_setup))
            .route("/api/login", post(api_login))
            .route("/api/logout", post(api_logout))
            .route("/api/session", get(api_session))
            .route("/api/session/exchange", post(api_exchange))
            .route("/api/secrets/add", post(api_secret_add))
            .route("/api/secrets/remove", post(api_secret_remove))
            .route("/api/secrets/import", post(api_secret_import))
            .route("/api/secrets/import-content", post(api_secret_import_content))
            .route("/api/discover", get(api_discover))
            .route("/api/display-policy", get(api_display_policy).put(api_set_display_policy))
            .route("/api/policy-settings", get(api_policy_settings).put(api_set_policy_settings))
            .route("/api/scan", post(api_scan))
            .route("/api/sanitize", post(api_sanitize))
            .route("/api/display", post(api_display))
            .route("/api/account/password", put(api_change_password))
            .route("/api/hooks/install", post(api_hooks_install))
            .route("/api/hooks/uninstall", post(api_hooks_uninstall))
            .route("/api/hooks/repair", post(api_hooks_repair))
            .route("/api/mcp/install", post(api_mcp_install))
            .route("/api/mcp/uninstall", post(api_mcp_uninstall))
            .route("/api/instructions/install", post(api_instructions_install))
            .route("/api/instructions/uninstall", post(api_instructions_uninstall))
            .route("/api/changes", get(api_changes))
            .route("/api/approvals", get(api_approvals))
            .route("/api/approvals/decide", post(api_approval_decide))
            .fallback(index)
            .layer(middleware::from_fn_with_state(state.clone(), guard))
            .with_state(state);
        axum::serve(listener, app).await?;
        Ok(())
    })
}

/// Test knob: the real timeouts run from a minute to hours, so the tests shorten them
/// through the environment of the dashboard process they start.
fn env_secs(name: &str, default: u64) -> Duration {
    Duration::from_secs(std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default))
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

/// The launch token is 256 bits of randomness, so a fast hash is enough; only this
/// hash is kept.
fn token_hash(token: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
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

/// Every response leaves with the hardening headers, errors included.
async fn guard(State(state): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    with_security_headers(guard_inner(state, req, next).await)
}

/// Refuse any Host but this machine's (a DNS-rebinding guard), then require either the
/// bearer token or a live session cookie on the API. Login, the session probe and the
/// launch-token exchange are open: they exist for callers with no credential yet.
/// Setup is not open: it creates the one account, so it needs a credential only the
/// terminal's user has (the bearer, or the session the one-time launch token mints).
async fn guard_inner(state: Arc<AppState>, req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if host != format!("127.0.0.1:{}", state.port) && host != format!("localhost:{}", state.port) {
        return error(StatusCode::FORBIDDEN, "forbidden");
    }
    let session = match check_session(&state, req.headers(), Instant::now()) {
        SessionCheck::Expired => return cleared_session(),
        SessionCheck::Valid(csrf) => Some(csrf),
        SessionCheck::Absent => None,
    };
    if req.uri().path().starts_with("/api/") {
        let open = matches!(req.uri().path(), "/api/login" | "/api/session" | "/api/session/exchange");
        let bearer = bearer_matches(req.headers(), &state.token);
        if !open && !bearer && session.is_none() {
            return error(StatusCode::UNAUTHORIZED, "unauthorized");
        }
        // A browser attaches the session cookie by itself, so a cookie-authenticated
        // write must prove it came from our own page. The bearer token is never
        // attached automatically, so it needs no such proof.
        let write = req.method() == Method::POST || req.method() == Method::PUT;
        if write && !bearer && session.is_some() {
            if !same_origin(req.headers(), state.port) {
                return error(StatusCode::FORBIDDEN, "cross-origin request refused");
            }
            if !open {
                let csrf = session.as_deref().unwrap_or("");
                let given = req.headers().get("x-vb-csrf").and_then(|v| v.to_str().ok()).unwrap_or("");
                if !token_matches(given, csrf) {
                    return error(StatusCode::FORBIDDEN, "missing or wrong CSRF token");
                }
            }
        }
    }
    next.run(req).await
}

/// The dashboard's own CSP: no inline scripts, nothing from outside this origin.
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

fn with_security_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert("content-security-policy", HeaderValue::from_static(CSP));
    headers.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    response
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

const CLEAR_COOKIE: &str = "vb_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0";

enum SessionCheck {
    Absent,
    Expired,
    /// The session is live (and its idle clock was just reset); here is its CSRF token.
    Valid(String),
}

fn session_expired(session: &Session, now: Instant, idle: Duration, max: Duration) -> bool {
    now.duration_since(session.last_seen) > idle || now.duration_since(session.created) > max
}

/// Check the session cookie, sliding its idle clock when it is still good.
fn check_session(state: &AppState, headers: &HeaderMap, now: Instant) -> SessionCheck {
    let Some(token) = session_cookie(headers) else { return SessionCheck::Absent };
    let mut sessions = state.sessions.lock().unwrap_or_else(|e| e.into_inner());
    let Some(session) = sessions.get_mut(token) else { return SessionCheck::Absent };
    if session_expired(session, now, state.idle, state.max) {
        sessions.remove(token);
        return SessionCheck::Expired;
    }
    session.last_seen = now;
    SessionCheck::Valid(session.csrf.clone())
}

fn cleared_session() -> Response {
    let mut response = error(StatusCode::UNAUTHORIZED, "session expired");
    response.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_static(CLEAR_COOKIE));
    response
}

/// A new session cookie token and its CSRF token.
fn new_session(state: &AppState) -> Option<(String, String)> {
    let token = random_token().ok()?;
    let csrf = random_token().ok()?;
    let now = Instant::now();
    state.sessions.lock().unwrap_or_else(|e| e.into_inner()).insert(token.clone(), Session { csrf: csrf.clone(), created: now, last_seen: now });
    Some((token, csrf))
}

/// Respond with a new session: the JSON body gets the CSRF token, and the cookie goes out.
fn start_session(state: &AppState, status: StatusCode, body: impl FnOnce(&str) -> serde_json::Value) -> Response {
    let Some((token, csrf)) = new_session(state) else { return error(StatusCode::INTERNAL_SERVER_ERROR, "internal error") };
    let mut response = (status, Json(body(&csrf))).into_response();
    let cookie = format!("{SESSION_COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/");
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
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

#[derive(Deserialize)]
struct TokensQuery {
    project: Option<String>,
}

/// Stored tokens' metadata, for one project or all: the daemon never sends values.
async fn api_tokens(State(state): State<Arc<AppState>>, Query(q): Query<TokensQuery>) -> Response {
    proxy::<TokenListData>(state, IpcBody::TokenList { project: q.project }).await
}

#[derive(Deserialize)]
struct PolicyQuery {
    project: Option<String>,
}

/// The merged policy read model for one project folder. The daemon merges the layers;
/// this endpoint only passes the folder through and returns its answer (values, sources,
/// locks and any layer errors). Without `?project=` it uses the dashboard's own current
/// folder, so a first page load shows the policy of where the dashboard runs.
async fn api_policy(State(state): State<Arc<AppState>>, Query(q): Query<PolicyQuery>) -> Response {
    let project = match q.project.filter(|p| !p.trim().is_empty()) {
        Some(explicit) => {
            if !Path::new(&explicit).is_dir() {
                return error(StatusCode::BAD_REQUEST, &format!("project {explicit:?} is not an existing folder"));
            }
            // An explicit folder is passed as the caller wrote it.
            explicit
        }
        None => match std::env::current_dir().and_then(|d| std::fs::canonicalize(&d)) {
            Ok(cwd) if cwd.is_dir() => cwd.display().to_string(),
            _ => return error(StatusCode::BAD_REQUEST, "cannot find the dashboard's current folder; pass project"),
        },
    };
    proxy::<PolicyData>(state, IpcBody::PolicyGet { project }).await
}

/// The sessions the daemon has seen, newest first. In memory only.
async fn api_sessions(State(state): State<Arc<AppState>>) -> Response {
    proxy::<SessionListData>(state, IpcBody::SessionList).await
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

pub(crate) fn has_account(home: &Path) -> bool {
    load_account(home).is_some()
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
    append_auth(&state.home, "setup");
    start_session(&state, StatusCode::CREATED, |csrf| serde_json::json!({ "registered": true, "authenticated": true, "name": account.name, "csrf": csrf }))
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
        append_auth(&state.home, "login fail");
        if failures >= 5 {
            append_auth(&state.home, "rate limited");
        }
        // A light, growing delay on top of argon2, capped so a user is not locked out long.
        tokio::time::sleep(Duration::from_millis(200 * u64::from(failures.min(5)))).await;
        return error(StatusCode::UNAUTHORIZED, "invalid email or password");
    }
    *state.login_failures.lock().unwrap_or_else(|e| e.into_inner()) = 0;
    append_auth(&state.home, "login ok");
    let account = account.expect("verified only with an account");
    start_session(&state, StatusCode::OK, |csrf| serde_json::json!({ "registered": true, "authenticated": true, "name": account.name, "csrf": csrf }))
}

async fn api_logout(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Some(token) = session_cookie(&headers) {
        state.sessions.lock().unwrap_or_else(|e| e.into_inner()).remove(token);
    }
    append_auth(&state.home, "logout");
    let mut response = Json(serde_json::json!({ "ok": true })).into_response();
    response.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_static(CLEAR_COOKIE));
    response
}

/// The SPA's probe. `authenticated` means a live session cookie: the bearer token is a
/// credential for tools and the launcher, not a signed-in person. With a cookie, the
/// session's CSRF token comes back too: the page keeps it in memory only, so a reload
/// needs this to get one again.
async fn api_session(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let account = load_account(&state.home);
    // The guard just checked and slid this session, so a plain lookup is enough here.
    let csrf = session_cookie(&headers).and_then(|t| state.sessions.lock().unwrap_or_else(|e| e.into_inner()).get(t).map(|s| s.csrf.clone()));
    let authenticated = csrf.is_some();
    let name = if authenticated { account.as_ref().map(|a| a.name.clone()) } else { None };
    let email = if authenticated { account.as_ref().map(|a| a.email.clone()) } else { None };
    Json(serde_json::json!({ "registered": account.is_some(), "authenticated": authenticated, "name": name, "email": email, "csrf": csrf })).into_response()
}

#[derive(Deserialize)]
struct ExchangeRequest {
    token: String,
}

/// Burn the one-time launch token from the URL fragment and start a session. The
/// long-lived bearer is for API tooling; the page never sends the fragment token as one.
async fn api_exchange(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<ExchangeRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    let now = Instant::now();
    let ok = {
        let mut launch = state.launch.lock().unwrap_or_else(|e| e.into_inner());
        if launch.as_ref().is_some_and(|l| now >= l.expires) {
            *launch = None;
        }
        let ok = launch.as_ref().is_some_and(|l| token_matches(&token_hash(&req.token), &l.hash));
        if ok {
            // Single use.
            *launch = None;
        }
        ok
    };
    if !ok {
        let failures = {
            let mut f = state.exchange_failures.lock().unwrap_or_else(|e| e.into_inner());
            *f = f.saturating_add(1);
            *f
        };
        append_auth(&state.home, "exchange fail");
        if failures >= 5 {
            append_auth(&state.home, "rate limited");
        }
        tokio::time::sleep(Duration::from_millis(200 * u64::from(failures.min(5)))).await;
        return error(StatusCode::UNAUTHORIZED, "invalid or expired token");
    }
    *state.exchange_failures.lock().unwrap_or_else(|e| e.into_inner()) = 0;
    append_auth(&state.home, "exchange ok");
    start_session(&state, StatusCode::OK, |csrf| serde_json::json!({ "csrf": csrf }))
}

#[derive(Deserialize)]
struct AddSecretRequest {
    name: String,
    class: String,
    value: String,
}

#[derive(Deserialize)]
struct RemoveSecretRequest {
    name: String,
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

/// Remove a stored secret by name. The name is validated here; whether it exists is
/// the daemon's answer (a 404 through its not_found code).
async fn api_secret_remove(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<RemoveSecretRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    if req.name.trim().is_empty() {
        return error(StatusCode::BAD_REQUEST, "name must not be empty");
    }
    match daemon_reply::<SecretRemoveData>(state, IpcBody::SecretRemove { name: req.name }).await {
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

#[derive(Deserialize)]
struct ImportContentRequest {
    name: String,
    content: String,
}

/// 1 MiB: the registry reads credential files up to this size.
const MAX_IMPORT_BYTES: usize = 1024 * 1024;

/// Import an uploaded credential file: its content is written to a private scratch file
/// and the daemon is handed that path. The content is never logged, echoed or kept, and
/// the scratch file is removed on every path.
async fn api_secret_import_content(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<ImportContentRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    if let Err(why) = plain_file_name(&req.name) {
        return error(StatusCode::BAD_REQUEST, why);
    }
    if req.content.len() > MAX_IMPORT_BYTES {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "content must be at most 1 MiB");
    }
    let Ok(temp) = TempImport::new(&state.home, &req.name) else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "cannot write the uploaded file");
    };
    if write_upload(&temp.file(&req.name), req.content.as_bytes()).is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "cannot write the uploaded file");
    }
    let path = temp.file(&req.name).display().to_string();
    // `temp` drops (and deletes the file) before this returns, whichever way it goes.
    match daemon_reply::<SecretImportData>(state, IpcBody::SecretImport { path }).await {
        Ok(data) => Json(data).into_response(),
        Err(response) => response,
    }
}

/// A bare file name the scratch folder can take: no folders, no control characters.
/// Whether the registry knows the name is the daemon's check, and its answer is a 400.
fn plain_file_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("name must not be empty");
    }
    if name.len() > 255 {
        return Err("name is too long");
    }
    if name.contains('/') || name.contains('\\') || name == "." || name == ".." || name.chars().any(char::is_control) {
        return Err("name must be a plain file name, not a path");
    }
    Ok(())
}

/// Some credential kinds are told apart by their parent folder (.aws/credentials,
/// .docker/config.json, .kube/config), so the scratch file sits in the same one.
fn temp_layout(name: &str) -> (&'static str, &str) {
    match name {
        "credentials" => (".aws", name),
        "config.json" => (".docker", name),
        "config" => (".kube", name),
        _ => ("", name),
    }
}

fn write_upload(path: &Path, contents: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(contents)?;
    Ok(())
}

/// A private scratch folder in the daemon home for one uploaded file. Dropping it
/// removes the folder and everything in it, whatever happened to the import.
struct TempImport {
    root: PathBuf,
}

impl TempImport {
    fn new(home: &Path, name: &str) -> Result<TempImport> {
        let unique: String = random_bytes(6)?.iter().map(|b| format!("{b:02x}")).collect();
        let root = home.join(format!("import-{}-{unique}", std::process::id()));
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&root)?;
        let (parent, _) = temp_layout(name);
        if !parent.is_empty() {
            std::fs::create_dir_all(root.join(parent))?;
        }
        Ok(TempImport { root })
    }

    fn file(&self, name: &str) -> PathBuf {
        let (parent, file) = temp_layout(name);
        self.root.join(parent).join(file)
    }
}

impl Drop for TempImport {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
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

/// The effective policy, read the way the daemon reads it (policy layers first, then
/// the private display file), with where it came from and whether this page may edit it.
fn display_policy_view(home: &Path) -> serde_json::Value {
    let eff = vb_core::policy::effective_restore(home, Path::new(vb_core::policy::MANAGED_POLICY_DIR));
    serde_json::json!({
        "restore_in_responses": eff.restore.as_str(),
        "source": eff.source.as_str(),
        "editable": eff.editable,
    })
}

async fn api_display_policy(State(state): State<Arc<AppState>>) -> Response {
    Json(display_policy_view(&state.home)).into_response()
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
    let eff = vb_core::policy::effective_restore(&state.home, Path::new(vb_core::policy::MANAGED_POLICY_DIR));
    if !eff.editable {
        return error(
            StatusCode::CONFLICT,
            "restore_in_responses is set by the policy layers (policy.toml or /etc/veilbridge/policy.d), or the policy has errors; edit the policy file instead",
        );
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
    Json(display_policy_view(&state.home)).into_response()
}

/// The managed policy folder: the system one, or `VEILBRIDGE_POLICY_DIR` (a test knob,
/// like the dashboard timeouts, and for alternate installs).
fn managed_policy_dir() -> PathBuf {
    std::env::var_os("VEILBRIDGE_POLICY_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(vb_core::policy::MANAGED_POLICY_DIR))
}

/// The user-level keys the dashboard may edit, read the enforced way (user + managed
/// layers only, like the launcher): each value with its source and whether this page may
/// change it. A managed layer owns every key it sets, and any policy error makes the
/// whole view untrusted, so neither is editable from here.
fn policy_settings_view(home: &Path, managed: &Path) -> serde_json::Value {
    let loaded = vb_core::policy::load_with(Path::new(""), home, managed);
    let entry = |key: &str| {
        let found = loaded.entries.iter().find(|e| e.key == key);
        let source = found.map(|e| e.source.as_str()).unwrap_or("default");
        let value = found.map(|e| e.value.clone()).unwrap_or_default();
        serde_json::json!({
            "value": value,
            "source": source,
            "editable": source != "managed" && loaded.errors.is_empty(),
        })
    };
    serde_json::json!({
        "strict": entry("strict"),
        "egress_allow": entry("egress_allow"),
        "errors": loaded.errors,
    })
}

async fn api_policy_settings(State(state): State<Arc<AppState>>) -> Response {
    Json(policy_settings_view(&state.home, &managed_policy_dir())).into_response()
}

#[derive(Deserialize)]
struct PolicySettingsRequest {
    /// The new strict mode, when it is being changed.
    strict: Option<String>,
    /// The new allowed hosts, when they are being changed.
    egress_allow: Option<Vec<String>>,
    /// A fresh confirmation of the account's password: a policy write always needs one.
    password: String,
}

/// The allowed hosts as the policy takes them: each a hostname the loader accepts,
/// duplicates dropped, the rest in the order given.
fn clean_hosts(hosts: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for host in hosts {
        if !vb_core::policy::valid_host(host) {
            return Err(format!("{host:?} is not a hostname (lowercase, no scheme, path, port or space)"));
        }
        if !out.contains(host) {
            out.push(host.clone());
        }
    }
    Ok(out)
}

/// Change `strict` and/or `egress_allow` in the user policy file. The password comes from
/// the JSON body (never a query string) and is verified again, like a password change. A
/// managed layer that sets a key keeps it read-only here (409). The file is read on the
/// daemon's next request or launch, so the change applies to the next run.
async fn api_set_policy_settings(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<PolicySettingsRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    if req.strict.is_none() && req.egress_allow.is_none() {
        return error(StatusCode::BAD_REQUEST, "send strict, egress_allow or both");
    }
    if let Some(strict) = &req.strict
        && !matches!(strict.as_str(), "off" | "preferred" | "required")
    {
        return error(StatusCode::BAD_REQUEST, "strict must be off, preferred or required");
    }
    let hosts = match req.egress_allow.as_deref().map(clean_hosts) {
        None => None,
        Some(Ok(hosts)) => Some(hosts),
        Some(Err(why)) => return error(StatusCode::BAD_REQUEST, &why),
    };
    let Some(account) = load_account(&state.home) else { return error(StatusCode::CONFLICT, "no account exists yet") };
    let hash = account.password_hash.clone();
    let password = req.password;
    let verified = tokio::task::spawn_blocking(move || verify_password(&password, &hash)).await.unwrap_or(false);
    if !verified {
        return error(StatusCode::UNAUTHORIZED, "invalid password");
    }
    let managed = managed_policy_dir();
    let loaded = vb_core::policy::load_with(Path::new(""), &state.home, &managed);
    if !loaded.errors.is_empty() {
        return error(StatusCode::CONFLICT, "the policy has errors; fix policy.toml or the managed policy files first");
    }
    for key in [req.strict.is_some().then_some("strict"), hosts.is_some().then_some("egress_allow")].into_iter().flatten() {
        if loaded.entries.iter().any(|e| e.key == key && e.source == vb_core::policy::Source::Managed) {
            return error(StatusCode::CONFLICT, &format!("{key} is set by the managed policy in {}; edit it there", managed.display()));
        }
    }
    let file = state.home.join(vb_core::policy::USER_POLICY_FILE);
    let mut doc = match std::fs::read_to_string(&file) {
        Ok(text) => match text.parse::<toml_edit::DocumentMut>() {
            Ok(doc) => doc,
            Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "the policy file is not valid TOML"),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => toml_edit::DocumentMut::new(),
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "cannot read the policy file"),
    };
    if let Some(strict) = req.strict {
        doc["strict"] = toml_edit::value(strict);
    }
    if let Some(hosts) = hosts {
        let mut array = toml_edit::Array::new();
        for host in hosts {
            array.push(host);
        }
        doc["egress_allow"] = toml_edit::value(array);
    }
    if write_private(&file, doc.to_string().as_bytes()).is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "cannot write the policy file");
    }
    append_auth(&state.home, "policy change");
    Json(policy_settings_view(&state.home, &managed)).into_response()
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

/// Human-only restore requests: what is waiting and its state, never a value.
async fn api_approvals(State(state): State<Arc<AppState>>) -> Response {
    proxy::<vb_ipc::ApprovalListData>(state, IpcBody::ApprovalList).await
}

#[derive(Deserialize)]
struct ApprovalDecideRequest {
    id: u64,
    approve: bool,
}

async fn api_approval_decide(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<ApprovalDecideRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    // The daemon accepts an approval only with the key from its sealed home. The
    // dashboard is a human-driven channel that can read it; the sandboxed agent cannot.
    let capability = std::fs::read_to_string(state.home.join(vb_core::APPROVAL_KEY_FILE)).unwrap_or_default().trim().to_string();
    proxy::<vb_ipc::ApprovalData>(state, IpcBody::ApprovalDecide { approval_id: req.id, approve: req.approve, capability }).await
}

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

/// Show reversible values in already-sanitized text on the dashboard screen, under the
/// same display policy and class rules as Claude Code's MessageDisplay hook. Display-only:
/// secrets and redacted values are never restored, and the result must never enter an
/// agent's context.
async fn api_display(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !is_json(&headers) {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the request as application/json");
    }
    let Ok(req) = serde_json::from_slice::<SanitizeRequest>(&body) else { return error(StatusCode::BAD_REQUEST, "invalid request body") };
    let session = req.session.unwrap_or_else(|| "dashboard".into());
    if session.is_empty() || session.len() > 128 {
        return error(StatusCode::BAD_REQUEST, "session must be 1 to 128 bytes");
    }
    proxy::<vb_ipc::DisplayData>(state, IpcBody::Display { project: "dashboard".into(), session, text: req.text }).await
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
    append_auth(&state.home, "password change");
    let mut response = Json(serde_json::json!({ "ok": true })).into_response();
    response.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_static(CLEAR_COOKIE));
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
fn managed_overrides(agent: &str) -> Option<Response> {
    if !crate::managed_hooks_active(agent, None, crate::default_managed_dir().as_path()) {
        return None;
    }
    Some(error(
        StatusCode::CONFLICT,
        &format!(
            "{agent} has system-wide (managed) hooks installed; user-level install, repair and uninstall cannot override them. Manage them as root with `sudo veilbridge hooks install {agent} --managed` or `sudo veilbridge hooks uninstall {agent} --managed`."
        ),
    ))
}

async fn api_hooks_install(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    let req = match hook_request(&headers, &body) {
        Ok(req) => req,
        Err(response) => return response,
    };
    if let Some(response) = managed_overrides(&req.agent) {
        return response;
    }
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
    if let Some(response) = managed_overrides(&req.agent) {
        return response;
    }
    match crate::agent_settings(&req.agent, None).and_then(|settings| crate::install::uninstall_for(&req.agent, &settings, true)) {
        Ok(n) => Json(serde_json::json!({ "removed": n })).into_response(),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, &format!("{e:#}")),
    }
}

/// Remove and reinstall the agent's user-level hooks, for an install that drifted.
async fn api_hooks_repair(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    let req = match hook_request(&headers, &body) {
        Ok(req) => req,
        Err(response) => return response,
    };
    if let Some(response) = managed_overrides(&req.agent) {
        return response;
    }
    let result = (|| -> Result<usize> {
        let settings = crate::agent_settings(&req.agent, None)?;
        crate::install::uninstall_for(&req.agent, &settings, true)?;
        let exe = std::env::current_exe().context("cannot find this program's own path")?;
        let home = std::fs::canonicalize(&state.home).unwrap_or_else(|_| state.home.clone());
        crate::install::install_for(&req.agent, &settings, &exe, &home)
    })();
    match result {
        Ok(n) => Json(serde_json::json!({ "hooked": n })).into_response(),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, &format!("{e:#}")),
    }
}

/// Register or remove the MCP server, as `veilbridge mcp install|remove` does.
async fn api_mcp_install(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    mcp_change(state, headers, body, false).await
}

async fn api_mcp_uninstall(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    mcp_change(state, headers, body, true).await
}

async fn mcp_change(state: Arc<AppState>, headers: HeaderMap, body: Bytes, remove: bool) -> Response {
    let req = match hook_request(&headers, &body) {
        Ok(req) => req,
        Err(response) => return response,
    };
    let home = state.home.clone();
    match blocking(move || crate::mcp_install_or_remove(&req.agent, None, remove, &home)).await {
        Ok((changed, _)) => Json(serde_json::json!({ "changed": changed })).into_response(),
        Err(response) => response,
    }
}

/// Add or remove the agent's instructions, as `veilbridge skill install|remove` does.
async fn api_instructions_install(headers: HeaderMap, body: Bytes) -> Response {
    instructions_change(headers, body, false).await
}

async fn api_instructions_uninstall(headers: HeaderMap, body: Bytes) -> Response {
    instructions_change(headers, body, true).await
}

async fn instructions_change(headers: HeaderMap, body: Bytes, remove: bool) -> Response {
    let req = match hook_request(&headers, &body) {
        Ok(req) => req,
        Err(response) => return response,
    };
    match blocking(move || crate::install_skill(&req.agent, None, remove)).await {
        Ok(files) => Json(serde_json::json!({ "changed": !files.is_empty() })).into_response(),
        Err(response) => response,
    }
}

/// A number that moves when anything a page shows was changed, by this page, the CLI or
/// an editor. The page asks often and reloads its data only when it moves, so it must
/// stay cheap: file metadata and one short daemon call, no programs started.
async fn api_changes(State(state): State<Arc<AppState>>) -> Response {
    let approvals = match daemon_reply::<vb_ipc::ApprovalListData>(state.clone(), IpcBody::ApprovalList).await {
        Ok(data) => data.approvals.iter().map(|a| format!("{}:{};", a.id, a.status)).collect::<String>(),
        Err(_) => "no daemon".into(),
    };
    let home = state.home.clone();
    match blocking(move || Ok(revision(&home, &approvals))).await {
        Ok(revision) => Json(serde_json::json!({ "revision": revision })).into_response(),
        Err(response) => response,
    }
}

fn revision(home: &Path, daemon: &str) -> String {
    let mut files: Vec<PathBuf> = Vec::new();
    for dir in [home, Path::new(vb_core::policy::MANAGED_POLICY_DIR), crate::default_managed_dir().as_path()] {
        files.extend(std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path()));
    }
    for agent in AGENTS {
        files.extend(crate::agent_settings(agent, None).ok());
        files.extend(crate::mcp_file(agent).ok());
        files.extend(crate::skill_file(agent, None).ok().map(|(file, _)| file));
    }
    files.extend(service::service_file(None).ok());
    files.sort();
    let mut seen = daemon.to_string();
    for file in files {
        if let Ok(meta) = std::fs::metadata(&file) {
            let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
            seen.push_str(&format!("\n{} {modified} {}", file.display(), meta.len()));
        }
    }
    token_hash(&seen)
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

/// The whole setup's health: the same checks as `veilbridge doctor`.
async fn api_doctor(State(state): State<Arc<AppState>>) -> Response {
    #[cfg(unix)]
    {
        let home = state.home.clone();
        // On a blocking thread: the checks start programs and must not stall the server.
        match tokio::task::spawn_blocking(move || crate::doctor_lines(&home, crate::default_managed_dir().as_path())).await {
            Ok(Ok(lines)) => Json(serde_json::json!({ "lines": lines.iter().map(line_json).collect::<Vec<_>>() })).into_response(),
            Ok(Err(e)) => error(StatusCode::INTERNAL_SERVER_ERROR, &format!("{e:#}")),
            Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "internal error"),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = state;
        error(StatusCode::NOT_IMPLEMENTED, "the doctor is only available on macOS and Linux")
    }
}

#[cfg(unix)]
fn line_json(line: &crate::doctor::Line) -> serde_json::Value {
    use crate::doctor::Level;
    let level = match line.level {
        Level::Ok => "ok",
        Level::Warn => "warn",
        Level::Problem => "problem",
        Level::Info => "info",
    };
    serde_json::json!({ "level": level, "what": line.what, "detail": line.detail, "fix": line.fix })
}

/// The daemon home, the version, and the boot service's state.
async fn api_settings(State(state): State<Arc<AppState>>) -> Response {
    let home = state.home.clone();
    match blocking(move || settings_json(&home)).await {
        Ok(v) => Json(v).into_response(),
        Err(response) => response,
    }
}

fn settings_json(home: &Path) -> Result<serde_json::Value> {
    Ok(serde_json::json!({
        "home": canonical(home).display().to_string(),
        "version": env!("CARGO_PKG_VERSION"),
        "service": service_json(),
    }))
}

fn canonical(home: &Path) -> PathBuf {
    std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf())
}

/// The boot service as `veilbridge service status` sees it, plus whether the manager
/// reports it running (`null` where systemd/launchd cannot be asked).
fn service_json() -> serde_json::Value {
    serde_json::json!({ "installed": service::installed(), "active": service::active(), "manager": manager_name() })
}

fn manager_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "launchd"
    } else if cfg!(target_os = "linux") {
        "systemd"
    } else {
        "unknown"
    }
}

/// Install the user-level boot service, as `veilbridge service install` does (no root).
async fn api_service_install(State(state): State<Arc<AppState>>) -> Response {
    if let Err(e) = service::require_supported() {
        return error(StatusCode::NOT_IMPLEMENTED, &format!("{e}"));
    }
    let home = state.home.clone();
    match blocking(move || {
        let exe = std::env::current_exe().context("cannot find this program's own path")?;
        let home = canonical(&home);
        let running = Client::connect(&crate::socket_path(&home)).is_ok();
        service::install(&exe, &home, None, true, running)?;
        Ok(service_json())
    })
    .await
    {
        Ok(v) => Json(v).into_response(),
        Err(response) => response,
    }
}

/// Stop and remove it again, as `veilbridge service uninstall` does.
async fn api_service_uninstall() -> Response {
    if let Err(e) = service::require_supported() {
        return error(StatusCode::NOT_IMPLEMENTED, &format!("{e}"));
    }
    match blocking(move || {
        service::uninstall(None, true)?;
        Ok(service_json())
    })
    .await
    {
        Ok(v) => Json(v).into_response(),
        Err(response) => response,
    }
}

/// Run a blocking job off the async workers; its error becomes a 500 with the message.
async fn blocking<T: Send + 'static>(job: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T, Response> {
    match tokio::task::spawn_blocking(job).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(e)) => Err(error(StatusCode::INTERNAL_SERVER_ERROR, &format!("{e:#}"))),
        Err(_) => Err(error(StatusCode::INTERNAL_SERVER_ERROR, "internal error")),
    }
}

#[cfg(unix)]
fn agents_report() -> Vec<serde_json::Value> {
    use crate::integrity::Layer;
    // The same folders `hooks check` and the launcher use.
    let managed_dir = crate::default_managed_dir();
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
            serde_json::json!({ "agent": agent, "layer": layer, "problems": problems, "mcp": crate::mcp_registered(agent), "instructions": crate::skill_installed(agent), "paths": agent_paths(agent) })
        })
        .collect()
}

/// Where one agent keeps its files, by kind, with whether an environment variable moved
/// them. The path helpers are the CLI's own, so the dashboard reports exactly what a
/// terminal command on this machine would use (a local path is not a secret).
#[cfg(unix)]
fn agent_paths(agent: &str) -> serde_json::Value {
    // The same marker as the UI expects: "default", or the variable that moved it.
    let variable = config_source(agent);
    let source = if variable == "default" { variable.to_string() } else { format!("env:{variable}") };
    let entries: [(&str, Result<PathBuf>); 4] = [
        ("config", crate::agent_dir(agent, None)),
        ("settings", crate::agent_settings(agent, None)),
        ("mcp", crate::mcp_file(agent)),
        ("instructions", crate::skill_file(agent, None).map(|(file, _)| file)),
    ];
    let mut out = serde_json::Map::new();
    for (kind, path) in entries {
        let entry = match path {
            Ok(path) => serde_json::json!({ "path": path.display().to_string(), "source": source }),
            Err(e) => serde_json::json!({ "error": format!("{e:#}"), "source": source }),
        };
        out.insert(kind.to_string(), entry);
    }
    serde_json::Value::Object(out)
}

/// The variable that moved this agent's config folder, if one did: the agent's own
/// config variable, or `XDG_CONFIG_HOME` where it follows it (OpenCode).
#[cfg(unix)]
fn config_source(agent: &str) -> &'static str {
    let Some(spec) = crate::agents::spec(agent) else { return "default" };
    if std::env::var_os(spec.config_env).is_some() {
        return spec.config_env;
    }
    if spec.xdg_subdir.is_some() && std::env::var_os("XDG_CONFIG_HOME").is_some() {
        return "XDG_CONFIG_HOME";
    }
    "default"
}

/// The tail of the denial log the hooks write, newest first. Each line was already
/// sanitized by the hook: a kind of secret, never a value.
async fn api_activity(State(state): State<Arc<AppState>>) -> Response {
    Json(serde_json::json!({ "lines": activity_lines(&state.home) })).into_response()
}

#[derive(Deserialize)]
struct AuditQuery {
    limit: Option<String>,
}

/// The auth audit and the hook denials, merged, newest first.
async fn api_audit(State(state): State<Arc<AppState>>, Query(q): Query<AuditQuery>) -> Response {
    let limit = match q.limit.as_deref() {
        None => 200,
        Some(s) => match s.parse::<usize>() {
            Ok(n) if (1..=1000).contains(&n) => n,
            _ => return error(StatusCode::BAD_REQUEST, "limit must be 1 to 1000"),
        },
    };
    Json(serde_json::json!({ "lines": audit_lines(&state.home, limit) })).into_response()
}

const MAX_ACTIVITY_BYTES: u64 = 256 * 1024;
const MAX_ACTIVITY_LINES: usize = 200;
const MAX_ACTIVITY_LINE: usize = 512;

fn activity_lines(home: &Path) -> Vec<String> {
    let mut lines = log_tail(&home.join("denials.log"), MAX_ACTIVITY_BYTES, MAX_ACTIVITY_LINES, MAX_ACTIVITY_LINE);
    lines.reverse();
    lines
}

fn audit_lines(home: &Path, limit: usize) -> Vec<String> {
    let mut lines = log_tail(&home.join(AUTH_LOG), MAX_ACTIVITY_BYTES, limit, MAX_ACTIVITY_LINE);
    lines.extend(log_tail(&home.join("denials.log"), MAX_ACTIVITY_BYTES, limit, MAX_ACTIVITY_LINE));
    lines.sort_by_key(|line| std::cmp::Reverse(timestamp_of(line)));
    lines.truncate(limit);
    lines
}

fn timestamp_of(line: &str) -> u64 {
    line.split_whitespace().next().and_then(|t| t.parse().ok()).unwrap_or(0)
}

/// Read only the end of a log, so a huge one costs no more than a small one: at most
/// `max_bytes` from the end, `max_lines` lines, each cut to `max_line` characters.
fn log_tail(path: &Path, max_bytes: u64, max_lines: usize, max_line: usize) -> Vec<String> {
    use std::io::{Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else { return Vec::new() };
    let Ok(len) = file.metadata().map(|m| m.len()) else { return Vec::new() };
    let start = len.saturating_sub(max_bytes);
    if start > 0 && file.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut raw = Vec::new();
    if file.take(max_bytes).read_to_end(&mut raw).is_err() {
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
    let from = lines.len().saturating_sub(max_lines);
    lines.split_off(from).into_iter().map(|l| l.chars().take(max_line).collect()).collect()
}

const AUTH_LOG: &str = "auth.log";

/// Append one line to <home>/auth.log (0600). Events say what happened, never a
/// secret, a token, a password or a hash.
fn append_auth(home: &Path, event: &str) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(home);
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    if let Ok(mut file) = options.open(home.join(AUTH_LOG)) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = writeln!(file, "{now} {event}");
    }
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

    fn test_state() -> AppState {
        AppState {
            token: "SECRETSECRETSECRET".into(),
            port: 1,
            home: PathBuf::from("/h"),
            daemon: Mutex::new(None),
            sessions: Mutex::new(HashMap::new()),
            launch: Mutex::new(None),
            login_failures: Mutex::new(0),
            exchange_failures: Mutex::new(0),
            idle: Duration::from_secs(900),
            max: Duration::from_secs(8 * 3600),
        }
    }

    #[test]
    fn hosts_are_validated_deduped_and_kept_in_order() {
        let hosts = clean_hosts(&["github.com".into(), "github.com".into(), "registry.npmjs.org".into()]).unwrap();
        assert_eq!(hosts, ["github.com", "registry.npmjs.org"]);
        for bad in ["", "GitHub.com", "https://github.com", "github.com/api", "github.com:443", "github.com 443"] {
            assert!(clean_hosts(&[bad.into()]).is_err(), "{bad:?} was accepted");
        }
    }

    #[test]
    fn tokens_match_only_exactly() {
        assert!(token_matches("abcd", "abcd"));
        assert!(!token_matches("abce", "abcd"));
        assert!(!token_matches("abc", "abcd"));
        assert!(!token_matches("", "abcd"));
    }

    #[test]
    fn debug_never_shows_the_token() {
        assert!(!format!("{:?}", test_state()).contains("SECRET"));
    }

    #[test]
    fn sessions_expire_on_idle_or_absolute_age() {
        let now = Instant::now();
        let session = |idle: u64, age: u64| Session { csrf: "c".into(), created: now - Duration::from_secs(age), last_seen: now - Duration::from_secs(idle) };
        let (idle, max) = (Duration::from_secs(900), Duration::from_secs(8 * 3600));
        assert!(!session_expired(&session(10, 100), now, idle, max));
        assert!(session_expired(&session(901, 100), now, idle, max));
        assert!(session_expired(&session(10, 8 * 3600 + 1), now, idle, max), "the absolute maximum wins even when active");
    }
}
