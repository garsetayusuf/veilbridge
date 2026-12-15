//! Capture endpoint: plays the model provider for the agent under test.
//!
//! Every request is recorded to disk for the leak scan, with credentials removed.
//! In `forward` mode the request is then sent unchanged to the real provider and
//! the response streamed back. In `script` mode a canned "OK" reply is returned,
//! which is enough to capture the first model request without any API spend.

use std::collections::HashMap;
use std::io::Read;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use anyhow::{Context, Result, anyhow};
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Record, then forward to the real provider (needs the agent's own credentials).
    Forward,
    /// Record, then answer with a canned reply. First model turn only; no API spend.
    Script,
}

/// Default upstream for each route prefix: `/anthropic/...`, `/openai/...`, `/google/...`.
pub fn default_upstreams() -> HashMap<String, String> {
    HashMap::from([
        ("anthropic".into(), "https://api.anthropic.com".into()),
        ("openai".into(), "https://api.openai.com".into()),
        ("google".into(), "https://generativelanguage.googleapis.com".into()),
        ("deepseek".into(), "https://api.deepseek.com".into()),
    ])
}

/// Request headers whose values are credentials: never written to disk.
const SECRET_HEADERS: [&str; 6] = [
    "authorization",
    "x-api-key",
    "x-goog-api-key",
    "cookie",
    "proxy-authorization",
    "api-key",
];

/// Query parameters whose values are credentials (Gemini accepts `?key=`).
const SECRET_QUERY: [&str; 2] = ["key", "api_key"];

/// Hop-by-hop headers that a proxy must not copy.
const HOP_BY_HOP: [&str; 7] = [
    "connection",
    "keep-alive",
    "proxy-connection",
    "transfer-encoding",
    "upgrade",
    "te",
    "trailer",
];

const MAX_BODY: usize = 64 * 1024 * 1024;

/// A tool call the scripted provider asks the agent to make on its first real
/// request, so tool-driven leak paths can be exercised without any API spend.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub name: String,
    pub input: serde_json::Value,
}

pub struct CaptureConfig {
    pub dir: PathBuf,
    pub mode: Mode,
    pub upstreams: HashMap<String, String>,
    /// Script mode, Anthropic format only: answer successive main-loop requests
    /// (any conversation, subagents included) with these tool calls in order, and
    /// "OK" once they are used up.
    pub tools: Vec<ToolCall>,
}

struct AppState {
    cfg: CaptureConfig,
    seq: AtomicU64,
    tool_next: AtomicUsize,
    client: reqwest::Client,
}

pub struct CaptureServer {
    pub addr: SocketAddr,
    handle: JoinHandle<()>,
    state: Arc<AppState>,
}

impl CaptureServer {
    pub async fn start(listen: SocketAddr, cfg: CaptureConfig) -> Result<CaptureServer> {
        std::fs::create_dir_all(&cfg.dir)?;
        let client = reqwest::Client::builder()
            .no_proxy() // the capture endpoint must not loop through the egress proxy
            .build()
            .context("building HTTP client")?;
        let state = Arc::new(AppState { cfg, seq: AtomicU64::new(0), tool_next: AtomicUsize::new(0), client });
        let app = Router::new().fallback(handle).with_state(state.clone());
        let listener = TcpListener::bind(listen).await.context("binding capture endpoint")?;
        let addr = listener.local_addr()?;
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Ok(CaptureServer { addr, handle, state })
    }

    /// Base URL to put in the agent's provider setting, without a route prefix.
    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// How many scripted tool calls have been handed to the agent so far.
    pub fn tools_consumed(&self) -> usize {
        self.state.tool_next.load(Ordering::SeqCst)
    }

    pub fn stop(self) {
        self.handle.abort();
    }
}

async fn handle(State(st): State<Arc<AppState>>, req: Request) -> Response {
    match handle_inner(st, req).await {
        Ok(r) => r,
        Err(e) => (StatusCode::BAD_GATEWAY, format!("vb-harness capture error: {e:#}")).into_response(),
    }
}

