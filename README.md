<div align="center">

# Veilbridge

**A local privacy boundary for AI coding agents.**
Swap secrets for tokens before they reach the model. Restore them only inside authorized local operations.

[Overview](#what-it-is) · [What works today](#what-works-today) · [Quick start](#quick-start) · [Measured results](#what-the-baselines-found) · [Roadmap](#roadmap)

</div>

> [!WARNING]
> **Early development. Veilbridge does not protect anything yet.** There is no daemon, hook, gateway or CLI to install. Today this repository holds a detection engine, an encrypted token vault, and a harness that measures how much real coding agents leak. Do not rely on it to keep a secret away from a model.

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
| [`vb-harness`](harness/README.md) | Runs real coding agents with no protection against planted fake secrets and reports what reached the model | Built, with baselines |
| Daemon, local IPC, CLI | The long-running service and its commands | Not built |
| Agent hooks, MCP tools, gateway, strict-mode launcher | The ways of getting Veilbridge between an agent and its model | Not built |
| OS keychain, secret discovery, dashboard | Key storage, finding the secrets on a machine, a local UI | Not built |

**Numbers, in a release build on one Linux container:** the detection engine scans 100 KB in 0.43 ms at p99 with 50 secrets indexed (0.48 ms with 1,000) and finds 100% of the known secrets in every encoding it checks. On 4.1 million lines of real source it raised 0.03 detections per 10,000 lines, all of them credentials written into documentation or test data. The vault resolves an alias in about 8 µs.

## Quick start

> [!NOTE]
> **There is no release yet.** Veilbridge isn't published as a package: nothing on crates.io, no installer, no prebuilt binary. For now you run everything yourself, by hand, through Docker, exactly as shown below. Each step is built to work as written, so nothing needs a local Rust toolchain. Once the project is stable it will be released as a package, and these Docker steps will be replaced by a normal install.

**Run the test suite** (84 tests, including the two code samples below):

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

The harness plants fake secrets in a scratch project, points the agent at a local capture endpoint instead of the real provider, and writes a report of every canary that got out. Agents it can drive: Claude Code, Codex, Gemini CLI, Copilot CLI, OpenCode 1.x and 2.x, and Cursor CLI (blocked, see below). The default mode needs no real API key.

## What the baselines found

With no protection, every agent measured leaked its canaries to the model provider on most paths:

| Agent | Scenarios that leaked |
| --- | --- |
| Claude Code 2.1.346 | 10 of 11 |
| Copilot CLI 1.0.125 (bring your own key) | 9 of 11 |
| OpenCode 1.19.6 | 8 of 9 |
| OpenCode 2.5.1 | 8 of 9 |
| Codex 0.177.4 | 7 of 11 |
| Gemini CLI 0.73.0 | 6 of 11 |
| Cursor CLI 2026.12.10 | Not measurable without a real Cursor session |

Several agents also contact hosts besides their model endpoint (telemetry, update checks) that a gateway alone would not see. Each full report, with its limits, is in [`harness/baselines`](harness/baselines/). These measure the agents, not Veilbridge.

## Roadmap

| Milestone | Scope | State |
| --- | --- | --- |
| M0: Measure | Canary harness and a baseline for each agent on macOS, Linux and Windows | Linux baselines done; macOS and Windows not run |
| M1: Core | Detection, vault, secret discovery, daemon and CLI | Detection and vault built |
| M2: Guard | Hooks and MCP tools that block leaks on each agent | Not started |
| M3: Launch | `veilbridge run` with a scrubbed environment | Not started |
| M4 to M6 | Gateway for the full model request, execution broker, OS-level egress sealing | Not started |

## Repository layout

```
crates/
  vb-detect/    secret detection engine
  vb-vault/     encrypted token store
  vb-canary/    fake-secret generation and leak scanning
  vb-harness/   baseline runner: capture endpoint, egress proxy, scenarios
harness/        agent and scenario definitions, Dockerfile, saved baseline reports
```

Section numbers such as "spec 8.4" in the crate READMEs refer to the project's design specification, which is not part of this repository.

## License

There is no license file yet, so no license is granted.
