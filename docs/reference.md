# Reference

Files, environment variables and policy keys. Every command and flag is in the [command reference](../crates/veilbridge/README.md).

## Environment variables

| Variable | Used for |
| --- | --- |
| `VEILBRIDGE_HOME` | Daemon home folder (default `~/.veilbridge`) |
| `VEILBRIDGE_SESSION` | Set by `run` for broker `exec` |
| `VEILBRIDGE_APPROVAL_TIMEOUT_SECS` | How long `exec` waits for an approval (default 120) |
| `VEILBRIDGE_VERSION` | Release tag for the installer and `update` (default latest) |
| `VEILBRIDGE_PREFIX` | Installer folder (default `~/.veilbridge/bin`) |
| `VEILBRIDGE_BASE_URL` | Mirror URL for the installer and `update` |
| `VEILBRIDGE_SYSTEM_DIR` | System hook folder the checks read (default per agent, `/etc/...`; for tests and packaging) |
| `VEILBRIDGE_MANAGED_DIR` | System-wide hook program folder (default `/opt/veilbridge/managed`) |

## Files and policy

`--home DIR` (or `$VEILBRIDGE_HOME`, default `~/.veilbridge`, private 0700) holds the daemon's state.

**Files**

| Path | What it is |
| --- | --- |
| `~/.veilbridge/root.key` | Vault root key (0600); a file, not the OS keychain, sealed from a launched agent on Linux |
| `~/.veilbridge/vault.db` | Encrypted vault: originals, per-session aliases, revocations, key versions |
| `~/.veilbridge/daemon.sock` | Private socket for the CLI and hooks (peer-credential checked) |
| `~/.veilbridge/denials.log` | Every hook refusal: agent, event, reason by kind, never a value |
| `~/.veilbridge/display-policy.toml` | Display policy (0600); invalid or not-private means `never` |
| `~/.veilbridge/policy.toml` | User policy layer (every key enforced, private and sealed) |
| `<project>/.veilbridge.toml` | Project policy layer (shown, never enforced; agent-writable) |
| `/etc/veilbridge/policy.d/*.toml` | Managed policy layer (every key enforced, root-owned) |
| `~/.veilbridge/dashboard-account.json` | Dashboard account (Argon2 hash, 0600) |

**Policy keys**

| Policy key | Values | Effect |
| --- | --- | --- |
| `mode` | `policy`, `human_only` | Restore aliases automatically, or ask for approval |
| `strict` | `off`, `preferred`, `required` | What the launcher demands of hooks and sealing |
| `restore_in_responses` | `never`, `display_only` | Whether reversible values may be shown on screen |
| `providers_allow` | list | Restrict the gateway to those provider routes |
| `egress_allow` | list | Replace the agent's default egress hosts |
| `classes.<name>` | `use_only`, `reversible`, `redact` | Override a value's class (`*` wildcards) |

All keys are enforced from the user and managed layers only; the project file is shown but never enforced. [policy.md](policy.md) has the details.
