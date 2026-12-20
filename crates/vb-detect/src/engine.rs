//! The detection engine: runs every detector and resolves overlaps and scores
//! confidence.

use crate::known::{Encoding, KnownSecrets};
use crate::patterns::PatternSet;

#[derive(Debug, Clone, PartialEq)]
pub enum DetectionKind {
    /// A secret the machine holds. `secret` indexes [`KnownSecrets::meta`].
    Known { secret: usize, encoding: Encoding },
    Pattern { id: &'static str },
    /// A high-entropy value assigned to a name like `token` or `password`.
    HighEntropy,
    /// Personal data (an email, a card number, a national identity number). Only when enabled.
    Pii { kind: &'static str, region: &'static str },
}

impl DetectionKind {
    /// The rule that matched, for `scan --explain`: a category and a rule id, never a
    /// value. Stable enough to script against; the ids are the detectors' own names.
    pub fn rule_id(&self) -> String {
        match self {
            DetectionKind::Known { .. } => "known-value".into(),
            DetectionKind::HighEntropy => "entropy".into(),
            DetectionKind::Pii { kind, .. } => format!("pii:{kind}"),
            DetectionKind::Pattern { id } => {
                if id.contains(':') {
                    (*id).into()
                } else {
                    format!("provider-format:{id}")
                }
            }
        }
    }

