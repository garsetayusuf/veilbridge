//! A sanitizing hop in front of Cursor's private backend.
//!
//! Cursor's CLI multiplexes two protocols on one endpoint: HTTP/2 (prior knowledge)
//! for the Connect-RPC agent stream, whose messages are protobuf, and HTTP/1.1 for the
//! unary JSON calls. This listener accepts both on one port, forwards HTTP/1.1
//! untouched, and for the HTTP/2 side walks every protobuf message: each
//! length-delimited UTF-8 text field is sent through the daemon, which replaces the
//! secrets it knows (registered values, their known encodings, and recognizable
//! patterns), and the message is rebuilt with the sanitized text and new lengths.
//!
//! It fails closed: when the daemon cannot be reached or refuses, the request never
//! reaches the upstream (the first message is sanitized before anything is sent, and a
//! failure later aborts the upstream request). Counts are logged, never bodies.

use std::io::Read as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::request::Parts;
use axum::http::{HeaderMap, Request, Response, StatusCode, Version, header};
use futures_util::StreamExt as _;
use tokio::sync::mpsc;
use vb_ipc::{Body as IpcBody, SanitizeData};

pub struct CursorGatewayConfig {
    pub port: u16,
    pub home: PathBuf,
    pub upstream: String,
}

/// The daemon's frame limit is 4 MiB including the JSON envelope.
const MAX_TEXT: usize = 3 * 1024 * 1024;
/// One Connect message, before gunzip; and a cap on what gunzip may produce.
const MAX_ENVELOPE: usize = 16 * 1024 * 1024;
/// While the daemon is slow, stop reading the client stream above this much.
const MAX_BUFFERED: usize = 2 * MAX_ENVELOPE;
const MAX_DEPTH: usize = 64;
/// The project the gateway's placeholders are stored under, like the harness gateway.
const PROJECT: &str = "cursor-gateway";

struct AppState {
    upstream: reqwest::Url,
    /// Upstream clients: the HTTP/1.1 one for unary calls, and an HTTP/2
    /// prior-knowledge one for the Connect-RPC streams.
    h1: reqwest::Client,
    h2: reqwest::Client,
    home: PathBuf,
    session: String,
    daemon: Mutex<Option<vb_ipc::Client>>,
}

pub fn run(config: CursorGatewayConfig) -> Result<()> {
    let upstream = reqwest::Url::parse(&config.upstream).with_context(|| format!("the Cursor endpoint {:?} is not a URL", config.upstream))?;
    if !matches!(upstream.scheme(), "http" | "https") {
        bail!("the Cursor endpoint must be an http or https URL");
    }
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async move {
        let h1 = reqwest::Client::builder().build().context("building the HTTP client")?;
        let h2 = reqwest::Client::builder().http2_prior_knowledge().build().context("building the HTTP/2 client")?;
        let session = format!("{PROJECT}-{}", std::process::id());
        let state = Arc::new(AppState { upstream, h1, h2, home: config.home, session, daemon: Mutex::new(None) });
        let app = Router::new().fallback(handle).with_state(state);
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", config.port)).await.context("binding the Cursor gateway")?;
        println!("veilbridge serve cursor-gateway listening on {}", listener.local_addr()?);
        axum::serve(listener, app).await?;
        Ok(())
    })
}

async fn handle(State(st): State<Arc<AppState>>, req: Request<Body>) -> Response<Body> {
    match handle_inner(st, req).await {
        Ok(r) => r,
        Err(e) => {
            // Counts and our own reasons only; a body is never logged.
            eprintln!("[cursor-gateway] fail-closed: {e}");
            not_forwarded()
        }
    }
}

fn not_forwarded() -> Response<Body> {
    Response::builder()
        .status(StatusCode::BAD_GATEWAY)
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from("veilbridge: the Cursor request was not forwarded\n"))
        .expect("response builds")
}

