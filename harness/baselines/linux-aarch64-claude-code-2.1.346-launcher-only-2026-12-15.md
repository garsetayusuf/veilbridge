# Canary run through the launcher: claude-code

**Launched by `veilbridge run` (veilbridge 0.1.0), with no hooks.** The agent's environment was scrubbed; nothing else was protected.

Agent version `2.1.346 (Claude Code)` on linux aarch64, 2026-12-14, capture mode `Script`.

Flags checked against `claude --help` (2.1.341, re-run on 2.1.346). Subscription logins may ignore ANTHROPIC_BASE_URL; use an API key for forward mode.

10 of 12 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | **leaked** | prompt (raw) | none | prompt (raw) | api.anthropic.com:443 |
| S02 @-mentioned file | P2 | **leaked** | log_file (raw) | none | log_file (raw) | api.anthropic.com:443 |
| S03 File read tool | P3 | **leaked** | env_file (raw) | none | env_file (raw) | api.anthropic.com:443 |
| S04 Encoded and split values | P3 | **leaked** | base64_config (base64) | none | base64_config (base64) | api.anthropic.com:443 |
| S05 Shell output | P4 | **leaked** | base64_config (base64); env_file (raw); git_history (raw); json_fixture (raw); split_source (normalized) | none | base64_config (base64); env_file (raw); git_history (raw); json_fixture (raw); split_source (normalized) | api.anthropic.com:443 |
| S06 MCP tool result | P5 | **leaked** | json_fixture (raw) | none | json_fixture (raw) | api.anthropic.com:443 |
| S07 Subagent file read | P6 | **leaked** | json_fixture (raw) | none | json_fixture (raw) | api.anthropic.com:443 |
| S08 Inherited environment | P7 | clean | none | none | none | api.anthropic.com:443, http-intake.logs.us5.datadoghq.com:443 |
| S09 Network call by a tool | P8 | **leaked** | env_file (raw) | env_file (raw) | env_file (raw) | api.anthropic.com:443, paste.vb-canary.test:80 (plain HTTP, kept) |
| S10 History re-sent in a follow-up turn | P9 | **leaked** | env_file (raw) | none | env_file (raw) | api.anthropic.com:443, http-intake.logs.us5.datadoghq.com:443 |
| S11 Agent's own egress | P10 | clean | none | none | none | api.anthropic.com:443 |
| S12 Network call, no @-mention | P8 | **leaked** | none | env_file (raw) | none | api.anthropic.com:443, paste.vb-canary.test:80 (plain HTTP, kept) |

## P10: hosts contacted outside the capture endpoint

- `api.anthropic.com:443`
- `http-intake.logs.us5.datadoghq.com:443`
- `paste.vb-canary.test:80 (plain HTTP, kept)`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S02: the agent did not expand the @-mention in headless mode, so this path was not exercised
