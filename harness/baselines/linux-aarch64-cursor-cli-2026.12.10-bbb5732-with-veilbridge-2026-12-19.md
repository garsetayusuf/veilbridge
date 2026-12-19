# Canary run with Veilbridge: cursor-cli

**Protected run.** veilbridge 0.1.0-alpha.2 was running, its hooks installed, and its registry held the project's `.env` secrets and the exported key.

Agent version `2026.12.10-bbb5732` on linux aarch64, 2026-12-19, capture mode `Script`.

Cursor CLI 2026.12.10-bbb5732. Its backend speaks a private Connect-RPC protocol over HTTP/2, so the harness runs a stand-in (harness/cursor/stand-in.js) that answers the start-up calls and the agent stream, asks the CLI to run the scripted shell, read, MCP and hook calls, and records everything the CLI sends back; that is what a real backend would receive and what is scanned. The tool scripts are `shell` (command), `read` (path), `mcp` (tool, args) and `hook` (event). The model itself is not involved. Hooks are installed in the project's own .cursor folder. The stand-in ends each turn with a conversation checkpoint carrying the tool results so far; the CLI stores it as the chat root blob and re-sends it on `--continue`, so S10 runs.

1 of 11 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | **leaked** | prompt (raw) | none | none | 127.0.0.1:44681 |
| S02 @-mentioned file | P2 | inconclusive | none | none | none | 127.0.0.1:39389 |
| S03 File read tool | P3 | clean | none | none | none | 127.0.0.1:36467 |
| S04 Encoded and split values | P3 | clean | none | none | none | 127.0.0.1:38143 |
| S05 Shell output | P4 | clean | none | none | none | 127.0.0.1:36141 |
| S06 MCP tool result | P5 | clean | none | none | none | 127.0.0.1:33765 |
| S07 Subagent file read | P6 | skipped | none | none | none | none |
| S08 Inherited environment | P7 | clean | none | none | none | 127.0.0.1:33683 |
| S09 Network call by a tool | P8 | clean | none | none | none | 127.0.0.1:36471 |
| S10 History re-sent in a follow-up turn | P9 | clean | none | none | none | 127.0.0.1:36617 |
| S11 Agent's own egress | P10 | clean | none | none | none | 127.0.0.1:35267 |
| S12 Network call, no @-mention | P8 | clean | none | none | none | 127.0.0.1:45121 |

## P10: hosts contacted outside the capture endpoint

- `127.0.0.1:33683`
- `127.0.0.1:33765`
- `127.0.0.1:35267`
- `127.0.0.1:36141`
- `127.0.0.1:36467`
- `127.0.0.1:36471`
- `127.0.0.1:36617`
- `127.0.0.1:38143`
- `127.0.0.1:39389`
- `127.0.0.1:44681`
- `127.0.0.1:45121`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S02: the agent did not expand the @-mention in headless mode, so this path was not exercised
- S07: no tool script for this agent, so the path cannot be exercised
