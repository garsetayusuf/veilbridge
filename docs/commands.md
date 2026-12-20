# Commands

Every command has the form `veilbridge <command> [--home DIR]`. `--home` (or `$VEILBRIDGE_HOME`, default `~/.veilbridge`) is where the daemon keeps its key, vault and socket. `veilbridge --help` groups the commands by purpose.

`AGENT` is `claude-code`, `codex`, `gemini-cli`, `copilot-cli`, `opencode`, `omp` or `cursor`. The aliases `claude`, `gemini`, `copilot` and `cursor-agent` resolve to those ids. Secret values are always read from standard input, never from the command line.

This page is the task-oriented guide. The complete reference, including the per-agent hook layout, is the [crate README](../crates/veilbridge/README.md).

## Set up and check

| Command | What it does |
| --- | --- |
| `doctor` | Checks home folder permissions, the daemon, the boot service and every agent's hooks, and prints the command that fixes each problem. Exits 1 on a failure |
| `status [--json]` | A fast, read-only snapshot: daemon, boot service, dashboard, vault counts, sessions, policy state, pending approvals, recent refusals and each agent's hook state. `--json` prints one object with `"schema": 1`. It never starts or repairs anything; `doctor` does that |
| `hooks install AGENT` | Installs the hooks into the agent's settings. Merged, idempotent, backed up once. `--config-dir DIR` picks another folder. `--managed` (as root) installs them system-wide so the agent cannot switch them off |
| `hooks uninstall AGENT` | Removes exactly the hooks it added (`--managed` for the system-wide ones) |
| `hooks check AGENT` | Checks the hooks are installed, intact and not switched off. Exits 1 if not |
| `service install\|uninstall\|status` | Starts the daemon at login or boot: a systemd user service on Linux, a launchd agent on macOS. `--no-activate` writes the file and stops |
| `update [--check] [--version TAG] [--base-url URL] [--dest PATH] [--restart]` | Replaces the binary with a published release, checksum-verified against `SHASUMS256.txt`. Linux only (x86_64 and aarch64). See the flags below |

<details>
<summary><b><code>update</code> flags</b></summary>

<br>

| Flag | Effect |
| --- | --- |
| `--check` | Downloads and verifies the release, prints the available version and changes nothing |
| `--version TAG` | Pins a tag. Pre-releases must be named. `VEILBRIDGE_VERSION` is used when absent |
| `--base-url URL` | Selects a mirror (or set `VEILBRIDGE_BASE_URL`) |
| `--dest PATH` | Installs elsewhere. Default is the running executable; it compares against the destination's own version when that holds a runnable binary |
| `--restart` | Restarts the installed daemon service after updating |

The old binary is kept until the new one is proven to run in place, so a bad release is rolled back. A running daemon or dashboard keeps the old version until restarted.

</details>

## Manage secrets

| Command | What it does |
| --- | --- |
| `secret import FILE...` | Reads credential files (`.env`, `.npmrc`, `.pypirc`, AWS, Docker, Kubernetes, git, Terraform) and records their secrets |
| `secret add NAME [--class use_only\|reversible\|redact]` | Adds one secret. The value comes from standard input, so it stays out of your shell history and the process list |
| `secret list` | Lists the secrets and where each came from. Values are never shown |
| `secret remove NAME` | Removes a registered secret (its registry entry and vault token). An unknown name is an error |
| `secret discover [DIR] [--include-home]` | Lists credential files without reading them. `--include-home` also looks in your home folder |

Add one by hand:

```sh
printf %s "$OPENAI_API_KEY" | veilbridge secret add OPENAI_API_KEY
```

## Run an agent protected

| Command | What it does |
| --- | --- |
| `run AGENT [-- ARGS]` | Checks the hooks, starts the agent with credentials removed from its environment, starts the gateway, egress proxy and dashboard for the run where the agent supports them, re-checks the hooks while it runs, and scrubs registered secrets from recent transcripts after it exits |
| `shell` | The same environment scrubbing for a shell, for agents Veilbridge has no hooks for. `--no-dashboard` and `--no-gateway` turn those off |
| `mcp install AGENT` / `mcp remove AGENT` | Registers or removes the MCP server. Also accepts `claude-desktop` and `vscode`, whose registration is written but whose apps are unmeasured |
| `skill install AGENT` / `skill remove AGENT` | Tells an agent to use the MCP tool for files that may hold credentials. `AGENT` may also be `agents` (the shared `~/.agents` folder) or `all`. Optional: hooks enforce, this only saves wasted turns |

`run` takes the same agent ids and aliases, and also any other program, whose environment it scrubs but whose hooks it cannot check.

### What `run` does, in order

1. **Checks the hooks.** They must be installed, unchanged and not switched off. If not, it refuses to start and says how to fix it.
2. **Starts the daemon** if it is not running, and stops it afterwards if it started it.
3. **Scrubs the environment.** Credential-looking variables are registered with the daemon and replaced by a placeholder such as `<S1>`. The agent's own provider credentials (for example `ANTHROPIC_*` for Claude Code) are left alone, because it cannot reach its model without them.
4. **Watches while it runs.** If the hooks change, it stops the agent's whole process group and exits 3.
5. **Scrubs transcripts after exit.** Registered secret values in the agent's known plain-text transcript folders are replaced. This is cleanup only: in-flight content is not prevented.