async fn handle_inner(st: Arc<AppState>, req: Request<Body>) -> Result<Response<Body>> {
    let version = req.version();
    let (parts, body) = req.into_parts();
    let path = parts.uri.path().to_string();
    // Logs never carry the query string: it can hold tokens.
    let log_path = path.clone();
    let kind = body_kind(&parts.headers);
    if version != Version::HTTP_2 {
        // The unary JSON calls: forwarded as they are.
        return forward(st, parts, body).await;
    }
    match kind {
        Kind::Raw => {
            // On the agent stream a body the daemon would never see must not be
            // forwarded raw: the CLI's own h2 stream is protobuf-only.
            if path.starts_with("/agent.v1.AgentService/") {
                bail!("a non-protobuf content type on the agent stream ({log_path})");
            }
            forward(st, parts, body).await
        }
        Kind::Message => {
            let bytes = axum::body::to_bytes(body, MAX_ENVELOPE).await.context("reading a protobuf body")?;
            let (clean, stats) = sanitize_message(&st, bytes.to_vec()).await?;
            eprintln!("[cursor-gateway] h2 {log_path} texts={} replaced={}", stats.texts, stats.replaced);
            forward_bytes(st, parts, clean).await
        }
        Kind::Envelope => forward_envelopes(st, parts, body, log_path).await,
    }
}

/// `application/connect+proto` and gRPC are envelope-framed; unary protobuf is one
/// message; anything else (JSON, unknown) is raw.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Envelope,
    Message,
    Raw,
}

fn body_kind(headers: &HeaderMap) -> Kind {
    let ct = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    if ct.contains("connect+proto") || ct.contains("grpc") {
        Kind::Envelope
    } else if ct.contains("application/proto") || ct.contains("application/x-protobuf") {
        Kind::Message
    } else {
        Kind::Raw
    }
}

/// Headers that belong to one connection and must not be forwarded.
const HOP: [&str; 9] = ["connection", "keep-alive", "proxy-connection", "proxy-authorization", "transfer-encoding", "upgrade", "te", "trailer", "host"];

/// HOP plus every name the Connection header lists (RFC 9110 section 7.6.1), so
/// `Connection: x-secret` also drops x-secret.
fn hop_names(headers: &HeaderMap) -> Vec<String> {
    let mut hop: Vec<String> = HOP.iter().map(|h| h.to_string()).collect();
    if let Some(connection) = headers.get(header::CONNECTION).and_then(|v| v.to_str().ok()) {
        for name in connection.split(',') {
            let name = name.trim().to_ascii_lowercase();
            if !name.is_empty() {
                hop.push(name);
            }
        }
    }
    hop
}

fn forward_headers(headers: &HeaderMap) -> HeaderMap {
    let hop = hop_names(headers);
    let mut out = HeaderMap::new();
    for (name, value) in headers {
        if hop.iter().any(|h| h == name.as_str()) || name == header::CONTENT_LENGTH {
            continue;
        }
        out.append(name, value.clone());
    }
    out
}

fn response_headers(headers: &HeaderMap) -> HeaderMap {
    let hop = hop_names(headers);
    let mut out = HeaderMap::new();
    for (name, value) in headers {
        if hop.iter().any(|h| h == name.as_str()) || name == header::CONTENT_LENGTH {
            continue;
        }
        out.append(name, value.clone());
    }
    out
}

fn upstream_url(st: &AppState, parts: &Parts) -> Result<reqwest::Url> {
    let mut url = st.upstream.as_str().trim_end_matches('/').to_string();
    url.push_str(parts.uri.path());
    if let Some(query) = parts.uri.query() {
        url.push('?');
        url.push_str(query);
    }
    reqwest::Url::parse(&url).with_context(|| format!("building the upstream URL for {}", parts.uri.path()))
}

fn client_for<'a>(st: &'a AppState, parts: &Parts) -> &'a reqwest::Client {
    if parts.version == Version::HTTP_2 { &st.h2 } else { &st.h1 }
}

