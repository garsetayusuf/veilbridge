//! Replacing secrets in text with placeholders: `<S1>` use-only, `<E1>` reversible,
//! `<VB:REDACTED:...>` never restorable, stable per session. Fails closed: on any
//! error the text is not returned at all.

use vb_detect::DetectionKind;
use vb_ipc::{Outcome, ReplacementView, SanitizeData, code};
use vb_vault::{Error as VaultError, ValueClass};
use zeroize::Zeroizing;

use crate::core::{Core, entity_name, parse_class};

/// A region of the text to replace, with the secret it stands for.
struct Span {
    start: usize,
    end: usize,
    /// Known value beats pattern beats entropy when spans merge.
    priority: u8,
    class: ValueClass,
    entity: String,
    /// What to store in the vault: the secret's original for a known match (so every
    /// encoding of it gets the same token), or the matched text for a pattern.
    value: Zeroizing<String>,
}

impl Core {
    pub(crate) fn sanitize(&self, project: &str, session: &str, text: &str) -> Result<SanitizeData, Outcome> {
        // The enforced policy decides class overrides (`classes.<name>`) and fails
        // closed: a broken policy refuses to sanitize anything.
        let policy = self
            .enforced_policy()
            .map_err(|e| Outcome::err(code::INTERNAL, format!("the policy has errors, so nothing was returned: {e}")))?;
        let mut spans: Vec<Span> = Vec::new();
        for d in self.engine.scan(text.as_bytes()) {
            let (start, end) = char_boundaries(text, d.start, d.end);
            let span = match &d.kind {
                DetectionKind::Known { secret, .. } => {
                    let item = &self.registry.items()[self.indexed_items[*secret]];
                    Span { start, end, priority: 3, class: item.class, entity: entity_name(item.name()), value: Zeroizing::new(item.value().to_string()) }
                }
                DetectionKind::Pattern { id } => Span {
                    start,
                    end,
                    priority: 2,
                    class: if *id == "private-key-block" { ValueClass::Redact } else { ValueClass::UseOnly },
                    entity: id.replace('-', "_"),
                    value: Zeroizing::new(text[start..end].to_string()),
                },
                DetectionKind::Pii { kind, .. } => Span {
                    start,
                    end,
                    priority: 0,
                    class: ValueClass::Redact,
                    entity: format!("pii_{kind}"),
                    value: Zeroizing::new(text[start..end].to_string()),
                },
                DetectionKind::HighEntropy => Span {
                    start,
                    end,
                    priority: 1,
                    class: ValueClass::UseOnly,
                    entity: "high_entropy".into(),
                    value: Zeroizing::new(text[start..end].to_string()),
                },
            };
            spans.push(span);
        }
        for span in &mut spans {
            if let Some(class) = policy.class_for(&span.entity) {
                span.class = class;
            }
        }
        let spans = merge(spans);

        let mut out = String::with_capacity(text.len());
        let mut replacements = Vec::with_capacity(spans.len());
        let mut cursor = 0;
        for span in &spans {
            let placeholder = self.placeholder_for(project, session, span).map_err(|e| {
                // The text is deliberately not returned: it still holds the secret.
                Outcome::err(code::INTERNAL, format!("could not tokenize a secret, so nothing was returned: {e}"))
            })?;
            out.push_str(&text[cursor..span.start]);
            out.push_str(&placeholder);
            replacements.push(ReplacementView { start: span.start, end: span.end, placeholder });
            cursor = span.end;
        }
        out.push_str(&text[cursor..]);
        Ok(SanitizeData { text: out, replacements })
    }

    /// Replace only registered secret values (raw and their common encodings) with
    /// placeholders, leaving everything else untouched. Used to scrub transcripts and
    /// logs after the fact; a policy class override still applies, and a broken policy
    /// falls back to each secret's stored class so a scrub never leaves a value behind.
    pub(crate) fn scrub(&self, project: &str, session: &str, text: &str) -> Result<SanitizeData, Outcome> {
        let policy = self.enforced_policy().ok();
        let mut spans: Vec<Span> = Vec::new();
        for h in self.engine.known.scan(text.as_bytes()) {
            let (start, end) = char_boundaries(text, h.start, h.end);
            let item = &self.registry.items()[self.indexed_items[h.secret]];
            let entity = entity_name(item.name());
            let class = policy.as_ref().and_then(|p| p.class_for(&entity)).unwrap_or(item.class);
            spans.push(Span { start, end, priority: 3, class, entity, value: Zeroizing::new(item.value().to_string()) });
        }
        let spans = merge(spans);
        let mut out = String::with_capacity(text.len());
        let mut replacements = Vec::with_capacity(spans.len());
        let mut cursor = 0;
        for span in &spans {
            let placeholder = self.placeholder_for(project, session, span).map_err(|e| {
                Outcome::err(code::INTERNAL, format!("could not tokenize a secret, so nothing was returned: {e}"))
            })?;
            out.push_str(&text[cursor..span.start]);
            out.push_str(&placeholder);
            replacements.push(ReplacementView { start: span.start, end: span.end, placeholder });
            cursor = span.end;
        }
        out.push_str(&text[cursor..]);
        Ok(SanitizeData { text: out, replacements })
    }

