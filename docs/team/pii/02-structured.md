# Structured keys, shadow (B1)

`author: Jane Doe`, `billing_address: 123 Main Street`, `Anschrift: Hauptstraße 12, 10115 Berlin`,
`Nama pelanggan: Budi Santoso` now produce `name`/`address` hits. `name` and `address` are
**shadow kinds**: the engine marks them report-only (`pii::SHADOW_KINDS`), so they are
detected, counted and shown, never replaced or blocked, until a later phase enforces a
kind whose measured gate passes.

## Rules

- A key is a word before `:` or `=` (case-insensitive, ASCII) from a fixed table:
  human parents (`author`, `customer`, `contact`, `owner`, `patient`, `client`,
  `employee`, `recipient`, `guardian`, `spouse`, `witness`, `tenant`, `landlord`,
  `buyer`, `seller`, `Kontakt`, `Ansprechpartner`, `Kunde`, `Pelanggan`, `Pemilik`,
  `Pasien`), mailing keys (`address`, `billing`, `shipping`, `delivery`, `mailing`,
  `postal`, `Anschrift`, `Adresse`, `Alamat`, `Lieferadresse`, `Rechnungsadresse`,
  `Wohnadresse`), and name modifiers (`full`, `first`, `last`, `legal`, `middle`,
  `surname`, `Vorname`, `Nachname`).
- A bare `name:`/`nama:` is not a person: the word needs a parent (`customer_name`,
  `Nama pelanggan`).
- The value must read as a name (1-4 capitalized tokens, no type word, no log level, no
  placeholder, no acronym, no call/path after it) or as an address (a line with a
  letter and a digit, a street suffix or postal code, and never an IP, hex or URL).
- Package manifests are excluded by content (`manifest_like`): `package.json`,
  `Cargo.toml`, `pyproject.toml`, `composer.json`, `go.mod`, lockfiles. An author there
  is project metadata, not a person's private data.
- Cost: one `memchr2` pass for `:`/`=`; per separator a short backward word scan and a
  length-switched key lookup; the value regex-free parser runs only on a key hit.

## Measured (pii_lab corpus, `cargo test -p vb-detect --test pii_lab -- --nocapture`)

| kind | lang | P | R | F1 | fp |
| --- | --- | --- | --- | --- | --- |
| name | en | 1.000 | 0.490 | 0.658 | 0 |
| name | id | 1.000 | 0.500 | 0.667 | 0 |
| name | de | 1.000 | 0.500 | 0.667 | 0 |
| address | en | 1.000 | 1.000 | 1.000 | 0 |
| address | id | 1.000 | 0.700 | 0.824 | 0 |
| address | de | 1.000 | 0.700 | 0.824 | 0 |

Manifest false positives: **0** (`a_package_manifest_never_yields_a_name_or_an_address`).
No negative sample produced a `name` or `address` hit.

## Dependency source tree and speed

Docker (`rust:1-bookworm`, shared `vb-cargo-target`), same commands each phase, first
run after a rebuild dropped, median of the next 3.

- Dependency source tree (`pii_bench`, 10,863 files, 5,060,721 lines, 199.4 MB):
  **858-863 hits** at B1 (1.71 per 10,000 lines): `address` 12 (7 at baseline),
  `name` 141 (58 at baseline). The new name hits are real names in labels and
  comments (`Dr Stephen N Henson` in an OpenSSL header is an example); they are the
  shadow count, not replacements.
- Scan per 100 KB (`pii_bench` speed): **0.82 ms** median, baseline v0.7.8 **0.80 ms**
  (0.80/0.78/0.80) → **+2.5%** (limit +10% per phase, +20% cumulative).
- Hook-path p99 (`detect_bench --pii --secrets 1000`, 100 KB payload): **1.14 ms**
  median (1.13/1.17/1.14), baseline 2.52 ms median (1.15/3.32/2.52 - p99 over 79
  samples is the max and noisy; every B1 run is below every baseline median run).
- Daemon sanitize p99 (`core_bench`, 8.4 KB, no secrets): **0.037 ms** median vs
  baseline 0.034 ms → **+8.8%** (limit +20% per phase, +30% cumulative).

Verdict: speed gates pass.

