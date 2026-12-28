// Installed by Veilbridge: forwards each event to `veilbridge hook shim` and applies its
// answer. Every check and decision happens in the Rust program, never here.
// One file serves both plugin APIs: OpenCode 1.x calls `server()`, 2.x calls `setup()`.
import { spawnSync } from "node:child_process";

const VEILBRIDGE = __VEILBRIDGE__;
const HOME = __HOME__;
const AGENT = "opencode";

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

function deny(answer) {
  if (answer && answer.decision === "deny") {
    const reason = answer.reason || "Veilbridge blocked this.";
    // OpenCode shows a thrown error only as "unexpected server error", so say why here too.
    console.error(reason);
    throw new Error(reason);
  }
}

export default {
  id: "veilbridge",

  // OpenCode 2.x
  async setup(ctx) {
    const cwd = process.cwd();
    await ctx.tool.hook("execute.before", (e) => {
      const a = ask("preTool", { cwd, session: e.sessionID, tool: e.tool, args: e.input || {} });
      deny(a);
      if (a.args && e.input) Object.assign(e.input, a.args);
    });
    await ctx.tool.hook("execute.after", (e) => {
      // A failed tool call has no result; scrub the error text instead of sending an empty value.
      if (e && e.status === "error") {
        if (e.error && typeof e.error.message === "string") {
          const a = ask("scrub", { cwd, session: e.sessionID, tool: e.tool, value: e.error.message });
          if (a.value !== undefined) e.error.message = a.value;
        }
        return;
      }
      // The result is an object OpenCode keeps using: scrub its text fields in place
      // instead of replacing the whole object with a string.
      const scrubField = (obj, key) => {
        if (obj && typeof obj[key] === "string" && obj[key]) {
          const a = ask("scrub", { cwd, session: e.sessionID, tool: e.tool, value: obj[key] });
          if (a.value !== undefined) obj[key] = a.value;
        }
      };
      const result = e.result;
      if (result && typeof result === "object") {
        for (const key of ["output", "content", "text", "stdout", "stderr"]) scrubField(result, key);
        if (Array.isArray(result.content)) {
          for (const part of result.content) if (part && typeof part.text === "string") scrubField(part, "text");
        }
      }
    });
    await ctx.session.hook("prompt", (e) => {
      const text = e.prompt && typeof e.prompt.text === "string" ? e.prompt.text : "";
      if (text) deny(ask("prompt", { cwd, session: e.sessionID, text }));
    });
    // Every kind of request the agent makes for itself: the main turn, the title, a summary.
    for (const name of ["context", "generate", "title", "compaction"]) {
      await ctx.session.hook(name, (e) => {
        const a = ask("context", { cwd, session: e.sessionID, messages: { system: e.system || [], messages: e.messages || [] } });
        if (a.messages && typeof a.messages === "object") {
          e.system = a.messages.system;
          e.messages = a.messages.messages;
        }
      });
    }
  },

  // OpenCode 1.x
  async server(ctx) {
    const cwd = process.cwd();
    return {
      "chat.message": async (input, output) => {
        for (const part of (output && output.parts) || []) {
          if (part && part.type === "text" && typeof part.text === "string") {
            deny(ask("prompt", { cwd, session: input && input.sessionID, text: part.text }));
          }
        }
      },
      "tool.execute.before": async (input, output) => {
        const a = ask("preTool", { cwd, session: input.sessionID, tool: input.tool, args: (output && output.args) || {} });
        deny(a);
        if (a.args && output && output.args) Object.assign(output.args, a.args);
      },
      "tool.execute.after": async (input, output) => {
        const a = ask("scrub", { cwd, session: input.sessionID, tool: input.tool, value: output });
        if (a.value !== undefined) Object.assign(output, a.value);
      },
      "experimental.chat.messages.transform": async (input, output) => {
        const messages = (output && output.messages) || [];
        const a = ask("context", { cwd, session: "context", messages });
        if (Array.isArray(a.messages)) messages.splice(0, messages.length, ...a.messages);
      },
    };
  },
};
