//! Provider gateway: model requests are sanitized here, then forwarded.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::Response;
use axum::response::IntoResponse;
use axum::{Router, http::header};
use vb_core::policy::{MANAGED_POLICY_DIR, load_enforced};

pub struct GatewayConfig {
    pub port: u16,
    pub home: PathBuf,
    pub upstream_anthropic: String,
    pub upstream_openai: String,
    pub upstream_google: String,
    /// Also listen on this Unix socket (used by the sealed launcher's bridge).
    pub unix_socket: Option<PathBuf>,
}

const MAX_BODY: usize = 64 * 1024 * 1024;
const HOP_BY_HOP: [&str; 8] = ["connection", "keep-alive", "proxy-connection", "te", "trailer", "transfer-encoding", "upgrade", "proxy-authorization"];

struct AppState {
    cfg: GatewayConfig,
    client: reqwest::Client,
    session: String,
    /// Provider route names the policy allows; empty means every route.
    providers_allow: Vec<String>,
    // One shared daemon connection: reconnecting per check costs milliseconds
    // (the daemon's accept loop polls), and checks are sequential per request.
    daemon: std::sync::Mutex<Option<vb_ipc::Client>>,
}

pub fn run(config: GatewayConfig) -> Result<()> {
    // The policy is read from the user and managed layers only; any error in them
    // means nothing can be trusted, so the gateway refuses to start.
    let policy = load_enforced(&config.home, Path::new(MANAGED_POLICY_DIR))
        .map_err(|errors| anyhow::anyhow!("the policy has errors, so the gateway refuses to start: {}", errors.join("; ")))?;
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async move {
        // reqwest honors HTTPS_PROXY / HTTP_PROXY / ALL_PROXY and NO_PROXY from the
        // launcher's environment (system-proxy feature), like the egress proxy does.
        let client = reqwest::Client::builder().build().context("building HTTP client")?;
        let session = format!("gateway-{}", std::process::id());
        let port = config.port;
        let unix_path = config.unix_socket.clone();
        let state = Arc::new(AppState { cfg: config, client, session, providers_allow: policy.providers_allow, daemon: std::sync::Mutex::new(None) });
        let app = Router::new().fallback(handle).with_state(state);
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.context("binding gateway")?;
        #[cfg(unix)]
        let unix = match &unix_path {
            Some(path) => {
                let _ = std::fs::remove_file(path);
                let l = tokio::net::UnixListener::bind(path).with_context(|| format!("binding gateway socket {}", path.display()))?;
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
                }
                Some(l)
            }
            None => None,
        };
        #[cfg(not(unix))]
        let _ = &unix_path;
        println!("veilbridge serve gateway listening on {}", listener.local_addr()?);
        #[cfg(unix)]
        if let Some(unix) = unix {
            let app = app.clone();
            tokio::spawn(async move {
                let _ = axum::serve(unix, app).await;
            });
        }
        axum::serve(listener, app).await?;
        Ok(())
    })
}

async fn handle(State(st): State<Arc<AppState>>, req: Request) -> Response<Body> {
    match handle_inner(st, req).await {
        Ok(r) => r,
        Err(e) => (axum::http::StatusCode::BAD_GATEWAY, format!("veilbridge gateway error: {e:#}")).into_response(),
    }
}

