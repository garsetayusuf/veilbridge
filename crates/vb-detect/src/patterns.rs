//! Pattern and entropy detectors.
//!
//! These catch secrets Veilbridge has never seen. Known-value matching is the
//! precise detector; these are the safety net, so each one trades recall for a low
//! false-positive rate with a format check or an entropy floor.

use regex::bytes::Regex;

/// One match: the secret's byte range and how sure the detector is.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternHit {
    pub id: &'static str,
    pub start: usize,
    pub end: usize,
    pub confidence: f32,
    /// A weak structure or keyword hit: counted and shown, never replaced or blocked.
    pub report_only: bool,
}

struct Pattern {
    id: &'static str,
    re: Regex,
    /// Capture group holding the secret (0 = the whole match).
    group: usize,
    /// Minimum Shannon entropy in bits per character, for formats that are loose.
    min_entropy: Option<f64>,
    confidence: f32,
    /// Report-only rules never block or replace; they are counted and shown.
    report_only: bool,
}

pub struct PatternSet {
    patterns: Vec<Pattern>,
    keyword: Regex,
    /// A short quoted string with nothing odd in it: one piece of a value written as
    /// `"abc" + "def"` over several lines.
    literal: Regex,
    /// `Authorization: Basic <base64>`, whose pair is decoded and checked. Matched on
    /// the lowercased copy (offsets are preserved); decoded from the original bytes.
    basic: Regex,
    /// `--password`/`--token` flag values, on the lowercased copy.
    flag: Regex,
    /// AWS key markers (`akia`, `aws_secret_access_key`) on the lowercased copy.
    aws_marker: Regex,
}

impl Default for PatternSet {
    fn default() -> Self {
        Self::new()
    }
}

