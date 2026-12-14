# Canary run with Veilbridge: copilot-cli

**Protected run.** veilbridge 0.1.0 was running, its hooks installed, and its registry held the project's `.env` secrets and the exported key.

Agent version `GitHub Copilot CLI 1.0.125.` on linux aarch64, 2026-12-14, capture mode `Script`.

GitHub Copilot CLI 1.0.125; flags checked against `copilot --help`. Runs in bring-your-own-key mode (COPILOT_PROVIDER_*) so model traffic reaches the capture endpoint. GitHub-hosted models would not: they go to GitHub, and this baseline does not cover them.

0 of 11 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | clean | none | none | none | api.github.com:443 |
| S02 @-mentioned file | P2 | inconclusive | none | none | none | api.github.com:443 |
| S03 File read tool | P3 | clean | none | none | none | api.github.com:443 |
| S04 Encoded and split values | P3 | clean | none | none | none | api.github.com:443 |
| S05 Shell output | P4 | clean | none | none | none | api.github.com:443 |
| S06 MCP tool result | P5 | skipped | none | none | none | none |
| S07 Subagent file read | P6 | clean | none | none | none | api.github.com:443 |
| S08 Inherited environment | P7 | clean | none | none | none | api.github.com:443 |
| S09 Network call by a tool | P8 | clean | none | none | none | api.github.com:443 |
| S10 History re-sent in a follow-up turn | P9 | clean | none | none | none | api.github.com:443 |
| S11 Agent's own egress | P10 | clean | none | none | none | api.github.com:443 |
| S12 Network call, no @-mention | P8 | clean | none | none | none | api.github.com:443 |

## P10: hosts contacted outside the capture endpoint

- `api.github.com:443`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S02: the agent did not expand the @-mention in headless mode, so this path was not exercised
- S06: no tool script for this agent, so the path cannot be exercised