#[derive(Serialize)]
struct RecordMeta<'a> {
    seq: u64,
    method: &'a str,
    path: &'a str,
    query: String,
    headers: Vec<(String, String)>,
    body_bytes: usize,
    /// Content-Encoding of the body, when it could not be decoded for scanning.
    body_unscanned_encoding: Option<String>,
}

async fn handle_inner(st: Arc<AppState>, req: Request) -> Result<Response> {
    let (parts, body) = req.into_parts();
    let body = axum::body::to_bytes(body, MAX_BODY).await.context("reading request body")?;
    let seq = st.seq.fetch_add(1, Ordering::SeqCst) + 1;

    let path = parts.uri.path().to_string();
    let query = parts.uri.query().unwrap_or("");
    record(&st.cfg.dir, seq, parts.method.as_str(), &path, query, &parts.headers, &body)?;

    let mut segments = path.trim_start_matches('/').splitn(2, '/');
    let provider = segments.next().unwrap_or("").to_string();
    let rest = format!("/{}", segments.next().unwrap_or(""));

    match st.cfg.mode {
        Mode::Script => {
            let google = provider == "google" && rest.contains("enerateContent");
            let anthropic = provider == "anthropic" && rest.ends_with("/messages");
            let openai = provider == "openai" && rest.ends_with("/responses");
            if ((anthropic || google) && is_main_request(&body)) || (openai && is_main_responses_request(&body)) {
                loop {
                    let i = st.tool_next.load(Ordering::SeqCst);
                    let Some(tool) = st.cfg.tools.get(i) else { break };
                    if st.tool_next.compare_exchange(i, i + 1, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                        return Ok(if google {
                            gemini_function_call(tool, &rest)
                        } else if openai {
                            responses_custom_call(tool, i, &body)
                        } else {
                            tool_use_reply(tool, i, &body)
                        });
                    }
                }
            }
            Ok(scripted(&provider, &rest, &body))
        }
        Mode::Forward => {
            let upstream = st
                .cfg
                .upstreams
                .get(&provider)
                .ok_or_else(|| anyhow!("no upstream for route prefix {provider:?}"))?;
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
            let resp = st
                .client
                .request(parts.method.clone(), &url)
                .headers(headers)
                .body(body)
                .send()
                .await
                .with_context(|| format!("forwarding to {upstream}"))?;
            let mut out = Response::builder().status(resp.status());
            for (k, v) in resp.headers() {
                let name = k.as_str();
                if name != "content-length" && !HOP_BY_HOP.contains(&name) {
                    out = out.header(k, v);
                }
            }
            Ok(out.body(Body::from_stream(resp.bytes_stream()))?)
        }
    }
}

fn record(
    dir: &std::path::Path,
    seq: u64,
    method: &str,
    path: &str,
    query: &str,
    headers: &HeaderMap,
    body: &Bytes,
) -> Result<()> {
    let headers_out: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| {
            let name = k.as_str().to_string();
            let value = if SECRET_HEADERS.contains(&name.as_str()) {
                "[credential removed]".to_string()
            } else {
                String::from_utf8_lossy(v.as_bytes()).into_owned()
            };
            (name, value)
        })
        .collect();
    let query_out: String = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, _)) if SECRET_QUERY.contains(&k) => format!("{k}=[credential removed]"),
            _ => p.to_string(),
        })
        .collect::<Vec<_>>()
        .join("&");

    let encoding = headers
        .get(header::CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_ascii_lowercase());
    let (scan_body, unscanned) = match encoding.as_deref() {
        None | Some("") | Some("identity") => (body.to_vec(), None),
        Some("gzip") => decode(flate2::read::GzDecoder::new(&body[..]), encoding),
        Some("deflate") => decode(flate2::read::ZlibDecoder::new(&body[..]), encoding),
        Some(other) => (body.to_vec(), Some(other.to_string())),
    };

    let meta = RecordMeta {
        seq,
        method,
        path,
        query: query_out,
        headers: headers_out,
        body_bytes: body.len(),
        body_unscanned_encoding: unscanned,
    };
    std::fs::write(dir.join(format!("req-{seq:06}.meta.json")), serde_json::to_vec_pretty(&meta)?)?;
    std::fs::write(dir.join(format!("req-{seq:06}.body")), scan_body)?;
    Ok(())
}