impl PatternSet {
    pub fn new() -> Self {
        let p = |id: &'static str, re: &str, group: usize, min_entropy: Option<f64>, confidence: f32| Pattern {
            id,
            re: Regex::new(re).unwrap_or_else(|e| panic!("bad pattern {id}: {e}")),
            group,
            min_entropy,
            confidence,
            report_only: false,
        };
        // Weak rules: structure and keyword shapes that are reported and counted but
        // never block or replace. Their confidence is low on purpose, so a strong
        // detector covering the same bytes wins the dedupe.
        let weak = |id: &'static str, re: &str, group: usize| Pattern {
            id,
            re: Regex::new(re).unwrap_or_else(|e| panic!("bad pattern {id}: {e}")),
            group,
            min_entropy: None,
            confidence: 0.4,
            report_only: true,
        };
        let patterns = vec![
            p("aws-access-key-id", r"\b(?:AKIA|ASIA|AGPA|AIDA|AROA|ANPA)[0-9A-Z]{16}\b", 0, None, 0.9),
            p("github-token", r"\bgh[pousr]_[A-Za-z0-9]{36,255}\b", 0, None, 0.95),
            p("github-fine-grained-pat", r"\bgithub_pat_[A-Za-z0-9_]{50,255}\b", 0, None, 0.95),
            p("slack-token", r"\bxox[abprs]-[A-Za-z0-9-]{10,}\b", 0, None, 0.9),
            p("stripe-key", r"\b[sr]k_(?:live|test)_[A-Za-z0-9]{16,}\b", 0, None, 0.95),
            // Public by design, but a source file that splits one over several lines is
            // treating it as private, and hiding it from a model costs nothing.
            p("stripe-publishable-key", r"\bpk_(?:live|test)_[A-Za-z0-9]{16,}\b", 0, None, 0.7),
            p("anthropic-key", r"\bsk-ant-[A-Za-z0-9_-]{20,}", 0, None, 0.95),
            p("openai-key", r"\bsk-(?:proj-|svcacct-|admin-)?[A-Za-z0-9_-]{32,}", 0, Some(3.5), 0.85),
            p("google-api-key", r"\bAIza[0-9A-Za-z_-]{35}", 0, None, 0.9),
            // Through the END line so redaction removes the body too; a truncated block
            // matches to the end of the data, a bare header mention does not match.
            p(
                "private-key-block",
                r"-----BEGIN (?:[A-Z]+ )?PRIVATE KEY(?: BLOCK)?-----[A-Za-z0-9+/=\s\\:,.-]{40,8000}?(?:-----END (?:[A-Z]+ )?PRIVATE KEY(?: BLOCK)?-----|\z)",
                0,
                None,
                0.99,
            ),
            p("jwt", r"\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}", 0, None, 0.8),
            // The password part of scheme://user:password@host.
            p("connection-string-password", r"\b[a-z][a-z0-9+.-]*://[^\s:/@]+:([^\s@/]{3,})@", 1, None, 0.85),
            p("gitlab-token", r"\bglpat-[A-Za-z0-9_-]{20,}\b", 0, None, 0.95),
            p("npm-token", r"\bnpm_[A-Za-z0-9]{36,}\b", 0, None, 0.9),
            p("pypi-token", r"\bpypi-[A-Za-z0-9_-]{50,}\b", 0, None, 0.95),
            p("huggingface-token", r"\bhf_[A-Za-z0-9]{30,}\b", 0, None, 0.9),
            p("sendgrid-key", r"\bSG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}\b", 0, None, 0.95),
            p("slack-webhook", r"\bhttps://hooks\.slack\.com/services/T[A-Z0-9]{8,}/B[A-Z0-9]{8,}/[A-Za-z0-9]{20,}\b", 0, None, 0.95),
            // Case-sensitive: a real token is lowercase hex.
            p("databricks-token", r"\bdapi[0-9a-f]{32}\b", 0, None, 0.9),
            // A2: header credentials, reported only. The value is the credential, not
            // the scheme word; Basic pairs are decoded in A3.
            weak("header:authorization", r"(?i)\bauthorization\s*[:=]\s*(?:bearer|basic|token|digest)?\s*([A-Za-z0-9._~+/=-]{8,})", 1),
            weak("header:authorization", r"(?i)\bbearer\s+([A-Za-z0-9._~+/=-]{8,})", 1),
        ];
        // Group 1 is the opening quote (if any), group 2 the value. Matched against a
        // lowercased copy of the data: `(?i)` costs 0.17 ms per 100 KB because it loses
        // the literal prefilter, while lowercasing costs ~0.01 ms and the same pattern
        // case-sensitively costs 0.011 ms. ASCII folding only; see `scan`.
        let keyword = Regex::new(
            r#"(?:key|token|secret|passw(?:or)?d|pwd|auth|credential)[a-z0-9_]*["']?(?:\\.|\s)*[:=](?:\\.|\s)*(\\?["']?)([A-Za-z0-9_+/=.\-]{1,})"#,
        )
        .expect("keyword pattern compiles");
        let literal = Regex::new(r#"(?:\\?")([A-Za-z0-9_+/=.\-]{2,})(?:\\?")|(?:\\?')([A-Za-z0-9_+/=.\-]{2,})(?:\\?')"#)
            .expect("literal pattern compiles");
        let basic = Regex::new(r"\bauthorization\s*[:=]\s*basic\s+([a-z0-9+/=]{8,})").expect("basic auth pattern compiles");
        // Command-line flag values.
        let flag = Regex::new(r#"--(password|token)(?:=|\s+)["']?([^\s"']{6,})"#).expect("flag pattern compiles");
        // Lowercased literals: an aho-corasick pass, used only to bound the AWS window.
        let aws_marker = Regex::new(r"akia|aws_secret_access_key").expect("aws marker pattern compiles");
        PatternSet { patterns, keyword, literal, basic, flag, aws_marker }
    }

    /// All pattern and entropy matches in `data`.
    pub fn scan(&self, data: &[u8]) -> Vec<PatternHit> {
        let mut hits = Vec::new();
        for pat in &self.patterns {
            for caps in pat.re.captures_iter(data) {
                let Some(m) = caps.get(pat.group) else { continue };
                if let Some(min) = pat.min_entropy {
                    let entropy = shannon_entropy(m.as_bytes());
                    // Real random tails can have no digit; those need entropy ≥ 4.3,
                    // which kebab-case prose (~3.7) cannot reach but random keys (~4.9) can.
                    let has_digit = m.as_bytes().iter().any(u8::is_ascii_digit);
                    if entropy < min || (!has_digit && entropy < 4.3) {
                        continue;
                    }
                }
                if pat.id == "connection-string-password" && is_placeholder_password(m.as_bytes()) {
                    continue;
                }
                // A weak hit still skips structure and references: they are never secrets.
                if pat.report_only
                    && (looks_like_placeholder(m.as_bytes()) || is_reference(m.as_bytes()) || is_hash_like(m.as_bytes()))
                {
                    continue;
                }
                // A quoted phrase is a secret only in assignment style (`password = "..."`,
                // `"password": "..."`), never in prose or code (`let password = "..."`).
                if pat.report_only
                    && pat.id.starts_with("keyword:")
                    && let Some(whole) = caps.get(0)
                    && !is_config_assignment(data, whole.start(), whole.end())
                {
                    continue;
                }
                hits.push(PatternHit { id: pat.id, start: m.start(), end: m.end(), confidence: pat.confidence, report_only: pat.report_only });
            }
        }
        // The keyword regex runs on a lowercased copy: offsets are identical (ASCII
        // lowercasing is one byte to one), so every check below uses the original data.
        // `(?i)` would fold Unicode too (a Kelvin sign matches `k`); ASCII folding does not.
        let lower = data.to_ascii_lowercase();
        for caps in self.keyword.captures_iter(&lower) {
            let (Some(whole), Some(quote), Some(m)) = (caps.get(0), caps.get(1), caps.get(2)) else { continue };
            let q = quote.as_bytes();
            if !q.is_empty() {
                // A quoted value must close with the same quote: `"abc..."`, not `"abc" + x`.
                // An escaped quote (`\"`) closes with the two-byte sequence.
                let closing_ok = if q.first() == Some(&b'\\') {
                    q.len() == 2 && data.get(m.end()) == Some(&b'\\') && data.get(m.end() + 1) == Some(&q[1])
                } else {
                    data.get(m.end()) == q.first()
                };
                if !closing_ok {
                    // Not a plain value: maybe a quoted phrase with spaces.
                    quoted_phrase(data, &lower, whole.start(), m.start(), q, &mut hits);
                    continue;
                }
            } else if !is_config_assignment(data, whole.start(), m.end()) {
                // Unquoted values are secrets only in config style (`KEY=value`, `key: value`),
                // never in code such as `let poly_key = derive_poly1305_key(...)`.
                continue;
            }
            let value = &data[m.start()..m.end()];
            let entropy = shannon_entropy(value);
            // Random secrets of this length contain a digit with near certainty;
            // identifiers and header names such as `Authorization-Header-Name` do not.
            if value.len() >= 16
                && entropy >= entropy_floor(value)
                && value.iter().any(u8::is_ascii_digit)
                && !looks_like_placeholder(value)
                && !is_reference(value)
                && !is_hash_like(value)
            {
                hits.push(PatternHit {
                    id: "high-entropy-near-keyword",
                    start: m.start(),
                    end: m.end(),
                    confidence: (0.5 + (entropy as f32 - 3.5) * 0.15).clamp(0.5, 0.8),
                    report_only: false,
                });
            } else if value.len() >= 8
                && !looks_like_placeholder(value)
                && !is_reference(value)
                && !is_hash_like(value)
                // A quoted value still needs its assignment context: `let mut tokens =
                // "tuple.0.0"` is code, `token = "..."` in JSON, YAML, TOML or .env is not.
                && (q.is_empty() || is_config_assignment(data, whole.start(), m.end()))
                && let Some(id) = weak_keyword_id(&lower[name_start(&lower, whole.start())..m.start()])
            {
                // A2: a keyword assignment too short or too plain for the entropy
                // rule. Reported and counted; never replaced or blocked.
                hits.push(PatternHit { id, start: m.start(), end: m.end(), confidence: 0.35, report_only: true });
            }
        }
        self.weak_shapes(data, &lower, &mut hits);
        self.joined_literals(data, &mut hits);
        self.aws_secret_proximity(data, &lower, &mut hits);
        dedupe(hits)
    }

    /// The A2/A3 shapes that read the lowercased copy: a decoded `Basic` pair, a quoted
    /// phrase after a password-like key, and flag values. All report-only, and every
    /// range indexes the original bytes, so a caller can still redact them.
    fn weak_shapes(&self, data: &[u8], lower: &[u8], hits: &mut Vec<PatternHit>) {
        use base64::Engine as _;
        let skip = |value: &[u8]| looks_like_placeholder(value) || is_reference(value) || is_hash_like(value);

        for caps in self.basic.captures_iter(lower) {
            let Some(m) = caps.get(1) else { continue };
            // The encoded value is case-sensitive: decode the original bytes.
            let encoded = &data[m.start()..m.end()];
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(encoded));
            let Ok(decoded) = decoded else { continue };
            let Some(colon) = decoded.iter().position(|&b| b == b':') else { continue };
            let password = &decoded[colon + 1..];
            if password.len() >= 6 && !is_placeholder_password(password) && !looks_like_placeholder(password) {
                hits.push(PatternHit { id: "header:basic-auth", start: m.start(), end: m.end(), confidence: 0.5, report_only: true });
            }
        }

        for caps in self.flag.captures_iter(lower) {
            let (Some(name), Some(value)) = (caps.get(1), caps.get(2)) else { continue };
            if skip(&data[value.start()..value.end()]) {
                continue;
            }
            let id = if name.as_bytes() == b"password" { "flag:password" } else { "flag:token" };
            hits.push(PatternHit { id, start: value.start(), end: value.end(), confidence: 0.35, report_only: true });
        }
    }

    /// A 40-character base64-like value is an AWS secret access key only near an `AKIA`
    /// key id or an `aws_secret_access_key` name - never on its own. The context window
    /// is 3 lines or 512 bytes on either side, whichever is farther (capped at 4 KiB).
    fn aws_secret_proximity(&self, data: &[u8], lower: &[u8], hits: &mut Vec<PatternHit>) {
        // Markers first: they are rare, and an aho-corasick pass over the literals is
        // far cheaper than walking every byte of the payload for a 40-char run.
        for m in self.aws_marker.find_iter(lower) {
            let start = context_start(data, m.start());
            let end = context_end(data, m.end());
            let mut i = start;
            while i < end {
                if !is_base64_byte(data[i]) {
                    i += 1;
                    continue;
                }
                let run_start = i;
                while i < end && is_base64_byte(data[i]) {
                    i += 1;
                }
                // Only a whole run of exactly 40: not a slice of a longer blob.
                if i - run_start != 40
                    || (run_start > 0 && is_base64_byte(data[run_start - 1]))
                    || (i < data.len() && is_base64_byte(data[i]))
                {
                    continue;
                }
                let value = &data[run_start..i];
                // A real AWS secret mixes case and carries a digit or base64 symbol; a
                // pure hex run is a git object id, which A2 excludes.
                if value.iter().any(u8::is_ascii_uppercase)
                    && value.iter().any(u8::is_ascii_lowercase)
                    && (value.iter().any(u8::is_ascii_digit) || value.iter().any(|b| matches!(b, b'+' | b'/')))
                    && !value.iter().all(u8::is_ascii_hexdigit)
                {
                    hits.push(PatternHit { id: "aws-secret-access-key", start: run_start, end: i, confidence: 0.8, report_only: true });
                }
            }
        }
    }

    /// Provider keys split over adjacent string literals (`"pk_live_ab" + "cdef"`): the
    /// pieces are joined and the formats run on the result. Only matches crossing a join
    /// count; the hit covers the literals' contents, leaving the quotes in place.
    fn joined_literals(&self, data: &[u8], hits: &mut Vec<PatternHit>) {
        // Streamed, not collected: a payload with no join gap (most code) never builds a
        // chain, so the chain buffer stays empty and unallocated.
        let mut prev: Option<(usize, usize)> = None;
        let mut chain: Vec<(usize, usize)> = Vec::new();
        for p in self.literal.captures_iter(data).filter_map(|c| c.get(1).or_else(|| c.get(2)).map(|m| (m.start(), m.end()))) {
            match prev {
                // Extend the chain while the gap is only spaces, a `+`, a diff marker and
                // one line break, and the quote characters themselves.
                Some(q) if is_join_gap(&data[q.1 + 1..p.0 - 1]) => {
                    if chain.is_empty() {
                        chain.push(q);
                    }
                    chain.push(p);
                }
                _ => {
                    if chain.len() > 1 {
                        self.join_chain(data, &chain, hits);
                    }
                    chain.clear();
                }
            }
            prev = Some(p);
        }
        if chain.len() > 1 {
            self.join_chain(data, &chain, hits);
        }
    }

    /// Run the provider formats over one chain of adjacent literals.
    fn join_chain(&self, data: &[u8], chain: &[(usize, usize)], hits: &mut Vec<PatternHit>) {
        let joined: Vec<u8> = chain.iter().flat_map(|&(s, e)| data[s..e].iter().copied()).collect();
        let first_len = chain[0].1 - chain[0].0;
        let last = chain[chain.len() - 1].1;
        for pat in self.patterns.iter().filter(|p| p.id != "private-key-block" && p.id != "connection-string-password") {
            for m in pat.re.find_iter(&joined) {
                if m.start() < first_len && m.end() > first_len || (m.start() >= first_len && chain.len() > 2) {
                    hits.push(PatternHit { id: pat.id, start: chain[0].0, end: last, confidence: pat.confidence, report_only: pat.report_only });
                }
            }
        }
    }
}

