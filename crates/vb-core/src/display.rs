//! Display-only restoration: reversible values restored on the user's screen.
//!
//! A display path that is separate from the agent's context (Claude Code's MessageDisplay
//! hook) may show originals for reversible values when the project policy allows it. The
//! stored message and what the model sees are untouched. Secrets and redactions are never
//! restored here.

use std::path::Path;

use vb_ipc::{DisplayData, Outcome, code};

use crate::core::Core;

impl Core {
    pub(crate) fn display(&self, project: &str, session: &str, text: &str) -> Result<DisplayData, Outcome> {
        if project.is_empty() || session.is_empty() || session.len() > 128 {
            return Err(Outcome::err(code::BAD_REQUEST, "project and session must be set (session at most 128 bytes)"));
        }
        let unchanged = || DisplayData { text: text.to_string(), restored: 0 };
        if !display_policy_allows(project) {
            return Ok(unchanged());
        }
        let aliases = self
            .vault
            .reversible_aliases(session, project)
            .map_err(|e| Outcome::err(code::INTERNAL, format!("could not read the session's reversible values: {e}")))?;
        let mut hits: Vec<(usize, usize, &str)> = Vec::new();
        for (alias, value) in &aliases {
            if alias.is_empty() {
                continue;
            }
            let explicit = alias.starts_with('<');
            let mut from = 0;
            while let Some(rel) = text[from..].find(alias.as_str()) {
                let start = from + rel;
                let end = start + alias.len();
                if explicit || bounded(text, start, end) {
                    hits.push((start, end, value.as_str()));
                }
                from = end;
            }
        }
        if hits.is_empty() {
            return Ok(unchanged());
        }
        // Left to right; the longest match wins when two start at the same place.
        hits.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        let mut restored = 0;
        for (start, end, value) in hits {
            if start < at {
                continue;
            }
            out.push_str(&text[at..start]);
            out.push_str(value);
            at = end;
            restored += 1;
        }
        out.push_str(&text[at..]);
        Ok(DisplayData { text: out, restored })
    }
}

/// A stand-in matches only at word boundaries, so a short numeric stand-in does not
/// rewrite part of a longer number.
fn bounded(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start].chars().next_back();
    let after = text[end..].chars().next();
    !before.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-' | '@'))
        && !after.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '@'))
}

/// True when the project's `.veilbridge.toml` opts in to display-only restoration: the
/// top-level `restore_in_responses` key is `"display_only"`. A missing or invalid file
/// means `never`.
fn display_policy_allows(project: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(Path::new(project).join(".veilbridge.toml")) else {
        return false;
    };
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            break;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() != "restore_in_responses" {
            continue;
        }
        let value = value.trim();
        return value == "\"display_only\"" || value == "'display_only'";
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_allows_only_an_explicit_top_level_display_only() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().to_str().unwrap();
        assert!(!display_policy_allows(p), "no file");
        for (text, want) in [
            ("restore_in_responses = \"display_only\"\n", true),
            ("restore_in_responses = 'display_only' # comment\n", true),
            ("restore_in_responses = \"never\"\n", false),
            ("restore_in_responses = \"display_only\"\n", true),
            ("[providers]\nrestore_in_responses = \"display_only\"\n", false),
            ("not toml at all\n", false),
        ] {
            std::fs::write(d.path().join(".veilbridge.toml"), text).unwrap();
            assert_eq!(display_policy_allows(p), want, "{text:?}");
        }
    }
}
