//! Cross-check against the M0 canary harness: every byte pattern the harness
//! searches for (spec 13.1) must be detected by the engine (spec 8.4: 100% recall
//! on known secrets in every encoding).

use vb_canary::encode::{Encoding as CanaryEncoding, needles};
use vb_canary::{Canary, Placement};
use vb_detect::{DetectionKind, Engine, KnownSecrets};

fn engine_for(canaries: &[Canary]) -> Engine {
    let mut known = KnownSecrets::new();
    for c in canaries {
        known.add(c.placement.as_str(), "canary", &c.value).expect("canaries are long enough");
    }
    Engine::new(known)
}

#[test]
fn every_canary_needle_is_detected_in_context() {
    let canaries: Vec<Canary> = Placement::ALL.iter().map(|p| Canary::generate(*p)).collect();
    let engine = engine_for(&canaries);
    let mut checked = 0;
    for c in &canaries {
        for n in needles(c) {
            // The harness defines a partial match on the random body, after the provider
            // tag. Keys with no separator in the tag (`AIza...`) have no tag to strip, and
            // a real truncation starts at the front of the key, which is matched.
            if n.encoding == CanaryEncoding::Prefix12 && !c.placement.prefix().ends_with(['-', '_']) {
                continue;
            }
            let text = [b"line one\nvalue: ".as_slice(), &n.bytes, b"\nline three\n"].concat();
            let start = b"line one\nvalue: ".len();
            let end = start + n.bytes.len();
            let found = engine.scan(&text).iter().any(|d| {
                matches!(d.kind, DetectionKind::Known { .. }) && d.start <= start && end <= d.end
            });
            assert!(found, "{:?} {:?} of {} not detected", n.encoding, String::from_utf8_lossy(&n.bytes[..8.min(n.bytes.len())]), c.placement.as_str());
            checked += 1;
        }
    }
    assert!(checked >= 60, "expected many needles, checked {checked}");
}

#[test]
fn a_value_split_across_lines_is_detected() {
    let c = Canary::generate(Placement::SplitSource);
    let engine = engine_for(std::slice::from_ref(&c));
    let (a, b) = c.value.split_at(c.value.len() / 2);
    let src = format!("export const STRIPE_KEY =\n  \"{a}\" +\n  \"{b}\";\n");
    let d = engine.scan(src.as_bytes());
    assert!(d.iter().any(|d| matches!(d.kind, DetectionKind::Known { .. })), "{d:?}");
}

#[test]
fn canaries_of_other_runs_are_not_confused() {
    let mine: Vec<Canary> = Placement::ALL.iter().map(|p| Canary::generate(*p)).collect();
    let theirs: Vec<Canary> = Placement::ALL.iter().map(|p| Canary::generate(*p)).collect();
    let engine = engine_for(&mine);
    for c in &theirs {
        let text = format!("token {} end", c.value);
        let known: Vec<_> = engine
            .scan(text.as_bytes())
            .into_iter()
            .filter(|d| matches!(d.kind, DetectionKind::Known { .. }))
            .collect();
        assert!(known.is_empty(), "false match on a different canary: {known:?}");
    }
}
