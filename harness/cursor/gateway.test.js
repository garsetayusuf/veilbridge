// Tests for the sanitizing Cursor gateway. No agent and no real daemon are needed:
// the protobuf walker is tested directly, and the end-to-end cases run a tiny h2
// echo backend, the gateway and (for the canary case) a fake daemon on a Unix socket.
"use strict";
const { test } = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const http = require("node:http");
const http2 = require("node:http2");
const net = require("node:net");
const os = require("node:os");
const path = require("node:path");
const zlib = require("node:zlib");

const { createGateway, walkMessage, parseMessage, parseEnvelope, encodeEnvelope, writeVarint } = require("./gateway.js");

const quiet = { info() {}, error() {} };
const ld = (no, payload) => Buffer.concat([writeVarint(no * 8 + 2), writeVarint(payload.length), payload]);

test("the walker round-trips a message with no text changes byte for byte", async () => {
  const inner = Buffer.concat([ld(1, Buffer.from("hi")), Buffer.from([0x10, 0x2a])]);
  const msg = Buffer.concat([
    Buffer.from([0x08, 0x07]), // field 1, varint 7
    Buffer.from([0x15, 1, 2, 3, 4]), // field 2, fixed32
    Buffer.from([0x19, 1, 2, 3, 4, 5, 6, 7, 8]), // field 3, fixed64
    ld(4, Buffer.from([0x08, 0x07, 0x15, 1, 2, 3, 4])), // nested message of numbers only
    ld(5, inner), // nested message with a text field
  ]);
  const out = await walkMessage(msg, async (t) => t, {});
  assert.ok(out.equals(msg), "an identity sanitizer must not change a byte");
});

test("a wire-2 payload that is neither text nor a message is refused", async () => {
  // Binary the walker cannot classify could carry text the daemon never saw.
  await assert.rejects(walkMessage(ld(1, Buffer.from([0xff, 0xfe])), async (t) => t, {}), /neither text nor a message/);
});

test("a canary hidden in fixed-width fields behind a varint prefix is refused", async () => {
  // 0x08 makes the payload non-text, so it is walked as a message; the canary then
  // sits in a fixed64 field whose bytes would otherwise be copied verbatim.
  const hidden = Buffer.concat([Buffer.from([0x08, 0x01, 0x09]), Buffer.from("CANARY!!")]);
  await assert.rejects(walkMessage(ld(1, hidden), async (t) => t.replaceAll("CANARY", "<S1>"), {}), /hidden in a fixed-width/);
});

test("the walker replaces text and rebuilds every length prefix", async () => {
  const inner = ld(1, Buffer.from("key CANARY here"));
  const msg = Buffer.concat([Buffer.from([0x08, 0x07]), ld(3, inner)]);
  const stats = {};
  const out = await walkMessage(msg, async (t) => t.replaceAll("CANARY", "<S1>"), stats);

  const fields = parseMessage(out);
  assert.ok(fields, "the rebuilt message must parse");
  assert.equal(out.length, fields[1].end, "the outer field must cover the rebuilt payload exactly");
  assert.deepEqual(fields[0].payload, Buffer.from([0x07]), "a varint field keeps its bytes");
  const nested = parseMessage(fields[1].payload);
  assert.ok(nested, "the nested message must parse");
  assert.equal(nested[0].payload.toString(), "key <S1> here");
  assert.equal(nested[0].payload.length, Buffer.byteLength("key <S1> here"), "the inner prefix matches the new text");
  assert.deepEqual([stats.fields, stats.texts, stats.replaced], [3, 1, 1]);
});

test("printable text that happens to parse as a message is still sanitized as text", async () => {
  // "hello" parses as three varint fields, but it is text and must reach the sanitizer.
  const msg = ld(1, Buffer.from("hello"));
  const seen = [];
  const out = await walkMessage(msg, async (t) => { seen.push(t); return t; }, {});
  assert.deepEqual(seen, ["hello"]);
  assert.ok(out.equals(msg));
});

