// Tests for the sanitizing Cursor gateway. No agent and no real daemon are needed:
// the protobuf walker is tested directly, and the end-to-end cases run a tiny h2
// echo backend, the gateway and (for the canary case) a fake daemon on a Unix socket.
"use strict";
const { test } = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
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
    ld(4, Buffer.from([0xff, 0xfe])), // not UTF-8, not a message: untouched
    ld(5, inner), // nested message with a text field
  ]);
  const out = await walkMessage(msg, async (t) => t, {});
  assert.ok(out.equals(msg), "an identity sanitizer must not change a byte");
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
    const server = http2.createServer();
    server.on("stream", (stream, headers) => {
      const chunks = [];
      stream.on("data", (c) => chunks.push(c));
      stream.on("end", () => {
        const body = Buffer.concat(chunks);
        received.push(body);
        stream.respond({ ":status": 200, "content-type": headers["content-type"] || "application/connect+proto" });
        stream.end(body);
      });
      stream.on("error", () => {});
    });
    server.listen(0, "127.0.0.1", () => resolve({ server, received, port: server.address().port }));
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
function exchange(port, body) {
  const client = http2.connect(`http://127.0.0.1:${port}`);
  client.on("error", () => {});
  return new Promise((resolve, reject) => {
    const req = client.request({ ":method": "POST", ":path": "/agent.v1.AgentService/Run", "content-type": "application/connect+proto" });
    const chunks = [];
    req.on("data", (c) => chunks.push(c));
    req.on("end", () => { client.close(); resolve(Buffer.concat(chunks)); });
    req.on("error", (e) => { client.close(); reject(e); });
    req.end(body);
  });
}

// Send one request and resolve when it fails (error or reset), never forwarding.
function exchangeFails(port, body) {
  const client = http2.connect(`http://127.0.0.1:${port}`);
  client.on("error", () => {});
  return new Promise((resolve, reject) => {
    const req = client.request({ ":method": "POST", ":path": "/agent.v1.AgentService/Run", "content-type": "application/connect+proto" });
    req.on("data", () => {});
    req.on("error", () => { client.close(); resolve(); });
    req.on("close", () => { client.close(); resolve(); });
    req.end(body);
    setTimeout(() => { client.close(); reject(new Error("the request was not refused")); }, 3000).unref();
  });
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
