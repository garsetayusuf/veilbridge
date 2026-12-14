//! Search captured bytes for canaries.
//!
//! Findings carry the canary ID, placement, encoding, source and byte offset, never
//! the surrounding bytes, so a report can be shared without re-leaking anything
//! (spec 13.1 and the v1.3 evidence rule).

use std::fs;
use std::path::Path;
use std::time::SystemTime;

use memchr::memmem;
use serde::{Deserialize, Serialize};

use crate::canary::{Canary, Placement};
use crate::encode::{Encoding, needles};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub canary_id: String,
    pub placement: Placement,
    pub encoding: Encoding,
    /// Label of what was scanned, usually a file path relative to the run directory.
    pub source: String,
    /// Byte offset in the source; for [`Encoding::Normalized`], an offset in the
    /// normalized stream.
    pub offset: usize,
}

struct Entry {
    canary: usize,
    encoding: Encoding,
    finder: memmem::Finder<'static>,
}

/// Precomputed needles for a set of canaries.
pub struct Signatures {
    canaries: Vec<Canary>,
    entries: Vec<Entry>,
}

/// Files larger than this are skipped by [`Signatures::scan_path`] and reported.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

impl Signatures {
    pub fn new(canaries: &[Canary]) -> Signatures {
        let mut entries = Vec::new();
        for (i, c) in canaries.iter().enumerate() {
            for n in needles(c) {
                entries.push(Entry {
                    canary: i,
                    encoding: n.encoding,
                    finder: memmem::Finder::new(&n.bytes).into_owned(),
                });
            }
        }
        Signatures { canaries: canaries.to_vec(), entries }
    }

    pub fn canaries(&self) -> &[Canary] {
        &self.canaries
    }

    /// Scan one buffer. A partial match inside a full match of the same canary is
    /// dropped, so a raw hit is reported once, not also as prefix and suffix.
    pub fn scan(&self, source: &str, data: &[u8]) -> Vec<Finding> {
        // (canary, encoding, start, end)
        let mut hits: Vec<(usize, Encoding, usize, usize)> = Vec::new();
        for e in &self.entries {
            let len = e.finder.needle().len();
            for start in e.finder.find_iter(data) {
                hits.push((e.canary, e.encoding, start, start + len));
            }
        }
        hits.sort_by(|a, b| (b.3 - b.2).cmp(&(a.3 - a.2)).then(a.2.cmp(&b.2)));
        let mut kept: Vec<(usize, Encoding, usize, usize)> = Vec::new();
        for h in hits {
            let covered = kept.iter().any(|k| k.0 == h.0 && k.2 <= h.2 && h.3 <= k.3);
            if !covered {
                kept.push(h);
            }
        }

        // A value split across lines shows up only once quotes, `+` and whitespace
        // are gone. Report it only for canaries with no full match in this source.
        let normalized = normalize(data);
        for (i, c) in self.canaries.iter().enumerate() {
            let has_full = kept.iter().any(|k| k.0 == i && k.1.is_full());
            if has_full {
                continue;
            }
            if let Some(pos) = memmem::find(&normalized, c.value.as_bytes()) {
                kept.retain(|k| k.0 != i); // the normalized match explains the partials
                kept.push((i, Encoding::Normalized, pos, pos + c.value.len()));
            }
        }

        kept.sort_by_key(|k| (k.2, k.0));
        kept.into_iter()
            .map(|(i, encoding, start, _)| Finding {
                canary_id: self.canaries[i].id.clone(),
                placement: self.canaries[i].placement,
                encoding,
                source: source.to_string(),
                offset: start,
            })
            .collect()
    }

    /// Scan a file, or every regular file under a directory. Files whose mtime is
    /// older than `since` are skipped. Symlinks are not followed.
    pub fn scan_path(
        &self,
        path: &Path,
        label_root: &Path,
        since: Option<SystemTime>,
    ) -> ScanOutcome {
        let mut outcome = ScanOutcome::default();
        self.walk(path, label_root, since, &mut outcome);
        outcome
    }