    /// Precedence when two detections cover the same bytes.
    fn priority(&self) -> u8 {
        match self {
            DetectionKind::Known { .. } => 3,
            DetectionKind::Pattern { .. } => 2,
            DetectionKind::HighEntropy => 1,
            DetectionKind::Pii { .. } => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Detection {
    pub start: usize,
    pub end: usize,
    pub kind: DetectionKind,
    pub confidence: f32,
    /// A weak structure or keyword hit: shown and counted, never replaced or blocked.
    pub report_only: bool,
}

/// Payloads at least this large are scanned by both detectors in parallel.
const PARALLEL_MIN_BYTES: usize = 32 * 1024;

#[derive(Default)]
pub struct Engine {
    pub known: KnownSecrets,
    pub patterns: PatternSet,
    /// Personal-data detectors, off unless asked for: they are heavier and noisier than secrets.
    pub pii: Option<crate::pii::PiiSet>,
}

impl Engine {
    pub fn new(known: KnownSecrets) -> Self {
        Engine { known, patterns: PatternSet::new(), pii: None }
    }

    /// Also look for personal data.
    pub fn enable_pii(&mut self) {
        self.pii.get_or_insert_with(crate::pii::PiiSet::new);
    }

    /// Detect secrets in `data`. Detections are sorted by start offset and none is
    /// contained in another of equal or higher precedence. A partial overlap is
    /// kept, so a caller that redacts both ranges covers the union.
    pub fn scan(&self, data: &[u8]) -> Vec<Detection> {
        // The detectors share nothing, so a large payload scans them side by side.
        // Below the threshold a thread costs more than it saves.
        let (known_hits, pattern_hits, pii_hits) = if data.len() >= PARALLEL_MIN_BYTES {
            std::thread::scope(|s| {
                let patterns = s.spawn(|| self.patterns.scan(data));
                let pii = self.pii.as_ref().map(|p| s.spawn(|| p.scan(data)));
                let known = self.known.scan(data);
                (
                    known,
                    patterns.join().expect("pattern scan does not panic"),
                    pii.map(|h| h.join().expect("pii scan does not panic")),
                )
            })
        } else {
            (self.known.scan(data), self.patterns.scan(data), self.pii.as_ref().map(|p| p.scan(data)))
        };
        let mut all: Vec<Detection> = Vec::new();
        for h in known_hits {
            let confidence = if h.encoding.is_partial() { 0.8 } else { 1.0 };
            all.push(Detection {
                start: h.start,
                end: h.end,
                kind: DetectionKind::Known { secret: h.secret, encoding: h.encoding },
                confidence,
                report_only: false,
            });
        }
        for h in pattern_hits {
            let kind = if h.id == "high-entropy-near-keyword" {
                DetectionKind::HighEntropy
            } else {
                DetectionKind::Pattern { id: h.id }
            };
            all.push(Detection { start: h.start, end: h.end, kind, confidence: h.confidence, report_only: h.report_only });
        }
        if let Some(pii_hits) = pii_hits {
            for h in pii_hits {
                all.push(Detection { start: h.start, end: h.end, kind: DetectionKind::Pii { kind: h.kind, region: h.region }, confidence: h.confidence, report_only: false });
            }
        }
        resolve(all)
    }
}

/// Drop each detection that is contained in another with equal or higher precedence
/// (longer wins on a tie), then sort by start.
fn resolve(mut all: Vec<Detection>) -> Vec<Detection> {
    all.sort_by(|a, b| {
        b.kind
            .priority()
            .cmp(&a.kind.priority())
            .then((b.end - b.start).cmp(&(a.end - a.start)))
            .then(a.start.cmp(&b.start))
    });
    // Every kept detection has a priority at least as high as the rest (the sort), so
    // "is d contained in a kept one" is just "does one start at or before d.start and
    // end at or after d.end": a prefix maximum of ends over compressed starts, which a
    // Fenwick tree answers in O(log n). Kept detections are still all reported: a
    // later, higher-range detection does not remove an earlier contained one.
    let mut starts: Vec<usize> = all.iter().map(|d| d.start).collect();
    starts.sort_unstable();
    starts.dedup();
    let mut tree = vec![0usize; starts.len() + 1];
    let mut kept = Vec::new();
    for d in all {
        let i = starts.binary_search(&d.start).expect("d.start was collected") + 1;
        let mut best = 0;
        let mut j = i;
        while j > 0 {
            best = best.max(tree[j]);
            j &= j - 1;
        }
        if best >= d.end {
            continue;
        }
        let mut j = i;
        while j < tree.len() {
            tree[j] = tree[j].max(d.end);
            j += j.isolate_lowest_one();
        }
        kept.push(d);
    }
    kept.sort_by_key(|d: &Detection| (d.start, d.end));
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP";

    fn engine() -> Engine {
        let mut known = KnownSecrets::with_key([3u8; 32]);
        known.add("OPENAI_API_KEY", ".env", KEY).unwrap();
        Engine::new(known)
    }

    #[test]
    fn known_value_beats_the_pattern_that_also_matches_it() {
        let text = format!("OPENAI_API_KEY={KEY}\n");
        let d = engine().scan(text.as_bytes());
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(matches!(d[0].kind, DetectionKind::Known { encoding: Encoding::Raw, .. }));
        assert_eq!(&text[d[0].start..d[0].end], KEY);
        assert_eq!(d[0].confidence, 1.0);
    }

    #[test]
    fn unknown_keys_fall_back_to_patterns() {
        let d = engine().scan(b"token=ghp_aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6");
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].kind, DetectionKind::Pattern { id: "github-token" });
    }

    #[test]
    fn a_pattern_inside_a_known_value_is_dropped_but_a_partial_overlap_is_kept() {
        let d = resolve(vec![
            Detection { start: 0, end: 40, kind: DetectionKind::Known { secret: 0, encoding: Encoding::Raw }, confidence: 1.0, report_only: false },
            Detection { start: 5, end: 20, kind: DetectionKind::HighEntropy, confidence: 0.6, report_only: false },
            Detection { start: 30, end: 60, kind: DetectionKind::Pattern { id: "jwt" }, confidence: 0.8, report_only: false },
        ]);
        assert_eq!(d.len(), 2);
        assert_eq!((d[0].start, d[0].end, d[1].start, d[1].end), (0, 40, 30, 60));
    }

    #[test]
    fn many_non_overlapping_detections_resolve_quickly() {
        let all: Vec<Detection> = (0..100_000)
            .map(|i| Detection { start: i * 20, end: i * 20 + 10, kind: DetectionKind::HighEntropy, confidence: 0.5, report_only: false })
            .collect();
        let started = std::time::Instant::now();
        let kept = resolve(all);
        let elapsed = started.elapsed();
        assert_eq!(kept.len(), 100_000);
        assert!(kept.windows(2).all(|w| w[0].end <= w[1].start), "kept hits are sorted and disjoint");
        assert!(elapsed < std::time::Duration::from_millis(100), "resolve took {elapsed:?}");
    }

    #[test]
    fn rule_ids_name_the_detector_never_the_value() {
        assert_eq!(DetectionKind::Known { secret: 0, encoding: Encoding::Raw }.rule_id(), "known-value");
        assert_eq!(DetectionKind::HighEntropy.rule_id(), "entropy");
        assert_eq!(DetectionKind::Pii { kind: "iban", region: "--" }.rule_id(), "pii:iban");
        assert_eq!(DetectionKind::Pattern { id: "github-token" }.rule_id(), "provider-format:github-token");
        let d = engine().scan(format!("OPENAI_API_KEY={KEY}").as_bytes());
        assert!(!d[0].kind.rule_id().contains(KEY), "the rule carries no value");
    }

    #[test]
    fn clean_text_has_no_detections() {
        assert!(engine().scan(b"fn add(a: u32, b: u32) -> u32 { a + b }\n").is_empty());
    }

    #[test]
    fn detections_are_sorted_by_offset() {
        let text = format!("a=ghp_aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6 b={KEY}");
        let d = engine().scan(text.as_bytes());
        assert_eq!(d.len(), 2);
        assert!(d[0].start < d[1].start);
    }
}
