# vb-detect

The M1 detection engine (spec section 8). It finds secrets in text, in three ways, and merges the results.

| Detector | What it finds | Module |
| --- | --- | --- |
| Known values | Secrets the machine holds, in every encoding of spec 8.3 | `known` |
| Patterns | Provider key formats, private key blocks, JWTs, connection-string passwords | `patterns` |
| Entropy near a keyword | Unknown values assigned to names like `token` or `password` | `patterns` |

`Engine::scan(&[u8])` returns detections sorted by offset. A detection inside another of equal or higher precedence is dropped (known value, then pattern, then entropy); a partial overlap is kept.

## How known-value matching stays private

The index never holds a secret. Per encoded variant it keeps a keyed rolling hash of the first 12 bytes (a prefilter that slides over the input in O(1) per byte) and an HMAC-SHA-256 of the whole variant. A candidate from the prefilter is confirmed with the HMAC. The key lives in memory only, and variant buffers are wiped on drop.

Encodings covered: raw, base64 and URL-safe base64 at all three byte alignments (a key inside a larger encoded file), hex in both cases, URL-encoding, JSON escaping, a 12-character prefix and suffix (including the prefix with its provider tag cut off), and a value split across lines or string literals.

## Results

Measured in Docker on Linux aarch64 in a release build, against spec 8.4.

| Target (spec 8.4) | Required | Measured |
| --- | --- | --- |
| Recall on known secrets, every encoding | 100% | 100%: every byte pattern the M0 canary harness searches for is detected (`tests/canary_recall.rs`) |
| Recall on unknown provider keys | 95% or more | 99.75% or better per format, over 8 formats and 16,000 generated keys (`tests/pattern_recall.rs`). The misses are OpenAI-style keys with no digit |
| False positives on non-secret code | under 1 per 10,000 lines | 0.03 per 10,000 lines: 13 detections in 4.1 million lines of source, all credentials written into documentation or test vectors |
| Latency, 100 KB payload | under 5 ms at p99 | p99 3.2 ms with 50 known secrets indexed |

Reproduce the last two with:

```bash
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c 'cargo fetch -q; cargo run --release -q -p vb-detect --example bench -- /usr/local/cargo/registry/src'
```

## Limits

- **Short secrets are not indexed.** A secret under 12 bytes cannot be matched by value, and `KnownSecrets::add` refuses it with `AddError::TooShort` instead of ignoring it. Patterns and entropy do not cover short passwords either.
- **The false-positive corpus is a proxy.** It is the Rust source of 9,329 files of dependencies, heavy on cryptography, not the spec's "benchmark code corpus", which is not defined yet. Other languages and application code are unmeasured.
- **Latency was measured with 50 secrets.** It has not been measured with thousands, and the index grows with the number of secrets and encodings.
- **The entropy detector needs a digit.** That removes identifiers and header names, and costs about 0.25% of OpenAI-style keys that happen to have none.
- **Unquoted values count only in config style.** `KEY=value` and `key: value` at the start of a line. A secret assigned unquoted in code is not flagged by the entropy detector.
- **No personal-data detection.** PII and NER arrive in release 2.0.
- **Not wired to anything yet.** This is a library: the daemon, vault, aliases and hooks that use it are the rest of M1 and M2.
