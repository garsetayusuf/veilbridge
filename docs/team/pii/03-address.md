# Address recognizer (B2)

Country formats on top of the B1 structured keys, still shadow. `address` is
report-only (`pii::SHADOW_KINDS`): detected, counted and shown, never replaced.

## Rules added

- **German**: a capitalized compound ending in `traße`/`strasse`/`weg`/`allee`/`platz`/
  `gasse`/`ring`/`damm`/`ufer`, a 1-4 digit house number, an optional letter, and an
  optional `, 10115 Berlin`. Anchored on the suffix literals so the regex engine's
  prefilter keeps the pass cheap; a suffix that does not end the word ("Wegweiser") or
  a house number that is missing or runs into more digits is rejected.
- **Indonesian**: `Jl`/`Jalan` at a word boundary, a capitalized street name, and the
  rest of the line (house number, kelurahan, kecamatan, city, postal code), which must
  hold a digit.
- **Mailing keys**: `Ship to:` and `Kirim ke:` are now keys (their parent word decides),
  like `billing`, `shipping`, `Anschrift`, `Lieferadresse`, `Adresse`, `Alamat`.
- The US street shape (existing) is unchanged; UK addresses are found through it too
  (the street part), not by their postcode.
- A mailing-key value is never taken for an address when it is all digits and dots (an
  IP or version), all hex and `:`/`.` (an IPv6 or hex dump), or a URL.

## Measured (pii_lab corpus, `cargo test -p vb-detect --test pii_lab -- --nocapture`)

| kind | lang | P | R | F1 | fp |
| --- | --- | --- | --- | --- | --- |
| address | en | 1.000 | 1.000 | 1.000 | 0 |
| address | id | 1.000 | 1.000 | 1.000 | 0 |
| address | de | 1.000 | 1.000 | 1.000 | 0 |

The per-kind target agreed from the B0 curve: **precision ≥ 0.95 and recall ≥ 0.95**
on this corpus. Both are met for `address` here; enforcement still needs the zero-FP
dependency-tree gate (B5).

## Dependency source tree and speed

Docker (`rust:1-bookworm`, shared `vb-cargo-target`), same commands each phase, first
run after a rebuild dropped, median of the next 3.

- Dependency source tree (`pii_bench`, 10,863 files, 5,060,721 lines, 199.4 MB):
  **858 hits** (1.70 per 10,000 lines): `address` 7 (the baseline count; the German
  rule's first version counted all-caps macros such as `PRINTABLESTRING 19` as
  streets, fixed by requiring a mixed-case compound), `name` 141. The shown address
  hits are the `10 Downing Street` example strings in serde_json.
- Scan per 100 KB (`pii_bench` speed): **0.82 ms** median (0.84/0.81/0.82) vs B1's
  0.82 → **0%** (limit +10% per phase, +20% cumulative against v0.7.8's 0.80).
- Hook-path p99 (`detect_bench --pii --secrets 1000`, 100 KB payload): **1.25 ms**
  median (1.25/1.24/1.25) vs B1's 1.14 → **+9.6%** (limit +20% per phase).
- Daemon sanitize p99 (`core_bench`, 8.4 KB, no secrets): **0.037 ms** median vs B1's
  0.037 → **0%**.

Verdict: speed gates pass. The first B2 attempt failed the scan gate (+15.9%) because
two new literal-anchored regexes ran whole-payload passes; both country formats now
ride the existing word-run pass, so the cost is gone.

