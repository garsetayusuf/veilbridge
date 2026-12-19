# veilbridge

The daemon and its command line. `veilbridge serve daemon` runs the long-lived process that holds your secrets; every other command is a client that talks to it over a private local socket.

> Early release (`v0.4.0`). With hooks installed it keeps registered secrets out of prompts and tool output for seven coding agents, and a launcher keeps them out of the agent's environment. The numbers below were measured in Docker with scripted tool calls. A provider gateway sanitizes whole model requests, and `veilbridge run` also starts an egress proxy: an allowlist of hosts plus plain-HTTP body scanning apply, and hooks deny a shell command that visibly posts a credential file. On Linux the sealed agent runs in a loopback-only network namespace whose gateway and egress-proxy ports are bridged through private Unix sockets (so TCP, UDP, DNS, QUIC and ICMP have no route out); where user namespaces are restricted it falls back to Landlock TCP port pinning. Host Unix sockets remain reachable. Cursor cannot use the gateway or egress wiring at all (private backend protocol). See Limits.

## Commands

| Command | What it does |
| --- | --- |
| `veilbridge serve daemon` | Run the daemon in the foreground. Stop it with Ctrl-C or SIGTERM. It also finds personal data (see below) |
| `veilbridge serve dashboard [--port N] [--no-open]` | Run the local web console and its API, bound to `127.0.0.1` only (default port 8666). Prints a one-time launch URL and a separate API bearer token; `--no-open` skips the browser. `veilbridge run` starts one per run unless `--no-dashboard` is given |
| `veilbridge dashboard reset-password` | Reset the dashboard account's password. The new password is read twice from standard input, never from the command line; an existing account is required, and sessions end when the dashboard restarts |
| `veilbridge status` | Is the daemon running, and how many secrets it holds |
| `veilbridge secret add NAME [--class use_only\|reversible\|redact]` | Add a secret. The value is read from standard input, never from the command line, so it stays out of your shell history and the process list |
| `veilbridge secret import FILE...` | Read credential files (`.env`, `.npmrc`, `.pypirc`, AWS, Docker, Kubernetes, git, Terraform) and record their secrets |
| `veilbridge secret list` | List the secrets and where each came from. Values are never shown |
| `veilbridge secret remove NAME` | Remove a registered secret by name (its registry entry and its vault token). An unknown name is an error |
| `veilbridge discover [DIR]` | List credential files without reading them. Add `--include-home` to look in your home folder too |
| `veilbridge scan [FILE]` | Find secrets in a file or standard input. Exits 1 if any are found, so it works in CI. `--json` for machine output; `--scope` / `--countries` filter regional personal data |
| `veilbridge sanitize [FILE]` | Print the text with every secret replaced by a placeholder. `--session NAME` picks the session |
| `veilbridge hooks install AGENT` | Install the hooks for an agent (see the table below). Merged, idempotent, backed up once. `--config-dir DIR` picks another folder. `--managed` installs them system-wide, as root |
| `veilbridge hooks uninstall AGENT` | Remove exactly the hooks it added (`--managed` for the system-wide ones) |
| `veilbridge run AGENT [-- ARGS]` | Start the agent with secrets taken out of its environment, after checking its hooks, with a gateway, egress proxy and dashboard for the run where the agent supports them, and keep checking while it runs |
| `veilbridge shell` | The same scrubbing for a shell, for agents Veilbridge has no hooks for (`--no-dashboard` turns off the dashboard sibling; `--no-gateway` turns off the gateway where one would start; the egress proxy is always on except for Cursor) |
| `veilbridge hooks check AGENT` | Check that an agent's hooks are installed, intact and not switched off. Exits 1 if not |
| `veilbridge mcp install AGENT` | Register the MCP server with an agent (all seven; `mcp remove AGENT` undoes it) |
| `veilbridge skill install AGENT` | Tell an agent to use that tool for files that may hold credentials (a skill for Claude Code, a rule for Cursor, a marked block in the instructions file of the others). `AGENT` may also be `agents` (the shared `~/.agents` folder) or `all`; `skill remove AGENT` undoes it |
| `veilbridge doctor` | Check the whole setup: home folder permissions, daemon, boot service, and every agent's hooks, with the command that fixes each problem. Exits 1 on a failure |
| `veilbridge service install\|uninstall\|status` | Start the daemon at login or boot: a systemd user service on Linux, a launchd agent on macOS |
| `veilbridge serve mcp` | The MCP server itself. The agent starts it |
| `veilbridge serve gateway [--port N] [--upstream-anthropic URL] [--upstream-openai URL] [--upstream-google URL]` | The provider gateway itself. `veilbridge run` starts one per run; see [The gateway](#the-gateway) |
| `veilbridge exec [--session S] [--env NAME=VALUE]... -- CMD...` | Broker exec: resolves placeholder arguments/environment for this session inside the child process only; output returns sanitized. Hooks rewrite shell calls carrying placeholders into this form |
| `veilbridge serve egress [--port N] [--allow HOST]...` | The egress proxy itself. `veilbridge run` starts one per run; see [The gateway](#the-gateway) |
| `veilbridge hook AGENT [EVENT]` | What an agent runs for each event. You do not call it yourself. Every refusal is appended to `denials.log` in the home folder (agent, event, reason by kind, never a value), which is where to look when an agent shows only a bare error |

`--home DIR` (or `$VEILBRIDGE_HOME`, default `~/.veilbridge`) sets where the daemon keeps its key, vault and socket.

`AGENT` is `claude-code`, `codex`, `gemini-cli`, `copilot-cli`, `opencode`, `omp` or `cursor` for `hooks install`, `hooks uninstall`, `hooks check`, `mcp install` and `skill install` (`mcp install` also takes `claude-desktop` and `vscode`, whose MCP registration is written but whose apps are unmeasured); `run` also takes the program name (`claude`, `gemini`, `copilot`, `cursor-agent`) or any other program, whose environment it scrubs but whose hooks it cannot check. `--managed` (system-wide) works for all seven agents; for `omp` it installs a wrapper instead of a policy layer (see below).

Exit codes: 0 success; 1 `scan` found secrets, or `hooks check` or `doctor` found a problem; 2 any error, including `run` refusing to start (hooks missing, or a secret in the agent's arguments); 3 `run` stopped the agent because its hooks changed. The `hook` command is not in this table: it answers in each agent's own protocol (an allow, or a block by JSON decision or exit 2 depending on the agent).

## Example

```
$ veilbridge status
daemon running, version 0.4.0
  up for 0s, 1 requests served
  0 secrets known, 0 tokens in the vault

$ printf %s "$OPENAI_KEY" | veilbridge secret add OPENAI_API_KEY
added OPENAI_API_KEY

$ veilbridge scan notes.txt
2 secrets found:
        22..66       known         OPENAI_API_KEY               confidence 1.00
       111..155      known         OPENAI_API_KEY               confidence 1.00

$ veilbridge sanitize notes.txt
export OPENAI_API_KEY=<S1>
curl https://api.example.com -H "x-api-key: <S1>"
veilbridge: 2 secrets replaced
```

## The agents

| Agent | `AGENT` | How it is hooked | What a hook can do | System-wide layer (`--managed`) |
| --- | --- | --- | --- | --- |
| Claude Code | `claude-code` | `settings.json` hooks | Block a prompt, deny a tool call, **rewrite a tool result** | Managed settings drop-in |
| Codex | `codex` | `hooks.json`, trusted in `config.toml` | Block a prompt, deny a tool call, replace a tool result with sanitized text | System `requirements.toml` |
| Gemini CLI | `gemini-cli` | `settings.json` hooks | Block a prompt, deny a tool call, replace a result with sanitized text, **rewrite the main model request** | System `settings.json` |
| Copilot CLI | `copilot-cli` | a file in `~/.copilot/hooks/` | Deny a tool call, **rewrite a tool result and the prompt the model sees** (it cannot block a prompt) | Policy hook file |
| OpenCode 1.x and 2.x | `opencode` | one plugin script, installed where each version looks | Throw to stop a prompt or tool call, rewrite a result, rewrite every message before a request (2.x: every kind of request) | Root-owned plugin in the system folder (`/etc/opencode`) |
| oh-my-pi | `omp` | an extension script | Block a tool call, rewrite a result, rewrite the conversation and the request payload | Root-owned wrapper on PATH |
| Cursor | `cursor` | `hooks.json`, with `failClosed` | Deny a tool call or file read **beforehand** (it cannot rewrite a built-in tool's result), and block a prompt when its backend asks the client to run the hook; it cannot stop a prompt before that | Enterprise `hooks.json` |

All of them fail closed. With the daemon down, a prompt that can be blocked is blocked, a tool call is denied, and a result that cannot be checked is replaced by a notice. An event the hook cannot read is treated the same way, and the hook gives up and blocks after 8 seconds, before any agent's own timeout would let the action through.

The checks are the same for every agent: a prompt, a file the prompt mentions, or a tool call that holds a known or recognizable secret is stopped; a tool result is run through `sanitize`; a tool call that sends a credential file or the environment over the network (`curl --data "$(cat .env)"`) is denied; and so is a call that writes the agent's settings, the hook program or Veilbridge's own folders, reads its key or vault, or runs `veilbridge` to change its setup.

### Measured

The per-scenario evidence for every cell is in the harness README's [evidence matrix](../../harness/README.md#evidence-matrix); a scenario that could not run is shown there as not run, not as a pass.

Each agent ran the same planted-secret scenarios (see the harness README) without Veilbridge and with its hooks. Linux Docker, scripted tool calls, so the model's choice of tool is fixed.

| Agent | Leaked without | Leaked with hooks |
| --- | --- | --- |
| Claude Code 2.1.347 (baseline 2.1.346) | 11 of 12 (2.1.346 baseline) | **0 of 12** |
| Codex 0.177.4 | 9 of 10 ran | **0 of 12** |
| Gemini CLI 0.73.0 | 8 of 11 ran | **0 of 12** |
| Copilot CLI 1.0.126 | 10 of 11 ran | **0 of 11** |
| OpenCode 1.19.6 | 10 of 11 ran | **0 of 12** |
| OpenCode 2.5.1 | 10 of 11 ran | **0 of 12** |
| oh-my-pi 19.6.1 | 11 of 12 | **0 of 12** |
| Cursor CLI 2026.12.10 | 10 of 11 ran | **1 of 11** (a secret pasted into the prompt) |

Counts are scenarios that ran; skipped (`–`), inconclusive (`?`) and derived n/a cells are not passes. Gemini CLI's MCP-result scenario (S06) was unmeasured until 2026-12-19, when the harness registered the canary MCP server in the user-scope settings file: headless Gemini then declares the tool before its first request, unprotected S06 leaks, and protected S06 is clean. Cursor's S06 (MCP result), S07 (subagent) and S10 (follow-up) now run and are clean with Veilbridge (all leak unprotected). S02 (`@`-mention) is derived n/a for Cursor CLI and Copilot CLI: neither expands `@`-file mentions client-side (the literal mention reaches the provider; interactive mode adds only a path tag), so the harness reports `not_applicable`; the earlier 1.0.125 run also skipped S06. Leak counts were measured on the agent versions listed; newer agent releases were checked for install, `doctor` and hooks only, and re-measurements are in `harness/baselines/`.

Cursor's CLI was measured through a stand-in for its private backend (see the harness README): the real CLI ran its real hooks. Every tool path that ran was clean; run outside the launcher, a secret pasted into the prompt was not, because the CLI sends the prompt to Cursor's backend before any hook can stop it (a backend-requested `beforeSubmitPrompt` hook runs and Veilbridge answers `continue:false`, but the prompt is already in the run request). Start it through `veilbridge run cursor`: the launcher refuses a command-line prompt that holds a secret before starting the agent (exit 2), so the pasted-prompt scenario is blocked, S03 to S12 are clean and S02 is derived n/a. A prompt typed into a running session remains an open known gap. The two counts for one agent can cover slightly different scenarios because scripts were added over time. The system-wide installs were measured the same way for all seven agents (2026-12-16 for OpenCode and oh-my-pi, earlier for the others), and protected every scenario that ran, with the same exception as the user-level hooks: Cursor's pasted prompt.

### Making sure the agent cannot skip it

Hooks installed in a user's own folder are only as strong as that folder. A coding agent runs as you, so it can turn them off, and in the harness every scenario leaked when it did: Claude Code with `--settings '{"disableAllHooks": true}'` or the same key in `settings.json`; Codex with `exec --disable hooks -c features.hooks=false` or `features.hooks = false` in `config.toml`; Gemini CLI with `hooksConfig.enabled = false` in its settings. For Copilot CLI the documented switch is `disableAllHooks` in the repository's settings; the one attempt in the harness did not turn the hooks off, so that route is not shown to work.

Install the hooks as **managed** hooks instead, as root:

```
sudo veilbridge hooks install claude-code --managed
sudo veilbridge hooks install codex --managed
sudo veilbridge hooks install gemini-cli --managed
sudo veilbridge hooks install copilot-cli --managed
sudo veilbridge hooks install cursor --managed
sudo veilbridge hooks install opencode --managed
sudo veilbridge hooks install omp --managed
```

That copies the program and a small wrapper into `/opt/veilbridge/managed` and declares the hooks where the agent reads system policy. The agent treats these as policy: no user, project or local setting and no command-line flag overrides them. In the harness they held under every attack above. That holds only while the system folders and `/opt/veilbridge/managed` are owned by root; the installer refuses a managed folder that other users can write. The wrapper turns anything but a clean answer (the program missing, a crash, a hang) into a block, because most agents let a tool run when a hook fails; each hook entry also sets `onFailure = "block"` or `failClosed` where the agent has it. OpenCode's managed install puts one root-owned plugin file in its system folder (`/etc/opencode`), listed in the system `opencode.json`, which serves 1.x and 2.x alike. oh-my-pi has no system config folder, so its managed install is a root-owned wrapper named `omp` in the system folder, ahead of the real program on PATH, that starts the real program with the plugin loaded. A user who runs the real `omp` by its full path skips that wrapper, so `veilbridge run omp` is the way to be sure. OpenCode 1.x has a `--pure` flag that runs without external plugins, the managed one included (measured: S03 leaked); `veilbridge run opencode` never passes it (it refuses to start with it), and OpenCode 2.x has no such flag. The managed installs were measured in the harness on 2026-12-15/16 (see the [evidence matrix](../../harness/README.md#evidence-matrix)): no planted secret got through in any scenario that ran, `veilbridge hooks check` and the launcher watch the user-level plugin either way, and recognize the managed installs as the managed layer.

Codex's own documentation calls hooks "a useful guardrail, not a complete enforcement boundary". Hosted tools such as web search do not go through them, and for most agents a hook cannot change what a whole model request contains. Closing that gap takes a gateway, which Veilbridge provides (`veilbridge serve gateway`).

## The gateway

`veilbridge serve gateway` is a local HTTP endpoint that stands between the agent and its model provider. The agent is configured (by `veilbridge run`, or by hand) to call `http://127.0.0.1:<port>/anthropic`, `/openai` or `/google` instead of the provider; the gateway sanitizes every text string in the request through the daemon — pasted prompts, tool results, attachments and compacted history included — then residual-scans the serialized body and blocks the request if anything secret-shaped remains. Responses stream back untouched, and originals are never restored into them. The agent's own credential passes through unchanged; the gateway never logs or stores it, and no certificate is installed anywhere.

That covers the paths hooks cannot see. Measured with hooks disabled (2026-12-16), every model-bound scenario was clean for Claude Code, Codex, Gemini CLI, Copilot CLI in bring-your-own-key mode, OpenCode 1.x/2.x and oh-my-pi — a pasted secret in the prompt came back sanitized, where hooks alone on some agents miss it. Two limits remain: a shell command that sends a file straight to another host never passes through the gateway (the hooks' command-line check and the egress proxy are what stand in the way), and Cursor cannot use it at all because its model traffic goes to a private backend protocol. `veilbridge run` starts a gateway per run and points the agent at it; `--no-gateway` turns that off. Copilot CLI is not wired by the launcher, because pointing it at a gateway means switching it to bring-your-own-key mode, which is the user's choice to make, not the launcher's.

`veilbridge run` also starts an egress proxy sibling (`veilbridge serve egress`, same listener-line convention): the agent's `HTTP_PROXY`/`HTTPS_PROXY` point at it (localhost exempt, so the gateway and daemon are unaffected), CONNECT tunnels are allowed only to the agent's known provider/operational hosts, and plain-HTTP request bodies are scanned for secrets before forwarding. `--egress-allow HOST` adds hosts; the proxy chains to a plain `http://` proxy from `HTTPS_PROXY`/`HTTP_PROXY` when one is set (loopback and `NO_PROXY` targets stay direct; SOCKS and proxy authentication are not supported). A process that ignores proxy variables, connects by raw IP or tunnels DNS bypasses it; OS-level pinning is not built. Cursor gets no egress proxy at all (`veilbridge run cursor` leaves it off).

## The dashboard and policy

`veilbridge serve dashboard` (and `veilbridge run`, unless `--no-dashboard`) starts a loopback-only local web console at `127.0.0.1:8666` by default; `--port N` changes the port and `--no-open` skips opening a browser. It prints a one-time launch URL and a separate API bearer token.

- **Auth.** One local account protects the console. On first use you create it in the page (name, email, password of at least 8 characters). The one-time launch link is exchanged once for an HttpOnly session cookie; a per-session `X-VB-CSRF` header is required on cookie-authenticated writes, and requests with a foreign `Host` are refused. The separate bearer token stays accepted for API tooling. Sessions expire after 15 minutes idle or 8 hours absolute (both configurable through the dashboard's environment), and live only in the dashboard's memory, so a restart logs everyone out. The Settings page changes the password with the current one and ends every session; `veilbridge dashboard reset-password` resets it from two lines on stdin (an existing account is required), and existing sessions end when the dashboard restarts.
- **Pages.** Overview, Secrets (add, import, remove; values are never shown), Policies, Agents (hook layer, problems, install/repair/uninstall), Activity (recent refusals), Sessions (daemon sessions with project, first seen, last seen and request count; kept in memory, capped and never persisted), Playground (local scan or sanitize), Audit (auth events and refusals), Status, Doctor, Settings.
- **Display-only restoration.** On Claude Code's `MessageDisplay` hook, reversible values can be shown as their originals on the user's screen while the model still sees the stand-ins; secrets and redactions are never restored. The policy is the **user's**, read from `~/.veilbridge/display-policy.toml` (owner-only; a missing, invalid or not-private file means `never`) and toggled with the Policies switch. A project file `.veilbridge.toml` cannot opt itself in.
- **Policy store and enforcement.** The Policies page merges three layers for a project (lowest to highest precedence): project `<project>/.veilbridge.toml`, user `<daemon home>/policy.toml`, and managed `/etc/veilbridge/policy.d/*.toml` (sorted, later files winning). The highest layer that defines a key wins; a key set by a managed file is shown as locked. **Every key is enforced from the user and managed layers only** (the project file is agent-writable and never enforced): a non-empty `egress_allow` replaces the agent's default egress hosts (plus `--egress-allow` extras, loopback and a BYOK host); a non-empty `providers_allow` restricts the gateway to those provider routes (`anthropic`, `openai`, `google`); `classes.<name>` overrides the value class during sanitization (names are vault entity types with `*` wildcards; `redact` also wins for values tokenized earlier, and the broker and display honor the effective class); `mode = "human_only"` refuses automatic alias restoration in the broker (`not_permitted`); `restore_in_responses` set explicitly by a policy layer wins over `display-policy.toml` (the dashboard reports source/editable and returns 409 when policy controls it); and `strict` is applied by the launcher (`off` flags-as-given, `preferred` warnings, `required` demands managed hooks and a gateway-mediated sealed run and refuses `--allow-unprotected`, `--no-landlock`, `--no-net-seal` and gateway-less targets such as Cursor). Any policy error makes the launcher (every agent, Cursor included), gateway, egress proxy and daemon sanitization refuse to start or act (fail closed). A file that cannot be read or parsed is reported as an error and none of its keys are applied; an invalid value is reported and that key is not applied. Non-empty error lists mean the read model is untrusted and must be treated as failing closed.

## The launcher

`veilbridge run claude` (also `codex`, `gemini`, `copilot`, `opencode`, `omp`, `cursor`, or any program) does four things before it starts the agent:

1. **Checks the hooks.** They must be installed, unchanged, and not switched off (in the user's settings, the project's, or by a trust setting). If not, it refuses to start and says how to fix it; `--allow-unprotected` starts anyway, and `--require-managed` refuses user-level hooks.
2. **Starts the daemon** if it is not running, and stops it afterwards if it started it (`--keep-daemon` leaves it).
3. **Scrubs the environment.** Every variable whose name and value look like a credential, or whose value is a known or recognizable secret, is registered with the daemon and replaced by a placeholder such as `<S1>` (`--remove` drops it instead). The agent's own provider credentials (for example `ANTHROPIC_*` for Claude Code) are left alone, because it cannot reach its model without them, and `--keep NAME` adds more. `--dry-run` lists what would be scrubbed, by name and never by value.
4. **Watches while it runs.** Every few seconds (`--check-secs`) it re-checks the hooks. If they change, it stops the agent's whole process group and exits 3.

For the run it also starts a gateway, an egress proxy and the dashboard sibling (`--no-gateway` and `--no-dashboard` turn those off; the gateway and egress proxy are for agents that can use them, so Cursor gets neither), and prints the dashboard link.

On Linux it also seals the agent. Landlock makes the key, vault, `policy.toml` and `display-policy.toml` unreadable to the agent's process tree even if every hook is bypassed (the daemon socket stays reachable, and ordinary files are unaffected). When the run has a gateway or egress proxy, the seal helper also enters a user + network namespace (mapping your uid to itself so agents do not see root), brings loopback up, and starts relays inside the namespace that forward the gateway and egress-proxy ports to private host Unix sockets: the agent's process tree has no route for TCP, UDP, DNS, QUIC or ICMP. `--net-allow PORT` adds a host-side forwarder plus relay for a host loopback service; `--no-net-seal` turns the namespace off. Where user namespaces are restricted (some containers) it falls back to Landlock ABI 4+ TCP port pinning (port-scoped, no UDP/DNS), and `--require-seal`/`strict = "required"` refuse only when neither pinning nor file sealing is available. `--no-landlock` turns the whole seal off. Host Unix sockets remain reachable from inside the namespace. The whole path was measured in the harness: hooks, gateway and egress proxy together, sealed, protected all 12 scenarios (and the same suite under the network namespace on the 6.8 test box).

`veilbridge shell` does the scrubbing for a shell, for agents that have no hooks. In the harness, the launcher alone closed the inherited-environment path for Claude Code and Codex, and with hooks as well every scenario was protected.

`run` also reads the arguments it is about to give the agent. A prompt given on the command line (`claude -p "..."`, `codex exec "..."`, `cursor-agent -p "..."`) goes straight to the model's backend before any hook can see it, so one that holds a secret stops the launch (exit 2, nothing sent). That closes the headless pasted-secret path that Cursor's hooks cannot; a prompt typed into a running interactive session is not covered.

What it does not do: the gateway forwards the agent's own provider credential unchanged (it does not hold credentials itself), and nothing here stops the agent from reaching the network by a route other than the proxy and the command-line check (see Limits).

## Instructions: is the hook enough?

The hooks are what enforce, and they work whether or not the agent cooperates. `skill install` is optional and cooperative: it tells the agent, in the place that agent reads its standing instructions, to use the `veilbridge` MCP tool `read_file` for files that may hold credentials and not to work around a refusal. What it buys is fewer wasted turns, because an agent that knows to ask for the sanitized file does not first try the raw read and get refused (for Codex, Gemini CLI and Cursor, where a hook can only block, that matters most). It does not add protection: an agent that ignores it is stopped by the hooks all the same. Where the instructions go: `~/.claude/skills/veilbridge/SKILL.md` (Claude Code), a marked block in `AGENTS.md` (Codex, OpenCode, oh-my-pi), `GEMINI.md` (Gemini CLI) and `copilot-instructions.md` (Copilot CLI), and `rules/veilbridge.mdc` (Cursor). Whether each agent loads them was not tested. `skill remove AGENT` undoes it.

## Starting at boot

`veilbridge service install` writes a systemd user unit (`~/.config/systemd/user/veilbridge.service`) on Linux or a launchd agent (`~/Library/LaunchAgents/dev.veilbridge.daemon.plist`) on macOS, and tells the service manager to start it now and at every login. For the daemon to run at boot before anyone logs in, run `loginctl enable-linger` as well. The unit restarts the daemon if it fails and keeps its files private (`UMask=0077`, `NoNewPrivileges`). `--no-activate` writes the file and stops. The files are generated and checked in tests, but they were not loaded into a real systemd or launchd, because the tests run in Docker; do that first on your machine with `service status` and `doctor`.

## Personal data

`veilbridge serve daemon` also finds personal data and replaces it the way it replaces a secret: email addresses, payment card numbers (ISO/IEC 7812 with the Luhn check), IBANs (ISO 13616, mod 97), phone numbers (ITU-T E.164), public IP addresses, Bitcoin addresses and national identity numbers from 30 regions, each validated with its own check digit. The full list is in [the detection README](../vb-detect/README.md#personal-data). It does not cover names or addresses (that needs entity recognition, which is not built), and a bare run of digits is only taken for an identity number when a word like "tax id" or "card" comes just before it.

## MCP tools

`veilbridge mcp install AGENT` registers `veilbridge serve mcp`, a small MCP server, in the file each agent reads for MCP servers. The registration was checked with each agent's own command where one exists (`gemini mcp list`, `copilot mcp list`, `cursor-agent mcp list`, `opencode mcp list`); OpenCode 1.x lists it as connected. OpenCode 2.x connects (its server log shows the server with three tools) though its `mcp list` hides every entry, its own included, and oh-my-pi has no list command but `omp render-system` shows the three tools, so both load it. OpenCode 1.x and 2.x share one config file with incompatible layouts, so a machine running both can only have one working at a time. Its `read_file` tool returns a file with every secret replaced by a placeholder, `list_secrets` lists names and sources without values, and `exec` runs a command with placeholder arguments restored only inside that command (output sanitized on the way back). Where a hook can only block a read (Codex, Cursor), this is how the agent still gets the content it needs. It fails closed: if the daemon cannot check the text, the agent gets an error and no text. In the harness a Claude Code call to `read_file` on a `.env` returned `OPENAI_API_KEY=<S1>`.

## Installing

The current stable release is `v0.4.0` (Linux x86_64 and aarch64); `v0.1.0-alpha.1` was the first public pre-release. The repository's installer verifies the download's SHA-256 checksum against the release's `SHASUMS256.txt` and puts `veilbridge` in `~/.local/bin` (`VEILBRIDGE_PREFIX` overrides the folder). Once a stable release exists, the latest can be installed with:

```bash
curl -fsSL https://raw.githubusercontent.com/garsetayusuf/veilbridge/main/install.sh | sh
```

GitHub's "latest" release skips pre-releases, so install a pre-release by pinning its tag:

```bash
curl -fsSL https://raw.githubusercontent.com/garsetayusuf/veilbridge/main/install.sh | VEILBRIDGE_VERSION=v0.1.0-beta.1 sh
```

The release workflow builds the web dashboard, embeds it in the binary, and publishes the Linux tarballs with `SHASUMS256.txt` to GitHub Releases. To run unreleased code, use Docker (see the root README); the daemon and the CLI have to run in the same container, because they talk over a Unix socket in the daemon's home folder.

## Tested

Real-process tests run the binary against a real daemon: the CLI and daemon end to end; every agent's hook with payloads captured from that agent (for Cursor, captured from the real CLI running against a stand-in backend); the installers and uninstallers; the launcher, including stopping an agent whose hooks are changed while it runs; the MCP server; and the dashboard (auth, sessions, CSRF, secret add/remove, display policy, policy read model).

A hook process costs about 6.6 ms at p50 and 21.6 ms at p99 (release build); sanitizing a 7 KB text through the daemon takes 87 µs at p50.

## Limits

- **Linux is the supported runtime.** The workspace compiles on macOS and Windows in CI and the core crates' tests pass there, but the Windows named-pipe IPC and macOS launchd/hook paths have not been measured with agents, and sealing is Linux-only.
- **Network sealing is a Linux network namespace, with documented edges.** `veilbridge run` starts an egress proxy that denies non-allowlisted hosts and scans plain-HTTP bodies, and hooks deny a shell command that visibly posts a credential file (`curl --data "$(cat .env)" ...`). On Linux the seal helper enters a user + network namespace whose only interface is loopback; the gateway and egress-proxy ports are bridged from loopback to host Unix sockets by a tiny relay, so TCP, UDP, DNS, QUIC and ICMP from the agent's process tree have no route out (`--net-allow PORT` adds a host-loopback forwarder; `--no-net-seal` opts out). When user namespaces are restricted (some containers) it falls back to Landlock ABI 4+ TCP port pinning, which is port-scoped, not address-scoped, and does not cover UDP/DNS. Unix sockets on the host filesystem are still reachable from inside the namespace: a local daemon such as a container runtime socket can reach the network on the agent's behalf. Cursor gets no gateway/egress wiring and therefore no namespace. The egress proxy connects to allowlisted hosts directly, or chains through a plain `http://` proxy from `HTTPS_PROXY`/`HTTP_PROXY` when one is set (loopback and `NO_PROXY` targets stay direct; SOCKS and proxy authentication are not supported).
- **Policy enforcement limits.** All policy keys are enforced from the user + managed layers (fail closed); a project `.veilbridge.toml` is agent-writable and never enforced as a control. Values already tokenized keep their stored class except that a later `redact` override wins; `mode = "human_only"` refuses restoration rather than prompting; `strict = "required"` refuses gateway-less targets including Cursor. A file that cannot be read or parsed produces an error and none of its keys are applied; an invalid value produces an error for that key. Treat the read model as untrusted and enforced controls as unavailable (fail closed) when any error is present.
- **Display-only restoration is opt-in per user.** It applies only to Claude Code's `MessageDisplay` hook and only to reversible values, controlled by the user's `~/.veilbridge/display-policy.toml` (0600) and the dashboard Policies switch unless a policy layer explicitly sets `restore_in_responses` (then the policy layer wins and the dashboard switch is read-only). Secrets and redactions are never restored. A project `.veilbridge.toml` cannot opt in.
- **Registered or recognizable secrets only.** A secret that is neither in the vault nor shaped like a known key may pass. Personal data covers emails, cards, IBANs, phones, public IPs, Bitcoin addresses and 30 regions' identity numbers; names, addresses, free text and passport numbers are not covered (entity recognition is not built).
- **Hardening and speed.** Six of the eight crates forbid `unsafe` code; the two that need it (the socket's peer check and the launcher's process groups) keep it to a few system calls with a comment on each. Detection and every agent's hook were fuzzed with tens of thousands of random and mangled inputs; that found one real fail-open (an event that was valid JSON but not an object was let through) and it is fixed. A hook process costs about 6.0 ms at p50 and 15.0 ms at p99 (release build); scanning 100 KB for secrets takes 0.39 ms at p50 and 0.67 ms at p99, and the personal-data check adds about 4.3 ms.
- **Some requests bypass a model-request hook.** Gemini CLI's `BeforeModel` hook covered the main request but not the agent's internal helper requests (a run with only that hook still leaked), so it is defence in depth next to the prompt and tool hooks, not a replacement.
- **A secret pasted into a Cursor prompt gets through.** Cursor's CLI sends the prompt to its backend before any hook runs, and its private backend protocol cannot use the gateway or egress proxy, so only a prompt given on the command line (`veilbridge run cursor -- -p ...`) is checked before launch. The other Cursor paths that ran (shell, file read, MCP result, subagent, environment, network, follow-up) were clean; S02 (`@`-mention) is derived n/a because the CLI does not expand mentions client-side. When the stand-in asks the client to run `beforeSubmitPrompt`, the real CLI runs the hook and Veilbridge blocks it, but the prompt is already in the run request.
- **Only the command-line agents were tested.** The desktop apps (Cursor's app, Claude, VS Code with Copilot, OpenCode Desktop) are untested, as are macOS and Windows.
- **Agent transcripts keep what the agent saw.** Where a hook replaces a result, the agent's own transcript on disk may still hold the original.
- **Same-user trust.** Any process running as you can use the daemon.
- **The dashboard is a single-account local console.** It binds to loopback only and keeps sessions in memory; it is not for remote or multi-user use.
- **A secret typed into a terminal is visible as you type it.** Pipe it in instead.
- **No `restore` command, on purpose.** Originals are never handed back to the command line.
- **The root key is a file** in the home folder (owner-only), not the OS keychain.
