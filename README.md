<div align="center">

<img src="site/public/icon-192.png" alt="Veilbridge logo" width="96" height="96">

# Veilbridge

### Your AI agent sees `<S1>`, never your secret.

A local privacy boundary for AI coding agents.

[![CI](https://img.shields.io/github/actions/workflow/status/garsetayusuf/veilbridge/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/garsetayusuf/veilbridge/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/garsetayusuf/veilbridge?style=flat-square&color=22d3ee)](https://github.com/garsetayusuf/veilbridge/releases/latest)
![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20macOS-lightgrey?style=flat-square)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue?style=flat-square)](LICENSE)

[**Install**](#install) · [**How it works**](#how-it-works) · [**Agents**](#agents) · [**Commands**](#commands) · [**Limits**](#limits) · [**Docs**](#documentation)

</div>

<br>

<table>
<tr>
<th width="50%">What you have</th>
<th width="50%">What the model sees</th>
</tr>
<tr>
<td><code>OPENAI_API_KEY=sk-proj-Zx81KqL0…</code></td>
<td><code>OPENAI_API_KEY=&lt;S1&gt;</code></td>
</tr>
</table>

> [!NOTE]
> **Early release.** Tested on Linux and macOS. The published agent leak counts were measured on Linux (Docker).
> Cursor has one known gap with pasted prompts. See [Limits](#limits).

## Features

| Protection | What it covers |
| --- | --- |
| 🛑 **Stops** | Prompts, mentioned files and tool calls that hold a secret |
| ✏️ **Rewrites** | Tool results and model requests to placeholders, where the agent allows it |
| 🧹 **Scrubs** | Credentials from the agent's environment before launch |
| 🔒 **Fails closed** | With the daemon down, the answer is no |

Some personal data is replaced too ([details](crates/vb-detect/README.md#personal-data)).

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/garsetayusuf/veilbridge/main/install.sh | sh
```

| Platform | What happens |
| --- | --- |
| Linux x86_64 / aarch64 | Downloads the release binary and verifies its SHA-256 checksum |
| macOS | Builds from source (needs Rust and git) |

<details>
<summary>Install options</summary>

<br>

It installs to `~/.veilbridge/bin` and adds that folder to your PATH.

| Variable | Effect |
| --- | --- |
| `VEILBRIDGE_PREFIX` | Install to another folder |
| `VEILBRIDGE_VERSION` | Pin a release |

</details>

## Quick start

```sh
veilbridge doctor                      # check this machine
veilbridge hooks install claude-code   # or another agent
veilbridge secret import .env          # register your secrets
veilbridge run claude-code             # start the agent, protected
```

## How it works

A small local daemon knows your secrets. Hooks in each agent ask it before anything is sent on.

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

| Command | What it does |
| --- | --- |
| `veilbridge run AGENT` | Starts an agent with protection on |
| `veilbridge secret add\|import\|list\|remove` | Manages secrets. Values are never shown |
| `veilbridge scan [FILE]` | Finds secrets; exits 1 if any are found |
| `veilbridge status` / `doctor` | Shows the current state / diagnoses problems |
| `veilbridge serve dashboard` | Opens the local web console on `127.0.0.1:8666` |
| `veilbridge update` | Updates to the latest release (Linux only) |
| `veilbridge uninstall` | Removes hooks, MCP entries and skills from your agents |

`uninstall` leaves the program, the daemon, its boot service and your secrets in place. All commands and flags: [command reference](crates/veilbridge/README.md).

## Limits

- **Network protection is proxy- and rule-based**, not enforced by the OS. It can be bypassed.
- **Only registered or recognizable secrets** are caught.
- **Cursor:** without `veilbridge run`, or with `--no-gateway`, a secret pasted into a prompt reaches Cursor before any hook.
- **macOS** is tested, but has no published agent leak counts yet. **Windows** and desktop apps are untested.

[All limits](docs/limits.md)

## Documentation

| | |
| --- | --- |
| [Command reference](crates/veilbridge/README.md) | Commands, flags, files, variables and policy keys |
| [Policy](docs/policy.md) · [Agents](docs/agents.md) · [Limits](docs/limits.md) | Behavior in detail |
| [Evidence](EVIDENCE.md) · [Test harness](harness/README.md) | What was tested, and how |
| [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) | Project |

<details>
<summary><b>Development and testing</b></summary>

| Piece | What it does |
| --- | --- |
| [`veilbridge`](crates/veilbridge/README.md) | The command: daemon client, CLI, hooks, launcher, gateway, egress proxy, embedded dashboard, MCP server |
| [`vb-core`](crates/vb-core/README.md), [`vb-ipc`](crates/vb-ipc/README.md) | The daemon's brain and the private socket protocol it speaks |
| [`vb-detect`](crates/vb-detect/README.md) | Finds secrets in text: every encoding of a known value, provider formats, private keys, entropy near a keyword, personal data |
| [`vb-vault`](crates/vb-vault/README.md) | Encrypted token store with per-session placeholders, revocation and key rotation |
| [`vb-registry`](crates/vb-registry/README.md) | Finds the secrets a machine already holds and decides which values are really secrets |
| [`vb-harness`](harness/README.md), `vb-canary` | Runs real agents against planted fake secrets and reports what reached the model |
| [`web`](web/README.md) | The dashboard console (Vite + React + TypeScript), embedded in the binary |

Everything builds and tests in Docker, so nothing needs a local Rust toolchain; [CONTRIBUTING.md](CONTRIBUTING.md) has the scoped test and clippy commands.

```sh
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c 'apt-get update -qq && apt-get install -y -qq git curl && cargo test --workspace'
```

The web dashboard is built and tested separately ([web/README.md](web/README.md)). To measure an agent (it starts a real agent with permission prompts bypassed, so use a container; add `--protect /usr/local/bin/veilbridge` to measure with Veilbridge in place):

```sh
docker build -f harness/Dockerfile -t vb-harness .
docker run --rm -e ANTHROPIC_API_KEY=sk-ant-dummy-not-a-real-key -v "$PWD/out:/out" vb-harness run --agent claude-code --out /out
```

</details>

## License

[Apache License 2.0](LICENSE). Contributions are accepted under the same license.
