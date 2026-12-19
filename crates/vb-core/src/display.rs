//! Display-only restoration: reversible values restored on the user's screen.
//!
//! A display path that is separate from the agent's context (Claude Code's MessageDisplay
//! hook) may show originals for reversible values when the user's policy allows it. The
//! stored message and what the model sees are untouched. Secrets and redactions are never
//! restored here.
//!
//! The policy is the user's, not the project's: it is read from `display-policy.toml` in the
//! daemon home, a file the agent cannot write (and cannot read, once sealed). A project
//! folder is agent-writable, so nothing there can opt itself in.

use std::path::Path;

use vb_ipc::{DisplayData, Outcome, code};
use vb_vault::ValueClass;

use crate::core::Core;

/// The user-owned policy file in the daemon home. It must be private (0600).
pub const DISPLAY_POLICY_FILE: &str = "display-policy.toml";

impl Core {
    pub(crate) fn display(&self, project: &str, session: &str, text: &str) -> Result<DisplayData, Outcome> {
        if project.is_empty() || session.is_empty() || session.len() > 128 {
            return Err(Outcome::err(code::BAD_REQUEST, "project and session must be set (session at most 128 bytes)"));
        }
        let unchanged = || DisplayData { text: text.to_string(), restored: 0 };
        // The user + managed policy layers decide when they set `restore_in_responses`
        // explicitly; otherwise the legacy private display-policy file does. A policy
        // error means no restoration (fail closed).
        let Ok(loaded) = crate::policy::load_enforced_loaded(&self.home, Path::new(crate::policy::MANAGED_POLICY_DIR)) else {
            return Ok(unchanged());
        };
        if crate::policy::effective_restore(&self.home, Path::new(crate::policy::MANAGED_POLICY_DIR)).restore != crate::policy::Restore::DisplayOnly {
            return Ok(unchanged());
        }
        let aliases = self
            .vault
            .reversible_aliases(session, project)
            .map_err(|e| Outcome::err(code::INTERNAL, format!("could not read the session's reversible values: {e}")))?;
        let mut hits: Vec<(usize, usize, &str)> = Vec::new();
        for (alias, entity, value) in &aliases {
            if alias.is_empty() {
                continue;
            }
            // A policy class override (e.g. `*_EMAIL = "use_only"`) keeps a value off
            // the screen even if it was first tokenized as reversible.
            if loaded.policy.class_for(entity).is_some_and(|c| c != ValueClass::Reversible) {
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

/// True when the user's `display-policy.toml` in the daemon home opts in to display-only
/// restoration: the top-level `restore_in_responses` key is `"display_only"`. A missing,
/// invalid or not-private file means `never`.
pub(crate) fn display_policy_allows(home: &Path) -> bool {
    let file = home.join(DISPLAY_POLICY_FILE);
    // The file says what may be shown on screen, so only its owner may be able to change it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let Ok(meta) = std::fs::metadata(&file) else {
            return false;
        };
        if meta.permissions().mode() & 0o077 != 0 {
            return false;
        }
    }
    let Ok(text) = std::fs::read_to_string(&file) else {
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

    #[cfg(unix)]
    fn write_policy(dir: &Path, text: &str, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        let file = dir.join(DISPLAY_POLICY_FILE);
        std::fs::write(&file, text).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[cfg(not(unix))]
    fn write_policy(dir: &Path, text: &str, _mode: u32) {
        std::fs::write(dir.join(DISPLAY_POLICY_FILE), text).unwrap();
    }

    #[test]
    fn policy_allows_only_an_explicit_top_level_display_only_in_a_private_file() {
        let d = tempfile::tempdir().unwrap();
        assert!(!display_policy_allows(d.path()), "no file");
        for (text, want) in [
            ("restore_in_responses = \"display_only\"\n", true),
            ("restore_in_responses = 'display_only' # comment\n", true),
            ("restore_in_responses = \"never\"\n", false),
            ("restore_in_responses = \"display_only\"\n", true),
            ("[providers]\nrestore_in_responses = \"display_only\"\n", false),
            ("not toml at all\n", false),
        ] {
            write_policy(d.path(), text, 0o600);
            assert_eq!(display_policy_allows(d.path()), want, "{text:?}");
        }
        #[cfg(unix)]
        {
            // A file others can read or write is not the user's decision alone.
            for mode in [0o644, 0o620, 0o666] {
                write_policy(d.path(), "restore_in_responses = \"display_only\"\n", mode);
                assert!(!display_policy_allows(d.path()), "{mode:o}");
            }
        }
    }
}
