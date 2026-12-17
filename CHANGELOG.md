# Changelog

All notable changes to this project are documented here. The format is [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- The daemon: a local secret registry and vault (sealed values, per-session aliases) over a private Unix-socket IPC with peer-credential checks, timeouts and fail-closed handling.
- Secret detection and sanitization: 40 secret and personal-data kinds across 30 regions, every encoding of a known value, and format-valid stand-ins for reversible values.
- Agent hooks for Claude Code, Codex, Gemini CLI, Copilot CLI, Cursor, OpenCode and oh-my-pi, as user-level or managed (system-wide) installs, with integrity checks.
- The provider gateway: sanitizes model requests for Anthropic, OpenAI and Gemini wire formats, streaming and not, and fails closed.
- The execution broker (`veilbridge exec`, the MCP `exec` tool): restores aliases inside one command only and sanitizes its output.
- The egress proxy: host allowlist and plain-HTTP body scanning.
- Landlock file sealing for the daemon's key and vault.
- The MCP server (`veilbridge serve mcp`): `read_file`, `list_secrets` and `exec`.
- Display-only restoration on Claude Code's `MessageDisplay` hook, for projects that opt in.
- `veilbridge run` and `shell`: launch an agent with a scrubbed environment, gateway, egress proxy, and continuous hook checks.
- The canary harness (`vb-harness`) and its committed baselines for measuring what an agent leaks.