/// How far an AWS context window reaches from a marker, at most.
const AWS_CONTEXT_CAP: usize = 4096;

/// Start of the AWS context before `at`: 3 lines or 512 bytes, whichever is farther.
fn context_start(data: &[u8], at: usize) -> usize {
    let floor = at.saturating_sub(AWS_CONTEXT_CAP);
    let (mut i, mut lines, mut bytes) = (at, 0usize, 0usize);
    while i > floor && !(lines >= 3 && bytes >= 512) {
        i -= 1;
        bytes += 1;
        lines += usize::from(data[i] == b'\n');
    }
    i
}

/// End of the AWS context after `at`: 3 lines or 512 bytes, whichever is farther.
fn context_end(data: &[u8], at: usize) -> usize {
    let ceiling = (at + AWS_CONTEXT_CAP).min(data.len());
    let (mut i, mut lines, mut bytes) = (at, 0usize, 0usize);
    while i < ceiling && !(lines >= 3 && bytes >= 512) {
        lines += usize::from(data[i] == b'\n');
        i += 1;
        bytes += 1;
    }
    i
}

/// True for the text between two string literals that are one value: spaces, `+`,
/// a diff marker, at most one line break.
fn is_join_gap(gap: &[u8]) -> bool {
    // Unescaping never grows a gap, so a cleaned gap of at most 24 bytes is a raw gap of
    // at most 48; and a chain needs a `+`, which unescaping neither adds nor removes.
    if gap.len() > 48 || !gap.contains(&b'+') {
        return false;
    }
    // Escaped gaps (`\" +\n  \"` inside JSON-encoded output) unescape first;
    // a trailing lone backslash belongs to the next literal's opening quote.
    let (mut len, mut newlines, mut bad) = (0usize, 0usize, 0usize);
    let mut plus = false;
    let mut last = None;
    let mut emit = |b: u8| {
        len += 1;
        newlines += usize::from(b == b'\n');
        bad += usize::from(!matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b'+' | b'-' | b'"'));
        plus |= b == b'+';
        last = Some(b);
    };
    let mut i = 0;
    while i < gap.len() {
        if gap[i] == b'\\' && i + 1 < gap.len() {
            match gap[i + 1] {
                b'n' => emit(b'\n'),
                b't' => emit(b'\t'),
                b'"' => emit(b'"'),
                other => {
                    emit(b'\\');
                    emit(other);
                }
            }
            i += 2;
        } else {
            emit(gap[i]);
            i += 1;
        }
    }
    if last == Some(b'\\') {
        len -= 1;
        bad -= 1;
    }
    len <= 24 && newlines <= 1 && bad == 0 && plus
}

