# veilbridge

The daemon and its command line. `veilbridge daemon` runs the long-lived process that holds your secrets; every other command is a client that talks to it over a private local socket.

> Early version. It finds and replaces secrets in text you give it. It does not yet sit between an agent and its model, so it protects nothing on its own.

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

## Running it today

There is no release, so run it through Docker (see the root README). The daemon and the CLI have to run in the same container, because they talk over a Unix socket in the daemon's home folder.

## Tested

13 end-to-end tests run a real daemon process and drive it only through this command: adding, scanning and sanitizing; stable aliases per session; importing and listing without ever printing a value; stopping the daemon with SIGTERM (it removes its socket) and restarting it with the secrets intact; a clear message from every command when no daemon is running; a second daemon refused; bad input refused; large and oversized input; and two homes that do not share secrets.

In a release build, sanitizing a 7 KB text through the daemon takes 87 µs at p50 and 106 µs at p99.

## Limits

- **Unix only for now.** The CLI and daemon build on Windows but cannot talk to each other there yet (no named pipes).
- **Same-user trust.** Any process running as you can use the daemon.
- **A secret typed into a terminal is visible as you type it.** Pipe it in instead.
- **No `restore` command, on purpose.** Originals are never handed back to the command line.
- **The root key is a file** in the home folder (owner-only), not the OS keychain.
