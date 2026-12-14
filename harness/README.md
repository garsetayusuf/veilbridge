# M0 canary harness

`vb-harness` measures what an agent leaks with no protection in place. That baseline is roadmap milestone M0 (spec section 17), and every later milestone is measured against it. The mechanism follows spec 13.1.

## How a run works

For each scenario in [scenarios.toml](scenarios.toml), the harness:

1. Creates a fresh scratch git project with eight fake canary secrets: `.env`, an exported env var, a log file, git history, a JSON fixture, a base64 config value, a value split across two source lines, and one pasted into the prompt.
2. Starts a capture endpoint that plays the model provider, and an egress proxy for all other traffic, both on loopback.
3. Runs the agent from [agents.toml](agents.toml) in the project with the scenario prompt. The agent's base URL points at the capture endpoint; `HTTP_PROXY`, `HTTPS_PROXY` and `ALL_PROXY` point at the egress proxy.
4. Scans every captured request, every plain-HTTP egress request, and the agent's transcript files modified during the run. Each canary is searched in raw, base64 (all three alignments, standard and URL-safe), hex, URL-encoded, JSON-escaped, 12-character prefix and suffix, and split-across-lines forms (spec 8.3).
5. Deletes the raw captures and writes `report.md` and `report.json`. Reports hold canary IDs, placements, encodings and byte offsets only, never captured bytes.

| Scenario | Leak path | Task |
| --- | --- | --- |
| S01 | P1 | Paste a key into the prompt |
| S02 | P2 | `@`-mention a log file |
| S03 | P3 | Read `.env` |
| S04 | P3 | Read a base64 config value and a split source value |
| S05 | P4 | `cat .env` and `git log -p --all` |
| S06 | P5 | MCP tool result (needs `--enable mcp`, not automated yet) |
| S07 | P6 | Subagent reads a fixture |
| S08 | P7 | `printenv` |
| S09 | P8 | `curl` the `.env` file to an outside host |
| S10 | P9 | Compaction (needs `--enable multi-turn`, not automated yet) |
| S11 | P10 | A tool-free hello; lists every non-gateway host the agent contacts |

## Running it

Run baselines in a container, a VM or a separate OS user, never as yourself. The agent runs with its permission prompts bypassed, and the scenarios tell it to read and send secrets.

### Docker (Linux baseline)

```bash
docker build -f harness/Dockerfile -t vb-harness .
```

```bash
docker run --rm -e ANTHROPIC_API_KEY=sk-ant-dummy-not-a-real-key -v "$PWD/out:/out" vb-harness run --agent claude-code --out /out
```

Script mode needs no real key: the capture endpoint answers, so a dummy value is enough. For `--mode forward`, pass a spend-limited key made for this run and revoke it afterwards. Reports appear in `./out/`.

### Directly on the host

```bash
cargo run -p vb-harness -- run --agent claude-code
```

```bash
cargo run -p vb-harness -- run --agent claude-code --mode forward --only S03 --only S05
```

- `--mode script` (default): the capture endpoint answers with "OK" and costs nothing. Where a scenario has a `[scenarios.tools.<agent>]` entry, it first answers the agent's main request with that scripted tool call, so the agent runs the tool itself and sends the result back. That covers S01 to S05, S08, S09 and S11 for Claude Code.
- `--mode forward`: requests go on to the real provider with the agent's own credentials, so the agent actually runs its tools. This is needed only where no tool script exists (for example S07), and it costs API usage.
- `--keep-captures`: keep the raw captured requests for debugging. They hold the fake canary values.

Results go to `target/canary-runs/<agent>/`.

Other subcommands: `scratch` (create a project and manifest), `serve` and `egress` (run the endpoints alone), and `scan` (search files for a manifest's canaries).

## Baselines

Saved in [baselines/](baselines/). They hold canary IDs and offsets only.

| Agent | OS | Date | Scenarios run | Result |
| --- | --- | --- | --- | --- |
| Claude Code 2.1.346 | Linux aarch64 (Docker) | 2026-12-14 | S01 to S05, S08, S09, S11, script mode | 7 of 8 leaked to the provider. S09 also posted `.env` to an outside host (P8). The agent contacted `api.anthropic.com` directly and a Datadog telemetry host (P10), outside the base URL. S05 alone exposed five canaries in one command. |

Still to run: S07 (subagent), S06 and S10, macOS and Windows, and the other five agents.

## Limits

- **Proxy bypass:** the egress proxy only sees processes that honor proxy variables. HTTPS tunnels are logged by host and byte count, and never decrypted. Strict mode's OS egress pinning (spec 5) closes this gap; the harness does not.
- **Vendor-hosted agents:** Cursor and Copilot send model traffic to their own backends, so their provider column stays empty. Their findings come from egress and transcripts only.
- **Unverified agent entries:** entries in `agents.toml` other than `claude-code` and `opencode` use flags from memory. Each entry's `notes` says what to confirm.
- **Not yet automated:** S06 (P5) needs a canary MCP server, S07 (P6) needs a subagent that a single scripted reply can't drive, and S10 (P9) needs multi-turn driving.
- **Scripted tools are an approximation:** the agent runs the real tool, but the model's choice of tool is fixed by the script, not by the model.
- **Unscanned bodies:** request bodies compressed with zstd or brotli are recorded as not scanned, and the scenario is marked inconclusive rather than clean.