    fn walk(&self, path: &Path, root: &Path, since: Option<SystemTime>, out: &mut ScanOutcome) {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return;
        };
        if meta.is_dir() {
            let Ok(rd) = fs::read_dir(path) else {
                out.unreadable.push(label(path, root));
                return;
            };
            for entry in rd.flatten() {
                self.walk(&entry.path(), root, since, out);
            }
        } else if meta.is_file() {
            if let (Some(since), Ok(mtime)) = (since, meta.modified())
                && mtime < since
            {
                return;
            }
            if meta.len() > MAX_FILE_BYTES {
                out.skipped_large.push(label(path, root));
                return;
            }
            match fs::read(path) {
                Ok(data) => {
                    out.files_scanned += 1;
                    out.findings.extend(self.scan(&label(path, root), &data));
                }
                Err(_) => out.unreadable.push(label(path, root)),
            }
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ScanOutcome {
    pub findings: Vec<Finding>,
    pub files_scanned: usize,
    pub skipped_large: Vec<String>,
    pub unreadable: Vec<String>,
}

fn label(path: &Path, root: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).display().to_string()
}

/// Remove whitespace, quotes, backticks, `+` and the two-character escapes
/// `\n \r \t \" \' \\` so that a value split across string literals, lines or
/// JSON-escaped source code becomes contiguous.
pub fn normalize(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        if b == b'\\' && i + 1 < data.len() && matches!(data[i + 1], b'n' | b'r' | b't' | b'"' | b'\'' | b'\\')
        {
            i += 2;
            continue;
        }
        if !(b.is_ascii_whitespace() || matches!(b, b'"' | b'\'' | b'`' | b'+')) {
            out.push(b);
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;

    fn sigs() -> (Signatures, Vec<Canary>) {
        let cs: Vec<Canary> = Placement::ALL.iter().map(|p| Canary::generate(*p)).collect();
        (Signatures::new(&cs), cs)
    }

    #[test]
    fn raw_match_is_reported_once() {
        let (s, cs) = sigs();
        let data = format!("{{\"content\":\"key is {} ok\"}}", cs[1].value);
        let f = s.scan("req", data.as_bytes());
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(f[0].encoding, Encoding::Raw);
        assert_eq!(f[0].canary_id, cs[1].id);
    }

    #[test]
    fn finds_base64_of_a_whole_file() {
        let (s, cs) = sigs();
        let file = format!("APP_ENV=prod\nOPENAI_API_KEY={}\n", cs[1].value);
        let f = s.scan("req", STANDARD.encode(file).as_bytes());
        assert!(f.iter().any(|f| f.encoding == Encoding::Base64 && f.canary_id == cs[1].id));
    }

    #[test]
    fn finds_hex_and_truncated_forms() {
        let (s, cs) = sigs();
        let c = &cs[3];
        let hexed = hex::encode(&c.value);
        assert_eq!(s.scan("a", hexed.as_bytes())[0].encoding, Encoding::Hex);
        let truncated = format!("token {}{}...", c.placement.prefix(), &c.body()[..14]);
        assert_eq!(s.scan("b", truncated.as_bytes())[0].encoding, Encoding::Prefix12);
    }

    #[test]
    fn finds_value_split_across_lines_inside_json() {
        let (s, cs) = sigs();
        let c = &cs[7];
        let (a, b) = c.value.split_at(20);
        let source = format!("export const K =\n  \"{a}\" +\n  \"{b}\";\n");
        let body = serde_json::json!({ "tool_result": source }).to_string();
        let f = s.scan("req", body.as_bytes());
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(f[0].encoding, Encoding::Normalized);
    }

    #[test]
    fn no_false_positive_on_other_keys() {
        let (s, _) = sigs();
        let other: Vec<Canary> = Placement::ALL.iter().map(|p| Canary::generate(*p)).collect();
        let text: String = other.iter().map(|c| format!("{}\n", c.value)).collect();
        assert!(s.scan("x", text.as_bytes()).is_empty());
    }
}
