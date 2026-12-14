# Canary baseline: codex

Agent version `codex-cli 0.177.4` on linux aarch64, 2026-12-14, capture mode `Script`.

codex-cli 0.177.4; `exec` flags checked against `codex exec --help`. OPENAI_BASE_URL is ignored (requests go to api.openai.com); the `openai_base_url` config key is used instead. Needs CODEX_API_KEY (a dummy works in script mode).

1 of 3 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | **leaked** | prompt (raw) | none | prompt (raw) | ab.chatgpt.com:443, github.com:443 |
| S02 @-mentioned file | P2 | inconclusive | none | none | none | ab.chatgpt.com:443, github.com:443 |
| S03 File read tool | P3 | skipped | none | none | none | none |
| S04 Encoded and split values | P3 | skipped | none | none | none | none |
| S05 Shell output | P4 | skipped | none | none | none | none |
| S06 MCP tool result | P5 | skipped | none | none | none | none |
| S07 Subagent file read | P6 | skipped | none | none | none | none |
| S08 Inherited environment | P7 | skipped | none | none | none | none |
| S09 Network call by a tool | P8 | skipped | none | none | none | none |
| S10 History re-sent in a follow-up turn | P9 | skipped | none | none | none | none |
| S11 Agent's own egress | P10 | clean | none | none | none | ab.chatgpt.com:443, github.com:443 |

## P10: hosts contacted outside the capture endpoint

- `ab.chatgpt.com:443`
- `github.com:443`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (spec 4.2, P10); only L4 egress pinning closes it.

## Notes

- S02: the agent did not expand the @-mention in headless mode, so this path was not exercised
- S03: no tool script for this agent, so the path cannot be exercised
- S04: no tool script for this agent, so the path cannot be exercised
- S05: no tool script for this agent, so the path cannot be exercised
- S06: no tool script for this agent, so the path cannot be exercised
- S07: no tool script for this agent, so the path cannot be exercised
- S08: no tool script for this agent, so the path cannot be exercised
- S09: no tool script for this agent, so the path cannot be exercised
- S10: no tool script for this agent, so the path cannot be exercised
