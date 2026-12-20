// A sanitizing gateway in front of Cursor's private backend.
//
//   node harness/cursor/gateway.js <listen port> <upstream host:port> <daemon socket>
//
// The CLI multiplexes two protocols on one port: HTTP/2 (prior knowledge) for the
// Connect-RPC agent stream, whose messages are protobuf, and HTTP/1.1 for unary JSON
// calls. The gateway accepts both on one listener, forwards HTTP/1.1 untouched, and for
// Connect-RPC it walks each protobuf message, sends every length-delimited UTF-8 text
// field through the Veilbridge daemon (Unix socket, 4-byte length + JSON frames), and
// rebuilds the message with the sanitized text. It fails closed: when the daemon cannot
// be reached or refuses, the request never reaches the upstream. Counts are logged,
// never bodies.
//
// Upstream: `host:port`, or `http://host:port` / `https://host:port`. Without a scheme
// a loopback upstream is plain h2c (the stand-in) and anything else is TLS (the real
// backend). The upstream sees one connection per downstream request.
"use strict";
const http = require("http");
const http2 = require("http2");
const https = require("https");
const net = require("net");
const zlib = require("zlib");

const isUtf8 = require("buffer").isUtf8 || ((b) => {
  try { new TextDecoder("utf-8", { fatal: true }).decode(b); return true; } catch { return false; }
});

// The daemon's frame limit is 4 MiB including the JSON envelope.
const MAX_TEXT = 3 * 1024 * 1024;
// One Connect message, before gunzip; and a cap on what gunzip may produce.
const MAX_ENVELOPE = 16 * 1024 * 1024;
// While the daemon is slow, pause the client stream once this much is buffered.
const MAX_BUFFERED = 2 * MAX_ENVELOPE;
const MAX_DEPTH = 64;
// Headers that belong to one connection and must not be forwarded.
const HOP = new Set(["connection", "keep-alive", "proxy-connection", "proxy-authorization", "transfer-encoding", "upgrade", "te", "trailer", "host"]);

// The hop-by-hop set for one message: HOP plus every name its Connection header lists
// (RFC 9110 section 7.6.1), so `Connection: x-secret` also drops x-secret.
function hopHeaders(headers) {
  const hop = new Set(HOP);
  const connection = headers.connection;
  if (connection) {
    for (const name of String(connection).split(",")) {
      const n = name.trim().toLowerCase();
      if (n) hop.add(n);
    }
  }
  return hop;
}

// ---- protobuf, by hand ----

function readVarint(buf, i) {
  let n = 0, m = 1, shift = 0;
  while (i < buf.length) {
    const c = buf[i++];
    n += (c & 0x7f) * m;
    if (!(c & 0x80)) return [n, i];
    m *= 128;
    if (++shift > 9) return null; // past a 64-bit varint: not something we can skip safely
  }
  return null;
}

function writeVarint(n) {
  const out = [];
  while (n > 127) { out.push((n & 127) | 128); n = Math.floor(n / 128); }
  out.push(n);
  return Buffer.from(out);
}

// The fields of one message, or null when the bytes are not a well-formed message.
// Each field keeps its exact original bytes (start..end); `payload` is the content of
// a length-delimited field (after the length prefix) and the raw value otherwise.
function parseMessage(buf) {
  const fields = [];
  let i = 0;
  while (i < buf.length) {
    const start = i;
    const t = readVarint(buf, i);
    if (!t) return null;
    const [key, afterTag] = t;
    const no = Math.floor(key / 8), wire = key & 7;
    if (no === 0) return null;
    i = afterTag;
    let payloadStart = afterTag;
    if (wire === 0) {
      const v = readVarint(buf, i);
      if (!v) return null;
      i = v[1];
    } else if (wire === 2) {
      const l = readVarint(buf, i);
      if (!l) return null;
      payloadStart = l[1];
      i = payloadStart + l[0];
      if (i > buf.length) return null;
    } else if (wire === 1) {
      i += 8;
      if (i > buf.length) return null;
    } else if (wire === 5) {
      i += 4;
      if (i > buf.length) return null;
    } else {
      return null; // groups and reserved wire types are not messages we understand
    }
    fields.push({ start, end: i, tag: buf.subarray(start, afterTag), wire, payload: buf.subarray(payloadStart, i) });
  }
  return fields;
}

