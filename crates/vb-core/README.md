# vb-core

Everything the daemon does with a request, with no sockets involved so it can be tested directly. It ties together the three libraries below.

| Piece | Role |
| --- | --- |
| [`vb-registry`](../vb-registry/README.md) | the secrets this machine holds, and where each came from |
| [`vb-detect`](../vb-detect/README.md) | finds those secrets (and unknown ones) in text, in any encoding |
| [`vb-vault`](../vb-vault/README.md) | gives each a token and a per-session alias, encrypted at rest |

`Core::open(home)` opens a private home folder (mode 0700) holding a root key (0600) and the vault, reads the stored secrets back, and rebuilds the detection index from them, so secrets survive a restart. `Core::handle(request)` answers one request.

## `sanitize`

Replace every secret in a text with a placeholder for the caller's session:

```
export OPENAI_API_KEY=sk-proj-Zx81...    ──>   export OPENAI_API_KEY=<S1>
```

- `<S1>` for a use-only value, `<E1>` for a reversible one, `<VB:REDACTED:NAME>` for one that is never restorable (private keys, anything added as `redact`).
- The same secret gets the same placeholder for the whole session; a new session numbers from 1. A secret found as base64, hex, URL-encoded or truncated gets the same placeholder as its plain form.
- Overlapping detections (a database URL that is also a known value) become one replacement.
- Non-ASCII text is safe: replacements are widened to whole characters, so the output is always valid UTF-8.
- **It fails closed.** If anything goes wrong while tokenizing, the reply is an error and the text is not returned, because it still holds the secret. A revoked secret is still removed, with a marker that cannot be restored.
- **Policy class changes apply in place.** When `classes.<name>` changes the class of a value already tokenized in the vault, sanitizing that value again reclassifies the stored token (re-sealed under the new class, old session aliases cleared) so placeholders, broker and display all follow the policy layer (`use_only` ↔ `reversible`). A `redact` override still returns a redaction marker and the broker and display honor it; revoked tokens stay redacted.
- It never restores anything. There is no operation that returns a secret's value; display-only restoration of reversible aliases is a separate path (`display`) that never restores secrets or redactions.

## `scrub`

Replace only registered secret values (raw and their common encodings) with placeholders, leaving ordinary text untouched, for cleaning stored transcripts and logs:

- Pattern and PII detectors do not run, so non-secret text (including emails and other personal data) is untouched.
- A policy class override still applies; a broken policy falls back to each secret's stored class so a scrub never leaves a value behind.
- The placeholder uses the caller's project and session, so the same value gets the same alias within that session.

## Tested

The test suite includes: aliases stable within a session and restarting in the next; replacement in every encoding; an unknown key caught by its shape and a private-key block redacted whole, body included; persistence across a restart; a changed root key reported and not silently ignored; importing a credential file; refused and malformed requests that never echo a value; a check that **no canary planted by the M0 harness survives sanitizing** in raw, base64, hex, truncated, whole-file and request-body forms; policy class changes reclassifying existing tokens both ways and blocking display under a `use_only` override; `scrub` replacing only registered secrets (raw and encoded) and leaving ordinary text alone; display-only restoration; and the `human_only` approval flow (queueing, denying, single-use approval, plain commands, project-layer and broken-policy handling).

## Limits

- **The root key is a file, not the OS keychain.** It lives in the home folder, readable only by its owner, and a key file other users can read is refused. Keychain storage is not built.
- **One lock.** Requests are handled one at a time behind a mutex.
- **The index is rebuilt whole after each change** to the set of secrets, with a fresh key. That takes tens of milliseconds for thousands of secrets (unmeasured: no bench rebuilds the index) and is rare, but it is not incremental.
- **Registry state is kept in memory and in the vault only.** Provenance (which file a secret came from) is not stored: after a restart a secret's source reads `vault`.
- **Approvals persist.** Pending `human_only` restore requests are written to `approvals.json` in the daemon home (0600, atomic, sealed like the policy) and reloaded at startup, so a restart keeps them; the in-memory queue is the authority while the daemon runs and the file is best effort.
- **All policy keys are enforced** from the user and managed layers only (`load_enforced` / `load_enforced_loaded`, fail closed): `egress_allow` and `providers_allow` by the launcher, gateway and egress proxy; `classes.<name>` during sanitization (exact names or `*` wildcards over vault entity types; a change reclassifies an existing token in place — re-sealed under the new class and old session aliases cleared — so placeholders, broker and display follow the policy layer, and a `redact` override returns a marker); `mode = "human_only"` by the broker (queues an in-memory approval request per alias-referencing `exec`: TTL 600 s, max 64, single-use, bound to the exact project/session/cwd/argv/env, views never expose secret values; commands with no alias still run, and timeout/deny/expiry restores nothing); `restore_in_responses` by the display path (Claude Code's `MessageDisplay` hook, `veilbridge display`, and the dashboard Playground reveal (`POST /api/display`); an explicit policy layer wins over `display-policy.toml`; class overrides honored; secrets and redactions never restored); `scrub` replaces only registered secret values and falls back to the stored class on a broken policy; and `strict` by the launcher. The agent-writable project layer is shown in the dashboard but never enforced. Every secret found is replaced.
- **Windows is type-checked, not run.**
