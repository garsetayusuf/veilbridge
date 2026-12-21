# Policy, display and hook precedence

Where Veilbridge's policy lives, how each key is enforced, how display-only restoration works, and how managed and user-level hooks relate. The limits are in [limits.md](limits.md).

## Layers

The dashboard's Policies page shows the merged policy for a project, from three layers (lowest to highest precedence): project `<project>/.veilbridge.toml`, user `<daemon home>/policy.toml`, and managed `/etc/veilbridge/policy.d/*.toml` (sorted, later files winning). The highest layer that defines a key wins; a key set by a managed file is shown as locked. **Every key is enforced from the user and managed layers only** — the project file is agent-writable and is never enforced as a control.

Policy keys: `mode` (`policy` or `human_only`), `strict` (`off`, `preferred`, `required`), `restore_in_responses` (`never` or `display_only`), `providers_allow`, `egress_allow`, `pii_sensitivity` (`low`, `standard`, `high`; default `standard`) and `classes.<name>` (`use_only`, `reversible`, `redact`).

| File | What it is |
| --- | --- |
| `~/.veilbridge/policy.toml` | User policy layer (every key enforced; created private and sealed from a launched agent) |
| `<project>/.veilbridge.toml` | Project policy layer (shown in the dashboard, never enforced as a control; agent-writable, and it cannot opt into display-only restoration) |
| `/etc/veilbridge/policy.d/*.toml` | Managed policy layer (every key enforced; root-owned, sorted, later files win, keys locked) |
| `~/.veilbridge/display-policy.toml` | User-owned display policy (0600). `restore_in_responses = "display_only"` turns on display-only restoration unless a policy layer sets the key; set by the dashboard Policies switch. Invalid or not-private means `never` |

## Enforcement per key

- A non-empty `egress_allow` replaces the agent's default egress hosts (plus `--egress-allow` extras, loopback and a bring-your-own-key host); a non-empty `providers_allow` restricts the gateway to those provider routes (anthropic, openai, google).
- `classes.<name>` overrides the value class during sanitization. Names are the vault entity types (`DATABASE_URL`, `pii_email`, `high_entropy`, ...) and `*` matches any run of characters (`*_PRIVATE_KEY`). When `classes.<name>` changes the class of a value already tokenized in the vault, sanitizing that value again reclassifies the stored token in place (re-sealed under the new class, old session aliases cleared) so placeholders, broker and display all follow the policy layer (`use_only` ↔ `reversible`). A `redact` override still returns a redaction marker and the broker and display honor it; revoked tokens stay redacted.
- `mode = "human_only"` asks for approval instead of restoring aliases automatically.
  - **The request.** A broker `exec` that references a session alias answers `approval_required` with an approval id and queues a pending request. Each request has a TTL of 600 s, is capped at 64, is single-use, is bound to the exact project/session/cwd/argv/env, and survives a daemon restart in a private file. The approved command runs once, and commands with no alias still run.
  - **The views.** They expose no secret values: the command is shown as submitted (normally placeholders) and environment variable names only.
  - **CLI.** `veilbridge exec` polls for a decision up to `VEILBRIDGE_APPROVAL_TIMEOUT_SECS` (default 120 s), prints the request and approve instructions, and `veilbridge approvals list|approve ID|deny ID` decide. Timeout, deny or expiry runs nothing (fail closed).
  - **Dashboard.** The Approvals page (`/approvals`) lists requests with Approve/Deny for pending rows, backed by `GET /api/approvals` and `POST /api/approvals/decide` `{id, approve}` under the same auth/CSRF rules as other writes.
  - **MCP.** `exec` polls the same way and retries the approved command once.
- `restore_in_responses` set explicitly by a policy layer controls screen restoration (see below).
- `pii_sensitivity` (`low`, `standard`, `high`, default `standard`) tunes personal-data detection. It is accepted from the user and managed layers only: a project file that sets it is an error and the key is not applied. It selects a per-kind minimum confidence: `standard` keeps every hit (the default, unchanged), `low` keeps only the calibrated high-precision end (a `name` needs 0.62, an `address` 0.70, from the curve in `docs/team/pii/05-evasion.md`), and `high` currently equals `standard` because no detector emits a candidate below it. Identity kinds (email, card, IBAN, ...) are not thresholded.
- `strict`: `off` leaves the launcher flags alone; `preferred` warns when hooks are user-level or file sealing is unavailable; `required` demands managed hooks and a gateway-mediated, file-sealed run, refusing `--allow-unprotected`, `--no-landlock` and targets with no gateway (including Cursor). `run --strict` is the same as `strict = "required"` for one run, on the same code path, and a policy can only be stricter, never weaker.

Any policy error makes the launcher (for every agent, Cursor included), gateway, egress proxy and daemon sanitization/restoration refuse to run (fail closed). A file that cannot be read or parsed is reported as an error and none of its keys are applied; an invalid value is reported and that key is not applied. A non-empty error list means the read model is untrusted and must be treated as failing closed (the dashboard shows the page as not to be trusted).

## Display-only restoration

It has three display paths: Claude Code's `MessageDisplay` hook, `veilbridge display [--project P] --session S [FILE]` (stdin default), and the dashboard Playground's "Show reversible values" button (backed by `POST /api/display` `{text, session}` → `{text, restored}` under project `dashboard`, with the same auth, same-origin and CSRF rules as other writes). On any of them, reversible session aliases can be shown on your screen as their originals while the model still sees the stand-ins. The effective display policy is `display_only` only when the user + managed policy layers' `restore_in_responses` says so, or (when no layer sets it) the user's `~/.veilbridge/display-policy.toml` (owner-only 0600; a missing, invalid or not-private file means `never`) does; the Policies switch sets that file. A `restore_in_responses` set explicitly by `policy.toml` or a managed file wins over that file, and the dashboard then shows the value as controlled and refuses writes. It is off by default. A project file `.veilbridge.toml` cannot opt itself in. Policy class overrides are honored, secrets and redacted values are never restored, and display output is display-only and must never be fed back into agent context. There is still no restore command for agents; the Sessions page remains metadata only (no conversation reveal from stored sessions).

## Hook precedence

Managed (system-wide) hooks take precedence over user-level hooks and cannot be overridden from user level: `veilbridge hooks install AGENT` prints that managed hooks are installed and changes nothing; `veilbridge hooks uninstall AGENT` removes only user-level entries and says the managed hooks remain, with the root command to remove them. `veilbridge hooks install AGENT --managed` notes when user-level hooks are present but ignored, and `--managed` uninstall says when user-level hooks become active again. The Agents page shows System-wide with root update/remove commands (and its API returns 409 for user-level changes); the Policies page marks project-layer rows "shown only - not enforced".
