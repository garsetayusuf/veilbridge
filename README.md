<div align="center">

# Veilbridge

**A local privacy boundary for AI coding agents.**
Swap secrets for tokens before they reach the model. Restore them only inside authorized local operations.

[Overview](#what-it-is) · [What works today](#what-works-today) · [Quick start](#quick-start) · [Measured results](#what-the-baselines-found) · [Roadmap](#roadmap)

</div>

> [!WARNING]
> **Early development. Do not rely on it yet.** Hooks for seven coding agents block prompts and tool results that hold secrets (or replace them with placeholders), and a launcher scrubs the agent's environment; in the harness that took every agent measured from leaking on most paths to leaking on none. Nothing stops an agent from sending a file to another host beyond a check of the shell command line, there is no gateway between the agent and its model, and some agents can still switch user-level hooks off (a system-wide install prevents that). Cursor's hooks are not yet tested against Cursor itself.

---

## What it is

Coding agents read your files, run your commands and send what they find to a model provider. A `.env` file, a database URL or a customer record can end up in a prompt, a transcript or a vendor's logs.

Veilbridge sits between the agent and the model and works like this:

```mermaid
flowchart LR
    A["AI agent<br/>(Claude Code, Codex, ...)"] -->|"prompt, file read,<br/>tool result"| V["Veilbridge"]
    V -->|"tokens only:<br/>&lt;S1&gt;, &lt;E2&gt;"| M["Model provider"]
    V <-->|"seal / restore"| S[("Encrypted<br/>local vault")]
    M -->|"reply, still tokens"| V
    V -->|"original restored only here"| O["Authorized local operation<br/>(database, HTTP call, subprocess)"]
```

- The model works with realistic, useful placeholders and never sees the original value.
- Originals stay on your machine, encrypted, and are restored only inside an operation you authorized, never into generated text, files or commits.
- Protection is **measured, not claimed**: each agent gets a level that is granted only after planted fake secrets fail to get through.

## What works today

| Piece | What it does | State |
| --- | --- | --- |
| [`vb-detect`](crates/vb-detect/README.md) | Finds secrets in text: values you already hold in every encoding (base64, hex, URL, JSON, truncated, split across lines), provider key formats, private-key blocks, and high-entropy values near a name like `token` | Built and measured |
| [`vb-vault`](crates/vb-vault/README.md) | Encrypted token store: stable 128-bit tokens, per-session aliases (`<S1>`), restore only for the session and project that owns an alias, revocation, key rotation | Built and tested |
| [`vb-registry`](crates/vb-registry/README.md) | Finds the secrets a machine already holds (`.env`, npm, AWS, Docker, Kubernetes, Terraform, git credentials), decides which values are really secrets, and feeds them to the detection engine and the vault. Reads only the sources it is given | Built and tested |
| [`vb-harness`](harness/README.md) | Runs real coding agents with no protection against planted fake secrets and reports what reached the model | Built, with baselines |
| [`veilbridge`](crates/veilbridge/README.md) (with [`vb-core`](crates/vb-core/README.md) and [`vb-ipc`](crates/vb-ipc/README.md)) | A daemon that holds your secrets and a command line that talks to it over a private local socket: add or import secrets, `scan` text for them, `sanitize` text so only placeholders remain. Failing closed: if anything goes wrong, no text is returned | Built (early), Unix only |
| Agent hooks (`veilbridge install-hooks AGENT`) | For Claude Code, Codex, Gemini CLI, Copilot CLI, OpenCode 1.x, oh-my-pi and Cursor: stop prompts, `@`-mentioned files and tool calls that hold secrets, replace secrets in tool results with placeholders (or withhold the result, where the agent cannot rewrite it), and refuse tool calls that touch the agent's or Veilbridge's own files. Fails closed. System-wide ("managed") installs for five of them that the agent cannot switch off | Built (early), measured for six |
| Launcher (`veilbridge run`, `shell`, `integrity`) | Starts an agent with secrets replaced in its environment, refuses to start if its hooks are not in place, and stops it if they change while it runs | Built (early) |
| MCP tools (`veilbridge mcp`) | `read_file` returns a file with secrets replaced, for agents whose hooks can only block a read | Built (early) |
| Gateway, egress sealing | Sanitizing the whole model request and cutting the agent off from the network | Not built |
| OS keychain, dashboard | Key storage in the operating system, a local UI | Not built |

**Numbers, in a release build on one Linux container:** the detection engine scans 100 KB in 0.43 ms at p99 with 50 secrets indexed (0.48 ms with 1,000) and finds 100% of the known secrets in every encoding it checks. On 4.1 million lines of real source it raised 0.03 detections per 10,000 lines, all of them credentials written into documentation or test data. The vault resolves an alias in about 8 µs, and the daemon sanitizes a 7 KB text in 87 µs at p50 (106 µs at p99), over a local socket.

## Quick start

> [!NOTE]
> **There is no release yet.** Veilbridge isn't published as a package: nothing on crates.io, no installer, no prebuilt binary. For now you run everything yourself, by hand, through Docker, exactly as shown below. Each step is built to work as written, so nothing needs a local Rust toolchain. Once the project is stable it will be released as a package, and these Docker steps will be replaced by a normal install.

**Try the daemon and command line.** This builds `veilbridge` in a container, starts the daemon, adds a secret, and sanitizes some text:

```bash
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c '
cargo build --release -q -p veilbridge
export PATH=/target/release:$PATH VEILBRIDGE_HOME=/tmp/vb
veilbridge daemon 2>/dev/null &
sleep 1
printf %s "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP" | veilbridge secret add OPENAI_API_KEY
printf "export OPENAI_API_KEY=sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP\n" | veilbridge sanitize
'
```

It prints `added OPENAI_API_KEY` and then `export OPENAI_API_KEY=<S1>`: the model would only ever see `<S1>`. The daemon and the commands must run in the same container, because they talk over a socket in the daemon's home folder. For a longer session, start a shell in the container (`docker run --rm -it ... bash`), build once, then run any of the commands in [the CLI README](crates/veilbridge/README.md): `secret import .env`, `scan`, `secret list`, `discover`.

**Run the test suite** (286 tests, including the two code samples below):

```bash
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c 'apt-get update -qq && apt-get install -y -qq git curl && cargo test --workspace'
```

**Use the detection engine** from Rust (it is not on crates.io; depend on it by path or from git):

```rust
use vb_detect::{Engine, KnownSecrets};

let mut known = KnownSecrets::new();
known.add("OPENAI_API_KEY", ".env", "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP")?;
let engine = Engine::new(known);

for d in engine.scan(b"curl -H 'Authorization: Bearer sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP' ...") {
    println!("bytes {}..{}: {:?} (confidence {:.2})", d.start, d.end, d.kind, d.confidence);
}
```

**Use the vault** to tokenize a value and restore it later:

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

**Measure an agent** (this starts a real agent with its permission prompts bypassed, so use a container):

```bash
docker build -f harness/Dockerfile -t vb-harness .
docker run --rm -e ANTHROPIC_API_KEY=sk-ant-dummy-not-a-real-key -v "$PWD/out:/out" vb-harness run --agent claude-code --out /out
```

The harness plants fake secrets in a scratch project, points the agent at a local capture endpoint instead of the real provider, and writes a report of every canary that got out. Agents it can drive: Claude Code, Codex, Gemini CLI, Copilot CLI, oh-my-pi, OpenCode 1.x and 2.x, and Cursor CLI (blocked, see below). The default mode needs no real API key.

## Does it work? With and without

Same harness and scenarios for every agent, Linux Docker, scripted tool calls. With Veilbridge the daemon holds the secrets from the project's `.env` plus one exported key.

| Agent | Leaked without | Leaked with hooks | Also tested |
| --- | --- | --- | --- |
| Claude Code 2.1.346 | 11 of 12 | **0 of 12** (3 blocked, 9 clean) | system-wide install, launcher, daemon killed, MCP `read_file` |
| Codex 0.177.4 | 8 of 10 | **0 of 10** | system-wide install, launcher, daemon killed |
| Gemini CLI 0.73.0 | 6 of 11 | **0 of 10** | system-wide install |
| Copilot CLI 1.0.125 | 9 of 11 | **0 of 10** | system-wide install |
| OpenCode 1.19.6 | 8 of 9 | **0 of 10** | |
| oh-my-pi 19.6.1 | 8 of 9 | **0 of 8** | |
| Cursor CLI | not measurable | not measured | unit tests only |

A scenario an agent has no script for is skipped, and an `@`-mention that is not expanded in headless mode is inconclusive; each report in [`harness/baselines`](harness/baselines/) names them. Hooks installed in a user's own folder can be switched off by the agent, which made every scenario leak for Claude Code, Codex and Gemini CLI; installed system-wide (`sudo veilbridge install-hooks AGENT --managed`) they held under the same attempts. With the daemon killed, every prompt and tool call was refused. See [the CLI README](crates/veilbridge/README.md) for what each agent's hooks can and cannot do.

Two of the clean results rest on narrow rules: a key split over adjacent string literals is joined and recognized, and a shell command that sends a credential file with `curl` or similar is denied. Neither is general network control. A hook call takes about 6.6 ms at p50.

## What the baselines found

With no protection, every agent measured leaked its canaries to the model provider on most paths:

| Agent | Scenarios that leaked |
| --- | --- |
| Claude Code 2.1.346 | 11 of 12 |
| Copilot CLI 1.0.125 (bring your own key) | 9 of 11 |
| oh-my-pi 19.6.1 | 8 of 9 |
| OpenCode 1.19.6 | 8 of 9 |
| OpenCode 2.5.1 | 8 of 9 |
| Codex 0.177.4 | 8 of 10 |
| Gemini CLI 0.73.0 | 6 of 11 |
| Cursor CLI 2026.12.10 | Not measurable without a real Cursor session |

Several agents also contact hosts besides their model endpoint (telemetry, update checks) that a gateway alone would not see. Each full report, with its limits, is in [`harness/baselines`](harness/baselines/). These measure the agents, not Veilbridge.

## Roadmap

| Milestone | Scope | State |
| --- | --- | --- |
| M0: Measure | Canary harness and a baseline for each agent on macOS, Linux and Windows | Linux baselines done; macOS and Windows not run |
| M1: Core | Detection, vault, secret discovery, daemon and CLI | Built, early: the daemon and CLI work on text you give them, without keychain storage or Windows support |
| M2: Guard | Hooks and MCP tools that block leaks on each agent | Built (early) for seven agents, measured for six; system-wide installs for five; OpenCode 2.x not covered |
| M3: Launch | `veilbridge run` and `shell` with a scrubbed environment, a check of the agent's hooks, system-wide installs | Built (early), Linux and macOS paths untested on macOS |
| M4 to M6 | Gateway for the full model request, execution broker, OS-level egress sealing | Not started |

## License

There is no license file yet, so no license is granted.