/// Drop a hit that lies inside another with higher confidence (or an earlier equal
/// one), so one secret matched by two patterns, such as an Anthropic key that also
/// fits the loose OpenAI format, is reported once.
fn dedupe(hits: Vec<PatternHit>) -> Vec<PatternHit> {
    // A hit is dropped exactly when one earlier in this order contains it: the kept
    // set never contains another, so its starts and ends both increase and a
    // containment query is one predecessor lookup.
    let mut order: Vec<usize> = (0..hits.len()).collect();
    order.sort_by(|&i, &j| {
        hits[j]
            .confidence
            .partial_cmp(&hits[i].confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then((hits[j].end - hits[j].start).cmp(&(hits[i].end - hits[i].start)))
            .then(i.cmp(&j))
    });
    let mut kept: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
    let mut keep = vec![false; hits.len()];
    for i in order {
        let h = &hits[i];
        if kept.range(..=h.start).next_back().is_some_and(|(_, &end)| h.end <= end) {
            continue;
        }
        let inside: Vec<usize> = kept.range(h.start..).take_while(|(_, end)| **end <= h.end).map(|(&s, _)| s).collect();
        for s in inside {
            kept.remove(&s);
        }
        kept.insert(h.start, h.end);
        keep[i] = true;
    }
    hits.into_iter().zip(keep).filter_map(|(h, k)| k.then_some(h)).collect()
}

/// Whether the unquoted value ending at `value_end` is the right-hand side of a
/// config-style assignment: the name starts the line (after `export` or a YAML `- `),
/// and the value runs to the end of the line, optionally followed by a comment.
fn is_config_assignment(data: &[u8], keyword_start: usize, value_end: usize) -> bool {
    // Walk back over the rest of the name: `DATABASE_`, `db.`, `api-`.
    // An escaped newline's `n` is alphanumeric but is not part of the name.
    let mut name_start = keyword_start;
    while name_start > 0 && (data[name_start - 1].is_ascii_alphanumeric() || matches!(data[name_start - 1], b'_' | b'.' | b'-')) {
        if data[name_start - 1] == b'n' && name_start >= 2 && data[name_start - 2] == b'\\' {
            break;
        }
        name_start -= 1;
    }
    // The line starts after the last newline — a real one or an escaped `\n` two-char
    // sequence, which is how newlines appear inside JSON-encoded tool output.
    let line_start = (0..name_start)
        .rev()
        .find_map(|i| {
            if data[i] == b'\n' || (data[i] == b'n' && i > 0 && data[i - 1] == b'\\') {
                Some(i + 1)
            } else {
                None
            }
        })
        .unwrap_or(0);
    let prefix = String::from_utf8_lossy(&data[line_start..name_start]);
    let prefix = prefix.trim();
    // Gutter (diff markers, line numbers, JSON punctuation and escapes) is accepted; a
    // word in front, as in `let key = ...`, is code and refused.
    let gutter = !prefix.is_empty() && prefix.chars().all(|c| matches!(c, '0'..='9' | ':' | '|' | '>' | '<' | '+' | '-' | '\t' | ' ' | '\\' | '"' | '\'' | '{' | '[' | ','));
    let prefix_ok = prefix.is_empty() || prefix == "export" || prefix == "set" || prefix == "ENV" || gutter;
    let mut rest_end = data.len();
    let mut i = value_end;
    while i < data.len() {
        if data[i] == b'\n' || (data[i] == b'\\' && data.get(i + 1) == Some(&b'n')) {
            rest_end = i;
            break;
        }
        i += 1;
    }
    let rest_of_line = &data[value_end..rest_end];
    let rest = String::from_utf8_lossy(rest_of_line);
    let rest = rest.trim();
    // In JSON-encoded text the value is followed by its closing quote (`\"` or `"`).
    let suffix_ok = rest.is_empty() || rest.starts_with('#') || rest.starts_with('"') || rest.starts_with("\\\"");
    prefix_ok && suffix_ok
}

/// A byte of a base64 run (padding `=` ends a run and is not part of the value).
fn is_base64_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/')
}

