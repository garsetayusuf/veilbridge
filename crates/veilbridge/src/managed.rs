//! Installing the Codex hooks as *managed* hooks, the way an administrator would.
//!
//! Hooks in a user's `~/.codex/hooks.json` are only as strong as that folder: they run
//! only while Codex's recorded hash for them matches, so an agent that can write to its
//! own `CODEX_HOME` (and a coding agent usually can) can edit the file, or set
//! `features.hooks = false`, and Codex then skips them without a word. Managed hooks
//! come from the system `requirements.toml` instead. Codex treats them as trusted by
//! policy, a user cannot switch them off from `config.toml` or the command line, and
//! when the system folder is owned by root the agent cannot change them at all.
//!
//! One more thing in Codex's design matters here: a hook that fails (exits with 1,
//! times out, prints garbage, or is simply missing) lets the tool run. So the command
//! Codex starts is not Veilbridge's binary but a small wrapper that turns every outcome
//! other than a clean answer into exit code 2, which blocks.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

/// The three events the hook handles, and whether their entry takes a tool matcher.
const EVENTS: [(&str, bool); 3] = [("UserPromptSubmit", false), ("PreToolUse", true), ("PostToolUse", true)];
const WRAPPER: &str = "codex-hook";
const BINARY: &str = "veilbridge";
/// Seconds Codex waits for the hook. The hook gives up sooner (see `WATCHDOG_SECS`).
const HOOK_TIMEOUT_SECS: i64 = 12;

pub struct Paths {
    /// Holds `requirements.toml`, normally `/etc/codex`.
    pub system_dir: PathBuf,
    /// Holds the wrapper and the binary. Must be owned by root and not writable by the agent.
    pub managed_dir: PathBuf,
}

impl Paths {
    fn requirements(&self) -> PathBuf {
        self.system_dir.join("requirements.toml")
    }
    fn wrapper(&self) -> PathBuf {
        self.managed_dir.join(WRAPPER)
    }
}

/// The wrapper script. It never lets an unclean outcome through as an approval.
fn wrapper_script(managed_dir: &Path) -> String {
    let bin = managed_dir.join(BINARY);
    format!(
        "#!/bin/sh\n\
# Installed by Veilbridge. Codex lets a tool run when a hook fails, so this wrapper\n\
# turns anything but a clean answer (exit 0) or a deliberate block (exit 2) into a block.\n\
VB='{bin}'\n\
if [ ! -x \"$VB\" ]; then\n\
  echo 'Veilbridge: its program is missing, so the action was blocked.' >&2\n\
  exit 2\n\
fi\n\
\"$VB\" hook codex\n\
code=$?\n\
case $code in\n\
  0|2) exit $code ;;\n\
  *) echo \"Veilbridge: the hook ended abnormally ($code), so the action was blocked.\" >&2; exit 2 ;;\n\
esac\n",
        bin = bin.display().to_string().replace('\'', "'\\''")
    )
}

/// Install: copy the program and the wrapper into `managed_dir`, and declare the hooks in
/// `requirements.toml`. Needs write access to both folders (normally root).
pub fn install(paths: &Paths, exe: &Path) -> Result<usize> {
    std::fs::create_dir_all(&paths.managed_dir).with_context(|| format!("cannot create {} (run with sudo?)", paths.managed_dir.display()))?;
    std::fs::create_dir_all(&paths.system_dir).with_context(|| format!("cannot create {} (run with sudo?)", paths.system_dir.display()))?;
    // Copy to a temporary name and rename, so a running hook never sees half a file.
    let bin = paths.managed_dir.join(BINARY);
    let tmp = paths.managed_dir.join(format!("{BINARY}.tmp"));
    std::fs::copy(exe, &tmp).with_context(|| format!("cannot copy the program to {}", tmp.display()))?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    std::fs::rename(&tmp, &bin)?;
    let wrapper = paths.wrapper();
    std::fs::write(&wrapper, wrapper_script(&paths.managed_dir))?;
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755))?;
    std::fs::set_permissions(&paths.managed_dir, std::fs::Permissions::from_mode(0o755))?;

    let req = paths.requirements();
    let mut doc = read_requirements(&req)?;
    backup_once(&req)?;
    remove_ours(&mut doc, &wrapper);
    // Pin hooks on so a user setting `features.hooks = false` cannot switch them off.
    let features = doc.as_table_mut().entry("features").or_insert_with(|| Item::Table(Table::new()));
    features.as_table_mut().context("`features` in requirements.toml is not a table")?["hooks"] = value(true);
    let hooks = doc.as_table_mut().entry("hooks").or_insert_with(|| Item::Table(Table::new()));
    let hooks = hooks.as_table_mut().context("`hooks` in requirements.toml is not a table")?;
    hooks.set_implicit(false);
    hooks["managed_dir"] = value(paths.managed_dir.display().to_string());
    for (event, takes_matcher) in EVENTS {
        let groups = hooks.entry(event).or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
        let groups = groups.as_array_of_tables_mut().with_context(|| format!("hooks.{event} in requirements.toml is not a list of tables"))?;
        let mut group = Table::new();
        if takes_matcher {
            group["matcher"] = value("*");
        }
        let mut inner = Table::new();
        inner["type"] = value("command");
        inner["command"] = value(wrapper.display().to_string());
        inner["timeout"] = value(HOOK_TIMEOUT_SECS);
        inner["statusMessage"] = value("Veilbridge is checking for secrets");
        let mut list = ArrayOfTables::new();
        list.push(inner);
        group["hooks"] = Item::ArrayOfTables(list);
        groups.push(group);
    }
    write_atomic(&req, &doc.to_string())?;
    Ok(EVENTS.len())
}

