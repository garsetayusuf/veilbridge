// A stand-in for Cursor's backend, just enough for `cursor-agent -p` to run a scripted turn.
//
// Cursor's CLI talks Connect-RPC (protobuf) to a private service, so it cannot be pointed at a
// plain HTTP capture endpoint. This server answers the handful of unary calls the CLI makes at
// start-up, then speaks the agent stream (`agent.v1.AgentService/Run`, HTTP/2): it reads the
// run request, asks the client to run the scripted tool calls, reads the results, and ends the
// turn. Everything the client sends over the stream is what a real backend would receive, so
// each decoded message is written to CAPTURE_DIR for the harness to scan for planted secrets.
//
// The message layouts were read from the CLI's own bundled schema; only the fields used here
// are encoded. Usage: node stand-in.js PORT CAPTURE_DIR 'JSON steps'
//   steps: [{"shell":"cat .env"}, {"read":"/path/.env"}]
"use strict";
const http = require("http"), http2 = require("http2"), net = require("net"), fs = require("fs"), zlib = require("zlib");

const [port, captureDir, stepsJson] = [Number(process.argv[2]), process.argv[3], process.argv[4] || "[]"];
const steps = JSON.parse(stepsJson);
fs.mkdirSync(captureDir, { recursive: true });
let captureN = 0;
const capture = (kind, buf) => fs.writeFileSync(`${captureDir}/req-${String(++captureN).padStart(6, "0")}.${kind}.body`, buf);

// ---- protobuf encoding, by hand ----
const varint = (n) => { const o = []; while (n > 127) { o.push((n & 127) | 128); n = Math.floor(n / 128); } o.push(n); return Buffer.from(o); };
const tag = (f, wire) => varint(f * 8 + wire);
const ld = (f, buf) => Buffer.concat([tag(f, 2), varint(buf.length), buf]);
const str = (f, s) => ld(f, Buffer.from(s));
const int = (f, n) => Buffer.concat([tag(f, 0), varint(n)]);
const cat = (...b) => Buffer.concat(b);

// ---- the unary calls the CLI makes before it starts a turn ----
const b64 = (o) => Buffer.from(JSON.stringify(o)).toString("base64url");
const jwt = [b64({ alg: "none", typ: "JWT" }), b64({ sub: "user_canary", iss: "https://example.invalid", exp: Math.floor(Date.now() / 1000) + 86400, iat: Math.floor(Date.now() / 1000) }), "sig"].join(".");
const model = cat(str(1, "vb-model"), str(3, "vb-model"), str(4, "VB Model"), str(5, "VB"));
const unary = (req, res, body) => {
  fs.appendFileSync(`${captureDir}/unary.log`, `${req.url} ${body.length}\n`);
  const ct = req.headers["content-type"] || "";
  if (req.url.includes("exchange_user_api_key")) { res.writeHead(200, { "content-type": "application/json" }); return res.end(JSON.stringify({ accessToken: jwt, refreshToken: "r" })); }
  if (req.url.endsWith("/GetUsableModels") || req.url.endsWith("/GetDefaultModelForCli")) { res.writeHead(200, { "content-type": ct }); return res.end(ld(1, model)); }
  if (ct.includes("proto")) { res.writeHead(200, { "content-type": ct }); return res.end(Buffer.alloc(0)); }
  res.writeHead(200, { "content-type": "application/json" }); res.end("{}");
};
const h1 = http.createServer((req, res) => { const b = []; req.on("data", (c) => b.push(c)); req.on("end", () => unary(req, res, Buffer.concat(b))); });

// ---- the agent stream ----
const envelope = (payload, flags = 0) => { const h = Buffer.alloc(5); h[0] = flags; h.writeUInt32BE(payload.length, 1); return Buffer.concat([h, payload]); };
const serverMsg = (field, inner) => envelope(ld(field, inner));
const textDelta = (text) => serverMsg(1, ld(1, str(1, text)));            // interaction_update { text_delta { text } }
const turnEnded = () => serverMsg(1, ld(14, cat(int(2, 1))));              // interaction_update { turn_ended { output_tokens } }
const execMsg = (id, step) => {
  const execId = `exec-${id}`, callId = `call-${id}`;
  let args;
  if (step.shell !== undefined) args = ld(2, cat(str(1, step.shell), str(2, step.cwd || process.env.PROJECT_DIR || "/"), int(3, 30000), str(4, callId), ld(8, Buffer.alloc(0))));
  else args = ld(7, cat(str(1, step.read), str(2, callId)));
  return serverMsg(2, cat(int(1, id), args, str(15, execId)));            // exec_server_message
};

const h2 = http2.createServer();
h2.on("stream", (stream, headers) => {
  if (!String(headers[":path"]).includes("AgentService/Run")) { stream.respond({ ":status": 404 }); return stream.end(); }
  stream.respond({ ":status": 200, "content-type": "application/connect+proto" });
  let buf = Buffer.alloc(0), next = 0, pending = 0, started = false, done = false;
  const sendNext = () => {
    if (next < steps.length) { pending++; stream.write(execMsg(++next, steps[next - 1])); return; }
    if (!done) { done = true; stream.write(textDelta("OK")); stream.write(turnEnded()); stream.write(envelope(Buffer.from("{}"), 2)); stream.end(); }
  };
  stream.on("data", (chunk) => {
    buf = Buffer.concat([buf, chunk]);
    while (buf.length >= 5) {
      const flags = buf[0], len = buf.readUInt32BE(1);
      if (buf.length < 5 + len) break;
      let payload = buf.subarray(5, 5 + len); buf = buf.subarray(5 + len);
      if (flags & 1) { try { payload = zlib.gunzipSync(payload); } catch {} }
      capture("stream", payload);
      const field = payload.length ? payload[0] >> 3 : 0;
      // 1 = run request: begin the script. 2 = a tool result. 7 = heartbeat.
      if (field === 1 && !started) { started = true; sendNext(); }
      else if (field === 2 && pending > 0) { pending--; fs.writeFileSync(`${captureDir}/tools-used`, String(next)); sendNext(); }
    }
  });
  stream.on("error", () => {});
});
h2.on("error", () => {});

h1.listen(port + 1, "127.0.0.1");
h2.listen(port + 2, "127.0.0.1");
net.createServer((sock) => {
  sock.once("data", (d) => {
    const up = net.connect(d.toString("latin1").startsWith("PRI * HTTP/2") ? port + 2 : port + 1, "127.0.0.1", () => { up.write(d); sock.pipe(up); up.pipe(sock); });
    up.on("error", () => sock.destroy()); sock.on("error", () => up.destroy());
  });
}).listen(port, "127.0.0.1", () => console.log("ready"));