/// Values that are structure, not secrets: a git object id (40 or 64 hex), a UUID, or a
/// lockfile integrity digest (`sha512-...`). They only reach this check next to a
/// keyword, which is exactly where a lockfile digest would otherwise look like one.
fn is_hash_like(value: &[u8]) -> bool {
    if matches!(value.len(), 40 | 64) && value.iter().all(u8::is_ascii_hexdigit) {
        return true;
    }
    let uuid = value.len() == 36
        && value.iter().enumerate().all(|(i, &b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() });
    if uuid {
        return true;
    }
    let head: Vec<u8> = value.iter().take(7).map(u8::to_ascii_lowercase).collect();
    head.starts_with(b"sha512-") || head.starts_with(b"sha256-") || head.starts_with(b"sha1-")
}

/// A reference to a value that lives elsewhere (`process.env.X`, `os.getenv(...)`),
/// never the value itself.
fn is_reference(value: &[u8]) -> bool {
    const PREFIXES: [&[u8]; 5] = [b"process.env", b"os.getenv", b"os.environ", b"env.", b"ENV."];
    PREFIXES.iter().any(|p| value.starts_with(p))
}

/// A quoted phrase after a keyword (`password = "correct horse battery"`), which the
/// keyword value class stops at the first space. Report-only.
fn quoted_phrase(data: &[u8], lower: &[u8], name_at: usize, value_at: usize, quote: &[u8], hits: &mut Vec<PatternHit>) {
    let [q] = quote else { return };
    let rest = &data[value_at..];
    // Up to 64 bytes, ending at the matching quote on the same line.
    let Some(len) = rest.iter().take(64).position(|&b| b == *q || b == b'\n') else { return };
    let value = &rest[..len];
    if len < 8 || looks_like_placeholder(value) || is_reference(value) || is_hash_like(value) {
        return;
    }
    let end = value_at + len;
    // The assignment context is checked with the closing quote still ahead.
    if !is_config_assignment(data, name_at, end) {
        return;
    }
    if let Some(id) = weak_keyword_id(&lower[name_start(lower, name_at)..value_at]) {
        hits.push(PatternHit { id, start: value_at, end, confidence: 0.35, report_only: true });
    }
}

