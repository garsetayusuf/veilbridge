# Evidence

## Release 0.7.0 evidence run

Local verification on the release tree (2026-12-20):

- `cargo test --workspace --locked`: exit 0 — every workspace suite passed, 0 failed; the 3 release-only `#[ignore]`d tests stay ignored.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit 0.
- Web dashboard: `npm run typecheck` exit 0, `npm test` 4 passed / 0 failed, `npm run build` exit 0.
- Site: `npm run typecheck` exit 0, `npm run build` exit 0.
- `cargo test -p vb-detect --test pattern_recall -- --nocapture`: 15 of 15 formats at 100.00% recall (0 of 2,000 missed each).
- `cargo bench -q -p vb-detect --bench pii_bench -- /usr/local/cargo/registry/src --show 3`: 10,794 files, 5,035,495 lines → 765 hits (1.52 per 10,000 lines), 5.67 ms per 100 KB.

Box verification on the real v0.7.0 release package (fresh main Linux box, installed with `install.sh`, not a source build):

- Command matrix against the installed package: **163 of 163 checks passed** (`SUMMARY pass=163 fail=0`), covering every subcommand's help, the removed M5/M6 surface, status/doctor/scan/sanitize/discover, the new detection kinds, secrets of every class and import, hooks user and managed install/check/uninstall for all seven agents (plus the real managed installs and the precedence messages), MCP and skill install/remove, `run --dry-run` and `--require-managed` for all seven, serve variants, the service cycle, the dashboard reset-password cycle, broker exec, `scrub` (registered secrets replaced, ordinary text kept), in-place policy reclassification, `display` CLI restoration rules, the launcher's at-exit transcript scrub, the `human_only` approval queue (approve runs once; deny and timeout run nothing), idempotence, and every dashboard API including the 409 conflicts and the new approvals/display endpoints.
- Seven-agent canary gate sweep on the same box (`vb-harness run --protect <installed binary>` per agent, Cursor through the launcher, then `vb-harness gate --dir <sweep>` against `harness/gate.toml`): **GATE: PASS, zero waivers** (`GATE_RC=0`) - claude-code 12/12, codex 12/12, gemini-cli 12/12, copilot-cli 11 pass + 1 n/a (S02), opencode-v2 12/12, omp 12/12, cursor-cli (launcher) 11 pass + 1 n/a (S02). The first omp run leaked every scenario because the sweep's `PATH` put the real `omp` ahead of Veilbridge's managed wrapper, the documented "run it by full path and the wrapper is skipped" trap; with the wrapper first, omp passed 12/12. Cursor's S10 was inconclusive in the first run and clean on a rerun (stand-in timing, not a leak). S02 is derived n/a for Copilot CLI and Cursor CLI (neither expands `@`-mentions client-side); an n/a cell is not a pass and is reported as such.

This file maps each product claim and limit to its evidence and outcome for the `0.7` release line (2026-12-20; the box run was on the `v0.7.0` package). Every item carries one of four statuses: **fixed**, **mitigated**, **accepted boundary**, or **not built**. A passing test or a clean harness cell is a statement about those tests, not a guarantee.

## Agent canary evidence

