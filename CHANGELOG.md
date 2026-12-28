# Changelog

All notable changes to this project are documented here. The format is [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Pre-releases ship as `0.1.0-alpha.N` / `0.1.0-beta.N` before `0.1.0`; the current final target is `2.0.0`.

## [0.9.0] - 2026-12-29

**This release breaks old commands and flags.** Every removed form exits 2 with `veilbridge: --x was removed.` and one exact `fix:` line naming its replacement. There are no hidden flags or aliases: `-h` and `--help` list the same flags for every command.

| Removed | Use instead |
| --- | --- |
| `hooks`, `mcp`, `skill` (and their subcommands) | `veilbridge agent install\|remove\|check <agent>` |
| `run`/`shell` `--config-dir` | the agent's own variable (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `GEMINI_CLI_HOME`, `COPILOT_HOME`, `CURSOR_CONFIG_DIR`, `OPENCODE_CONFIG_DIR`, `PI_CODING_AGENT_DIR`) |
| `--system-dir`, `--managed-dir` | `VEILBRIDGE_SYSTEM_DIR`, `VEILBRIDGE_MANAGED_DIR` |
| `--strict`, `--require-seal` | policy `strict = "required"` (Linux only) |
| `--require-managed` | policy `require_managed` |
| `--allow-unprotected`, `--no-landlock`, `--no-gateway`, `--no-dashboard` | removed: protection is always on |
| `--egress-allow`, `serve egress --allow` | policy `egress_allow` |
| `--register`, `--no-register`, `--include-home` on `run` | `veilbridge secret discover`, then `secret import` |
| `--remove`, `--keep-daemon`, `--check-secs` | removed |
| `setup --agents`, `--no-service`, `--import` | `veilbridge setup`, `veilbridge secret import` |
| `update --check`, `--restart` | `veilbridge update` |
| `update --base-url` | `VEILBRIDGE_BASE_URL` |
| `update --dest`, `service --dir`, `--no-activate` | removed; tests use a temporary `HOME` and fake service tools |
| `serve gateway --upstream-*` | `VEILBRIDGE_GATEWAY_UPSTREAM_ANTHROPIC`, `_OPENAI`, `_GOOGLE` |

### Added

- **`veilbridge agent install|remove|check <agent>`:** one command for an agent's hooks, MCP registration and instructions; `check` reports each of the three.
- **`require_managed` policy key:** refuses a launch whose hooks are not system-wide (managed), from the user or managed policy layer, never the project one.

### Changed

- **A smaller CLI:** `run`/`shell` keep only `--keep` and `--dry-run`; `setup` keeps only `--yes`; `update` and `service` have no flags; `serve gateway`/`serve egress` keep only `--port`; protection is always on and stricter behavior lives in the policy file.
- **`--help` lists every environment variable the CLI reads.**
- **`lib.rs` is split into one module per command group** (moves only), and every per-agent rule lives in one `AgentSpec` table.
- **The dashboard can edit strict mode and allowed hosts** (password re-confirmed, managed policy read-only) and shows each agent's resolved folders with their source.

### Fixed

- **The installer makes `veilbridge` usable in the terminal that ran it** by linking it into a PATH folder under the home; `uninstall --all` removes that link.
- **The OpenCode plugin scrubs a tool result's text fields in place** instead of replacing the result object.

## [0.8.8] - 2026-12-28

### Changed

- **Every per-agent rule now lives in one table** (`AgentSpec`): program, config variable and folder, settings file, hook events, MCP registration shape, instructions file, managed mechanism, system folders, gateway wiring, kept variables, egress hosts and transcript folders. No behavior change.
- **Readable release asset names:** releases publish `veilbridge-linux-x86_64.tar.gz`, `veilbridge-linux-aarch64.tar.gz`, `veilbridge-macos-aarch64.tar.gz` and `veilbridge-macos-x86_64.tar.gz` instead of the Rust target triples. `install.sh` and `veilbridge update` still read the old triple names from earlier releases.

### Fixed

- **The installer makes `veilbridge` usable in the terminal that ran it:** it links the binary into a writable folder that is already on PATH under your home (such as `~/.local/bin`), instead of only editing shell startup files that the current shell has not read yet.
- **The OpenCode plugin no longer replaces a tool's result object with a string:** it scrubs the result's text fields in place, so OpenCode can keep using the result.
- **`uninstall --all` also removes the installer's PATH link,** not only the shell startup lines.

## [0.8.7] - 2026-12-28

### Added

- **A guided CLI:** `veilbridge` on a terminal is a small menu (set up, status, doctor, run an agent, secrets, agents, uninstall); `veilbridge setup` walks through agent selection, the boot service and an optional import with a plan before it changes anything; `veilbridge doctor` can apply its safe fixes; `veilbridge uninstall` asks how much to remove. Errors keep the missing argument and suggest the closest command, each with one exact `fix:` line.
- **`veilbridge setup`:** sets up the daemon, boot service and detected coding agents; `--agents a,b`, `--yes`, `--no-service` and `--import FILE` are supported. `--yes` never imports secrets. Without a terminal it prints the equivalent commands and exits 2.
- **`uninstall --all` and `uninstall --purge`:** `--all` also removes the boot service, installed binary and installer PATH lines; `--purge` also removes the vault and root key after confirming `delete my secrets` on a terminal.
- **The dashboard stays in step with the terminal:** it reloads within about a second of a change made in the terminal, and the Agents page can add and remove each agent's MCP server and instructions.

### Changed

- **A shorter README**, with files, environment variables and policy keys moved to the command reference.
- **Internal team notes and audit reports are no longer tracked.**
- **The installer keeps `~/.veilbridge` private** (0700 even under a permissive umask) and asks before removing an older `veilbridge` found earlier on PATH; without a terminal it warns and shows the command to remove it.
- **The dashboard follows the design standard more closely:** shared KPI type, consistent status and verdict badges, one table padding with a sticky first column, strong borders on outline controls, non-assertive informational alerts, working overlay animations and correct page padding.
- **`run --dry-run` starts no gateway, egress proxy or dashboard;** a dashboard that fails to start no longer stops the agent, and the browser opens only until the dashboard account exists.

### Fixed

- **The progress bar no longer prints a shell "No such file or directory" error** before curl has created the download file.
- **Quiet uninstall and status:** no-ops stay silent, `status` reports a missing `codex` as `not installed` rather than `unknown`, and reports the boot service as installed only when its file is there; human output is styled as a quiet console (one line per result, `~` for home paths, `ok`/`warn`/`FAIL`, errors with a `fix:` line).

## [0.8.6] - 2026-12-28

### Added

- **The dashboard follows the design standard more closely:** KPI numbers use the shared type token, status and verdict badges are consistent and translated, tables share one padding and a sticky first column, outline controls use the strong border, informational alerts are no longer assertive live regions, overlay animations work, and page padding matches the layout scale.

- **Prebuilt binaries for macOS:** releases ship `veilbridge-aarch64-apple-darwin.tar.gz` and `veilbridge-x86_64-apple-darwin.tar.gz` alongside the two Linux archives, with one `SHASUMS256.txt` covering all four. `install.sh` and `veilbridge update` download the checksum-verified binary on macOS too; Rust, git and Node are not needed.
- **Release smoke tests:** before a release is published, each real archive is installed through `install.sh` from a local mock release, run, and checked with a registered fake secret; a failure blocks the release. CI builds and smokes the same four archives on every change.

### Changed

- **The installer checks the new binary before installing it:** after verifying the checksum it runs `--version` on the downloaded binary in the temp folder; a binary that cannot run leaves the working install untouched and shows the error. The binary is written beside the old one and renamed over it.
- **The source build is gone from `install.sh`;** it installs a published binary only.
- **The Linux binaries need glibc 2.35 or newer** (built on Ubuntu 22.04).
- **CI and the release workflow use the same pinned Rust toolchain (1.100.1),** so clippy reports the same lints in both.

## [0.8.5] - 2026-12-28

### Fixed

- **The installer can be run again:** a second run stopped after "installed ..." without printing the version or the next steps when the PATH line was already there; now it exits 0 and prints them.
- **Ctrl-C and SIGTERM stop the installer cleanly:** it kills the running download or build, removes the temp folder, and exits 130 (INT) or 143 (TERM) instead of hanging with curl still running.
- **Download errors are reported honestly:** a 404 gets the missing-release hint; network, TLS and other HTTP errors show curl's own message, with or without a terminal (previously every failure said "no release").
- **A truncated `curl | sh` changes nothing:** all logic lives in functions and `main "$@"` is the last line, so a cut-off script runs nothing.
- **macOS bash startup file:** an existing `~/.bash_login` or `~/.profile` is reused for the PATH line instead of creating a new `~/.bash_profile` that would hide it.
- **Source build uses `--locked`** and the installer passes ShellCheck (`${head}[`).
- **Newer clippy:** the PII rules use a range pattern (`b'X'..=b'Z'`) instead of an OR pattern, which failed the v0.8.4 release verify job.

### Added

- **Installer tests in CI:** `scripts/test-install.sh` covers the second run, INT/TERM during a download, 404 vs 500/refused/TLS with and without a pty, a truncated script, and the macOS bash file choice; CI runs ShellCheck and the tests on Linux and macOS.

## [0.8.4] - 2026-12-28

### Added

- **Install on macOS from the same script:** `install.sh` builds the source with cargo (needs Rust and git) instead of refusing; `veilbridge update` says plainly that no published binary exists for macOS and to build from source.
- **A one-line progress bar in the installer:** terminal-wide, with a percentage and a bar, for the download and the source build; non-terminal output stays quiet, without cargo's crate lines.

### Changed

- **The installer puts `veilbridge` in `~/.veilbridge/bin`** and adds that absolute path to PATH in the shell files it finds (zsh, bash, fish), prints the reload command for your shell, and notes an older copy in `~/.local/bin`.
- **CI runs the whole suite natively on macOS and Linux**, repeats it under umask 0002 on Linux, exercises every command and flag with `scripts/cli-surface.sh`, and holds line coverage at 77%.

### Fixed

- **`veilbridge uninstall` and `hooks uninstall` leave a settings file exactly as it was when they removed nothing from it.**
- **Timing tests no longer fail on a loaded machine**, and the egress-proxy test starts from an empty `NO_PROXY` instead of inheriting one.

## [0.8.3] - 2026-12-24

### Added

- **`veilbridge uninstall`:** removes Veilbridge from every agent on this machine - the hooks, the MCP registration and the skill. On a terminal it asks once whether to keep the agents' settings files and backups; scripts and the dashboard get the cleanup. The daemon, its boot service and the vault are left alone.
- **`VEILBRIDGE_SYSTEM_DIR` / `VEILBRIDGE_MANAGED_DIR`:** point the integrity checks at other folders (tests and packaging).

### Changed

- **The docs no longer explain exit codes:** the help footer, both READMEs and the CLI page drop the list; the `hook` note stays.

### Fixed

- **Removing an MCP server leaves the file as it was.** `mcp remove` prunes the empty maps it created and removes the file when its last server goes, for the generic JSON path and for Claude Code's `.claude.json`.
- **`hooks uninstall` takes its leftovers with it.** It removes the backup it made and the settings file when nothing of the user's is left, tidies Cursor's version-only file, and asks on a terminal whether to keep them.
- **Cursor's hook file is restored exactly.** The install keeps a one-time backup, and the uninstall puts the original back when the only difference is the version key it added.
- **OpenCode's default config folder follows `XDG_CONFIG_HOME` when it is set.**
- **`run --config-dir` exports that folder to the agent in its own variable** (`OPENCODE_CONFIG_DIR`, `CLAUDE_CONFIG_DIR`, ...), so the hooks it checked are the ones the agent loads.
- **Errors name the file** when an agent's settings cannot be created, written or replaced.
- **The tests pass on macOS and under any umask.** The update tests assert the documented Linux-only refusal off Linux, and the managed-hook tests set their folders private instead of inheriting the umask.
- **The harness gives its daemon a short home when the output path is long:** a unix socket path is capped at 104 bytes on macOS.

## [0.8.2] - 2026-12-21

### Added

- **`veilbridge uninstall`:** removes Veilbridge from every agent on this machine - the hooks, the MCP registration and the skill. On a terminal it asks once whether to keep the agents' settings files and backups; scripts and the dashboard get the cleanup. The daemon, its boot service and the vault are left alone.

### Fixed

- **Removing an MCP server leaves the file as it was.** `mcp remove` prunes the empty maps it created and removes the file when its last server goes, for the generic JSON path and for Claude Code's `.claude.json`.
- **`hooks uninstall` takes its leftovers with it.** It removes the backup it made and the settings file when nothing of the user's is left, tidies Cursor's version-only file, and asks on a terminal whether to keep them.
- **OpenCode's default config folder follows `XDG_CONFIG_HOME` when it is set.**
- **`run --config-dir` exports that folder to the agent in its own variable** (`OPENCODE_CONFIG_DIR`, `CLAUDE_CONFIG_DIR`, ...), so the hooks it checked are the ones the agent loads. A live OpenCode run showed the raw key reaching the model when the two disagreed.
- **The docs no longer explain exit codes:** the help footer, both READMEs and the CLI page drop the list; the `hook` note stays.

## [0.8.1] - 2026-12-21

### Fixed

- **A rewritten broker command is allowed only where no one can be asked to confirm.** After 0.7.6 a rewrite answered `ask`, which headless runs (and the harness's broker scenario) turn into a denial. It now answers `allow` only in `bypassPermissions` mode, where the user already waived confirmations, and keeps `ask` in every mode that can prompt (default, plan, acceptEdits, auto, dontAsk). The 0.7.6 security property is unchanged.

### Fixed

- **A broker rewrite runs again under `bypassPermissions`:** since 0.7.6 the PreToolUse rewrite answered `ask`, which Claude Code turns into a denial wherever nobody can answer a prompt (headless `-p`, the canary harness), so a command carrying a placeholder never reached the broker. The ask stays in every mode that can prompt; only `bypassPermissions`, where the user has already waived confirmations, answers `allow`.

## [0.8.0] - 2026-12-21

Rule-based recognition for unknown secrets, names and addresses, with gated enforcement, plus the audit and localization fixes.

### Changed

- **`pii_sensitivity` selects thresholds:** `standard` (the default) keeps every personal-data hit as before, `low` keeps only the calibrated high-precision end (`name` 0.62, `address` 0.70, from the PII lab curve), `high` equals `standard` until a detector emits lower-confidence candidates. Names and addresses stay shadow (report-only): neither met the zero-false-positive gate on the dependency source tree (name 473 hits, address 7), so nothing new is enforced. When enforced, a name or address is `use_only` and identity personal data is `redact`.
- **Names and addresses are shadow kinds:** they are still detected, but they are counted (`veilbridge status`, per rule id) and shown (`scan --explain`) instead of being replaced or blocked, until their measured precision gate passes. Structured keys with a human parent (`author:`, `Customer:`, `Kontakt:`, `Nama pelanggan:`) and mailing keys (`billing_address:`, `Anschrift:`, `Alamat:`, `Ship to:`, `Kirim ke:`) now feed them; package manifests are excluded and a bare `name:` is still not matched. The default class when enforced is `use_only` for names and addresses (an agent must read and edit them), `redact` for identity-style personal data.

### Added

- **`veilbridge scan --explain`** names the rule behind each detection (`provider-format:github-token`, `entropy`, `known-value`, `pii:iban`, ...): kinds, offsets and rule ids only, never a value, and never a known secret's name. The JSON scan view carries the rule too.
- **The `pii_sensitivity` policy key** (`low`, `standard`, `high`, default `standard`) is accepted from the user and managed policy layers, and rejected in the project layer like every other control. It selects per-kind confidence thresholds (see the threshold entry below).
- **Report-only structure and keyword rules:** a keyword assignment (`password`, `passwd`, `secret`, `token`, `api_key`) of 8 or more characters in `.env`, JSON, YAML or TOML style, and `Authorization:`/`Bearer` header values, are detected and counted - shown by `scan --explain` and in `veilbridge status` - but never replaced or blocked. Git SHAs, UUIDs, lockfile integrity digests and placeholders/references (`${VAR}`, `process.env.X`, `os.getenv(...)`, `<password>`, `****`, ...) are excluded. Measured on the dependency source tree: 0 false positives.
- **More report-only shapes:** a `Basic` header's pair is decoded and reported when its password part is real (`user:password` stays a placeholder), `--password`/`--token` flag values, a quoted phrase after a password key (`password = "correct horse battery"`), and a 40-character AWS secret access key only within 3 lines or 512 bytes of an `AKIA` id or an `aws_secret_access_key` name - never alone. Measured on the dependency source tree: still 0 false positives.
- **Credential files can be registered at `veilbridge hooks install` and `veilbridge run`:** the project's credential files (`.env`, `.npmrc`, `.aws/credentials`, ...) are listed and their secrets recorded through the registry's existing classification (length, entropy, placeholder and public-name rules), after a preview that lists names only. It asks first on a terminal; `--register` does it unattended, `--include-home` widens the search to your home folder, `--no-register` opts out, and `veilbridge secret remove NAME` undoes one.
- **Three report-only kinds are now enforced:** `header:basic-auth`, `flag:password` and `provider-format:aws-secret-access-key` are replaced by sanitization and block in hooks, the launcher, the gateway and the egress proxy. They had zero false positives on the dependency tree, the fixtures and a near-miss corpus; every other kind stays report-only with its numbers in `docs/team/secrets/01-audit.md`. The per-rule kill switch `VEILBRIDGE_RULES_REPORT_ONLY=rule[,rule]|all` turns any rule back to report-only without a new release.

## [0.7.8] - 2026-12-20

The pattern scanner is about twice as fast.

### Changed

- **Keyword matching runs on a lowercased copy** instead of a case-insensitive regex, which keeps the literal prefilter: 0.172 to 0.013 ms per 100 KB. Offsets are preserved, so every check still reads the original bytes. The fold is ASCII-only now, so an exotic Unicode case-fold input (a Kelvin sign for `k`) would no longer match a keyword.
- **Joined literals are streamed** and gaps checked without allocating: 0.117 to 0.047 ms. Measured end-to-end with 10,000 known secrets: p99 0.56 to 0.37-0.38 ms (target under 0.5), p50 0.43 to 0.27-0.29, with an identical hit dump.

## [0.7.7] - 2026-12-20

Cursor traffic is sanitized by the launcher, and the known-value scan is faster.

### Added

- **The launcher sanitizes Cursor's traffic:** `veilbridge run cursor` starts a local Cursor gateway (`veilbridge serve cursor-gateway`) that multiplexes the CLI's HTTP/1.1 JSON and HTTP/2 Connect-RPC traffic, walks every protobuf message, sends each text field through the daemon, rebuilds the lengths and forwards upstream - failing closed (nothing forwarded) when the daemon cannot answer. The CLI is pointed at it with `--endpoint` and the Cursor endpoint variables, a user endpoint becomes the upstream, auth headers are forwarded, and the gateway stops with the run. `--no-gateway` keeps the old path and says the traffic is not sanitized. This covers the interactive pasted prompt that hooks cannot. Tests use a real daemon and a fake Connect-RPC backend; the real CLI through it is a box step. The walker is shape-based (no schema), so exotic protobuf shapes fail closed rather than pass.

### Changed

- **Known-value matching is faster:** a table-driven `normalize` and a branchless no-hit path (the offset map is built only when a normalized hit needs it) take the 10k-secrets 100 KB scan from 0.35 to 0.25 ms, with an unchanged hit dump over the dependency tree.

## [0.7.6] - 2026-12-20

Security fixes from an independent review, a hardened Cursor gateway, and faster PII scanning.

### Security

- **Broker children are sealed:** the broker now applies the agent's Landlock seal to its child and refuses a working directory inside the daemon home, so a command cannot read `root.key` or `vault.db` (the argv/env string check stays as a second layer).
- **Approvals need a human channel:** the daemon mints a capability key in its sealed home; approving a `human_only` request requires it (the dashboard reads it) or an interactive terminal (`veilbridge approvals approve`). An agent on the socket can no longer approve its own request.
- **Gemini hook failures block:** a timeout, panic or unreachable daemon now answers in Gemini's own block/deny shape instead of exit 2, which Gemini treats as a warning.
- **Broker rewrites ask first:** a rewritten compound tool call returns `ask`, not `allow`, so the user still confirms it.
- **JSON keys are checked:** a secret in a map key withholds the whole value or request instead of passing through.
- **Dashboard setup needs the terminal credential:** `/api/setup` is no longer open, so another local user cannot claim the single account.
- **Landlock seals against resolved paths and fails closed** when no ruleset can be prepared.

### Changed

- **The Cursor gateway is hardened** after its own review: non-protobuf agent-stream bodies fail closed, unclassifiable protobuf payloads are refused, buffering is bounded, Connection-listed headers are stripped, logs carry no query strings, and the harness child is kill-on-drop with a port-race check (13 Node tests).

- **PII scanning runs its detector groups in parallel:** above 8 KB the independent groups scan on threads, with hit order preserved, so results are identical (a unit test compares the parallel scan with the serial groups; the PII corpus and the full hit dump over the dependency tree are unchanged). Measured on the reference Docker corpus: 3.28 → 1.47 ms per 100 KB; with 10,000 secrets and PII the 100 KB probe went from p50 3.48 / p99 5.46 ms to p50 1.07 / p99 2.90 ms.
- **The letter-mixed PII shapes are fused into the shared scans:** the fixed-length word shapes (Taiwan TDC, India PAN, Spain DNI/NIE, Italy codice fiscale, Singapore NRIC, Mexico CURP, Bitcoin addresses) are decided by one word-run pass with their own regexes still confirming each candidate; the national numbers with separators (Swiss AHV, Belgian national number, French NIR, Brazilian CPF/CNPJ, Chilean RUT) run on separator chains; and NINO, HETU and IBAN are walked from their fixed shapes instead of searched for. Fifteen whole-payload regex passes are gone with hit-for-hit identical output: the full hit dump over every `.rs` file of the dependency tree is unchanged, and `pii_bench` still reports the same 765 hits with the same per-kind counts. Measured on the reference Docker corpus, back to back on the same host: 1.48-1.51 → 0.77-0.87 ms per 100 KB; with 10,000 secrets and PII the 100 KB probe went from p50 1.15-1.17 / p99 2.63-2.73 ms to p50 0.62-0.87 / p99 1.14-1.89 ms (two runs each). The 0.5 ms p99 target is still not reached: without PII the same probe measures p99 0.63 ms, so the known-value scan alone is already above it.

## [0.7.5] - 2026-12-20

Faster, leaner and more robust detection, and a quicker daemon.

### Changed

- **PII detection is faster:** the fixed-length digit detectors share one scan over digit runs instead of 11 regex passes over the whole payload (each kind keeps its own validators), and separator-shaped kinds run only on digit/separator chains. Measured: 5.67 -> 3.33 ms per 100 KB on the dependency corpus with the same 765 hits, and 6.16 -> 4.18 ms on a 55.8 MB corpus. PII now runs in the parallel path with known-value and pattern detection on large payloads.
- **Known-value matching skips work when the vault is empty:** `normalize` and the scan return early when no secrets are indexed (0.21 -> 0.00 ms per 100 KB).
- **The daemon batches vault writes:** tokenize, an in-place class reclassification and the alias are one SQLite transaction with cached statements (core bench p99 18.35 -> 1.51 ms, p50 1.74 -> 1.12 ms for 60 secrets in 4 KB).
- **Overlap resolution is O(n log n):** the engine, pattern dedupe and PII resolve no longer compare every hit with every kept one, which removes an algorithmic DoS on large payloads. Output is identical (checked on 20,000 random inputs), and a 100k-hit test bounds the time.
- **The PII detectors are fuzzed too** (the fuzz target previously built the engine without them).
- **Docs corrected from fresh measurements:** the 10,000-secret latency tail no longer reproduces (p99 about 0.92 ms), and the PII speed line says 3.33 ms per 100 KB.

## [0.7.4] - 2026-12-20

Two dashboard fixes found in the box UI walk.

### Fixed

- **The Overview's Requests card** showed the raw key `OVERVIEW.REQUESTS`: the label was missing from every locale. All eight locales now have it, and the locale parity test covers it.
- **The JSON expand icon on Activity and Audit rows** wrapped to the bottom right of a long payload. It is now pinned to the top right of the row, which reserves space for it with right padding.

## [0.7.3] - 2026-12-20

### Changed

- **Sectioned `--help`:** the top-level commands are grouped by purpose (Everyday, Agents, Text tools, Broker, Processes, Maintenance), the help opens with a four-line quick start and ends with the exit codes. A golden test compares every help screen against a committed baseline, so no command or option is lost.
- **Agent aliases everywhere:** `run`, `hooks`, `mcp` and `skill` share one resolver, so `claude`, `gemini`, `copilot` and `cursor-agent` mean the same agent in all of them (the resolved name is printed when an alias is used).

### Added

- **`run --strict` / `shell --strict`:** the same as `strict = "required"` in the policy for one run (managed hooks, a gateway-mediated and file-sealed run), on the same code path; it conflicts with `--allow-unprotected` and `--no-landlock`. A policy can only be stricter, never weaker.
- **Cursor gateway spike:** `harness/cursor/gateway.js` is a local hop that accepts the Cursor CLI's mixed HTTP/1.1 and HTTP/2 Connect-RPC traffic, walks each protobuf message, sends every text field through the daemon, rebuilds the lengths and forwards upstream - failing closed (stream reset, nothing forwarded) when the daemon is unreachable or refuses. It logs counts only, never bodies. `VB_HARNESS_STAND_IN_GATEWAY` runs the harness through it; exercised in the harness against the stand-in; the real CLI is run on the box as part of the release check. The walker is shape-based (no schema), so exotic protobuf shapes remain its documented limit.
- **`status` is a read-only snapshot (`--json` too):** daemon state/version/uptime, boot service, dashboard on port 8666, vault counts, active sessions, policy mode/strictness/error state, pending `human_only` approvals, refusals by kind for the last 24h (kinds and numbers only), and each of the seven agents' hook state and scope. The Status IPC reply's new fields are optional on the wire, so a new CLI works against an old daemon (unknown becomes `-`/null) and an old CLI ignores them. Exit codes are unchanged (0 when the daemon answers, 2 when it does not). It never starts, stops or repairs anything and never checks for updates; `doctor` remains the diagnose-and-fix command.

### Removed

- **Breaking:** `veilbridge discover` was removed; use `veilbridge secret discover`.

### Changed

- **Name detection ignores type words:** a labelled value that is only a type or placeholder word (`first_name: String`, `last_name: Option`) is code, not a person. The false-positive benchmark is otherwise unchanged (765 hits, 1.52 per 10,000 lines on the dependency source tree), because most of its hits are genuine emails, phone numbers and addresses in dependency sources.
- **Pending approvals survive a daemon restart:** the `human_only` queue is saved to a private `approvals.json` in the daemon home (0600, sealed from a launched agent, best effort) and reloaded at startup, with ids continuing after the highest stored one.
- **`update` rolls back and can restart:** a new binary is proven to run in place before the old one is dropped, so a bad release restores the previous binary instead of leaving a broken install; `--restart` restarts the installed daemon service after updating.
- **oh-my-pi managed install warns when it is shadowed:** if another `omp` comes before the system folder on `PATH`, `hooks install omp --managed` says so, because that shell would start the real program without Veilbridge's wrapper (`veilbridge run omp` is the way to be sure).
- **`run`/`shell` help grouped:** the shared flags are grouped by purpose (Environment, Protection, Services, Locations, Tuning) and `-h` shows only the everyday ones, ending with a pointer to `--help` for the rest.

## [0.7.2] - 2026-12-20

`veilbridge update --dest` now compares against the destination's own version.

### Fixed

- **`veilbridge update --dest PATH`** decided whether an install was current by comparing the release with the *running* binary's version, so pointing it at an older installation reported "already up to date" and changed nothing. It now reads the destination's version (when it holds a runnable binary) and updates or reports against that; a fresh destination says "installed" instead of claiming an earlier version was replaced. Regression test: `update_replaces_the_binary_only_after_the_checksum_matches` (an older `--dest` install is updated even when the running binary is newer).

## [0.7.1] - 2026-12-20

### Added

- **`veilbridge update [--check] [--version TAG] [--base-url URL] [--dest PATH]`.** Replaces the running program with a published GitHub release binary, verified against the release's `SHASUMS256.txt`, without reinstalling through `install.sh`. The release layout is the installer's (`veilbridge-<target>.tar.gz` plus `SHASUMS256.txt`); `--version` pins a tag (pre-releases must be named; `VEILBRIDGE_VERSION` is honored when the flag is absent), `--base-url` (or `VEILBRIDGE_BASE_URL`) selects a mirror, and `--dest PATH` installs elsewhere instead of replacing the running binary. The archive is verified before anything is written (a mismatch refuses with exit 2 and leaves the old binary); `--check` downloads and verifies the release, prints the available version and changes nothing; a release that is already the running version is not reinstalled. Otherwise the new binary is written beside the destination and atomically renamed into place, keeping the destination's mode (and making it executable if it was not). Linux only (x86_64/aarch64), the same platform rule as `install.sh`. A running daemon or dashboard keeps the old version until it is restarted.

## [0.7.0] - 2026-12-20

Policy class changes apply in place, `human_only` asks for approval, a display-only CLI, at-rest transcript scrubbing, and deterministic PII/pattern additions.

### Added

- **`mode = "human_only"` approvals.** A broker `exec` that references a session alias answers `approval_required` with an approval id and queues a pending request in memory (TTL 600 s, max 64, single-use, bound to the exact project/session/cwd/argv/env); views expose no secret values — the command is shown as submitted (normally placeholders) and environment variable names only. Commands with no alias still run. CLI: `veilbridge exec` polls for a decision up to `VEILBRIDGE_APPROVAL_TIMEOUT_SECS` (default 120 s) and prints the request and approve instructions; `veilbridge approvals list|approve ID|deny ID` decide; timeout, deny or expiry runs nothing (fail closed). Dashboard: new Approvals page (`/approvals`, sidebar + route, 8 locales) with Approve/Deny for pending rows, backed by `GET /api/approvals` and `POST /api/approvals/decide` `{id, approve}` under the same auth/CSRF rules as other writes. MCP `exec` polls the same way and retries the approved command once.
- **`veilbridge display [--project P] --session S [FILE]`** (stdin default): prints the text with reversible session aliases shown only when the effective display policy (user + managed policy layers' `restore_in_responses` or the 0600 `display-policy.toml`) is `display_only`; honors policy class overrides; secrets and redactions are never restored. Display-only and must never be fed back into agent context; there is still no restore command for agents. The dashboard Playground's "Show reversible values" button is the same display path via `POST /api/display` `{text, session}` → `{text, restored}` (daemon project `dashboard`, same auth/same-origin/CSRF rules as other writes); the Sessions page remains metadata only.
- **`veilbridge scrub [--project P] [--session S] [FILE]`** (stdin default): replaces only registered secret values (raw and known encodings: base64, hex, URL/JSON, truncated, split) with placeholders; pattern and PII detectors do not run, so ordinary text is untouched. A policy class override still applies, and a broken policy falls back to the stored class so a scrub never leaves a value behind.
- **`veilbridge run` at-exit transcript scrub.** After the agent exits, regular UTF-8 files (≤16 MiB, depth ≤8, symlinks skipped, atomic rewrite preserving permissions) modified during the run (2 s slack) in each agent's known plain-text transcript folders are scrubbed with the run's project/session, and the count of occurrences/files (or errors) is printed; it never fails the launch.
- **Detection (deterministic, no NER or model).** New PII kinds: `passport` (6–9 digit candidate only when a passport keyword is within 40 bytes before or 20 bytes after; confidence 0.8), `address` (1–5 digit house number, 1–4 capitalized street tokens, street suffix, optional directional/unit; 0.75), and `name` (only after an honorific or an explicit name label followed by `:`/`=`; bare `name:` is not matched; 0.75). Seven new unknown-secret formats in `patterns.rs`: `gitlab-token`, `npm-token`, `pypi-token`, `huggingface-token`, `sendgrid-key`, `slack-webhook`, `databricks-token`; added to `pattern_recall` generated formats (each reported 100% recall, 0 of 2,000 missed, when run).

### Changed

- **Policy class changes apply in place.** When `classes.<name>` changes the class of a value already tokenized in the vault, sanitizing that value again reclassifies the stored token (re-sealed under the new class, old session aliases cleared) so placeholders, broker and display follow the policy layer (`use_only` ↔ `reversible`). A `redact` override still returns a redaction marker and the broker/display honor it; revoked tokens stay redacted.
- **Docs and evidence.** New `EVIDENCE.md` maps claims and limits to evidence, test commands and outcomes; README, crate READMEs, `install.sh` example, web README and site docs updated for the 0.7.0 commands and limits.

### Fixed

- README's stale current-release line (said `v0.5.0`) and site current-release strings now say `v0.7.0`.
- The hook/MCP/launcher IPC client reconnects once when the daemon closes an idle connection, so a long-running MCP server and the launcher's at-exit transcript scrub keep working after idle gaps.

### Limits

- Open-vocabulary free-text NER (arbitrary names/addresses in prose) is still not built and was explicitly skipped for this release; the new passport/address/name rules are heuristics and can false-positive (`first_name: String`, capitalized prose, a date after a passport keyword).
- Cursor was explicitly skipped for this release: no gateway/egress wiring was added, and its interactive-prompt leak is unchanged. Transcript scrub is at-exit cleanup only: in-flight content is not prevented, and database-backed stores, files over 16 MiB and unregistered secrets are not covered.

## [0.6.0] - 2026-12-20

Clear precedence status in the CLI and dashboard where a higher layer cannot be overridden.

### Changed

- **Hook precedence messages:** while system-wide (managed) hooks are installed, user-level `hooks install AGENT` changes nothing and prints that managed hooks cannot be overridden plus the root update/remove commands; user-level `hooks uninstall AGENT` removes only user-level hooks and says managed hooks remain; managed install notes that user-level hooks are present but ignored; managed uninstall says when user-level hooks become active again (and reports "no managed hooks were installed" when nothing was removed); `hooks check` labels the managed layer as system-wide and not overridable.
- **Dashboard precedence:** Agents page shows that managed hooks cannot be overridden at user level and lists the root update/remove commands; `/api/hooks/install`, `/api/hooks/uninstall` and `/api/hooks/repair` return 409 with that message for a managed agent. Policies marks project-layer entries as "shown only - not enforced" (all 8 locales updated).
- Tests: integration coverage for the hook precedence messages.

## [0.5.0] - 2026-12-20

Removed the out-of-scope network-sealing additions and improved the dashboard JSON dialog.

### Changed

- **Removed out-of-scope network sealing.** The network-namespace sealing, Landlock TCP port pinning, Unix-socket relays and host forwarders added after 0.2.2 are removed from the tree and from the command surface: `--no-net-seal`/`--net-allow` are gone from `run`/`shell`, and the hidden `relay`/`forward` helpers and internal Unix-socket flags are gone. `veilbridge run` no longer creates a network namespace or installs Landlock TCP rules; `--require-seal` and `strict = "required"` cover Landlock file sealing only (key, vault, `policy.toml`, `display-policy.toml`). Egress control is the egress proxy plus the shell-command rule.
- **Removed the out-of-scope cross-platform CI job** added in 0.3.0.
- **Dashboard JSON dialog:** the Copy action moved into the code block header; Activity/Audit JSON dialogs show the entry's agent badge and event (for example `PreToolUse`) beside the title.

## [0.4.0] - 2026-12-19

Linux agents launched by `veilbridge run` are sealed in a loopback-only network namespace.

### Changed

- **Network namespace sealing (Linux; removed in 0.5.0):** the launcher's seal helper enters a user + network namespace (mapping the caller's uid to itself so agents do not see root), brings loopback up, and starts tiny relays inside the namespace that forward the gateway and egress-proxy ports to private host Unix sockets (`--unix-socket`, internal). The agent's process tree therefore has no route for TCP, UDP, DNS, QUIC or ICMP; `--net-allow PORT` adds a host-side Unix-to-TCP forwarder plus in-namespace relay for a host loopback service. Where user namespaces are restricted (some containers) it falls back to Landlock ABI 4+ TCP port pinning; `--require-seal`/`strict = required` fail when neither is available, and a namespace that was created but cannot be configured stops the launch instead of running without a route. Socket files and forwarders are cleaned up on exit; relays terminate with their parent.
- **Limits:** host Unix sockets remain reachable from inside the namespace (a local daemon such as a container runtime socket is outside this boundary); Cursor gets no gateway/egress wiring and therefore no namespace; the Landlock fallback is port-scoped and does not cover UDP/DNS.
- Gateway and egress proxy accept an optional Unix listener; egress proxy handles TCP and Unix client streams uniformly.

## [0.3.0] - 2026-12-19

Policy enforcement for every key, TCP egress pinning on Linux, and a zero-waiver release gate.

### Changed

- **All policy keys are enforced** from the user and managed layers only (the agent-writable project file is never enforced), fail closed on any policy error:
  - `classes.<name>` overrides the value class during sanitization; names are vault entity types (`DATABASE_URL`, `pii_email`, ...) with optional `*` wildcards; a `redact` override also wins for values that were tokenized earlier, and the broker and display path honor the effective class.
  - `mode = "human_only"` refuses automatic restoration of aliases in the broker (`not_permitted`); commands that reference no alias still run.
  - `restore_in_responses` set explicitly by a policy layer decides screen restoration and wins over the legacy private display-policy file; when no layer sets it, the existing toggle still works. The dashboard reports the effective value, its source and whether it is editable, and returns 409 for writes when a policy layer controls it.
  - `strict` is applied by the launcher: `off` keeps the flags, `preferred` warns when hooks are user-level or sealing is unavailable, `required` demands managed hooks and a gateway-mediated sealed run and refuses `--allow-unprotected`, `--no-landlock`, `--no-net-seal` and targets with no gateway (including Cursor).
  - `policy.toml` and `display-policy.toml` are created private at daemon startup and sealed like the key and vault.
- **TCP egress pinning (partial; removed in 0.5.0):** on Linux with Landlock ABI 4+ the launcher's seal helper restricts `connect()` in the agent's process tree to the gateway and egress-proxy ports (plus `--net-allow PORT`); `--no-net-seal` opts out. UDP, DNS, QUIC, inbound binds and address scoping are not covered, and a port-scoped rule can be reached on another host listening on the same port. Kernels older than ABI 4 keep file sealing only; `--require-seal` refuses when the pinning it needs is unavailable.
- **Release gate:** `vb-harness` derives `not_applicable` for an unexpanded `@`-mention marker when the agent otherwise succeeded; the gate reports `n/a` cells without a waiver, and the shipped manifest now declares zero waivers (Cursor CLI and Copilot CLI S02 are n/a; Cursor must still be launcher-measured). `GATE: PASS` on the seven-agent box sweep.
- **Cross-platform:** macOS tests fixed (portable `/bin/sh` probes, hermetic omp resolution) and a CI job runs `cargo check --workspace --all-targets` plus the core crates' tests on macOS and Windows; Windows compilation fixed for the SealExec arm and `sh_quote`.

## [0.2.2] - 2026-12-19

Managed-hooks fixes found while testing `--managed` on every agent, plus security hardening from an internal review.

### Fixed

- Gemini CLI's managed hook check now expects the wrapper command with its event argument, so `veilbridge hooks check gemini-cli`, `doctor` and `veilbridge run --require-managed gemini` report managed hooks instead of "missing or points elsewhere".
- `sudo veilbridge hooks install omp --managed` now finds the real `omp` in the invoking user's `~/.local/bin/omp` when sudo's secure PATH does not include it (the official installer's location). A real managed Claude Code session was verified to block a prompt containing a registered secret.
- Egress proxy plain-HTTP upstream chaining forwards exactly one request per connection (`Connection: close`, no client bytes relayed after it), rebuilds the absolute target and `Host` header from the parsed URI instead of the raw request line, strips client framing headers, rejects credentials in the target, and times out a stalled upstream response head. Previously a second keep-alive request on the same connection reached the upstream proxy without an allowlist check or body scan.
- When the gateway is on, provider hosts named in a policy `egress_allow` are dropped from the egress allowlist like the agents' built-in ones, so an allowlisted provider cannot bypass the gateway's sanitizing; a bring-your-own-key host still stays reachable.
- The launcher validates the user and managed policy for every agent, Cursor included, so any launch fails closed on a broken policy. Managed policy files that are dangling symlinks or not regular files are reported as errors instead of silently skipped.
- The gateway honors `HTTPS_PROXY`/`HTTP_PROXY`/`ALL_PROXY` and `NO_PROXY` from the environment (reqwest `system-proxy`), so model traffic also works on proxy-only networks.
- Release gate: a waiver only covers the cell status it names (`inconclusive`, `skipped` or `missing`); a leaked cell always fails and the manifest loader rejects a waiver for a leak. A Cursor report must come from the launcher (`launched_by`), or the gate fails the agent.
- Activity: the OpenCode and oh-my-pi plugins set their agent name after the payload so event data cannot override it; `denials.log` replaces CR/LF in the event argument and reason.
- Docs and site corrected: current release version, read-model wording, Gemini CLI MCP-result measurement, Cursor baseline wording, and the egress chaining limits (SOCKS and proxy authentication unsupported).

## [0.2.1] - 2026-12-19

Dashboard follow-up: the UI fixes from feedback, and agent names in Activity.

### Fixed

- Policies: the project path Input and the Refresh button align on one row (hint below, stacks full width below `sm`); the icon swaps for the spinner while loading so the button keeps its width.
- Secrets: the remove/trash action uses the destructive button style (danger fill, white icon) and keeps the destructive confirmation.
- Activity/Audit: rows whose payload is JSON are clickable and open a wide dialog with the pretty-printed JSON and a copy button; Sessions rows open the same dialog with the session JSON. New strings translated in all 8 locales.
- Activity now records OpenCode and oh-my-pi refusals under `opencode` and `omp` instead of `shim` (the plugins include their agent name in shim payloads).
- The managed wrapper test retries on a transient `ETXTBSY` when executing a freshly written script (CI flake).

## [0.2.0] - 2026-12-19

Feature release: policy enforcement for two allowlists, egress proxy chaining, a machine-checkable release gate, harness fixes and CLI cleanup.

### Changed

- Cursor CLI in the canary harness: the backend stand-in now speaks the subagent exec message and continues the script across the subagent's second stream, so the subagent-read scenario (S07) runs. It leaks unprotected and is clean with Veilbridge (the subagent's read is denied). Measured through the launcher (`veilbridge run cursor`), the full suite is clean or blocked, with S01 blocked before launch and only the headless `@`-mention (S02) inconclusive.
- Policy enforcement (partial): `egress_allow` and `providers_allow` are enforced from the user and managed layers by the launcher, the gateway and the egress proxy, fail closed (the project file cannot widen them). `mode`, `strict`, `restore_in_responses` and `classes` remain a read model only. Dashboard, README and site copy updated.
- Machine-checkable release gate: `vb-harness gate --dir <sweep dir>` checks a protected sweep against `harness/gate.toml` (every agent and scenario clean or blocked; waivers only for inconclusive cells, with owner, expiry and compensating control; a leak never passes) and exits 1 on any failure.
- The egress proxy chains through a plain `http://` proxy from `HTTPS_PROXY`/`HTTP_PROXY` when one is set (loopback and `NO_PROXY` targets stay direct; SOCKS and proxy authentication are not supported by the egress proxy), so `veilbridge run` works on machines that only reach the internet through a local or corporate HTTP proxy (found while verifying the release on a fresh Linux VM; the gateway honors the same proxy variables since 0.2.2).
- `veilbridge run opencode` allows `opencode.ai` by default: OpenCode's hosted/free models call it, and the egress proxy blocked it before (found on the same fresh VM).

### Removed

- `--no-egress` from `veilbridge run` and `veilbridge shell`: the egress proxy chains to an upstream HTTP proxy when needed instead of requiring the opt-out.

## [0.1.0] - 2026-12-19

First stable release of the `0.1` line. No code changed since `0.1.0-beta.1`; this release closes the first public pre-release cycle (`alpha.1`, `alpha.2`, `beta.1`) after installs, upgrades and measurements on real Linux machines.

### Changed

- Promoted `0.1.0-beta.1` to the stable `0.1.0` release; `latest` now resolves to this release, so the unpinned installer command installs it without `VEILBRIDGE_VERSION`.
- README, crate README and website updated for the stable release; the release gate for `2.0.0` stays documented.

## [0.1.0-beta.1] - 2026-12-19

First beta pre-release. No runtime behaviour changed since `alpha.2`; this release updates the measured evidence and documentation.

### Changed

- Cursor CLI in the canary harness: the backend stand-in now speaks the MCP and hook exec messages and ends each turn with a conversation checkpoint, so the MCP-result (S06) and follow-up (S10) scenarios run for Cursor. Both leak unprotected and are clean or denied with Veilbridge. The backend-requested `beforeSubmitPrompt` hook runs and Veilbridge answers `continue:false`, but the prompt is already in the run request, so Cursor's pasted-prompt leak (S01) stays documented; the subagent scenario (S07) and `@`-mention (S02) remain unmeasured.
- README, crate README, harness matrix and website updated with the new Cursor and Gemini S06 measurements; the release gate for `2.0.0` lists the open items.

## [0.1.0-alpha.2] - 2026-12-19

Fixes found while testing `v0.1.0-alpha.1` on real Linux machines, and a harness gap closed.

### Fixed

- Secret names keep their original case across a daemon restart: a secret added as `MIXED_CASE_KEY` is listed as `MIXED_CASE_KEY` and removed by that spelling. `veilbridge secret remove` also resolves a unique case-insensitive name and clears lowercase vault entities written by earlier versions.
- `install.sh`'s missing-release message now says that GitHub's "latest" skips pre-releases and that a pre-release is installed by pinning `VEILBRIDGE_VERSION`.

### Changed

- The canary harness now runs the Gemini CLI MCP-result scenario (S06): the canary MCP server is registered in Gemini's user-scope settings file, where headless mode loads it before the first turn. Unprotected S06 leaks; protected S06 is clean, and the full protected Gemini suite is 12 of 12 clean or blocked.
- The README's roadmap states the release gate for `2.0.0`: every agent must pass every harness scenario (clean or blocked, zero leaked) at a pinned version; an untested or inconclusive cell is not a pass.

## [0.1.0-alpha.1] - 2026-12-19

First public pre-release. Linux x86_64 and aarch64 only. Early development — do not rely on it with real secrets yet.

### Added

- The daemon: a local secret registry and vault (sealed values, per-session aliases) over a private Unix-socket IPC with peer-credential checks, timeouts and fail-closed handling.
- Secret detection and sanitization: 40 secret and personal-data kinds across 30 regions, every encoding of a known value, and format-valid stand-ins for reversible values.
- Personal-data detection for emails, payment cards, IBANs, phone numbers, public IP addresses, Bitcoin addresses and national identity numbers from 30 regions, each with its standard's check; scan filters by region group and country.
- Agent hooks for Claude Code, Codex, Gemini CLI, Copilot CLI, Cursor, OpenCode and oh-my-pi, as user-level or managed (system-wide) installs, with integrity checks.
- The provider gateway: sanitizes model requests for Anthropic, OpenAI and Gemini wire formats, streaming and not, and fails closed.
- The execution broker (`veilbridge exec`, the MCP `exec` tool): restores aliases inside one command only and sanitizes its output.
- The egress proxy: host allowlist and plain-HTTP body scanning, started per run by `veilbridge run` (`--egress-allow`, `--no-egress`).
- Landlock file sealing for the daemon's key and vault.
- The MCP server (`veilbridge serve mcp`): `read_file`, `list_secrets` and `exec`, with `mcp install` / `mcp remove` registration for the agents.
- Skill instructions (`skill install` / `skill remove`): optional, cooperative guidance to use the sanitized MCP `read_file` tool instead of reading credential files raw.
- Display-only restoration on Claude Code's `MessageDisplay` hook: reversible values can be shown as their originals on the user's screen while the model still sees the stand-ins. It is the user's policy, stored in `~/.veilbridge/display-policy.toml` (owner-only) and set with the dashboard Policies switch; it is off by default, secrets and redactions are never restored, and a project file cannot opt itself in.
- The local web dashboard console (`veilbridge serve dashboard`, also started per run by `veilbridge run`): loopback-only, one local account with first-run setup, a one-time launch link exchanged for an HttpOnly session cookie, a separate API bearer token, 15-minute idle / 8-hour absolute sessions, and a per-session CSRF header on cookie-authenticated writes. Pages: Overview, Secrets (add, import, remove), Policies, Agents, Activity, Sessions, Playground, Audit, Status, Doctor and Settings. `veilbridge dashboard reset-password` resets the account password from standard input.
- The policy read model: project `.veilbridge.toml`, user `<home>/policy.toml` and managed `/etc/veilbridge/policy.d/*.toml` are merged per project and shown in the dashboard, with the source of each key and managed keys locked. It is a read model only — gateway, egress and value-class entries are not enforced yet; invalid, unknown or unreadable files are reported as errors and must make the read model untrusted (fail closed).
- Session tracking in the daemon: in-memory, bounded sessions with project, first/last seen time and request count, shown on the dashboard Sessions page and through `GET /api/sessions`.
- Secret removal: `veilbridge secret remove NAME` removes a registered secret by name (registry entry and vault token), and the dashboard Secret remove action calls `POST /api/secrets/remove`.
- `veilbridge run` launches an agent with a scrubbed environment, a provider gateway, an egress proxy, the dashboard and continuous hook checks; `veilbridge shell` does the same scrubbing for a shell. `veilbridge run` also refuses a command-line prompt that holds a secret and agent flags that would strip Veilbridge's plugin.
- `veilbridge doctor` and `veilbridge service install|uninstall|status`: setup checks with fix commands, and a systemd user service or launchd agent for the daemon.
- The installer `install.sh` (platform check, SHA-256 verification against the release's `SHASUMS256.txt`, install to `~/.local/bin` by default, `VEILBRIDGE_VERSION` to pin a release) and the GitHub release workflow that builds the dashboard, embeds it in the binary, and publishes Linux x86_64/aarch64 tarballs with checksums. Pre-releases are published as GitHub pre-releases, so they must be pinned with `VEILBRIDGE_VERSION`.
- The canary harness (`vb-harness`) and its committed baselines for measuring what an agent leaks.



- **PII scanning runs its detector groups in parallel:** above 8 KB the independent groups scan on threads, with hit order preserved, so results are identical (a unit test compares the parallel scan with the serial groups; the PII corpus and the full hit dump over the dependency tree are unchanged). Measured on the reference Docker corpus: 3.28 → 1.47 ms per 100 KB; with 10,000 secrets and PII the 100 KB probe went from p50 3.48 / p99 5.46 ms to p50 1.07 / p99 2.90 ms.
- **The letter-mixed PII shapes are fused into the shared scans:** the fixed-length word shapes (Taiwan TDC, India PAN, Spain DNI/NIE, Italy codice fiscale, Singapore NRIC, Mexico CURP, Bitcoin addresses) are decided by one word-run pass with their own regexes still confirming each candidate; the national numbers with separators (Swiss AHV, Belgian national number, French NIR, Brazilian CPF/CNPJ, Chilean RUT) run on separator chains; and NINO, HETU and IBAN are walked from their fixed shapes instead of searched for. Fifteen whole-payload regex passes are gone with hit-for-hit identical output: the full hit dump over every `.rs` file of the dependency tree is unchanged, and `pii_bench` still reports the same 765 hits with the same per-kind counts. Measured on the reference Docker corpus, back to back on the same host: 1.48-1.51 → 0.77-0.87 ms per 100 KB; with 10,000 secrets and PII the 100 KB probe went from p50 1.15-1.17 / p99 2.63-2.73 ms to p50 0.62-0.87 / p99 1.14-1.89 ms (two runs each). The 0.5 ms p99 target is still not reached: without PII the same probe measures p99 0.63 ms, so the known-value scan alone is already above it.

## [0.7.5] - 2026-12-20

Faster, leaner and more robust detection, and a quicker daemon.

### Changed

- **PII detection is faster:** the fixed-length digit detectors share one scan over digit runs instead of 11 regex passes over the whole payload (each kind keeps its own validators), and separator-shaped kinds run only on digit/separator chains. Measured: 5.67 -> 3.33 ms per 100 KB on the dependency corpus with the same 765 hits, and 6.16 -> 4.18 ms on a 55.8 MB corpus. PII now runs in the parallel path with known-value and pattern detection on large payloads.
- **Known-value matching skips work when the vault is empty:** `normalize` and the scan return early when no secrets are indexed (0.21 -> 0.00 ms per 100 KB).
- **The daemon batches vault writes:** tokenize, an in-place class reclassification and the alias are one SQLite transaction with cached statements (core bench p99 18.35 -> 1.51 ms, p50 1.74 -> 1.12 ms for 60 secrets in 4 KB).
- **Overlap resolution is O(n log n):** the engine, pattern dedupe and PII resolve no longer compare every hit with every kept one, which removes an algorithmic DoS on large payloads. Output is identical (checked on 20,000 random inputs), and a 100k-hit test bounds the time.
- **The PII detectors are fuzzed too** (the fuzz target previously built the engine without them).
- **Docs corrected from fresh measurements:** the 10,000-secret latency tail no longer reproduces (p99 about 0.92 ms), and the PII speed line says 3.33 ms per 100 KB.

## [0.7.4] - 2026-12-20

Two dashboard fixes found in the box UI walk.

### Fixed

- **The Overview's Requests card** showed the raw key `OVERVIEW.REQUESTS`: the label was missing from every locale. All eight locales now have it, and the locale parity test covers it.
- **The JSON expand icon on Activity and Audit rows** wrapped to the bottom right of a long payload. It is now pinned to the top right of the row, which reserves space for it with right padding.

## [0.7.3] - 2026-12-20

### Changed

- **Sectioned `--help`:** the top-level commands are grouped by purpose (Everyday, Agents, Text tools, Broker, Processes, Maintenance), the help opens with a four-line quick start and ends with the exit codes. A golden test compares every help screen against a committed baseline, so no command or option is lost.
- **Agent aliases everywhere:** `run`, `hooks`, `mcp` and `skill` share one resolver, so `claude`, `gemini`, `copilot` and `cursor-agent` mean the same agent in all of them (the resolved name is printed when an alias is used).

### Added

- **`run --strict` / `shell --strict`:** the same as `strict = "required"` in the policy for one run (managed hooks, a gateway-mediated and file-sealed run), on the same code path; it conflicts with `--allow-unprotected` and `--no-landlock`. A policy can only be stricter, never weaker.
- **Cursor gateway spike:** `harness/cursor/gateway.js` is a local hop that accepts the Cursor CLI's mixed HTTP/1.1 and HTTP/2 Connect-RPC traffic, walks each protobuf message, sends every text field through the daemon, rebuilds the lengths and forwards upstream - failing closed (stream reset, nothing forwarded) when the daemon is unreachable or refuses. It logs counts only, never bodies. `VB_HARNESS_STAND_IN_GATEWAY` runs the harness through it; exercised in the harness against the stand-in; the real CLI is run on the box as part of the release check. The walker is shape-based (no schema), so exotic protobuf shapes remain its documented limit.
- **`status` is a read-only snapshot (`--json` too):** daemon state/version/uptime, boot service, dashboard on port 8666, vault counts, active sessions, policy mode/strictness/error state, pending `human_only` approvals, refusals by kind for the last 24h (kinds and numbers only), and each of the seven agents' hook state and scope. The Status IPC reply's new fields are optional on the wire, so a new CLI works against an old daemon (unknown becomes `-`/null) and an old CLI ignores them. Exit codes are unchanged (0 when the daemon answers, 2 when it does not). It never starts, stops or repairs anything and never checks for updates; `doctor` remains the diagnose-and-fix command.

### Removed

- **Breaking:** `veilbridge discover` was removed; use `veilbridge secret discover`.

### Changed

- **Name detection ignores type words:** a labelled value that is only a type or placeholder word (`first_name: String`, `last_name: Option`) is code, not a person. The false-positive benchmark is otherwise unchanged (765 hits, 1.52 per 10,000 lines on the dependency source tree), because most of its hits are genuine emails, phone numbers and addresses in dependency sources.
- **Pending approvals survive a daemon restart:** the `human_only` queue is saved to a private `approvals.json` in the daemon home (0600, sealed from a launched agent, best effort) and reloaded at startup, with ids continuing after the highest stored one.
- **`update` rolls back and can restart:** a new binary is proven to run in place before the old one is dropped, so a bad release restores the previous binary instead of leaving a broken install; `--restart` restarts the installed daemon service after updating.
- **oh-my-pi managed install warns when it is shadowed:** if another `omp` comes before the system folder on `PATH`, `hooks install omp --managed` says so, because that shell would start the real program without Veilbridge's wrapper (`veilbridge run omp` is the way to be sure).
- **`run`/`shell` help grouped:** the shared flags are grouped by purpose (Environment, Protection, Services, Locations, Tuning) and `-h` shows only the everyday ones, ending with a pointer to `--help` for the rest.

## [0.7.2] - 2026-12-20

`veilbridge update --dest` now compares against the destination's own version.

### Fixed

- **`veilbridge update --dest PATH`** decided whether an install was current by comparing the release with the *running* binary's version, so pointing it at an older installation reported "already up to date" and changed nothing. It now reads the destination's version (when it holds a runnable binary) and updates or reports against that; a fresh destination says "installed" instead of claiming an earlier version was replaced. Regression test: `update_replaces_the_binary_only_after_the_checksum_matches` (an older `--dest` install is updated even when the running binary is newer).

## [0.7.1] - 2026-12-20

### Added

- **`veilbridge update [--check] [--version TAG] [--base-url URL] [--dest PATH]`.** Replaces the running program with a published GitHub release binary, verified against the release's `SHASUMS256.txt`, without reinstalling through `install.sh`. The release layout is the installer's (`veilbridge-<target>.tar.gz` plus `SHASUMS256.txt`); `--version` pins a tag (pre-releases must be named; `VEILBRIDGE_VERSION` is honored when the flag is absent), `--base-url` (or `VEILBRIDGE_BASE_URL`) selects a mirror, and `--dest PATH` installs elsewhere instead of replacing the running binary. The archive is verified before anything is written (a mismatch refuses with exit 2 and leaves the old binary); `--check` downloads and verifies the release, prints the available version and changes nothing; a release that is already the running version is not reinstalled. Otherwise the new binary is written beside the destination and atomically renamed into place, keeping the destination's mode (and making it executable if it was not). Linux only (x86_64/aarch64), the same platform rule as `install.sh`. A running daemon or dashboard keeps the old version until it is restarted.

## [0.7.0] - 2026-12-20

Policy class changes apply in place, `human_only` asks for approval, a display-only CLI, at-rest transcript scrubbing, and deterministic PII/pattern additions.

### Added

- **`mode = "human_only"` approvals.** A broker `exec` that references a session alias answers `approval_required` with an approval id and queues a pending request in memory (TTL 600 s, max 64, single-use, bound to the exact project/session/cwd/argv/env); views expose no secret values — the command is shown as submitted (normally placeholders) and environment variable names only. Commands with no alias still run. CLI: `veilbridge exec` polls for a decision up to `VEILBRIDGE_APPROVAL_TIMEOUT_SECS` (default 120 s) and prints the request and approve instructions; `veilbridge approvals list|approve ID|deny ID` decide; timeout, deny or expiry runs nothing (fail closed). Dashboard: new Approvals page (`/approvals`, sidebar + route, 8 locales) with Approve/Deny for pending rows, backed by `GET /api/approvals` and `POST /api/approvals/decide` `{id, approve}` under the same auth/CSRF rules as other writes. MCP `exec` polls the same way and retries the approved command once.
- **`veilbridge display [--project P] --session S [FILE]`** (stdin default): prints the text with reversible session aliases shown only when the effective display policy (user + managed policy layers' `restore_in_responses` or the 0600 `display-policy.toml`) is `display_only`; honors policy class overrides; secrets and redactions are never restored. Display-only and must never be fed back into agent context; there is still no restore command for agents. The dashboard Playground's "Show reversible values" button is the same display path via `POST /api/display` `{text, session}` → `{text, restored}` (daemon project `dashboard`, same auth/same-origin/CSRF rules as other writes); the Sessions page remains metadata only.
- **`veilbridge scrub [--project P] [--session S] [FILE]`** (stdin default): replaces only registered secret values (raw and known encodings: base64, hex, URL/JSON, truncated, split) with placeholders; pattern and PII detectors do not run, so ordinary text is untouched. A policy class override still applies, and a broken policy falls back to the stored class so a scrub never leaves a value behind.
- **`veilbridge run` at-exit transcript scrub.** After the agent exits, regular UTF-8 files (≤16 MiB, depth ≤8, symlinks skipped, atomic rewrite preserving permissions) modified during the run (2 s slack) in each agent's known plain-text transcript folders are scrubbed with the run's project/session, and the count of occurrences/files (or errors) is printed; it never fails the launch.
- **Detection (deterministic, no NER or model).** New PII kinds: `passport` (6–9 digit candidate only when a passport keyword is within 40 bytes before or 20 bytes after; confidence 0.8), `address` (1–5 digit house number, 1–4 capitalized street tokens, street suffix, optional directional/unit; 0.75), and `name` (only after an honorific or an explicit name label followed by `:`/`=`; bare `name:` is not matched; 0.75). Seven new unknown-secret formats in `patterns.rs`: `gitlab-token`, `npm-token`, `pypi-token`, `huggingface-token`, `sendgrid-key`, `slack-webhook`, `databricks-token`; added to `pattern_recall` generated formats (each reported 100% recall, 0 of 2,000 missed, when run).

### Changed

- **Policy class changes apply in place.** When `classes.<name>` changes the class of a value already tokenized in the vault, sanitizing that value again reclassifies the stored token (re-sealed under the new class, old session aliases cleared) so placeholders, broker and display follow the policy layer (`use_only` ↔ `reversible`). A `redact` override still returns a redaction marker and the broker/display honor it; revoked tokens stay redacted.
- **Docs and evidence.** New `EVIDENCE.md` maps claims and limits to evidence, test commands and outcomes; README, crate READMEs, `install.sh` example, web README and site docs updated for the 0.7.0 commands and limits.

### Fixed

- README's stale current-release line (said `v0.5.0`) and site current-release strings now say `v0.7.0`.
- The hook/MCP/launcher IPC client reconnects once when the daemon closes an idle connection, so a long-running MCP server and the launcher's at-exit transcript scrub keep working after idle gaps.

### Limits

- Open-vocabulary free-text NER (arbitrary names/addresses in prose) is still not built and was explicitly skipped for this release; the new passport/address/name rules are heuristics and can false-positive (`first_name: String`, capitalized prose, a date after a passport keyword).
- Cursor was explicitly skipped for this release: no gateway/egress wiring was added, and its interactive-prompt leak is unchanged. Transcript scrub is at-exit cleanup only: in-flight content is not prevented, and database-backed stores, files over 16 MiB and unregistered secrets are not covered.

## [0.6.0] - 2026-12-20

Clear precedence status in the CLI and dashboard where a higher layer cannot be overridden.

### Changed

- **Hook precedence messages:** while system-wide (managed) hooks are installed, user-level `hooks install AGENT` changes nothing and prints that managed hooks cannot be overridden plus the root update/remove commands; user-level `hooks uninstall AGENT` removes only user-level hooks and says managed hooks remain; managed install notes that user-level hooks are present but ignored; managed uninstall says when user-level hooks become active again (and reports "no managed hooks were installed" when nothing was removed); `hooks check` labels the managed layer as system-wide and not overridable.
- **Dashboard precedence:** Agents page shows that managed hooks cannot be overridden at user level and lists the root update/remove commands; `/api/hooks/install`, `/api/hooks/uninstall` and `/api/hooks/repair` return 409 with that message for a managed agent. Policies marks project-layer entries as "shown only - not enforced" (all 8 locales updated).
- Tests: integration coverage for the hook precedence messages.

## [0.5.0] - 2026-12-20

Removed the out-of-scope network-sealing additions and improved the dashboard JSON dialog.

### Changed

- **Removed out-of-scope network sealing.** The network-namespace sealing, Landlock TCP port pinning, Unix-socket relays and host forwarders added after 0.2.2 are removed from the tree and from the command surface: `--no-net-seal`/`--net-allow` are gone from `run`/`shell`, and the hidden `relay`/`forward` helpers and internal Unix-socket flags are gone. `veilbridge run` no longer creates a network namespace or installs Landlock TCP rules; `--require-seal` and `strict = "required"` cover Landlock file sealing only (key, vault, `policy.toml`, `display-policy.toml`). Egress control is the egress proxy plus the shell-command rule.
- **Removed the out-of-scope cross-platform CI job** added in 0.3.0.
- **Dashboard JSON dialog:** the Copy action moved into the code block header; Activity/Audit JSON dialogs show the entry's agent badge and event (for example `PreToolUse`) beside the title.

## [0.4.0] - 2026-12-19

Linux agents launched by `veilbridge run` are sealed in a loopback-only network namespace.

### Changed

- **Network namespace sealing (Linux; removed in 0.5.0):** the launcher's seal helper enters a user + network namespace (mapping the caller's uid to itself so agents do not see root), brings loopback up, and starts tiny relays inside the namespace that forward the gateway and egress-proxy ports to private host Unix sockets (`--unix-socket`, internal). The agent's process tree therefore has no route for TCP, UDP, DNS, QUIC or ICMP; `--net-allow PORT` adds a host-side Unix-to-TCP forwarder plus in-namespace relay for a host loopback service. Where user namespaces are restricted (some containers) it falls back to Landlock ABI 4+ TCP port pinning; `--require-seal`/`strict = required` fail when neither is available, and a namespace that was created but cannot be configured stops the launch instead of running without a route. Socket files and forwarders are cleaned up on exit; relays terminate with their parent.
- **Limits:** host Unix sockets remain reachable from inside the namespace (a local daemon such as a container runtime socket is outside this boundary); Cursor gets no gateway/egress wiring and therefore no namespace; the Landlock fallback is port-scoped and does not cover UDP/DNS.
- Gateway and egress proxy accept an optional Unix listener; egress proxy handles TCP and Unix client streams uniformly.

## [0.3.0] - 2026-12-19

Policy enforcement for every key, TCP egress pinning on Linux, and a zero-waiver release gate.

### Changed

- **All policy keys are enforced** from the user and managed layers only (the agent-writable project file is never enforced), fail closed on any policy error:
  - `classes.<name>` overrides the value class during sanitization; names are vault entity types (`DATABASE_URL`, `pii_email`, ...) with optional `*` wildcards; a `redact` override also wins for values that were tokenized earlier, and the broker and display path honor the effective class.
  - `mode = "human_only"` refuses automatic restoration of aliases in the broker (`not_permitted`); commands that reference no alias still run.
  - `restore_in_responses` set explicitly by a policy layer decides screen restoration and wins over the legacy private display-policy file; when no layer sets it, the existing toggle still works. The dashboard reports the effective value, its source and whether it is editable, and returns 409 for writes when a policy layer controls it.
  - `strict` is applied by the launcher: `off` keeps the flags, `preferred` warns when hooks are user-level or sealing is unavailable, `required` demands managed hooks and a gateway-mediated sealed run and refuses `--allow-unprotected`, `--no-landlock`, `--no-net-seal` and targets with no gateway (including Cursor).
  - `policy.toml` and `display-policy.toml` are created private at daemon startup and sealed like the key and vault.
- **TCP egress pinning (partial; removed in 0.5.0):** on Linux with Landlock ABI 4+ the launcher's seal helper restricts `connect()` in the agent's process tree to the gateway and egress-proxy ports (plus `--net-allow PORT`); `--no-net-seal` opts out. UDP, DNS, QUIC, inbound binds and address scoping are not covered, and a port-scoped rule can be reached on another host listening on the same port. Kernels older than ABI 4 keep file sealing only; `--require-seal` refuses when the pinning it needs is unavailable.
- **Release gate:** `vb-harness` derives `not_applicable` for an unexpanded `@`-mention marker when the agent otherwise succeeded; the gate reports `n/a` cells without a waiver, and the shipped manifest now declares zero waivers (Cursor CLI and Copilot CLI S02 are n/a; Cursor must still be launcher-measured). `GATE: PASS` on the seven-agent box sweep.
- **Cross-platform:** macOS tests fixed (portable `/bin/sh` probes, hermetic omp resolution) and a CI job runs `cargo check --workspace --all-targets` plus the core crates' tests on macOS and Windows; Windows compilation fixed for the SealExec arm and `sh_quote`.

## [0.2.2] - 2026-12-19

Managed-hooks fixes found while testing `--managed` on every agent, plus security hardening from an internal review.

### Fixed

- Gemini CLI's managed hook check now expects the wrapper command with its event argument, so `veilbridge hooks check gemini-cli`, `doctor` and `veilbridge run --require-managed gemini` report managed hooks instead of "missing or points elsewhere".
- `sudo veilbridge hooks install omp --managed` now finds the real `omp` in the invoking user's `~/.local/bin/omp` when sudo's secure PATH does not include it (the official installer's location). A real managed Claude Code session was verified to block a prompt containing a registered secret.
- Egress proxy plain-HTTP upstream chaining forwards exactly one request per connection (`Connection: close`, no client bytes relayed after it), rebuilds the absolute target and `Host` header from the parsed URI instead of the raw request line, strips client framing headers, rejects credentials in the target, and times out a stalled upstream response head. Previously a second keep-alive request on the same connection reached the upstream proxy without an allowlist check or body scan.
- When the gateway is on, provider hosts named in a policy `egress_allow` are dropped from the egress allowlist like the agents' built-in ones, so an allowlisted provider cannot bypass the gateway's sanitizing; a bring-your-own-key host still stays reachable.
- The launcher validates the user and managed policy for every agent, Cursor included, so any launch fails closed on a broken policy. Managed policy files that are dangling symlinks or not regular files are reported as errors instead of silently skipped.
- The gateway honors `HTTPS_PROXY`/`HTTP_PROXY`/`ALL_PROXY` and `NO_PROXY` from the environment (reqwest `system-proxy`), so model traffic also works on proxy-only networks.
- Release gate: a waiver only covers the cell status it names (`inconclusive`, `skipped` or `missing`); a leaked cell always fails and the manifest loader rejects a waiver for a leak. A Cursor report must come from the launcher (`launched_by`), or the gate fails the agent.
- Activity: the OpenCode and oh-my-pi plugins set their agent name after the payload so event data cannot override it; `denials.log` replaces CR/LF in the event argument and reason.
- Docs and site corrected: current release version, read-model wording, Gemini CLI MCP-result measurement, Cursor baseline wording, and the egress chaining limits (SOCKS and proxy authentication unsupported).

## [0.2.1] - 2026-12-19

Dashboard follow-up: the UI fixes from feedback, and agent names in Activity.

### Fixed

- Policies: the project path Input and the Refresh button align on one row (hint below, stacks full width below `sm`); the icon swaps for the spinner while loading so the button keeps its width.
- Secrets: the remove/trash action uses the destructive button style (danger fill, white icon) and keeps the destructive confirmation.
- Activity/Audit: rows whose payload is JSON are clickable and open a wide dialog with the pretty-printed JSON and a copy button; Sessions rows open the same dialog with the session JSON. New strings translated in all 8 locales.
- Activity now records OpenCode and oh-my-pi refusals under `opencode` and `omp` instead of `shim` (the plugins include their agent name in shim payloads).
- The managed wrapper test retries on a transient `ETXTBSY` when executing a freshly written script (CI flake).

## [0.2.0] - 2026-12-19

Feature release: policy enforcement for two allowlists, egress proxy chaining, a machine-checkable release gate, harness fixes and CLI cleanup.

### Changed

- Cursor CLI in the canary harness: the backend stand-in now speaks the subagent exec message and continues the script across the subagent's second stream, so the subagent-read scenario (S07) runs. It leaks unprotected and is clean with Veilbridge (the subagent's read is denied). Measured through the launcher (`veilbridge run cursor`), the full suite is clean or blocked, with S01 blocked before launch and only the headless `@`-mention (S02) inconclusive.
- Policy enforcement (partial): `egress_allow` and `providers_allow` are enforced from the user and managed layers by the launcher, the gateway and the egress proxy, fail closed (the project file cannot widen them). `mode`, `strict`, `restore_in_responses` and `classes` remain a read model only. Dashboard, README and site copy updated.
- Machine-checkable release gate: `vb-harness gate --dir <sweep dir>` checks a protected sweep against `harness/gate.toml` (every agent and scenario clean or blocked; waivers only for inconclusive cells, with owner, expiry and compensating control; a leak never passes) and exits 1 on any failure.
- The egress proxy chains through a plain `http://` proxy from `HTTPS_PROXY`/`HTTP_PROXY` when one is set (loopback and `NO_PROXY` targets stay direct; SOCKS and proxy authentication are not supported by the egress proxy), so `veilbridge run` works on machines that only reach the internet through a local or corporate HTTP proxy (found while verifying the release on a fresh Linux VM; the gateway honors the same proxy variables since 0.2.2).
- `veilbridge run opencode` allows `opencode.ai` by default: OpenCode's hosted/free models call it, and the egress proxy blocked it before (found on the same fresh VM).

### Removed

- `--no-egress` from `veilbridge run` and `veilbridge shell`: the egress proxy chains to an upstream HTTP proxy when needed instead of requiring the opt-out.

## [0.1.0] - 2026-12-19

First stable release of the `0.1` line. No code changed since `0.1.0-beta.1`; this release closes the first public pre-release cycle (`alpha.1`, `alpha.2`, `beta.1`) after installs, upgrades and measurements on real Linux machines.

### Changed

- Promoted `0.1.0-beta.1` to the stable `0.1.0` release; `latest` now resolves to this release, so the unpinned installer command installs it without `VEILBRIDGE_VERSION`.
- README, crate README and website updated for the stable release; the release gate for `2.0.0` stays documented.

## [0.1.0-beta.1] - 2026-12-19

First beta pre-release. No runtime behaviour changed since `alpha.2`; this release updates the measured evidence and documentation.

### Changed

- Cursor CLI in the canary harness: the backend stand-in now speaks the MCP and hook exec messages and ends each turn with a conversation checkpoint, so the MCP-result (S06) and follow-up (S10) scenarios run for Cursor. Both leak unprotected and are clean or denied with Veilbridge. The backend-requested `beforeSubmitPrompt` hook runs and Veilbridge answers `continue:false`, but the prompt is already in the run request, so Cursor's pasted-prompt leak (S01) stays documented; the subagent scenario (S07) and `@`-mention (S02) remain unmeasured.
- README, crate README, harness matrix and website updated with the new Cursor and Gemini S06 measurements; the release gate for `2.0.0` lists the open items.

## [0.1.0-alpha.2] - 2026-12-19

Fixes found while testing `v0.1.0-alpha.1` on real Linux machines, and a harness gap closed.

### Fixed

- Secret names keep their original case across a daemon restart: a secret added as `MIXED_CASE_KEY` is listed as `MIXED_CASE_KEY` and removed by that spelling. `veilbridge secret remove` also resolves a unique case-insensitive name and clears lowercase vault entities written by earlier versions.
- `install.sh`'s missing-release message now says that GitHub's "latest" skips pre-releases and that a pre-release is installed by pinning `VEILBRIDGE_VERSION`.

### Changed

- The canary harness now runs the Gemini CLI MCP-result scenario (S06): the canary MCP server is registered in Gemini's user-scope settings file, where headless mode loads it before the first turn. Unprotected S06 leaks; protected S06 is clean, and the full protected Gemini suite is 12 of 12 clean or blocked.
- The README's roadmap states the release gate for `2.0.0`: every agent must pass every harness scenario (clean or blocked, zero leaked) at a pinned version; an untested or inconclusive cell is not a pass.

## [0.1.0-alpha.1] - 2026-12-19

First public pre-release. Linux x86_64 and aarch64 only. Early development — do not rely on it with real secrets yet.

### Added

- The daemon: a local secret registry and vault (sealed values, per-session aliases) over a private Unix-socket IPC with peer-credential checks, timeouts and fail-closed handling.
- Secret detection and sanitization: 40 secret and personal-data kinds across 30 regions, every encoding of a known value, and format-valid stand-ins for reversible values.
- Personal-data detection for emails, payment cards, IBANs, phone numbers, public IP addresses, Bitcoin addresses and national identity numbers from 30 regions, each with its standard's check; scan filters by region group and country.
- Agent hooks for Claude Code, Codex, Gemini CLI, Copilot CLI, Cursor, OpenCode and oh-my-pi, as user-level or managed (system-wide) installs, with integrity checks.
- The provider gateway: sanitizes model requests for Anthropic, OpenAI and Gemini wire formats, streaming and not, and fails closed.
- The execution broker (`veilbridge exec`, the MCP `exec` tool): restores aliases inside one command only and sanitizes its output.
- The egress proxy: host allowlist and plain-HTTP body scanning, started per run by `veilbridge run` (`--egress-allow`, `--no-egress`).
- Landlock file sealing for the daemon's key and vault.
- The MCP server (`veilbridge serve mcp`): `read_file`, `list_secrets` and `exec`, with `mcp install` / `mcp remove` registration for the agents.
- Skill instructions (`skill install` / `skill remove`): optional, cooperative guidance to use the sanitized MCP `read_file` tool instead of reading credential files raw.
- Display-only restoration on Claude Code's `MessageDisplay` hook: reversible values can be shown as their originals on the user's screen while the model still sees the stand-ins. It is the user's policy, stored in `~/.veilbridge/display-policy.toml` (owner-only) and set with the dashboard Policies switch; it is off by default, secrets and redactions are never restored, and a project file cannot opt itself in.
- The local web dashboard console (`veilbridge serve dashboard`, also started per run by `veilbridge run`): loopback-only, one local account with first-run setup, a one-time launch link exchanged for an HttpOnly session cookie, a separate API bearer token, 15-minute idle / 8-hour absolute sessions, and a per-session CSRF header on cookie-authenticated writes. Pages: Overview, Secrets (add, import, remove), Policies, Agents, Activity, Sessions, Playground, Audit, Status, Doctor and Settings. `veilbridge dashboard reset-password` resets the account password from standard input.
- The policy read model: project `.veilbridge.toml`, user `<home>/policy.toml` and managed `/etc/veilbridge/policy.d/*.toml` are merged per project and shown in the dashboard, with the source of each key and managed keys locked. It is a read model only — gateway, egress and value-class entries are not enforced yet; invalid, unknown or unreadable files are reported as errors and must make the read model untrusted (fail closed).
- Session tracking in the daemon: in-memory, bounded sessions with project, first/last seen time and request count, shown on the dashboard Sessions page and through `GET /api/sessions`.
- Secret removal: `veilbridge secret remove NAME` removes a registered secret by name (registry entry and vault token), and the dashboard Secret remove action calls `POST /api/secrets/remove`.
- `veilbridge run` launches an agent with a scrubbed environment, a provider gateway, an egress proxy, the dashboard and continuous hook checks; `veilbridge shell` does the same scrubbing for a shell. `veilbridge run` also refuses a command-line prompt that holds a secret and agent flags that would strip Veilbridge's plugin.
- `veilbridge doctor` and `veilbridge service install|uninstall|status`: setup checks with fix commands, and a systemd user service or launchd agent for the daemon.
- The installer `install.sh` (platform check, SHA-256 verification against the release's `SHASUMS256.txt`, install to `~/.local/bin` by default, `VEILBRIDGE_VERSION` to pin a release) and the GitHub release workflow that builds the dashboard, embeds it in the binary, and publishes Linux x86_64/aarch64 tarballs with checksums. Pre-releases are published as GitHub pre-releases, so they must be pinned with `VEILBRIDGE_VERSION`.
- The canary harness (`vb-harness`) and its committed baselines for measuring what an agent leaks.

[Unreleased]: https://github.com/garsetayusuf/veilbridge/compare/v0.8.6...HEAD
[0.8.6]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.8.6
[0.8.5]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.8.5
[0.8.4]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.8.4
[0.8.3]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.8.3
[0.8.2]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.8.2
[0.8.1]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.8.1
[0.8.0]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.8.0
[0.7.8]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.7.8
[0.7.7]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.7.7
[0.7.6]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.7.6
[0.7.5]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.7.5
[0.7.4]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.7.4
[0.7.3]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.7.3
[0.7.2]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.7.2
[0.7.1]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.7.1
[0.7.0]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.7.0
[0.6.0]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.6.0
[0.5.0]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.5.0
[0.4.0]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.4.0
[0.3.0]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.3.0
[0.2.2]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.2.2
[0.2.1]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.2.1
[0.2.0]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.2.0
[0.1.0]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.1.0
[0.1.0-beta.1]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.1.0-beta.1
[0.1.0-alpha.2]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.1.0-alpha.2
[0.1.0-alpha.1]: https://github.com/garsetayusuf/veilbridge/releases/tag/v0.1.0-alpha.1
