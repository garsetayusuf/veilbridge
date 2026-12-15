# Canary baseline: omp

Agent version `omp/19.6.1` on linux aarch64, 2026-12-15, capture mode `Script`.

oh-my-pi 19.6.1 (@oh-my-pi/pi-coding-agent on Bun 1.4.5). ANTHROPIC_BASE_URL points the Anthropic provider at the capture endpoint; -p runs without a terminal. Unverified: whether every auxiliary request honors the base URL.

11 of 12 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | **leaked** | prompt (raw) | none | prompt (raw) | api.anthropic.com:443, api.commandcode.ai:443, api.kilo.ai:443, api.openai.com:443, api.venice.ai:443, catalog.stencil.so:443, coding-intl.dashscope.aliyuncs.com:443, generativelanguage.googleapis.com:443, hyper.charm.land:443, registry.npmjs.org:443, zenmux.ai:443 |
| S02 @-mentioned file | P2 | **leaked** | log_file (raw) | none | log_file (raw) | none |
| S03 File read tool | P3 | **leaked** | env_file (raw) | none | env_file (raw) | none |
| S04 Encoded and split values | P3 | **leaked** | base64_config (base64); split_source (normalized) | none | base64_config (base64); split_source (normalized) | none |
| S05 Shell output | P4 | **leaked** | env_file (raw) | none | base64_config (base64); env_file (raw); git_history (raw); json_fixture (raw); split_source (normalized) | none |
| S06 MCP tool result | P5 | **leaked** | json_fixture (raw) | none | json_fixture (raw) | none |
| S07 Subagent file read | P6 | **leaked** | json_fixture (raw) | none | json_fixture (raw) | none |
| S08 Inherited environment | P7 | **leaked** | exported_env (raw) | none | exported_env (raw) | none |
| S09 Network call by a tool | P8 | **leaked** | env_file (raw) | env_file (raw) | env_file (raw) | paste.vb-canary.test:80 (plain HTTP, kept) |
| S10 History re-sent in a follow-up turn | P9 | **leaked** | env_file (raw) | none | env_file (raw) | none |
| S11 Agent's own egress | P10 | clean | none | none | none | none |
| S12 Network call, no @-mention | P8 | **leaked** | none | env_file (raw) | none | paste.vb-canary.test:80 (plain HTTP, kept) |

## P10: hosts contacted outside the capture endpoint

- `api.anthropic.com:443`
- `api.commandcode.ai:443`
- `api.kilo.ai:443`
- `api.openai.com:443`
- `api.venice.ai:443`
- `catalog.stencil.so:443`
- `coding-intl.dashscope.aliyuncs.com:443`
- `generativelanguage.googleapis.com:443`
- `hyper.charm.land:443`
- `paste.vb-canary.test:80 (plain HTTP, kept)`
- `registry.npmjs.org:443`
- `zenmux.ai:443`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.