async fn handle_inner(st: Arc<AppState>, req: Request) -> Result<Response<Body>> {
    let (mut parts, body) = req.into_parts();
    let path = parts.uri.path().to_string();
    let query = parts.uri.query().unwrap_or("").to_string();
    let mut segments = path.trim_start_matches('/').splitn(2, '/');
    let provider = segments.next().unwrap_or("").to_string();
    let rest = format!("/{}", segments.next().unwrap_or(""));
    // A provider route the policy does not name is refused before its body is read
    // or anything is forwarded.
    if !provider_allowed(&st.providers_allow, &provider) {
        return Ok(problem_response(
            axum::http::StatusCode::FORBIDDEN,
            &format!("Veilbridge's policy does not allow the {provider:?} provider, so this request was not forwarded."),
        ));
    }
    let upstream = match provider.as_str() {
        "anthropic" => &st.cfg.upstream_anthropic,
        "openai" => &st.cfg.upstream_openai,
        "google" => &st.cfg.upstream_google,
        other => anyhow::bail!("unknown route prefix {other:?} (anthropic, openai or google)"),
    };
    let body = axum::body::to_bytes(body, MAX_BODY).await.context("reading request body")?;
    // A compressed body would otherwise reach the sanitizer as bytes it cannot parse,
    // and be forwarded unscanned text. Decode what we can; refuse the rest.
    let body = match content_encoding(&parts.headers) {
        None => body,
        Some(enc) if enc == "gzip" => match gunzip(&body) {
            Ok(decoded) => decoded,
            Err(why) => return Ok(problem_response(axum::http::StatusCode::BAD_REQUEST, &format!("Veilbridge could not decode this gzip request body ({why}), so it was not forwarded."))),
        },
        Some(other) => {
            return Ok(problem_response(
                axum::http::StatusCode::UNSUPPORTED_MEDIA_TYPE,
                &format!("Veilbridge cannot read a request compressed with {other}, so it was not forwarded. Send it uncompressed or with gzip."),
            ));
        }
    };
    // The body is now plain: the upstream must not be told to decode it again.
    parts.headers.remove(header::CONTENT_ENCODING);
    let body = match prepare_body(&st, &body).await {
        Ok(b) => b,
        Err(reason) => return Ok(block_response(&reason)),
    };
    // Headers and the query string do not pass through the body sanitizer, so they
    // are scanned: a known or provider-format secret there would reach the provider
    // unchecked. Credential headers are exempt: the agent's own key must pass, and
    // the gateway is not the place that holds it.
    let mut extra: Vec<String> = Vec::new();
    if !query.is_empty() {
        extra.push(query.clone());
    }
    for (name, value) in parts.headers.iter() {
        if matches!(name.as_str(), "authorization" | "x-api-key" | "cookie" | "proxy-authorization") {
            continue;
        }
        if let Ok(v) = value.to_str() {
            extra.push(v.to_string());
        }
    }
    if !extra.is_empty() {
        let st2 = st.clone();
        let hit = tokio::task::spawn_blocking(move || with_daemon(&st2, |client| scan_extra_blocking(client, &extra)))
            .await
            .map_err(|_| anyhow::anyhow!("could not check the request headers"))?
            .map_err(anyhow::Error::msg)?;
        if let Some(reason) = hit {
            return Ok(block_response(&format!("Veilbridge blocked this request: {reason}. Nothing was sent to the provider.")));
        }
    }
    forward(&st, upstream, &rest, &query, parts, body).await
}

fn block_response(reason: &str) -> Response<Body> {
    let body = serde_json::json!({ "error": { "type": "veilbridge_blocked", "message": reason } }).to_string();
    Response::builder().status(403).header(header::CONTENT_TYPE, "application/json").body(Body::from(body)).expect("response builds")
}

/// Is this provider route allowed? An empty policy list allows every route; names
/// match case-insensitively and unknown ones are inert.
fn provider_allowed(allow: &[String], provider: &str) -> bool {
    allow.is_empty() || allow.iter().any(|p| p.eq_ignore_ascii_case(provider))
}

/// A request the gateway refuses to forward, in the same JSON shape as a block.
fn problem_response(status: axum::http::StatusCode, reason: &str) -> Response<Body> {
    let body = serde_json::json!({ "error": { "type": "veilbridge_blocked", "message": reason } }).to_string();
    Response::builder().status(status).header(header::CONTENT_TYPE, "application/json").body(Body::from(body)).expect("response builds")
}

/// The single content coding of the request, if any: `identity` and empty values mean
/// none, and a list of codings is returned as written so the caller refuses it.
fn content_encoding(headers: &axum::http::HeaderMap) -> Option<String> {
    let all: Vec<String> = headers
        .get_all(header::CONTENT_ENCODING)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty() && t != "identity")
        .collect();
    match all.len() {
        0 => None,
        1 => all.into_iter().next(),
        _ => Some(all.join(", ")),
    }
}

