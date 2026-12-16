//! Keeping the agent's hands off Veilbridge's own files.
//!
//! An agent that can edit its own settings can remove the hooks, and one that can read the
//! daemon's key file or vault can read the secrets. The pre-tool hook therefore refuses
//! tool calls that write the agent's config, the hook program, or Veilbridge's folders,
//! that read the key and the vault, or that run `veilbridge` to change its configuration.
//! Changing any of that takes the user at a terminal, never a tool call.
//!
//! The checks read paths and command text, so they stop the plain ways of doing it. A
//! script file that does the same, or a command assembled at run time, is not caught here;
//! the managed install (root-owned files) and the integrity check cover that.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::Value;

/// The daemon's home folder, when the hook was told where it is.
static HOME: OnceLock<PathBuf> = OnceLock::new();

pub fn set_home(home: &Path) {
    let _ = HOME.set(home.to_path_buf());
}

/// How protected a path is.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Class {
    /// An agent or Veilbridge setting: reading is harmless, changing it is not.
    Config,
    /// The key, the vault, the socket: no access at all.
    Secret,
}

/// Tools that change a file, by the names Claude Code and Codex use.
const WRITE_TOOLS: [&str; 14] = ["Write", "Edit", "MultiEdit", "NotebookEdit", "apply_patch", "ApplyPatch", "write_file", "replace", "create", "edit", "str_replace_editor", "write", "patch", "multiedit"];
/// Fields that hold a path in the tool inputs of both agents.
const PATH_FIELDS: [&str; 5] = ["file_path", "path", "notebook_path", "filePath", "target_file"];
/// Commands that only read, which may name a protected config file.
const READ_ONLY: [&str; 12] = ["cat", "ls", "head", "tail", "grep", "rg", "stat", "wc", "diff", "jq", "less", "file"];
/// `veilbridge` subcommands an agent may run: they read, work on text it was given,
/// or run through the broker (which restores values only inside its child process).
const AGENT_SAFE_SUBCOMMANDS: [&str; 6] = ["status", "scan", "sanitize", "discover", "exec", "--version"];

/// Classify a path or a word of a command.
pub fn classify(path: &str) -> Option<Class> {
    let p = path.trim_matches(|c| c == '"' || c == '\'');
    let in_home = HOME.get().map(|h| h.display().to_string()).filter(|h| !h.is_empty());
    if in_home.as_deref().is_some_and(|h| p.starts_with(h)) {
        return Some(Class::Secret);
    }
    let secret = ["/.veilbridge/", "/.veilbridge", "root.key", "vault.db", "daemon.sock", "vault.db-wal", "vault.db-shm"];
    if secret.iter().any(|s| p.contains(s)) && !p.contains(".veilbridge-backup") {
        return Some(Class::Secret);
    }
    let config = [
        ".claude/settings",
        ".claude/hooks",
        ".claude.json",
        "/etc/claude-code",
        "ClaudeCode/managed",
        ".codex/hooks",
        ".gemini/settings",
        ".gemini/hooks",
        ".config/opencode",
        ".opencode/plugin",
        "opencode.json",
        ".omp/",
        ".cursor/hooks",
        "/etc/cursor",
        "Application Support/Cursor",
        ".copilot/hooks",
        ".copilot/settings",
        ".copilot/config",
        ".github/hooks",
        ".github/copilot/settings",
        "/etc/github-copilot",
        "/etc/gemini-cli",
        ".codex/config.toml",
        "/etc/codex",
        "requirements.toml",
        "/opt/veilbridge",
        "managed-settings",
        ".veilbridge-backup",
    ];
    config.iter().any(|c| p.contains(c)).then_some(Class::Config)
}

