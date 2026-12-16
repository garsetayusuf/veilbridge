//! A short instruction for each agent, telling it to use the `veilbridge` MCP tool when it needs
//! a file that may hold credentials.
//!
//! This is cooperative: the agent may follow it or not. The hooks are what enforce. What the
//! instruction buys is fewer wasted turns, because an agent that knows to ask for the sanitized
//! file does not first try the raw read and get refused. It is written as a marked block, so
//! installing twice changes nothing and removing it leaves the rest of the file alone.

use std::path::Path;

use anyhow::{Context, Result};

pub const BEGIN: &str = "<!-- veilbridge:begin -->";
pub const END: &str = "<!-- veilbridge:end -->";

/// What every agent is told.
pub const TEXT: &str = "\
## Credentials and Veilbridge

Veilbridge keeps secrets out of what is sent to the model. A value it protects shows up as a placeholder such as `<S1>`.

- To read a file that may hold credentials (`.env`, config, key files), use the `veilbridge` tool `read_file` instead of reading it directly. It returns the file with each secret replaced by a placeholder.
- Work with the placeholder as if it were the value. Do not try to recover, guess, decode or work around it.
- To run a command that needs a real secret (a database URL, an API key), put the placeholder in the command or call the `exec` tool with it in the arguments: Veilbridge restores the value only inside that command and sanitizes its output.
- If Veilbridge refuses an action, do not try the same thing another way. Tell the user what was refused and why.
- Never print the environment, and never send a credential file to another machine.
";

/// The block as written into a file: the text between the markers.
pub fn block() -> String {
    format!("{BEGIN}\n{TEXT}{END}\n")
}

/// Put the block in `file`, replacing an earlier copy, and creating the file if needed.
pub fn install_block(file: &Path) -> Result<()> {
    let existing = if file.exists() { std::fs::read_to_string(file).with_context(|| format!("cannot read {}", file.display()))? } else { String::new() };
    let without = strip(&existing);
    let mut out = without.trim_end().to_string();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(&block());
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("veilbridge-tmp");
    std::fs::write(&tmp, out)?;
    std::fs::rename(&tmp, file)?;
    Ok(())
}

/// Take the block out. A file that held nothing else is removed.
pub fn remove_block(file: &Path) -> Result<bool> {
    if !file.exists() {
        return Ok(false);
    }
    let existing = std::fs::read_to_string(file)?;
    let without = strip(&existing);
    if without == existing {
        return Ok(false);
    }
    if without.trim().is_empty() {
        std::fs::remove_file(file)?;
    } else {
        std::fs::write(file, without.trim_end().to_string() + "\n")?;
    }
    Ok(true)
}

fn strip(text: &str) -> String {
    match (text.find(BEGIN), text.find(END)) {
        (Some(b), Some(e)) if e > b => {
            let mut s = text[..b].trim_end().to_string();
            let rest = text[e + END.len()..].trim_start_matches('\n');
            if !s.is_empty() && !rest.is_empty() {
                s.push_str("\n\n");
            }
            s.push_str(rest);
            s
        }
        _ => text.to_string(),
    }
}

/// Claude Code's skill format: a folder with a `SKILL.md` that has a name and a description.
pub fn claude_skill() -> String {
    format!("---\nname: veilbridge\ndescription: Read files that may hold credentials through Veilbridge, which returns them with secrets replaced by placeholders. Use when asked to read .env files, config with keys or passwords, or anything that may contain a secret.\n---\n\n{TEXT}")
}

/// Cursor's rule format: always applied.
pub fn cursor_rule() -> String {
    format!("---\ndescription: Keep credentials out of what is sent to the model\nalwaysApply: true\n---\n\n{TEXT}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_is_added_once_and_removed_cleanly() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("AGENTS.md");
        std::fs::write(&f, "# Project notes\n\nUse tabs.\n").unwrap();
        install_block(&f).unwrap();
        let once = std::fs::read_to_string(&f).unwrap();
        install_block(&f).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), once, "installing twice must change nothing");
        assert!(once.starts_with("# Project notes") && once.contains("read_file") && once.matches(BEGIN).count() == 1);
        assert!(remove_block(&f).unwrap());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "# Project notes\n\nUse tabs.\n");
        assert!(!remove_block(&f).unwrap());
    }

    #[test]
    fn a_file_that_held_only_the_block_is_deleted_and_a_new_one_is_created() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("sub/GEMINI.md");
        install_block(&f).unwrap();
        assert!(f.exists());
        remove_block(&f).unwrap();
        assert!(!f.exists());
    }

    #[test]
    fn text_after_the_block_survives_a_reinstall() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("A.md");
        install_block(&f).unwrap();
        let mut s = std::fs::read_to_string(&f).unwrap();
        s.push_str("\nMy own note after it.\n");
        std::fs::write(&f, s).unwrap();
        install_block(&f).unwrap();
        let t = std::fs::read_to_string(&f).unwrap();
        assert!(t.contains("My own note after it.") && t.matches(BEGIN).count() == 1);
    }
}
