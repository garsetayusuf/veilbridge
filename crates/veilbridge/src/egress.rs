//! Egress proxy: only allowlisted hosts may be reached directly; plain HTTP is scanned.

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use vb_core::policy::{MANAGED_POLICY_DIR, Policy, load_enforced};

pub struct EgressConfig {
    pub port: u16,
    pub home: PathBuf,
    pub allow: Vec<String>,
    /// Also listen on this Unix socket (used by the sealed launcher's bridge).
    pub unix_socket: Option<PathBuf>,
}

/// A client connection: loopback TCP, or a Unix socket reached through the sealed
/// launcher's network-namespace bridge.
enum Stream {
    Tcp(TcpStream),
    #[cfg(unix)]
    Unix(tokio::net::UnixStream),
}

impl AsyncRead for Stream {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        match &mut *self {
            Stream::Tcp(s) => Pin::new(s).poll_read(cx, buf),
            #[cfg(unix)]
            Stream::Unix(s) => Pin::new(s).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Stream {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        match &mut *self {
            Stream::Tcp(s) => Pin::new(s).poll_write(cx, buf),
            #[cfg(unix)]
            Stream::Unix(s) => Pin::new(s).poll_write(cx, buf),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<std::io::Result<()>> {
        match &mut *self {
            Stream::Tcp(s) => Pin::new(s).poll_flush(cx),
            #[cfg(unix)]
            Stream::Unix(s) => Pin::new(s).poll_flush(cx),
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<std::io::Result<()>> {
        match &mut *self {
            Stream::Tcp(s) => Pin::new(s).poll_shutdown(cx),
            #[cfg(unix)]
            Stream::Unix(s) => Pin::new(s).poll_shutdown(cx),
        }
    }
}

/// Loopback names the agent always needs (the daemon, the gateway): a policy
/// allow list never takes them away.
pub(crate) const LOOPBACK: [&str; 3] = ["127.0.0.1", "localhost", "::1"];

struct State {
    allow: Vec<String>,
    daemon: Mutex<Option<vb_ipc::Client>>,
    home: PathBuf,
    /// An HTTP proxy to chain to (from the launcher's environment), for machines that
    /// can only reach the internet through one.
    upstream: Option<Proxy>,
    no_proxy: Vec<String>,
}

#[derive(Clone, Debug)]
struct Proxy {
    host: String,
    port: u16,
}

/// `HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY`, when it is a plain `http://` proxy.
fn env_upstream() -> Option<Proxy> {
    for name in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
        let Ok(value) = std::env::var(name) else { continue };
        if let Some(p) = parse_proxy(&value) {
            return Some(p);
        }
    }
    None
}

fn parse_proxy(url: &str) -> Option<Proxy> {
    let rest = url.trim().strip_prefix("http://")?;
    let authority = rest.split('/').next().unwrap_or("");
    // Proxy credentials are not supported; use a proxy that needs none.
    let hostport = authority.rsplit('@').next().unwrap_or(authority);
    if hostport.is_empty() {
        return None;
    }
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().ok()?),
        None => (hostport.to_string(), 80),
    };
    Some(Proxy { host: host.trim_matches(['[', ']']).to_string(), port })
}

fn env_no_proxy() -> Vec<String> {
    for name in ["NO_PROXY", "no_proxy"] {
        if let Ok(v) = std::env::var(name) {
            return v.split(',').map(|h| h.trim().trim_start_matches('.').to_ascii_lowercase()).filter(|h| !h.is_empty()).collect();
        }
    }
    Vec::new()
}

fn is_loopback(host: &str) -> bool {
    let h = host.trim_matches(['[', ']']).to_ascii_lowercase();
    h == "localhost" || h == "::1" || h.starts_with("127.")
}

impl State {
    fn upstream_for(&self, host: &str) -> Option<&Proxy> {
        let p = self.upstream.as_ref()?;
        if is_loopback(host) {
            return None;
        }
        let h = host.trim_end_matches('.').to_ascii_lowercase();
        let bypass = self.no_proxy.iter().any(|n| n == "*" || h == *n || h.ends_with(&format!(".{n}")));
        (!bypass).then_some(p)
    }
}

const MAX_HEAD: usize = 64 * 1024;
const MAX_BODY: usize = 32 * 1024 * 1024;

pub fn run(config: EgressConfig) -> Result<()> {
    // The policy is read from the user and managed layers only; any error in them
    // means nothing can be trusted, so the proxy refuses to start.
    let policy = load_enforced(&config.home, Path::new(MANAGED_POLICY_DIR))
        .map_err(|errors| anyhow::anyhow!("the policy has errors, so the egress proxy refuses to start: {}", errors.join("; ")))?;
    let allow = effective_allow(&config.allow, &policy);
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async move {
        let listener = TcpListener::bind(("127.0.0.1", config.port)).await.context("binding egress proxy")?;
        let local = listener.local_addr()?;
        println!("veilbridge serve egress listening on {local}");
        let mut upstream = env_upstream();
        if upstream.as_ref().is_some_and(|p| is_loopback(&p.host) && p.port == local.port()) {
            // Do not chain to ourselves.
            upstream = None;
        }
        let unix_socket = config.unix_socket.clone();
        let state = Arc::new(State { allow, daemon: Mutex::new(None), home: config.home, upstream, no_proxy: env_no_proxy() });
        #[cfg(unix)]
        if let Some(path) = &unix_socket {
            let _ = std::fs::remove_file(path);
            let unix = tokio::net::UnixListener::bind(path).with_context(|| format!("binding egress socket {}", path.display()))?;
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
            }
            let st = state.clone();
            tokio::spawn(async move {
                while let Ok((sock, _)) = unix.accept().await {
                    let st = st.clone();
                    tokio::spawn(async move {
                        let _ = handle_conn(Stream::Unix(sock), st).await;
                    });
                }
            });
        }
        #[cfg(not(unix))]
        let _ = &unix_socket;
        loop {
            let (sock, _) = listener.accept().await?;
            let st = state.clone();
            tokio::spawn(async move {
                let _ = handle_conn(Stream::Tcp(sock), st).await;
            });
        }
    })
}

