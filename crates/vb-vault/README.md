# vb-vault

The vault and token store, the second piece of M1. It turns a detected value into a token, gives the model a short per-session alias, and restores the original only for the session that was given the alias.

```
tokenize(project, scope, entity type, value, class) ──> TokenId  (128-bit random, same identity -> same token)
alias(session, token)                               ──> "<S1>"   (stable in a session, new in the next)
resolve_alias(session, project, "<S1>")             ──> the original, after the ownership checks
```

## What it guarantees

| Property | How | Tested in |
| --- | --- | --- |
| The same identity always gets the same token; a different project, scope, entity type or value gets a different one | Identity is (project, scope, entity type, keyed HMAC-SHA-256 fingerprint of the value), enforced by a `UNIQUE` constraint | `vault.rs` |
| Concurrent callers never create duplicates | Writes take SQLite's write lock first, so the loser reads the winner's row. Tested with 8 threads on separate connections over the same file | `concurrent_callers_get_one_token_per_value` |
| Originals never touch disk in plaintext | Each is sealed in a versioned XChaCha20-Poly1305 envelope. The main file and the write-ahead log are scanned for the plaintext | `originals_never_appear_in_the_database_files` |
| A ciphertext moved to another row fails to open | The token ID, project and class are authenticated as associated data. Copying an envelope between rows, or editing a row's class or project, fails with `Decrypt` | `a_ciphertext_moved_to_another_row...`, `changing_a_rows_class_or_project...` |
| An alias resolves only for its own session and project | An invented, mangled or foreign-session alias all return the same `NotFound`; another project returns `CrossProject`; a revoked token returns `Revoked` | `an_alias_resolves_to_the_original_only...` |
| A redact value can never come back | It gets a marker `<VB:REDACTED:...>` and no alias, so nothing in a session can name it | `redact_values_get_a_marker...` |
| A value's class cannot silently change | A second `tokenize` under another class returns `ClassConflict`; a revoked value cannot be tokenized again | `a_value_cannot_change_class...` |
| Algorithms can change later; old data stays readable | The envelope names its format version, algorithm and key version. Unknown ones are rejected, never downgraded, and rotation keeps old versions for opening | `envelope.rs`, `key_rotation_keeps_old_envelopes...` |
| No error or `Debug` output carries a secret or key | Types redact on print, and errors name the failure only | `debug_output_never_shows...` |

## Performance

Release build on one Linux aarch64 container (file-backed vault, 5,000 values, two runs).

| Operation | Time | Per second |
| --- | --- | --- |
| Tokenize an existing value | 4.1-4.4 µs | 230,000-245,000 |
| Existing alias | 3.0-3.2 µs | 312,000-335,000 |
| Resolve an alias | 8.0-8.5 µs | 117,000-125,000 |
| Tokenize a new value (seal, insert, commit) | 51-63 µs | 16,000-20,000 |
| New alias | 58-61 µs | 16,000-17,000 |

The reads that every request does are single-digit microseconds. The first version took 160 µs for a new alias and slowed as a session grew, because it numbered aliases by counting the session's existing ones. A per-session counter made it constant, and a test numbers 3,000 aliases in one session.

```bash
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm cargo bench -q -p vb-vault --bench vault_bench
```

## Limits

- **The root key comes from the caller.** `Keys` takes a root key per version; fetching it from the macOS Keychain, Windows Credential Manager or the Linux Secret Service is a separate piece, so today nothing here protects the key at rest.
- **Rotating the fingerprint key changes identities.** A new root key makes a new fingerprint key, so a value that was already tokenized is found only under the version it was stored with, and tokenizing it again creates a second token. Re-fingerprinting needs the plaintext and is not implemented. Opening old envelopes does work across rotations.
- **Memory hygiene is partial.** Resolved values and derived keys are wiped when dropped, but the caller's own `&str` is not, and nothing here locks memory against swap or disables core dumps (those belong in the daemon).
- **Cipher choice is not benchmarked.** The design allows XChaCha20-Poly1305 or AES-256-GCM-SIV, to be chosen after benchmarking on ARM64 and x86_64. This uses XChaCha20-Poly1305 and has not been compared.
- **Durability is `synchronous=NORMAL` in WAL mode.** A power loss can lose the last few commits but cannot corrupt the database. A strict mode is not offered.
- **Only part of the schema exists.** `projects`, `token_mappings`, `aliases`, `alias_counters` and `revocations`. Others are planned (`scopes`, `secret_sources`, `surfaces`, `capabilities`, `canary_results` and `audit_events`) and come with the pieces that use them, and nothing here writes an audit event yet.
- **One connection per thread.** A `Vault` is not shared across threads; each thread or process opens its own.
- **Owner-only file permissions are set on Unix only.** On Windows the file gets default permissions.
- **Look-alike stand-ins and the broker's sink checks are not here.** `resolve_alias` returns the class so the broker can apply them.
- **Windows is type-checked, not run.**

## Use from Rust

Not on crates.io; depend on it by path or from git.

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
