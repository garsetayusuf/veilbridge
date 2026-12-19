<div align="center">

# Veilbridge

**A local privacy boundary for AI coding agents.**
Swap secrets for placeholders before they reach the model.

[What it does](#what-it-does) · [Status](#status-what-is-tested-and-where) · [Install](#install) · [Agents](#the-agents) · [Dashboard](#the-dashboard) · [Commands](#commands) · [Configuration](#configuration) · [Evidence](#evidence) · [Limits](#what-it-does-not-do) · [Roadmap](#roadmap)

</div>

> [!WARNING]
> **Early development — `v0.4.0`. Do not rely on it with real secrets yet.**
> **Shown:** on the command-line versions of seven coding agents, on Linux, in Docker, a fixed set of planted fake secrets did not get through in any test scenario that ran ([evidence matrix](harness/README.md#evidence-matrix)), **with one exception: a secret typed or pasted into an interactive Cursor prompt gets through** (Cursor's hooks run only after its backend has the prompt). A prompt given on the command line through `veilbridge run` is checked first, and that path was clean.
> **Not shown:** other agents; the desktop apps; macOS and Windows runtime baselines; a live model choosing its own tools; secrets in places or forms the tests did not plant; and an agent sending a file to another host by a route the egress proxy or the shell-command check does not catch. `veilbridge run` wires a provider gateway for agents that can use one, starts an egress proxy (host allowlist and plain-HTTP body scanning), and on Linux seals the agent in a loopback-only network namespace whose gateway and egress-proxy ports are bridged through private Unix sockets (TCP, UDP, DNS, QUIC and ICMP have no route out); where user namespaces are restricted it falls back to Landlock TCP port pinning. Host Unix sockets remain reachable (a local daemon such as a container runtime socket is outside this boundary). Hooks deny a shell command that posts a credential file. Cursor's CLI cannot use the gateway or egress wiring at all.

---

## What it does

Coding agents read your files, run your commands and send what they find to a model provider. A `.env` file, a database URL or a customer record can end up in a prompt, a transcript or a vendor's logs.

Veilbridge runs a small daemon on your machine that knows your secrets, and puts hooks in each agent that ask the daemon before anything is sent on:

```mermaid
flowchart LR
    A["Coding agent<br/>(Claude Code, Codex, ...)"] -->|"prompt, file read,<br/>tool result"| H["Veilbridge hooks"]
    H <-->|"ask: is there a secret?"| D["Veilbridge daemon<br/>+ encrypted vault"]
    H -->|"placeholders only:<br/>&lt;S1&gt;, &lt;S2&gt;"| M["Model provider"]
    A -->|"model requests<br/>(where wired)"| G["Provider gateway"]
    G <-->|"sanitize every string"| D
    G -->|"placeholders only"| M
    A -.->|"other network traffic<br/>(where wired)"| E["Egress proxy<br/>allowlist + plain-HTTP scan"]
    E --> N["Other hosts"]
```

- A prompt, an `@`-mentioned file or a tool call that holds a secret is **stopped**.
- A tool result that holds a secret is **rewritten** so the model sees `<S1>` (or withheld, for agents that cannot rewrite one).
- The **gateway** sanitizes every string in a whole model request — pasted prompts, attachments and compacted history included — then forwards it upstream. `veilbridge run` starts one and points the agent at it (for agents it can wire).
- The **egress proxy** lets the agent reach allowlisted hosts directly and scans plain-HTTP request bodies for secrets. Hooks also deny a shell command that posts a credential file.
- The agent's **environment** is scrubbed by a launcher, and its own settings and Veilbridge's key are off limits to it.
- **Personal data** with a checksum or fixed shape (emails, cards, IBANs, phones, public IPs, Bitcoin addresses, national identity numbers from 30 regions) is replaced the same way.
- The **dashboard** is a loopback-only local console for secrets, policies, agents, sessions, activity and diagnostics.
- Everything **fails closed**: with the daemon down, the answer is no.
- Protection is **measured, not claimed**: planted fake secrets are run through each agent with and without Veilbridge, and the reports are in [`harness/baselines`](harness/baselines/).

## Status: what is tested, and where

**Current release: `v0.3.0` (2026-12-19).** `0.2.0` added enforcement of the `egress_allow` and `providers_allow` policy keys, egress proxy chaining, the machine-checkable release gate and the Cursor launcher suite; `0.2.1` added the dashboard UI fixes and agent names in Activity; `0.2.2` fixed managed hooks and hardened egress chaining, policy loading and the release gate; `0.3.0` enforces every policy key, pins TCP egress with Landlock on Linux, derives `n/a` for the unexpandable S02 cells so the gated sweep has zero waivers, and adds macOS/Windows CI; `0.4.0` seals launched Linux agents in a loopback-only network namespace bridged to the gateway and egress proxy, with Landlock port pinning as fallback. Linux is the supported runtime; macOS and Windows are compile/test-checked, not yet measured with the agents.

| | Tested | Not tested |
| --- | --- | --- |
| **Surface** | The **command-line** agents | The **desktop apps** (Cursor's app, Claude, VS Code with Copilot, OpenCode Desktop) |
| **Platform** | Linux (aarch64), in Docker; release binaries for x86_64 and aarch64 Linux | macOS and Windows. The code builds for Windows, but the daemon and hooks do not run there yet |
| **Model** | The agent talking to a local stand-in for the provider, with scripted tool calls | A live model choosing its own tools |
| **Policy** | Every key enforced from the user + managed layers (fail closed): `egress_allow`, `providers_allow`, `classes`, `mode`, `strict`, `restore_in_responses`; policy files shown in the dashboard | The agent-writable project `.veilbridge.toml` is never enforced (read model only); `human_only` refuses restoration rather than prompting |

The order is CLI first, then desktop, on purpose: a desktop app starts the same hooks but through its own settings, its own trust prompts and its own way of attaching files, and each of those has to be checked on its own. Until they are, treat the desktop apps as not covered, even where they read the same hook file as the CLI.

## Install

The installer downloads the release for your machine from GitHub Releases, verifies its SHA-256 checksum against the release's `SHASUMS256.txt`, and installs the `veilbridge` binary to `~/.local/bin` (override with `VEILBRIDGE_PREFIX`):

```bash
curl -fsSL https://raw.githubusercontent.com/garsetayusuf/veilbridge/main/install.sh | sh
```

**Pre-releases must be pinned.** GitHub's "latest" release skips pre-releases; `v0.4.0` is the current stable release, so the command above installs it. To install a pre-release or an older tag, name it with `VEILBRIDGE_VERSION`, for example `VEILBRIDGE_VERSION=v0.1.0`.

The installer runs on Linux x86_64 and aarch64 only and refuses other platforms by name; it needs `curl` and `sha256sum` or `shasum`. The dashboard is embedded in the release binary.

Then check the setup and start your first agent:

```bash
veilbridge doctor                      # checks home folder, daemon, boot service and every agent's hooks
veilbridge hooks install claude-code   # or codex, gemini-cli, copilot-cli, opencode, omp, cursor
veilbridge secret import .env          # tell the daemon which secrets you have
veilbridge run claude                  # starts Claude Code with its environment scrubbed
```

`veilbridge run` starts the daemon if needed, a provider gateway and an egress proxy for agents that can use them, and the local dashboard; it refuses to start the agent if its hooks are missing or switched off, and stops it if they change while it runs. For a setup the agent cannot undo, install the hooks system-wide as root: `sudo veilbridge hooks install claude-code --managed` (works for all seven agents; see [the CLI reference](crates/veilbridge/README.md)).

Add a secret by hand (the value comes from standard input, never the command line) or work from the command line:

```bash
printf %s "$OPENAI_API_KEY" | veilbridge secret add OPENAI_API_KEY
veilbridge sanitize notes.txt          # prints the text with secrets replaced by <S1>
veilbridge serve dashboard             # opens the dashboard on http://127.0.0.1:8666
```

Secrets cannot be restored from the command line; there is no `restore` command on purpose. Remove a registered secret with `veilbridge secret remove NAME` or from the dashboard.

## The agents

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

Counts are scenarios that ran. A scenario marked inconclusive (`?`), derived n/a (`n/a`) or not run (`–`) in the [evidence matrix](harness/README.md#evidence-matrix) is **not a pass**. S02 (`@`-mention) is derived n/a for Cursor CLI and Copilot CLI: neither expands `@`-file mentions client-side (the literal mention reaches the provider; interactive mode adds only a path tag, not content), and the harness reports that as `not_applicable` rather than clean. The gated sweep now has zero waivers. Cursor's MCP-result (S06), subagent (S07) and follow-up (S10) scenarios run: all three leak unprotected and are clean or denied with Veilbridge. In the older unprotected baselines, `@`-mention (S02) is inconclusive for Codex, Gemini CLI and OpenCode, and Codex's S06 does not run because the canary MCP server is registered only in protected runs (its protected S06 runs clean). Gemini CLI's S06 was unmeasured until 2026-12-19; with the canary MCP server in the user-scope settings file, headless Gemini declares the tool before its first request, unprotected S06 leaks, and protected S06 is clean. OpenCode 1.x's system-wide S02 was inconclusive until the shim was fixed on 2026-12-17; it now blocks. The full per-scenario table, with each cell's result, is the [evidence matrix](harness/README.md#evidence-matrix).

Leak counts were measured on the agent versions listed. Newer agent releases were checked for install, `doctor` and hooks only; any re-measurement is a report in [`harness/baselines`](harness/baselines/). Agent-specific behavior: Copilot CLI's hooks can rewrite the prompt the model sees but cannot block a prompt; Cursor's hooks can deny a tool call or file read beforehand but cannot rewrite a built-in tool's result; OpenCode 1.x's `--pure` flag strips every external plugin, managed included (`veilbridge run opencode` never passes it, and OpenCode 2.x has no such flag); oh-my-pi's managed install is a root-owned wrapper on `PATH` (running the real `omp` by full path skips it; `veilbridge run omp` is the way to be sure). How each agent is hooked is in [the crate README](crates/veilbridge/README.md#the-agents).

**Cursor.** Its CLI talks a private backend protocol, so the harness runs a small stand-in for that backend ([harness/cursor/stand-in.js](harness/cursor/stand-in.js)) that answers the start-up calls and the agent stream, asks the real CLI to run the scripted shell, read, MCP, hook and subagent calls, records what the CLI sends back, and answers `--continue` with the stored conversation checkpoint so the follow-up scenario runs. The real CLI runs its real hooks; only the model is absent. With Veilbridge's hooks, every tool path that ran was clean (S03 to S12, including the subagent read in S07). The one that is not, when Cursor is run outside the launcher, is a secret pasted into a prompt: the CLI sends the prompt to Cursor's backend in its first message. When the backend asks for it, the real CLI runs the `beforeSubmitPrompt` hook and Veilbridge answers `continue:false`, but the prompt is already in the run request, so the transmission is not stopped. Start it through `veilbridge run cursor`: the launcher reads the command-line prompt first and refuses to start if it holds a secret, so S01 is blocked, S03 to S12 are clean, and S02 is derived n/a (the CLI does not expand `@`-mentions client-side). A secret typed into a running interactive session remains an open known gap for Cursor: its private backend protocol cannot use the Veilbridge gateway or egress proxy, so nothing in the current path sanitizes it before Cursor's backend receives it.

## The dashboard

The dashboard is a local web console bound to `127.0.0.1` only. `veilbridge run` starts one per run (turn it off with `--no-dashboard`), or run it yourself:

```bash
veilbridge serve dashboard                 # default port 8666, opens a browser
veilbridge serve dashboard --port 8666 --no-open
```

- **Auth.** One local account protects the console. On first use you create it in the page (name, email, password of at least 8 characters). Starting it directly with `veilbridge serve dashboard` prints a one-time launch link (`http://127.0.0.1:<port>/#token=...`) that is exchanged once for an HttpOnly session cookie, plus a separate API bearer token on its own line for tooling (`veilbridge run` prints the launch link for its per-run dashboard). Sessions expire after 15 minutes idle or 8 hours absolute; cookie-authenticated writes require the per-session `X-VB-CSRF` header, and requests with a foreign `Host` are refused (DNS-rebinding guard). The Settings page changes the password with the current one and ends every session. `veilbridge dashboard reset-password` resets it from two lines on stdin (never the command line; an existing account is required), and existing sessions end when the dashboard restarts.
- **Pages.** Overview, Secrets (add, import, remove; values are never shown), Policies, Agents (hook layer, problems, install/repair/uninstall), Activity (recent refusals), Sessions (daemon sessions: project, first/last seen, request count; kept in memory, bounded, never persisted), Playground (local scan or sanitize), Audit (auth events and refusals), Status, Doctor, Settings.
- **Display-only restoration.** On Claude Code's `MessageDisplay` hook, reversible values (emails, UUIDs and the like) can be shown on your screen as their originals while the model still sees the stand-ins. This is **the user's policy**, stored in `~/.veilbridge/display-policy.toml` (owner-only; a missing, invalid or not-private file means `never`) and set with the Policies switch in the dashboard; a `restore_in_responses` set explicitly by `policy.toml` or a managed file wins over that file, and the dashboard then shows the value as controlled and refuses writes. It is off by default. A project file `.veilbridge.toml` cannot opt itself in, and secrets and redacted values are never restored.
- **Policy layers and enforcement.** The Policies page shows the merged policy for a project, from three layers (lowest to highest precedence): project `<project>/.veilbridge.toml`, user `<daemon home>/policy.toml`, and managed `/etc/veilbridge/policy.d/*.toml` (sorted, later files winning). The highest layer that defines a key wins; a key set by a managed file is shown as locked. **Every key is enforced from the user and managed layers only** — the project file is agent-writable and is never enforced as a control:
  - A non-empty `egress_allow` replaces the agent's default egress hosts (plus `--egress-allow` extras, loopback and a bring-your-own-key host); a non-empty `providers_allow` restricts the gateway to those provider routes (anthropic, openai, google).
  - `classes.<name>` overrides the value class during sanitization. Names are the vault entity types (`DATABASE_URL`, `pii_email`, `high_entropy`, ...) and `*` matches any run of characters (`*_PRIVATE_KEY`). A `redact` override wins even for a value tokenized earlier, and the broker and display path honor the effective class; values already tokenized keep their stored class otherwise.
  - `mode = "human_only"` refuses automatic restoration of aliases in the broker (`not_permitted`); commands that reference no alias still run. There is no interactive approval prompt yet.
  - `restore_in_responses` set explicitly by a policy layer controls screen restoration (see above).
  - `strict`: `off` leaves the launcher flags alone; `preferred` warns when hooks are user-level or sealing is unavailable; `required` demands managed hooks and a gateway-mediated, sealed run, refusing `--allow-unprotected`, `--no-landlock`, `--no-net-seal` and targets with no gateway (including Cursor).
  Any policy error makes the launcher (for every agent, Cursor included), gateway, egress proxy and daemon sanitization/restoration refuse to run (fail closed). A file that cannot be read or parsed is reported as an error and none of its keys are applied; an invalid value is reported and that key is not applied. A non-empty error list means the read model is untrusted and must be treated as failing closed (the dashboard shows the page as not to be trusted).

The dashboard's own build and API notes are in [web/README.md](web/README.md).

## Commands

Every command is `veilbridge <command> [--home DIR]`. `--home` (or `$VEILBRIDGE_HOME`, default `~/.veilbridge`) is where the daemon keeps its key, vault and socket. The full reference, with every option, is in [crates/veilbridge/README.md](crates/veilbridge/README.md).

| Command | What it is for |
| --- | --- |
| `serve daemon` | Runs the long-lived process that holds your secrets. Everything else talks to it over a private socket. Stop it with Ctrl-C. It also finds personal data |
| `serve dashboard [--port 8666] [--no-open]` | The loopback-only local web console and its API. Started per `veilbridge run` (disable with `--no-dashboard`) or run directly |
| `dashboard reset-password` | Resets the dashboard account's password from standard input (twice); existing sessions end when the dashboard restarts |
| `status` | Says whether the daemon is running and how many secrets and tokens it holds |
| `secret add NAME [--class use_only\|reversible\|redact]` | Adds a secret by hand. The value comes from standard input, never from the command line |
| `secret import FILE...` | Reads credential files (`.env`, `.npmrc`, `.pypirc`, AWS, Docker, Kubernetes, git, Terraform) and records the secrets in them |
| `secret list` | Lists the secrets and where each came from. Never shows a value |
| `secret remove NAME` | Removes a registered secret by name (its registry entry and vault token); an unknown name is an error |
| `discover [DIR]` | Lists credential files it finds, without reading them (`--include-home` also looks in your home folder) |
| `scan [FILE]` | Finds secrets in a file or standard input (`--json`, `--scope`, `--countries`). Exits 1 if it finds any, so it works in CI |
| `sanitize [FILE]` | Prints the text with every secret replaced by a placeholder (`--project`, `--session`) |
| `hooks install AGENT` | Installs the hooks into an agent's settings (`--managed`, as root, installs them system-wide so the agent cannot switch them off) |
| `hooks uninstall AGENT` | Removes exactly the hooks it installed |
| `hooks check AGENT` | Checks that an agent's hooks are installed, intact and not switched off. Exits 1 if not |
| `run AGENT [-- ARGS]` | Starts an agent with the secrets taken out of its environment, after checking its hooks, starts the per-run gateway, egress proxy and dashboard where the agent supports them, and keeps checking while it runs |
| `shell` | The same scrubbing for a shell, for agents Veilbridge has no hooks for |
| `mcp install AGENT` | Registers the MCP server with an agent (all seven; `claude-desktop` and `vscode` are written too but their apps are unmeasured); `mcp remove AGENT` undoes it |
| `skill install AGENT` | Tells an agent, in its own instructions file, to use that tool for files that may hold credentials. Optional: the hooks enforce, this only saves wasted turns (`skill remove` undoes it) |
| `doctor` | Checks the whole setup (home folder, daemon, boot service, every agent's hooks) and prints the command that fixes each problem |
| `service install\|uninstall\|status` | Starts the daemon at login or boot (systemd user service on Linux, launchd agent on macOS) |
| `serve mcp` | The MCP server: `read_file` returns a file with secrets replaced, `list_secrets` lists names without values, `exec` runs a command with placeholders restored. The agent starts it |
| `serve gateway [--port N] [--upstream-* URL]` | The provider gateway: sanitizes whole model requests (pasted text included), then forwards them upstream. `veilbridge run` starts one and points the agent at it; `--no-gateway` turns that off |
| `serve egress [--port N] [--allow HOST]...` | The egress proxy: only allowlisted hosts may be reached directly, plain-HTTP bodies are scanned. `veilbridge run` starts one per run (`--egress-allow HOST` extends the list; it chains to a plain `http://` proxy from `HTTPS_PROXY`/`HTTP_PROXY` when set) |
| `exec [--session S] [--env NAME=VALUE]... -- CMD...` | Broker exec: runs a command with placeholder arguments (`<S1>`, `$VB{<S1>}`) resolved to the real secret only inside that child process; output returns sanitized. Shell hooks rewrite placeholder-carrying commands into this form |
| `hook AGENT [EVENT]` | What an agent runs for each event. You never run it yourself |

`AGENT` is `claude-code`, `codex`, `gemini-cli`, `copilot-cli`, `opencode`, `omp` or `cursor` for the hook, MCP, instruction and check commands (`mcp install` also takes `claude-desktop` and `vscode`; `--managed` works for all seven). `run` also takes `claude`, `codex`, `gemini`, `copilot`, `opencode`, `omp`, `cursor` (or `cursor-agent`) and any other program, whose environment it scrubs. Exit codes: 0 success; 1 `scan` found secrets or `hooks check`/`doctor` found a problem; 2 any error, including `run` refusing to start because hooks are missing or a secret is in the agent's arguments; 3 `run` stopped the agent because its hooks changed. (The `hook` command itself is not in this table: it answers in each agent's own protocol, an allow, or a block by JSON decision or exit 2 depending on the agent.)

`run` also refuses an agent flag that would strip Veilbridge's plugin (`--pure` for OpenCode, `--no-extensions` for oh-my-pi), accepts `--allow-unprotected`, `--require-managed`, `--keep NAME`, `--remove`, `--dry-run`, `--keep-daemon`, `--no-dashboard`, `--no-landlock`, `--no-net-seal`, `--net-allow PORT`, `--require-seal` and `--check-secs N`; the full list is in the crate README.

## Configuration

`--home DIR` (or `$VEILBRIDGE_HOME`, default `~/.veilbridge`) sets where the daemon keeps its state; the folder is private to you (0700).

| Path | What it is |
| --- | --- |
| `~/.veilbridge/root.key` | Vault root key (0600). A file, not the OS keychain; Landlock seals it and the vault from an agent launched by `veilbridge run` on Linux |
| `~/.veilbridge/vault.db` | Encrypted vault: sealed originals, per-session aliases, revocations, key versions (SQLite WAL) |
| `~/.veilbridge/daemon.sock` | Private Unix socket for the CLI and hooks (peer-credential checked) |
| `~/.veilbridge/denials.log` | Every hook refusal: agent, event, reason by kind, never a value |
| `~/.veilbridge/display-policy.toml` | User-owned display policy (0600). `restore_in_responses = "display_only"` turns on display-only restoration unless a policy layer sets the key; set by the dashboard Policies switch. Invalid or not-private means `never` |
| `~/.veilbridge/policy.toml` | User policy layer (every key enforced; created private and sealed from a launched agent) |
| `<project>/.veilbridge.toml` | Project policy layer (shown in the dashboard, never enforced as a control; agent-writable, and it cannot opt into display-only restoration) |
| `/etc/veilbridge/policy.d/*.toml` | Managed policy layer (every key enforced; root-owned, sorted, later files win, keys locked) |
| `~/.veilbridge/dashboard-account.json` | Dashboard account (Argon2 password hash, mode 0600) |

Environment: `VEILBRIDGE_HOME` (daemon home), `VEILBRIDGE_SESSION` (set by `veilbridge run` for broker `exec`), and for the installer `VEILBRIDGE_VERSION` (tag to install; default latest), `VEILBRIDGE_PREFIX` (install folder, default `~/.local/bin`) and `VEILBRIDGE_BASE_URL` (mirror/test URL).

Policy keys: `mode` (`policy` or `human_only`), `strict` (`off`, `preferred`, `required`), `restore_in_responses` (`never` or `display_only`), `providers_allow`, `egress_allow` and `classes.<name>` (`use_only`, `reversible`, `redact`). All keys are enforced from the user + managed layers only; see [The dashboard](#the-dashboard).

## Personal data

Secrets are the main job. The daemon also finds personal data that has a checksum or a fixed shape: emails, payment cards, IBANs, phone numbers, public IP addresses, Bitcoin addresses and national identity numbers from 30 regions (US, UK, Canada, India, Brazil, Spain, France, Italy, Netherlands, Sweden, Norway, Finland, Germany, Poland, Turkey, China, Japan, South Korea, Singapore, Australia, Chile, Mexico, South Africa, Indonesia, Switzerland, Belgium, Portugal, Thailand, Taiwan, Israel), each against the standard it follows (ISO/IEC 7812, ISO 13616, ITU-T E.164, ISO 7064, and each country's own check). Tested on 40,000 generated samples, one set of independent generators per kind: all found, and a copy with one digit changed was rejected in every case the check can catch. On 560,000 lines of Rust source it raised 0.7 hits per 10,000 lines. **Names, postal addresses, free-text details and passport numbers are not covered** (they need entity recognition, which is not built), and a bare run of digits counts only when a word such as "tax id" or "card" is just before it. Details: [crates/vb-detect/README.md](crates/vb-detect/README.md#personal-data).

## Evidence

The M0 canary harness plants eight fake secrets in eight places and runs each agent through scripted scenarios against a local capture endpoint instead of the real provider. Reports hold canary IDs, offsets and counts only, never captured bytes. `--protect` runs the same scenarios with a Veilbridge daemon and hooks in place; `--gateway` and `--launch` cover the gateway and launcher paths. See [the harness README](harness/README.md).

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

Two of the "clean" results rest on narrow rules: a key split over adjacent string literals is joined and recognized, and a shell command that sends a credential file with `curl` or similar is denied. Neither is general network control. Reports, with their limits, are in [`harness/baselines`](harness/baselines/).

## What it does not do

- **Network sealing is a Linux network namespace, with documented edges.** `veilbridge run` starts an egress proxy: agent traffic to non-allowlisted hosts is denied, and plain-HTTP request bodies are scanned for secrets (measured through the launcher on 2026-12-16: shell egress scenarios blocked or clean). On Linux the seal helper enters a user + network namespace whose only interface is loopback; the gateway and egress-proxy ports are bridged from loopback to host Unix sockets by a tiny relay, so TCP, UDP, DNS, QUIC and ICMP from the agent's process tree have no route out (`--net-allow PORT` adds a host-loopback forwarder; `--no-net-seal` opts out). Verified on the 6.8 test box: inside the sealed run loopback is the only interface, the proxy port is reachable, a direct TCP connect and a UDP send fail, `--net-allow` reaches the host loopback service, and the Claude Code launcher suite (hooks, gateway, egress) is 12/12 clean or blocked. When user namespaces are restricted (some containers) it falls back to Landlock ABI 4+ TCP port pinning, which is port-scoped, not address-scoped, and does not cover UDP/DNS; `--require-seal`/`strict = required` refuse when neither works. Host Unix sockets remain reachable from inside the namespace: a local daemon such as a container runtime socket can reach the network on the agent's behalf. Cursor gets no gateway/egress wiring and therefore no namespace. Hooks also deny a shell command that visibly sends a credential file (`curl --data "$(cat .env)"`), but that rule does not catch an upload hidden in a script file or another interpreter. The egress proxy connects to allowlisted hosts directly, or chains through a plain `http://` proxy from `HTTPS_PROXY`/`HTTP_PROXY` when one is set (loopback and `NO_PROXY` targets stay direct; SOCKS and proxy authentication are not supported).
- **Policy enforcement limits.** All six policy keys are enforced from the user and managed layers only (fail closed; the project file cannot widen or weaken them). A value already tokenized keeps its stored class except that a later `redact` override still applies; `mode = "human_only"` refuses restoration rather than asking a human; `strict = "required"` refuses targets without a gateway (including Cursor). Invalid, unknown or unreadable policy files are shown as errors and make the launcher (every agent), gateway, egress proxy and daemon sanitization refuse to run.
- **A secret pasted into a Cursor prompt gets through when Cursor is run without the launcher.** Cursor's CLI sends the prompt to its backend before any hook can stop it: when the backend asks for `beforeSubmitPrompt`, the real CLI runs the hook and Veilbridge answers `continue:false`, but the prompt is already in the run request. Its private backend protocol cannot use the gateway or egress proxy. `veilbridge run cursor` refuses a command-line prompt containing a secret before launch and blocks S01; a prompt typed into a running session remains an open known gap. The other Cursor tool paths that ran (S03 to S12) were clean; S02 is derived n/a (Cursor does not expand `@`-mentions client-side).
- **Desktop apps, macOS and Windows runtime are untested** (see Status). The workspace compiles on macOS and Windows in CI and the core crates' tests pass there, but the daemon, hooks and agents have not been measured on those platforms, and Windows sealing/filtering is not built.
- **User-level hooks can be switched off by the agent** on Claude Code, Codex and Gemini CLI, and probably elsewhere; a system-wide install prevents it where the agent has a system layer and root owns the folders. S02 (`@`-mention) is derived n/a for Cursor CLI and Copilot CLI because those CLIs never expand `@`-file mentions client-side (a file they do mention is read through the tool paths covered by S03/S04/S05/S10). OpenCode 1.x run with its `--pure` flag leaks: the flag strips every external plugin, managed included (`veilbridge run opencode` never passes it).
- **Only registered or recognizable secrets.** A secret the daemon has never seen and that looks like nothing in particular may pass. Personal data covers emails, cards, IBANs, phones, public IPs, Bitcoin addresses and 30 regions' identity numbers; names, addresses, free text and passport numbers need entity recognition, which is not built.
- **Display-only restoration is narrow.** It applies only to Claude Code's `MessageDisplay` hook, only to reversible values, and only under the user's `~/.veilbridge/display-policy.toml`; secrets and redactions are never restored.
- **Agent transcripts on disk** may still hold what the agent saw before a hook rewrote it.
- **The root key is a file** in the home folder, not in the OS keychain. Any process running as you can use the daemon.
- **The dashboard is a single-account local console.** It binds to loopback only and keeps sessions in memory; it is not a multi-user or remote service.

## How it is built

| Piece | What it does |
| --- | --- |
| [`veilbridge`](crates/veilbridge/README.md) | The command above: daemon client, CLI, hooks for each agent, launcher, gateway, egress proxy, embedded dashboard, MCP server |
| [`vb-core`](crates/vb-core/README.md), [`vb-ipc`](crates/vb-ipc/README.md) | The daemon's brain (sanitize, display, broker, policy store, sessions) and the private socket protocol it speaks |
| [`vb-detect`](crates/vb-detect/README.md) | Finds secrets in text: values you hold in every encoding (base64, hex, URL, JSON, truncated, split across lines), provider key formats, private-key blocks, high-entropy values next to a name like `token`, and personal data |
| [`vb-vault`](crates/vb-vault/README.md) | Encrypted token store with per-session placeholders, revocation and key rotation |
| [`vb-registry`](crates/vb-registry/README.md) | Finds the secrets a machine already holds and decides which values are really secrets |
| [`vb-harness`](harness/README.md), `vb-canary` | Runs real agents against planted fake secrets and reports what reached the model |
| [`web`](web/README.md) | The dashboard console (Vite + React + TypeScript), built into `web/dist` and embedded in the binary |

Speed, in a release build on one Linux container: the detection engine scans 100 KB in 0.43 ms at p99 and finds every known secret in every encoding it checks; a hook process costs about 6.6 ms at p50 and 21.6 ms at p99; the daemon sanitizes a 7 KB text in 87 µs at p50.

## Roadmap

| Milestone | Scope | State |
| --- | --- | --- |
| M0: Measure | Canary harness and a baseline for each agent | Linux CLI baselines done; macOS, Windows and desktop apps not run |
| M1: Core | Detection, vault, secret discovery, daemon and CLI | Built, early: no OS keychain, no Windows support |
| M2: Guard | Hooks and MCP tools on each agent | Built, early, and measured for seven agents (OpenCode 1.x and 2.x counted once); one known hole: a secret pasted into a Cursor prompt |
| M3: Launch | `run`, `shell`, `hooks check`, system-wide installs | Built, early; measured on Linux only; macOS and Windows untested |
| M4: Gateway + broker | Local provider gateway sanitizing whole model requests; execution broker restoring placeholders only inside commands; egress proxy; look-alike stand-ins for reversible values; display-only restoration; policy store, dashboard console and session tracking | Built and measured (gateway-only clean on model-bound paths for six agents; launcher + gateway + egress clean on Claude Code); broker built (`veilbridge exec`, MCP `exec`, hook rewriting for Claude Code, oh-my-pi and OpenCode 1.x/2.x); every policy key enforced from the user + managed layers |
| M5: Seal (CLI) | OS-level network pinning / egress sealing, DNS handling and allowlist tightening beyond the proxy | Built on Linux: loopback-only user + network namespace with a Unix-socket bridge for the gateway and egress-proxy ports (TCP, UDP, DNS, QUIC, ICMP have no route out), `--net-allow` host-loopback forwarder, Landlock port-pinning fallback where user namespaces are restricted, and Landlock file sealing. Limits: host Unix sockets stay reachable (container-runtime sockets are outside the boundary); Cursor is unsealed; macOS/Windows sealing not built |
| M6: Seal (desktop and Windows) | Desktop surface adapters, macOS profile and Windows filtering | Not built; macOS and Windows compile/tests pass in CI, runtime agents not measured |
| M7: Release and expand | Installer `install.sh` and release workflow (Linux x86_64/aarch64, SHA-256 checksums); remaining agents; entity recognition (NER) | In progress: pre-releases `v0.1.0-alpha.1`, `v0.1.0-alpha.2`, `v0.1.0-beta.1`, stable `v0.1.0`, `v0.2.0`, `v0.2.1`, `v0.2.2`, `v0.3.0` and `v0.4.0` (2026-12-19); NER not built; final target `2.0.0` |

**Version ladder:** `0.4.0` now → further minor releases → final target `2.0.0`. Pre-releases are published as GitHub pre-releases and must be pinned with `VEILBRIDGE_VERSION` when installing.

**Release gate for 2.0.0.** Every agent must pass before the final release: for each of the seven agents in the gate manifest (`harness/gate.toml`; OpenCode 2.x is the gated line, 1.x shares the same plugin and is in the baselines) at a pinned version, every harness scenario must have a reproducible result of **Clean** or **Blocked**, or a harness-derived **n/a** where the scenario tests a client-side path the agent does not implement, with zero leaked cells. An untested (`–`) or inconclusive (`?`) cell is not a pass and blocks the release until it runs or until a documented platform limit comes with a verified compensating control and a waiver whose `status` matches the cell; a waiver never covers a leak, which always fails the gate. **The gated 2026-12-19 sweep passes with zero waivers:** all seven agents are clean or blocked, with S02 derived n/a for Cursor CLI and Copilot CLI. Remaining items before 2.0: the Unix-socket host-daemon edge of the Linux namespace (or an explicit acceptance of it), M6 (macOS/Windows runtime measurements and desktop/Windows sealing) and NER. Cursor's gate report must be measured through the launcher (`veilbridge run cursor`), where the pasted-prompt scenario is blocked; the gate rejects a Cursor report without the launcher, and hooks alone without it still leak that scenario, so the launcher is the supported path.

## Development and testing

Everything builds and tests in Docker, so nothing needs a local Rust toolchain; [CONTRIBUTING.md](CONTRIBUTING.md) has the scoped test and clippy commands. To try the daemon and CLI from source, build in a container, start the daemon, add a secret, and sanitize some text:

```bash
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c '
cargo build --release -q -p veilbridge
export PATH=/target/release:$PATH VEILBRIDGE_HOME=/tmp/vb
veilbridge serve daemon 2>/dev/null &
sleep 1
printf %s "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP" | veilbridge secret add OPENAI_API_KEY
printf "export OPENAI_API_KEY=sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP\n" | veilbridge sanitize
'
```

It prints `added OPENAI_API_KEY` and then `export OPENAI_API_KEY=<S1>`: the model would only ever see `<S1>`. The daemon and the commands must run in the same container, because they talk over a socket in the daemon's home folder.

Run the workspace test suite:

```bash
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c 'apt-get update -qq && apt-get install -y -qq git curl && cargo test --workspace'
```

Build and test the web dashboard separately as described in [web/README.md](web/README.md) (`web/dist` is embedded by `crates/veilbridge/build.rs`).

Measure an agent (this starts a real agent with its permission prompts bypassed, so use a container). Add `--protect /usr/local/bin/veilbridge` to measure it with Veilbridge in place:

```bash
docker build -f harness/Dockerfile -t vb-harness .
docker run --rm -e ANTHROPIC_API_KEY=sk-ant-dummy-not-a-real-key -v "$PWD/out:/out" vb-harness run --agent claude-code --out /out
```

The harness plants fake secrets in a scratch project, points the agent at a local capture endpoint instead of the real provider, and writes a report of every canary that got out. The default mode needs no real API key. See [the harness README](harness/README.md).

**Use the libraries from Rust** (not on crates.io; depend on them by path or from git). The detection engine:

```rust
use vb_detect::{Engine, KnownSecrets};

let mut known = KnownSecrets::new();
known.add("OPENAI_API_KEY", ".env", "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP")?;
let engine = Engine::new(known);

for d in engine.scan(b"curl -H 'Authorization: Bearer sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP' ...") {
    println!("bytes {}..{}: {:?} (confidence {:.2})", d.start, d.end, d.kind, d.confidence);
}
```

The vault, to tokenize a value and restore it later:

```rust
use vb_vault::{Keys, ValueClass, Vault};

// A real caller keeps the root key somewhere safe and passes the same one every run.
let vault = Vault::open_in_memory(Keys::generate())?;

let token = vault.tokenize("my-project", "repo", "database_url",
                           "postgres://app:s3cret@db.internal/prod", ValueClass::UseOnly)?;
let alias = vault.alias("session-1", &token)?;                  // "<S1>": what the model sees
let original = vault.resolve_alias("session-1", "my-project", &alias)?;
assert_eq!(original.value(), "postgres://app:s3cret@db.internal/prod");
// Another session, another project, or a revoked token: the same call fails.
```

## License

Veilbridge is released under the Apache License 2.0 (see `LICENSE`). Contributions are accepted under the same license.
