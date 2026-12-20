# Enforcement and `pii_sensitivity` thresholds (B5)

## The switch

One list decides enforcement: `ENFORCED_RULES` in `crates/vb-detect/src/engine.rs`
(`pii:name`, `pii:address` would be one entry each), and the per-rule kill switch
`VEILBRIDGE_RULES_REPORT_ONLY=pii:name|all` turns any of them back to report-only
without a new release. `pii::SHADOW_KINDS` marks the hits report-only in the engine; a
kind is acted on only when its rule is in `ENFORCED_RULES` and not disabled.

## The measured gate, per kind

Targets (never lowered): zero false positives on the dependency source tree, a code
false-positive budget of 1.5 per 10,000 lines for shadow, and precision ≥ 0.95 on the
PII lab corpus.

| kind | corpus P / R | dependency tree (5,060,721 lines) | gate |
| --- | --- | --- | --- |
| name | 1.000 / 0.96–1.00 | 473 hits (0.93 per 10,000 lines) | **not met** (zero required) |
| address | 1.000 / 1.000 | 7 hits (all `10 Downing Street` example strings in serde_json) | **not met** (zero required) |

**Verdict: neither kind is enforced.** Both stay shadow, with their numbers
recorded. The 7 address hits are genuine address shapes in documentation examples,
not personal data; if those count as true positives the address gate would pass. That
is a decision to ask for, not one to take here: the rule says zero false positives,
so any hit keeps the kind in shadow. Name has 473 hits and clearly stays shadow.

## `pii_sensitivity`

Read from the user and managed policy layers only (`enforced_policy()`); the project
layer cannot set it. Per-kind minimum confidence, from the calibration curve in
[05-evasion.md](05-evasion.md):

| kind | low | standard (default) | high |
| --- | --- | --- | --- |
| name | 0.62 | 0.0 | 0.0 |
| address | 0.70 | 0.0 | 0.0 |
| every identity kind | 0.0 | 0.0 | 0.0 |

- `standard` keeps every hit: the default behavior is unchanged.
- `low` keeps only the curve's high-precision end: at 0.62 `name` keeps 96% of its
  recall and `address` 100% on the lab corpus, where precision is 1.0 at every
  threshold.
- `high` has nothing below the default to admit yet, so it equals `standard`. It
  becomes meaningful when a detector emits lower-confidence candidates.
- A broken policy keeps `standard` in the scan view (the caller fails closed
  elsewhere).

## Default classes when enforced

`use_only` for `name` and `address` (an agent must read and edit them; the broker
restores them inside a command), `redact` for identity personal data. The class
override `classes.pii_name` still wins. Documented in the detection README.

## Gate

Docker (`rust:1-bookworm`, shared `vb-cargo-target`): `cargo test --workspace --locked`
46 suites, **578 passed, 0 failed**; `cargo clippy --workspace --all-targets --locked
-- -D warnings` exit 0. The phase's own fixtures: `thresholds_follow_the_calibration`
(vb-core), `pii_sensitivity_selects_the_confidence_threshold` (vb-core integration:
standard keeps the 0.55 name, low drops it, a 0.7 structured hit survives low, a broken
policy falls back to standard) and `names_and_addresses_are_use_only_when_enforced`
(vb-detect).

Speed (same commands, first run after a rebuild dropped, median of 3): scan per 100 KB
**0.86 ms** (unchanged from B4), hook-path p99 **1.31 ms** (B4 1.33), daemon sanitize
p99 **0.034 ms** (B4 0.035). Against v0.7.8 (scan 0.80 ms, sanitize p99 0.034 ms): scan
+7.5%, sanitize 0%, both inside the cumulative +20% / +30% limits.

## Skipped, and the question

No kind was enforced, so there is no new enforcement to verify beyond the kill-switch
tests that already exist for the rule mechanism. Whether the 7 address hits on the
dependency tree count as false positives decides `address` enforcement - that needs an
answer before the switch is flipped. No dashboard page was added (optional).