    fn placeholder_for(&self, project: &str, session: &str, span: &Span) -> Result<String, VaultError> {
        let token = match self.vault.tokenize(project, "sanitize", &span.entity, &span.value, span.class) {
            Ok(t) => t,
            // The value was revoked: still remove it, with a marker that cannot be restored.
            Err(VaultError::Revoked) => return Ok(redacted_marker(&span.entity)),
            Err(VaultError::ClassConflict { existing }) => {
                // A policy class override applies to existing tokens too: redact returns
                // a marker directly, and any other class is reclassified in the vault so
                // placeholders, broker and display all follow the policy layer.
                if span.class == ValueClass::Redact {
                    return Ok(redacted_marker(&span.entity));
                }
                let _ = parse_class(existing);
                match self.vault.reclassify(project, "sanitize", &span.entity, &span.value, span.class) {
                    Ok(t) => t,
                    Err(VaultError::Revoked) => return Ok(redacted_marker(&span.entity)),
                    Err(e) => return Err(e),
                }
            }
            Err(e) => return Err(e),
        };
        self.vault.placeholder(session, &token)
    }
}

pub(crate) fn redacted_marker(entity: &str) -> String {
    format!("<VB:REDACTED:{}>", entity.to_ascii_uppercase())
}

/// Widen a byte range to whole characters. A match can end inside a multi-byte character
/// when a truncated copy of a non-ASCII secret was cut mid-character.
fn char_boundaries(text: &str, mut start: usize, mut end: usize) -> (usize, usize) {
    end = end.min(text.len());
    while start > 0 && !text.is_char_boundary(start) {
        start -= 1;
    }
    while end < text.len() && !text.is_char_boundary(end) {
        end += 1;
    }
    (start, end)
}

/// Merge overlapping spans into one region each. The merged span keeps the identity of its
/// highest-priority member, and takes the strictest class among them.
fn merge(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut out: Vec<Span> = Vec::new();
    for s in spans {
        match out.last_mut() {
            Some(last) if s.start < last.end => {
                let end = last.end.max(s.end);
                let redact = last.class == ValueClass::Redact || s.class == ValueClass::Redact;
                if s.priority > last.priority {
                    let start = last.start;
                    *last = s;
                    last.start = start;
                }
                last.end = end;
                if redact {
                    last.class = ValueClass::Redact;
                }
            }
            _ => out.push(s),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(start: usize, end: usize, priority: u8, class: ValueClass, entity: &str) -> Span {
        Span { start, end, priority, class, entity: entity.into(), value: Zeroizing::new(String::new()) }
    }

    #[test]
    fn overlapping_spans_become_one_with_the_best_identity_and_strictest_class() {
        let merged = merge(vec![
            span(10, 20, 1, ValueClass::UseOnly, "high_entropy"),
            span(0, 15, 3, ValueClass::UseOnly, "database_url"),
            span(14, 30, 2, ValueClass::Redact, "private_key_block"),
            span(40, 50, 2, ValueClass::UseOnly, "jwt"),
        ]);
        assert_eq!(merged.len(), 2);
        assert_eq!((merged[0].start, merged[0].end, merged[0].entity.as_str(), merged[0].class), (0, 30, "database_url", ValueClass::Redact));
        assert_eq!((merged[1].start, merged[1].end), (40, 50));
    }

    #[test]
    fn touching_spans_stay_separate() {
        assert_eq!(merge(vec![span(0, 5, 3, ValueClass::UseOnly, "a"), span(5, 9, 3, ValueClass::UseOnly, "b")]).len(), 2);
    }

    #[test]
    fn ranges_widen_to_character_boundaries() {
        let t = "ab\u{e9}cd"; // 'é' is bytes 2..4
        assert_eq!(char_boundaries(t, 0, 3), (0, 4));
        assert_eq!(char_boundaries(t, 3, 5), (2, 5));
        assert_eq!(char_boundaries(t, 0, 99), (0, t.len()));
    }
}
