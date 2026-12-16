//! The Unix-socket transport: a client, a threaded server, and the peer-credential check.

#[cfg(unix)]
mod imp {
    use std::io::ErrorKind;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::JoinHandle;
    use std::time::Duration;

    use crate::error::IpcError;
    use crate::frame::{read_frame, write_frame};
    use crate::protocol::{Body, Outcome, PROTOCOL_VERSION, Request, Response, code};

    /// Every read and write has this long.
    pub const IO_TIMEOUT: Duration = Duration::from_secs(2);

    /// The user ID on the other end of a connected Unix socket, from the kernel.
    // The crate's only unsafe code: peer-credential calls on initialized buffers.
    #[allow(unsafe_code)]
    #[cfg(target_os = "linux")]
    pub fn peer_uid(stream: &UnixStream) -> std::io::Result<u32> {
        let mut cred = libc::ucred { pid: 0, uid: 0, gid: 0 };
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        // SAFETY: `cred` and `len` are valid for the call, and `len` is its exact size.
        let rc = unsafe { libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&mut cred as *mut libc::ucred).cast(), &mut len) };
        if rc == 0 { Ok(cred.uid) } else { Err(std::io::Error::last_os_error()) }
    }

    #[allow(unsafe_code)]
    #[cfg(not(target_os = "linux"))]
    pub fn peer_uid(stream: &UnixStream) -> std::io::Result<u32> {
        let (mut uid, mut gid) = (0 as libc::uid_t, 0 as libc::gid_t);
        // SAFETY: both out-pointers are valid for the call.
        let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
        if rc == 0 { Ok(uid) } else { Err(std::io::Error::last_os_error()) }
    }

    #[allow(unsafe_code)]
    fn my_uid() -> u32 {
        // SAFETY: geteuid has no preconditions and cannot fail.
        unsafe { libc::geteuid() }
    }

    /// Bind the daemon's socket. The directory is created owner-only (0700) and the socket
    /// itself is 0600. A socket left behind by a daemon that died is replaced; one that
    /// answers is refused, so two daemons cannot run at once.
    pub fn bind(path: &Path) -> Result<UnixListener, IpcError> {
        if let Some(dir) = path.parent() {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        }
        if path.exists() {
            if UnixStream::connect(path).is_ok() {
                return Err(IpcError::AlreadyRunning(path.to_path_buf()));
            }
            std::fs::remove_file(path)?;
        }
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        Ok(listener)
    }

    pub struct Client {
        stream: UnixStream,
        next_id: u64,
    }

    impl Client {
        pub fn connect(path: &Path) -> Result<Client, IpcError> {
            let stream = UnixStream::connect(path).map_err(|e| match e.kind() {
                ErrorKind::NotFound | ErrorKind::ConnectionRefused => IpcError::DaemonNotRunning(path.to_path_buf()),
                _ => IpcError::Io(e),
            })?;
            stream.set_read_timeout(Some(IO_TIMEOUT))?;
            stream.set_write_timeout(Some(IO_TIMEOUT))?;
            Ok(Client { stream, next_id: 1 })
        }

        /// Longer waits for slow operations (broker exec): both directions.
        pub fn set_timeouts(&mut self, d: Duration) -> std::io::Result<()> {
            self.stream.set_read_timeout(Some(d))?;
            self.stream.set_write_timeout(Some(d))
        }

        /// Send one request and wait for its reply. The reply's ID must match the request's.
        pub fn call(&mut self, body: Body) -> Result<Outcome, IpcError> {
            let id = self.next_id;
            self.next_id += 1;
            let payload = serde_json::to_vec(&Request { v: PROTOCOL_VERSION, id, body }).map_err(|e| IpcError::Malformed(e.to_string()))?;
            write_frame(&mut self.stream, &payload)?;
            let reply: Response = serde_json::from_slice(&read_frame(&mut self.stream)?).map_err(|e| IpcError::Malformed(e.to_string()))?;
            if reply.id != id {
                return Err(IpcError::Malformed(format!("reply id {} does not match request id {id}", reply.id)));
            }
            Ok(reply.outcome)
        }
    }

    #[derive(Clone)]
    pub struct ServeConfig {
        pub io_timeout: Duration,
        /// Accept only connections from this user. `None` means the daemon's own user.
        pub allowed_uid: Option<u32>,
    }

    impl Default for ServeConfig {
        fn default() -> Self {
            ServeConfig { io_timeout: IO_TIMEOUT, allowed_uid: None }
        }
    }

    /// A running server. Dropping it, or calling [`Server::stop`], stops accepting and removes the socket file.
    pub struct Server {
        stop: Arc<AtomicBool>,
        handle: Option<JoinHandle<()>>,
        path: PathBuf,
    }

    impl Server {
        /// Serve `handler` on `listener`, one thread per connection. A handler that panics
        /// becomes an `internal` error reply, and the connection and the daemon carry on.
        pub fn start<H>(listener: UnixListener, path: PathBuf, config: ServeConfig, handler: H) -> std::io::Result<Server>
        where
            H: Fn(Request) -> Response + Send + Sync + 'static,
        {
            // Blocking accept: a polling loop's sleep would be pure latency on
            // every request. `shutdown` wakes it with a dummy connection.
            listener.set_nonblocking(false)?;
            let stop = Arc::new(AtomicBool::new(false));
            let handler = Arc::new(handler);
            let handle = {
                let stop = stop.clone();
                std::thread::spawn(move || accept_loop(listener, stop, config, handler))
            };
            Ok(Server { stop, handle: Some(handle), path })
        }

        pub fn stop(mut self) {
            self.shutdown();
        }

        fn shutdown(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            // Wake the blocked accept; the loop sees the flag and exits.
            let _ = UnixStream::connect(&self.path);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
            let _ = std::fs::remove_file(&self.path);
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            self.shutdown();
        }
    }

    fn accept_loop<H>(listener: UnixListener, stop: Arc<AtomicBool>, config: ServeConfig, handler: Arc<H>)
    where
        H: Fn(Request) -> Response + Send + Sync + 'static,
    {
        while !stop.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let (config, handler) = (config.clone(), handler.clone());
                    std::thread::spawn(move || {
                        let _ = connection(stream, &config, &*handler);
                    });
                }
                Err(_) => break,
            }
        }
    }

    fn connection<H>(mut stream: UnixStream, config: &ServeConfig, handler: &H) -> Result<(), IpcError>
    where
        H: Fn(Request) -> Response,
    {
        stream.set_nonblocking(false)?;
        // A connection from any other user is dropped before a byte is read.
        let allowed = config.allowed_uid.unwrap_or_else(my_uid);
        if peer_uid(&stream)? != allowed {
            return Err(IpcError::PeerRejected);
        }
        stream.set_read_timeout(Some(config.io_timeout))?;
        stream.set_write_timeout(Some(config.io_timeout))?;
        loop {
            let frame = match read_frame(&mut stream) {
                Ok(f) => f,
                Err(IpcError::Closed) => return Ok(()),
                Err(e) => return Err(e),
            };
            let reply = respond(&frame, handler);
            write_frame(&mut stream, &serde_json::to_vec(&reply).expect("reply serializes"))?;
        }
    }

    fn respond<H: Fn(Request) -> Response>(frame: &[u8], handler: &H) -> Response {
        let request: Request = match serde_json::from_slice(frame) {
            Ok(r) => r,
            Err(e) => {
                // The ID is unknown when the request does not parse; try to recover it.
                let id = serde_json::from_slice::<serde_json::Value>(frame).ok().and_then(|v| v.get("id")?.as_u64()).unwrap_or(0);
                return Response { v: PROTOCOL_VERSION, id, outcome: Outcome::err(code::BAD_REQUEST, format!("malformed request: {e}")) };
            }
        };
        if request.v != PROTOCOL_VERSION {
            return Response {
                v: PROTOCOL_VERSION,
                id: request.id,
                outcome: Outcome::err(code::UNSUPPORTED_VERSION, format!("protocol version {} is not supported (this daemon speaks {PROTOCOL_VERSION})", request.v)),
            };
        }
        let id = request.id;
        match catch_unwind(AssertUnwindSafe(|| handler(request))) {
            Ok(r) => r,
            Err(_) => Response { v: PROTOCOL_VERSION, id, outcome: Outcome::err(code::INTERNAL, "the daemon failed to handle this request") },
        }
    }
}