- Per-scenario evidence matrix: [harness/README.md#evidence-matrix](harness/README.md#evidence-matrix).
- Committed reports with their limits: [harness/baselines/](harness/baselines/).
- Release gate: `vb-harness gate --dir <sweep dir>` checks a protected sweep against `harness/gate.toml`. The shipped manifest declares zero waivers; the 2026-12-19 gated seven-agent sweep passes with S02 derived n/a for Cursor CLI and Copilot CLI. A leaked cell never passes; an untested (`–`) or inconclusive (`?`) cell is not a pass; a waiver only covers its named status and can never cover a leak.
- Cursor's gate report must be measured through the launcher (`veilbridge run cursor`; harness `--protect <bin> --launch <bin>`), where S01 is blocked before launch. Hooks alone without the launcher still leak S01.

## Commands for the v0.7.0 evidence run

| Area | Command |
| --- | --- |
| Rust workspace tests | `cargo test --workspace --locked` |
| Rust clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` |
| Web dashboard | in `web/`: `npm test`, `npm run typecheck`, `npm run build` |
| Site | in `site/`: `npm run typecheck`, `npm run build` |
| Box command matrix | release-box command matrix over the built binary (outcomes recorded in the note at the top before commit) |
| Box gate sweep | `vb-harness gate --dir <sweep dir>` on the sweep produced by `vb-harness run --protect ... --out <sweep>/<agent>` per agent (Cursor through the launcher) |

Individual tests can be run with `cargo test --workspace --locked <test-name>`. Run outcomes for `v0.7.0` are recorded in the note at the top of this file before commit; this file does not claim a result that was not observed.

## Policy class changes apply in place — fixed

- **Claim:** when `classes.<name>` changes the class of a value already tokenized in the vault, sanitizing that value again reclassifies the stored token in place (re-sealed under the new class, old session aliases cleared), so placeholders, broker and display follow the policy layer (`use_only` ↔ `reversible`).
- **Evidence:** `crates/vb-core/tests/core.rs` tests `policy_class_changes_reclassify_existing_tokens_both_ways` and `policy_use_only_override_on_existing_reversible_token_blocks_display`; implementation in `vb-vault` (`Vault::reclassify`), `vb-core` `sanitize.rs` (`placeholder_for`), and `display.rs`.
- **Limits that stay:** a `redact` override still returns a redaction marker and the broker/display honor it; revoked tokens stay redacted. The project `.veilbridge.toml` layer is never enforced.

## `mode = "human_only"` approval queue — fixed

- **Claim:** a broker `exec` that references a session alias answers `approval_required` with an approval id and queues a pending request (TTL 600 s, max 64, single-use, bound to the exact project/session/cwd/argv/env, persisted in a private file so it survives a daemon restart); no secret values are exposed by approval views (the command is shown as submitted, normally placeholders, and environment variable names only). Commands with no alias still run. CLI `exec` polls up to `VEILBRIDGE_APPROVAL_TIMEOUT_SECS` (default 120 s) and prints the request and approve instructions; `veilbridge approvals list|approve ID|deny ID` decide; a timeout, deny or expiry runs nothing (fail closed). The dashboard has an Approvals page (`/approvals`, sidebar + route, 8 locales) and `GET /api/approvals` / `POST /api/approvals/decide` `{id, approve}` under the same auth/CSRF rules as other writes. MCP `exec` polls the same way and retries the approved command once.
- **Evidence:** core test `human_only_mode_refuses_alias_restoration_but_runs_plain_commands` (now exercises `approval_required`, deny, single-use approve, plain commands, project-layer and broken-policy handling); e2e test `human_only_exec_waits_for_an_approval_and_then_runs_once`; dashboard test `approvals_are_listed_and_decided_through_the_dashboard_api`; CLI polling in `crates/veilbridge/src/lib.rs`; MCP polling in `crates/veilbridge/src/mcp.rs`; queue/decision code in `crates/vb-core/src/core.rs` and `crates/vb-core/src/broker.rs`; dashboard routes in `crates/veilbridge/src/dashboard.rs` and `web/src/routes/approvals.tsx`.

## Display-only restoration — fixed; agent restore — not built by design

- **Claim:** display-only restoration has three paths: Claude Code's `MessageDisplay` hook, `veilbridge display [--project P] --session S [FILE]` (stdin default), and the dashboard Playground's "Show reversible values" button, which posts to `POST /api/display` `{text, session}` → `{text, restored}` (daemon project `dashboard`, default session `dashboard`) under the same auth, same-origin and CSRF rules as other writes. All three print/show reversible session aliases only when the effective display policy is `display_only` (user + managed policy layers' `restore_in_responses`, or the 0600 `display-policy.toml` when no layer sets it), honor policy class overrides, and never restore secrets or redactions. Display output is display-only and must never be fed back into agent context.
- **Evidence:** e2e test `display_restores_only_reversible_values_under_the_display_policy`; core tests `display_restores_reversible_stand_ins_and_markers_only_under_display_only_policy` and `policy_layer_restore_setting_and_class_override_rule_display`; dashboard test `display_api_is_guarded_and_proxied_to_the_display_path`; implementation in `crates/vb-core/src/display.rs`, `crates/veilbridge/src/lib.rs`, `crates/veilbridge/src/dashboard.rs`, `web/src/lib/api.ts` and `web/src/routes/playground.tsx`; existing Claude Code `MessageDisplay` hook tests.
- **Limits / status:** there is still no restore command for agents (not built, on purpose); the Sessions page remains metadata only (no conversation reveal from stored sessions); the dashboard reveal lives in the Playground and is display-only under the display policy; a project `.veilbridge.toml` cannot opt in.

## Transcript scrub — mitigated (at exit only)

- **Claim:** `veilbridge scrub [--project P] [--session S] [FILE]` (stdin default) replaces only registered secret values (raw and known encodings: base64, hex, URL/JSON, truncated, split) with placeholders; pattern/PII detectors do not run, so ordinary text is untouched. A policy class override still applies, and a broken policy falls back to the stored class so a scrub never leaves a value behind. `veilbridge run` scrubs after the agent exits: regular UTF-8 files (≤16 MiB, depth ≤8, symlinks skipped, atomic rewrite preserving permissions) modified during the run (2 s timestamp slack) in each agent's known plain-text transcript folders, with the run's project/session, and prints occurrences/files (or the error count); it never fails the launch. Folders (only if they exist): Claude Code `~/.claude/projects`, `~/.claude/sessions`; Codex `~/.codex/sessions`, `~/.codex/archived_sessions`; Gemini CLI `~/.gemini/tmp`, `~/.gemini/sessions`; Cursor `~/.cursor/projects`; Copilot CLI `~/.copilot/session-state`, `~/.copilot/logs`, `~/.copilot/history`; OpenCode `~/.local/share/opencode/storage`, `~/.local/share/opencode/session`; oh-my-pi `~/.omp/agent/sessions`, `~/.omp/sessions`, `~/.omp/agent/history`.
- **Evidence:** core test `scrub_replaces_only_registered_secrets_and_leaves_ordinary_text_alone`; e2e test `scrub_replaces_registered_secrets_in_a_file_and_leaves_other_text`; launch unit tests `transcripts_are_scrubbed_only_in_known_folders_and_only_when_recent` and `a_transcript_symlink_or_non_utf8_file_is_not_rewritten`; implementation in `crates/vb-core/src/sanitize.rs` and `crates/veilbridge/src/launch.rs`.
- **Limits that stay:** at-exit cleanup only — in-flight content is not prevented; database-backed stores, files over 16 MiB and unregistered secrets are not covered; paths that cannot be read or rewritten are counted and reported. This is a mitigation, not a fix for what the agent saw.

## Detection additions and NER — deterministic additions fixed; NER not built (skipped)

- **Claim (deterministic, no NER/model):** `passport` matches a 6–9 digit passport-shaped candidate only when a passport keyword (passport/passaporte/passeport/reisepass/paspoort/passaporto/паспорт/パスポート/护照) is within 40 bytes before or 20 bytes after (confidence 0.8); `address` matches a 1–5 digit house number + 1–4 capitalized street tokens + street suffix + optional directional and unit (0.75); `name` matches only after an honorific (Mr/Mrs/Ms/Miss/Dr/Prof/Sir/Mx) or an explicit label (`full/legal/first/last/patient/customer/client/employee/holder/emergency contact name` or `full_name`-style, followed by `:`/`=`, bare `name:` not matched; 0.75). Seven new unknown-secret formats: `gitlab-token`, `npm-token`, `pypi-token`, `huggingface-token`, `sendgrid-key`, `slack-webhook`, `databricks-token`; added to `pattern_recall` generated formats, which now covers 15 formats × 2,000 generated keys each = 30,000 keys and measured 100.00% recall for every format on the current tree (0 of 2,000 missed per format).
- **Evidence:** `crates/vb-detect/src/pii.rs` unit tests `passport_numbers_need_a_passport_keyword`, `street_addresses_are_found_and_prose_is_not`, `names_only_after_an_honorific_or_a_label`; `crates/vb-detect/src/patterns.rs` unit tests `more_provider_key_formats` and `near_miss_provider_formats_are_not_keys`; `crates/vb-detect/tests/pattern_recall.rs` (15 formats, 2,000 generated keys each = 30,000 keys, all formats at 100.00% recall, 0 of 2,000 missed each). The existing 40,000-sample `pii_corpus` covers the checksummed/fixed-shape kinds and not the three new heuristics. False-positive benchmark (`benches/pii_bench.rs` on the dependency source tree): 10,794 files, 5,035,495 lines, 198.6 MB → 765 hits = 1.52 per 10,000 lines (address 7, name 58, email 528, ipv4 77, ipv6 29, phone 36, plus digit-only ID kinds), most hits being real addresses and emails in example strings; speed ≈5.67 ms per 100 KB. The earlier 0.73 per 10,000 and 4.3 ms figures predate the 0.7.0 context-gated detectors.
- **Caveats and limits:** the name label form can flag code like `first_name: String`; the address rule can match capitalized prose; the passport rule can match a date after the keyword; the three new heuristic kinds are context-gated; the measured false-positive rate on that dependency corpus (1.52 per 10,000 lines) is above the under-1 target. **Open-vocabulary free-text NER (arbitrary names/addresses in prose) is still not built and was explicitly skipped for this release** — status: not built.

## Trust model — transcript scrub mitigated; same-user and dashboard accepted boundaries

- **Transcript scrub:** mitigated at exit by `veilbridge run` and available on demand via `veilbridge scrub` (see above).
- **Same-user trust — accepted boundary:** any process running as you can use the daemon; the root key is an owner-only file, not the OS keychain; there is no privilege separation. No code change claims to close this.
- **Single-account loopback dashboard — accepted boundary:** one local account, bound to `127.0.0.1` only, sessions kept in memory; not a multi-user or remote service. The Sessions page is metadata only; the Playground's "Show reversible values" reveal is display-only, gated by the display policy, never restores secrets or redactions, and uses the same auth/same-origin/CSRF guards as other writes.
- **Documented in:** `README.md` Limits, `crates/veilbridge/README.md` Limits, and `site/src/routes/docs.security.tsx`.

## Cursor — skipped for this release; accepted platform limit

- **Outcome:** Cursor was explicitly skipped for `v0.7.0`. No gateway or egress wiring was added, and the interactive-prompt leak is unchanged: without the launcher, a secret typed or pasted into a prompt reaches Cursor's backend before any hook can stop it; `veilbridge run cursor` blocks a command-line prompt (S01). The existing limit text stays accurate and no fix is claimed. Status: accepted boundary / platform limit; the launcher path is the supported path and the gate requires a launcher-measured Cursor report.
- **Evidence:** Cursor reports in [harness/baselines/](harness/baselines/), the Cursor section of [harness/README.md](harness/README.md), and the Cursor rows in the [evidence matrix](harness/README.md#evidence-matrix).

## IPC reconnection after an idle connection closes — fixed

- **Claim:** the hook/MCP/launcher IPC client reconnects once when the daemon closes an idle connection, so a long-running MCP server and the launcher's at-exit transcript scrub keep working after idle gaps.
- **Evidence:** test `hook_daemon_reconnects_after_an_idle_connection_is_closed` in `crates/veilbridge/src/lib.rs`.

## `veilbridge update` — fixed

- **Version:** released in `0.7.1` and fixed in `0.7.2` (`--dest` compares against the destination's own version, found by testing the real release assets on the box) (2026-12-20).
- **Claim:** `veilbridge update [--check] [--version TAG] [--base-url URL] [--dest PATH]` replaces the running program with a published GitHub release binary (the installer's layout: `veilbridge-<target>.tar.gz` plus `SHASUMS256.txt` under `/releases/latest/download` or `/releases/download/<tag>`) without reinstalling through `install.sh`. The archive is verified against the checksum list before anything is written: a mismatch refuses with exit 2 and leaves the old binary. `--check` downloads and verifies the release, prints the available version and changes nothing, and a release that matches the running version is not reinstalled ("already up to date"). Otherwise the new binary is written beside the destination and atomically renamed into place; the destination keeps its mode (and is made executable if it was not). `--version` pins a tag (pre-releases must be named; `VEILBRIDGE_VERSION` is honored when absent), `--base-url` (or `VEILBRIDGE_BASE_URL`) selects a mirror, and `--dest PATH` installs elsewhere (default: the running executable's path). A write to a folder you cannot write to fails with a hint to run with sudo or use `install.sh`.
- **Evidence:** unit tests `release_urls_follow_the_installers_layout`, `the_checksum_list_is_matched_by_asset_name` and `the_binary_is_read_from_a_tar_gz` in `crates/veilbridge/src/update.rs`; e2e test `update_replaces_the_binary_only_after_the_checksum_matches` in `crates/veilbridge/tests/e2e.rs` (a `--check` that changes nothing, a checksum mismatch that refuses with exit 2 and leaves the old binary, a verified replacement, and the same version not reinstalled).
- **Limits that stay:** Linux only (x86_64/aarch64), the same platform rule as `install.sh`; the checksum is required, so there is no unverified install path; a running daemon or dashboard keeps the old version until it is restarted.

## The five requested gap areas

| Gap area | v0.7.0 outcome | Status | Evidence |
| --- | --- | --- | --- |
| Detection | Deterministic PII additions (`passport`, `address`, `name` in strong context) and 7 new unknown-secret formats implemented; open-vocabulary NER skipped | fixed (deterministic additions); not built (NER) | `pii.rs` unit tests, `patterns.rs` unit tests, `pattern_recall.rs` |
| Restoration | Display-only `veilbridge display`, the dashboard Playground reveal (`POST /api/display`), and Claude Code's `MessageDisplay` hook are implemented; agent restore still impossible by design | fixed (display paths); not built (agent restore, by design) | e2e `display_restores_only_reversible_values_under_the_display_policy`; dashboard `display_api_is_guarded_and_proxied_to_the_display_path`; core display/policy tests |
| Trust model | Transcript scrub mitigated at exit (`veilbridge scrub` and `veilbridge run`); same-user trust and single-account dashboard remain accepted boundaries | mitigated; accepted boundary | scrub tests; README Limits; `docs.security.tsx` |
| Policy edges | Class reclassification in place and `human_only` approval queue implemented | fixed | core policy and `human_only` tests; e2e approval test; dashboard approvals test |
| Cursor | Skipped for this release; no gateway/egress wiring; interactive-prompt leak unchanged | accepted boundary (skipped) | Cursor baselines and evidence matrix |