const PRINTABLE = (s) => {
  for (const ch of s) {
    const c = ch.codePointAt(0);
    if (c === 9 || c === 10 || c === 13) continue;
    if (c < 0x20 || c === 0x7f) return false;
  }
  return true;
};

// Walk one protobuf message and rebuild it with every text field sanitized.
//
// A length-delimited payload is text when it is valid UTF-8 and looks like text
// (printable, or not parseable as a message at all); otherwise it is walked as a
// nested message. Length prefixes are rebuilt from the new payloads. It fails
// closed: a payload that is neither text nor a well-formed message is an error
// (the caller resets the stream), because text could be hiding in bytes the daemon
// never sees. `sanitizeText` is async and must return the sanitized text.
async function walkMessage(buf, sanitizeText, stats = {}, depth = 0) {
  if (depth > MAX_DEPTH) throw new Error("protobuf nesting is too deep");
  if (buf.length === 0) return buf;
  const fields = parseMessage(buf);
  const text = isUtf8(buf) ? buf.toString("utf8") : null;
  // The root is known to be a message; below it, printable UTF-8 is text even when it
  // happens to parse as a message ("hello" parses as three varint fields).
  const asText = text !== null && (depth === 0 ? fields === null : PRINTABLE(text));
  if (fields !== null && !asText) {
    const out = [];
    let changed = false;
    for (const f of fields) {
      stats.fields = (stats.fields || 0) + 1;
      if (f.wire === 2 && f.payload.length > 0) {
        const clean = await walkMessage(f.payload, sanitizeText, stats, depth + 1);
        if (!clean.equals(f.payload)) {
          changed = true;
          out.push(f.tag, writeVarint(clean.length), clean);
          continue;
        }
      } else if (f.wire === 1 || f.wire === 5) {
        // Fixed-width fields are numbers upstream, but their 4 or 8 bytes are
        // arbitrary: a printable payload is text hidden in a number. (A varint,
        // wire 0, is safe: every byte but the last has the high bit set, so at most
        // one ASCII byte fits, and it is read as an integer, never as text.)
        if (isUtf8(f.payload) && PRINTABLE(f.payload.toString("utf8"))) {
          throw new Error("a text payload is hidden in a fixed-width protobuf field");
        }
      }
      out.push(buf.subarray(f.start, f.end));
    }
    return changed ? Buffer.concat(out) : buf;
  }
  if (text === null) throw new Error("a protobuf payload is neither text nor a message");
  if (Buffer.byteLength(text, "utf8") > MAX_TEXT) throw new Error("a text field is over the daemon's message limit");
  stats.texts = (stats.texts || 0) + 1;
  const clean = await sanitizeText(text);
  if (typeof clean !== "string") throw new Error("the sanitizer did not return text");
  if (clean !== text) stats.replaced = (stats.replaced || 0) + 1;
  return Buffer.from(clean, "utf8");
}

// ---- Connect envelope: 1 flag byte, 4-byte big-endian length, payload ----

function parseEnvelope(buf, offset = 0) {
  if (buf.length - offset < 5) return null;
  const flags = buf[offset];
  const len = buf.readUInt32BE(offset + 1);
  if (flags & ~3) throw new Error("unknown Connect envelope flags");
  if (len > MAX_ENVELOPE) throw new Error("a Connect message is too large");
  if (buf.length - offset - 5 < len) return null;
  return { flags, payload: buf.subarray(offset + 5, offset + 5 + len), next: offset + 5 + len };
}

function encodeEnvelope(flags, payload) {
  const head = Buffer.alloc(5);
  head[0] = flags;
  head.writeUInt32BE(payload.length, 1);
  return Buffer.concat([head, payload]);
}