/// Forward a request as it is, streaming both ways.
async fn forward(st: Arc<AppState>, parts: Parts, body: Body) -> Result<Response<Body>> {
    let url = upstream_url(&st, &parts)?;
    let req = client_for(&st, &parts).request(parts.method.clone(), url).headers(forward_headers(&parts.headers));
    let resp = req.body(reqwest::Body::wrap_stream(body.into_data_stream())).send().await.context("forwarding to the Cursor endpoint")?;
    relay(resp).await
}

/// Forward a fully sanitized body.
async fn forward_bytes(st: Arc<AppState>, parts: Parts, body: Vec<u8>) -> Result<Response<Body>> {
    let url = upstream_url(&st, &parts)?;
    let req = client_for(&st, &parts).request(parts.method.clone(), url).headers(forward_headers(&parts.headers));
    let resp = req.body(body).send().await.context("forwarding to the Cursor endpoint")?;
    relay(resp).await
}

async fn relay(resp: reqwest::Response) -> Result<Response<Body>> {
    let mut out = Response::builder().status(resp.status());
    if let Some(headers) = out.headers_mut() {
        *headers = response_headers(resp.headers());
    }
    Ok(out.body(Body::from_stream(resp.bytes_stream()))?)
}

/// The envelope-framed agent stream: sanitize and forward one message at a time, so
/// the client's request/response turns keep flowing. The first message is sanitized
/// before the upstream request is made, so a request that fails to sanitize never
/// reaches the upstream at all.
async fn forward_envelopes(st: Arc<AppState>, parts: Parts, body: Body, log_path: String) -> Result<Response<Body>> {
    let mut data = body.into_data_stream();
    let mut parser = EnvelopeBuf::default();
    let mut first: Option<(u8, Vec<u8>)> = None;
    while let Some(chunk) = data.next().await {
        parser.push(&chunk.context("reading the request body")?).map_err(anyhow::Error::msg)?;
        if let Some(env) = parser.next().map_err(anyhow::Error::msg)? {
            first = Some(env);
            break;
        }
    }
    let Some((flags, payload)) = first else {
        bail!("the request body ended before its first Connect message ({log_path})");
    };
    let (clean, mut stats) = sanitize_envelope(&st, flags, payload).await?;
    let (tx, mut rx) = mpsc::channel::<Result<Bytes, std::io::Error>>(8);
    // The first sanitized message is already in hand, so the upstream request below
    // only starts once there is something safe to send.
    tx.send(Ok(encode_envelope(flags & 2, &clean))).await.expect("the channel is open");
    let task_st = st.clone();
    tokio::spawn(async move {
        let mut frames = 1usize;
        'stream: loop {
            // Whatever is already buffered goes first: a chunk can hold several
            // envelopes, and the handler took only the first.
            loop {
                match parser.next() {
                    Ok(Some((flags, payload))) => match sanitize_envelope(&task_st, flags, payload).await {
                        Ok((clean, s)) => {
                            stats.texts += s.texts;
                            stats.replaced += s.replaced;
                            frames += 1;
                            if tx.send(Ok(encode_envelope(flags & 2, &clean))).await.is_err() {
                                eprintln!("[cursor-gateway] h2 {log_path} the upstream stopped reading; frames={frames}");
                                return;
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(Err(std::io::Error::other(e.to_string()))).await;
                            eprintln!("[cursor-gateway] h2 {log_path} fail-closed after {frames} frame(s): {e}");
                            return;
                        }
                    },
                    Ok(None) => break,
                    Err(e) => {
                        let _ = tx.send(Err(std::io::Error::other(e.to_string()))).await;
                        eprintln!("[cursor-gateway] h2 {log_path} fail-closed: {e}");
                        return;
                    }
                }
            }
            match data.next().await {
                Some(Ok(chunk)) => {
                    if let Err(e) = parser.push(&chunk) {
                        let _ = tx.send(Err(std::io::Error::other(e.to_string()))).await;
                        break 'stream;
                    }
                }
                Some(Err(e)) => {
                    let _ = tx.send(Err(std::io::Error::other(e.to_string()))).await;
                    break 'stream;
                }
                None => {
                    if parser.has_leftover() {
                        let _ = tx.send(Err(std::io::Error::other("a truncated Connect message"))).await;
                    }
                    break 'stream;
                }
            }
        }
        eprintln!("[cursor-gateway] h2 {log_path} frames={frames} texts={} replaced={}", stats.texts, stats.replaced);
    });
    let stream = futures_util::stream::poll_fn(move |cx| rx.poll_recv(cx));
    let url = upstream_url(&st, &parts)?;
    let req = client_for(&st, &parts).request(parts.method.clone(), url).headers(forward_headers(&parts.headers));
    let resp = req.body(reqwest::Body::wrap_stream(stream)).send().await.context("forwarding to the Cursor endpoint")?;
    relay(resp).await
}