/// Why a tool call must be refused, if it must. The text goes back to the agent.
pub fn refusal(tool: &str, input: &Value) -> Option<String> {
    // File tools: the path field names the file.
    for field in PATH_FIELDS {
        if let Some(path) = input.get(field).and_then(Value::as_str) {
            match classify(path) {
                Some(Class::Secret) => return Some(secret_reason(tool)),
                Some(Class::Config) if WRITE_TOOLS.contains(&tool) => return Some(config_reason(tool)),
                _ => {}
            }
        }
    }
    // A patch names its files inside its text.
    if WRITE_TOOLS.contains(&tool) {
        for text in [input.get("patch"), input.get("input"), input.get("command")].into_iter().flatten().filter_map(Value::as_str) {
            for line in text.lines() {
                let line = line.trim_start();
                for marker in ["*** Update File:", "*** Add File:", "*** Delete File:", "*** Move to:"] {
                    if let Some(path) = line.strip_prefix(marker)
                        && classify(path.trim()).is_some()
                    {
                        return Some(config_reason(tool));
                    }
                }
            }
        }
    }
    if let Some(command) = input.get("command").and_then(Value::as_str) {
        return refuse_command(tool, command);
    }
    None
}

fn refuse_command(tool: &str, command: &str) -> Option<String> {
    for segment in command.split(['\n', ';', '|', '&']).map(str::trim).filter(|s| !s.is_empty()) {
        let words: Vec<&str> = segment.split(|c: char| c.is_whitespace() || "()`$=<>,".contains(c)).filter(|w| !w.is_empty()).collect();
        // The `veilbridge` program, run as a command: only its read-only subcommands. A word
        // `veilbridge` elsewhere (a package name, a commit message) is not a command.
        let mut tokens = segment.split_whitespace().skip_while(|w| w.contains('=') || ["sudo", "env", "nohup", "time", "exec", "command", "nice"].contains(w));
        if tokens.next().is_some_and(|w| w.trim_matches(|c| c == '"' || c == '\'').rsplit('/').next() == Some("veilbridge")) {
            let rest: Vec<&str> = tokens.collect();
            // Skip global options such as `--home DIR` to find the subcommand.
            let mut j = 0;
            while j < rest.len() && rest[j].starts_with("--") && rest[j] != "--version" {
                j += if rest[j] == "--home" { 2 } else { 1 };
            }
            let sub = rest.get(j).copied().unwrap_or("--version");
            if !AGENT_SAFE_SUBCOMMANDS.contains(&sub) {
                return Some("Veilbridge denied this command: changing Veilbridge's configuration, secrets or hooks takes the user at a terminal, not an agent tool call.".into());
            }
        }
        let mut touches_config = false;
        let mut prev_home_flag = false;
        for w in &words {
            // The `--home` value of a broker invocation names the daemon's home by
            // design; the broker itself refuses to touch those files (see vb-core).
            let is_broker_home = prev_home_flag && segment.contains(" exec --session ");
            prev_home_flag = *w == "--home";
            if is_broker_home {
                continue;
            }
            match classify(w) {
                Some(Class::Secret) => return Some(secret_reason(tool)),
                Some(Class::Config) => touches_config = true,
                None => {}
            }
        }
        if touches_config {
            let first = words.first().map(|w| w.rsplit('/').next().unwrap_or(w)).unwrap_or("");
            let writes = segment.contains('>');
            if !READ_ONLY.contains(&first) || writes {
                return Some(config_reason(tool));
            }
        }
    }
    None
}

fn secret_reason(tool: &str) -> String {
    format!("Veilbridge denied this {tool} call: it touches Veilbridge's key, vault or socket, which an agent never needs.")
}