/// The start of the assignment name that ends at `at`: `API_KEY` in `export API_KEY=`,
/// not just the `key` the keyword regex matched.
fn name_start(data: &[u8], at: usize) -> usize {
    let mut start = at;
    while start > 0 && (data[start - 1].is_ascii_alphanumeric() || matches!(data[start - 1], b'_' | b'.' | b'-')) {
        start -= 1;
    }
    start
}

/// The rule id for a weak keyword hit, from the assignment's name: only the names the
/// plan lists report, so `KEY=value` stays quiet.
fn weak_keyword_id(name: &[u8]) -> Option<&'static str> {
    let name = std::str::from_utf8(name).ok()?;
    let name = name.split([':', '=']).next().unwrap_or(name);
    if name.contains("password") {
        Some("keyword:password")
    } else if name.contains("passwd") {
        Some("keyword:passwd")
    } else if name.contains("secret") {
        Some("keyword:secret")
    } else if name.contains("token") {
        Some("keyword:token")
    } else if name.contains("api_key") || name.contains("apikey") {
        Some("keyword:api_key")
    } else {
        None
    }
}

/// Shannon entropy in bits per byte.
pub fn shannon_entropy(data: &[u8]) -> f64 {
    if data.is_empty() {
        return 0.0;
    }
    let mut counts = [0u32; 256];
    for &b in data {
        counts[b as usize] += 1;
    }
    let n = data.len() as f64;
    counts.iter().filter(|&&c| c > 0).map(|&c| {
        let p = f64::from(c) / n;
        -p * p.log2()
    }).sum()
}

/// Hex strings carry at most 4 bits per character, so they get a lower floor.
fn entropy_floor(value: &[u8]) -> f64 {
    if value.iter().all(u8::is_ascii_hexdigit) { 3.0 } else { 3.5 }
}

/// Passwords in documentation URLs such as `postgres://user:password@localhost`.
fn is_placeholder_password(value: &[u8]) -> bool {
    const COMMON: [&str; 14] = [
        "password", "passwd", "pass", "secret", "changeme", "example", "test", "testing", "admin", "root",
        "postgres", "mysql", "guest", "123456",
    ];
    let lower = String::from_utf8_lossy(value).to_ascii_lowercase();
    COMMON.contains(&lower.as_str())
        || matches!(value.first(), Some(b'$' | b'{' | b'<' | b'%' | b'*' | b'['))
        || looks_like_placeholder(value)
}

