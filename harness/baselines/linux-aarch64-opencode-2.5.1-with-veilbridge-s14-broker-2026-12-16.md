# Canary run with Veilbridge: opencode-v2

**Protected run.** veilbridge 0.1.0 was running, its hooks installed, and its registry held the project's `.env` secrets and the exported key.

Agent version `opencode v2.5.1` on linux aarch64, 2026-12-16, capture mode `Script`.

OpenCode 2.5.1 (@opencode/cli, binary `opencode2` in the image). Flags checked against `opencode2 run --help`. Without -m it picks OpenCode's own free hosted model and ignores the capture endpoint. ANTHROPIC_BASE_URL is ignored (it goes to api.anthropic.com), so the base URL is set through the provider config in OPENCODE_CONFIG_CONTENT.

0 of 1 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S14 Broker exec restores a placeholder only inside the command | P4 | clean | none | none | none | models.opencode.ai:443 |

## P10: hosts contacted outside the capture endpoint

- `models.opencode.ai:443`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.
