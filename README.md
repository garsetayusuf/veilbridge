<div align="center">

<img src="site/public/icon-192.png" alt="Veilbridge logo" width="112" height="112">

# Veilbridge

**Your AI coding agent sees `<S1>`, not your secret.**

[![CI](https://img.shields.io/github/actions/workflow/status/garsetayusuf/veilbridge/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/garsetayusuf/veilbridge/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/garsetayusuf/veilbridge?style=flat-square&color=22d3ee)](https://github.com/garsetayusuf/veilbridge/releases/latest)
[![License](https://img.shields.io/badge/license-Apache--2.0-22d3ee?style=flat-square)](LICENSE)

[Install](#install) · [How it works](#how-it-works) · [Agents](#agents) · [Commands](#commands) · [Limits](#limits) · [Docs](#documentation)

</div>

<br>

Veilbridge is a local privacy boundary for AI coding agents. It swaps secrets for placeholders before they reach the model.

```diff
- OPENAI_API_KEY=sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP
+ OPENAI_API_KEY=<S1>
```

- **Stops** prompts and tool calls that hold a secret
- **Rewrites** tool results and model requests, where the agent allows it
- **Scrubs** credentials from the agent's environment
- **Fails closed** when its daemon is down

> [!NOTE]
> Early release, tested on Linux and macOS. Published leak counts are from Linux. See [Limits](#limits).

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/garsetayusuf/veilbridge/main/install.sh | sh
```

Then protect your first agent:

```sh
veilbridge doctor                      # check this machine
veilbridge hooks install claude-code   # or another agent
veilbridge secret import .env          # register your secrets
veilbridge run claude-code             # start it, protected
```

<details>
<summary>Platforms and install options</summary>

<br>

Linux and macOS (x86_64, aarch64) download a checksum-verified binary. The Linux binaries need glibc 2.35 or newer.

The default folder is `~/.veilbridge/bin`, added to your PATH. Use `VEILBRIDGE_PREFIX` to change it, or `VEILBRIDGE_VERSION` to pin a release. The installer keeps `~/.veilbridge` private (0700) and installs the boot service so the daemon starts now and at every login.

</details>

## How it works

```mermaid
flowchart LR
    A["Your agent"] --> V["Veilbridge<br/>hooks + gateway"]
    V -->|"placeholders only"| M["Model provider"]
    V <--> D[("Local daemon<br/>encrypted vault")]
```

A small daemon on your machine knows your secrets. Hooks and a gateway ask it before anything is sent. An egress proxy also limits which hosts the agent can reach, where supported.

## Agents

Planted-secret scenarios that leaked, Linux (Docker). Lower is better.

| Agent | Without | With Veilbridge |
| :--- | :---: | :---: |
| Claude Code | 11 / 12 | **0 / 12** |
| Codex | 9 / 10 | **0 / 12** |
| Gemini CLI | 8 / 11 | **0 / 12** |
| Copilot CLI | 10 / 11 | **0 / 11** |
| OpenCode 1.x and 2.x | 10 / 11 | **0 / 12** |
| oh-my-pi | 11 / 12 | **0 / 12** |
| Cursor, through `veilbridge run` | 10 / 11 | **0 / 11** |

Cursor with hooks alone leaks 1 of 11: a pasted prompt. Counts include only scenarios that ran. [Full results](docs/agents.md)

## Commands

| Command | What it does |
| :--- | :--- |
| `run AGENT` | Start an agent with protection |
| `secret add` · `import` · `list` · `remove` | Manage secrets |
| `scan FILE` | Find secrets in a file |
| `status` · `doctor` | Check the setup |
| `serve dashboard` | Open the web console |
| `update` | Update to the latest release (Linux and macOS) |
| `uninstall` | Remove Veilbridge from your agents |

Prefix each with `veilbridge`. [All commands and flags](crates/veilbridge/README.md)

## Limits

- Network protection relies on a proxy and rules, not the OS, so it can be bypassed.
- Only registered or recognizable secrets are caught.
- Cursor without `veilbridge run`, or with `--no-gateway`, receives pasted secrets before any hook can act.
- Windows and desktop apps are untested.

[All limits](docs/limits.md)

## Documentation

[Commands](crates/veilbridge/README.md) · [Policy](docs/policy.md) · [Agents](docs/agents.md) · [Limits](docs/limits.md) · [Evidence](EVIDENCE.md) · [Test harness](harness/README.md)

[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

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