/// The hosts the proxy allows: the CLI list, and when the policy names any, the
/// policy's list plus loopback (the policy can only restrict, never be widened by
/// the agent's own defaults; the CLI may still add hosts).
fn effective_allow(cli: &[String], policy: &Policy) -> Vec<String> {
    if policy.egress_allow.is_empty() {
        return cli.to_vec();
    }
    let mut allow = policy.egress_allow.clone();
    allow.extend(cli.iter().cloned());
    allow.extend(LOOPBACK.iter().map(|h| h.to_string()));
    allow.sort();
    allow.dedup();
    allow
}

fn allowed(allow: &[String], host: &str) -> bool {
    let host = host.trim_end_matches('.').trim_matches(['[', ']']).to_ascii_lowercase();
    allow.iter().any(|a| {
        let a = a.trim_end_matches('.').trim_matches(['[', ']']).to_ascii_lowercase();
        host == a || host.ends_with(&format!(".{a}"))
    })
}

async fn handle_conn(mut sock: Stream, st: Arc<State>) -> Result<()> {
    let head = read_head(&mut sock).await?;
    let text = String::from_utf8_lossy(&head).to_string();
    let mut lines = text.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    if method.eq_ignore_ascii_case("CONNECT") {
        return connect_tunnel(&mut sock, &st, target).await;
    }
    plain_http(&mut sock, &st, method, target, &text, &head).await
}

/// Read an HTTP response head (up to the blank line) from a proxy socket. Reading one
/// byte at a time means no bytes after the head are consumed.
async fn read_proxy_head(sock: &mut TcpStream) -> Result<String> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let n = tokio::time::timeout_at(deadline, sock.read(&mut byte)).await.map_err(|_| anyhow::anyhow!("timed out reading the proxy response"))??;
        if n == 0 {
            break;
        }
        buf.push(byte[0]);
        if buf.len() >= 4 && buf[buf.len() - 4..] == *b"\r\n\r\n" {
            return Ok(String::from_utf8_lossy(&buf).to_string());
        }
        if buf.len() > MAX_HEAD {
            break;
        }
    }
    anyhow::bail!("the proxy closed before finishing its response head")
}

async fn connect_tunnel(sock: &mut Stream, st: &State, authority: &str) -> Result<()> {
    let (host, port) = authority.rsplit_once(':').unwrap_or((authority, "443"));
    if !allowed(&st.allow, host) {
        return deny(sock, "host is not allowlisted").await;
    }
    let port = port.parse::<u16>().unwrap_or(443);
    let mut upstream = match st.upstream_for(host) {
        Some(proxy) => {
            let mut up = TcpStream::connect((proxy.host.as_str(), proxy.port)).await?;
            let req = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n");
            up.write_all(req.as_bytes()).await?;
            let head = read_proxy_head(&mut up).await?;
            let ok = head.lines().next().is_some_and(|l| {
                let mut parts = l.split_whitespace();
                parts.next().is_some_and(|v| v.starts_with("HTTP/1.")) && parts.next() == Some("200")
            });
            if !ok {
                return deny(sock, "the upstream proxy refused the tunnel").await;
            }
            sock.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await?;
            up
        }
        None => {
            let up = TcpStream::connect((host, port)).await?;
            sock.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await?;
            up
        }
    };
    tokio::io::copy_bidirectional(sock, &mut upstream).await?;
    Ok(())
}