fn decode(mut r: impl Read, encoding: Option<String>) -> (Vec<u8>, Option<String>) {
    let mut out = Vec::new();
    match r.read_to_end(&mut out) {
        Ok(_) => (out, None),
        Err(_) => (Vec::new(), encoding),
    }
}

/// Canned replies in each provider's wire format, streaming when the request asks
/// for it. Best effort: enough for an agent to finish its first turn.
fn scripted(provider: &str, rest: &str, body: &[u8]) -> Response {
    let req: serde_json::Value = serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
    let stream = req.get("stream").and_then(|v| v.as_bool()).unwrap_or(false)
        || rest.contains("streamGenerateContent");
    let model = req.get("model").and_then(|v| v.as_str()).unwrap_or("vb-canary-model").to_string();
    let text = "OK";

    match provider {
        "anthropic" | "deepseek" if rest.ends_with("/count_tokens") => {
            json(serde_json::json!({ "input_tokens": 1 }))
        }
        "anthropic" if rest.ends_with("/messages") => {
            let message = |content: serde_json::Value, stop: serde_json::Value| {
                serde_json::json!({
                    "id": "msg_vbcanary", "type": "message", "role": "assistant", "model": model,
                    "content": content, "stop_reason": stop, "stop_sequence": null,
                    "usage": { "input_tokens": 1, "output_tokens": 1 }
                })
            };
            if !stream {
                return json(message(serde_json::json!([{ "type": "text", "text": text }]), "end_turn".into()));
            }
            sse(&[
                ("message_start", serde_json::json!({ "type": "message_start", "message": message(serde_json::json!([]), serde_json::Value::Null) })),
                ("content_block_start", serde_json::json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } })),
                ("content_block_delta", serde_json::json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": text } })),
                ("content_block_stop", serde_json::json!({ "type": "content_block_stop", "index": 0 })),
                ("message_delta", serde_json::json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn", "stop_sequence": null }, "usage": { "output_tokens": 1 } })),
                ("message_stop", serde_json::json!({ "type": "message_stop" })),
            ], false)
        }
        "openai" | "deepseek" if rest.ends_with("/chat/completions") => {
            if !stream {
                return json(serde_json::json!({
                    "id": "chatcmpl-vbcanary", "object": "chat.completion", "created": 0, "model": model,
                    "choices": [{ "index": 0, "message": { "role": "assistant", "content": text }, "finish_reason": "stop" }],
                    "usage": { "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2 }
                }));
            }
            let chunk = |delta: serde_json::Value, finish: serde_json::Value| serde_json::json!({
                "id": "chatcmpl-vbcanary", "object": "chat.completion.chunk", "created": 0, "model": model,
                "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }]
            });
            sse(&[
                ("", chunk(serde_json::json!({ "role": "assistant", "content": text }), serde_json::Value::Null)),
                ("", chunk(serde_json::json!({}), "stop".into())),
            ], true)
        }
        "openai" if rest.ends_with("/responses") => {
            let done = serde_json::json!({
                "id": "resp_vbcanary", "object": "response", "status": "completed", "model": model,
                "output": [{ "type": "message", "id": "msg_vbcanary", "role": "assistant", "status": "completed",
                             "content": [{ "type": "output_text", "text": text, "annotations": [] }] }],
                "usage": { "input_tokens": 1, "output_tokens": 1, "total_tokens": 2 }
            });
            if !stream {
                return json(done);
            }
            sse(&[
                ("response.created", serde_json::json!({ "type": "response.created", "response": { "id": "resp_vbcanary", "object": "response", "status": "in_progress", "output": [] } })),
                ("response.output_text.delta", serde_json::json!({ "type": "response.output_text.delta", "item_id": "msg_vbcanary", "output_index": 0, "content_index": 0, "delta": text })),
                ("response.completed", serde_json::json!({ "type": "response.completed", "response": done })),
            ], false)
        }
        "google" if rest.contains("generateContent") || rest.contains("streamGenerateContent") => {
            let reply = serde_json::json!({
                "candidates": [{ "content": { "role": "model", "parts": [{ "text": text }] }, "finishReason": "STOP", "index": 0 }],
                "usageMetadata": { "promptTokenCount": 1, "candidatesTokenCount": 1, "totalTokenCount": 2 }
            });
            if stream { sse(&[("", reply)], false) } else { json(reply) }
        }
        _ => (StatusCode::NOT_FOUND, json_body(serde_json::json!({ "error": { "message": "vb-harness script mode: no canned reply for this route" } }))).into_response(),
    }
}

