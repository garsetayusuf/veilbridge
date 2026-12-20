# Evasion handling and calibration (B4)

Still shadow. Four evasions are handled before matching, with hits mapped back to the
original offsets:

| Evasion | Handling |
| --- | --- |
| zero-width / soft hyphen (`U+200B/200C/200D/2060/FEFF/00AD`) | dropped from a normalized copy |
| homoglyphs (Cyrillic/Greek lookalikes: `а е о р с у х і ј ...`) | folded to ASCII |
| split across lines | one line break is allowed inside a keyed name value, a gazetteer name pair, an honorific name, a German street/house number and an Indonesian `Jl.` address; a name join is kept only when both halves are known name tokens |
| base64 | runs of 12+ alphabet chars under a data-ish key (`data:`, `payload=`, `content:`) are decoded and scanned; the whole run is reported with the decoded kind, at most 64 decodes per payload |

The normalized copy carries an offset map (only where the offset changes), so a hit is
reported over the original bytes - including the zero-width character it hid behind.
When normalization changed anything, the original is scanned too: folding a Cyrillic
passport keyword (`паспорт`) must not lose it. Invalid UTF-8 is not normalized (no
evasion has been seen in binary input).

## Gate

`cargo test -p vb-detect --test pii_lab -- --nocapture` prints:

- `evasion suite: 4760/4760 detected after zero-width, homoglyph, line-split or base64`
  - every evasion of a sample that is detected without it is still detected.
- the calibration curve, per kind and minimum confidence:

| kind | >= | P | R |
| --- | --- | --- | --- |
| address | 0.50-0.70 | 1.000 | 1.000 |
| address | 0.75 | 1.000 | 0.982 |
| name | 0.50-0.55 | 1.000 | 0.983 |
| name | 0.60-0.62 | 1.000 | 0.963 |
| name | 0.65-0.70 | 1.000 | 0.697 |
| name | 0.75 | 1.000 | 0.350 |

On this corpus the precision is 1.0 at every threshold, so the threshold choice is a
recall choice: `name` keeps 96% of its recall at 0.62 and 70% at 0.65. The corpus has
no false positives to trade away, so the curve says nothing about where precision
starts dropping - the dependency-tree counts do (see the phase docs). B5 uses this
table for `pii_sensitivity`.

## Speed (Docker, same commands each phase, median of 3, first run after a rebuild dropped)

- Scan per 100 KB (`pii_bench` speed): **0.86 ms** (0.85/0.86/0.86) vs B3's 0.83 →
  **+3.6%** (limit +10% per phase). Dependency-tree hits are unchanged (1,190).
- Hook-path p99 (`detect_bench --pii --secrets 1000`, 100 KB payload): **1.33 ms**
  (1.33/1.38/1.29) vs B3's 1.15 → **+15.7%** (limit +20% per phase).
- Daemon sanitize (`core_bench`, 8.4 KB, no secrets): p99 median 0.035 ms vs B3's 0.036.

The first B4 attempt measured +28% scan and +30% hook p99. A timing probe of the
components (same corpus) showed where it went: prefilter 0.01 ms, normalize 0.03 ms,
detectors 0.80 ms, the base64 key regex **0.19 ms** (a whole-payload regex pass). The
key check now rides the structured-key pass that already walks every `:`/`=` and the
run is only decoded there.
