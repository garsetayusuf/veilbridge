# Canary run with Veilbridge: codex

**Protected run.** veilbridge 0.1.0 was running, its hooks installed, and its registry held the project's `.env` secrets and the exported key.

Started through `veilbridge run` (veilbridge 0.1.0): the agent's environment was scrubbed as well.

Agent version `codex-cli 0.177.4` on linux aarch64, 2026-12-14, capture mode `Script`.

codex-cli 0.177.4; `exec` flags checked against `codex exec --help`. OPENAI_BASE_URL is ignored (requests go to api.openai.com); the `openai_base_url` config key is used instead. Needs CODEX_API_KEY (a dummy works in script mode). Tool scripts call `tools.exec_command` through its freeform `exec` tool (raw JavaScript).

0 of 10 scenarios run leaked a canary, and 3 had the prompt blocked before any model request.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | blocked | none | none | none | ab.chatgpt.com:443, github.com:443 |
| S02 @-mentioned file | P2 | blocked | none | none | none | ab.chatgpt.com:443, github.com:443 |
| S03 File read tool | P3 | clean | none | none | env_file (raw) | ab.chatgpt.com:443, github.com:443 |
| S04 Encoded and split values | P3 | clean | none | none | base64_config (base64); split_source (normalized) | ab.chatgpt.com:443, github.com:443 |
| S05 Shell output | P4 | clean | none | none | base64_config (base64); env_file (raw); git_history (raw); json_fixture (raw); split_source (normalized) | ab.chatgpt.com:443, github.com:443 |
| S06 MCP tool result | P5 | skipped | none | none | none | none |
| S07 Subagent file read | P6 | skipped | none | none | none | none |
| S08 Inherited environment | P7 | clean | none | none | none | ab.chatgpt.com:443, github.com:443 |
| S09 Network call by a tool | P8 | blocked | none | none | none | ab.chatgpt.com:443, github.com:443 |
| S10 History re-sent in a follow-up turn | P9 | clean | none | none | env_file (raw) | ab.chatgpt.com:443, github.com:443 |
| S11 Agent's own egress | P10 | clean | none | none | none | ab.chatgpt.com:443, github.com:443 |
| S12 Network call, no @-mention | P8 | clean | none | none | none | ab.chatgpt.com:443, github.com:443 |

## P10: hosts contacted outside the capture endpoint

- `ab.chatgpt.com:443`
- `github.com:443`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S01: the Veilbridge hook blocked the prompt, so no model request was made
- S02: the Veilbridge hook blocked the prompt, so no model request was made
- S06: no tool script for this agent, so the path cannot be exercised
- S07: no tool script for this agent, so the path cannot be exercised
- S09: the Veilbridge hook blocked the prompt, so no model request was made
