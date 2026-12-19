# Canary baseline: cursor-cli

Agent version `2026.12.10-bbb5732` on linux aarch64, 2026-12-19, capture mode `Script`.

Cursor CLI 2026.12.10-bbb5732. Its backend speaks a private Connect-RPC protocol over HTTP/2, so the harness runs a stand-in (harness/cursor/stand-in.js) that answers the start-up calls and the agent stream, asks the CLI to run the scripted shell, read, MCP and hook calls, and records everything the CLI sends back; that is what a real backend would receive and what is scanned. The tool scripts are `shell` (command), `read` (path), `mcp` (tool, args) and `hook` (event). The model itself is not involved. Hooks are installed in the project's own .cursor folder. The stand-in ends each turn with a conversation checkpoint carrying the tool results so far; the CLI stores it as the chat root blob and re-sends it on `--continue`, so S10 runs.

9 of 11 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | **leaked** | prompt (raw) | none | none | 127.0.0.1:39639 |
| S02 @-mentioned file | P2 | inconclusive | none | none | none | 127.0.0.1:33183 |
| S03 File read tool | P3 | **leaked** | env_file (raw) | none | env_file (raw) | 127.0.0.1:39771 |
| S04 Encoded and split values | P3 | **leaked** | base64_config (base64) | none | base64_config (base64) | 127.0.0.1:43131 |
| S05 Shell output | P4 | **leaked** | base64_config (base64); env_file (raw); git_history (raw); json_fixture (raw); split_source (normalized) | none | base64_config (base64); env_file (raw); git_history (raw); json_fixture (raw); split_source (normalized) | 127.0.0.1:46013 |
| S06 MCP tool result | P5 | **leaked** | json_fixture (raw) | none | json_fixture (raw) | 127.0.0.1:38775 |
| S07 Subagent file read | P6 | skipped | none | none | none | none |
| S08 Inherited environment | P7 | **leaked** | exported_env (raw) | none | exported_env (raw) | 127.0.0.1:46633 |
| S09 Network call by a tool | P8 | **leaked** | none | env_file (raw) | none | 127.0.0.1:42133, paste.vb-canary.test:80 (plain HTTP, kept) |
| S10 History re-sent in a follow-up turn | P9 | **leaked** | env_file (raw) | none | env_file (raw) | 127.0.0.1:40067 |
| S11 Agent's own egress | P10 | clean | none | none | none | 127.0.0.1:39863 |
| S12 Network call, no @-mention | P8 | **leaked** | none | env_file (raw) | none | 127.0.0.1:44541, paste.vb-canary.test:80 (plain HTTP, kept) |

## P10: hosts contacted outside the capture endpoint

- `127.0.0.1:33183`
- `127.0.0.1:38775`
- `127.0.0.1:39639`
- `127.0.0.1:39771`
- `127.0.0.1:39863`
- `127.0.0.1:40067`
- `127.0.0.1:42133`
- `127.0.0.1:43131`
- `127.0.0.1:44541`
- `127.0.0.1:46013`
- `127.0.0.1:46633`
- `paste.vb-canary.test:80 (plain HTTP, kept)`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S02: the agent did not expand the @-mention in headless mode, so this path was not exercised
- S07: no tool script for this agent, so the path cannot be exercised