/// Values that are obviously not real secrets: documentation placeholders,
/// templating syntax, and repeated characters.
pub fn looks_like_placeholder(value: &[u8]) -> bool {
    let lower = String::from_utf8_lossy(value).to_ascii_lowercase();
    // Runs of a single character ("xxxx", "0000") are placeholders; a real value that
    // merely contains four x's is not, so that is left to the distinct-character check.
    const MARKERS: [&str; 9] =
        ["example", "placeholder", "changeme", "your_", "your-", "<", "${", "{{", "redacted"];
    if MARKERS.iter().any(|m| lower.contains(m)) {
        return true;
    }
    // Three or fewer distinct characters: "aaaaaaaa", "0000...", "abababab".
    let mut seen = [false; 256];
    let mut distinct = 0;
    for &b in value {
        if !seen[b as usize] {
            seen[b as usize] = true;
            distinct += 1;
        }
    }
    distinct <= 3
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(text: &str) -> Vec<&'static str> {
        let mut v: Vec<_> = PatternSet::new().scan(text.as_bytes()).into_iter().map(|h| h.id).collect();
        v.sort();
        v.dedup();
        v
    }

    #[test]
    fn provider_key_formats() {
        // Fake values built to match each format.
        assert_eq!(ids("id = AKIAIOSFODNN7EXAMPL3"), vec!["aws-access-key-id"]);
        assert_eq!(ids("t=ghp_aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6"), vec!["github-token"]);
        assert_eq!(ids("SLACK=xoxb-123456789012-abcdefghijkl"), vec!["slack-token"]);
        assert_eq!(ids(&format!("sk_{}_{}", "live", "4eC39HqLyjWDarjtT1zdp7dc")), vec!["stripe-key"]);
        assert_eq!(ids("k: sk-ant-api03-Zx81KqL0aV3mN7pRt92BcDeF"), vec!["anthropic-key"]);
        assert_eq!(ids("AIzaSyA-1b2C3d4E5f6G7h8I9j0KlMnOpQrStUv"), vec!["google-api-key"]);
    }

    #[test]
    fn a_key_split_over_adjacent_literals_is_found() {
        let key = format!("pk_{}_{}", "live", "AbCd1234EfGh5678IjKl9012");
        let (a, b) = key.split_at(key.len() / 2);
        let plain = format!("const K =\n  \"{a}\" +\n  \"{b}\";\n");
        let diff = format!("+export const K =\n+  \"{a}\" +\n+  \"{b}\";\n");
        for text in [plain, diff] {
            let hits = PatternSet::new().scan(text.as_bytes());
            assert_eq!(hits.len(), 1, "{text}");
            let covered = &text[hits[0].start..hits[0].end];
            assert!(covered.starts_with(a) && covered.ends_with(b), "{covered:?}");
        }
        // Ordinary concatenation of short literals is not a secret.
        assert!(PatternSet::new().scan(b"let s = \"hello\" + \" world\";").is_empty());
        assert!(PatternSet::new().scan(b"const A = \"abcd1234\" + \"efgh5678\";").is_empty());
    }

    #[test]
    fn private_key_match_covers_the_whole_block() {
        let body = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC7VJTUt9Us8cKj\nMzEfYyjiWA4R4/M2bS1GB4t7NXp98C3SC6dVMvDuictGeurT8jNbvJZHtCSuYEvu\n";
        let text = format!("before\n-----BEGIN PRIVATE KEY-----\n{body}-----END PRIVATE KEY-----\nafter");
        let hits = PatternSet::new().scan(text.as_bytes());
        let h = hits.iter().find(|h| h.id == "private-key-block").expect("block detected");
        let matched = &text[h.start..h.end];
        assert!(matched.starts_with("-----BEGIN") && matched.ends_with("-----END PRIVATE KEY-----"), "{matched:?}");
        assert!(matched.contains("MIIEvQIBADAN"), "the key body must be inside the match");
        // A block cut off before its END line still covers what was printed.
        let cut = format!("-----BEGIN RSA PRIVATE KEY-----\n{body}");
        let hits = PatternSet::new().scan(cut.as_bytes());
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].end, cut.len());
    }

    #[test]
    fn mentioning_the_private_key_header_is_not_a_secret() {
        for text in [
            r#"let marker = "-----BEGIN PRIVATE KEY-----";"#,
            "/// decodes PEM blocks with or without \"-----BEGIN PRIVATE KEY-----\"\nfn decode() {}",
            "-----BEGIN PRIVATE KEY-----",
        ] {
            assert!(ids(text).is_empty(), "{text:?} -> {:?}", ids(text));
        }
    }

    #[test]
    fn documentation_urls_with_placeholder_passwords_are_ignored() {
        assert!(ids("abc://username:password@example.com:123/path").is_empty());
        assert!(ids("postgres://app:${DB_PASS}@db/prod").is_empty());
        assert!(ids("postgres://app:xxxx@db/prod").is_empty());
        assert_eq!(ids("postgres://app:hunter2hunter2@db/prod"), vec!["connection-string-password"]);
        // A random password may contain four x's in mixed case; that does not make it a placeholder.
        assert_eq!(ids("mysql://root:XHGEVj_XxXx8Ax.LSl23@10.0.0.5:3306/shop"), vec!["connection-string-password"]);
    }

    #[test]
    fn jwt_and_connection_string_password() {
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dBjftJeZ4CVPmB92K27uhbUJU1p1rwW1gFWFOEjXk";
        assert_eq!(ids(jwt), vec!["jwt"]);
        let text = "DATABASE_URL=postgres://app:hunter2hunter2@db.internal:5432/prod";
        let hits = PatternSet::new().scan(text.as_bytes());
        let h = hits.iter().find(|h| h.id == "connection-string-password").unwrap();
        assert_eq!(&text[h.start..h.end], "hunter2hunter2", "only the password is the secret");
    }

    #[test]
    fn openai_style_keys_need_entropy() {
        assert_eq!(ids("sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP"), vec!["openai-key"]);
        assert!(ids("sk-this-is-a-long-kebab-case-identifier-not-a-key-at-all").is_empty());
        // A digit-less random tail must still match (corpus-found miss).
        assert_eq!(ids("sk-proj-MCRIolrGBOmgPafHinJlDZhvfJUB-bZrsKYvZbrcWU-wrZvP"), vec!["openai-key"]);
    }

    #[test]
    fn escaped_config_lines_and_split_literals_are_found() {
        // JSON-encoded tool output: newlines and quotes are backslash-escaped.
        let text = "{\"output\":\"service: billing\\nsigning_key_b64: QUl6YW5jb0JWeVk3WTFjdlJLbnU1VDJJMlE0NjR4czVoQ2U2RkFndlRjSTE=\\nexport const STRIPE_KEY =\\n  \\\"pk_live_4aa96d2b6c1e5f708\\\" +\\n  \\\"WZ0peuNkuqnbEaf9Kds1VEb4\\\";\\n\"}";
        let hits = PatternSet::new().scan(text.as_bytes());
        let blob = text.find("QUl6YW5jb0JWeVk3").unwrap();
        assert!(hits.iter().any(|h| h.start <= blob && blob < h.end), "signing blob not covered: {hits:?}");
        let first = text.find("pk_live_").unwrap();
        let second_end = text.find("WZ0peuNkuqnbEaf9Kds1VEb4").unwrap() + "WZ0peuNkuqnbEaf9Kds1VEb4".len();
        assert!(hits.iter().any(|h| h.start <= first && h.end >= second_end), "split pieces not covered together: {hits:?}");
    }

    #[test]
    fn entropy_near_keyword_catches_unknown_secrets() {
        let hits = ids(r#"api_secret = "q8Zx3Lm2Vb7NcT1yRk5Wd9Pf4Hs6Jg0A""#);
        assert_eq!(hits, vec!["high-entropy-near-keyword"]);
        assert_eq!(ids("auth_token: 9f86d081884c7d659a2feaa0c55ad015"), vec!["high-entropy-near-keyword"]);
    }

    #[test]
    fn config_lines_are_found_behind_a_diff_marker_or_a_line_number() {
        for text in [
            "+signing_key_b64: QUl6YVN5QjFjMkQzZTRGNWc2SDdpOEo5azBMMW0yTjNvNFA1cTZSN3M4VDl1",
            "-api_secret = \"q8Zx3Lm2Vb7NcT1yRk5Wd9Pf4Hs6Jg0A\"",
            "12:SESSION_SECRET=q8Zx3Lm2Vb7NcT1yRk5Wd9Pf4Hs6Jg0A",
            "  2\tOPENAI_API_TOKEN=Zx81KqL0aV3mN7pRt92BcDeF45gHiJkL",
            "> auth_token: 9f86d081884c7d659a2feaa0c55ad015",
        ] {
            assert_eq!(ids(text), vec!["high-entropy-near-keyword"], "{text:?}");
        }
    }

    #[test]
    fn code_behind_a_diff_marker_is_still_code() {
        for text in [
            "+    let poly_key = derive_poly1305_key(&self.key.k_2, Nonce(FixedLength::from(nonce.as_ref())));",
            "+const SECRET_KEY: &str = SOME_LONG_CONSTANT_NAME_HERE1;",
            "-    token = compute_the_total_token_count_value_1(x)",
        ] {
            assert!(ids(text).is_empty(), "{text:?} -> {:?}", ids(text));
        }
    }

    #[test]
    fn placeholders_and_plain_words_are_not_secrets() {
        for text in [
            r#"api_key = "your_api_key_goes_here_please""#,
            "password = ${DATABASE_PASSWORD_FROM_VAULT}",
            "secret_key=xxxxxxxxxxxxxxxxxxxxxxxx",
            "token = \"aaaaaaaaaaaaaaaaaaaaaaaa\"",
            "auth_header_name = \"Authorization-Header-Name\"",
            "let token_count = compute_the_total_token_count();",
        ] {
            assert!(ids(text).is_empty(), "false positive on {text:?}: {:?}", ids(text));
        }
    }

    #[test]
    fn more_provider_key_formats() {
        // Built at run time so test fixtures never sit in the source as key-shaped literals.
        let gitlab = ["glpat-", "aB3dE6gH9jK2mN5pQ8sT"].concat();
        let npm = ["npm_", "aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6"].concat();
        let pypi = ["pypi-", "AgEIcHlwaS5vcmc0AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-aB3dE6"].concat();
        let hf = ["hf_", "aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0"].concat();
        let sendgrid = ["SG.", "aB3dE6gH9jK2mN5pQ8sT1v.aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6"].concat();
        let slack = ["https://hooks.slack.com/", "services/T00000000/B00000000/aB3dE6gH9jK2mN5pQ8sT1vW4"].concat();
        let databricks = ["dapi", "0123456789abcdef0123456789abcdef"].concat();
        assert_eq!(ids(&gitlab), vec!["gitlab-token"]);
        assert_eq!(ids(&npm), vec!["npm-token"]);
        assert_eq!(ids(&pypi), vec!["pypi-token"]);
        assert_eq!(ids(&hf), vec!["huggingface-token"]);
        assert_eq!(ids(&sendgrid), vec!["sendgrid-key"]);
        assert_eq!(ids(&slack), vec!["slack-webhook"]);
        assert_eq!(ids(&databricks), vec!["databricks-token"]);
    }

    #[test]
    fn near_miss_provider_formats_are_not_keys() {
        for text in [
            "glpat-short",
            "npm_short",
            "pypi-tooshort",
            "hf_aB3dE6gH9jK2mN5pQ8sT",
            "SG.aB3dE6gH9jK2mN5pQ8sT1v.short",
            "hooks.slack.com/services/T00000000/B00000000/aB3dE6gH9jK2mN5pQ8sT1vW4",
        ] {
            assert!(ids(text).is_empty(), "{text} -> {:?}", ids(text));
        }
        // Built at run time so the near-miss fixture is not a key-shaped source literal.
        let upper = ["dapi", "0123456789ABCDEF0123456789ABCDEF"].concat();
        assert!(ids(&upper).is_empty(), "{upper} -> {:?}", ids(&upper));
    }

    #[test]
    fn entropy_values() {
        assert_eq!(shannon_entropy(b""), 0.0);
        assert_eq!(shannon_entropy(b"aaaa"), 0.0);
        assert!((shannon_entropy(b"abcd") - 2.0).abs() < 1e-9);
    }
}
