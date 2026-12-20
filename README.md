<div align="center">

# Veilbridge

**A local privacy boundary for AI coding agents.**
Swap secrets for placeholders before they reach the model.

[Install](#install) · [Agents](#agents) · [Commands](#commands) · [Limits](#limits) · [Evidence](#evidence)

</div>

> [!WARNING]
> **Early development — `v0.7.6`. Do not rely on it with real secrets yet.**
> **Shown:** on the command-line versions of seven coding agents, on Linux, in Docker, a fixed set of planted fake secrets did not get through in any test scenario that ran ([evidence matrix](harness/README.md#evidence-matrix)). The exception is a secret typed or pasted into an interactive Cursor prompt: Cursor's hooks run only after its backend has the prompt. A prompt given on the command line through `veilbridge run` is checked first, and that path was clean.
> **Not shown:** other agents, the desktop apps, macOS and Windows runtime baselines, a live model choosing its own tools, and secrets in places or forms the tests did not plant.
> Every limit, the Cursor gap included: [Limits](#limits).

## Before and after

```sh
export OPENAI_API_KEY=sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP   # what you have
export OPENAI_API_KEY=<S1>                                             # what the model sees
```

The model sees `<S1>`, never the secret.

## Install

The installer downloads the release for your machine from GitHub Releases, verifies its SHA-256 checksum against the release's `SHASUMS256.txt`, and installs `veilbridge` to `~/.local/bin` (`VEILBRIDGE_PREFIX` overrides). It runs on Linux x86_64 and aarch64 only, refuses other platforms by name, and needs `curl` and `sha256sum` or `shasum`.

```sh
curl -fsSL https://raw.githubusercontent.com/garsetayusuf/veilbridge/main/install.sh | sh
```

**Pre-releases must be pinned.** GitHub's "latest" release skips pre-releases; `v0.7.6` is the current stable release, so the command above installs it. Name a pre-release or an older tag with `VEILBRIDGE_VERSION`, for example `VEILBRIDGE_VERSION=v0.1.0`.

Then check the setup and start your first agent:

```sh
veilbridge doctor
veilbridge hooks install claude-code
veilbridge secret import .env
veilbridge run claude-code
```

`veilbridge run` starts the daemon if needed, wires the gateway, egress proxy and dashboard where the agent can use them, refuses to start if the hooks are missing or switched off, and stops the agent if they change. For a setup the agent cannot undo, install them system-wide: `sudo veilbridge hooks install claude-code --managed` (all seven agents). Agent names have aliases: `claude`, `gemini`, `copilot` and `cursor-agent`.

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

- A prompt, an `@`-mentioned file or a tool call that holds a secret is **stopped**; a tool result that holds one is **rewritten** to `<S1>`, or withheld where the agent cannot rewrite it.
- The **gateway** sanitizes every string in a whole model request (pasted prompts, attachments, compacted history) before forwarding it; the **egress proxy** allows only listed hosts and scans plain-HTTP bodies, and hooks deny a shell command that posts a credential file.
- The launcher **scrubs the agent's environment**, and the agent's own settings and Veilbridge's key are off limits to it.
- **Personal data** with a checksum or fixed shape (emails, cards, IBANs, phones, public IPs, Bitcoin addresses, 30 regions' identity numbers) is replaced the same way, plus three strong-context kinds: a passport number beside a passport keyword, a numbered street address, and a name only after an honorific or explicit label.
- Everything **fails closed**: with the daemon down, the answer is no.
- Protection is **measured, not claimed**: see [Evidence](#evidence).

Policy, display and hook precedence: [docs/policy.md](docs/policy.md). Agent behavior and versions: [docs/agents.md](docs/agents.md). Personal data: [crates/vb-detect/README.md](crates/vb-detect/README.md#personal-data).

## Agents

| Agent | ID | Hooks | System-wide | Harness result |
| --- | --- | --- | --- | --- |
| Claude Code | `claude-code` | yes | yes | 0 of 12 leaked with (11 of 12 without) |
| Codex | `codex` | yes | yes | 0 of 12 with (9 of 10 that ran without) |
| Gemini CLI | `gemini-cli` | yes | yes | 0 of 12 with (8 of 11 without) |
| Copilot CLI | `copilot-cli` | yes | yes | 0 of 11 with (10 of 11 without) |
| OpenCode 1.x / 2.x | `opencode` | yes | yes | 0 of 12 with (10 of 11 without) |
| oh-my-pi | `omp` | yes | yes | 0 of 12 with (11 of 12 without) |
| Cursor | `cursor` | yes | yes | 1 of 11 with hooks (a pasted prompt); 0 through `veilbridge run` |

Counts are scenarios that ran: an inconclusive, derived n/a or not-run scenario is not a pass. Versions tested, per-agent behavior and the full Cursor explanation are in [docs/agents.md](docs/agents.md).

## Commands

Every command is `veilbridge <command> [--home DIR]`. The command reference is in [crates/veilbridge/README.md](crates/veilbridge/README.md), and `veilbridge --help` groups them by purpose.

### Everyday

| Command | What it is for |
| --- | --- |
| `run AGENT [-- ARGS]` | Start an agent with its environment scrubbed and hooks checked; at exit, scrub its transcripts |
| `shell` | The same for a shell, for agents Veilbridge has no hooks for |
| `secret add\|import\|list\|remove\|discover` | Manage the secrets the daemon knows; `discover [DIR]` lists credential files unread (`--include-home` scans your home too) |
| `status [--json]` | A fast read-only snapshot of everything; `doctor` is what fixes it |
| `doctor` | Check the whole setup and print the command that fixes each problem |

### Agents

| Command | What it is for |
| --- | --- |
| `hooks install\|uninstall\|check AGENT` | Manage an agent's hooks (`--managed`, as root, installs them system-wide) |
| `mcp install\|remove AGENT` | Register the MCP server (also `claude-desktop`, `vscode`) |
| `skill install\|remove AGENT` | Standing instructions to use the MCP tool (also `agents`, `all`) |

### Text tools

| Command | What it is for |
| --- | --- |
| `scan [FILE]` | Find secrets (`--json`, `--scope`, `--countries`); exits 1 if any are found |
| `sanitize [FILE]` | Print the text with every secret replaced by a placeholder |
| `scrub [FILE]` | Replace only registered secret values in stored text, leaving the rest untouched |
| `display --session S [FILE]` | Display-only restoration of reversible aliases (`--project P` optional) |

### Broker

| Command | What it is for |
| --- | --- |
| `exec [--session S] [--env NAME=VALUE]... -- CMD...` | Run a command with placeholders restored inside it only; output sanitized |
| `approvals list\|approve ID\|deny ID` | Decide `human_only` restore requests |

### Processes

| Command | What it is for |
| --- | --- |
| `serve daemon` | The long-lived process that holds your secrets (it also finds personal data) |
| `serve gateway [--port N]` | The provider gateway |
| `serve egress [--port N] [--allow HOST]...` | The egress proxy |
| `serve dashboard [--port N] [--no-open]` | The local dashboard (default port 8666) |
| `serve mcp` | The MCP server on stdio (an agent starts it) |
| `service install\|uninstall\|status` | Start the daemon at login or boot |
| `dashboard reset-password` | Reset the dashboard password from two lines on stdin |

### Maintenance

| Command | What it is for |
| --- | --- |
| `update [--check] [--version TAG] [--base-url URL] [--dest PATH] [--restart]` | Checksum-verified self-update from a GitHub release (Linux only); a new binary that does not run is rolled back, and `--restart` restarts the daemon service |

`--home DIR` (or `$VEILBRIDGE_HOME`, default `~/.veilbridge`) is where the daemon keeps its key, vault and socket. `AGENT` is one of the seven IDs; `mcp` also takes `claude-desktop` and `vscode`, `skill` also `agents` and `all`. `run` also takes any other program, whose environment it scrubs.

```text
Exit codes: 0 success
            1 scan found secrets, or hooks check/doctor found a problem
            2 any error (including run refusing to start)
            3 run stopped the agent because its hooks changed
```

Secrets cannot be restored from the command line; there is no `restore` command on purpose. `veilbridge display` is display-only, and `veilbridge scrub` replaces only registered secret values in a file or standard input; `veilbridge run` scrubs recent transcript files after the agent exits. `run` and `shell` share their flags: `-h` shows the everyday ones, `--help` every flag grouped by purpose, and `--strict` is the same as `strict = "required"` for one run.

## Dashboard

A loopback-only local console on `http://127.0.0.1:8666`: `veilbridge serve dashboard` (opens a browser) or one per `veilbridge run` (`--no-dashboard` turns it off). One local account protects it; sessions expire after 15 minutes idle or 8 hours absolute, cookie writes need the per-session `X-VB-CSRF` header, and a foreign `Host` is refused (DNS-rebinding guard). Pages: Overview, Secrets, Policies, Agents, Activity, Sessions, Approvals, Playground, Audit, Status, Doctor, Settings. `veilbridge dashboard reset-password` resets the password from stdin. Managed hooks cannot be overridden from user level, and display-only restoration is the user's policy.

Details: [web/README.md](web/README.md) · [docs/policy.md](docs/policy.md).

## Configuration

`--home DIR` (or `$VEILBRIDGE_HOME`, default `~/.veilbridge`) sets where the daemon keeps its state; the folder is private to you (0700).

| Path | What it is |
| --- | --- |
| `~/.veilbridge/root.key` | Vault root key (0600). A file, not the OS keychain; Landlock seals it and the vault from an agent on Linux |
| `~/.veilbridge/vault.db` | Encrypted vault: sealed originals, per-session aliases, revocations, key versions (SQLite WAL) |
| `~/.veilbridge/daemon.sock` | Private Unix socket for the CLI and hooks (peer-credential checked) |
| `~/.veilbridge/denials.log` | Every hook refusal: agent, event, reason by kind, never a value |
| `~/.veilbridge/display-policy.toml` | User-owned display policy (0600); invalid or not-private means `never` |
| `~/.veilbridge/policy.toml` | User policy layer (every key enforced; private and sealed) |
| `<project>/.veilbridge.toml` | Project policy layer (shown, never enforced; agent-writable) |
| `/etc/veilbridge/policy.d/*.toml` | Managed policy layer (every key enforced; root-owned, later files win) |
| `~/.veilbridge/dashboard-account.json` | Dashboard account (Argon2 password hash, mode 0600) |

Environment: `VEILBRIDGE_HOME` (daemon home), `VEILBRIDGE_SESSION` (set by `veilbridge run` for broker `exec`), `VEILBRIDGE_APPROVAL_TIMEOUT_SECS` (default 120 s), and for the installer `VEILBRIDGE_VERSION`, `VEILBRIDGE_PREFIX` and `VEILBRIDGE_BASE_URL` (also read by `veilbridge update`).

| Key | Values | Effect |
| --- | --- | --- |
| `mode` | `policy`, `human_only` | Restore aliases automatically, or ask for approval |
| `strict` | `off`, `preferred`, `required` | What the launcher demands of hooks and sealing |
| `restore_in_responses` | `never`, `display_only` | Whether reversible values may be shown on screen |
| `providers_allow` | list | Restrict the gateway to those provider routes |
| `egress_allow` | list | Replace the agent's default egress hosts |
| `classes.<name>` | `use_only`, `reversible`, `redact` | Override a value's class (`*` wildcards) |

All keys are enforced from the user and managed layers only; the project file is shown but never enforced. [docs/policy.md](docs/policy.md) has the details.

## Evidence

The canary harness plants eight fake secrets in eight places and runs each agent through scripted scenarios against a local capture endpoint instead of the real provider. Reports hold canary IDs, offsets and counts only, never captured bytes. `--protect` adds the daemon and hooks, `--gateway` and `--launch` cover those paths.

| Test | What it showed |
| --- | --- |
| User-level hooks, agent switches them off | Everything leaked (Claude Code, Codex, Gemini CLI) |
| The same attack against a managed install | Held (all seven; OpenCode 1.x `--pure` still leaks) |
| Daemon killed before the agent starts | Every prompt and tool call refused |
| Launcher alone, no hooks | Closed the inherited-environment path only |
| MCP `read_file` | `OPENAI_API_KEY=<S1>` for a `.env` |
| Gateway only, no hooks | Model-bound paths clean; shell egress leaked |
| Hooks + gateway + egress through `veilbridge run` | All 12 scenarios clean or blocked (Claude Code) |

Two of the clean results rest on narrow rules: a key split over adjacent string literals is joined and recognized, and a shell command that sends a credential file with `curl` is denied. Neither is general network control.

This is a statement about these tests, not a guarantee. Full details: [docs/agents.md](docs/agents.md) · [harness/README.md](harness/README.md) · [EVIDENCE.md](EVIDENCE.md).

## Limits

- **Egress protection is proxy- and rule-based, not OS-level:** a process that ignores proxy variables, uses a raw IP or tunnels DNS bypasses it, and an upload hidden in a script is not caught. ([full text](docs/limits.md))
- **Policy limits:** a project policy file is never enforced, `human_only` approvals expire, and `strict = "required"` refuses gateway-less targets such as Cursor. ([full text](docs/limits.md))
- **Cursor's pasted prompt:** without the launcher, a secret typed into an interactive prompt reaches Cursor's backend before any hook; `veilbridge run cursor` blocks a command-line prompt (S01). ([full text](docs/limits.md))
- **Desktop apps, macOS and Windows runtime are untested:** the code builds for Windows, but the daemon and hooks do not run there yet. ([full text](docs/limits.md))
- **User-level hooks can be switched off by the agent** on Claude Code, Codex and Gemini CLI, and probably elsewhere; a system-wide install prevents it where the agent has a system layer. ([full text](docs/limits.md))
- **Only registered or recognizable secrets:** an unknown secret that looks like nothing in particular may pass; the strong-context detectors are heuristics and can false-positive. ([full text](docs/limits.md))
- **Display-only restoration is narrow:** it applies only to reversible session aliases, under the display policy, and never restores secrets or redactions. ([full text](docs/limits.md))
- **Transcripts on disk** may still hold what the agent saw; the at-exit scrub is cleanup only, not prevention. ([full text](docs/limits.md))
- **Same-user trust (accepted boundary):** any process running as you can use the daemon; the root key is a file, not the OS keychain, with no privilege separation. ([full text](docs/limits.md))
- **The dashboard is a single-account local console (accepted boundary):** loopback only, sessions in memory, not multi-user or remote. ([full text](docs/limits.md))

## How it is built

| Piece | What it does |
| --- | --- |
| [`veilbridge`](crates/veilbridge/README.md) | The command above: daemon client, CLI, hooks for each agent, launcher, gateway, egress proxy, embedded dashboard, MCP server |
| [`vb-core`](crates/vb-core/README.md), [`vb-ipc`](crates/vb-ipc/README.md) | The daemon's brain (sanitize, display, broker, policy store, sessions) and the private socket protocol it speaks |
| [`vb-detect`](crates/vb-detect/README.md) | Finds secrets in text: values you hold in every encoding, provider key formats, private-key blocks, high-entropy values next to a name like `token`, and personal data |
| [`vb-vault`](crates/vb-vault/README.md) | Encrypted token store with per-session placeholders, revocation and key rotation |
| [`vb-registry`](crates/vb-registry/README.md) | Finds the secrets a machine already holds and decides which values are really secrets |
| [`vb-harness`](harness/README.md), `vb-canary` | Runs real agents against planted fake secrets and reports what reached the model |
| [`web`](web/README.md) | The dashboard console (Vite + React + TypeScript), built into `web/dist` and embedded in the binary |

Speed, in a release build on one aarch64 Linux container (2026-12-20): the detection engine scans 100 KB in 0.6-1.0 ms at p99 with 50 to 10,000 known secrets, and in 5.2 ms at p99 with personal-data detection on (50 secrets), as the daemon runs it; it finds every known secret in every encoding it checks. A hook process costs 0.7-1.1 ms at p50 and 2.3-5.0 ms at p99; the daemon sanitizes a 7 KB text in about 0.27 ms at p50 (p99 0.3-0.5 ms).

## Development and testing

Everything builds and tests in Docker, so nothing needs a local Rust toolchain; [CONTRIBUTING.md](CONTRIBUTING.md) has the scoped test and clippy commands. Run the workspace test suite:

```sh
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c 'apt-get update -qq && apt-get install -y -qq git curl && cargo test --workspace'
```

The web dashboard is built and tested separately as described in [web/README.md](web/README.md) (`web/dist` is embedded by `crates/veilbridge/build.rs`).

Measure an agent (this starts a real agent with its permission prompts bypassed, so use a container). Add `--protect /usr/local/bin/veilbridge` to measure it with Veilbridge in place:

```sh
docker build -f harness/Dockerfile -t vb-harness .
docker run --rm -e ANTHROPIC_API_KEY=sk-ant-dummy-not-a-real-key -v "$PWD/out:/out" vb-harness run --agent claude-code --out /out
```

The harness plants fake secrets in a scratch project, points the agent at a local capture endpoint instead of the real provider, and writes a report of every canary that got out. The default mode needs no real API key. See [the harness README](harness/README.md).

<details>
<summary>Use the libraries from Rust</summary>

Not on crates.io; depend on them by path or from git. The detection engine:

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

</details>

## License

Veilbridge is released under the Apache License 2.0 (see `LICENSE`). Contributions are accepted under the same license.