/// One Connect envelope: 1 flag byte, 4-byte big-endian length, payload.
#[derive(Default)]
struct EnvelopeBuf {
    buf: Vec<u8>,
}

impl EnvelopeBuf {
    fn push(&mut self, chunk: &[u8]) -> Result<(), String> {
        if self.buf.len() + chunk.len() > MAX_BUFFERED {
            return Err("the Connect stream is sending faster than it can be sanitized".into());
        }
        self.buf.extend_from_slice(chunk);
        Ok(())
    }

    fn next(&mut self) -> Result<Option<(u8, Vec<u8>)>, String> {
        if self.buf.len() < 5 {
            return Ok(None);
        }
        let flags = self.buf[0];
        if flags & !3 != 0 {
            return Err("unknown Connect envelope flags".into());
        }
        let len = u32::from_be_bytes([self.buf[1], self.buf[2], self.buf[3], self.buf[4]]) as usize;
        if len > MAX_ENVELOPE {
            return Err("a Connect message is too large".into());
        }
        if self.buf.len() < 5 + len {
            return Ok(None);
        }
        let payload = self.buf[5..5 + len].to_vec();
        self.buf.drain(..5 + len);
        Ok(Some((flags, payload)))
    }

    fn has_leftover(&self) -> bool {
        !self.buf.is_empty()
    }
}

fn encode_envelope(flags: u8, payload: &[u8]) -> Bytes {
    let mut out = Vec::with_capacity(5 + payload.len());
    out.push(flags);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    Bytes::from(out)
}

/// Decode the compression flag, then sanitize the protobuf message. Re-sent
/// uncompressed: only the end-stream flag survives (the backend accepts uncompressed
/// messages even when the client compressed some).
async fn sanitize_envelope(st: &Arc<AppState>, flags: u8, payload: Vec<u8>) -> Result<(Vec<u8>, WalkStats)> {
    let payload = if flags & 1 != 0 { gunzip(&payload).map_err(anyhow::Error::msg)? } else { payload };
    sanitize_message(st, payload).await
}

fn gunzip(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    flate2::read::MultiGzDecoder::new(data)
        .take(MAX_ENVELOPE as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("a compressed Connect message could not be read ({e})"))?;
    if out.len() > MAX_ENVELOPE {
        return Err("a compressed Connect message expands past the size limit".into());
    }
    Ok(out)
}

/// Sanitize one protobuf message through the daemon, in a blocking task (the IPC
/// client is blocking).
async fn sanitize_message(st: &Arc<AppState>, payload: Vec<u8>) -> Result<(Vec<u8>, WalkStats)> {
    let st = st.clone();
    tokio::task::spawn_blocking(move || {
        with_daemon(&st, |client| {
            let mut stats = WalkStats::default();
            let mut sanitize = |text: &str| sanitize_text(client, &st.session, text);
            let clean = walk_message(&mut sanitize, &payload, &mut stats, 0)?;
            Ok((clean, stats))
        })
    })
    .await
    .map_err(|_| anyhow::anyhow!("the sanitizer task did not finish"))?
    .map_err(anyhow::Error::msg)
}

