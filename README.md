<div align="center">

# Veilbridge

**A local privacy boundary for AI coding agents.**
Swap secrets for placeholders before they reach the model.

[Install](#install) · [How it works](#how-it-works) · [Agents](#agents) · [Commands](#commands) · [Limits](#limits) · [Evidence](#evidence) · [Docs](docs/policy.md)

</div>

> [!WARNING]
> **Early development - `v0.8.4`. Do not rely on it with real secrets yet.**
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

The installer puts `veilbridge` in `~/.veilbridge/bin` (`VEILBRIDGE_PREFIX` overrides) and adds that absolute path to PATH in the shell files it finds (zsh, bash, fish), then prints the command to reload your shell. Linux x86_64/aarch64 downloads the release binary and verifies its SHA-256 checksum against `SHASUMS256.txt`; on macOS it builds the same source instead (needs Rust and git). It is also served at https://veilbridge.seri.my.id/install.sh. Pre-releases must be pinned with `VEILBRIDGE_VERSION`; `v0.8.4` is the current stable release.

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

At a glance - **stops** prompts, mentioned files and tool calls that hold a secret; **rewrites** tool results and whole model requests to placeholders; **fails closed** when the daemon is down.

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

Every command has the form `veilbridge <command> [--home DIR]`. `--home` (or `$VEILBRIDGE_HOME`, default `~/.veilbridge`) is where the daemon keeps its key, vault and socket. `veilbridge --help` groups the commands by purpose.

`AGENT` is `claude-code`, `codex`, `gemini-cli`, `copilot-cli`, `opencode`, `omp` or `cursor`. The aliases `claude`, `gemini`, `copilot` and `cursor-agent` resolve to those ids. Secret values are always read from standard input, never from the command line. The per-agent hook layout is in [docs/agents.md](docs/agents.md); the complete reference is the [crate README](crates/veilbridge/README.md).

### Set up and check

| Command | What it does |
| --- | --- |
| `doctor` | Checks home folder permissions, the daemon, the boot service and every agent's hooks, and prints the command that fixes each problem. Exits 1 on a failure |
| `status [--json]` | A fast, read-only snapshot: daemon, boot service, dashboard, vault counts, sessions, policy state, pending approvals, recent refusals and each agent's hook state. `--json` prints one object with `"schema": 1`. It never starts or repairs anything; `doctor` does that |
| `hooks install AGENT` | Installs the hooks into the agent's settings. Merged, idempotent, backed up once. `--config-dir DIR` picks another folder and exports it to the agent in its own variable, so the agent reads the same one. `--managed` (as root) installs them system-wide so the agent cannot switch them off, with `--system-dir`/`--managed-dir` choosing where |
| `hooks uninstall AGENT` | Removes exactly the hooks it added (`--managed` for the system-wide ones), plus its backup and an emptied settings file; on a terminal it asks first whether to keep them |
| `hooks check AGENT` | Checks the hooks are installed, intact and not switched off. Exits 1 if not |
| `service install\|uninstall\|status` | Starts the daemon at login or boot: a systemd user service on Linux, a launchd agent on macOS. `--no-activate` writes the file and stops; `--dir DIR` writes it elsewhere |
| `update [--check] [--version TAG] [--base-url URL] [--dest PATH] [--restart]` | Replaces the binary with a published release, checksum-verified against `SHASUMS256.txt`. Published for Linux x86_64/aarch64; on macOS install from source instead. See the flags below |
| `uninstall` | Removes Veilbridge from every agent on this machine - the hooks, the MCP registration and the skill - asking first (on a terminal) whether to keep the agents' settings files and backups. The daemon, its boot service and your secrets in the home folder are left alone |

**`update` flags**

| Flag | Effect |
| --- | --- |
| `--check` | Downloads and verifies the release, prints the available version and changes nothing |
| `--version TAG` | Pins a tag. Pre-releases must be named. `VEILBRIDGE_VERSION` is used when absent |
| `--base-url URL` | Selects a mirror (or set `VEILBRIDGE_BASE_URL`) |
| `--dest PATH` | Installs elsewhere. Default is the running executable; it compares against the destination's own version when that holds a runnable binary |
| `--restart` | Restarts the installed daemon service after updating |

The old binary is kept until the new one is proven to run in place, so a bad release is rolled back. A running daemon or dashboard keeps the old version until restarted.


### Manage secrets

| Command | What it does |
| --- | --- |
| `secret import FILE...` | Reads credential files (`.env`, `.npmrc`, `.pypirc`, AWS, Docker, Kubernetes, git, Terraform) and records their secrets |
| `secret add NAME [--class use_only\|reversible\|redact]` | Adds one secret. The value comes from standard input, so it stays out of your shell history and the process list |
| `secret list` | Lists the secrets and where each came from. Values are never shown |
| `secret remove NAME` | Removes a registered secret (its registry entry and vault token). An unknown name is an error |
| `secret discover [DIR] [--include-home]` | Lists credential files without reading them. `--include-home` also looks in your home folder |

Add one by hand:

```sh
printf %s "$OPENAI_API_KEY" | veilbridge secret add OPENAI_API_KEY
```

### Run an agent protected

| Command | What it does |
| --- | --- |
| `run AGENT [-- ARGS]` | Checks the hooks, starts the agent with credentials removed from its environment, starts the gateway, egress proxy and dashboard for the run where the agent supports them, re-checks the hooks while it runs, and scrubs registered secrets from recent transcripts after it exits |
| `shell` | The same environment scrubbing for a shell, for agents Veilbridge has no hooks for. `--no-dashboard` and `--no-gateway` turn those off |
| `mcp install AGENT` / `mcp remove AGENT` | Registers or removes the MCP server; `remove` leaves its file exactly as it was. Also accepts `claude-desktop` and `vscode`, whose registration is written but whose apps are unmeasured |
| `skill install AGENT` / `skill remove AGENT` | Tells an agent to use the MCP tool for files that may hold credentials. `AGENT` may also be `agents` (the shared `~/.agents` folder) or `all`. Optional: hooks enforce, this only saves wasted turns |

`run` takes the same agent ids and aliases, and also any other program, whose environment it scrubs but whose hooks it cannot check.

#### What `run` does, in order

1. **Checks the hooks.** They must be installed, unchanged and not switched off. If not, it refuses to start and says how to fix it.
2. **Starts the daemon** if it is not running, and stops it afterwards if it started it.
3. **Scrubs the environment.** Credential-looking variables are registered with the daemon and replaced by a placeholder such as `<S1>`. The agent's own provider credentials (for example `ANTHROPIC_*` for Claude Code) are left alone, because it cannot reach its model without them.
4. **Watches while it runs.** If the hooks change, it stops the agent's whole process group and exits 3.
5. **Scrubs transcripts after exit.** Registered secret values in the agent's known plain-text transcript folders are replaced. This is cleanup only: in-flight content is not prevented.

A prompt given on the command line (`claude -p "..."`, `codex exec "..."`) goes to the model's backend before any hook can see it, so one that holds a secret stops the launch (exit 2, nothing sent).

**`run` flags**

| Flag | Effect |
| --- | --- |
| `--dry-run` | Lists what would be scrubbed, by name and never by value |
| `--keep NAME` | Keeps one more variable instead of scrubbing it |
| `--remove` | Drops credential variables instead of replacing them with placeholders |
| `--keep-daemon` | Leaves the daemon running after the agent exits |
| `--check-secs N` | How often to re-check the hooks while the agent runs |
| `--require-managed` | Refuses user-level hooks |
| `--require-seal` | Refuses to start when file sealing is unavailable |
| `--no-landlock` | Turns off Landlock file sealing (Linux) |
| `--strict` | Same as `strict = "required"` in the policy for this run: managed hooks, a gateway-mediated and file-sealed run |
| `--allow-unprotected` | Starts even if the hooks are missing or switched off |
| `--no-gateway` | Does not start the provider gateway |
| `--no-dashboard` | Does not start the per-run dashboard |
| `--egress-allow HOST` | Adds a host to the egress allowlist |

`run` also refuses an agent flag that would strip Veilbridge's plugin: `--pure` for OpenCode and `--no-extensions` for oh-my-pi. `--help` groups the flags by purpose (Environment, Protection, Services, Locations, Tuning); `-h` shows the everyday ones.


### Inspect and clean text

| Command | What it does |
| --- | --- |
| `scan [FILE]` | Finds secrets in a file or standard input. Exits 1 if any are found, so it works in CI. `--json` for machine output; `--scope` and `--countries` filter regional personal data |
| `sanitize [FILE]` | Prints the text with every secret replaced by a placeholder. `--session NAME` picks the session |
| `scrub [--project P] [--session S] [FILE]` | Replaces only registered secret values (raw and known encodings) with placeholders. Pattern and personal-data detectors do not run, so ordinary text is untouched |
| `display [--project P] --session S [FILE]` | Display-only restoration: shows reversible session aliases as originals, only when the effective display policy is `display_only`. Secrets and redactions are never restored. **Never feed its output back into an agent** |

There is no `restore` command for agents, on purpose.

### Run a command with real secrets

| Command | What it does |
| --- | --- |
| `exec [--session S] [--env NAME=VALUE]... -- CMD...` | Resolves placeholder arguments and environment (`<S1>`, `$VB{<S1>}`) to the real secret only inside the child process; output returns sanitized. Under `mode = "human_only"` it requests approval and waits up to `VEILBRIDGE_APPROVAL_TIMEOUT_SECS` (default 120 s). Timeout, deny or expiry runs nothing |
| `approvals list\|approve ID\|deny ID` | Lists `human_only` requests and decides them. Shows the command as submitted and environment variable names only, never secret values |

### Servers

`run` starts these for you. Run them by hand only when you need to.

| Command | What it does |
| --- | --- |
| `serve daemon` | The long-lived process that holds your secrets and finds personal data. Stop it with Ctrl-C or SIGTERM |
| `serve dashboard [--port N] [--no-open]` | The loopback-only web console and its API (default port 8666). Prints a one-time launch URL and a separate API bearer token. `--no-open` skips the browser |
| `dashboard reset-password` | Resets the dashboard password. Read twice from standard input. An existing account is required, and sessions end when the dashboard restarts |
| `serve gateway [--port N] [--upstream-anthropic URL] [--upstream-openai URL] [--upstream-google URL]` | The provider gateway: sanitizes whole model requests, then forwards them upstream |
| `serve egress [--port N] [--allow HOST]...` | The egress proxy: only allowlisted hosts are reachable and plain-HTTP bodies are scanned |
| `serve mcp` | The MCP server. The agent starts it |
| `hook AGENT [EVENT]` | What an agent runs on each event. You do not call it yourself. Refusals are appended to `denials.log` in the home folder, which is where to look when an agent shows only a bare error |

`veilbridge hook` is not for humans: it answers in each agent's own protocol, an allow or a block (a JSON decision or exit 2, depending on the agent).

### Environment variables

| Variable | Used for |
| --- | --- |
| `VEILBRIDGE_HOME` | Daemon home folder (default `~/.veilbridge`) |
| `VEILBRIDGE_SESSION` | Set by `run` for broker `exec` |
| `VEILBRIDGE_APPROVAL_TIMEOUT_SECS` | How long `exec` waits for an approval (default 120) |
| `VEILBRIDGE_VERSION` | Release tag for the installer and `update` (default latest) |
| `VEILBRIDGE_PREFIX` | Installer folder (default `~/.veilbridge/bin`) |
| `VEILBRIDGE_BASE_URL` | Mirror URL for the installer and `update` |
| `VEILBRIDGE_SYSTEM_DIR` | System hook folder the checks read (default per agent, `/etc/...`; for tests and packaging) |
| `VEILBRIDGE_MANAGED_DIR` | System-wide hook program folder (default `/opt/veilbridge/managed`) |

## Dashboard

A loopback-only console on `http://127.0.0.1:8666` (`veilbridge serve dashboard`, or one per run): Overview, Secrets, Policies, Agents, Activity, Sessions, Approvals, Playground, Audit, Status, Doctor, Settings. One local account protects it; sessions expire after 15 minutes idle or 8 hours absolute, writes need the per-session CSRF header, and a foreign `Host` is refused. Managed hooks cannot be overridden from user level; display-only restoration is your policy. Details: [web/README.md](web/README.md) · [docs/policy.md](docs/policy.md).

## Configuration

`--home DIR` (or `$VEILBRIDGE_HOME`, default `~/.veilbridge`, private 0700) holds the daemon's state.

**Files**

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

Environment: `VEILBRIDGE_HOME`, `VEILBRIDGE_SESSION`, `VEILBRIDGE_APPROVAL_TIMEOUT_SECS` (default 120 s), and for the installer `VEILBRIDGE_VERSION`, `VEILBRIDGE_PREFIX`, `VEILBRIDGE_BASE_URL` (also read by `veilbridge update`), plus `VEILBRIDGE_SYSTEM_DIR` and `VEILBRIDGE_MANAGED_DIR` to point the integrity checks at other folders.

**Policy keys**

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
- **Desktop apps and Windows runtime are untested:** the code builds for Windows, but the daemon and hooks do not run there yet. macOS runs the CLI, daemon, hooks and dashboard (tested 2026-12-21 on aarch64), but there is no measured agent baseline for it.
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
