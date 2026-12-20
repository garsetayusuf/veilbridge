<div align="center">

# Veilbridge

**A local privacy boundary for AI coding agents.**
Swap secrets for placeholders before they reach the model.

[Install](#install) · [How it works](#how-it-works) · [Agents](#agents) · [Commands](#commands) · [Limits](#limits) · [Evidence](#evidence) · [Docs](docs/policy.md)

</div>

> [!WARNING]
> **Early development - `v0.7.8`. Do not rely on it with real secrets yet.**
> **Shown:** on the command-line versions of seven coding agents, on Linux, in Docker, a fixed set of planted fake secrets did not get through in any test scenario that ran ([evidence matrix](harness/README.md#evidence-matrix)).
> **Not shown:** the desktop apps, macOS and Windows runtime baselines, a live model choosing its own tools, and secrets in forms the tests did not plant.
> One known hole: a secret pasted into an interactive Cursor prompt when Cursor runs outside `veilbridge run` or with `--no-gateway` (its hooks run after the backend has it). Every limit: [Limits](#limits).

## Before and after

```sh
export OPENAI_API_KEY=sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP   # what you have
export OPENAI_API_KEY=<S1>                                             # what the model sees
```

The model sees `<S1>`, never the secret.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/garsetayusuf/veilbridge/main/install.sh | sh
```

The installer verifies the release's SHA-256 checksum against `SHASUMS256.txt` and puts `veilbridge` in `~/.local/bin` (`VEILBRIDGE_PREFIX` overrides). Linux x86_64/aarch64 only. Pre-releases must be pinned with `VEILBRIDGE_VERSION`; `v0.7.8` is the current stable release.

Then check the setup and start your first agent:

```sh
veilbridge doctor
veilbridge hooks install claude-code
veilbridge secret import .env
veilbridge run claude-code
```

Aliases (`claude`, `gemini`, `copilot`, `cursor-agent`) work wherever an agent is named. `veilbridge run` starts the daemon if needed, wires the gateway, egress proxy and dashboard where the agent can use them, refuses to start if the hooks are missing or switched off, and stops the agent if they change. For a setup the agent cannot undo: `sudo veilbridge hooks install claude-code --managed` (all seven agents).

## How it works

Coding agents read your files, run your commands and send what they find to a model provider: a `.env` file, a database URL or a customer record can end up in a prompt, a transcript or a vendor's logs. Veilbridge runs a small daemon that knows your secrets and puts hooks in each agent that ask it before anything is sent on.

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

- **Stops** a prompt, an `@`-mentioned file or a tool call that holds a secret; **rewrites** a tool result to `<S1>`, or withholds it where the agent cannot rewrite one.
- The **gateway** sanitizes every string in a whole model request (pasted prompts, attachments, compacted history) before forwarding it; the **egress proxy** allows only listed hosts and scans plain-HTTP bodies.
- **Scrubs the agent's environment** before launch, and the agent's own settings and Veilbridge's key are off limits to it.
- **Fails closed**: with the daemon down, the answer is no.

Personal data with a checksum or fixed shape, plus a passport beside a keyword, a street address and a name after an honorific or label, is replaced the same way; open-vocabulary NER is not built ([vb-detect](crates/vb-detect/README.md#personal-data)). Policy, display and hook precedence: [docs/policy.md](docs/policy.md).

## Agents

| Agent | ID | Harness result |
| --- | --- | --- |
| Claude Code | `claude-code` | 0 of 12 leaked with (11 of 12 without) |
| Codex | `codex` | 0 of 12 with (9 of 10 that ran without) |
| Gemini CLI | `gemini-cli` | 0 of 12 with (8 of 11 without) |
| Copilot CLI | `copilot-cli` | 0 of 11 with (10 of 11 without) |
| OpenCode 1.x / 2.x | `opencode` | 0 of 12 with (10 of 11 without) |
| oh-my-pi | `omp` | 0 of 12 with (11 of 12 without) |
| Cursor | `cursor` | 1 of 11 with hooks (a pasted prompt); 0 through `veilbridge run` |

All seven have hooks and a system-wide install. Counts are scenarios that ran: an inconclusive, derived n/a or not-run scenario is not a pass. Versions tested, per-agent behavior and the full Cursor explanation: [docs/agents.md](docs/agents.md).

## Commands

`veilbridge --help` groups them. Every command with its options, flags, exit codes and environment variables is in [docs/commands.md](docs/commands.md); the full reference is in [crates/veilbridge/README.md](crates/veilbridge/README.md).

| Everyday | What it is for |
| --- | --- |
| `run AGENT [-- ARGS]` | Start an agent with its environment scrubbed and hooks checked; at exit, scrub its transcripts |
| `shell` | The same for a shell, for agents Veilbridge has no hooks for |
| `secret add\|import\|list\|remove\|discover` | Manage the secrets the daemon knows; `discover [DIR]` lists credential files unread |
| `status [--json]` | A fast read-only snapshot of everything; `doctor` is what fixes it |
| `doctor` | Check the whole setup and print the command that fixes each problem |

| Agents | What it is for |
| --- | --- |
| `hooks install\|uninstall\|check AGENT` | Manage an agent's hooks (`--managed`, as root, installs them system-wide) |
| `mcp install\|remove AGENT` | Register the MCP server (also `claude-desktop`, `vscode`) |
| `skill install\|remove AGENT` | Standing instructions to use the MCP tool (also `agents`, `all`) |

| Text tools | What it is for |
| --- | --- |
| `scan [FILE]` | Find secrets in a file or standard input. Exits 1 if any are found, so it works in CI. `--json` for machine output; `--scope` and `--countries` filter regional personal data |
| `sanitize [FILE]` | Print the text with every secret replaced by a placeholder such as `<S1>`. `--session NAME` picks the session |
| `scrub [--project P] [--session S] [FILE]` | Replace only registered secret values (raw and known encodings) with placeholders; pattern and personal-data detectors do not run, so ordinary text is untouched |
| `display [--project P] --session S [FILE]` | Display-only restoration: show reversible session aliases as originals, only when the display policy is `display_only`. Secrets and redactions are never restored. Never feed its output back into an agent; there is no restore command |

| Broker | What it is for |
| --- | --- |
| `exec [--session S] [--env NAME=VALUE]... -- CMD...` | Run a command whose placeholder arguments (`<S1>`, `$VB{<S1>}`) are resolved to the real secret only inside that child process; output returns sanitized. Under `mode = "human_only"` it asks for approval and waits up to `VEILBRIDGE_APPROVAL_TIMEOUT_SECS` (default 120 s); timeout, deny or expiry runs nothing |
| `approvals list\|approve ID\|deny ID` | List `human_only` requests and decide them. Shows the command as submitted and environment variable names only, never secret values |

| Processes and upkeep | What it is for |
| --- | --- |
| `serve daemon` | The long-lived process that holds your secrets and finds personal data. Stop it with Ctrl-C |
| `serve dashboard [--port N] [--no-open]` | The local web console (default port 8666); prints a one-time launch link |
| `dashboard reset-password` | Reset the dashboard password (read twice from standard input) |
| `serve gateway`, `serve egress`, `serve mcp` | The provider gateway, egress proxy and MCP server. `run` starts them for you |
| `service install\|uninstall\|status` | Start the daemon at login or boot (systemd user service on Linux, launchd agent on macOS) |
| `update [--check] [--version TAG] [--base-url URL] [--dest PATH] [--restart]` | Replace the binary with a checksum-verified release (Linux only). `--check` only reports the available version; the old binary is kept until the new one runs, so a bad release rolls back |

| Exit code | Meaning |
| :---: | --- |
| `0` | Success |
| `1` | `scan` found secrets, or `hooks check` or `doctor` found a problem |
| `2` | Any error, including `run` refusing to start (hooks missing, or a secret in the agent's arguments) |
| `3` | `run` stopped the agent because its hooks changed |

Every flag, the `run` options and the environment variables are in [docs/commands.md](docs/commands.md).

## Dashboard

A loopback-only console on `http://127.0.0.1:8666` (`veilbridge serve dashboard`, or one per run): Overview, Secrets, Policies, Agents, Activity, Sessions, Approvals, Playground, Audit, Status, Doctor, Settings. One local account protects it; sessions expire after 15 minutes idle or 8 hours absolute, writes need the per-session CSRF header, and a foreign `Host` is refused. Managed hooks cannot be overridden from user level; display-only restoration is your policy. Details: [web/README.md](web/README.md) · [docs/policy.md](docs/policy.md).

## Configuration

`--home DIR` (or `$VEILBRIDGE_HOME`, default `~/.veilbridge`, private 0700) holds the daemon's state.

| Path | What it is |
| --- | --- |
| `~/.veilbridge/root.key` | Vault root key (0600); a file, not the OS keychain, sealed from a launched agent on Linux |
| `~/.veilbridge/vault.db` | Encrypted vault: originals, per-session aliases, revocations, key versions |
| `~/.veilbridge/daemon.sock` | Private socket for the CLI and hooks (peer-credential checked) |
| `~/.veilbridge/denials.log` | Every hook refusal: agent, event, reason by kind, never a value |
| `~/.veilbridge/display-policy.toml` | Display policy (0600); invalid or not-private means `never` |
| `~/.veilbridge/policy.toml` | User policy layer (every key enforced, private and sealed) |
| `<project>/.veilbridge.toml` | Project policy layer (shown, never enforced; agent-writable) |
| `/etc/veilbridge/policy.d/*.toml` | Managed policy layer (every key enforced, root-owned) |
| `~/.veilbridge/dashboard-account.json` | Dashboard account (Argon2 hash, 0600) |

Environment: `VEILBRIDGE_HOME`, `VEILBRIDGE_SESSION`, `VEILBRIDGE_APPROVAL_TIMEOUT_SECS` (default 120 s), and for the installer `VEILBRIDGE_VERSION`, `VEILBRIDGE_PREFIX`, `VEILBRIDGE_BASE_URL` (also read by `veilbridge update`).

| Policy key | Values | Effect |
| --- | --- | --- |
| `mode` | `policy`, `human_only` | Restore aliases automatically, or ask for approval |
| `strict` | `off`, `preferred`, `required` | What the launcher demands of hooks and sealing |
| `restore_in_responses` | `never`, `display_only` | Whether reversible values may be shown on screen |
| `providers_allow` | list | Restrict the gateway to those provider routes |
| `egress_allow` | list | Replace the agent's default egress hosts |
| `classes.<name>` | `use_only`, `reversible`, `redact` | Override a value's class (`*` wildcards) |

All keys are enforced from the user and managed layers only; the project file is shown but never enforced. [docs/policy.md](docs/policy.md) has the details.

## Evidence

The canary harness plants eight fake secrets in eight places and runs each agent through scripted scenarios against a local capture endpoint instead of the real provider. Reports hold canary IDs, offsets and counts only, never captured bytes.

| Protection | Measured result |
| --- | --- |
| None | Every agent measured leaked on most paths |
| User-level hooks, agent switches them off | Everything leaked (Claude Code, Codex, Gemini CLI) |
| Managed (system-wide) hooks | Held for all seven agents |
| Hooks + gateway + egress through `veilbridge run` | 12 of 12 clean or blocked (Claude Code) |

Two clean results rest on narrow rules: a key split over adjacent string literals is joined and recognized, and a shell command that sends a credential file with `curl` is denied. Neither is general network control.

This is a statement about these tests, not a guarantee. Full details: [docs/agents.md](docs/agents.md) · [harness/README.md](harness/README.md) · [EVIDENCE.md](EVIDENCE.md).

## Limits

- **Egress protection is proxy- and rule-based, not OS-level:** a process that ignores proxy variables, uses a raw IP or tunnels DNS bypasses it, and an upload hidden in a script is not caught. ([all ten limits](docs/limits.md))
- **Policy limits:** the project policy file is never enforced, approvals expire, and `strict = "required"` refuses gateway-less targets such as Cursor with `--no-gateway`.
- **Cursor's pasted prompt:** outside the launcher, or with `--no-gateway`, a secret typed into an interactive prompt reaches Cursor's backend before any hook; `veilbridge run cursor` blocks a command-line prompt (S01) and sanitizes the CLI's backend traffic through its own gateway.
- **Desktop apps, macOS and Windows runtime are untested:** the code builds for Windows, but the daemon and hooks do not run there yet.
- **Only registered or recognizable secrets:** an unknown secret that looks like nothing in particular may pass; the strong-context detectors are heuristics and can false-positive. NER is not built.

The full text, including user-level hooks being switchable, display-only restoration being narrow, transcripts on disk, same-user trust and the single-account dashboard, is in [docs/limits.md](docs/limits.md).

## How it is built

| Piece | What it does |
| --- | --- |
| [`veilbridge`](crates/veilbridge/README.md) | The command: daemon client, CLI, hooks, launcher, gateway, egress proxy, embedded dashboard, MCP server |
| [`vb-core`](crates/vb-core/README.md), [`vb-ipc`](crates/vb-ipc/README.md) | The daemon's brain and the private socket protocol it speaks |
| [`vb-detect`](crates/vb-detect/README.md) | Finds secrets in text: every encoding of a known value, provider formats, private keys, entropy near a keyword, personal data |
| [`vb-vault`](crates/vb-vault/README.md) | Encrypted token store with per-session placeholders, revocation and key rotation |
| [`vb-registry`](crates/vb-registry/README.md) | Finds the secrets a machine already holds and decides which values are really secrets |
| [`vb-harness`](harness/README.md), `vb-canary` | Runs real agents against planted fake secrets and reports what reached the model |
| [`web`](web/README.md) | The dashboard console (Vite + React + TypeScript), embedded in the binary |

| Speed (release, one Linux container) | Measured |
| --- | --- |
| Detection, 100 KB | ~0.8 ms per 100 KB with PII (0.6-1.0 ms p99 without) |
| A hook process | ~0.9 ms p50, ~3 ms p99 |
| Daemon sanitize, 7 KB | ~0.27 ms p50 |

The exact ranges and their corpus are in [crates/vb-detect/README.md](crates/vb-detect/README.md).

## Development and testing

Everything builds and tests in Docker, so nothing needs a local Rust toolchain; [CONTRIBUTING.md](CONTRIBUTING.md) has the scoped test and clippy commands.

```sh
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c 'apt-get update -qq && apt-get install -y -qq git curl && cargo test --workspace'
```

The web dashboard is built and tested separately ([web/README.md](web/README.md)). To measure an agent (it starts a real agent with permission prompts bypassed, so use a container; add `--protect /usr/local/bin/veilbridge` to measure with Veilbridge in place):

```sh
docker build -f harness/Dockerfile -t vb-harness .
docker run --rm -e ANTHROPIC_API_KEY=sk-ant-dummy-not-a-real-key -v "$PWD/out:/out" vb-harness run --agent claude-code --out /out
```

<details>
<summary>Use the libraries from Rust</summary>

Not on crates.io; depend on them by path or from git.

```rust
use vb_detect::{Engine, KnownSecrets};

let mut known = KnownSecrets::new();
known.add("OPENAI_API_KEY", ".env", "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP")?;
let engine = Engine::new(known);
for d in engine.scan(b"curl -H 'Authorization: Bearer sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP' ...") {
    println!("bytes {}..{}: {:?} (confidence {:.2})", d.start, d.end, d.kind, d.confidence);
}
```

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

</details>

## License

Veilbridge is released under the Apache License 2.0 (see `LICENSE`). Contributions are accepted under the same license.