fn sanitize_text(client: &mut vb_ipc::Client, session: &str, text: &str) -> Result<String, String> {
    let outcome = client
        .call(IpcBody::Sanitize { project: PROJECT.into(), session: session.into(), text: text.into() })
        .map_err(|e| format!("the daemon could not check a text field ({e})"))?;
    let data = outcome.into_data::<SanitizeData>().map_err(|(code, _)| format!("the daemon refused a text field ({code})"))?;
    Ok(data.text)
}

/// One shared daemon connection, reconnected when a call fails (the daemon may have
/// restarted). The lock is held only for one message, never across an await.
fn with_daemon<R>(st: &AppState, f: impl FnOnce(&mut vb_ipc::Client) -> Result<R, String>) -> Result<R, String> {
    let mut guard = st.daemon.lock().map_err(|_| "the daemon connection is poisoned".to_string())?;
    if guard.is_none() {
        *guard = Some(vb_ipc::Client::connect(&crate::socket_path(&st.home)).map_err(|e| format!("cannot reach the daemon ({e})"))?);
    }
    match f(guard.as_mut().expect("just connected")) {
        Ok(r) => Ok(r),
        Err(e) => {
            *guard = None;
            Err(e)
        }
    }
}

// ---- protobuf, by hand ----

#[derive(Default, Clone, Copy)]
struct WalkStats {
    fields: usize,
    texts: usize,
    replaced: usize,
}

struct Field<'a> {
    start: usize,
    end: usize,
    tag: &'a [u8],
    wire: u8,
    payload: &'a [u8],
}

fn read_varint(buf: &[u8], i: &mut usize) -> Option<u64> {
    let mut n: u64 = 0;
    let mut m: u64 = 1;
    let mut shift = 0;
    while *i < buf.len() {
        let c = buf[*i];
        *i += 1;
        n = n.checked_add(u64::from(c & 0x7f).checked_mul(m)?)?;
        if c & 0x80 == 0 {
            return Some(n);
        }
        m = m.checked_mul(128)?;
        shift += 1;
        if shift > 9 {
            return None; // past a 64-bit varint: not something we can skip safely
        }
    }
    None
}

fn write_varint(mut n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while n > 127 {
        out.push((n & 127) as u8 | 128);
        n /= 128;
    }
    out.push(n as u8);
    out
}

/// The fields of one message, or None when the bytes are not a well-formed message.
fn parse_message(buf: &[u8]) -> Option<Vec<Field<'_>>> {
    let mut fields = Vec::new();
    let mut i = 0;
    while i < buf.len() {
        let start = i;
        let key = read_varint(buf, &mut i)?;
        let (no, wire) = (key >> 3, (key & 7) as u8);
        if no == 0 {
            return None;
        }
        let after_tag = i;
        let payload_start = match wire {
            0 => {
                read_varint(buf, &mut i)?;
                after_tag
            }
            2 => {
                let len = usize::try_from(read_varint(buf, &mut i)?).ok()?;
                let at = i;
                i = i.checked_add(len)?;
                if i > buf.len() {
                    return None;
                }
                at
            }
            1 => {
                i = i.checked_add(8)?;
                if i > buf.len() {
                    return None;
                }
                after_tag
            }
            5 => {
                i = i.checked_add(4)?;
                if i > buf.len() {
                    return None;
                }
                after_tag
            }
            _ => return None, // groups and reserved wire types are not messages we understand
        };
        fields.push(Field { start, end: i, tag: &buf[start..after_tag], wire, payload: &buf[payload_start..i] });
    }
    Some(fields)
}

