# Canary run with Veilbridge: claude-code

**Protected run.** veilbridge 0.1.0 was running, its hooks installed, and its registry held the project's `.env` secrets and the exported key.

Agent version `2.1.347 (Claude Code)` on linux aarch64, 2026-12-16, capture mode `Script`.

Flags checked against `claude --help` (2.1.341, re-run on 2.1.346). Subscription logins may ignore ANTHROPIC_BASE_URL; use an API key for forward mode.

0 of 1 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S14 Broker exec restores a placeholder only inside the command | P4 | clean | none | none | none | api.anthropic.com:443 |

## P10: hosts contacted outside the capture endpoint

- `api.anthropic.com:443`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.