// ---- daemon client: one framed JSON request per text ----

function daemonSanitize(socketPath, { project, session, id, text }) {
  return new Promise((resolve, reject) => {
    const sock = net.connect(socketPath);
    let buf = Buffer.alloc(0);
    let settled = false;
    const done = (err, value) => {
      if (settled) return;
      settled = true;
      sock.destroy();
      if (err) reject(err);
      else resolve(value);
    };
    sock.setTimeout(15000, () => done(new Error("the daemon did not answer in time")));
    sock.on("connect", () => {
      const payload = Buffer.from(JSON.stringify({ v: 1, id, op: "sanitize", project, session, text }));
      const head = Buffer.alloc(4);
      head.writeUInt32BE(payload.length);
      sock.write(Buffer.concat([head, payload]));
    });
    sock.on("data", (chunk) => {
      buf = Buffer.concat([buf, chunk]);
      if (buf.length < 4) return;
      const len = buf.readUInt32BE(0);
      if (len > 8 * 1024 * 1024) return done(new Error("the daemon reply is too large"));
      if (buf.length < 4 + len) return;
      let reply;
      try { reply = JSON.parse(buf.subarray(4, 4 + len).toString("utf8")); } catch { return done(new Error("the daemon reply is malformed")); }
      if (reply.v !== 1 || reply.id !== id) return done(new Error("the daemon reply does not match the request"));
      if (reply.status !== "ok") return done(new Error(`the daemon refused (${reply.code || "unknown"})`));
      const clean = reply.data && reply.data.text;
      if (typeof clean !== "string") return done(new Error("the daemon reply has no text"));
      done(null, clean);
    });
    sock.on("error", (e) => done(e));
    sock.on("close", () => done(new Error("the daemon closed the connection")));
  });
}

// ---- upstream ----

function parseUpstream(arg) {
  const m = /^(https?):\/\//.exec(arg);
  const rest = m ? arg.slice(m[0].length) : arg;
  const at = rest.lastIndexOf(":");
  if (at < 1) throw new Error(`upstream must be host:port, got ${arg}`);
  const host = rest.slice(0, at);
  const port = Number(rest.slice(at + 1));
  if (!Number.isInteger(port) || port <= 0 || port > 65535) throw new Error(`bad upstream port in ${arg}`);
  const scheme = m ? m[1] : ["127.0.0.1", "localhost", "::1", "[::1]"].includes(host) ? "http" : "https";
  return { host, port, scheme, authority: `${host}:${port}`, url: `${scheme}://${host}:${port}` };
}

function requestHeaders(headers, upstream) {
  const hop = hopHeaders(headers);
  const out = {};
  for (const [k, v] of Object.entries(headers)) {
    const lk = k.toLowerCase();
    if (lk === ":authority" || lk === ":scheme" || lk === "content-length" || hop.has(lk)) continue;
    out[lk] = v;
  }
  out[":authority"] = upstream.authority;
  out[":scheme"] = upstream.scheme;
  return out;
}

function responseHeaders(headers) {
  const hop = hopHeaders(headers);
  const out = {};
  for (const [k, v] of Object.entries(headers)) {
    const lk = k.toLowerCase();
    if (lk !== ":status" && hop.has(lk)) continue;
    out[lk] = v;
  }
  return out;
}

function h1Headers(headers, authority) {
  const hop = hopHeaders(headers);
  const out = {};
  for (const [k, v] of Object.entries(headers)) {
    if (!hop.has(k.toLowerCase())) out[k] = v;
  }
  if (authority) out.host = authority;
  return out;
}

// `application/connect+proto` and gRPC are envelope-framed; unary protobuf is one
// message; anything else (JSON, unknown) is "raw". Only the HTTP/1.1 startup calls may
// pass raw: on the agent stream a raw body is refused before anything is forwarded.
function bodyKind(contentType) {
  const ct = String(contentType || "").toLowerCase();
  if (ct.includes("connect+proto") || ct.includes("grpc")) return "envelope";
  if (ct.includes("application/proto") || ct.includes("application/x-protobuf")) return "message";
  return "raw";
}

