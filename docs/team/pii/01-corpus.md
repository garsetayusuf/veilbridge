# Track B PII lab: corpus and scorer (B0)

A self-written, synthetic corpus and a scorer for the Track B kinds (`name`, `address`)
in the three in-scope languages (English, Indonesian, German). Committed as code:
`crates/vb-detect/tests/pii_lab.rs`. No third-party data is used or committed.

## What it holds

- **Positives**: 200 per kind per language (1,200), generated from word lists written in
  the test file (English/Indonesian/German first and last names, US/UK street addresses,
  Indonesian `Jl. ... No. ... Kel./Kec.` addresses, German `...straße Nr., PLZ Stadt`
  addresses), each placed in a template that is sometimes labelled (`Customer:`,
  `Alamat:`, `Anschrift:`) and sometimes bare (`Thanks,\n{name}`, `{address}`).
- **Negatives**: 1,000 per language (3,000), drawn from hard categories: code (types
  and identifiers named `Address`, `Customer`, `Name`; comments with capitalized words
  like "Mark" and "Grace"), config, logs, tickets, commit messages, and package
  manifests (`package.json`, `Cargo.toml`, `pyproject.toml`, `composer.json`, `go.mod`,
  `Cargo.lock`, `package-lock.json` with author/owner fields). A negative is a text in
  which no `name` or `address` may be reported.
- Deterministic: one fixed seed, no clock, no network.

## Scorer

`cargo test -p vb-detect --test pii_lab -- --nocapture` prints precision, recall and F1
per kind and language (spans, overlap matching), plus tp/fp/fn. The same command
reproduces every number below.

Baseline at B0 (before the Track B recognizers; HEAD of this phase):

| kind | lang | P | R | F1 |
| --- | --- | --- | --- | --- |
| name | en | 1.000 | 0.100 | 0.182 |
| name | id | 1.000 | 0.100 | 0.182 |
| name | de | 1.000 | 0.100 | 0.182 |
| address | en | 1.000 | 1.000 | 1.000 |
| address | id | 1.000 | 0.000 | 0.000 |
| address | de | 1.000 | 0.000 | 0.000 |

The English address recall is the existing US street shape; every other cell is the
existing honorific/label name rule. Zero negatives produced a `name` or `address` hit at
baseline.

## Targets (agreed from this curve)

- Precision target (both kinds): **≥ 0.95** on this corpus; for enforcement, zero hits
  on the dependency source tree as well.
- Recall floors, fixed at the phase that builds each recognizer from the measured
  curve, never lowered afterwards: address (B2) and name (B3) record theirs in their
  phase docs.
- Code false-positive budget: manifests **0** (B1), dependency-tree hits recorded per
  kind per phase.

## Public labeled sets

None is used. If one is added later it is downloaded at benchmark time into
`target/bench-data/` (git-ignored) with a pinned URL and SHA-256, never committed; a
committed fixture stays self-written or synthetic.
