//! The agent ids in one place: the canonical names, the aliases users type, and the
//! extra ids a few commands accept.
//!
//! Every command that takes an agent resolves it here, so `claude` means the same
//! thing to `run`, `hooks`, `mcp` and `skill`.

use anyhow::{Result, bail};

/// The canonical agent ids, in the order the docs list them.
pub const AGENTS: [&str; 7] = ["claude-code", "codex", "gemini-cli", "copilot-cli", "opencode", "omp", "cursor"];

/// The canonical ids as one line, for help text. Kept in sync with [`AGENTS`] by a test.
pub const AGENT_HELP: &str = "The agent: claude-code, codex, gemini-cli, copilot-cli, opencode, omp or cursor (aliases: claude, gemini, copilot, cursor-agent)";

/// Extra ids `mcp install` and `mcp remove` accept: the desktop apps' MCP files.
pub const MCP_EXTRAS: [&str; 2] = ["claude-desktop", "vscode"];

/// Extra ids `skill install` and `skill remove` accept.
pub const SKILL_EXTRAS: [&str; 2] = ["agents", "all"];

/// The canonical id for a canonical name or an alias, or `None` for anything else.
pub fn resolve(name: &str) -> Option<&'static str> {
    Some(match name {
        "claude" => "claude-code",
        "gemini" => "gemini-cli",
        "copilot" => "copilot-cli",
        "cursor-agent" => "cursor",
        other => *AGENTS.iter().find(|id| **id == other)?,
    })
}

/// Resolve a name a command was given, printing `alias -> id` when an alias was used,
/// and refusing anything that is neither an agent nor one of the command's `extras`.
pub fn resolve_for(command: &str, name: &str, extras: &[&str]) -> Result<String> {
    if let Some(id) = resolve(name) {
        if id != name {
            eprintln!("{name} -> {id}");
        }
        return Ok(id.to_string());
    }
    if extras.contains(&name) {
        return Ok(name.to_string());
    }
    let extras = if extras.is_empty() { String::new() } else { format!(" (or {})", extras.join(", ")) };
    bail!("unknown agent {name:?} for {command}: use one of {}{extras}", AGENTS.join(", "))
}

/// Resolve the target of `run`: an agent name or alias, or any other program, which is
/// started with its environment scrubbed.
pub fn resolve_program(name: &str) -> String {
    match resolve(name) {
        Some(id) => {
            if id != name {
                eprintln!("{name} -> {id}");
            }
            id.to_string()
        }
        None => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_resolve_to_the_canonical_ids() {
        for id in AGENTS {
            assert_eq!(resolve(id), Some(id));
        }
        assert_eq!(resolve("claude"), Some("claude-code"));
        assert_eq!(resolve("gemini"), Some("gemini-cli"));
        assert_eq!(resolve("copilot"), Some("copilot-cli"));
        assert_eq!(resolve("cursor-agent"), Some("cursor"));
        assert_eq!(resolve("fish"), None);
        assert_eq!(resolve(""), None);
    }

    #[test]
    fn the_help_lists_every_id() {
        for id in AGENTS {
            assert!(AGENT_HELP.contains(id), "{id} missing from the help");
        }
    }

    #[test]
    fn extras_are_accepted_only_by_the_commands_that_name_them() {
        assert_eq!(resolve_for("mcp", "vscode", &MCP_EXTRAS).unwrap(), "vscode");
        assert_eq!(resolve_for("skill", "all", &SKILL_EXTRAS).unwrap(), "all");
        assert!(resolve_for("hooks", "vscode", &[]).is_err());
        let err = format!("{}", resolve_for("hooks", "fish", &[]).unwrap_err());
        assert!(err.contains("fish") && err.contains("claude-code") && err.contains("cursor"), "{err}");
    }
}