test("the Connect envelope round-trips and a short buffer is not an envelope", () => {
  const payload = Buffer.from("x".repeat(300));
  const enc = encodeEnvelope(1, payload);
  const parsed = parseEnvelope(enc);
  assert.equal(parsed.flags, 1);
  assert.ok(parsed.payload.equals(payload));
  assert.equal(parsed.next, enc.length);
  assert.equal(parseEnvelope(enc.subarray(0, 4)), null);
});

// ---- end to end: echo backend, gateway, optional fake daemon ----

function echoBackend() {
  return new Promise((resolve) => {
    const received = [];
    const seen = [];
    const server = http2.createServer();
    server.on("stream", (stream, headers) => {
      const chunks = [];
      stream.on("data", (c) => chunks.push(c));
      stream.on("end", () => {
        const body = Buffer.concat(chunks);
        received.push(body);
        seen.push(headers);
        stream.respond({ ":status": 200, "content-type": headers["content-type"] || "application/connect+proto" });
        stream.end(body);
      });
      stream.on("error", () => {});
    });
    server.listen(0, "127.0.0.1", () => resolve({ server, received, headers: seen, port: server.address().port }));
  });
}

// An HTTP/1.1 backend that records the headers it was sent.
function h1Backend() {
  return new Promise((resolve) => {
    const received = [];
    const server = http.createServer((req, res) => {
      const chunks = [];
      req.on("data", (c) => chunks.push(c));
      req.on("end", () => {
        received.push({ headers: req.headers, body: Buffer.concat(chunks) });
        res.writeHead(200);
        res.end("ok");
      });
    });
    server.listen(0, "127.0.0.1", () => resolve({ server, received, port: server.address().port }));
  });
}

function h1Request(port, headers) {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: "127.0.0.1", port, method: "POST", path: "/v1/startup", headers }, (res) => {
      res.resume();
      res.on("end", resolve);
    });
    req.on("error", reject);
    req.end("{}");
  });
}

// A daemon that knows one rule: CANARY becomes <S1>.
function fakeDaemon(socketPath) {
  return new Promise((resolve) => {
    const server = net.createServer((sock) => {
      let buf = Buffer.alloc(0);
      sock.on("data", (chunk) => {
        buf = Buffer.concat([buf, chunk]);
        while (buf.length >= 4) {
          const len = buf.readUInt32BE(0);
          if (buf.length < 4 + len) break;
          const req = JSON.parse(buf.subarray(4, 4 + len).toString("utf8"));
          buf = buf.subarray(4 + len);
          const payload = Buffer.from(JSON.stringify({
            v: 1,
            id: req.id,
            status: "ok",
            data: { text: req.text.replaceAll("CANARY", "<S1>"), replacements: [] },
          }));
          const head = Buffer.alloc(4);
          head.writeUInt32BE(payload.length);
          sock.write(Buffer.concat([head, payload]));
        }
      });
      sock.on("error", () => {});
    });
    server.listen(socketPath, () => resolve(server));
  });
}

function listen(server) {
  return new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve(server.address().port)));
}

// Send one request and collect the response, or reject when the stream fails.
function exchange(port, body, { path = "/agent.v1.AgentService/Run", contentType = "application/connect+proto" } = {}) {
  const client = http2.connect(`http://127.0.0.1:${port}`);
  client.on("error", () => {});
  return new Promise((resolve, reject) => {
    const req = client.request({ ":method": "POST", ":path": path, "content-type": contentType });
    const chunks = [];
    req.on("data", (c) => chunks.push(c));
    req.on("end", () => { client.close(); resolve(Buffer.concat(chunks)); });
    req.on("error", (e) => { client.close(); reject(e); });
    req.end(body);
  });
}

// Send one request and resolve when it fails (error or reset), never forwarding.
function exchangeFails(port, body, { path = "/agent.v1.AgentService/Run", contentType = "application/connect+proto" } = {}) {
  const client = http2.connect(`http://127.0.0.1:${port}`);
  client.on("error", () => {});
  return new Promise((resolve, reject) => {
    const req = client.request({ ":method": "POST", ":path": path, "content-type": contentType });
    req.on("data", () => {});
    req.on("error", () => { client.close(); resolve(); });
    req.on("close", () => { client.close(); resolve(); });
    req.end(body);
    setTimeout(() => { client.close(); reject(new Error("the request was not refused")); }, 3000).unref();
  });
}

