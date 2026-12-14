// Installed by Veilbridge: asks `veilbridge hook shim` to check what oh-my-pi reads, runs and
// sends. Anything unexpected (no answer, a crash, unreadable output) blocks the action.
import { spawnSync } from "node:child_process";

const VEILBRIDGE = __VEILBRIDGE__;
const HOME = __HOME__;
const MIN_CHECKED = 12;

function ask(event, payload) {
  const r = spawnSync(VEILBRIDGE, ["--home", HOME, "hook", "shim", event], {
    input: JSON.stringify(payload),
    encoding: "utf8",
    timeout: 9000,
    maxBuffer: 512 * 1024 * 1024,
  });
  if (r.error || r.status !== 0) {
    throw new Error("Veilbridge could not check this (" + (r.error ? r.error.message : "exit " + r.status) + "), so it was blocked.");
  }
  try {
    return JSON.parse(r.stdout || "{}");
  } catch {
    throw new Error("Veilbridge gave an unreadable answer, so it was blocked.");
  }
}

// Sanitize every long string inside `value`, returning [sanitized copy, whether anything changed].
function scrub(value, cwd, session, tool) {
  if (typeof value === "string") {
    if (value.length < MIN_CHECKED) return [value, false];
    const a = ask("postTool", { cwd, session, tool, output: value });
    return typeof a.output === "string" ? [a.output, true] : [value, false];
  }
  if (Array.isArray(value)) {
    let changed = false;
    const out = value.map((v) => {
      const [n, c] = scrub(v, cwd, session, tool);
      changed = changed || c;
      return n;
    });
    return [out, changed];
  }
  if (value && typeof value === "object") {
    let changed = false;
    const out = {};
    for (const k of Object.keys(value)) {
      const [n, c] = scrub(value[k], cwd, session, tool);
      changed = changed || c;
      out[k] = n;
    }
    return [out, changed];
  }
  return [value, false];
}

export default function veilbridge(pi) {
  const cwd = process.cwd();
  // Before a tool runs: refuse a call that carries a secret or touches Veilbridge's own files.
  pi.on("tool_call", async (event) => {
    const a = ask("preTool", { cwd, session: "omp", tool: event.toolName, args: event.input || {} });
    if (a.decision === "deny") return { block: true, reason: a.reason };
  });
  // After a tool ran: what the model reads is the result's content, so that is rewritten.
  pi.on("tool_result", async (event) => {
    const [content, changed] = scrub(event.content, cwd, "omp", event.toolName);
    if (changed) return { content };
  });
  // Before each model request: the whole conversation, and then the request payload itself,
  // which also covers the requests the agent makes on its own behalf.
  pi.on("context", async (event) => {
    const a = ask("context", { cwd, session: "omp", messages: event.messages || [] });
    if (a.decision === "deny") throw new Error(a.reason);
    if (Array.isArray(a.messages)) return { messages: a.messages };
  });
  pi.on("before_provider_request", async (event) => {
    const a = ask("context", { cwd, session: "omp", messages: [event.payload] });
    if (a.decision === "deny") throw new Error(a.reason);
    if (Array.isArray(a.messages) && a.messages.length === 1) return a.messages[0];
  });
}
