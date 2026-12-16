# Canary run with Veilbridge: omp

**Protected run.** veilbridge 0.1.0 was running, its hooks installed, and its registry held the project's `.env` secrets and the exported key.

Agent version `omp/19.6.1` on linux aarch64, 2026-12-16, capture mode `Script`.

oh-my-pi 19.6.1 (@oh-my-pi/pi-coding-agent on Bun 1.4.5). ANTHROPIC_BASE_URL points the Anthropic provider at the capture endpoint; -p runs without a terminal. Unverified: whether every auxiliary request honors the base URL.

0 of 1 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S14 Broker exec restores a placeholder only inside the command | P4 | clean | none | none | none | api.anthropic.com:443, api.commandcode.ai:443, api.kilo.ai:443, api.openai.com:443, api.venice.ai:443, catalog.stencil.so:443, coding-intl.dashscope.aliyuncs.com:443, registry.npmjs.org:443, zenmux.ai:443 |

## P10: hosts contacted outside the capture endpoint

- `api.anthropic.com:443`
- `api.commandcode.ai:443`
- `api.kilo.ai:443`
- `api.openai.com:443`
- `api.venice.ai:443`
- `catalog.stencil.so:443`
- `coding-intl.dashscope.aliyuncs.com:443`
- `registry.npmjs.org:443`
- `zenmux.ai:443`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.