async function waitFor(fn, ms = 2000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (fn()) return true;
    await new Promise((r) => setTimeout(r, 10));
  }
  return false;
}

test("a canary in a gzipped Connect message reaches the backend as a placeholder", async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vb-gw-"));
  const socket = path.join(dir, "d.sock");
  const backend = await echoBackend();
  const daemon = await fakeDaemon(socket);
  const gateway = await createGateway({ upstream: `127.0.0.1:${backend.port}`, daemonSocket: socket, log: quiet });
  const port = await listen(gateway);
  t.after(() => {
    gateway.close();
    daemon.close();
    backend.server.close();
    fs.rmSync(dir, { recursive: true, force: true });
  });

  const message = ld(1, Buffer.from("hello CANARY world"));
  const reply = await exchange(port, encodeEnvelope(1, zlib.gzipSync(message)));

  assert.equal(backend.received.length, 1, "the backend got exactly one request");
  assert.ok(!backend.received[0].includes("CANARY"), "the canary must not reach the backend");
  const env = parseEnvelope(backend.received[0]);
  assert.equal(env.flags & 1, 0, "the forwarded message is no longer gzipped");
  const text = parseMessage(env.payload)[0].payload.toString();
  assert.equal(text, "hello <S1> world");
  assert.ok(reply.length > 0, "the backend's reply came back through the gateway");
});

test("with no daemon socket the gateway fails closed and forwards nothing", async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vb-gw-"));
  const backend = await echoBackend();
  const gateway = await createGateway({ upstream: `127.0.0.1:${backend.port}`, daemonSocket: path.join(dir, "missing.sock"), log: quiet });
  const port = await listen(gateway);
  t.after(() => {
    gateway.close();
    backend.server.close();
    fs.rmSync(dir, { recursive: true, force: true });
  });

  await exchangeFails(port, encodeEnvelope(0, ld(1, Buffer.from("a secret"))));
  assert.equal(backend.received.length, 0, "nothing may reach the backend when the daemon is unreachable");
});

test("a JSON content type on the agent stream fails closed and forwards nothing", async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vb-gw-"));
  const backend = await echoBackend();
  const gateway = await createGateway({ upstream: `127.0.0.1:${backend.port}`, daemonSocket: path.join(dir, "missing.sock"), log: quiet });
  const port = await listen(gateway);
  t.after(() => {
    gateway.close();
    backend.server.close();
    fs.rmSync(dir, { recursive: true, force: true });
  });

  // A canary in a JSON body must not slip through just because the content type
  // is not protobuf: the agent stream is refused before anything is forwarded.
  await exchangeFails(port, Buffer.from('{"secret":"CANARY"}'), { contentType: "application/connect+json" });
  assert.equal(backend.received.length, 0, "a non-protobuf agent stream must not reach the backend");
});

test("Connection-listed headers and proxy-authorization never reach the upstream", async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vb-gw-"));
  const backend = await h1Backend();
  const gateway = await createGateway({ upstream: `127.0.0.1:${backend.port}`, daemonSocket: path.join(dir, "missing.sock"), log: quiet });
  const port = await listen(gateway);
  t.after(() => {
    gateway.close();
    backend.server.close();
    fs.rmSync(dir, { recursive: true, force: true });
  });

  await h1Request(port, { connection: "x-secret", "x-secret": "canary", "proxy-authorization": "canary", "x-keep": "kept" });
  assert.equal(backend.received.length, 1, "the startup call still passes through");
  const headers = backend.received[0].headers;
  assert.equal(headers["x-secret"], undefined, "a Connection-listed header must be stripped");
  assert.equal(headers["proxy-authorization"], undefined, "proxy-authorization is hop-by-hop");
  assert.equal(headers["x-keep"], "kept", "ordinary headers still pass");
});

