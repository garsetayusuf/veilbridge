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
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c 'cargo fetch -q; cargo bench -q -p vb-detect --bench detect_bench -- /usr/local/cargo/registry/src --secrets 1000'
```

## Limits

- **Short secrets are not indexed.** A secret under 12 bytes cannot be matched by value, and `KnownSecrets::add` refuses it with `AddError::TooShort` instead of ignoring it. Patterns and entropy do not cover short passwords either.
- **The false-positive corpus is a proxy.** It is the Rust source of 9,329 files of dependencies, heavy on cryptography, not a purpose-built benchmark corpus, which does not exist yet. Other languages and application code are unmeasured.
- **Latency was measured up to 10,000 secrets** on one machine (a Linux aarch64 container). With 10,000 secrets the tail grew (p99 1.55 ms against a p50 of 0.39 ms), which looks like cache misses in the larger filter and has not been investigated. Memory per secret has not been measured either.
- **The entropy detector needs a digit.** That removes identifiers and header names, and costs about 0.25% of OpenAI-style keys that happen to have none.
- **Unquoted values count only in config style.** `KEY=value` and `key: value` at the start of a line, optionally after a diff marker or line-number gutter (`+KEY=`, `12:KEY=`). A secret assigned unquoted in code is not flagged by the entropy detector.
- **No names or free text.** Personal-data detection covers emails, payment cards, IBANs, phones, public IP addresses, Bitcoin addresses and national identity numbers from 30 regions (see [Personal data](#personal-data)). Names, postal addresses, free text and passport numbers are not covered; entity recognition (NER) is not built.
- **Wired into the daemon.** `Engine::enable_pii()` is called by the daemon at startup (`veilbridge serve daemon`), so scans, sanitization and hooks include personal data. `veilbridge scan --scope` / `--countries` filter regional personal data in the CLI.

## Personal data

`PiiSet` finds personal data with a standard check, and `Engine::enable_pii()` (which `veilbridge serve daemon` calls) adds it to a scan. A hit carries its kind, its ISO 3166 region and a confidence.

| Kind | Region | Checked against |
| --- | --- | --- |
| email | any | RFC 5322 shape; RFC 2606 reserved domains skipped |
| card | any | ISO/IEC 7812 issuer ranges and Luhn |
| iban | any | ISO 13616 length table (about 80 countries) and ISO 7064 mod 97-10 |
| phone | any | ITU-T E.164: `+`, an assigned country code, 8 to 15 digits |
| ipv4, ipv6 | any | public addresses only; private, loopback, documentation and OID-like numbers skipped |
| ssn | US | SSA area, group and serial rules |
| nino | GB | HMRC prefix and suffix rules |
| sin | CA | Luhn |
| aadhaar, pan | IN | Verhoeff; Income Tax Department shape |
| cpf, cnpj | BR | two mod 11 check digits |
| dni, nie | ES | mod 23 check letter |
| nir | FR | key = 97 - (first 13 digits mod 97) |
| codice_fiscale | IT | odd/even table check letter |
| bsn | NL | the 11-proof |
| personnummer | SE | Luhn and a valid date |
| fnr | NO | two mod 11 check digits |
| hetu | FI | mod 31 check character |
| steuer_id | DE | ISO 7064 mod 11,10 |
| pesel | PL | weighted mod 10 |
| tc_kimlik | TR | two check digits |
| resident_id | CN | ISO 7064 mod 11-2 and a valid birth date |
| my_number | JP | weighted mod 11 |
| rrn | KR | weighted mod 11 and a valid date |
| tfn | AU | weighted mod 11 |
| nric | SG | check letter |
| rut | CL | mod 11 with K |
| curp | MX | shape and mod 10 digit |
| sa_id | ZA | Luhn and a valid date |
| nik | ID | sixteen digits: a real province code, a valid birth date (day + 40 for women) and a nonzero serial; no check digit |
| ahv | CH | 756.XXXX.XXXX.XC with the EAN-13 check digit |
| national_number | BE | eleven digits, check = 97 - (first nine mod 97) |
| nif | PT | nine digits, weighted mod 11 check digit |
| thai_id | TH | thirteen digits, weighted mod 11 check digit |
| tdc | TW | one letter (mapped to two digits) and nine digits, mod 10 check |
| israel_id | IL | nine digits, Luhn |
| nhs | GB | ten digits, weighted mod 11 check digit |
| btc_address | any | Bitcoin base58 address: version byte and double-SHA-256 checksum |

**Evidence.** `tests/pii_corpus.rs` generates samples of every kind with an independent implementation of each check, puts them in six kinds of surrounding text, and requires that all are found: 1,600 in a normal test run and 40,000 with `cargo test --release -p vb-detect --test pii_corpus -- --include-ignored` (under a second of test time once built). A copy with one digit changed must not be reported as the same kind; My Number, CURP, CPF, CNPJ, NIK (which has no check digit at all) and a few others have check digits that map two values to one, so a small, stated share of single-digit changes is invisible to the standard's own check and is tolerated. 37,824 of the 40,000 were reported as the kind that generated them; the rest are digit-only numbers that are also valid under another country's check. Published test vectors (the standards' own examples) are checked in the unit tests. `benches/pii_bench.rs` scans a source tree for false positives: 41 hits in 560,440 lines of Rust (0.73 per 10,000), of which 24 are real maintainer emails and 12 are documentation phone numbers; speed is about 4.3 ms per 100 KB.

**Limits.** No names, postal addresses, free text or passport numbers (no checksum, and names need entity recognition). A run of digits with no separators is only reported when an identity or card word is within the 48 bytes before it, which is what keeps code constants out; a number written with no label in a prompt will pass. Email addresses on reserved example domains are skipped. Regional coverage is the list above, not every country.

## Large corpora

`tests/corpus.rs` checks recall at a size that means something. A thousand registered secrets, each hidden in every encoding the harness knows (8,750 variants), run in a normal test; twenty-five thousand secrets (about 220,000 variants, all found) run with `cargo test --release -p vb-detect --test corpus -- --ignored`, in about 45 seconds. The same file generates 25,200 provider keys in 28 documented shapes (AWS, GitHub, Slack, Stripe, Anthropic, OpenAI, Google, JWT, private-key blocks, connection-string passwords) that the engine has never been told about, and every one is found. `tests/fuzz.rs` throws tens of thousands of random and mangled inputs at the engine and checks that nothing panics, every range lies inside the input, and a secret is found wherever it sits.
