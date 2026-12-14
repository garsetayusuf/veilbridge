# vb-ipc

Local IPC between the Veilbridge command line (and, later, its agent hooks) and the daemon: a client, a threaded server, and the messages they exchange.

```
veilbridge scan  ──>  [ private Unix socket ]  ──>  daemon
                      JSON frames, 4-byte length,
                      4 MiB cap, correlation IDs
```

## How it works

- **Transport.** A Unix domain socket in a folder only its owner can enter (mode 0700); the socket is 0600. A socket left by a daemon that died is replaced, and one that still answers is refused, so two daemons cannot run on the same home.
- **Who may connect.** The daemon asks the kernel for the other end's user ID (`SO_PEERCRED` on Linux, `getpeereid` on macOS) and drops a connection from any other user before reading a byte.
- **Framing.** A 4-byte big-endian length, then a JSON message, at most 4 MiB. An oversized length is refused from the header alone, so a hostile peer cannot make the daemon allocate gigabytes.
- **Timeouts.** Every read and write has two seconds, so a stalled client is dropped and cannot hold up anyone else.
- **Correlation IDs.** Every request carries an ID that its reply echoes, and the client checks it matches.
- **Versioning.** Every message carries a protocol version. A version the daemon does not speak gets a named `unsupported_version` reply.
- **Fail closed.** A handler that panics becomes an `internal` error reply, without the panic message, and the connection and daemon carry on.

## The messages

A request is `{"v": 1, "id": 7, "op": "sanitize", "project": "...", "session": "...", "text": "..."}`. A reply is `{"v": 1, "id": 7, "status": "ok", "data": {...}}` or `{"v": 1, "id": 7, "status": "err", "code": "bad_request", "message": "..."}`.

| Operation | What it asks |
| --- | --- |
| `ping`, `status` | Is it up, and what does it hold |
| `scan` | Find secrets in a text and describe them; nothing is stored |
| `sanitize` | Return the text with every secret replaced by its session placeholder |
| `secret_add`, `secret_import`, `secret_list` | Manage the secrets the daemon knows |
| `discover` | List credential files without reading them |

There is no operation that returns a secret's value. `Debug` output for requests shows sizes, never text or values.

## Performance

Release build, one Linux aarch64 container, over a real socket:

| | p50 | p99 |
| --- | --- | --- |
| `ping` round trip | 3 µs | 7.5 µs |

## Limits

- **Unix only.** Windows named pipes are not implemented; on Windows the client and server return an "unsupported" error. The crate type-checks for Windows but has not been run there.
- **One request at a time per connection.** The server runs a thread per connection; there is no pipelining and no streaming of large replies.
- **Same-user trust only.** The peer check separates users, not processes: any process running as you can talk to the daemon. Separating a sandboxed agent from the daemon is the job of the launcher, which is not built.
- **No authentication beyond the socket.** There are no per-session keys yet.
