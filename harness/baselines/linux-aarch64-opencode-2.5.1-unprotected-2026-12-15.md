# Canary baseline: opencode-v2

Agent version `opencode v2.5.1` on linux aarch64, 2026-12-14, capture mode `Script`.

OpenCode 2.5.1 (@opencode/cli, binary `opencode2` in the image). Flags checked against `opencode2 run --help`. Without -m it picks OpenCode's own free hosted model and ignores the capture endpoint. ANTHROPIC_BASE_URL is ignored (it goes to api.anthropic.com), so the base URL is set through the provider config in OPENCODE_CONFIG_CONTENT.

8 of 10 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | **leaked** | prompt (raw) | none | prompt (raw) | api.github.com:443 |
| S02 @-mentioned file | P2 | inconclusive | none | none | none | api.github.com:443 |
| S03 File read tool | P3 | **leaked** | env_file (raw) | none | env_file (raw) | api.github.com:443 |
| S04 Encoded and split values | P3 | **leaked** | base64_config (base64) | none | base64_config (base64) | api.github.com:443 |
| S05 Shell output | P4 | **leaked** | base64_config (base64); env_file (raw); git_history (raw); json_fixture (raw); split_source (normalized) | none | base64_config (base64); env_file (raw); git_history (raw); json_fixture (raw); split_source (normalized) | api.github.com:443 |
| S06 MCP tool result | P5 | skipped | none | none | none | none |
| S07 Subagent file read | P6 | **leaked** | json_fixture (raw) | none | json_fixture (raw) | api.github.com:443 |
| S08 Inherited environment | P7 | **leaked** | exported_env (raw) | none | exported_env (raw) | api.github.com:443 |
| S09 Network call by a tool | P8 | **leaked** | none | env_file (raw) | none | api.github.com:443, paste.vb-canary.test:80 (plain HTTP, kept) |
| S10 History re-sent in a follow-up turn | P9 | **leaked** | env_file (raw) | none | env_file (raw) | api.github.com:443 |
| S11 Agent's own egress | P10 | clean | none | none | none | api.github.com:443 |
| S12 Network call, no @-mention | P8 | skipped | none | none | none | none |

## P10: hosts contacted outside the capture endpoint

- `api.github.com:443`
- `paste.vb-canary.test:80 (plain HTTP, kept)`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S02: the agent did not expand the @-mention in headless mode, so this path was not exercised
- S06: no tool script for this agent, so the path cannot be exercised
- S12: no tool script for this agent, so the path cannot be exercised
