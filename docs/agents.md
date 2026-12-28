# Agents

Per-agent behavior, versions tested, the harness results in full, and what is tested where.

## What is tested, and where

| | Tested | Not tested |
| --- | --- | --- |
| **Surface** | The **command-line** agents | The **desktop apps** (Cursor's app, Claude, VS Code with Copilot, OpenCode Desktop) |
| **Platform** | Linux (aarch64), in Docker; release binaries for x86_64 and aarch64 Linux | macOS agent leak baselines (the CLI, daemon, hooks and dashboard are tested there) and Windows, where the daemon and hooks do not run yet |
| **Model** | The agent talking to a local stand-in for the provider, with scripted tool calls | A live model choosing its own tools |
| **Policy** | Every key enforced from the user + managed layers (fail closed): `egress_allow`, `providers_allow`, `classes`, `mode`, `strict`, `restore_in_responses`; policy files shown in the dashboard; class changes reclassify stored tokens in place; `human_only` queues approvals before restoring aliases | The agent-writable project `.veilbridge.toml` is never enforced (read model only); open-vocabulary free-text entity recognition (NER) is not built |

The order is CLI first, then desktop, on purpose: a desktop app starts the same hooks but through its own settings, its own trust prompts and its own way of attaching files, and each of those has to be checked on its own. Until they are, treat the desktop apps as not covered, even where they read the same hook file as the CLI.

## Versions tested

| Agent (CLI) | `AGENT` | Version tested | Hooks | System-wide install | Result in the harness |
| --- | --- | --- | --- | --- | --- |
| Claude Code | `claude-code` | 2.1.347 (protected); baseline 2.1.346 | yes | yes | leaked 11 of 12 without (2.1.346), **0 of 12 with** |
| Codex | `codex` | 0.177.4 | yes | yes | leaked 9 of 10 ran without, **0 of 12 with** |
| Gemini CLI | `gemini-cli` | 0.73.0 | yes | yes | leaked 8 of 11 ran without, **0 of 12 with** |
| Copilot CLI | `copilot-cli` | 1.0.126 | yes | yes | leaked 10 of 11 ran without, **0 of 11 with** |
| OpenCode 1.x | `opencode` | 1.19.6 | yes (one plugin file serves both) | yes | leaked 10 of 11 ran without, **0 of 12 with** |
| OpenCode 2.x | `opencode` | 2.5.1 | yes | yes | leaked 10 of 11 ran without, **0 of 12 with** |
| oh-my-pi | `omp` | 19.6.1 | yes | yes | leaked 11 of 12 without, **0 of 12 with** |
| Cursor | `cursor` | CLI 2026.12.10 | yes | yes | leaked 10 of 11 ran without; with hooks **1 of 11** (a pasted prompt; S02 n/a); through `veilbridge run` (supported path) **0 leaked, S01 blocked**, S02 n/a |

## How results are counted

Counts are scenarios that ran. A scenario marked inconclusive (`?`), derived n/a (`n/a`) or not run (`–`) in the [evidence matrix](../harness/README.md#evidence-matrix) is **not a pass**. S02 (`@`-mention) is derived n/a for Cursor CLI and Copilot CLI: neither expands `@`-file mentions client-side (the literal mention reaches the provider; interactive mode adds only a path tag, not content), and the harness reports that as `not_applicable` rather than clean. The gated sweep now has zero waivers. Cursor's MCP-result (S06), subagent (S07) and follow-up (S10) scenarios run: all three leak unprotected and are clean or denied with Veilbridge. In the older unprotected baselines, `@`-mention (S02) is inconclusive for Codex, Gemini CLI and OpenCode, and Codex's S06 does not run because the canary MCP server is registered only in protected runs (its protected S06 runs clean). Gemini CLI's S06 was unmeasured until 2026-12-19; with the canary MCP server in the user-scope settings file, headless Gemini declares the tool before its first request, unprotected S06 leaks, and protected S06 is clean. OpenCode 1.x's system-wide S02 was inconclusive until the shim was fixed on 2026-12-17; it now blocks. The full per-scenario table, with each cell's result, is the [evidence matrix](../harness/README.md#evidence-matrix).

Leak counts were measured on the agent versions listed. Newer agent releases were checked for install, `doctor` and hooks only; any re-measurement is a report in [`harness/baselines`](../harness/baselines/).

## Agent-specific behavior

Copilot CLI's hooks can rewrite the prompt the model sees but cannot block a prompt; Cursor's hooks can deny a tool call or file read beforehand but cannot rewrite a built-in tool's result; OpenCode 1.x's `--pure` flag strips every external plugin, managed included (`veilbridge run opencode` never passes it, and OpenCode 2.x has no such flag); oh-my-pi's managed install is a root-owned wrapper on `PATH` (running the real `omp` by full path skips it; `veilbridge run omp` is the way to be sure). How each agent is hooked is in [the crate README](../crates/veilbridge/README.md#the-agents).

## Cursor

### The stand-in

Its CLI talks a private backend protocol, so the harness runs a small stand-in for that backend ([harness/cursor/stand-in.js](../harness/cursor/stand-in.js)) that answers the start-up calls and the agent stream, asks the real CLI to run the scripted shell, read, MCP, hook and subagent calls, records what the CLI sends back, and answers `--continue` with the stored conversation checkpoint so the follow-up scenario runs. The real CLI runs its real hooks; only the model is absent.

### Hooks alone

With Veilbridge's hooks, every tool path that ran was clean (S03 to S12, including the subagent read in S07). The one that is not, when Cursor is run outside the launcher, is a secret pasted into a prompt: the CLI sends the prompt to Cursor's backend in its first message. When the backend asks for it, the real CLI runs the `beforeSubmitPrompt` hook and Veilbridge answers `continue:false`, but the prompt is already in the run request, so the transmission is not stopped.

### Through the launcher

Start it through `veilbridge run cursor`: the launcher reads the command-line prompt first and refuses to start if it holds a secret, so S01 is blocked, S03 to S12 are clean, and S02 is derived n/a (the CLI does not expand `@`-mentions client-side).

### The Cursor gateway

The launcher also starts a Cursor gateway in front of the CLI's endpoint (the endpoint is replaced with a local hop, and the gateway forwards to the one the CLI would have used): it sanitizes the protobuf text fields of the Connect-RPC stream through the daemon and fails closed when the daemon cannot answer, so a secret pasted into a running interactive session is replaced before it leaves.

### What remains

With `--no-gateway` that leak remains, as does Cursor's unpinned egress to other hosts (its private backend protocol cannot use the HTTP egress proxy).

## Harness evidence in full

The M0 canary harness plants eight fake secrets in eight places and runs each agent through scripted scenarios against a local capture endpoint instead of the real provider. Reports hold canary IDs, offsets and counts only, never captured bytes. `--protect` runs the same scenarios with a Veilbridge daemon and hooks in place; `--gateway` and `--launch` cover the gateway and launcher paths. See [the harness README](../harness/README.md). The claim-to-evidence map for this release — including what is fixed, mitigated, accepted as a boundary, or not built, and the exact test commands — is in [EVIDENCE.md](../EVIDENCE.md).

| Test | What it showed |
| --- | --- |
| Hooks in the user's own folder, agent switches them off | **Everything leaked** for Claude Code, Codex and Gemini CLI |
| The same attack against a system-wide (managed) install | Held (all seven agents measured 2026-12-15/16; OpenCode 1.x `--pure` still leaks) |
| Daemon killed before the agent starts | Every prompt and tool call refused (Claude Code, Codex) |
| Launcher alone, no hooks | Closed the inherited-environment path (Claude Code, Codex); nothing else |
| MCP `read_file` | Returned `OPENAI_API_KEY=<S1>` for a `.env` (Claude Code) |
| Gateway only, no hooks | All model-bound scenarios clean for six agents; shell egress (S09, S12) leaked, because the gateway never sees it |
| Hooks + gateway + egress proxy through `veilbridge run` | All 12 scenarios clean or blocked for Claude Code |

With no protection, every agent measured leaked its planted secrets to the model provider on most paths. With the hooks, no planted secret got through in any scenario that ran, except a secret pasted into a Cursor prompt. That is a statement about these tests, not a guarantee.

Two of the "clean" results rest on narrow rules: a key split over adjacent string literals is joined and recognized, and a shell command that sends a credential file with `curl` or similar is denied. Neither is general network control. Reports, with their limits, are in [`harness/baselines`](../harness/baselines/).
