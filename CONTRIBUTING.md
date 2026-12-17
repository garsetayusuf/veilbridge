# Contributing

## Build and test

Everything is built and tested in Docker, so results do not depend on what is installed on the machine:

```bash
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target \
  -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm \
  bash -c 'cargo test -p vb-ipc -p vb-vault -p vb-core -p vb-detect -p vb-registry -p vb-canary -p veilbridge'
```

The canary harness (`crates/vb-harness`) runs inside the image built from `harness/Dockerfile`, which also installs the agents it drives.

A change is ready when the scoped tests pass and clippy is clean for the same packages:

```bash
cargo clippy -p vb-ipc -p vb-vault -p vb-core -p vb-detect -p vb-registry -p vb-canary -p veilbridge --all-targets -- -D warnings
```

## Style

- Match the surrounding code; comments explain why, not what.
- 4 spaces. No `unsafe` outside the audited, scoped allows in `vb-ipc`.
- Never commit a real secret. Tests use fake canaries.

## Commits

One concern per commit, with a message saying what changed and why.

By contributing, you agree that your contribution is licensed under the project's Apache-2.0 license.