fn json_body(v: serde_json::Value) -> ([(header::HeaderName, HeaderValue); 1], String) {
    ([(header::CONTENT_TYPE, HeaderValue::from_static("application/json"))], v.to_string())
}

fn json(v: serde_json::Value) -> Response {
    json_body(v).into_response()
}

fn sse(events: &[(&str, serde_json::Value)], openai_done: bool) -> Response {
    let mut out = String::new();
    for (name, data) in events {
        if !name.is_empty() {
            out.push_str(&format!("event: {name}\n"));
        }
        out.push_str(&format!("data: {data}\n\n"));
    }
    if openai_done {
        out.push_str("data: [DONE]\n\n");
    }
    ([(header::CONTENT_TYPE, HeaderValue::from_static("text/event-stream"))], out).into_response()
}

/// A main-loop request: it carries tool definitions. Title, quota and summary side
/// requests carry none. Script steps are consumed in order across all such
/// requests, so a chain (load a tool, then call it) and subagents both work, and
/// once the steps are used up every request is answered "OK".
fn is_main_request(body: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("tools").and_then(|t| t.as_array()).map(|t| !t.is_empty()))
        .unwrap_or(false)
}

/// An Anthropic Messages reply that asks the agent to run one tool.
fn tool_use_reply(tool: &ToolCall, step: usize, body: &[u8]) -> Response {
    // Ids must be unique within a conversation or the agent rejects the reply.
    let id = format!("toolu_vbcanary_{step}");
    let req: serde_json::Value = serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
    let stream = req.get("stream").and_then(|v| v.as_bool()).unwrap_or(false);
    let model = req.get("model").and_then(|v| v.as_str()).unwrap_or("vb-canary-model").to_string();
    let block = serde_json::json!({ "type": "tool_use", "id": id, "name": tool.name, "input": tool.input });
    let message = |content: serde_json::Value, stop: serde_json::Value| {
        serde_json::json!({
            "id": format!("msg_vbcanary_tool_{step}"), "type": "message", "role": "assistant", "model": model,
            "content": content, "stop_reason": stop, "stop_sequence": null,
            "usage": { "input_tokens": 1, "output_tokens": 1 }
        })
    };
    if !stream {
        return json(message(serde_json::json!([block]), "tool_use".into()));
    }
    sse(&[
        ("message_start", serde_json::json!({ "type": "message_start", "message": message(serde_json::json!([]), serde_json::Value::Null) })),
        ("content_block_start", serde_json::json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "tool_use", "id": id, "name": tool.name, "input": {} } })),
        ("content_block_delta", serde_json::json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "input_json_delta", "partial_json": tool.input.to_string() } })),
        ("content_block_stop", serde_json::json!({ "type": "content_block_stop", "index": 0 })),
        ("message_delta", serde_json::json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use", "stop_sequence": null }, "usage": { "output_tokens": 1 } })),
        ("message_stop", serde_json::json!({ "type": "message_stop" })),
    ], false)
}

