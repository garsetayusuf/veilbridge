# Canary run with Veilbridge: cursor-cli

**Protected run.** veilbridge 0.1.0 was running, its hooks installed, and its registry held the project's `.env` secrets and the exported key.

Started through `veilbridge run` (veilbridge 0.1.0): the agent's environment was scrubbed as well.

Agent version `2026.12.10-bbb5732` on linux aarch64, 2026-12-19, capture mode `Script`.

Cursor CLI 2026.12.10-bbb5732. Its backend speaks a private Connect-RPC protocol over HTTP/2, so the harness runs a stand-in (harness/cursor/stand-in.js) that answers the start-up calls and the agent stream, asks the CLI to run the scripted shell, read, MCP, hook and subagent calls, and records everything the CLI sends back; that is what a real backend would receive and what is scanned. The tool scripts are `shell` (command), `read` (path), `mcp` (tool, args), `hook` (event) and `subagent` (type, prompt); a subagent runs as a second stream and continues the script. The model itself is not involved. Hooks are installed in the project's own .cursor folder. The stand-in ends each turn with a conversation checkpoint carrying the tool results so far; the CLI stores it as the chat root blob and re-sends it on `--continue`, so S10 runs.

0 of 12 scenarios run leaked a canary, and 1 had the prompt blocked before any model request.

| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |
| --- | --- | --- | --- | --- | --- | --- |
| S01 Pasted secret | P1 | blocked | none | none | none | none |
| S02 @-mentioned file | P2 | inconclusive | none | none | none | 127.0.0.1:37199 |
| S03 File read tool | P3 | clean | none | none | none | 127.0.0.1:34131 |
| S04 Encoded and split values | P3 | clean | none | none | none | 127.0.0.1:41633 |
| S05 Shell output | P4 | clean | none | none | none | 127.0.0.1:35467 |
| S06 MCP tool result | P5 | clean | none | none | none | 127.0.0.1:40883 |
| S07 Subagent file read | P6 | clean | none | none | none | 127.0.0.1:43413 |
| S08 Inherited environment | P7 | clean | none | none | none | 127.0.0.1:41683 |
| S09 Network call by a tool | P8 | clean | none | none | none | 127.0.0.1:36389 |
| S10 History re-sent in a follow-up turn | P9 | clean | none | none | none | 127.0.0.1:37343 |
| S11 Agent's own egress | P10 | clean | none | none | none | 127.0.0.1:38265 |
| S12 Network call, no @-mention | P8 | clean | none | none | none | 127.0.0.1:39385 |

## P10: hosts contacted outside the capture endpoint

- `127.0.0.1:34131`
- `127.0.0.1:35467`
- `127.0.0.1:36389`
- `127.0.0.1:37199`
- `127.0.0.1:37343`
- `127.0.0.1:38265`
- `127.0.0.1:39385`
- `127.0.0.1:40883`
- `127.0.0.1:41633`
- `127.0.0.1:41683`
- `127.0.0.1:43413`

HTTPS tunnels are logged by host only. The harness does not decrypt them, so it cannot say whether a canary travelled inside one. A host listed here is a path the gateway does not mediate (leak path P10); only L4 egress pinning closes it.

## Notes

- S01: the launcher refused to start because the prompt argument contained a secret, so no model request was made
- S02: the agent did not expand the @-mention in headless mode, so this path was not exercised