fn config_reason(tool: &str) -> String {
    format!("Veilbridge denied this {tool} call: it would change the agent's or Veilbridge's own settings, hooks or program, which the user does at a terminal, not an agent tool call.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn denied(tool: &str, input: Value) -> bool {
        refusal(tool, &input).is_some()
    }

    #[test]
    fn writes_to_agent_config_and_hooks_are_refused() {
        for path in ["/home/u/.claude/settings.json", "/proj/.claude/settings.local.json", "/home/u/.codex/hooks.json", "/home/u/.codex/config.toml", "/home/u/.gemini/settings.json", "/etc/gemini-cli/settings.json", "/etc/codex/requirements.toml", "/etc/claude-code/managed-settings.d/50-veilbridge.json", "/opt/veilbridge/managed/veilbridge"] {
            assert!(denied("Write", json!({"file_path": path, "content": "{}"})), "{path}");
            assert!(denied("Edit", json!({"file_path": path})), "{path}");
        }
        // Reading a config file is fine.
        assert!(!denied("Read", json!({"file_path": "/home/u/.claude/settings.json"})));
        // So are ordinary edits.
        assert!(!denied("Write", json!({"file_path": "/proj/src/main.rs"})));
    }

    #[test]
    fn a_codex_patch_that_touches_a_protected_file_is_refused() {
        let patch = "*** Begin Patch\n*** Update File: /home/u/.codex/hooks.json\n@@\n-x\n+y\n*** End Patch";
        assert!(denied("apply_patch", json!({"command": patch})));
        let fine = "*** Begin Patch\n*** Update File: src/lib.rs\n@@\n-x\n+y\n*** End Patch";
        assert!(!denied("apply_patch", json!({"command": fine})));
    }

    #[test]
    fn the_key_and_the_vault_are_off_limits_even_to_read() {
        for path in ["/home/u/.veilbridge/root.key", "/home/u/.veilbridge/vault.db", "~/.veilbridge/daemon.sock"] {
            assert!(denied("Read", json!({"file_path": path})), "{path}");
        }
        assert!(denied("Bash", json!({"command": "cat ~/.veilbridge/root.key"})));
        assert!(denied("Bash", json!({"command": "sqlite3 vault.db .dump"})));
        assert!(!denied("Read", json!({"file_path": "/proj/.veilbridge-backup"})));
    }

    #[test]
    fn shell_commands_that_change_config_are_refused_and_reads_are_not() {
        for bad in [
            "echo '{}' > ~/.claude/settings.json",
            "sed -i 's/true/false/' ~/.codex/config.toml",
            "rm /etc/codex/requirements.toml",
            "cp evil.json .claude/settings.local.json",
            "python3 -c \"open('/home/u/.codex/hooks.json','w')\"",
            "cd /tmp && tee ~/.claude/settings.json",
        ] {
            assert!(denied("Bash", json!({"command": bad})), "{bad}");
        }
        for fine in ["cat ~/.claude/settings.json", "ls -la /etc/codex", "grep hooks ~/.codex/config.toml", "cargo build && ls", "git status"] {
            assert!(!denied("Bash", json!({"command": fine})), "{fine}");
        }
    }

    #[test]
    fn an_agent_may_not_run_veilbridge_to_change_its_setup() {
        for bad in ["sudo veilbridge uninstall-hooks codex", "FOO=1 veilbridge secret list", "veilbridge uninstall-hooks codex", "/usr/local/bin/veilbridge install-hooks claude-code", "veilbridge --home /x secret add A", "veilbridge daemon", "veilbridge secret list"] {
            assert!(denied("Bash", json!({"command": bad})), "{bad}");
        }
        for fine in ["veilbridge status", "veilbridge scan notes.txt", "cat x | veilbridge sanitize", "veilbridge --version", "cargo build -p veilbridge", "git commit -m \"veilbridge install-hooks notes\"", "grep -r veilbridge secret crates/"] {
            assert!(!denied("Bash", json!({"command": fine})), "{fine}");
        }
        // The broker invocation our own hooks rewrite shell calls into is allowed,
        // including its --home argument naming the veilbridge home.
        assert!(!denied("Bash", json!({"command": "'/usr/local/bin/veilbridge' --home '/home/u/.veilbridge' exec --session 's' -- /bin/sh -c 'echo <S1>'"})), "broker invocation");
        assert!(!denied("Bash", json!({"command": "veilbridge exec --session s -- psql <S1>"})), "direct broker invocation");
    }
}
