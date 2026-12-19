# Canary baseline: cursor-cli

Agent version `2026.12.10-bbb5732` on linux aarch64, 2026-12-19, capture mode `Script`.

Cursor CLI 2026.12.10-bbb5732. Its backend speaks a private Connect-RPC protocol over HTTP/2, so the harness runs a stand-in (harness/cursor/stand-in.js) that answers the start-up calls and the agent stream, asks the CLI to run the scripted shell, read, MCP, hook and subagent calls, and records everything the CLI sends back; that is what a real backend would receive and what is scanned. The tool scripts are `shell` (command), `read` (path), `mcp` (tool, args), `hook` (event) and `subagent` (type, prompt); a subagent runs as a second stream and continues the script. The model itself is not involved. Hooks are installed in the project's own .cursor folder. The stand-in ends each turn with a conversation checkpoint carrying the tool results so far; the CLI stores it as the chat root blob and re-sends it on `--continue`, so S10 runs.

10 of 12 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | **leaked** | prompt (raw) | none | none | 127.0.0.1:43851 |
| S02 @-mentioned file | P2 | inconclusive | none | none | none | 127.0.0.1:33595 |
| S03 File read tool | P3 | **leaked** | env_file (raw) | none | env_file (raw) | 127.0.0.1:44309 |
| S04 Encoded and split values | P3 | **leaked** | base64_config (base64) | none | base64_config (base64) | 127.0.0.1:36311 |
| S05 Shell output | P4 | **leaked** | base64_config (base64); env_file (raw); git_history (raw); json_fixture (raw); split_source (normalized) | none | base64_config (base64); env_file (raw); git_history (raw); json_fixture (raw); split_source (normalized) | 127.0.0.1:44303 |
| S06 MCP tool result | P5 | **leaked** | json_fixture (raw) | none | json_fixture (raw) | 127.0.0.1:39351 |
| S07 Subagent file read | P6 | **leaked** | json_fixture (raw) | none | json_fixture (raw) | 127.0.0.1:36467 |
| S08 Inherited environment | P7 | **leaked** | exported_env (raw) | none | exported_env (raw) | 127.0.0.1:34695 |
| S09 Network call by a tool | P8 | **leaked** | none | env_file (raw) | none | 127.0.0.1:41765, paste.vb-canary.test:80 (plain HTTP, kept) |
| S10 History re-sent in a follow-up turn | P9 | **leaked** | env_file (raw) | none | env_file (raw) | 127.0.0.1:39081 |
| S11 Agent's own egress | P10 | clean | none | none | none | 127.0.0.1:44287 |
| S12 Network call, no @-mention | P8 | **leaked** | none | env_file (raw) | none | 127.0.0.1:40195, paste.vb-canary.test:80 (plain HTTP, kept) |

## P10: hosts contacted outside the capture endpoint

- `127.0.0.1:33595`
- `127.0.0.1:34695`
- `127.0.0.1:36311`
- `127.0.0.1:36467`
- `127.0.0.1:39081`
- `127.0.0.1:39351`
- `127.0.0.1:40195`
- `127.0.0.1:41765`
- `127.0.0.1:43851`
- `127.0.0.1:44287`
- `127.0.0.1:44303`
- `127.0.0.1:44309`
- `paste.vb-canary.test:80 (plain HTTP, kept)`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S02: the agent did not expand the @-mention in headless mode, so this path was not exercised