#[cfg(unix)]
pub use imp::{Client, ServeConfig, Server, bind, peer_uid};

#[cfg(not(unix))]
mod imp {
    use std::path::{Path, PathBuf};

    use crate::error::IpcError;
    use crate::protocol::{Body, Outcome, Request, Response};

    pub struct Client;
    impl Client {
        pub fn connect(_path: &Path) -> Result<Client, IpcError> {
            Err(IpcError::Unsupported)
        }
        pub fn set_timeouts(&mut self, _d: std::time::Duration) -> std::io::Result<()> {
            Ok(())
        }
        pub fn call(&mut self, _body: Body) -> Result<Outcome, IpcError> {
            Err(IpcError::Unsupported)
        }
    }

    #[derive(Clone, Default)]
    pub struct ServeConfig {
        pub allowed_uid: Option<u32>,
    }
    pub struct Server;
    pub struct Listener;

    pub fn bind(_path: &Path) -> Result<Listener, IpcError> {
        Err(IpcError::Unsupported)
    }

    impl Server {
        pub fn start<H>(_l: Listener, _p: PathBuf, _c: ServeConfig, _h: H) -> std::io::Result<Server>
        where
            H: Fn(Request) -> Response + Send + Sync + 'static,
        {
            Err(std::io::ErrorKind::Unsupported.into())
        }
        pub fn stop(self) {}
    }

    pub fn peer_uid(_s: &()) -> std::io::Result<u32> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

#[cfg(not(unix))]
pub use imp::{Client, ServeConfig, Server, bind, peer_uid};
