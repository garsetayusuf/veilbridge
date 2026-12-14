// Installed by Veilbridge: asks `veilbridge hook shim` to check what OpenCode reads, runs
// and sends. Anything unexpected (no answer, a crash, unreadable output) blocks the action.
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
    console.error("Veilbridge could not check this, so it was blocked.");
    throw new Error("Veilbridge could not check this (" + (r.error ? r.error.message : "exit " + r.status) + "), so it was blocked.");
  }
  try {
    return JSON.parse(r.stdout || "{}");
  } catch {
    throw new Error("Veilbridge gave an unreadable answer, so it was blocked.");
  }
}

function deny(answer) {
  if (answer && answer.decision === "deny") {
    const reason = answer.reason || "Veilbridge blocked this.";
    // OpenCode shows a thrown error only as "unexpected server error", so say why here too.
    console.error(reason);
    throw new Error(reason);
  }
}

// Replace every long string inside `node` with its sanitized form, in place.
function scrub(node, cwd, session, tool) {
  if (node === null || typeof node !== "object") return;
  for (const key of Object.keys(node)) {
    const v = node[key];
    if (typeof v === "string") {
      if (v.length >= MIN_CHECKED) {
        const a = ask("postTool", { cwd, session, tool, output: v });
        if (typeof a.output === "string") node[key] = a.output;
      }
    } else {
      scrub(v, cwd, session, tool);
    }
  }
}

export default async (ctx) => {
  const cwd = (ctx && ctx.directory) || process.cwd();
  return {
    "chat.message": async (input, output) => {
      for (const part of (output && output.parts) || []) {
        if (part && part.type === "text" && typeof part.text === "string") {
          deny(ask("prompt", { cwd, session: input && input.sessionID, text: part.text }));
        }
      }
    },
    "tool.execute.before": async (input, output) => {
      deny(ask("preTool", { cwd, session: input.sessionID, tool: input.tool, args: (output && output.args) || {} }));
    },
    "tool.execute.after": async (input, output) => {
      scrub(output, cwd, input.sessionID, input.tool);
    },
    "experimental.chat.messages.transform": async (input, output) => {
      const messages = (output && output.messages) || [];
      const a = ask("context", { cwd, session: "context", messages });
      deny(a);
      if (Array.isArray(a.messages)) messages.splice(0, messages.length, ...a.messages);
    },
  };
};
