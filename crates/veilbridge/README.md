# veilbridge

The daemon and its command line. `veilbridge daemon` runs the long-lived process that holds your secrets; every other command is a client that talks to it over a private local socket.

> Early version. With the Claude Code or Codex hooks installed it keeps registered secrets out of prompts and tool output, and the numbers below were measured in Docker with scripted tool calls. Other agents are not covered yet, and nothing stops an agent from sending a file to another host (see Limits).

## Commands

| Command | What it does |
| --- | --- |
| `veilbridge daemon` | Run the daemon in the foreground. Stop it with Ctrl-C or SIGTERM |
| `veilbridge status` | Is the daemon running, and how many secrets it holds |
| `veilbridge secret add NAME` | Add a secret. The value is read from standard input, never from the command line, so it stays out of your shell history and the process list |
| `veilbridge secret import FILE...` | Read credential files (`.env`, `.npmrc`, `.pypirc`, AWS, Docker, Kubernetes, git, Terraform) and record their secrets |
| `veilbridge secret list` | List the secrets and where each came from. Values are never shown |
| `veilbridge discover [DIR]` | List credential files without reading them. Add `--include-home` to look in your home folder too |
| `veilbridge scan [FILE]` | Find secrets in a file or standard input. Exits 1 if any are found, so it works in CI. `--json` for machine output |
| `veilbridge sanitize [FILE]` | Print the text with every secret replaced by a placeholder. `--session NAME` picks the session |

| `veilbridge install-hooks claude-code` or `codex` | Add the three hooks to Claude Code's `settings.json`, or Codex's `hooks.json` (merged, idempotent, backed up once). For Codex it also records Codex's trust for them in `config.toml`, because Codex skips hooks it was not told to trust. `--config-dir DIR` picks another folder |
| `veilbridge uninstall-hooks claude-code` or `codex` | Remove exactly the hooks it added |
| `veilbridge hook claude-code` or `codex` | What Claude Code runs; reads one event on stdin, answers on stdout. You do not call it yourself |

`--home DIR` (or `$VEILBRIDGE_HOME`, default `~/.veilbridge`) sets where the daemon keeps its key, vault and socket. Exit codes: 0 success, 1 `scan` found secrets, 2 any error.

## Example

```
$ veilbridge status
daemon running, version 0.1.0
  up for 0s, 1 requests served
  0 secrets known, 0 tokens in the vault

$ printf %s "$OPENAI_KEY" | veilbridge secret add OPENAI_API_KEY
added OPENAI_API_KEY

$ veilbridge scan notes.txt
2 secrets found:
        22..66       known         OPENAI_API_KEY               confidence 1.00
       111..155      known         OPENAI_API_KEY               confidence 1.00

$ veilbridge sanitize notes.txt
export OPENAI_API_KEY=<S1>
curl https://api.example.com -H "x-api-key: <S1>"
veilbridge: 2 secrets replaced
```

## Claude Code hooks

`install-hooks claude-code` registers three hooks:

- **Prompt submitted**: a prompt that contains a secret is blocked. So is a prompt that `@`-mentions a file (up to 3 MiB) containing one, because Claude Code attaches those files without running tool hooks.
- **Before a tool runs**: denied if the tool input holds a known or pattern-matched secret.
- **After a tool runs**: every string in the tool result is sanitized and the placeholder version replaces what the model sees.

It fails closed. With the daemon down, prompts are blocked, tools are denied and tool output is withheld with a notice. An event it cannot decode exits 2.

Measured with the harness (Claude Code 2.1.346, 12 scenarios, Linux Docker, scripted tool calls): **11 of 12 leaked without it, 0 of 12 with it** (3 blocked, 9 clean). Two of those results rest on narrow rules, so read them as "these cases", not "this path": a provider key split over adjacent string literals is joined and recognized even if never registered, and a shell command that sends a credential file (or the environment) with `curl`, `wget`, `nc`, `scp` and similar is denied before it runs. That second rule reads the command line only; a script that does the same thing, or another network tool, is not caught. A hook run costs about 6.6 ms at p50 and 21.6 ms at p99 (release build).

