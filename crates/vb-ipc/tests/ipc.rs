#![cfg(unix)]

use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use vb_ipc::*;

struct Fixture {
    server: Option<Server>,
    path: PathBuf,
    // Last, so the socket file outlives the server: shutdown wakes the accept loop by
    // connecting to it, and a dropped directory first would make that connect fail and
    // the join hang.
    _dir: tempfile::TempDir,
}

fn echo(req: Request) -> Response {
    let outcome = match req.body {
        Body::Ping => Outcome::ok(&"pong"),
        Body::Scan { text, .. } => Outcome::ok(&text.len()),
        Body::SecretList => panic!("handler bug"),
        _ => Outcome::err(code::NOT_FOUND, "not handled here"),
    };
    Response { v: PROTOCOL_VERSION, id: req.id, outcome }
}

fn start_with(config: ServeConfig) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("run").join("daemon.sock");
    let listener = bind(&path).unwrap();
    let server = Server::start(listener, path.clone(), config, echo).unwrap();
    Fixture { _dir: dir, path, server: Some(server) }
}

fn start() -> Fixture {
    start_with(ServeConfig::default())
}

fn raw(path: &PathBuf) -> UnixStream {
    let s = UnixStream::connect(path).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    s
}

fn send_raw(s: &mut UnixStream, payload: &[u8]) -> serde_json::Value {
    write_frame(s, payload).unwrap();
    serde_json::from_slice(&read_frame(s).unwrap()).unwrap()
}

#[test]
fn a_request_gets_its_reply_with_the_id_echoed() {
    let f = start();
    let mut c = Client::connect(&f.path).unwrap();
    assert_eq!(c.call(Body::Ping).unwrap().into_data::<String>().unwrap(), "pong");
    assert_eq!(c.call(Body::Scan { project: "p".into(), text: "abcd".into() }).unwrap().into_data::<usize>().unwrap(), 4);
    let (code, _) = c.call(Body::SecretList).map(|o| o.into_data::<()>()).unwrap_err_or_panic();
    assert_eq!(code, "internal");
}

trait UnwrapErrOrPanic {
    fn unwrap_err_or_panic(self) -> (String, String);
}
impl UnwrapErrOrPanic for Result<Result<(), (String, String)>, IpcError> {
    fn unwrap_err_or_panic(self) -> (String, String) {
        self.unwrap().unwrap_err()
    }
}

