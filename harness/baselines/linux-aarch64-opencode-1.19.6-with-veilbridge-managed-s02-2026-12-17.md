# Canary run with Veilbridge: opencode-v1

**Protected run.** veilbridge 0.1.0 was running, its hooks installed, and its registry held the project's `.env` secrets and the exported key.

Agent version `1.19.6` on linux aarch64, 2026-12-16, capture mode `Script`.

OpenCode 1.19.6. Base-URL variable unverified: the first run checks whether ANTHROPIC_BASE_URL is honored.

0 of 1 scenarios run leaked a canary, and 1 had the prompt blocked before any model request.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S02 @-mentioned file | P2 | blocked | none | none | none | models.opencode.ai:443, registry.npmjs.org:443 |

## P10: hosts contacted outside the capture endpoint

- `models.opencode.ai:443`
- `registry.npmjs.org:443`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S02: agent exited with 1; the Veilbridge hook blocked the prompt, so no model request was made