async fn plain_http(sock: &mut Stream, st: &Arc<State>, method: &str, target: &str, head_text: &str, head: &[u8]) -> Result<()> {
    let uri: axum::http::Uri = match target.parse() {
        Ok(uri) => uri,
        Err(e) => return deny(sock, &format!("bad request target: {e}")).await,
    };
    let Some(host) = uri.host() else {
        return deny(sock, "proxy requests need an absolute URI or CONNECT").await;
    };
    if uri.scheme_str() != Some("http") {
        return deny(sock, "only plain HTTP and CONNECT tunnels are proxied").await;
    }
    if uri.authority().is_some_and(|a| a.as_str().contains('@')) {
        return deny(sock, "proxy requests must not carry credentials").await;
    }
    if !allowed(&st.allow, host) {
        return deny(sock, "host is not allowlisted").await;
    }
    let port = uri.port_u16().unwrap_or(80);
    // `head` ends at the blank line; the body follows in the stream.
    let _ = head;
    let body = read_body(sock, head_text, target).await?;
    let text = String::from_utf8_lossy(&body).to_string();
    let st2 = st.clone();
    let blocked = tokio::task::spawn_blocking(move || scan_body(&st2, &text)).await;
    match blocked {
        Ok(Ok(Some(_))) => return deny(sock, "the request body contains a secret").await,
        Ok(Ok(None)) => {}
        _ => return deny(sock, "could not check the request body for secrets").await,
    }
    let proxy = st.upstream_for(host);
    let mut upstream = match proxy {
        Some(p) => TcpStream::connect((p.host.as_str(), p.port)).await?,
        None => TcpStream::connect((host, port)).await?,
    };
    // Rebuild the target and Host from the parsed URI, never from the raw client line
    // or header: a parser difference must not reach a host the allowlist did not check.
    let path = uri.path_and_query().map(|p| p.as_str().to_string()).unwrap_or_else(|| "/".into());
    let host_port = if host.contains(':') && !host.starts_with('[') { format!("[{host}]") } else { host.to_string() };
    let authority = match uri.port_u16() {
        Some(p) if p != 80 => format!("{host_port}:{p}"),
        _ => host_port,
    };
    let request_target = if proxy.is_some() { format!("http://{authority}{path}") } else { path };
    let mut req = format!("{method} {request_target} HTTP/1.1\r\n");
    for (name, value) in header_lines(head_text) {
        let lower = name.to_ascii_lowercase();
        // One request per connection: no keep-alive, no conflicting framing headers, and
        // Host comes from the parsed URI.
        if matches!(lower.as_str(), "proxy-connection" | "proxy-authorization" | "content-length" | "transfer-encoding" | "connection" | "host") {
            continue;
        }
        req.push_str(&format!("{name}: {value}\r\n"));
    }
    req.push_str(&format!("host: {authority}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len()));
    upstream.write_all(req.as_bytes()).await?;
    upstream.write_all(&body).await?;
    // Stop accepting client bytes after this one request; only the response goes back.
    upstream.shutdown().await?;
    tokio::io::copy(&mut upstream, sock).await?;
    Ok(())
}

fn header_lines(head: &str) -> Vec<(String, String)> {
    head.lines()
        .skip(1)
        .filter_map(|l| l.split_once(':').map(|(k, v)| (k.trim().to_string(), v.trim().to_string())))
        .collect()
}

async fn read_body(sock: &mut Stream, head_text: &str, _target: &str) -> Result<Vec<u8>> {
    let headers: std::collections::HashMap<String, String> = header_lines(head_text).into_iter().map(|(k, v)| (k.to_ascii_lowercase(), v)).collect();
    if headers.get("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked")) {
        let mut out = Vec::new();
        loop {
            let mut line = Vec::new();
            let mut byte = [0u8; 1];
            loop {
                sock.read_exact(&mut byte).await?;
                if byte[0] == b'\n' {
                    break;
                }
                if byte[0] != b'\r' {
                    line.push(byte[0]);
                }
            }
            let size = usize::from_str_radix(String::from_utf8_lossy(&line).trim(), 16).unwrap_or(0);
            if size == 0 {
                // Trailer lines until the blank line; consume one CRLF pair best-effort.
                let _ = sock.read_exact(&mut [0u8; 2]).await;
                break;
            }
            let mut chunk = vec![0u8; size];
            sock.read_exact(&mut chunk).await?;
            out.extend_from_slice(&chunk);
            let mut crlf = [0u8; 2];
            let _ = sock.read_exact(&mut crlf).await;
            if out.len() > MAX_BODY {
                anyhow::bail!("request body too large");
            }
        }
        return Ok(out);
    }
    let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    if len > MAX_BODY {
        anyhow::bail!("request body too large");
    }
    let mut body = vec![0u8; len];
    if len > 0 {
        sock.read_exact(&mut body).await?;
    }
    Ok(body)
}

async fn read_head(sock: &mut Stream) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let n = tokio::time::timeout_at(deadline, sock.read(&mut byte)).await.map_err(|_| anyhow::anyhow!("timed out reading request head"))??;
        if n == 0 {
            break;
        }
        buf.push(byte[0]);
        if buf.ends_with(b"\r\n\r\n") || buf.len() > MAX_HEAD {
            break;
        }
    }
    Ok(buf)
}

