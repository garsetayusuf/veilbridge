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

Measured against the project's quality targets.

| Target | Required | Measured |
| --- | --- | --- |
| Recall on known secrets, every encoding | 100% | 100%: every byte pattern the M0 canary harness searches for is detected (`tests/canary_recall.rs`) |
| Recall on unknown provider keys | 95% or more | 100.00% recall for every format on the current tree: 15 formats × 2,000 generated keys each = 30,000 keys, 0 of 2,000 missed per format (`tests/pattern_recall.rs`) |
| False positives on non-secret code (secret patterns and entropy, no personal data) | under 1 per 10,000 lines | 0.03 per 10,000 lines: 13 detections in 4.96 million lines of source, all credentials written into documentation or test vectors |
| False positives with personal-data detection (`benches/pii_bench.rs`, dependency source tree) | under 1 per 10,000 lines | 1.52 per 10,000 lines: 765 hits in 5,035,495 lines (10,794 files, 198.6 MB) — address 7, name 58, email 528, ipv4 77, ipv6 29, phone 36, plus digit-only ID kinds; most hits are real addresses and emails in example strings. The three 0.7.0 heuristic kinds are context-gated. Speed ≈0.8 ms per 100 KB (0.77-0.87 over two runs) after the letter-mixed shapes were fused into the shared scans (1.48-1.51 after the PII detector groups went parallel, 3.28 before; the earlier 0.73 per 10,000 and 4.3 ms numbers predated those context-gated detectors) |
| Latency, 100 KB payload | under 5 ms at p99 | p99 0.62-1.0 ms with 50 known secrets, 0.61-0.66 ms with 1,000, 0.60-0.65 ms with 10,000 (p50 0.46-0.51 ms, three runs each; one run right after a rebuild measured 3.12 ms at 50). With personal-data detection on, as the daemon runs it, p50 0.62-0.87 ms and p99 1.14-1.89 ms at 10,000 secrets (two runs), inside the 5 ms limit; the 0.5 ms p99 stretch target is not reached, and without PII the same probe is p99 0.63 ms |

The first version of the matcher took 3.2 ms at p99. Profiling showed known-value matching was 2.74 ms of 3.0 ms, spent mostly on a hash-map lookup per input byte, so it now uses the filter above, scans positions independently, and runs the two detectors in parallel on payloads of 32 KB or more. The detections are identical before and after (13 on the corpus).

| 100 KB payload, 50 secrets | Before | After |
| --- | --- | --- |
| Known-value matching | 2.74 ms | 0.33 ms |
| Patterns and entropy | 0.26 ms | 0.24 ms |
| End to end, p99 | 3.17 ms | 0.43 ms |

That table is the measurement made when the change landed; the results table above holds the current figures.

Reproduce the last two results, with 50, 1,000 or 10,000 secrets, using:

```bash
docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm sh -c 'cargo fetch -q; cargo bench -q -p vb-detect --bench detect_bench -- /usr/local/cargo/registry/src --secrets 1000'
```

## Limits

