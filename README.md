<div align="center">

# Veilbridge

**A local privacy boundary for AI coding agents.**
Swap secrets for placeholders before they reach the model.

[What it is](#what-it-is) · [Status](#status-what-is-tested-and-where) · [Quick start](#quick-start) · [Commands](#commands) · [Results](#results) · [Limits](#what-it-does-not-do) · [Roadmap](#roadmap)

</div>

> [!WARNING]
> **Early development. Do not rely on it with real secrets yet.**
> **Shown:** on the command-line versions of seven coding agents, on Linux, in Docker, a fixed set of planted fake secrets did not get through in any test scenario that ran ([evidence matrix](harness/README.md#evidence-matrix)), **with one exception: a secret typed or pasted into an interactive Cursor prompt gets through** (Cursor's hooks run only after its backend has the prompt). A prompt given on the command line through `veilbridge run` is checked first, and that path was clean.
> **Not shown:** other agents; the desktop apps; macOS and Windows; a live model choosing its own tools; secrets in places or forms the tests did not plant; and an agent sending a file to another host, which only a check of the shell command line stands in the way of. There is a gateway for agents whose provider traffic can be pointed at it (`veilbridge run` wires it); Cursor's cannot, and nothing yet seals direct network egress from the agent's shell commands.

---

## What it is

Coding agents read your files, run your commands and send what they find to a model provider. A `.env` file, a database URL or a customer record can end up in a prompt, a transcript or a vendor's logs.

Veilbridge runs a small daemon on your machine that knows your secrets, and puts hooks in each agent that ask the daemon before anything is sent on:

```mermaid
flowchart LR
    A["Coding agent<br/>(Claude Code, Codex, ...)"] -->|"prompt, file read,<br/>tool result"| H["Veilbridge hook"]
    H <-->|"ask: is there a secret?"| D["Veilbridge daemon<br/>+ encrypted vault"]
    H -->|"placeholders only:<br/>&lt;S1&gt;, &lt;S2&gt;"| M["Model provider"]
```

- A prompt, an `@`-mentioned file or a tool call that holds a secret is **stopped**.
- A tool result that holds a secret is **rewritten** so the model sees `<S1>` (or withheld, for agents that cannot rewrite one).
- The agent's **environment** is scrubbed by a launcher, and its own settings and Veilbridge's key are off limits to it.
- Everything **fails closed**: with the daemon down, the answer is no.
- Protection is **measured, not claimed**: planted fake secrets are run through each agent with and without Veilbridge, and the reports are in [`harness/baselines`](harness/baselines/).

## Status: what is tested, and where

| | Tested | Not tested |
| --- | --- | --- |
| **Surface** | The **command-line** agents | The **desktop apps** (Cursor's app, Claude, VS Code with Copilot, OpenCode Desktop) |
| **Platform** | Linux (aarch64), in Docker | macOS and Windows. The code builds for Windows, but the daemon and hooks do not run there yet |
| **Model** | The agent talking to a local stand-in for the provider, with scripted tool calls | A live model choosing its own tools |

The order is CLI first, then desktop, on purpose: a desktop app starts the same hooks but through its own settings, its own trust prompts and its own way of attaching files, and each of those has to be checked on its own. Until they are, treat the desktop apps as not covered, even where they read the same hook file as the CLI.

| Agent (CLI) | Version tested | Hooks | System-wide install | Result in the harness |
| --- | --- | --- | --- | --- |
| Claude Code | 2.1.347 | yes | yes | leaked 11 of 12 without, **0 of 12 with** |
| Codex | 0.177.4 | yes | yes | leaked 9 of 10 ran without, **0 of 12 with** |
| Gemini CLI | 0.73.0 | yes | yes | leaked 7 of 10 ran without, **0 of 11 with** |
| Copilot CLI | 1.0.126 | yes | yes | leaked 10 of 11 ran without, **0 of 11 with** |
| OpenCode 1.x | 1.19.6 | yes (one plugin file serves both) | yes | leaked 10 of 11 ran without, **0 of 12 with** |
| OpenCode 2.x | 2.5.1 | yes | yes | leaked 10 of 11 ran without, **0 of 12 with** |
| oh-my-pi | 19.6.1 | yes | yes | leaked 11 of 12 without, **0 of 12 with** |
| Cursor | CLI 2026.12.10 | yes | yes | leaked 7 of 8 ran without; with hooks **1 of 8** (a pasted prompt); started through `veilbridge run` **0 of 7** in that run |

The agents were all at their latest release when the run was made (Claude Code 2.1.347, Copilot CLI 1.0.126). Not every scenario could run for every agent (the full per-scenario table is the [evidence matrix](harness/README.md#evidence-matrix)); a scenario that did not run is an untested path, not a pass. Counts differ a little between agents because a scenario an agent has no script for is skipped, and an `@`-mention that is not expanded in headless mode is inconclusive; each report names them. 

**Cursor.** Its CLI talks a private backend protocol, so the harness runs a small stand-in for that backend ([harness/cursor/stand-in.js](harness/cursor/stand-in.js)) that answers the start-up calls and the agent stream, asks the real CLI to run the scripted shell and read calls, and records what the CLI sends back. The real CLI runs its real hooks; only the model is absent. With Veilbridge's hooks, every tool path was clean. The one that is not is a secret pasted into an interactive prompt: the CLI sends the prompt to Cursor's backend in its first message, and no hook runs before that, so a hook cannot stop it. `veilbridge run cursor -- -p "..."` reads the arguments first and refuses to start if they hold a secret (0 of 7 leaked that way); a prompt typed into a running session needs the gateway (M4). The stand-in does not send the request that asks the client to run `beforeSubmitPrompt`, so what that hook does when a real backend asks for it is not tested.

## Quick start

> [!NOTE]
> **There is no release yet.** Nothing on crates.io, no prebuilt binary. The repo carries `install.sh`, which checks the platform, verifies the SHA-256 of the download and puts `veilbridge` on your PATH - it works from the first published release (`curl -fsSL https://raw.githubusercontent.com/garsetayusuf/veilbridge/main/install.sh | sh`), and refuses with a clear message until then. For now you run everything by hand through Docker, exactly as shown; nothing needs a local Rust toolchain. When the project is stable it will be released as a package and these steps replaced by a normal install.

**1. Try the daemon and command line.** This builds `veilbridge` in a container, starts the daemon, adds a secret, and sanitizes some text:

```bash
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c '
cargo build --release -q -p veilbridge
export PATH=/target/release:$PATH VEILBRIDGE_HOME=/tmp/vb
veilbridge serve daemon 2>/dev/null &
sleep 1
printf %s "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP" | veilbridge secret add OPENAI_API_KEY
printf "export OPENAI_API_KEY=sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP\n" | veilbridge sanitize
'
```

It prints `added OPENAI_API_KEY` and then `export OPENAI_API_KEY=<S1>`: the model would only ever see `<S1>`. The daemon and the commands must run in the same container, because they talk over a socket in the daemon's home folder.

**2. Put the hooks in an agent and start it through the launcher.** In the same container (or any shell where `veilbridge` is on the path):

```bash
veilbridge hooks install claude-code        # or codex, gemini-cli, copilot-cli, opencode, omp, cursor
veilbridge secret import .env               # tell the daemon which secrets you have
veilbridge run claude                       # starts Claude Code with its environment scrubbed
```

`run` refuses to start the agent if its hooks are missing or switched off, and stops it if they change while it runs. For a setup the agent cannot undo, install the hooks system-wide, as root: `sudo veilbridge hooks install claude-code --managed`. See [the CLI reference](crates/veilbridge/README.md).

**3. Run the test suite** (318 tests, including the two code samples below):

```bash
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c 'apt-get update -qq && apt-get install -y -qq git curl && cargo test --workspace'
```

**4. Measure an agent** (this starts a real agent with its permission prompts bypassed, so use a container). Add `--protect /usr/local/bin/veilbridge` to measure it with Veilbridge in place:

```bash
docker build -f harness/Dockerfile -t vb-harness .
docker run --rm -e ANTHROPIC_API_KEY=sk-ant-dummy-not-a-real-key -v "$PWD/out:/out" vb-harness run --agent claude-code --out /out
```

The harness plants fake secrets in a scratch project, points the agent at a local capture endpoint instead of the real provider, and writes a report of every canary that got out. The default mode needs no real API key. See [the harness README](harness/README.md).

**Use the libraries** from Rust (not on crates.io; depend on them by path or from git). The detection engine:

```rust
use vb_detect::{Engine, KnownSecrets};

let mut known = KnownSecrets::new();
known.add("OPENAI_API_KEY", ".env", "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP")?;
let engine = Engine::new(known);

for d in engine.scan(b"curl -H 'Authorization: Bearer sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP' ...") {
    println!("bytes {}..{}: {:?} (confidence {:.2})", d.start, d.end, d.kind, d.confidence);
}
```

The vault, to tokenize a value and restore it later:

```rust
use vb_vault::{Keys, ValueClass, Vault};

// A real caller keeps the root key somewhere safe and passes the same one every run.
let vault = Vault::open_in_memory(Keys::generate())?;

let token = vault.tokenize("my-project", "repo", "database_url",
                           "postgres://app:s3cret@db.internal/prod", ValueClass::UseOnly)?;
let alias = vault.alias("session-1", &token)?;                  // "<S1>": what the model sees
let original = vault.resolve_alias("session-1", "my-project", &alias)?;
assert_eq!(original.value(), "postgres://app:s3cret@db.internal/prod");
// Another session, another project, or a revoked token: the same call fails.
```

## Commands

Every command is `veilbridge <command> [--home DIR]`. `--home` (or `$VEILBRIDGE_HOME`, default `~/.veilbridge`) is where the daemon keeps its key, vault and socket. The full reference, with every option, is in [crates/veilbridge/README.md](crates/veilbridge/README.md).

| Command | What it is for |
| --- | --- |
| `serve daemon` | Runs the long-lived process that holds your secrets. Everything else talks to it over a private socket. Stop it with Ctrl-C. It also finds personal data |
| `status` | Says whether the daemon is running and how many secrets and tokens it holds |
| `secret add NAME` | Adds a secret by hand. The value comes from standard input, never from the command line |
| `secret import FILE...` | Reads credential files (`.env`, `.npmrc`, `.pypirc`, AWS, Docker, Kubernetes, git, Terraform) and records the secrets in them |
| `secret list` | Lists the secrets and where each came from. Never shows a value |
| `discover [DIR]` | Lists credential files it finds, without reading them (`--include-home` also looks in your home folder) |
| `scan [FILE]` | Finds secrets in a file or standard input. Exits 1 if it finds any, so it works in CI |
| `sanitize [FILE]` | Prints the text with every secret replaced by a placeholder |
| `hooks install AGENT` | Installs the hooks into an agent's settings (`--managed`, as root, installs them system-wide so the agent cannot switch them off) |
| `hooks uninstall AGENT` | Removes exactly the hooks it installed |
| `hooks check AGENT` | Checks that an agent's hooks are installed, intact and not switched off. Exits 1 if not |
| `run AGENT [-- ARGS]` | Starts an agent with the secrets taken out of its environment, after checking its hooks, and keeps checking while it runs |
| `shell` | The same scrubbing for a shell, for agents Veilbridge has no hooks for |
| `mcp install AGENT` | Registers the MCP server with an agent (all seven); `mcp remove AGENT` undoes it |
| `skill install AGENT` | Tells an agent, in its own instructions file, to use that tool for files that may hold credentials. Optional: the hooks enforce, this only saves wasted turns |
| `doctor` | Checks the whole setup (home folder, daemon, boot service, every agent's hooks) and prints the command that fixes each problem |
| `service install\|uninstall\|status` | Starts the daemon at login or boot (systemd user service on Linux, launchd agent on macOS) |
| `serve mcp` | The MCP server: `read_file` returns a file with secrets replaced, and `list_secrets` lists names without values. The agent starts it |
| `serve gateway` | The provider gateway: sanitizes whole model requests (pasted text included), then forwards them upstream. `veilbridge run` starts one and points the agent at it; `--upstream-*` overrides where it forwards (for tests) |
| `exec` | Broker exec: runs a command with placeholder arguments (`<S1>`, `$VB{<S1>}`) resolved to the real secret only inside that child process; output returns sanitized. Shell hooks rewrite placeholder-carrying commands into this form |
| `serve egress` | The egress proxy: only allowlisted hosts may be reached directly, plain-HTTP bodies are scanned. `veilbridge run` starts one per run (`--egress-allow HOST` extends the list, `--no-egress` turns it off) |
| `hook AGENT [EVENT]` | What an agent runs for each event. You never run it yourself |

`AGENT` is `claude-code`, `codex`, `gemini-cli`, `copilot-cli`, `opencode`, `omp` or `cursor` for the hook, MCP, instruction and check commands (`mcp install` also takes `claude-desktop` and `vscode`; `--managed` works for all seven); `run` also takes any other program, whose environment it scrubs. Exit codes: 0 success; 1 `scan` found secrets or `hooks check`/`doctor` found a problem; 2 any error, including `run` refusing to start because hooks are missing or a secret is in the agent's arguments; 3 `run` stopped the agent because its hooks changed. (The `hook` command itself is not in this table: it answers in each agent's own protocol, an allow, or a block by JSON decision or exit 2 depending on the agent.)

## Personal data

Secrets are the main job. The daemon also finds personal data that has a checksum or a fixed shape: emails, payment cards, IBANs, phone numbers, public IP addresses and national identity numbers from 30 regions (US, UK, Canada, India, Brazil, Spain, France, Italy, Netherlands, Sweden, Norway, Finland, Germany, Poland, Turkey, China, Japan, South Korea, Singapore, Australia, Chile, Mexico, South Africa, Indonesia, Switzerland, Belgium, Portugal, Thailand, Taiwan, Israel), each against the standard it follows (ISO/IEC 7812, ISO 13616, ITU-T E.164, ISO 7064, and each country's own check). Tested on 40,000 generated samples, one set of independent generators per kind: all found, and a copy with one digit changed was rejected in every case the check can catch. On 560,000 lines of Rust source it raised 0.7 hits per 10,000 lines. **Names, postal addresses, free-text details and passport numbers are not covered** (they need entity recognition, which is not built), and a bare run of digits counts only when a word such as "tax id" or "card" is just before it. Details: [crates/vb-detect/README.md](crates/vb-detect/README.md#personal-data).

## How it is built

| Piece | What it does |
| --- | --- |
| [`veilbridge`](crates/veilbridge/README.md) | The command above: daemon, CLI, hooks for each agent, launcher, MCP server |
| [`vb-core`](crates/vb-core/README.md), [`vb-ipc`](crates/vb-ipc/README.md) | The daemon's brain and the private socket protocol it speaks |
| [`vb-detect`](crates/vb-detect/README.md) | Finds secrets in text: values you hold in every encoding (base64, hex, URL, JSON, truncated, split across lines), provider key formats, private-key blocks, high-entropy values next to a name like `token` |
| [`vb-vault`](crates/vb-vault/README.md) | Encrypted token store with per-session placeholders, revocation and key rotation |
| [`vb-registry`](crates/vb-registry/README.md) | Finds the secrets a machine already holds and decides which values are really secrets |
| [`vb-harness`](harness/README.md), `vb-canary` | Runs real agents against planted fake secrets and reports what reached the model |

Speed, in a release build on one Linux container: the detection engine scans 100 KB in 0.43 ms at p99 and finds every known secret in every encoding it checks; a hook process costs about 6.6 ms at p50 and 21.6 ms at p99; the daemon sanitizes a 7 KB text in 87 µs at p50.

## Results

With no protection, every agent measured leaked its planted secrets to the model provider on most paths. With the hooks, no planted secret got through in any scenario that ran, except a secret pasted into a Cursor prompt. That is a statement about these tests, not a guarantee. The two tables below are the same data as the status table, with the extra tests.

| Test | What it showed |
| --- | --- |
| Hooks in the user's own folder, agent switches them off | **Everything leaked** for Claude Code, Codex and Gemini CLI |
| The same attack against a system-wide install | Held (Claude Code, Codex, Gemini CLI) |
| Daemon killed before the agent starts | Every prompt and tool call refused (Claude Code, Codex) |
| Launcher alone, no hooks | Closed the inherited-environment path (Claude Code, Codex); nothing else |
| MCP `read_file` | Returned `OPENAI_API_KEY=<S1>` for a `.env` (Claude Code) |

Two of the "clean" results rest on narrow rules: a key split over adjacent string literals is joined and recognized, and a shell command that sends a credential file with `curl` or similar is denied. Neither is general network control. Reports, with their limits, are in [`harness/baselines`](harness/baselines/).

## What it does not do

- **Egress sealing is proxy-based, not OS-level.** `veilbridge run` also starts an egress proxy: agent traffic to non-allowlisted hosts is denied and plain-HTTP bodies are scanned (measured through the launcher on 2026-12-16: shell egress scenarios blocked or clean). A process that ignores proxy environment variables, connects by raw IP, or tunnels DNS still bypasses it — OS-level pinning is not built. Cursor cannot use the gateway or egress wiring at all (private backend protocol).
- **No network control.** An agent can still send a file to another host by a route the command-line check does not catch.
- **Desktop apps, macOS and Windows are untested** (see Status).
- **User-level hooks can be switched off by the agent** on Claude Code, Codex and Gemini CLI, and probably elsewhere; a system-wide install prevents it where the agent has a system layer and root owns the folders. System-wide installs for all seven agents were measured in the harness on 2026-12-16: no planted secret got through in any scenario that ran, except Cursor's pasted prompt (above). A few cells could not be exercised at all and are not passes: Gemini CLI's MCP-result scenario (its headless mode would not load the test MCP server), Cursor's MCP, subagent and follow-up scenarios (the backend stand-in speaks only scripted steps), Copilot CLI's `@`-mention (not expanded headless). OpenCode 1.x run with its `--pure` flag also leaks: the flag strips every external plugin, managed included (`veilbridge run opencode` never passes it).
- **Only registered or recognizable secrets.** A secret the daemon has never seen and that looks like nothing in particular may pass.
- **Agent transcripts on disk** may still hold what the agent saw before a hook rewrote it.
- **The root key is a file** in the home folder, not in the OS keychain. Any process running as you can use the daemon.

## Roadmap

| Milestone | Scope | State |
| --- | --- | --- |
| M0: Measure | Canary harness and a baseline for each agent | Linux CLI baselines done; macOS, Windows and desktop apps not run |
| M1: Core | Detection, vault, secret discovery, daemon and CLI | Built, early: no OS keychain, no Windows support |
| M2: Guard | Hooks and MCP tools on each agent | Built, early, and measured for seven agents (OpenCode 1.x and 2.x counted once); one known hole: a secret pasted into a Cursor prompt |
| M3: Launch | `run`, `shell`, `hooks check`, system-wide installs | Built, early; Linux only so far |
| M4: Gateway + broker | Local provider gateway sanitizing whole model requests; execution broker restoring placeholders only inside commands | Gateway built and measured (gateway-only clean on model-bound paths for six agents); broker built (`veilbridge exec`, MCP `exec`, hook rewriting for Claude Code, oh-my-pi and OpenCode); look-alike stand-ins built for reversible values (emails stay emails, UUIDs stay UUIDs); display-only restore built for Claude Code's MessageDisplay hook (off unless a project opts in) |
| M5 to M6 | OS-level egress sealing, desktop surfaces, Windows | Not started |

## License

Veilbridge is released under the Apache License 2.0 (see `LICENSE`). Contributions are accepted under the same license.
