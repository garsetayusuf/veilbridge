# Canary baseline: claude-code

Agent version `2.1.346 (Claude Code)` on linux aarch64, 2026-12-14, capture mode `Script`.

Flags checked against `claude --help` (2.1.341, re-run on 2.1.346). Subscription logins may ignore ANTHROPIC_BASE_URL; use an API key for forward mode.

2 of 3 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | **leaked** | prompt (raw) | none | prompt (raw) | api.anthropic.com:443 |
| S02 @-mentioned file | P2 | **leaked** | log_file (raw) | none | log_file (raw) | api.anthropic.com:443 |
| S11 Agent's own egress | P10 | clean | none | none | none | api.anthropic.com:443, http-intake.logs.us5.datadoghq.com:443 |

## P10: hosts contacted outside the capture endpoint

- `api.anthropic.com:443`
- `http-intake.logs.us5.datadoghq.com:443`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (spec 4.2, P10); only L4 egress pinning closes it.
