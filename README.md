# Veilbridge

A local privacy boundary for AI coding agents. The idea: replace secrets and personal data with tokens before they reach the model, and restore them only inside authorized local operations, so the agent can work with realistic data without ever holding the originals.

> **Status: early development. Veilbridge does not protect anything yet.** There is no daemon, no hook, no gateway and no CLI to install. What exists is the specification, a measurement harness, and two library crates that the daemon will be built from. Don't rely on this repository to keep a secret out of a model.

## What is here

| Part | State |
| --- | --- |
| [Specification v1.3](docs/spec/) | Written and reviewed against vendor documentation. 20 section files, from the threat model to the roadmap |
| [M0 canary harness](harness/README.md) (`vb-harness`, `vb-canary`) | Built. Runs an unprotected agent through one task per leak path and records what reaches the model provider. Baselines for 6 agent builds on Linux; none yet on macOS or Windows |
| [Detection engine](crates/vb-detect/README.md) (`vb-detect`) | Built and measured against the spec's quality targets: known values in every encoding, provider-key patterns, private-key blocks, entropy near a keyword |
| [Vault and token store](crates/vb-vault/README.md) (`vb-vault`) | Built: SQLite with encrypted envelopes, 128-bit tokens, per-session aliases that resolve only for their own session |
| Daemon, local IPC, CLI | Not built |
| Hooks, MCP tools, gateway, strict-mode launcher, dashboard | Not built |
| OS keychain integration, secret discovery registry | Not built |

The [roadmap](docs/spec/17-roadmap.md) lists the milestones and the gate each one must pass. M0 (measure) is partly done and M1 (the core) is in progress.

## What the baselines found

The harness runs each agent with no protection and plants fake secrets for it to find. Every agent measured leaked canaries to the model provider on most paths:

| Agent | Scenarios that leaked |
| --- | --- |
| Claude Code 2.1.346 | 10 of 11 |
| Copilot CLI 1.0.125 (bring your own key) | 9 of 11 |
| OpenCode 1.19.6 and 2.5.1 | 8 of 9 each |
| Codex 0.177.4 | 7 of 11 |
| Gemini CLI 0.73.0 | 6 of 11 |
| Cursor CLI | Not measurable without a real Cursor session |

Some agents also contact hosts outside the model endpoint that a gateway would not see (telemetry, update checks). Each result, with its limits, is in [harness/baselines](harness/baselines/). These are measurements of the agents, not of Veilbridge.

## Repository layout

```
docs/          the specification (docs/spec), a review of v1.2, and the docs index
harness/       agent and scenario definitions, a Dockerfile for baselines, saved baseline reports
crates/
  vb-canary/   fake-secret generation and leak scanning
  vb-harness/  the baseline runner: capture endpoint, egress proxy, scenarios
  vb-detect/   the detection engine
  vb-vault/    the vault and token store
```

## Building and testing

Everything runs in Docker, with no Rust toolchain needed on your machine:

```bash
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c 'apt-get update -qq && apt-get install -y -qq git curl && cargo test --workspace'
```

The workspace has 81 tests, and clippy reports no warnings. The code also type-checks for `x86_64-pc-windows-gnu`, but it has not been run on Windows or tested on macOS. It builds with a normal Rust toolchain too (`cargo test --workspace`).

**Be careful with the harness.** It starts real coding agents with their permission prompts bypassed and tells them to read and send secrets. The secrets are fake, but the agent can run any command. Run baselines in a container, a VM or a separate OS user, never as yourself. See [harness/README.md](harness/README.md).

## Documentation

- [docs/README.md](docs/README.md): the documentation index
- [docs/spec/](docs/spec/): the specification, one file per section
- [docs/reviews/spec-review-v1.2.md](docs/reviews/spec-review-v1.2.md): the evidence review that produced v1.3

## License and contributions

This repository has no license file yet, and it is not currently set up for outside contributions.
