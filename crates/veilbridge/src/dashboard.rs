//! The local web dashboard: a loopback-only page and API over the daemon's state.
//!
//! Every `/api/*` request needs the bearer token printed (once, in the URL) when the
//! dashboard starts; the page itself is open. The Host header must name this machine,
//! so a page that rebinds DNS to 127.0.0.1 cannot reach the API. Secret values never
//! pass through here: the daemon does not return them.

use std::fmt;
use std::io::{IsTerminal, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use serde::de::DeserializeOwned;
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
}

impl fmt::Debug for AppState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppState").field("token", &"[hidden]").field("port", &self.port).field("home", &self.home).field("daemon", &"[hidden]").finish()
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
        let state = Arc::new(AppState { token, port, home: config.home, daemon: Mutex::new(None) });
        let app = Router::new()
            .route("/api/status", get(api_status))
            .route("/api/secrets", get(api_secrets))
            .fallback(index)
            .layer(middleware::from_fn_with_state(state.clone(), guard))
            .with_state(state);
        axum::serve(listener, app).await?;
        Ok(())
    })
}

/// 32 random bytes as hex, from the OS.
fn random_token() -> Result<String> {
    // shortcut: the OS random device directly; add getrandom if this must run off Unix.
    let mut raw = [0u8; 32];
    std::fs::File::open("/dev/urandom").context("no OS random source for the dashboard token")?.read_exact(&mut raw).context("no OS random source for the dashboard token")?;
    Ok(raw.iter().map(|b| format!("{b:02x}")).collect())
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

/// Refuse any Host but this machine's (a DNS-rebinding guard), then require the token
/// on the API. The page and its assets stay open.
async fn guard(State(state): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if host != format!("127.0.0.1:{}", state.port) && host != format!("localhost:{}", state.port) {
        return error(StatusCode::FORBIDDEN, "forbidden");
    }
    if req.uri().path().starts_with("/api/") && !authorized(req.headers(), &state.token) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    next.run(req).await
}

fn authorized(headers: &HeaderMap, token: &str) -> bool {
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

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(serde_json::json!({ "error": message }))).into_response()
}

async fn api_status(State(state): State<Arc<AppState>>) -> Response {
    proxy::<StatusData>(state, IpcBody::Status).await
}

async fn api_secrets(State(state): State<Arc<AppState>>) -> Response {
    proxy::<SecretListData>(state, IpcBody::SecretList).await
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
    if daemon.is_none() {
        match Client::connect(&crate::socket_path(&state.home)) {
            Ok(client) => *daemon = Some(client),
            Err(_) => return Err(error(StatusCode::SERVICE_UNAVAILABLE, "daemon not running")),
        }
    }
    let reply = daemon.as_mut().expect("just connected").call(body);
    match reply {
        Ok(outcome) => outcome.into_data::<T>().map_err(|_| error(StatusCode::BAD_GATEWAY, "daemon error")),
        Err(_) => {
            // Drop the stale connection: the next request reconnects.
            *daemon = None;
            Err(error(StatusCode::SERVICE_UNAVAILABLE, "daemon not running"))
        }
    }
}

async fn index() -> impl IntoResponse {
    Html(INDEX_HTML)
}

/// Stands in until the real page is embedded.
const INDEX_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Veilbridge dashboard</title>
<style>body{font:15px/1.5 system-ui,sans-serif;margin:3rem auto;max-width:42rem;padding:0 1rem}code,pre{background:#f2f2f2;padding:.1em .3em}pre{padding:.5rem}</style>
</head>
<body>
<h1>Veilbridge dashboard</h1>
<p>The dashboard is running. The full interface will replace this page in a later update.</p>
<h2>API</h2>
<p>Requests to <code>/api/*</code> need the token that is in the URL the dashboard printed when it started:</p>
<pre>Authorization: Bearer &lt;token&gt;</pre>
<p><code>GET /api/status</code> returns the daemon's status. <code>GET /api/secrets</code> lists the secrets the daemon knows: names and sources, never values.</p>
</body>
</html>
"#;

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
        let state = AppState { token: "SECRETSECRETSECRET".into(), port: 1, home: PathBuf::from("/h"), daemon: Mutex::new(None) };
        assert!(!format!("{state:?}").contains("SECRET"));
    }
}