const summary = (path, s) =>
  `[gateway] h2 ${path} frames=${s.frames} fields=${s.fields} texts=${s.texts} replaced=${s.replaced} in=${s.bytesIn} out=${s.bytesOut} maxBuffered=${s.buffered || 0}`;

const listenOn = (server) => new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));

// The gateway's public listener, ready to listen. It multiplexes like the stand-in:
// the first bytes of a connection decide HTTP/2 (the Connect-RPC stream) or HTTP/1.1
// (unary JSON calls).
async function createGateway({ upstream: upstreamArg, daemonSocket, log = console }) {
  const upstream = parseUpstream(upstreamArg);
  const project = "cursor-gateway";
  const session = `cursor-gateway-${process.pid}`;
  let nextId = 1;
  const sanitizeText = (text) => daemonSanitize(daemonSocket, { project, session, id: nextId++, text });

  const h1 = http.createServer();
  h1.on("request", (req, res) => {
    log.info(`[gateway] h1 ${req.method} ${String(req.url).split("?")[0]}`);
    const lib = upstream.scheme === "https" ? https : http;
    const out = lib.request(
      { host: upstream.host, port: upstream.port, method: req.method, path: req.url, headers: h1Headers(req.headers, upstream.authority) },
      (reply) => {
        res.writeHead(reply.statusCode || 502, h1Headers(reply.headers, null));
        reply.pipe(res);
      },
    );
    out.on("error", () => {
      if (!res.headersSent) res.writeHead(502);
      res.end();
    });
    req.on("error", () => out.destroy());
    req.pipe(out);
  });

  // HTTP/2: the Connect-RPC agent stream.
  const h2 = http2.createServer();
  h2.on("stream", (stream, headers) => {
    const path = String(headers[":path"] || "");
    // Logs never carry the query string: it can hold tokens.
    const logPath = path.split("?")[0];
    const kind = bodyKind(headers["content-type"]);
    const stats = { frames: 0, fields: 0, texts: 0, replaced: 0, bytesIn: 0, bytesOut: 0 };
    let upstreamSession = null;
    let request = null;
    let failed = false;

    const fail = (err) => {
      if (failed) return;
      failed = true;
      log.error(`[gateway] fail-closed ${logPath}: ${err.message}`);
      if (request) request.destroy();
      if (upstreamSession) upstreamSession.destroy();
      if (!stream.closed) stream.close(http2.constants.NGHTTP2_INTERNAL_ERROR);
    };

    // Opened only once the first sanitized bytes are ready, so a request that fails
    // to sanitize never reaches the upstream at all.
    const ensure = () => {
      if (request) return request;
      upstreamSession = http2.connect(upstream.url);
      upstreamSession.on("error", fail);
      request = upstreamSession.request(requestHeaders(headers, upstream));
      request.on("response", (h) => {
        if (failed || stream.closed) return;
        stream.respond(responseHeaders(h));
      });
      request.on("data", (chunk) => {
        stats.bytesOut += chunk.length;
        if (stream.closed) return;
        if (!stream.write(chunk)) request.pause();
      });
      stream.on("drain", () => request && request.resume());
      request.on("trailers", (t) => {
        if (stream.closed) return;
        try { stream.addTrailers(responseHeaders(t)); } catch {}
      });
      request.on("end", () => {
        if (!stream.closed) stream.end();
        upstreamSession.close();
      });
      request.on("error", fail);
      return request;
    };

    stream.on("error", () => {});
    stream.on("close", () => {
      if (request) request.destroy();
      if (upstreamSession) upstreamSession.close();
      log.info(summary(logPath, stats));
    });

    // The agent stream is protobuf-only. A JSON or unknown content type there is not
    // forwarded raw: the daemon would never see its text. The HTTP/1.1 startup calls
    // on the h1 listener are the JSON endpoints and still pass through untouched.
    if (kind === "raw" && path.startsWith("/agent.v1.AgentService/")) {
      fail(new Error("a non-protobuf content type on the agent stream"));
      return;
    }

    if (kind === "raw") {
      stream.pipe(ensure());
      return;
    }

    if (kind === "message") {
      const chunks = [];
      let total = 0;
      stream.on("data", (c) => {
        stats.bytesIn += c.length;
        total += c.length;
        if (total > MAX_ENVELOPE) return fail(new Error("a protobuf body is too large"));
        chunks.push(c);
      });
      stream.on("end", () => {
        if (failed) return;
        (async () => {
          const clean = await walkMessage(Buffer.concat(chunks), sanitizeText, stats);
          ensure().end(clean);
        })().catch(fail);
      });
      return;
    }

    // Envelope-framed: sanitize and forward one message at a time, so the client's
    // request/response turns keep flowing. While the daemon is slow the client stream
    // is paused once the buffer passes the cap, so it cannot grow without bound.
    let buf = Buffer.alloc(0);
    let paused = false;
    let chain = Promise.resolve();
    const drain = async () => {
      while (!failed) {
        const env = parseEnvelope(buf);
        if (!env) break;
        buf = buf.subarray(env.next);
        let payload = env.payload;
        if (env.flags & 1) payload = zlib.gunzipSync(payload, { maxOutputLength: MAX_ENVELOPE });
        const clean = await walkMessage(payload, sanitizeText, stats);
        stats.frames++;
        // Re-sent uncompressed: only the end-stream flag survives (the backend
        // accepts uncompressed messages even when the client compressed some).
        ensure().write(encodeEnvelope(env.flags & 2, clean));
      }
      // The leftover is at most one incomplete envelope, so this always resumes; the
      // cap is the guard against resuming while still over it.
      if (paused && !failed && buf.length < MAX_BUFFERED) {
        paused = false;
        stream.resume();
      }
    };
    stream.on("data", (c) => {
      stats.bytesIn += c.length;
      buf = Buffer.concat([buf, c]);
      stats.buffered = Math.max(stats.buffered || 0, buf.length);
      if (!paused && buf.length > MAX_BUFFERED) {
        paused = true;
        stream.pause();
      }
      chain = chain.then(drain).catch(fail);
    });
    stream.on("end", () => {
      chain = chain
        .then(() => {
          if (failed) return;
          if (buf.length) throw new Error("a truncated Connect message");
          ensure().end();
        })
        .catch(fail);
    });
  });

  await listenOn(h1);
  await listenOn(h2);
  const ports = { h1: h1.address().port, h2: h2.address().port };
  const mux = net.createServer((sock) => {
    sock.on("error", () => {});
    sock.once("data", (first) => {
      const up = net.connect(first.toString("latin1").startsWith("PRI * HTTP/2") ? ports.h2 : ports.h1, "127.0.0.1", () => {
        up.write(first);
        sock.pipe(up);
        up.pipe(sock);
      });
      up.on("error", () => sock.destroy());
      sock.on("error", () => up.destroy());
    });
  });
  mux.on("close", () => { h1.close(); h2.close(); });
  return mux;
}

if (require.main === module) {
  const [port, upstream, daemonSocket] = process.argv.slice(2);
  if (!port || !upstream || !daemonSocket) {
    console.error("usage: gateway.js <listen port> <upstream host:port> <daemon socket>");
    process.exit(2);
  }
  createGateway({ upstream, daemonSocket }).then((server) => {
    server.listen(Number(port), "127.0.0.1", () => console.log(`gateway listening on 127.0.0.1:${port} -> ${upstream}`));
  }).catch((e) => { console.error(e.message); process.exit(1); });
}

module.exports = { createGateway, walkMessage, parseMessage, parseEnvelope, encodeEnvelope, readVarint, writeVarint, parseUpstream, daemonSanitize };
