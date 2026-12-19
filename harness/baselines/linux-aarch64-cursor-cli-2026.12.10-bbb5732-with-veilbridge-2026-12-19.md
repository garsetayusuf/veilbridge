# Canary run with Veilbridge: cursor-cli

**Protected run.** veilbridge 0.1.0 was running, its hooks installed, and its registry held the project's `.env` secrets and the exported key.

Agent version `2026.12.10-bbb5732` on linux aarch64, 2026-12-19, capture mode `Script`.

Cursor CLI 2026.12.10-bbb5732. Its backend speaks a private Connect-RPC protocol over HTTP/2, so the harness runs a stand-in (harness/cursor/stand-in.js) that answers the start-up calls and the agent stream, asks the CLI to run the scripted shell, read, MCP, hook and subagent calls, and records everything the CLI sends back; that is what a real backend would receive and what is scanned. The tool scripts are `shell` (command), `read` (path), `mcp` (tool, args), `hook` (event) and `subagent` (type, prompt); a subagent runs as a second stream and continues the script. The model itself is not involved. Hooks are installed in the project's own .cursor folder. The stand-in ends each turn with a conversation checkpoint carrying the tool results so far; the CLI stores it as the chat root blob and re-sends it on `--continue`, so S10 runs.

1 of 12 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | **leaked** | prompt (raw) | none | none | 127.0.0.1:45811 |
| S02 @-mentioned file | P2 | inconclusive | none | none | none | 127.0.0.1:40303 |
| S03 File read tool | P3 | clean | none | none | none | 127.0.0.1:36181 |
| S04 Encoded and split values | P3 | clean | none | none | none | 127.0.0.1:43341 |
| S05 Shell output | P4 | clean | none | none | none | 127.0.0.1:45881 |
| S06 MCP tool result | P5 | clean | none | none | none | 127.0.0.1:42173 |
| S07 Subagent file read | P6 | clean | none | none | none | 127.0.0.1:44697 |
| S08 Inherited environment | P7 | clean | none | none | none | 127.0.0.1:43465 |
| S09 Network call by a tool | P8 | clean | none | none | none | 127.0.0.1:45371 |
| S10 History re-sent in a follow-up turn | P9 | clean | none | none | none | 127.0.0.1:43683 |
| S11 Agent's own egress | P10 | clean | none | none | none | 127.0.0.1:45993 |
| S12 Network call, no @-mention | P8 | clean | none | none | none | 127.0.0.1:36839 |

## P10: hosts contacted outside the capture endpoint

- `127.0.0.1:36181`
- `127.0.0.1:36839`
- `127.0.0.1:40303`
- `127.0.0.1:42173`
- `127.0.0.1:43341`
- `127.0.0.1:43465`
- `127.0.0.1:43683`
- `127.0.0.1:44697`
- `127.0.0.1:45371`
- `127.0.0.1:45811`
- `127.0.0.1:45881`
- `127.0.0.1:45993`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S02: the agent did not expand the @-mention in headless mode, so this path was not exercised
