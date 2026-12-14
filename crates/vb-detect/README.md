# vb-detect

The M1 detection engine. It finds secrets in text, in three ways, and merges the results.

| Detector | What it finds | Module |
| --- | --- | --- |
| Known values | Secrets the machine holds, in every common encoding | `known` |
| Patterns | Provider key formats, private key blocks, JWTs, connection-string passwords | `patterns` |
| Entropy near a keyword | Unknown values assigned to names like `token` or `password` | `patterns` |

`Engine::scan(&[u8])` returns detections sorted by offset. A detection inside another of equal or higher precedence is dropped (known value, then pattern, then entropy); a partial overlap is kept.

## How known-value matching stays private

The index never holds a secret. Per encoded variant it keeps three things, all derived with a key that lives in memory only:

1. a bit in a **filter** table, set by a keyed hash of the variant's first four bytes. Every input position is checked with one memory read, with no dependency on the previous position, and almost all are rejected here;
2. a keyed **hash of the first 12 bytes**, computed only at the rare positions that pass the filter, which selects the candidates;
3. an **HMAC-SHA-256** of the whole variant, which confirms a candidate.

The filter grows 4x whenever it holds more than one entry per 16 bits, so its pass rate stays low as secrets are added. Variant buffers are wiped on drop.

Encodings covered: raw, base64 and URL-safe base64 at all three byte alignments (a key inside a larger encoded file), hex in both cases, URL-encoding, JSON escaping, a 12-character prefix and suffix (including the prefix with its provider tag cut off), and a value split across lines or string literals.

## Results

Measured in Docker on Linux aarch64 in a release build, against the project's quality targets.

| Target | Required | Measured |
| --- | --- | --- |
| Recall on known secrets, every encoding | 100% | 100%: every byte pattern the M0 canary harness searches for is detected (`tests/canary_recall.rs`) |
| Recall on unknown provider keys | 95% or more | 99.75% or better per format, over 8 formats and 16,000 generated keys (`tests/pattern_recall.rs`). The misses are OpenAI-style keys with no digit |
| False positives on non-secret code | under 1 per 10,000 lines | 0.03 per 10,000 lines: 13 detections in 4.1 million lines of source, all credentials written into documentation or test vectors |
| Latency, 100 KB payload | under 5 ms at p99 | p99 0.43 ms with 50 known secrets, 0.48 ms with 1,000, 1.55 ms with 10,000 (p50 0.39 ms) |

The first version of the matcher took 3.2 ms at p99. Profiling showed known-value matching was 2.74 ms of 3.0 ms, spent mostly on a hash-map lookup per input byte, so it now uses the filter above, scans positions independently, and runs the two detectors in parallel on payloads of 32 KB or more. The detections are identical before and after (13 on the corpus).

| 100 KB payload, 50 secrets | Before | After |
| --- | --- | --- |
| Known-value matching | 2.74 ms | 0.33 ms |
| Patterns and entropy | 0.26 ms | 0.24 ms |
| End to end, p99 | 3.17 ms | 0.43 ms |

Reproduce the last two results, with 50, 1,000 or 10,000 secrets, using:

```bash
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c 'cargo fetch -q; cargo run --release -q -p vb-detect --example detect_bench -- /usr/local/cargo/registry/src --secrets 1000'
```

## Limits

- **Short secrets are not indexed.** A secret under 12 bytes cannot be matched by value, and `KnownSecrets::add` refuses it with `AddError::TooShort` instead of ignoring it. Patterns and entropy do not cover short passwords either.
- **The false-positive corpus is a proxy.** It is the Rust source of 9,329 files of dependencies, heavy on cryptography, not a purpose-built benchmark corpus, which does not exist yet. Other languages and application code are unmeasured.
- **Latency was measured up to 10,000 secrets** on one machine (a Linux aarch64 container). With 10,000 secrets the tail grew (p99 1.55 ms against a p50 of 0.39 ms), which looks like cache misses in the larger filter and has not been investigated. Memory per secret has not been measured either.
- **The entropy detector needs a digit.** That removes identifiers and header names, and costs about 0.25% of OpenAI-style keys that happen to have none.
- **Unquoted values count only in config style.** `KEY=value` and `key: value` at the start of a line, optionally after a diff marker or line-number gutter (`+KEY=`, `12:KEY=`). A secret assigned unquoted in code is not flagged by the entropy detector.
- **No personal-data detection.** PII and NER arrive in release 2.0.
- **Not wired to anything yet.** This is a library: the daemon, vault, aliases and hooks that use it are the rest of M1 and M2.
