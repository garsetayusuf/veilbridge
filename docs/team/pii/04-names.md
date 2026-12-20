# Name recognizer (B3)

Still shadow: `name` is report-only, detected, counted and shown, never replaced.
Rule-based PII recognition with a gazetteer and context rules, not a model.

## Rules added

- **Gazetteer**: common given names and family names in English, Indonesian and German
  (`GIVEN_NAMES`, `FAMILY_NAMES`, exact case, sorted). Two capitalized words that are
  both known are a name even without a label (`Thomas Lee`, `Budi Santoso`,
  `Jürgen Müller`).
- **Common-word names need a label or a salutation**: `Mark`, `Grace`, `Bill`, `May`
  and the rest of `AMBIGUOUS_NAMES` are rejected from a bare pair (`Mark Smith`), and
  accepted only with a salutation/closing before (`Dear Mark Smith`) or a clause
  after (`Mark Smith wrote:`).
- **Single tokens need a salutation**: `Dear Budi` yes, a bare `Budi` no.
- **Contexts**: `Dear`, `Thanks,`, `Regards,`, `Sincerely,`, `cc:`, `Grüße`, `Hormat
  kami,`, `Salam,` before; `wrote:`, `schrieb:`, `menulis:` after.
- **Honorifics** extend the existing rule to `Herr`, `Frau`, `Bapak`, `Ibu`, `Pak`,
  `Sdr`, `Sdri`; name tokens are Unicode (`Jürgen`, `Müller`) in both the honorific
  and the label rules.
- **Exclusions**: a token glued to a path or identifier (`::`, `.`, `_`, `/`, `-`), a
  pair followed by a call, index, field or path, type words, log levels, places (via
  the stop list), acronyms, and pairs with no lowercase letter.
- Cost: decided from the word-run pass the shape scan already walks; the gazetteer is
  a binary search per capitalized pair start.

## Measured (pii_lab corpus, `cargo test -p vb-detect --test pii_lab -- --nocapture`)

| kind | lang | P | R | F1 | fp |
| --- | --- | --- | --- | --- | --- |
| name | en | 1.000 | 0.960 | 0.980 | 0 |
| name | id | 1.000 | 0.980 | 0.990 | 0 |
| name | de | 1.000 | 1.000 | 1.000 | 0 |

Targets agreed from the B0 curve: **precision ≥ 0.95, recall ≥ 0.80 per language**.
Met on this corpus. The corpus names are drawn from pools written in the test file, so
overlap with the gazetteer makes this an upper bound of what the gazetteer covers; the
dependency-tree count below is the precision evidence that matters.

## Dependency source tree and speed

Docker (`rust:1-bookworm`, shared `vb-cargo-target`), same commands each phase, first
run after a rebuild dropped, median of the next 3.

- Dependency source tree (`pii_bench`, 10,863 files, 5,060,721 lines, 199.4 MB):
  **1,190 hits** (2.35 per 10,000 lines) at B3: `name` 473 (0.93 per 10,000 lines),
  `address` 7. The code FP budget for a shadow kind is **1.5 per 10,000 lines** (0 for
  enforcement): met for `name`. The shown hits are mostly real names in headers
  (`Brian Smith`, `Steven Allen`) and a few type-like tokens (`Expr`, `Owner`, `Waker`).
- Scan per 100 KB (`pii_bench` speed): **0.83 ms** median (0.81/0.83/0.87) vs B2's 0.82 →
  **+1.2%** (limit +10% per phase, +20% cumulative against v0.7.8's 0.80).
- Hook-path p99 (`detect_bench --pii --secrets 1000`, 100 KB payload): **1.15 ms**
  median (1.14/1.15/1.24) vs B2's 1.25 → **-8%** (limit +20% per phase).
- Daemon sanitize (`core_bench`, 8.4 KB, no secrets): **p99 0.036 ms** median vs B2's
  0.037 (-2.7%), p50 0.029 ms unchanged. One earlier run of this tiny path showed
  p99 0.149 ms; with 50 samples p99 is the max, so it is noise, and p50 is the stable
  number.

Verdict: speed gates pass. The first B3 attempt failed the scan gate (+22%) because
the gazetteer lookup ran for every capitalized word; it now rejects on the next byte
and only spends on a pair when one token is a known name.