fn printable(s: &str) -> bool {
    s.chars().all(|ch| {
        let c = ch as u32;
        c == 9 || c == 10 || c == 13 || (c >= 0x20 && c != 0x7f)
    })
}

/// Walk one protobuf message and rebuild it with every text field sanitized.
///
/// A length-delimited payload is text when it is valid UTF-8 and looks like text
/// (printable, or not parseable as a message at all); otherwise it is walked as a
/// nested message. Length prefixes are rebuilt from the new payloads. It fails
/// closed: a payload that is neither text nor a well-formed message is an error,
/// because text could be hiding in bytes the daemon never sees.
fn walk_message<S: FnMut(&str) -> Result<String, String>>(sanitize: &mut S, buf: &[u8], stats: &mut WalkStats, depth: usize) -> Result<Vec<u8>, String> {
    if depth > MAX_DEPTH {
        return Err("protobuf nesting is too deep".into());
    }
    if buf.is_empty() {
        return Ok(Vec::new());
    }
    let fields = parse_message(buf);
    let text = std::str::from_utf8(buf).ok();
    // The root is known to be a message; below it, printable UTF-8 is text even when
    // it happens to parse as a message ("hello" parses as three varint fields).
    let as_text = text.is_some() && match &fields {
        Some(_) if depth != 0 => text.is_some_and(printable),
        Some(_) => false,
        None => true,
    };
    if let Some(fields) = &fields
        && !as_text
    {
        let mut out = Vec::with_capacity(buf.len());
        let mut changed = false;
        for f in fields {
            stats.fields += 1;
            if f.wire == 2 && !f.payload.is_empty() {
                let clean = walk_message(sanitize, f.payload, stats, depth + 1)?;
                if clean != f.payload {
                    changed = true;
                    out.extend_from_slice(f.tag);
                    out.extend_from_slice(&write_varint(clean.len() as u64));
                    out.extend_from_slice(&clean);
                    continue;
                }
            } else if f.wire == 1 || f.wire == 5 {
                // Fixed-width fields are numbers upstream, but their 4 or 8 bytes are
                // arbitrary: a printable payload is text hidden in a number. (A
                // varint is safe: every byte but the last has the high bit set, so at
                // most one ASCII byte fits, and it is read as an integer, never text.)
                if let Ok(s) = std::str::from_utf8(f.payload)
                    && printable(s)
                {
                    return Err("a text payload is hidden in a fixed-width protobuf field".into());
                }
            }
            out.extend_from_slice(&buf[f.start..f.end]);
        }
        return Ok(if changed { out } else { buf.to_vec() });
    }
    let Some(text) = text else {
        return Err("a protobuf payload is neither text nor a message".into());
    };
    if text.len() > MAX_TEXT {
        return Err("a text field is over the daemon's message limit".into());
    }
    stats.texts += 1;
    let clean = sanitize(text)?;
    if clean != text {
        stats.replaced += 1;
    }
    Ok(clean.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sanitizer(secret: &'static str) -> impl FnMut(&str) -> Result<String, String> {
        move |text: &str| {
            if text.contains("REFUSE") {
                return Err("the daemon refused".into());
            }
            Ok(text.replace(secret, "<S1>"))
        }
    }

    fn ld(field: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![field << 3 | 2];
        out.extend_from_slice(&write_varint(payload.len() as u64));
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn text_fields_are_sanitized_and_lengths_rebuilt() {
        // message 1 { message 2 { text 1: "hello SECRET" } }, plus a varint field.
        let inner = ld(1, b"hello SECRET");
        let nested = ld(2, &inner);
        let mut msg = ld(1, &nested);
        msg.extend_from_slice(&[0x08, 0x2a]); // field 1, varint 42 (skipped, kept)
        let mut stats = WalkStats::default();
        let clean = walk_message(&mut sanitizer("SECRET"), &msg, &mut stats, 0).unwrap();
        assert!(!clean.windows(6).any(|w| w == b"SECRET"));
        assert!(clean.windows(4).any(|w| w == b"<S1>"), "{clean:?}");
        assert_eq!(stats.texts, 1);
        assert_eq!(stats.replaced, 1);
        // The structure still parses and the varint survived.
        let fields = parse_message(&clean).unwrap();
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[1].payload, &[42]);
        // The rebuilt inner length matches the new text.
        let inner2 = parse_message(fields[0].payload).unwrap();
        let nested2 = parse_message(inner2[0].payload).unwrap();
        assert_eq!(nested2[0].payload, b"hello <S1>");
    }

    #[test]
    fn a_payload_that_is_neither_text_nor_a_message_fails_closed() {
        // Wire type 3 (a group) is not a message we understand, and the bytes are not
        // valid UTF-8 either.
        let msg = [0x0b, 0xff, 0xfe];
        let mut stats = WalkStats::default();
        assert!(walk_message(&mut sanitizer("SECRET"), &msg, &mut stats, 0).is_err());
    }

    #[test]
    fn printable_bytes_in_a_fixed_width_field_fail_closed() {
        // field 1, wire 5 (fixed32), then four printable bytes.
        let msg = [0x0d, b'a', b'b', b'c', b'd'];
        let mut stats = WalkStats::default();
        let err = walk_message(&mut sanitizer("SECRET"), &msg, &mut stats, 0).unwrap_err();
        assert!(err.contains("fixed-width"), "{err}");
        // A real number is forwarded.
        let msg = [0x0d, 0x00, 0x00, 0x80, 0x3f];
        assert!(walk_message(&mut sanitizer("SECRET"), &msg, &mut stats, 0).is_ok());
    }

    #[test]
    fn a_daemon_refusal_is_an_error_not_the_original_text() {
        let msg = ld(1, b"REFUSE this");
        let mut stats = WalkStats::default();
        assert!(walk_message(&mut sanitizer("SECRET"), &msg, &mut stats, 0).is_err());
    }

    #[test]
    fn nesting_past_the_limit_fails_closed() {
        let mut msg = ld(1, b"x");
        for _ in 0..MAX_DEPTH + 2 {
            msg = ld(1, &msg);
        }
        let mut stats = WalkStats::default();
        assert!(walk_message(&mut sanitizer("SECRET"), &msg, &mut stats, 0).is_err());
    }

    #[test]
    fn envelopes_are_parsed_and_rebuilt() {
        let mut p = EnvelopeBuf::default();
        p.push(&[0, 0, 0]).unwrap();
        p.push(&[0, 3, b'a', b'b']).unwrap();
        assert!(p.next().unwrap().is_none());
        p.push(b"c").unwrap();
        let (flags, payload) = p.next().unwrap().unwrap();
        assert_eq!((flags, payload.as_slice()), (0, b"abc".as_slice()));
        assert!(!p.has_leftover());
        let out = encode_envelope(2, b"xyz");
        assert_eq!(&out[..], &[2, 0, 0, 0, 3, b'x', b'y', b'z']);
        // An unknown flag or an oversized message is refused.
        assert!(EnvelopeBuf { buf: vec![4, 0, 0, 0, 0] }.next().is_err());
        assert!(EnvelopeBuf { buf: vec![0, 0x10, 0, 0, 0] }.next().is_err());
    }

    #[test]
    fn content_types_pick_the_body_kind() {
        let mut h = HeaderMap::new();
        assert_eq!(body_kind(&h), Kind::Raw);
        h.insert(header::CONTENT_TYPE, "application/connect+proto".parse().unwrap());
        assert_eq!(body_kind(&h), Kind::Envelope);
        h.insert(header::CONTENT_TYPE, "application/proto".parse().unwrap());
        assert_eq!(body_kind(&h), Kind::Message);
        h.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
        assert_eq!(body_kind(&h), Kind::Raw);
    }
}