- **Short secrets are not indexed.** A secret under 12 bytes cannot be matched by value, and `KnownSecrets::add` refuses it with `AddError::TooShort` instead of ignoring it. Patterns and entropy do not cover short passwords either.
- **The false-positive corpus is a proxy.** It is the Rust source of 10,794 files (5,035,495 lines, 198.6 MB) of dependencies, heavy on cryptography, not a purpose-built benchmark corpus, which does not exist yet. Other languages and application code are unmeasured. The personal-data false-positive rate on it is 1.52 per 10,000 lines, above the under-1 target, mostly from real addresses and emails in example strings and the context-gated address/name rules.
- **Latency was measured up to 10,000 secrets** on one machine (a Linux aarch64 container). The tail growth once reported at 10,000 secrets (p99 1.55 ms against a p50 of 0.39 ms) did not reproduce on re-measurement: three runs each measured p99 0.60-0.98 ms across 50, 1,000 and 10,000 secrets against a p50 of 0.46-0.51 ms (one run right after a rebuild measured 3.12 ms at 50). With personal-data detection on, as the daemon runs it, p99 is 1.14-1.89 ms at 10,000 secrets (two runs). Memory per secret has not been measured.
- **The entropy detector needs a digit.** That removes identifiers and header names, and costs a small share of OpenAI-style keys that happen to have none (unmeasured; a sweep over generated keys would measure it).
- **Unquoted values count only in config style.** `KEY=value` and `key: value` at the start of a line, optionally after a diff marker or line-number gutter (`+KEY=`, `12:KEY=`). A secret assigned unquoted in code is not flagged by the entropy detector.
- **No open-vocabulary free-text entity recognition (NER).** Personal-data detection covers emails, payment cards, IBANs, phones, public IP addresses, Bitcoin addresses and national identity numbers from 30 regions, plus three deterministic strong-context/fixed-shape kinds: passport (only beside a passport keyword), street address, and a name only after an honorific or an explicit name label (see [Personal data](#personal-data)). Open-vocabulary free-text NER (arbitrary names and addresses in prose) is not built and was explicitly skipped for this release. The three strong-context rules are heuristics: a name label can flag code such as `first_name: String`, the address rule can match capitalized prose, and the passport rule can match a date after the keyword.
- **Wired into the daemon.** `Engine::enable_pii()` is called by the daemon at startup (`veilbridge serve daemon`), so scans, sanitization and hooks include personal data. `veilbridge scan --scope` / `--countries` filter regional personal data in the CLI.

## Personal data

`PiiSet` finds personal data with a standard check, and `Engine::enable_pii()` (which `veilbridge serve daemon` calls) adds it to a scan. A hit carries its kind, its ISO 3166 region and a confidence.

| Kind | Region | Checked against |
| --- | --- | --- |
| email | any | RFC 5322 shape; RFC 2606 reserved domains skipped |
| card | any | ISO/IEC 7812 issuer ranges and Luhn |
| iban | any | ISO 13616 length table (88 countries) and ISO 7064 mod 97-10 |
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
| passport | -- | 6–9 digit passport-shaped candidate only when a passport keyword (passport, passaporte, passeport, reisepass, paspoort, passaporto, паспорт, パスポート, 护照) is within 40 bytes before or 20 bytes after it; confidence 0.8 |
| address | -- | a numbered street address with a capitalized suffix; a country format (US, UK, German `...straße Nr., PLZ Stadt`, Indonesian `Jl. ... No. ... Kel./Kec.`); or a mailing-context key (`address`, `billing`, `shipping`, `Anschrift`, `Adresse`, `Alamat`, ...) with an address-shaped value - never an IP, hex or URL value; confidence 0.7–0.75 |
| name | -- | after an honorific (Mr, Mrs, Ms, Miss, Dr, Prof, Sir, Mx, Herr, Frau, Bapak, Ibu) or an explicit label (`full/legal/first/last/patient/customer/client/employee/holder/emergency contact name`, or `full_name`-style, followed by `:` or `=`), or behind a human parent key (`author:`, `Customer:`, `Kontakt:`, `Nama pelanggan:`); bare `name:` is not matched, a type word (`first_name: String`) is not a name, and a package manifest's `author`/`owner` is skipped; confidence 0.7–0.75 |

`name` and `address` are **shadow kinds**: detected and counted (`veilbridge status`, `scan --explain`) but not replaced or blocked until their measured gate passes (Track B). They are rule-based PII recognition, not open-vocabulary entity recognition. When enforced, a name or address is `use_only` (an agent must read and edit it, and the broker restores it inside a command) and identity personal data is `redact`; `pii_sensitivity` selects per-kind confidence thresholds (`low` keeps only the calibrated high-precision end).

Input is normalized before matching: zero-width and soft-hyphen characters are dropped, common Cyrillic and Greek homoglyphs folded to ASCII, one wrapped line is joined where a value can wrap, and base64 runs under a data key (`data:`, `payload=`, ...) are decoded and scanned. Invalid UTF-8 is not normalized. Hits are mapped back to the original offsets.

**Evidence.** `tests/pii_corpus.rs` generates samples of every checksummed/fixed-shape kind with an independent implementation of each check, puts them in six kinds of surrounding text, and requires that all are found: 1,600 in a normal test run and 40,000 with `cargo test --release -p vb-detect --test pii_corpus -- --include-ignored` (under a second of test time once built). The 40,000-sample corpus covers the checksummed/fixed-shape kinds above (all except the last three), not the three strong-context heuristics added in 0.7.0; those are covered by unit tests in `src/pii.rs` (`passport_numbers_need_a_passport_keyword`, `street_addresses_are_found_and_prose_is_not`, `names_only_after_an_honorific_or_a_label`). A copy with one digit changed must not be reported as the same kind; My Number, CURP, CPF, CNPJ, NIK (which has no check digit at all) and a few others have check digits that map two values to one, so a small, stated share of single-digit changes is invisible to the standard's own check and is tolerated. 37,824 of the 40,000 were reported as the kind that generated them; the rest are digit-only numbers that are also valid under another country's check. Published test vectors (the standards' own examples) are checked in the unit tests. `tests/pattern_recall.rs` now has 15 formats, 2,000 generated keys each (30,000 keys), and every format measured 100.00% recall on the current tree (0 of 2,000 missed per format); the seven formats added in 0.7.0 (`gitlab-token`, `npm-token`, `pypi-token`, `huggingface-token`, `sendgrid-key`, `slack-webhook`, `databricks-token`) also have unit tests. `benches/pii_bench.rs` scans the dependency source tree for false positives: 765 hits in 5,035,495 lines of source (10,794 files, 198.6 MB; 1.52 per 10,000 lines) — address 7, name 58, email 528, ipv4 77, ipv6 29, phone 36, plus digit-only ID kinds — most of them real addresses and emails in example strings; speed is ≈0.8 ms per 100 KB with the letter-mixed shapes fused into the shared scans. The earlier 0.73 per 10,000 and 4.3 ms figures predate the 0.7.0 context-gated detectors.

**Limits.** Open-vocabulary free-text entity recognition (arbitrary names/addresses in prose) is not built and was explicitly skipped for this release; no check-digit corpus exists for the three deterministic strong-context kinds (passport beside a keyword, street address, name after an honorific or explicit label), which are heuristics and can false-positive — a name label can flag code like `first_name: String`, the address rule can match capitalized prose, and the passport rule can match a date after the keyword. Those three kinds are context-gated, and the personal-data false-positive rate on the dependency tree (1.52 per 10,000 lines) is above the under-1 target. A run of digits with no separators is only reported when an identity or card word is within the 48 bytes before it, which is what keeps code constants out; a number written with no label in a prompt will pass. Email addresses on reserved example domains are skipped. Regional coverage is the list above, not every country.

## Large corpora

`tests/corpus.rs` checks recall at a size that means something. A thousand registered secrets, each hidden in every encoding the harness knows (8,750 variants), run in a normal test; twenty-five thousand secrets (218,750 variants, all found) run with `cargo test --release -p vb-detect --test corpus -- --ignored`, in about 5 seconds on one aarch64 container. The same file generates 25,200 provider keys in 28 documented shapes (AWS, GitHub, Slack, Stripe, Anthropic, OpenAI, Google, JWT, private-key blocks, connection-string passwords) that the engine has never been told about, and every one is found. `tests/pattern_recall.rs` generates per format across 15 formats, 2,000 keys each (the 8 original ones plus the 7 added in 0.7.0: GitLab, npm, PyPI, Hugging Face, SendGrid, Slack webhook and Databricks tokens). `tests/fuzz.rs` throws tens of thousands of random and mangled inputs at the engine and checks that nothing panics, every range lies inside the input, and a secret is found wherever it sits.

## Speed

| Speed (release, one Linux container) | Measured |
| --- | --- |
| Detection, 100 KB | ~0.8 ms per 100 KB with PII (0.6-1.0 ms p99 without) |
| A hook process | ~0.9 ms p50, ~3 ms p99 |
| Daemon sanitize, 7 KB | ~0.27 ms p50 |

## Use from Rust

Not on crates.io; depend on it by path or from git.

```rust
use vb_detect::{Engine, KnownSecrets};

let mut known = KnownSecrets::new();
known.add("OPENAI_API_KEY", ".env", "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP")?;
let engine = Engine::new(known);
for d in engine.scan(b"curl -H 'Authorization: Bearer sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP' ...") {
    println!("bytes {}..{}: {:?} (confidence {:.2})", d.start, d.end, d.kind, d.confidence);
}
```
