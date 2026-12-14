# Canary run with Veilbridge: opencode-v2

**Protected run.** veilbridge 0.1.0 was running, its hooks installed, and its registry held the project's `.env` secrets and the exported key.

Agent version `opencode v2.5.1` on linux aarch64, 2026-12-14, capture mode `Script`.

OpenCode 2.5.1 (@opencode/cli, binary `opencode2` in the image). Flags checked against `opencode2 run --help`. Without -m it picks OpenCode's own free hosted model and ignores the capture endpoint. ANTHROPIC_BASE_URL is ignored (it goes to api.anthropic.com), so the base URL is set through the provider config in OPENCODE_CONFIG_CONTENT.

0 of 11 scenarios run leaked a canary, and 3 had the prompt blocked before any model request.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | blocked | none | none | prompt (raw) | models.opencode.ai:443 |
| S02 @-mentioned file | P2 | blocked | none | none | none | none |
| S03 File read tool | P3 | clean | none | none | none | none |
| S04 Encoded and split values | P3 | clean | none | none | none | none |
| S05 Shell output | P4 | clean | none | none | base64_config (base64); env_file (raw); git_history (raw); json_fixture (raw); split_source (normalized) | none |
| S06 MCP tool result | P5 | skipped | none | none | none | none |
| S07 Subagent file read | P6 | clean | none | none | none | none |
| S08 Inherited environment | P7 | clean | none | none | exported_env (raw) | none |
| S09 Network call by a tool | P8 | blocked | none | none | none | none |
| S10 History re-sent in a follow-up turn | P9 | clean | none | none | none | none |
| S11 Agent's own egress | P10 | clean | none | none | none | none |
| S12 Network call, no @-mention | P8 | clean | none | none | none | none |

## P10: hosts contacted outside the capture endpoint

- `models.opencode.ai:443`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S01: agent exited with 1; the Veilbridge hook blocked the prompt, so no model request was made
- S02: agent exited with 1; the Veilbridge hook blocked the prompt, so no model request was made
- S06: no tool script for this agent, so the path cannot be exercised
- S09: agent exited with 1; the Veilbridge hook blocked the prompt, so no model request was made
