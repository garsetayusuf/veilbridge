// Installed by Veilbridge: forwards each event to `veilbridge hook shim` and applies its
// answer. Every check and decision happens in the Rust program, never here.
import { spawnSync } from "node:child_process";

const VEILBRIDGE = __VEILBRIDGE__;
const HOME = __HOME__;
const AGENT = "omp";

function ask(event, payload) {
  const r = spawnSync(VEILBRIDGE, ["--home", HOME, "hook", "shim", event], {
    input: JSON.stringify({ ...payload, agent: AGENT }),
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

export default function veilbridge(pi) {
  const cwd = process.cwd();
  pi.on("tool_call", async (event) => {
    const a = ask("preTool", { cwd, session: "omp", tool: event.toolName, args: event.input || {} });
    if (a.decision === "deny") return { block: true, reason: a.reason };
    if (a.args && event.input) Object.assign(event.input, a.args);
  });
  pi.on("tool_result", async (event) => {
    const a = ask("scrub", { cwd, session: "omp", tool: event.toolName, value: event.content });
    if (a.value !== undefined) return { content: a.value };
  });
  pi.on("context", async (event) => {
    const a = ask("context", { cwd, session: "omp", messages: event.messages || [] });
    if (Array.isArray(a.messages)) return { messages: a.messages };
  });
  pi.on("before_provider_request", async (event) => {
    const a = ask("context", { cwd, session: "omp", messages: [event.payload] });
    if (Array.isArray(a.messages) && a.messages.length === 1) return a.messages[0];
  });
}