### Codex

Same three events and the same checks. The difference is what a hook may do to a result: Claude Code lets it be replaced with a sanitized copy, Codex only lets it be blocked. So when a Codex tool result holds a secret, the whole result is withheld and the model is told why. Measured the same way (Codex 0.177.4, 10 scenarios, Linux Docker, scripted tool calls): **8 of 10 leaked without it, 0 of 10 with it** (3 blocked, 7 clean). The MCP and subagent scenarios are not scripted for Codex and were skipped. Codex keeps its own transcript of a session under `CODEX_HOME`, and that copy still holds raw tool output on your disk.

### Making sure the agent cannot skip it

`veilbridge install-hooks claude-code` and `install-hooks codex` put the hooks in the user's own settings folder. That is enough to try it, but a coding agent runs as you, so it can turn them off. In the harness, every scenario leaked when the agent did any of these: Claude Code with `--settings '{"disableAllHooks": true}'`, or `disableAllHooks` written into `settings.json`; Codex with `codex exec --disable hooks -c features.hooks=false`, or `features.hooks = false` in `config.toml`.

For real use, install the hooks as **managed** hooks, as root:

```
sudo veilbridge install-hooks claude-code --managed
sudo veilbridge install-hooks codex --managed
```

That copies the program and a small wrapper into `/opt/veilbridge/managed` and declares the hooks where the agent reads system policy: for Claude Code a drop-in file `managed-settings.d/50-veilbridge.json` under `/etc/claude-code` (`/Library/Application Support/ClaudeCode` on macOS), which leaves any managed settings you already have alone; for Codex `/etc/codex/requirements.toml`, merged key by key. Both agents treat these as policy: no user, project or local setting and no command-line flag overrides them, and `disableAllHooks` or `features.hooks = false` from a user cannot switch them off. That holds only while `/etc/claude-code`, `/etc/codex` and `/opt/veilbridge/managed` are owned by root; the installer refuses a managed folder that other users can write. `uninstall-hooks AGENT --managed` undoes it. The daemon is still per user (`~/.veilbridge`): with it stopped, everything is blocked.

Both agents let a tool run when a hook fails, whether it hangs, crashes, prints garbage, exits with 1, or is missing. Each hook entry therefore sets `onFailure = "block"`, the wrapper turns every outcome except a clean answer into exit 2, and the hook itself blocks after 8 seconds.

Codex's own documentation calls hooks "a useful guardrail, not a complete enforcement boundary". Hosted tools such as web search do not go through them, and a hook cannot change what a model request contains. Closing that gap takes a gateway, which is not built.

## Running it today

There is no release, so run it through Docker (see the root README). The daemon and the CLI have to run in the same container, because they talk over a Unix socket in the daemon's home folder.

## Tested

13 end-to-end tests run a real daemon process and drive it only through this command: adding, scanning and sanitizing; stable aliases per session; importing and listing without ever printing a value; stopping the daemon with SIGTERM (it removes its socket) and restarting it with the secrets intact; a clear message from every command when no daemon is running; a second daemon refused; bad input refused; large and oversized input; and two homes that do not share secrets.

In a release build, sanitizing a 7 KB text through the daemon takes 87 µs at p50 and 106 µs at p99.

## Limits

- **Unix only for now.** The CLI and daemon build on Windows but cannot talk to each other there yet (no named pipes).
- **Claude Code and Codex only.** Other agents have no hook here yet.
- **Network control is a command-line check only.** `curl --data "$(cat .env)" ...` is denied; the same upload hidden in a script file or another interpreter is not.
- **Registered or recognizable secrets only.** A secret that is neither in the vault nor shaped like a known key may pass.
- **Same-user trust.** Any process running as you can use the daemon.
- **A secret typed into a terminal is visible as you type it.** Pipe it in instead.
- **No `restore` command, on purpose.** Originals are never handed back to the command line.
- **The root key is a file** in the home folder (owner-only), not the OS keychain.
