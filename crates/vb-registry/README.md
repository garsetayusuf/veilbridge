# vb-registry

The Secret Discovery Registry, the third piece of M1. It finds the secrets a machine already holds, decides which values are really secrets, remembers where each one came from, and hands them to [`vb-detect`](../vb-detect/README.md) (so they can be recognized in text) and [`vb-vault`](../vb-vault/README.md) (so they get tokens).

```
.env, .npmrc, ~/.aws/credentials, ...  ──>  parse  ──>  classify  ──>  items with provenance
                                                                          ├─> KnownSecrets   (detection)
                                                                          └─> Vault tokens   (aliases)
```

## What it reads

| Source | Found by | Example secret |
| --- | --- | --- |
| Environment files | `.env`, `.env.*` (not `.env.example`, `.sample`, `.template`) | `STRIPE_SECRET_KEY=sk_live_...` |
| npm | `.npmrc` | `//registry.npmjs.org/:_authToken=...` |
| Python and AWS | `.pypirc`, `~/.aws/credentials` (INI) | `aws_secret_access_key`, `password` |
| Git | `~/.git-credentials` | `https://user:token@github.com` |
| Docker | `~/.docker/config.json` | the `auth` blob and the password inside it |
| Kubernetes | `~/.kube/config` | `token`, `client-key-data` |
| Terraform | `*.tfvars`, `terraform.tfstate` | `db_password`, any password in state |
| Anything else | `add_manual(name, value, class)` | a value you add by hand |

## How it decides what is a secret

A value is judged by its shape first, then its name, then its randomness:

- **Shape.** A private-key block, a provider key format (GitHub, Stripe, Slack, AWS, Anthropic, OpenAI, Google, JWT) or a URL with a password in it is a secret whatever it is called.
- **Name and value together.** `DB_PASSWORD` with a real-looking value is a secret. `API_TOKEN` is one when the value looks random.
- **Randomness alone** is only *uncertain*. Uncertain values are kept and flagged, because treating a maybe as a yes is the safe default. You can leave them out.
- **Ruled out:** placeholders (`${VAR}`, `changeme`, `your_key_here`), flags, ports, paths, plain URLs, and names that mark a value public (`PUBLIC_KEY`, `*_CERTIFICATE_DATA`).

Every decision carries a reason in plain words (`"a password-like name with a real-looking value"`), and you can override any of them with a rule such as `SENTRY_DSN` is a secret or `*_ID` is not.

A database URL gets two entries: the whole URL, and its password on its own, because the password turns up alone in logs and shell history. A private key is classed **redact** (never restorable); everything else is **use-only**.

## What it will not do

- **It reads only what it is given.** `candidates()` lists files by name and never opens one. `scan_source()` reads the one source you pass it, and refuses symlinks, directories, files over 1 MB (8 MB for Terraform state) and anything that is not valid UTF-8, so a link cannot point it at a file you never agreed to.
- **It never prints a value.** `Debug` and errors show names and counts only, and held values are wiped when dropped.
- **It tells you what it cannot catch.** A secret under 12 bytes cannot be matched by value, so `index_into` reports it as unindexable instead of dropping it silently.

## Using it

```rust
use vb_detect::KnownSecrets;
use vb_registry::{Registry, candidates};
use std::path::Path;

let mut registry = Registry::default();
for source in candidates(Path::new("."), None) {   // lists files; reads nothing
    registry.scan_source(&source)?;                // reads one source you chose
}
for item in registry.items() {
    println!("{} ({}, {})", item.name(), item.reason, item.provenance[0].source);
}

let mut known = KnownSecrets::new();
let report = registry.index_into(&mut known);      // detection can now spot these in any encoding
println!("{} indexed, {} too short to index", report.indexed, report.unindexable.len());
```

## Performance

Release build, one Linux aarch64 container, two runs, 300 `.env` files with 12,000 entries:

| Step | Time |
| --- | --- |
| Create a registry (compiles the patterns, once) | 21-23 ms |
| List candidate files | 1.1-2.0 ms |
| Parse and classify 12,000 entries | 41-45 ms (3.4-3.7 µs each) |
| Index 9,000 secrets into the detection engine | 134 ms |

```bash
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm cargo bench -q -p vb-registry --bench registry_bench
```

## Limits

- **Environment of launched processes is not a registry source.** Only files and manual entries are sources; the launcher registers scrubbed environment variables with the daemon directly.
- **Not every cloud credential file is covered.** The formats above are; others (for example Google Cloud, Azure) are not, and can be added by hand.
- **YAML and HCL are read line by line, not parsed in full.** That is enough for the `key: value` and `name = "value"` forms credential files use, and it will miss a secret split across lines in those formats.
- **The classifier is heuristic.** It was checked against fixtures for every format and a table of real and non-secret values, not against a large corpus of real `.env` files, so expect both misses and false alarms. That is what the reasons and overrides are for.
- **Permission per source is the caller's job.** This crate refuses to read what it was not handed; it does not ask the user. The prompt belongs in the CLI.
- **Windows is type-checked, not run.**