/// Decode a gzip body, refusing one that expands past the request limit.
fn gunzip(body: &[u8]) -> Result<Bytes, String> {
    use std::io::Read;
    let mut out = Vec::new();
    flate2::read::MultiGzDecoder::new(body)
        .take(MAX_BODY as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    if out.len() > MAX_BODY {
        return Err("it expands past the request size limit".into());
    }
    Ok(Bytes::from(out))
}

const SEP: &str = "\n\u{0}veilbridge-sep\u{0}\n";
const MIN_CHECKED: usize = 12;

/// Sanitize the request body; Err(reason) blocks it (nothing is forwarded).
async fn prepare_body(st: &Arc<AppState>, body: &Bytes) -> Result<Bytes, String> {
    match serde_json::from_slice::<serde_json::Value>(body) {
        Ok(value) => {
            // One blocking task per request: one daemon connection, no wakeups between steps.
            let st = st.clone();
            tokio::task::spawn_blocking(move || prepare_blocking(&st, value))
                .await
                .map_err(|_| "could not check this request for secrets".to_string())?
        }
        Err(_) => {
            residual_check(st, body).await?;
            Ok(body.clone())
        }
    }
}

fn prepare_blocking(st: &AppState, mut value: serde_json::Value) -> Result<Bytes, String> {
    let mut texts = Vec::new();
    collect_strings(&value, &mut texts);
    let mut guard = st.daemon.lock().map_err(|_| "could not check this request for secrets".to_string())?;
    if guard.is_none() {
        *guard = Some(vb_ipc::Client::connect(&crate::socket_path(&st.cfg.home)).map_err(|e| format!("could not check this request for secrets ({e})"))?);
    }
    let client = guard.as_mut().expect("just connected");
    let mut work = |client: &mut vb_ipc::Client| -> Result<Bytes, String> {
        let clean = sanitize_batch_blocking(client, &st.session, &texts)?;
        let mut i = 0;
        apply_strings(&mut value, &clean, &mut i);
        // Residual-scan only what the walk skipped (object keys and short
        // strings): the walked strings were just scanned by sanitize itself.
        let mut skipped = Vec::new();
        collect_skipped(&value, &mut skipped);
        // Keys and short strings with no digit, @ or scheme cannot hold a pattern
        // secret; skip the second scan for the common all-field-names case.
        let joined = skipped.join(SEP);
        if joined.bytes().any(|b| b.is_ascii_digit() || b == b'@') || joined.contains("://") {
            residual_check_blocking(client, &joined, true)?;
        }
        let serialized = serde_json::to_vec(&value).map_err(|e| format!("could not serialize the sanitized request ({e})"))?;
        Ok(Bytes::from(serialized))
    };
    let result = work(client);
    if result.is_err() {
        *guard = None;
    }
    result
}

/// Scan header values and the query string; only a known value or a provider-format
/// key blocks (entropy and PII would be noise there).
fn scan_extra_blocking(client: &mut vb_ipc::Client, texts: &[String]) -> Result<Option<String>, String> {
    use vb_ipc::{Body, ScanData};
    for t in texts {
        let outcome = client.call(Body::Scan { project: "gateway".into(), text: t.clone() }).map_err(|e| format!("could not check this request for secrets ({e})"))?;
        let data = outcome.into_data::<ScanData>().map_err(|(code, _)| format!("could not check this request for secrets ({code})"))?;
        if let Some(d) = data.detections.iter().find(|d| d.kind == "known" || d.kind == "pattern") {
            return Ok(Some(format!("a header or the query string contains {}", d.detail)));
        }
    }
    Ok(None)
}

fn collect_strings(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::String(s) => {
            if s.len() >= MIN_CHECKED {
                out.push(s.clone());
            }
        }
        serde_json::Value::Array(items) => items.iter().for_each(|item| collect_strings(item, out)),
        serde_json::Value::Object(map) => map.values().for_each(|item| collect_strings(item, out)),
        _ => {}
    }
}

fn collect_skipped(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::String(s) => {
            if s.len() < MIN_CHECKED && s.len() >= 3 {
                out.push(s.clone());
            }
        }
        serde_json::Value::Array(items) => items.iter().for_each(|item| collect_skipped(item, out)),
        serde_json::Value::Object(map) => {
            for (k, item) in map {
                if k.len() >= 3 {
                    out.push(k.clone());
                }
                collect_skipped(item, out);
            }
        }
        _ => {}
    }
}