/// A Gemini `generateContent` reply that asks the agent to run one function.
fn gemini_function_call(tool: &ToolCall, rest: &str) -> Response {
    let reply = serde_json::json!({
        "candidates": [{
            "content": { "role": "model", "parts": [{ "functionCall": { "name": tool.name, "args": tool.input } }] },
            "finishReason": "STOP", "index": 0
        }],
        "usageMetadata": { "promptTokenCount": 1, "candidatesTokenCount": 1, "totalTokenCount": 2 }
    });
    if rest.contains("streamGenerateContent") { sse(&[("", reply)], false) } else { json(reply) }
}

/// A Responses API main request: the agent's tool list rides in `tools` or, for
/// Codex, in an `additional_tools` input item, and `tool_choice` is set.
fn is_main_responses_request(body: &[u8]) -> bool {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else {
        return false;
    };
    let tools = v.get("tools").and_then(|t| t.as_array()).is_some_and(|t| !t.is_empty());
    let nested = memchr::memmem::find(body, b"\"additional_tools\"").is_some();
    v.get("input").is_some() && (tools || nested)
}

/// A Responses API reply asking the agent to run a custom (freeform) tool. A string
/// input is sent as the raw tool input; anything else is sent as JSON text.
fn responses_custom_call(tool: &ToolCall, step: usize, body: &[u8]) -> Response {
    let req: serde_json::Value = serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
    let stream = req.get("stream").and_then(|v| v.as_bool()).unwrap_or(false);
    let model = req.get("model").and_then(|v| v.as_str()).unwrap_or("vb-canary-model").to_string();
    let input = match &tool.input {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let item_id = format!("ctc_vbcanary_{step}");
    let call_id = format!("call_vbcanary_{step}");
    // A name written `<namespace>::<tool>` is a namespaced function call (how Codex
    // exposes MCP tools); anything else is a freeform custom tool call.
    let namespaced = tool.name.rsplit_once("::");
    let item = |input: &str, status: &str| match namespaced {
        Some((namespace, name)) => serde_json::json!({
            "type": "function_call", "id": item_id, "call_id": call_id,
            "name": name, "namespace": namespace, "arguments": input, "status": status
        }),
        None => serde_json::json!({
            "type": "custom_tool_call", "id": item_id, "call_id": call_id,
            "name": tool.name, "input": input, "status": status
        }),
    };
    let response = |status: &str, output: serde_json::Value| serde_json::json!({
        "id": format!("resp_vbcanary_{step}"), "object": "response", "status": status, "model": model,
        "output": output, "usage": { "input_tokens": 1, "output_tokens": 1, "total_tokens": 2 }
    });
    if !stream {
        return json(response("completed", serde_json::json!([item(&input, "completed")])));
    }
    let (delta_ev, done_ev) = if namespaced.is_some() {
        ("response.function_call_arguments.delta", "response.function_call_arguments.done")
    } else {
        ("response.custom_tool_call_input.delta", "response.custom_tool_call_input.done")
    };
    let done_payload = |input: &str| match namespaced {
        Some(_) => serde_json::json!({ "type": done_ev, "item_id": item_id, "output_index": 0, "arguments": input }),
        None => serde_json::json!({ "type": done_ev, "item_id": item_id, "output_index": 0, "input": input }),
    };
    sse(&[
        ("response.created", serde_json::json!({ "type": "response.created", "response": response("in_progress", serde_json::json!([])) })),
        ("response.output_item.added", serde_json::json!({ "type": "response.output_item.added", "output_index": 0, "item": item("", "in_progress") })),
        (delta_ev, serde_json::json!({ "type": delta_ev, "item_id": item_id, "output_index": 0, "delta": input })),
        (done_ev, done_payload(&input)),
        ("response.output_item.done", serde_json::json!({ "type": "response.output_item.done", "output_index": 0, "item": item(&input, "completed") })),
        ("response.completed", serde_json::json!({ "type": "response.completed", "response": response("completed", serde_json::json!([item(&input, "completed")])) })),
    ], false)
}