async fn deny(sock: &mut Stream, why: &str) -> Result<()> {
    let body = format!("blocked by veilbridge egress: {why}\n");
    sock.write_all(format!("HTTP/1.1 403 Forbidden\r\ncontent-type: text/plain\r\ncontent-length: {}\r\n\r\n{body}", body.len()).as_bytes()).await?;
    Ok(())
}

fn scan_body(st: &State, text: &str) -> Result<Option<String>, String> {
    st.with_daemon(|client| {
        use vb_ipc::{Body, ScanData};
        let outcome = client.call(Body::Scan { project: "egress".into(), text: text.into() }).map_err(|e| format!("could not check the request body for secrets ({e})"))?;
        let data = outcome.into_data::<ScanData>().map_err(|(code, _)| format!("could not check the request body for secrets ({code})"))?;
        Ok(scan_reason_for(&data.detections, text))
    })
}

fn scan_reason_for(detections: &[vb_ipc::DetectionView], text: &str) -> Option<String> {
    let firm: Vec<_> = detections
        .iter()
        .filter(|d| d.kind != "high_entropy")
        .filter(|d| {
            let slice = &text[d.start..d.end];
            let placeholder = slice.starts_with("<S") && slice.ends_with('>') && slice[2..slice.len().saturating_sub(1)].chars().all(|c| c.is_ascii_digit());
            !placeholder && !slice.contains("REDACTED")
        })
        .collect();
    firm.first().map(|d| format!("it still contains {} ({})", d.detail, firm.len()))
}

impl State {
    fn with_daemon<R>(&self, f: impl FnOnce(&mut vb_ipc::Client) -> Result<R, String>) -> Result<R, String> {
        let mut guard = self.daemon.lock().map_err(|_| "could not check this request for secrets".to_string())?;
        if guard.is_none() {
            *guard = Some(vb_ipc::Client::connect(&crate::socket_path(&self.home)).map_err(|e| format!("could not check this request for secrets ({e})"))?);
        }
        match f(guard.as_mut().expect("just connected")) {
            Ok(r) => Ok(r),
            Err(e) => {
                *guard = None;
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_is_exact_or_subdomain() {
        let allow = vec!["api.anthropic.com".to_string(), "github.com".to_string()];
        assert!(allowed(&allow, "api.anthropic.com"));
        assert!(allowed(&allow, "API.anthropic.com."));
        assert!(allowed(&allow, "gist.github.com"));
        assert!(!allowed(&allow, "notgithub.com"));
        assert!(!allowed(&allow, "github.com.evil.example"));
        assert!(!allowed(&allow, "paste.example"));
    }

    #[test]
    fn a_policy_allowlist_adds_loopback_and_keeps_the_cli_hosts() {
        let cli = vec!["cli.example".to_string()];
        assert_eq!(effective_allow(&cli, &Policy::default()), cli);
        let policy = Policy { egress_allow: vec!["policy.example".to_string()], ..Default::default() };
        let allow = effective_allow(&cli, &policy);
        for host in ["policy.example", "cli.example", "127.0.0.1", "localhost", "::1"] {
            assert!(allow.contains(&host.to_string()), "{host} missing: {allow:?}");
        }
    }
}
