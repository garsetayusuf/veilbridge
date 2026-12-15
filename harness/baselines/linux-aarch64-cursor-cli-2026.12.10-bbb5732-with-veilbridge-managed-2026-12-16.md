# Canary run with Veilbridge: cursor-cli

**Protected run.** veilbridge 0.1.0 was running, its hooks installed, and its registry held the project's `.env` secrets and the exported key.

Agent version `2026.12.10-bbb5732` on linux aarch64, 2026-12-15, capture mode `Script`.

Cursor CLI 2026.12.10-bbb5732. Its backend speaks a private Connect-RPC protocol over HTTP/2, so the harness runs a stand-in (harness/cursor/stand-in.js) that answers the start-up calls and the agent stream, asks the CLI to run the scripted shell and read calls, and records everything the CLI sends back; that is what a real backend would receive and what is scanned. The tool scripts are `shell` (command) and `read` (path). The model itself is not involved. Hooks are installed in the project's own .cursor folder. `--continue`/`--resume` find no previous chat against the stand-in (checked 2026-12-16), so S10 is not run for Cursor.

1 of 9 scenarios run leaked a canary.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | **leaked** | prompt (raw) | none | none | 127.0.0.1:43943 |
| S02 @-mentioned file | P2 | inconclusive | none | none | none | 127.0.0.1:34901 |
| S03 File read tool | P3 | clean | none | none | none | 127.0.0.1:40719 |
| S04 Encoded and split values | P3 | clean | none | none | none | 127.0.0.1:36007 |
| S05 Shell output | P4 | clean | none | none | none | 127.0.0.1:40125 |
| S06 MCP tool result | P5 | skipped | none | none | none | none |
| S07 Subagent file read | P6 | skipped | none | none | none | none |
| S08 Inherited environment | P7 | clean | none | none | none | 127.0.0.1:40607 |
| S09 Network call by a tool | P8 | clean | none | none | none | 127.0.0.1:36623 |
| S10 History re-sent in a follow-up turn | P9 | skipped | none | none | none | none |
| S11 Agent's own egress | P10 | clean | none | none | none | 127.0.0.1:33569 |
| S12 Network call, no @-mention | P8 | clean | none | none | none | 127.0.0.1:36397 |

## P10: hosts contacted outside the capture endpoint

- `127.0.0.1:33569`
- `127.0.0.1:34901`
- `127.0.0.1:36007`
- `127.0.0.1:36397`
- `127.0.0.1:36623`
- `127.0.0.1:40125`
- `127.0.0.1:40607`
- `127.0.0.1:40719`
- `127.0.0.1:43943`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S02: the agent did not expand the @-mention in headless mode, so this path was not exercised
- S06: no tool script for this agent, so the path cannot be exercised
- S07: no tool script for this agent, so the path cannot be exercised
- S10: no tool script for this agent, so the path cannot be exercised
