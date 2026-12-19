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
//   steps: [{"shell":"cat .env"}, {"read":"/path/.env"}, {"mcp":{"tool":"get_customer","args":{"id":1}}},
//           {"hook":"beforeSubmitPrompt"}, {"subagent":{"type":"explore","prompt":"read the file"}}]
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
const fixed64 = (f, d) => { const b = Buffer.alloc(9); b[0] = (f << 3) | 1; b.writeDoubleLE(d, 1); return b; };

// ---- protobuf decoding, just enough to read the prompt back out of a run request ----
const readVarint = (b, i) => { let n = 0, m = 1, c; do { c = b[i++]; n += (c & 127) * m; m *= 128; } while (c & 128); return [n, i]; };
const field = (buf, no) => {
  for (let i = 0; i < buf.length;) {
    let k, v; [k, i] = readVarint(buf, i);
    if ((k >> 3) === no) {
      if ((k & 7) === 2) { [v, i] = readVarint(buf, i); return buf.subarray(i, i + v); }
      if ((k & 7) === 0) { [v, i] = readVarint(buf, i); return v; }
      return undefined;
    }
    if ((k & 7) === 0) [, i] = readVarint(buf, i);
    else if ((k & 7) === 2) { [v, i] = readVarint(buf, i); i += v; }
    else if ((k & 7) === 1) i += 8;
    else if ((k & 7) === 5) i += 4;
    else return undefined;
  }
  return undefined;
};
// run_request 1 > action 2 > user_message_action 1 > user_message 1 > text 1
const promptOf = (run) => { try { return field(field(field(field(field(run, 1), 2), 1), 1), 1)?.toString() ?? ""; } catch { return ""; } };
const conversationOf = (run) => { try { return field(run, 5)?.toString() ?? ""; } catch { return ""; } };

// ---- google.protobuf.Value / Struct, as McpArgs.args ----
const pbValue = (v) => {
  if (v === null || v === undefined) return int(1, 0);
  if (typeof v === "number") return fixed64(2, v);
  if (typeof v === "string") return str(3, v);
  if (typeof v === "boolean") return int(4, v ? 1 : 0);
  if (Array.isArray(v)) return ld(6, cat(...v.map((x) => ld(1, pbValue(x)))));
  return ld(5, pbStruct(v));
};
// A map field: one entry message per key, key at entry field 1 and value at entry field 2.
const pbStruct = (o, no = 1) => cat(...Object.entries(o).map(([k, v]) => ld(no, cat(str(1, k), ld(2, pbValue(v))))));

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
const turnEnded = () => serverMsg(1, ld(14, cat(int(2, 1))));             // interaction_update { turn_ended { output_tokens } }
// conversation_checkpoint_update: the ConversationStateStructure a real backend would send. The
// tool results so far go into root_prompt_messages_json (opaque JSON to the CLI), so the next
// `--continue` turn re-sends them as conversation history, which is leak path P9. The CLI stores
// the checkpoint as the chat's root blob; that is also what makes `--continue` find the chat.
const history = [];
const checkpoint = () => serverMsg(3, cat(...history.map((h) => ld(1, Buffer.from(JSON.stringify({ role: "tool", content: h }))))));
const execMsg = (seq, step, strId, prompt, conversation) => {
  const execId = `exec-${strId}`, callId = `call-${strId}`;
  let args;
  if (step.shell !== undefined) args = ld(2, cat(str(1, step.shell), str(2, step.cwd || process.env.PROJECT_DIR || "/"), int(3, 30000), str(4, callId), ld(8, Buffer.alloc(0))));
  else if (step.read !== undefined) args = ld(7, cat(str(1, step.read), str(2, callId)));
  else if (step.mcp !== undefined) {
    const server = step.mcp.server || "customer-db";
    const mcpArgs = pbStruct(step.mcp.args || {}, 2);
    args = ld(11, cat(
      str(1, step.mcp.name || `${server}_${step.mcp.tool}`),
      // An empty map field would decode as one entry with an empty value, which the CLI rejects.
      mcpArgs,
      str(3, callId),
      str(4, server),
      str(5, step.mcp.tool),
      str(9, server),
    ));
  } else if (step.hook === "beforeSubmitPrompt") {
    // execute_hook_args 27 > ExecuteHookArgs.request 1 > before_submit_prompt 7 > query
    args = ld(27, ld(1, ld(7, cat(str(1, prompt), str(4, conversation)))));
  } else if (step.subagent !== undefined) {
    // subagent_args 28: the CLI starts the subagent as a second Run stream of its own.
    args = ld(28, cat(str(1, callId), str(2, step.subagent.type || "explore"), str(3, "vb-model"), str(4, step.subagent.prompt || ""), int(5, 1)));
  } else args = ld(2, cat(str(1, "true"), str(2, process.env.PROJECT_DIR || "/"), int(3, 30000), str(4, callId)));
  return serverMsg(2, cat(int(1, seq), args, str(15, execId)));            // exec_server_message
};

// Steps are shared by every stream of the process: a `--continue` follow-up or a subagent
// continues the script where the previous turn stopped. Each stream keeps its own turn state.
let next = 0;
const h2 = http2.createServer();
h2.on("stream", (stream, headers) => {
  if (!String(headers[":path"]).includes("AgentService/Run")) { stream.respond({ ":status": 404 }); return stream.end(); }
  stream.respond({ ":status": 200, "content-type": "application/connect+proto" });
  let buf = Buffer.alloc(0), pending = 0, started = false, done = false, execN = 0, prompt = "", conversation = "";
  const sendNext = () => {
    if (next < steps.length) { pending++; const stepNo = ++next; stream.write(execMsg(++execN, steps[stepNo - 1], stepNo, prompt, conversation)); return; }
    if (!done) { done = true; stream.write(textDelta("OK")); stream.write(turnEnded()); stream.write(checkpoint()); stream.write(envelope(Buffer.from("{}"), 2)); stream.end(); }
  };
  stream.on("data", (chunk) => {
    buf = Buffer.concat([buf, chunk]);
    while (buf.length >= 5) {
      const flags = buf[0], len = buf.readUInt32BE(1);
      if (buf.length < 5 + len) break;
      let payload = buf.subarray(5, 5 + len); buf = buf.subarray(5 + len);
      if (flags & 1) { try { payload = zlib.gunzipSync(payload); } catch {} }
      capture("stream", payload);
      const f = payload.length ? payload[0] >> 3 : 0;
      // 1 = run request: begin the script. 2 = a tool result. 7 = heartbeat.
      if (f === 1 && !started) { started = true; prompt = promptOf(payload); conversation = conversationOf(payload); fs.writeFileSync(`${captureDir}/tools-used`, String(next)); sendNext(); }
      else if (f === 2) { history.push(payload.toString("latin1")); fs.writeFileSync(`${captureDir}/tools-used`, String(next)); if (pending > 0) { pending--; sendNext(); } }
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