#[test]
fn a_handler_that_panics_becomes_an_internal_error_and_the_daemon_carries_on() {
    let f = start();
    let mut c = Client::connect(&f.path).unwrap();
    match c.call(Body::SecretList).unwrap() {
        Outcome::Err { code, message } => {
            assert_eq!(code, code::INTERNAL);
            assert!(!message.contains("handler bug"), "the panic message is not leaked: {message}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(c.call(Body::Ping).unwrap().into_data::<String>().unwrap(), "pong", "the same connection still works");
    assert!(Client::connect(&f.path).unwrap().call(Body::Ping).is_ok(), "and so do new ones");
}

#[test]
fn malformed_requests_are_answered_and_the_connection_stays_usable() {
    let f = start();
    let mut s = raw(&f.path);
    let r = send_raw(&mut s, b"{not json");
    assert_eq!((r["status"].as_str(), r["code"].as_str()), (Some("err"), Some("bad_request")));
    let r = send_raw(&mut s, br#"{"v":1,"id":41,"op":"reveal_secret"}"#);
    assert_eq!((r["code"].as_str(), r["id"].as_u64()), (Some("bad_request"), Some(41)), "the id is recovered when it can be");
    let r = send_raw(&mut s, br#"{"v":1,"id":42,"op":"ping"}"#);
    assert_eq!((r["status"].as_str(), r["id"].as_u64()), (Some("ok"), Some(42)));
}

#[test]
fn an_unsupported_protocol_version_is_refused_by_name() {
    let f = start();
    let mut s = raw(&f.path);
    let r = send_raw(&mut s, br#"{"v":2,"id":5,"op":"ping"}"#);
    assert_eq!((r["code"].as_str(), r["id"].as_u64()), (Some("unsupported_version"), Some(5)));
    assert!(r["message"].as_str().unwrap().contains("speaks 1"));
}

#[test]
fn an_oversized_frame_is_refused_and_the_daemon_keeps_serving_others() {
    let f = start();
    let mut s = raw(&f.path);
    s.write_all(&u32::MAX.to_be_bytes()).unwrap(); // a header claiming 4 GiB, no body
    let mut buf = [0u8; 1];
    assert_eq!(s.read(&mut buf).unwrap_or(0), 0, "the daemon closes the connection");
    assert!(Client::connect(&f.path).unwrap().call(Body::Ping).is_ok());
    assert!(matches!(
        Client::connect(&f.path).unwrap().call(Body::Scan { project: "p".into(), text: "x".repeat(MAX_MESSAGE) }),
        Err(IpcError::TooLarge(_))
    ));
}

#[test]
fn a_large_but_allowed_message_round_trips() {
    let f = start();
    let mut c = Client::connect(&f.path).unwrap();
    // The text is just under the cap once the JSON envelope is added.
    let n = MAX_MESSAGE - 200;
    assert_eq!(c.call(Body::Scan { project: "p".into(), text: "a".repeat(n) }).unwrap().into_data::<usize>().unwrap(), n);
}

#[test]
fn a_stalled_client_is_dropped_and_does_not_block_others() {
    let f = start_with(ServeConfig { io_timeout: Duration::from_millis(200), allowed_uid: None });
    let mut stalled = raw(&f.path);
    stalled.write_all(&[0, 0]).unwrap(); // half a header, then silence
    let started = Instant::now();
    assert!(Client::connect(&f.path).unwrap().call(Body::Ping).is_ok(), "a second client is served while the first stalls");
    let mut buf = [0u8; 1];
    assert_eq!(stalled.read(&mut buf).unwrap_or(0), 0, "the stalled connection is closed by the daemon");
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn the_socket_and_its_folder_are_private_to_the_owner() {
    let f = start();
    let sock = std::fs::metadata(&f.path).unwrap().permissions().mode() & 0o777;
    let dir = std::fs::metadata(f.path.parent().unwrap()).unwrap().permissions().mode() & 0o777;
    assert_eq!((sock, dir), (0o600, 0o700));
}

#[test]
fn a_stale_socket_is_replaced_but_a_live_daemon_is_not() {
    let f = start();
    assert!(matches!(bind(&f.path), Err(IpcError::AlreadyRunning(_))), "a second daemon is refused");

    // A socket file left behind by a daemon that died: nothing answers, so it is replaced.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("daemon.sock");
    drop(std::os::unix::net::UnixListener::bind(&path).unwrap()); // leaves the file, no listener
    assert!(path.exists());
    assert!(bind(&path).is_ok());
}

#[test]
fn connecting_with_no_daemon_says_so_plainly() {
    let dir = tempfile::tempdir().unwrap();
    let err = Client::connect(&dir.path().join("nope.sock")).err().unwrap();
    assert!(matches!(err, IpcError::DaemonNotRunning(_)));
    assert!(err.to_string().contains("not running"));
}

#[test]
fn stopping_the_server_removes_the_socket_and_refuses_new_clients() {
    let mut f = start();
    let path = f.path.clone();
    f.server.take().unwrap().stop();
    assert!(!path.exists());
    assert!(matches!(Client::connect(&path), Err(IpcError::DaemonNotRunning(_))));
}

#[test]
fn only_the_daemons_own_user_is_served() {
    let f = start();
    let s = UnixStream::connect(&f.path).unwrap();
    let me = my_uid();
    assert_eq!(peer_uid(&s).unwrap(), me, "the kernel reports our own user for our own connection");

    let other = start_with(ServeConfig { io_timeout: Duration::from_secs(1), allowed_uid: Some(me + 1) });
    let result = Client::connect(&other.path).unwrap().call(Body::Ping);
    assert!(result.is_err(), "a connection from a user that is not allowed gets no answer: {result:?}");
}

#[test]
fn many_clients_at_once_all_get_correct_answers() {
    let f = start();
    let path = f.path.clone();
    let handles: Vec<_> = (0..16)
        .map(|t| {
            let path = path.clone();
            std::thread::spawn(move || {
                let mut c = Client::connect(&path).unwrap();
                for i in 0..100 {
                    let text = "x".repeat(t * 100 + i);
                    assert_eq!(c.call(Body::Scan { project: "p".into(), text: text.clone() }).unwrap().into_data::<usize>().unwrap(), text.len());
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}

#[test]
fn a_round_trip_is_fast() {
    let f = start();
    let mut c = Client::connect(&f.path).unwrap();
    let mut times: Vec<Duration> = (0..500)
        .map(|_| {
            let t = Instant::now();
            c.call(Body::Ping).unwrap();
            t.elapsed()
        })
        .collect();
    times.sort();
    let p99 = times[times.len() * 99 / 100];
    eprintln!("ping round trip: p50 {:?}, p99 {:?}", times[times.len() / 2], p99);
    assert!(p99 < Duration::from_millis(30), "p99 {p99:?}");
}

/// Own uid via `id -u`: no libc, no unsafe in tests.
fn my_uid() -> u32 {
    let out = std::process::Command::new("id").arg("-u").output().expect("run `id -u`");
    String::from_utf8_lossy(&out.stdout).trim().parse().expect("the uid `id` printed")
}