fn apply_strings(v: &mut serde_json::Value, clean: &[String], i: &mut usize) {
    match v {
        serde_json::Value::String(s) => {
            if s.len() >= MIN_CHECKED {
                if let Some(replacement) = clean.get(*i) {
                    *s = replacement.clone();
                }
                *i += 1;
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(|item| apply_strings(item, clean, i)),
        serde_json::Value::Object(map) => map.values_mut().for_each(|item| apply_strings(item, clean, i)),
        _ => {}
    }
}

fn with_daemon<R>(st: &AppState, f: impl FnOnce(&mut vb_ipc::Client) -> Result<R, String>) -> Result<R, String> {
    let mut guard = st.daemon.lock().map_err(|_| "could not check this request for secrets".to_string())?;
    if guard.is_none() {
        *guard = Some(vb_ipc::Client::connect(&crate::socket_path(&st.cfg.home)).map_err(|e| format!("could not check this request for secrets ({e})"))?);
    }
    match f(guard.as_mut().expect("just connected")) {
        Ok(r) => Ok(r),
        Err(e) => {
            *guard = None;
            Err(e)
        }
    }
}

fn sanitize_batch_blocking(client: &mut vb_ipc::Client, session: &str, texts: &[String]) -> Result<Vec<String>, String> {
    use vb_ipc::{Body, SanitizeData};
    let one = |client: &mut vb_ipc::Client, text: &str| -> Result<String, String> {
        let outcome = client
            .call(Body::Sanitize { project: "gateway".into(), session: session.into(), text: text.into() })
            .map_err(|e| format!("could not check this request for secrets ({e})"))?;
        outcome
            .into_data::<SanitizeData>()
            .map(|d| d.text)
            .map_err(|(code, _)| format!("could not check this request for secrets ({code})"))
    };
    if texts.len() == 1 {
        return Ok(vec![one(client, &texts[0])?]);
    }
    if let Ok(clean) = one(client, &texts.join(SEP)) {
        let parts: Vec<String> = clean.split(SEP).map(str::to_string).collect();
        if parts.len() == texts.len() {
            return Ok(parts);
        }
    }
    texts.iter().map(|t| one(client, t)).collect()
}

async fn residual_check(st: &Arc<AppState>, bytes: &[u8]) -> Result<(), String> {
    let text = String::from_utf8_lossy(bytes).to_string();
    let st = st.clone();
    tokio::task::spawn_blocking(move || with_daemon(&st, |client| residual_check_blocking(client, &text, false)))
        .await
        .map_err(|_| "could not check this request for secrets".to_string())?
}

fn residual_check_blocking(client: &mut vb_ipc::Client, text: &str, joined: bool) -> Result<(), String> {
    use vb_ipc::{Body, ScanData};
    let outcome = client
        .call(Body::Scan { project: "gateway".into(), text: text.into() })
        .map_err(|e| format!("could not check this request for secrets ({e})"))?;
    let data = outcome.into_data::<ScanData>().map_err(|(code, _)| format!("could not check this request for secrets ({code})"))?;
    // Entropy-only hits and our own placeholders do not block; in joined mode a hit
    // must lie inside one segment (cross-SEP spans are serialization artifacts).
    let mut bounds = Vec::new();
    if joined {
        let mut at = 0;
        for part in text.split(SEP) {
            bounds.push((at, at + part.len()));
            at += part.len() + SEP.len();
        }
    }
    let firm: Vec<_> = data
        .detections
        .iter()
        .filter(|d| d.kind != "high_entropy")
        .filter(|d| {
            let slice = &text[d.start..d.end];
            let placeholder = slice.starts_with("<S") && slice.ends_with('>') && slice[2..slice.len().saturating_sub(1)].chars().all(|c| c.is_ascii_digit());
            !placeholder && !slice.contains("REDACTED")
        })
        .filter(|d| !joined || bounds.iter().any(|&(s, e)| s <= d.start && d.end <= e))
        .collect();
    if firm.is_empty() {
        return Ok(());
    }
    let first = firm[0];
    Err(format!(
        "Veilbridge blocked this request: it still contains {} ({}). Nothing was sent to the provider.",
        first.detail,
        firm.len()
    ))
}

async fn forward(st: &AppState, upstream: &str, rest: &str, query: &str, parts: axum::http::request::Parts, body: Bytes) -> Result<Response<Body>> {
    let mut url = format!("{}{}", upstream.trim_end_matches('/'), rest);
    if !query.is_empty() {
        url.push('?');
        url.push_str(query);
    }
    let mut headers = parts.headers.clone();
    headers.remove(header::HOST);
    headers.remove(header::CONTENT_LENGTH);
    for h in HOP_BY_HOP {
        headers.remove(h);
    }
    let resp = st.client.request(parts.method.clone(), &url).headers(headers).body(body).send().await.with_context(|| format!("forwarding to {upstream}"))?;
    let mut out = Response::builder().status(resp.status());
    for (k, v) in resp.headers() {
        let name = k.as_str();
        if name != "content-length" && !HOP_BY_HOP.contains(&name) {
            out = out.header(k, v);
        }
    }
    Ok(out.body(Body::from_stream(resp.bytes_stream()))?)
}