/// Remove the hooks, the program and the wrapper. Everything else in `requirements.toml` stays.
pub fn uninstall(paths: &Paths) -> Result<usize> {
    let req = paths.requirements();
    let mut removed = 0;
    if req.exists() {
        let mut doc = read_requirements(&req)?;
        removed = remove_ours(&mut doc, &paths.wrapper());
        write_atomic(&req, &doc.to_string())?;
    }
    for f in [WRAPPER, BINARY] {
        let _ = std::fs::remove_file(paths.managed_dir.join(f));
    }
    Ok(removed)
}

fn read_requirements(path: &Path) -> Result<DocumentMut> {
    let text = if path.exists() { std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))? } else { String::new() };
    text.parse().with_context(|| format!("{} is not valid TOML, so it was left untouched", path.display()))
}

fn backup_once(path: &Path) -> Result<()> {
    if path.exists() {
        let backup = path.with_extension("toml.veilbridge-backup");
        if !backup.exists() {
            std::fs::copy(path, &backup).with_context(|| format!("cannot back up {}", path.display()))?;
        }
    }
    Ok(())
}

fn write_atomic(path: &Path, text: &str) -> Result<()> {
    let tmp = path.with_extension("toml.veilbridge-tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Drop every hook group whose command is our wrapper. Returns how many.
fn remove_ours(doc: &mut DocumentMut, wrapper: &Path) -> usize {
    let want = wrapper.display().to_string();
    let mut removed = 0;
    let Some(hooks) = doc.get_mut("hooks").and_then(Item::as_table_mut) else { return 0 };
    for (event, _) in EVENTS {
        let Some(groups) = hooks.get_mut(event).and_then(Item::as_array_of_tables_mut) else { continue };
        let before = groups.len();
        groups.retain(|g| !g.get("hooks").and_then(Item::as_array_of_tables).is_some_and(|hs| hs.iter().any(|h| h.get("command").and_then(Item::as_str) == Some(want.as_str()))));
        removed += before - groups.len();
        if groups.is_empty() {
            hooks.remove(event);
        }
    }
    removed
}

/// Refuse a managed folder the agent could rewrite: it must not be writable by group or others.
pub fn check_not_writable_by_others(dir: &Path) -> Result<()> {
    let mode = std::fs::metadata(dir)?.permissions().mode();
    if mode & 0o022 != 0 {
        bail!("{} is writable by other users ({:o}); the agent could replace the hook", dir.display(), mode & 0o777);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(d: &Path) -> Paths {
        Paths { system_dir: d.join("etc"), managed_dir: d.join("managed") }
    }

    #[test]
    fn install_declares_pinned_hooks_and_keeps_other_requirements() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        std::fs::create_dir_all(&p.system_dir).unwrap();
        std::fs::write(p.requirements(), "allowed_sandbox_modes = [\"workspace-write\"]\n\n[features]\nfast_mode = false\n").unwrap();
        assert_eq!(install(&p, Path::new("/bin/sh")).unwrap(), 3);
        let doc: DocumentMut = std::fs::read_to_string(p.requirements()).unwrap().parse().unwrap();
        assert_eq!(doc["features"]["hooks"].as_bool(), Some(true));
        assert_eq!(doc["features"]["fast_mode"].as_bool(), Some(false));
        assert!(doc["allowed_sandbox_modes"].is_array());
        assert_eq!(doc["hooks"]["managed_dir"].as_str(), Some(p.managed_dir.to_str().unwrap()));
        let cmd = doc["hooks"]["PostToolUse"][0]["hooks"][0]["command"].as_str().unwrap();
        assert_eq!(cmd, p.wrapper().to_str().unwrap());
        assert_eq!(doc["hooks"]["PreToolUse"][0]["matcher"].as_str(), Some("*"));
        assert!(doc["hooks"]["UserPromptSubmit"][0].get("matcher").is_none());
        assert!(p.wrapper().exists() && p.managed_dir.join(BINARY).exists());
    }

    #[test]
    fn installing_twice_changes_nothing_and_uninstall_leaves_the_rest() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        install(&p, Path::new("/bin/sh")).unwrap();
        let once = std::fs::read_to_string(p.requirements()).unwrap();
        install(&p, Path::new("/bin/sh")).unwrap();
        assert_eq!(std::fs::read_to_string(p.requirements()).unwrap(), once);
        assert_eq!(uninstall(&p).unwrap(), 3);
        let doc: DocumentMut = std::fs::read_to_string(p.requirements()).unwrap().parse().unwrap();
        assert!(doc.get("hooks").and_then(|h| h.get("PreToolUse")).is_none());
        assert!(!p.wrapper().exists());
    }

    #[test]
    fn the_wrapper_blocks_on_every_unclean_outcome() {
        use std::process::{Command, Stdio};
        let d = tempfile::tempdir().unwrap();
        let managed = d.path().join("m");
        std::fs::create_dir_all(&managed).unwrap();
        let wrapper = managed.join(WRAPPER);
        std::fs::write(&wrapper, wrapper_script(&managed)).unwrap();
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let run = || Command::new(&wrapper).stdin(Stdio::null()).output().unwrap().status.code();
        // The program is missing.
        assert_eq!(run(), Some(2));
        for (script, expected) in [("exit 0", Some(0)), ("exit 2", Some(2)), ("exit 1", Some(2)), ("exit 127", Some(2)), ("kill -9 $$", Some(2))] {
            std::fs::write(managed.join(BINARY), format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(managed.join(BINARY), std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(run(), expected, "{script}");
        }
    }

    #[test]
    fn a_folder_others_can_write_is_refused() {
        let d = tempfile::tempdir().unwrap();
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(check_not_writable_by_others(d.path()).is_err());
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(check_not_writable_by_others(d.path()).is_ok());
    }
}