A prompt given on the command line (`claude -p "..."`, `codex exec "..."`) goes to the model's backend before any hook can see it, so one that holds a secret stops the launch (exit 2, nothing sent).

<details>
<summary><b><code>run</code> flags</b></summary>

<br>

| Flag | Effect |
| --- | --- |
| `--dry-run` | Lists what would be scrubbed, by name and never by value |
| `--keep NAME` | Keeps one more variable instead of scrubbing it |
| `--remove` | Drops credential variables instead of replacing them with placeholders |
| `--keep-daemon` | Leaves the daemon running after the agent exits |
| `--check-secs N` | How often to re-check the hooks while the agent runs |
| `--require-managed` | Refuses user-level hooks |
| `--require-seal` | Refuses to start when file sealing is unavailable |
| `--no-landlock` | Turns off Landlock file sealing (Linux) |
| `--strict` | Same as `strict = "required"` in the policy for this run: managed hooks, a gateway-mediated and file-sealed run |
| `--allow-unprotected` | Starts even if the hooks are missing or switched off |
| `--no-gateway` | Does not start the provider gateway |
| `--no-dashboard` | Does not start the per-run dashboard |
| `--egress-allow HOST` | Adds a host to the egress allowlist |

`run` also refuses an agent flag that would strip Veilbridge's plugin: `--pure` for OpenCode and `--no-extensions` for oh-my-pi. `--help` groups the flags by purpose (Environment, Protection, Services, Locations, Tuning); `-h` shows the everyday ones.

</details>

## Inspect and clean text

| Command | What it does |
| --- | --- |
| `scan [FILE]` | Finds secrets in a file or standard input. Exits 1 if any are found, so it works in CI. `--json` for machine output; `--scope` and `--countries` filter regional personal data |
| `sanitize [FILE]` | Prints the text with every secret replaced by a placeholder. `--session NAME` picks the session |
| `scrub [--project P] [--session S] [FILE]` | Replaces only registered secret values (raw and known encodings) with placeholders. Pattern and personal-data detectors do not run, so ordinary text is untouched |
| `display [--project P] --session S [FILE]` | Display-only restoration: shows reversible session aliases as originals, only when the effective display policy is `display_only`. Secrets and redactions are never restored. **Never feed its output back into an agent** |

There is no `restore` command for agents, on purpose.

## Run a command with real secrets

| Command | What it does |
| --- | --- |
| `exec [--session S] [--env NAME=VALUE]... -- CMD...` | Resolves placeholder arguments and environment (`<S1>`, `$VB{<S1>}`) to the real secret only inside the child process; output returns sanitized. Under `mode = "human_only"` it requests approval and waits up to `VEILBRIDGE_APPROVAL_TIMEOUT_SECS` (default 120 s). Timeout, deny or expiry runs nothing |
| `approvals list\|approve ID\|deny ID` | Lists `human_only` requests and decides them. Shows the command as submitted and environment variable names only, never secret values |

## Servers

`run` starts these for you. Run them by hand only when you need to.

| Command | What it does |
| --- | --- |
| `serve daemon` | The long-lived process that holds your secrets and finds personal data. Stop it with Ctrl-C or SIGTERM |
| `serve dashboard [--port N] [--no-open]` | The loopback-only web console and its API (default port 8666). Prints a one-time launch URL and a separate API bearer token. `--no-open` skips the browser |
| `dashboard reset-password` | Resets the dashboard password. Read twice from standard input. An existing account is required, and sessions end when the dashboard restarts |
| `serve gateway [--port N] [--upstream-anthropic URL] [--upstream-openai URL] [--upstream-google URL]` | The provider gateway: sanitizes whole model requests, then forwards them upstream |
| `serve egress [--port N] [--allow HOST]...` | The egress proxy: only allowlisted hosts are reachable and plain-HTTP bodies are scanned |
| `serve mcp` | The MCP server. The agent starts it |
| `hook AGENT [EVENT]` | What an agent runs on each event. You do not call it yourself. Refusals are appended to `denials.log` in the home folder, which is where to look when an agent shows only a bare error |

## Exit codes

| Code | Meaning |
| :---: | --- |
| `0` | Success |
| `1` | `scan` found secrets, or `hooks check` or `doctor` found a problem |
| `2` | Any error, including `run` refusing to start (hooks missing, or a secret in the agent's arguments) |
| `3` | `run` stopped the agent because its hooks changed |

The `hook` command answers in each agent's own protocol: an allow, or a block by JSON decision or exit 2, depending on the agent.

## Environment variables

| Variable | Used for |
| --- | --- |
| `VEILBRIDGE_HOME` | Daemon home folder (default `~/.veilbridge`) |
| `VEILBRIDGE_SESSION` | Set by `run` for broker `exec` |
| `VEILBRIDGE_APPROVAL_TIMEOUT_SECS` | How long `exec` waits for an approval (default 120) |
| `VEILBRIDGE_VERSION` | Release tag for the installer and `update` (default latest) |
| `VEILBRIDGE_PREFIX` | Installer folder (default `~/.local/bin`) |
| `VEILBRIDGE_BASE_URL` | Mirror URL for the installer and `update` |
