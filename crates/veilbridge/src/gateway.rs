//! Provider gateway: model requests are sanitized here, then forwarded.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::Response;
use axum::response::IntoResponse;
use axum::{Router, http::header};

pub struct GatewayConfig {
    pub port: u16,
    pub home: PathBuf,
    pub upstream_anthropic: String,
    pub upstream_openai: String,
    pub upstream_google: String,
}

const MAX_BODY: usize = 64 * 1024 * 1024;
const HOP_BY_HOP: [&str; 8] = ["connection", "keep-alive", "proxy-connection", "te", "trailer", "transfer-encoding", "upgrade", "proxy-authorization"];

struct AppState {
    cfg: GatewayConfig,
    client: reqwest::Client,
    session: String,
}

pub fn run(config: GatewayConfig) -> Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async move {
        let client = reqwest::Client::builder().no_proxy().build().context("building HTTP client")?;
        let session = format!("gateway-{}", std::process::id());
        let port = config.port;
        let state = Arc::new(AppState { cfg: config, client, session });
        let app = Router::new().fallback(handle).with_state(state);
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.context("binding gateway")?;
        println!("veilbridge gateway listening on {}", listener.local_addr()?);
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
    let (parts, body) = req.into_parts();
    let body = axum::body::to_bytes(body, MAX_BODY).await.context("reading request body")?;
    let path = parts.uri.path().to_string();
    let query = parts.uri.query().unwrap_or("").to_string();
    let mut segments = path.trim_start_matches('/').splitn(2, '/');
    let provider = segments.next().unwrap_or("").to_string();
    let rest = format!("/{}", segments.next().unwrap_or(""));
    let upstream = match provider.as_str() {
        "anthropic" => &st.cfg.upstream_anthropic,
        "openai" => &st.cfg.upstream_openai,
        "google" => &st.cfg.upstream_google,
        other => anyhow::bail!("unknown route prefix {other:?} (anthropic, openai or google)"),
    };
    let body = match prepare_body(&st, &body).await {
        Ok(b) => b,
        Err(reason) => return Ok(block_response(&reason)),
    };
    forward(&st, upstream, &rest, &query, parts, body).await
}

fn block_response(reason: &str) -> Response<Body> {
    let body = serde_json::json!({ "error": { "type": "veilbridge_blocked", "message": reason } }).to_string();
    Response::builder().status(403).header(header::CONTENT_TYPE, "application/json").body(Body::from(body)).expect("response builds")
}

const SEP: &str = "\n\u{0}veilbridge-sep\u{0}\n";
const MIN_CHECKED: usize = 12;

/// Sanitize the request body; Err(reason) blocks it (nothing is forwarded).
async fn prepare_body(st: &AppState, body: &Bytes) -> Result<Bytes, String> {
    match serde_json::from_slice::<serde_json::Value>(body) {
        Ok(mut value) => {
            let mut texts = Vec::new();
            collect_strings(&value, &mut texts);
            let clean = sanitize_batch(st, texts).await?;
            let mut i = 0;
            apply_strings(&mut value, &clean, &mut i);
            // Residual-scan the sanitized strings themselves, not the serialized
            // body: escaped newlines in JSON text let patterns match across
            // string boundaries there, inventing spans that are not secrets.
            let mut sanitized = Vec::new();
            collect_strings(&value, &mut sanitized);
            residual_check_strings(st, &sanitized).await?;
            let serialized = serde_json::to_vec(&value).map_err(|e| format!("could not serialize the sanitized request ({e})"))?;
            Ok(Bytes::from(serialized))
        }
        Err(_) => {
            residual_check(st, body).await?;
            Ok(body.clone())
        }
    }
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

fn daemon_socket(st: &AppState) -> PathBuf {
    crate::socket_path(&st.cfg.home)
}

/// One IPC connection per call; the daemon is local and answers in microseconds.
async fn sanitize_batch(st: &AppState, texts: Vec<String>) -> Result<Vec<String>, String> {
    if texts.is_empty() {
        return Ok(vec![]);
    }
    let socket = daemon_socket(st);
    let session = st.session.clone();
    tokio::task::spawn_blocking(move || sanitize_batch_blocking(&socket, &session, &texts))
        .await
        .map_err(|_| "could not check this request for secrets".to_string())?
}

fn sanitize_batch_blocking(socket: &std::path::Path, session: &str, texts: &[String]) -> Result<Vec<String>, String> {
    use vb_ipc::{Body, Client, SanitizeData};
    let mut client = Client::connect(socket).map_err(|e| format!("could not check this request for secrets ({e})"))?;
    let one = |client: &mut Client, text: &str| -> Result<String, String> {
        let outcome = client
            .call(Body::Sanitize { project: "gateway".into(), session: session.into(), text: text.into() })
            .map_err(|e| format!("could not check this request for secrets ({e})"))?;
        outcome
            .into_data::<SanitizeData>()
            .map(|d| d.text)
            .map_err(|(code, _)| format!("could not check this request for secrets ({code})"))
    };
    if texts.len() == 1 {
        return Ok(vec![one(&mut client, &texts[0])?]);
    }
    if let Ok(clean) = one(&mut client, &texts.join(SEP)) {
        let parts: Vec<String> = clean.split(SEP).map(str::to_string).collect();
        if parts.len() == texts.len() {
            return Ok(parts);
        }
    }
    texts.iter().map(|t| one(&mut client, t)).collect()
}

/// Scan the sanitized strings joined by SEP; block only on a firm hit that lies
/// wholly inside one string (cross-boundary spans are serialization artifacts).
async fn residual_check_strings(st: &AppState, texts: &[String]) -> Result<(), String> {
    if texts.is_empty() {
        return Ok(());
    }
    let joined = texts.join(SEP);
    let socket = daemon_socket(st);
    tokio::task::spawn_blocking(move || residual_check_blocking(&socket, &joined, true))
        .await
        .map_err(|_| "could not check this request for secrets".to_string())?
}

async fn residual_check(st: &AppState, bytes: &[u8]) -> Result<(), String> {
    let socket = daemon_socket(st);
    let text = String::from_utf8_lossy(bytes).to_string();
    tokio::task::spawn_blocking(move || residual_check_blocking(&socket, &text, false))
        .await
        .map_err(|_| "could not check this request for secrets".to_string())?
}

fn residual_check_blocking(socket: &std::path::Path, text: &str, joined: bool) -> Result<(), String> {
    use vb_ipc::{Body, Client, ScanData};
    let mut client = Client::connect(socket).map_err(|e| format!("could not check this request for secrets ({e})"))?;
    let outcome = client
        .call(Body::Scan { project: "gateway".into(), text: text.into() })
        .map_err(|e| format!("could not check this request for secrets ({e})"))?;
    let data = outcome.into_data::<ScanData>().map_err(|(code, _)| format!("could not check this request for secrets ({code})"))?;
    // Heuristic entropy hits alone do not block: serialized requests contain
    // session ids and other random-looking strings they flag reliably. Hits on
    // our own placeholders are the sanitizer's output, not a residual secret.
    // In joined mode a hit must lie wholly inside one segment: a span crossing
    // a SEP boundary is a serialization artifact, not a forwarded secret.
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
