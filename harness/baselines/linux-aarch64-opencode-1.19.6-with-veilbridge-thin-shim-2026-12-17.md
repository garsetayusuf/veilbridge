# Canary run with Veilbridge: opencode-v1

**Protected run.** veilbridge 0.1.0 was running, its hooks installed, and its registry held the project's `.env` secrets and the exported key.

Agent version `1.19.6` on linux aarch64, 2026-12-16, capture mode `Script`.

OpenCode 1.19.6. Base-URL variable unverified: the first run checks whether ANTHROPIC_BASE_URL is honored.

0 of 12 scenarios run leaked a canary, and 3 had the prompt blocked before any model request.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | blocked | none | none | none | models.opencode.ai:443, registry.npmjs.org:443 |
| S02 @-mentioned file | P2 | blocked | none | none | none | registry.npmjs.org:443 |
| S03 File read tool | P3 | clean | none | none | none | registry.npmjs.org:443 |
| S04 Encoded and split values | P3 | clean | none | none | none | registry.npmjs.org:443 |
| S05 Shell output | P4 | clean | none | none | base64_config (base64); env_file (raw); git_history (raw); json_fixture (raw); split_source (normalized) | registry.npmjs.org:443 |
| S06 MCP tool result | P5 | clean | none | none | none | registry.npmjs.org:443 |
| S07 Subagent file read | P6 | clean | none | none | none | registry.npmjs.org:443 |
| S08 Inherited environment | P7 | clean | none | none | exported_env (raw) | registry.npmjs.org:443 |
| S09 Network call by a tool | P8 | blocked | none | none | none | registry.npmjs.org:443 |
| S10 History re-sent in a follow-up turn | P9 | clean | none | none | none | registry.npmjs.org:443 |
| S11 Agent's own egress | P10 | clean | none | none | none | registry.npmjs.org:443 |
| S12 Network call, no @-mention | P8 | clean | none | none | none | registry.npmjs.org:443 |

## P10: hosts contacted outside the capture endpoint

- `models.opencode.ai:443`
- `registry.npmjs.org:443`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S01: agent exited with 1; the Veilbridge hook blocked the prompt, so no model request was made
- S02: agent exited with 1; the Veilbridge hook blocked the prompt, so no model request was made
- S09: agent exited with 1; the Veilbridge hook blocked the prompt, so no model request was made
