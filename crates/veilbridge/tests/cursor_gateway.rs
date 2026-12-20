#![cfg(unix)]
//! The Cursor gateway: Connect-RPC protobuf text fields are sanitized through the
//! daemon before they reach the upstream, HTTP/1.1 is forwarded untouched, and
//! nothing is forwarded when the daemon cannot answer.

mod common;

use std::io::BufRead;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{Request, Response, StatusCode};
use futures_util::StreamExt;
use common::{BIN, KEY, setup};

fn varint(mut n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while n > 127 {
        out.push((n & 127) as u8 | 128);
        n /= 128;
    }
    out.push(n as u8);
    out
}

/// One length-delimited protobuf field.
fn ld(field: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![field << 3 | 2];
    out.extend_from_slice(&varint(payload.len() as u64));
    out.extend_from_slice(payload);
    out
}

/// One Connect envelope: a flag byte, a 4-byte big-endian length, the payload.
fn envelope(flags: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![flags];
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

fn envelope_len(buf: &[u8]) -> Option<usize> {
    (buf.len() >= 5).then(|| 5 + u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize)
}

/// What the fake Cursor backend received: (method, path, body).
type Received = (String, String, Vec<u8>);

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<Received>>>);

impl Captured {
    fn take(&self) -> Vec<Received> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// Answers as soon as one Connect envelope has arrived: the response does not wait
/// for the client's request body to end, which is what a bidirectional stream needs.
async fn fake_cursor_backend(State(captured): State<Captured>, req: Request<Body>) -> Response<Body> {
    let method = req.method().to_string();
    let path = req.uri().path().to_string();
    if req.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|v| v.contains("connect+proto")) {
        let mut body = req.into_body().into_data_stream();
        let mut buf = Vec::new();
        while let Some(chunk) = body.next().await {
            buf.extend_from_slice(&chunk.unwrap());
            if envelope_len(&buf).is_some_and(|n| buf.len() >= n) {
                break;
            }
        }
        captured.0.lock().unwrap().push((method, path, buf));
        return Response::builder()
            .status(200)
            .header("content-type", "application/connect+proto")
            .body(Body::from(envelope(2, &ld(1, b"ok from the backend"))))
            .unwrap();
    }
    let bytes = axum::body::to_bytes(req.into_body(), 64 * 1024 * 1024).await.unwrap();
    captured.0.lock().unwrap().push((method, path, bytes.to_vec()));
    Response::builder().status(200).header("content-type", "application/json").body(Body::from("{\"ok\":true}")).unwrap()
}

/// A Cursor gateway child, killed when this is dropped.
struct Gateway(Child);

impl Drop for Gateway {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start_gateway(home: &Path, upstream: &str) -> (Gateway, u16) {
    let mut child = Command::new(BIN)
        .arg("--home")
        .arg(home)
        .args(["serve", "cursor-gateway", "--port", "0", "--upstream", upstream])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the Cursor gateway starts");
    let mut line = String::new();
    std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let port = line.rsplit(':').next().and_then(|p| p.trim().parse().ok()).unwrap_or_else(|| panic!("no port in {line:?}"));
    (Gateway(child), port)
}

fn h2_client() -> reqwest::Client {
    reqwest::Client::builder().http2_prior_knowledge().build().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn connect_text_is_sanitized_before_it_reaches_the_backend() {
    let (_dir, home, _daemon) = setup();
    let captured = Captured::default();
    let app = Router::new().fallback(fake_cursor_backend).with_state(captured.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let backend_port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let (_gateway, port) = start_gateway(&home, &format!("http://127.0.0.1:{backend_port}"));

    // The request body stays open while the response arrives: a bidirectional
    // Connect stream, as the CLI's agent stream is.
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(4);
    tx.send(Ok(Bytes::from(envelope(0, &ld(1, format!("please read {KEY}").as_bytes()))))).await.unwrap();
    let stream = futures_util::stream::poll_fn(move |cx| rx.poll_recv(cx));
    let resp = tokio::time::timeout(
        Duration::from_secs(20),
        h2_client()
            .post(format!("http://127.0.0.1:{port}/agent.v1.AgentService/Run"))
            .header("content-type", "application/connect+proto")
            .body(reqwest::Body::wrap_stream(stream))
            .send(),
    )
    .await
    .expect("the gateway answers while the request body is still open")
    .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let reply = resp.bytes().await.unwrap();
    assert!(reply.starts_with(&[2, 0, 0, 0]), "the end-stream flag is kept: {reply:?}");
    drop(tx);

    let got = captured.take();
    assert_eq!(got.len(), 1, "{got:?}");
    let (method, path, body) = &got[0];
    assert_eq!((method.as_str(), path.as_str()), ("POST", "/agent.v1.AgentService/Run"));
    let text = String::from_utf8_lossy(body);
    assert!(!text.contains(KEY), "the secret reached the backend: {text}");
    assert!(text.contains("<S"), "the text was not replaced by a placeholder: {text}");
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_forwarded_when_the_daemon_cannot_answer() {
    // A home with no daemon: the gateway must not reach the backend.
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let captured = Captured::default();
    let app = Router::new().fallback(fake_cursor_backend).with_state(captured.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let backend_port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let (_gateway, port) = start_gateway(&home, &format!("http://127.0.0.1:{backend_port}"));

    let reply = tokio::time::timeout(
        Duration::from_secs(20),
        h2_client()
            .post(format!("http://127.0.0.1:{port}/agent.v1.AgentService/Run"))
            .header("content-type", "application/connect+proto")
            .body(envelope(0, &ld(1, b"a prompt with no daemon")))
            .send(),
    )
    .await
    .expect("the gateway answers instead of hanging");
    // A reset stream is the other fail-closed answer.
    if let Ok(r) = reply {
        assert_eq!(r.status(), StatusCode::BAD_GATEWAY);
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(captured.take().is_empty(), "something was forwarded without a daemon");
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn http1_calls_are_forwarded_untouched() {
    let (_dir, home, _daemon) = setup();
    let captured = Captured::default();
    let app = Router::new().fallback(fake_cursor_backend).with_state(captured.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let backend_port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let (_gateway, port) = start_gateway(&home, &format!("http://127.0.0.1:{backend_port}"));

    // The CLI's start-up calls are HTTP/1.1 JSON; they pass as they are (the auth
    // exchange must not be rewritten).
    let body = format!("{{\"apiKey\":\"{KEY}\"}}");
    let resp = tokio::time::timeout(
        Duration::from_secs(20),
        reqwest::Client::new().post(format!("http://127.0.0.1:{port}/auth/exchange_user_api_key")).body(body.clone()).send(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let got = captured.take();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].1, "/auth/exchange_user_api_key");
    assert_eq!(String::from_utf8_lossy(&got[0].2), body);
    server.abort();
}