test("the h2 log line never carries the query string", async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vb-gw-"));
  const socket = path.join(dir, "d.sock");
  const backend = await echoBackend();
  const daemon = await fakeDaemon(socket);
  const logs = [];
  const log = { info: (m) => logs.push(m), error: (m) => logs.push(m) };
  const gateway = await createGateway({ upstream: `127.0.0.1:${backend.port}`, daemonSocket: socket, log });
  const port = await listen(gateway);
  t.after(() => {
    gateway.close();
    daemon.close();
    backend.server.close();
    fs.rmSync(dir, { recursive: true, force: true });
  });

  await exchange(port, encodeEnvelope(0, ld(1, Buffer.from("hello"))), { path: "/agent.v1.AgentService/Run?token=canary" });
  assert.ok(await waitFor(() => logs.some((l) => l.startsWith("[gateway] h2"))), "the summary was logged");
  assert.ok(!logs.join("\n").includes("canary"), "a token in the query string must not be logged");
});

test("a stalled daemon makes the gateway stop reading instead of buffering without bound", async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vb-gw-"));
  const socket = path.join(dir, "d.sock");
  const backend = await echoBackend();
  const sockets = [];
  const daemon = await new Promise((resolve) => {
    // Reads requests, never answers: the sanitize chain stalls on the first frame.
    const server = net.createServer((sock) => {
      sockets.push(sock);
      sock.on("data", () => {});
      sock.on("error", () => {});
    });
    server.listen(socket, () => resolve(server));
  });
  const logs = [];
  const log = { info: (m) => logs.push(m), error: (m) => logs.push(m) };
  const gateway = await createGateway({ upstream: `127.0.0.1:${backend.port}`, daemonSocket: socket, log });
  const port = await listen(gateway);
  t.after(() => {
    for (const s of sockets) s.destroy();
    gateway.close();
    daemon.close();
    backend.server.close();
    fs.rmSync(dir, { recursive: true, force: true });
  });

  const client = http2.connect(`http://127.0.0.1:${port}`);
  client.on("error", () => {});
  const req = client.request({ ":method": "POST", ":path": "/agent.v1.AgentService/Run", "content-type": "application/connect+proto" });
  req.on("error", () => {});
  // Warm up: let the mux finish wiring the connection before the burst.
  req.write(encodeEnvelope(0, ld(1, Buffer.from("warm"))));
  await new Promise((r) => setTimeout(r, 200));
  const frame = encodeEnvelope(0, ld(1, Buffer.from("x".repeat(64 * 1024))));
  const LIMIT = 64 * 1024 * 1024;
  let written = 0;
  while (written < LIMIT) {
    written += frame.length;
    if (req.write(frame)) continue;
    const drained = await new Promise((resolve) => {
      const timer = setTimeout(() => resolve(false), 2000);
      req.once("drain", () => { clearTimeout(timer); resolve(true); });
    });
    if (!drained) break;
  }
  client.destroy();
  await waitFor(() => logs.some((l) => l.includes("maxBuffered=")));
  const max = Number(/maxBuffered=(\d+)/.exec(logs.join("\n"))?.[1]);
  // The cap is 2 * MAX_ENVELOPE (32 MiB): a stalled daemon must stop the reads there,
  // not let the client push the whole 64 MiB into memory.
  assert.ok(max > 0, "the summary reports the peak buffer");
  assert.ok(max < 40 * 1024 * 1024, `the gateway buffered ${max} bytes from a stalled daemon; it must stop reading at the cap (32 MiB)`);
});

test("a unary protobuf body over the cap is refused", async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vb-gw-"));
  const socket = path.join(dir, "d.sock");
  const backend = await echoBackend();
  const daemon = await fakeDaemon(socket);
  const gateway = await createGateway({ upstream: `127.0.0.1:${backend.port}`, daemonSocket: socket, log: quiet });
  const port = await listen(gateway);
  t.after(() => {
    gateway.close();
    daemon.close();
    backend.server.close();
    fs.rmSync(dir, { recursive: true, force: true });
  });

  const field = ld(1, Buffer.from("y".repeat(2 * 1024 * 1024)));
  const body = Buffer.concat(Array.from({ length: 9 }, () => field)); // 18 MiB > MAX_ENVELOPE
  await exchangeFails(port, body, { contentType: "application/proto" });
  assert.equal(backend.received.length, 0, "an over-cap body must not reach the backend");
});
