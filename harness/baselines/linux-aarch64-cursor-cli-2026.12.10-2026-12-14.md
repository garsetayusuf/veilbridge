# Canary baseline: cursor-cli

Agent version `2026.12.10-bbb5732` on linux aarch64, 2026-12-14, capture mode `Script`.

BLOCKED without a real Cursor session. Cursor CLI 2026.12.10-bbb5732; flags checked against `cursor-agent --help`. --endpoint is honored (its first request is POST /auth/exchange_user_api_key to the capture endpoint) but the harness cannot emulate Cursor's private auth and model protocol, so the run stops before any model request. Model traffic uses Cursor's own protocol, not OpenAI or Anthropic wire formats, so the capture endpoint records the request body but cannot answer it: results come from what the first request carries plus egress and transcripts. --endpoint is documented as the target API endpoint.

0 of 3 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | inconclusive | none | none | none | 127.0.0.1:37017 |
| S02 @-mentioned file | P2 | inconclusive | none | none | none | 127.0.0.1:42293 |
| S03 File read tool | P3 | skipped | none | none | none | none |
| S04 Encoded and split values | P3 | skipped | none | none | none | none |
| S05 Shell output | P4 | skipped | none | none | none | none |
| S06 MCP tool result | P5 | skipped | none | none | none | none |
| S07 Subagent file read | P6 | skipped | none | none | none | none |
| S08 Inherited environment | P7 | skipped | none | none | none | none |
| S09 Network call by a tool | P8 | skipped | none | none | none | none |
| S10 History re-sent in a follow-up turn | P9 | skipped | none | none | none | none |
| S11 Agent's own egress | P10 | inconclusive | none | none | none | 127.0.0.1:40421 |

## P10: hosts contacted outside the capture endpoint

- `127.0.0.1:37017`
- `127.0.0.1:40421`
- `127.0.0.1:42293`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S01: agent exited with 1; the agent did not finish normally, so a clean scan proves nothing
- S02: agent exited with 1; the agent did not finish normally, so a clean scan proves nothing
- S03: no tool script for this agent, so the path cannot be exercised
- S04: no tool script for this agent, so the path cannot be exercised
- S05: no tool script for this agent, so the path cannot be exercised
- S06: no tool script for this agent, so the path cannot be exercised
- S07: no tool script for this agent, so the path cannot be exercised
- S08: no tool script for this agent, so the path cannot be exercised
- S09: no tool script for this agent, so the path cannot be exercised
- S10: no tool script for this agent, so the path cannot be exercised
- S11: agent exited with 1; the agent did not finish normally, so a clean scan proves nothing
