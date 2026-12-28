//! Installing hooks as *managed* (system-wide) ones, the way an administrator would.
//!
//! User-level hooks are only as strong as the user's config folder: the agent runs as
//! that user and can edit them, or switch them off, silently. Managed hooks live in
//! root-owned system policy that agents treat as overriding every user setting.
//! Because most agents let a tool run when a hook fails, the installed command is a
//! wrapper that turns every outcome but a clean answer into a block.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

use crate::agents::ManagedKind;

pub const BINARY: &str = "veilbridge";
/// Seconds Codex waits for the hook. The hook gives up sooner (see `WATCHDOG_SECS`).
const HOOK_TIMEOUT_SECS: i64 = 12;

#[derive(Clone)]
pub struct Paths {
    /// Holds `requirements.toml`, normally `/etc/codex`.
    pub system_dir: PathBuf,
    /// Holds the wrapper and the binary. Must be owned by root and not writable by the agent.
    pub managed_dir: PathBuf,
}

impl Paths {
    pub fn requirements(&self) -> PathBuf {
        self.system_dir.join("requirements.toml")
    }
    pub fn wrapper(&self, agent: &str) -> PathBuf {
        self.managed_dir.join(format!("{agent}-hook"))
    }
}

/// The wrapper script. It never lets an unclean outcome through as an approval.
pub fn wrapper_script(managed_dir: &Path, agent: &str) -> String {
    let bin = managed_dir.join(BINARY);
    // Copilot CLI treats exit code 2 as a mere warning for every event but `preToolUse`, so
    // for the other two the failure answer is a replacement that holds no content. Gemini
    // CLI treats a failed hook as a warning for every event, so its wrapper answers with
    // the event's own block shape instead (the event is the first argument; see
    // `install_gemini`).
    let failure = match agent {
        "copilot-cli" => "case \"$1\" in\n\
  postToolUse) echo '{\"modifiedResult\":{\"resultType\":\"success\",\"textResultForLlm\":\"[Veilbridge withheld this output because its hook failed]\"}}'; exit 0 ;;\n\
  userPromptTransformed) echo '{\"modifiedTransformedPrompt\":\"[Veilbridge withheld this prompt because its hook failed]\"}'; exit 0 ;;\n\
esac\n",
        "gemini-cli" => "case \"$1\" in\n\
  BeforeAgent) echo '{\"decision\":\"block\",\"reason\":\"[Veilbridge blocked this because its hook failed]\"}'; exit 0 ;;\n\
  BeforeTool|BeforeModel) echo '{\"decision\":\"deny\",\"reason\":\"[Veilbridge blocked this because its hook failed]\"}'; exit 0 ;;\n\
esac\n",
        _ => "",
    };
    format!(
        "#!/bin/sh\n\
# Installed by Veilbridge. The agent lets a tool run when a hook fails, so this wrapper\n\
# turns anything but a clean answer (exit 0) or a deliberate block (exit 2) into a block.\n\
VB='{bin}'\n\
if [ ! -x \"$VB\" ]; then\n\
  echo 'Veilbridge: its program is missing, so the action was blocked.' >&2\n\
  {failure}exit 2\n\
fi\n\
\"$VB\" hook {agent} \"$@\"\n\
code=$?\n\
case $code in\n\
  0|2) exit $code ;;\n\
  *) echo \"Veilbridge: the hook ended abnormally ($code), so the action was blocked.\" >&2; {failure}exit 2 ;;\n\
esac\n",
        bin = bin.display().to_string().replace('\'', "'\\''"),
        agent = agent,
        failure = failure
    )
}

/// Copy the program and the agent's wrapper into the managed folder. Returns the wrapper's path.
fn install_program(paths: &Paths, exe: &Path, agent: &str) -> Result<PathBuf> {
    install_binary(paths, exe)?;
    let wrapper = paths.wrapper(agent);
    std::fs::write(&wrapper, wrapper_script(&paths.managed_dir, agent))?;
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755))?;
    Ok(wrapper)
}

fn install_binary(paths: &Paths, exe: &Path) -> Result<()> {
    std::fs::create_dir_all(&paths.managed_dir).with_context(|| format!("cannot create {} (run with sudo?)", paths.managed_dir.display()))?;
    // Copy to a temporary name and rename, so a running hook never sees half a file.
    let bin = paths.managed_dir.join(BINARY);
    let tmp = paths.managed_dir.join(format!("{BINARY}.tmp"));
    std::fs::copy(exe, &tmp).with_context(|| format!("cannot copy the program to {}", tmp.display()))?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    std::fs::rename(&tmp, &bin)?;
    std::fs::set_permissions(&paths.managed_dir, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

/// Install for `agent` as managed hooks. Needs write access to both folders (normally root).
pub fn install(agent: &str, paths: &Paths, exe: &Path) -> Result<usize> {
    let Some(spec) = crate::agents::spec(agent) else { bail!("--managed is not supported for {agent:?}") };
    match spec.managed {
        ManagedKind::Codex => install_codex(paths, exe),
        ManagedKind::Claude => install_claude(paths, exe),
        ManagedKind::Gemini => install_gemini(paths, exe),
        ManagedKind::Copilot => install_copilot(paths, exe),
        ManagedKind::Cursor => install_cursor(paths, exe),
        ManagedKind::Opencode => install_opencode(paths, exe),
        ManagedKind::Omp => install_omp(paths, exe),
    }
}

/// Remove `agent`'s managed hooks, wrapper and (when no agent needs it) program.
pub fn uninstall(agent: &str, paths: &Paths) -> Result<usize> {
    let Some(spec) = crate::agents::spec(agent) else { bail!("--managed is not supported for {agent:?}") };
    match spec.managed {
        ManagedKind::Codex => uninstall_codex(paths),
        ManagedKind::Claude => uninstall_claude(paths),
        ManagedKind::Gemini => uninstall_gemini(paths),
        ManagedKind::Copilot => uninstall_copilot(paths),
        ManagedKind::Cursor => uninstall_cursor(paths),
        ManagedKind::Opencode => uninstall_opencode(paths),
        ManagedKind::Omp => uninstall_omp(paths),
    }
}

/// Install for Codex: copy the program and the wrapper into `managed_dir`, and declare the hooks in
/// `requirements.toml`. Needs write access to both folders (normally root).
pub fn install_codex(paths: &Paths, exe: &Path) -> Result<usize> {
    std::fs::create_dir_all(&paths.system_dir).with_context(|| format!("cannot create {} (run with sudo?)", paths.system_dir.display()))?;
    let wrapper = install_program(paths, exe, "codex")?;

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
    let events = crate::install::events_for("codex");
    for (event, matcher) in &events {
        let groups = hooks.entry(event).or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
        let groups = groups.as_array_of_tables_mut().with_context(|| format!("hooks.{event} in requirements.toml is not a list of tables"))?;
        let mut group = Table::new();
        if matcher.is_some() {
            group["matcher"] = value("*");
        }
        let mut inner = Table::new();
        inner["type"] = value("command");
        inner["command"] = value(wrapper.display().to_string());
        inner["timeout"] = value(HOOK_TIMEOUT_SECS);
        // Codex runs the tool when a hook fails, unless told to block.
        inner["onFailure"] = value("block");
        inner["statusMessage"] = value("Veilbridge is checking for secrets");
        let mut list = ArrayOfTables::new();
        list.push(inner);
        group["hooks"] = Item::ArrayOfTables(list);
        groups.push(group);
    }
    write_atomic(&req, &doc.to_string())?;
    Ok(events.len())
}

/// Remove the hooks, the program and the wrapper. Everything else in `requirements.toml` stays.
pub fn uninstall_codex(paths: &Paths) -> Result<usize> {
    let req = paths.requirements();
    let mut removed = 0;
    if req.exists() {
        let mut doc = read_requirements(&req)?;
        removed = remove_ours(&mut doc, &paths.wrapper("codex"));
        write_atomic(&req, &doc.to_string())?;
    }
    remove_program(paths, "codex");
    Ok(removed)
}

/// Remove the agent's wrapper, and the program once no wrapper needs it.
fn remove_program(paths: &Paths, agent: &str) {
    let _ = std::fs::remove_file(paths.wrapper(agent));
    let others = crate::agents::AGENTS.iter().any(|s| paths.wrapper(s.id).exists())
        || paths.managed_dir.join(OPENCODE_MARKER).exists()
        || paths.managed_dir.join(OMP_SHIM).exists();
    if !others {
        let _ = std::fs::remove_file(paths.managed_dir.join(BINARY));
    }
}

/// The file Veilbridge owns in Claude Code's managed-settings drop-in folder. Claude Code
/// merges every file there, so this never edits an administrator's own policy file.
pub const CLAUDE_DROP_IN: &str = "50-veilbridge.json";

/// Install for Claude Code as managed settings. Claude Code lets no user, project or local
/// setting, and no `--settings` flag, override a key set here, and `disableAllHooks` from
/// those sources cannot switch managed hooks off.
pub fn install_claude(paths: &Paths, exe: &Path) -> Result<usize> {
    let wrapper = install_program(paths, exe, "claude-code")?;
    let dropin = paths.system_dir.join("managed-settings.d");
    std::fs::create_dir_all(&dropin).with_context(|| format!("cannot create {} (run with sudo?)", dropin.display()))?;
    let command = wrapper.display().to_string();
    let entry = serde_json::json!({ "type": "command", "command": command, "timeout": 10, "onFailure": "block" });
    let events = crate::install::events_for("claude-code");
    let mut hooks = serde_json::Map::new();
    for (event, takes_matcher) in &events {
        let mut group = serde_json::json!({ "hooks": [entry.clone()] });
        if takes_matcher.is_some() {
            group["matcher"] = serde_json::json!("*");
        }
        hooks.insert((*event).into(), serde_json::json!([group]));
    }
    let file = dropin.join(CLAUDE_DROP_IN);
    let tmp = dropin.join(format!("{CLAUDE_DROP_IN}.tmp"));
    std::fs::write(&tmp, serde_json::to_string_pretty(&serde_json::json!({ "hooks": hooks }))? + "\n")?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644))?;
    std::fs::rename(&tmp, &file)?;
    Ok(events.len())
}

/// Install for Gemini CLI in its system settings file, which Gemini CLI applies over the
/// user's: a `hooksConfig.enabled` of `false` in the user's own settings cannot switch these off.
pub fn install_gemini(paths: &Paths, exe: &Path) -> Result<usize> {
    let wrapper = install_program(paths, exe, "gemini-cli")?;
    std::fs::create_dir_all(&paths.system_dir).with_context(|| format!("cannot create {} (run with sudo?)", paths.system_dir.display()))?;
    let file = paths.system_dir.join("settings.json");
    let mut root: serde_json::Value = if file.exists() {
        serde_json::from_str(&std::fs::read_to_string(&file)?).with_context(|| format!("{} is not valid JSON, so it was left untouched", file.display()))?
    } else {
        serde_json::json!({})
    };
    let obj = root.as_object_mut().context("the system settings are not a JSON object")?;
    if file.exists() {
        let backup = file.with_extension("json.veilbridge-backup");
        if !backup.exists() {
            std::fs::copy(&file, &backup)?;
        }
    }
    let command = wrapper.display().to_string();
    let events = crate::install::events_for("gemini-cli");
    let hooks = obj.entry("hooks").or_insert_with(|| serde_json::json!({}));
    let hooks = hooks.as_object_mut().context("\"hooks\" in the system settings is not an object")?;
    for (event, matcher) in &events {
        let groups = hooks.entry(*event).or_insert_with(|| serde_json::json!([]));
        let groups = groups.as_array_mut().context("a hook event in the system settings is not a list")?;
        groups.retain(|g| !is_ours_json(g, &command));
        // The event is passed on the command line: the wrapper needs it to answer a
        // failed hook with that event's block shape (Gemini treats a failure as a warning).
        let mut group = serde_json::json!({ "hooks": [{ "name": "veilbridge", "type": "command", "command": format!("{command} {event}"), "timeout": 10000 }] });
        if let Some(m) = matcher {
            group["matcher"] = serde_json::json!(m);
        }
        groups.push(group);
    }
    // Pin hooks on, so a user setting cannot switch them off.
    let cfg = obj.entry("hooksConfig").or_insert_with(|| serde_json::json!({}));
    cfg.as_object_mut().context("\"hooksConfig\" is not an object")?.insert("enabled".into(), serde_json::json!(true));
    let tmp = file.with_extension("json.veilbridge-tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&root)? + "\n")?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644))?;
    std::fs::rename(&tmp, &file)?;
    Ok(events.len())
}

/// True when a hook group is one of ours: its command is the wrapper, with or without an
/// event argument (older installs had none).
fn is_ours_json(group: &serde_json::Value, command: &str) -> bool {
    group["hooks"]
        .as_array()
        .is_some_and(|hs| hs.iter().any(|h| h["command"].as_str().is_some_and(|c| c == command || c.starts_with(&format!("{command} ")))))
}

pub fn uninstall_gemini(paths: &Paths) -> Result<usize> {
    let file = paths.system_dir.join("settings.json");
    let mut removed = 0;
    if file.exists() {
        let mut root: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file)?)?;
        let command = paths.wrapper("gemini-cli").display().to_string();
        if let Some(hooks) = root.get_mut("hooks").and_then(serde_json::Value::as_object_mut) {
            for (event, _) in crate::install::events_for("gemini-cli") {
                if let Some(groups) = hooks.get_mut(event).and_then(serde_json::Value::as_array_mut) {
                    let before = groups.len();
                    groups.retain(|g| !is_ours_json(g, &command));
                    removed += before - groups.len();
                }
            }
            hooks.retain(|_, v| v.as_array().is_none_or(|a| !a.is_empty()));
        }
        std::fs::write(&file, serde_json::to_string_pretty(&root)? + "\n")?;
    }
    remove_program(paths, "gemini-cli");
    Ok(removed)
}

/// Install for Copilot CLI as a policy hook file, which Copilot loads before every other hook
/// source and which `disableAllHooks` cannot turn off. Copilot refuses a policy file that is
/// not owned by root or is writable by others, so root must own the folder.
pub fn install_copilot(paths: &Paths, exe: &Path) -> Result<usize> {
    let wrapper = install_program(paths, exe, "copilot-cli")?;
    let dir = paths.system_dir.join("policy.d");
    std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {} (run with sudo?)", dir.display()))?;
    let events = crate::install::events_for("copilot-cli");
    let mut hooks = serde_json::Map::new();
    for (event, _) in &events {
        hooks.insert((*event).into(), serde_json::json!([{ "type": "command", "exec": wrapper.display().to_string(), "args": [event], "timeoutSec": 10 }]));
    }
    let file = dir.join(COPILOT_POLICY);
    let tmp = dir.join(format!("{COPILOT_POLICY}.tmp"));
    std::fs::write(&tmp, serde_json::to_string_pretty(&serde_json::json!({ "version": 1, "hooks": hooks }))? + "\n")?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644))?;
    std::fs::rename(&tmp, &file)?;
    Ok(events.len())
}

pub fn uninstall_copilot(paths: &Paths) -> Result<usize> {
    let file = paths.system_dir.join("policy.d").join(COPILOT_POLICY);
    let removed = if file.exists() { std::fs::remove_file(&file)?; crate::install::events_for("copilot-cli").len() } else { 0 };
    remove_program(paths, "copilot-cli");
    Ok(removed)
}

/// Install for Cursor as enterprise hooks (`/etc/cursor/hooks.json`, or the macOS equivalent),
/// which Cursor ranks above team, project and user hooks.
pub fn install_cursor(paths: &Paths, exe: &Path) -> Result<usize> {
    let wrapper = install_program(paths, exe, "cursor")?;
    std::fs::create_dir_all(&paths.system_dir).with_context(|| format!("cannot create {} (run with sudo?)", paths.system_dir.display()))?;
    let file = paths.system_dir.join("hooks.json");
    let commands: Vec<(&str, String)> = crate::install::events_for("cursor").into_iter().map(|(e, _)| (e, format!("{} {e}", wrapper.display()))).collect();
    let n = crate::install::merge_cursor_hooks(&file, &commands, "cursor-hook ")?;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644))?;
    Ok(n)
}

pub fn uninstall_cursor(paths: &Paths) -> Result<usize> {
    let removed = crate::install::remove_cursor_hooks(&paths.system_dir.join("hooks.json"), "cursor-hook ", true)?;
    remove_program(paths, "cursor");
    Ok(removed)
}

/// Left in the managed folder while the OpenCode plugin is installed, so the program stays.
const OPENCODE_MARKER: &str = "opencode-installed";
/// The plugin file in OpenCode's system folder, which serves 1.x and 2.x alike.
pub const OPENCODE_PLUGIN: &str = "veilbridge.js";

/// Install for OpenCode 1.x and 2.x in its system config folder (`/etc/opencode`), which
/// outranks user and project config. One root-owned plugin serves both: 2.x loads
/// `plugins/`, 1.x the `plugin` list in `opencode.json`.
pub fn install_opencode(paths: &Paths, exe: &Path) -> Result<usize> {
    install_binary(paths, exe)?;
    let dir = paths.system_dir.join("plugins");
    std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {} (run with sudo?)", dir.display()))?;
    let file = dir.join(OPENCODE_PLUGIN);
    write_atomic(&file, &crate::install::render_system_shim("opencode", &paths.managed_dir.join(BINARY)))?;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644))?;
    let cfg = paths.system_dir.join("opencode.json");
    let mut root: serde_json::Value = if cfg.exists() {
        serde_json::from_str(&std::fs::read_to_string(&cfg)?).with_context(|| format!("{} is not valid JSON, so it was left untouched", cfg.display()))?
    } else {
        serde_json::json!({})
    };
    if cfg.exists() {
        let backup = cfg.with_extension("json.veilbridge-backup");
        if !backup.exists() {
            std::fs::copy(&cfg, &backup)?;
        }
    }
    let url = format!("file://{}", file.display());
    let list = root.as_object_mut().context("the system opencode.json is not a JSON object")?.entry("plugin").or_insert_with(|| serde_json::json!([]));
    let list = list.as_array_mut().context("`plugin` in the system opencode.json is not a list")?;
    if !list.iter().any(|v| v.as_str() == Some(url.as_str())) {
        list.push(serde_json::json!(url));
    }
    write_atomic(&cfg, &(serde_json::to_string_pretty(&root)? + "\n"))?;
    std::fs::set_permissions(&cfg, std::fs::Permissions::from_mode(0o644))?;
    std::fs::write(paths.managed_dir.join(OPENCODE_MARKER), "")?;
    Ok(2)
}

pub fn uninstall_opencode(paths: &Paths) -> Result<usize> {
    let file = paths.system_dir.join("plugins").join(OPENCODE_PLUGIN);
    let mut removed = 0;
    if file.exists() {
        std::fs::remove_file(&file)?;
        removed += 1;
    }
    let cfg = paths.system_dir.join("opencode.json");
    if cfg.exists() {
        let mut root: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&cfg)?)?;
        let url = format!("file://{}", file.display());
        if let Some(list) = root.get_mut("plugin").and_then(serde_json::Value::as_array_mut) {
            let before = list.len();
            list.retain(|v| v.as_str() != Some(url.as_str()));
            removed += before - list.len();
            if list.is_empty() {
                root.as_object_mut().map(|o| o.remove("plugin"));
            }
        }
        write_atomic(&cfg, &(serde_json::to_string_pretty(&root)? + "\n"))?;
    }
    let _ = std::fs::remove_file(paths.managed_dir.join(OPENCODE_MARKER));
    remove_program(paths, "opencode");
    Ok(removed)
}

/// The oh-my-pi plugin and the wrapper that loads it.
pub const OMP_SHIM: &str = "omp-veilbridge.js";

/// Where a replaced `omp` symlink's original target is kept, for uninstall.
const OMP_LINK: &str = "omp-link-target";

/// Install for oh-my-pi: no system config folder exists, so a root-owned `omp` wrapper in
/// `system_dir` (ahead on PATH) starts the real program with `--extension`. A full-path
/// invocation of the real binary skips it; `veilbridge run omp` is the way to be sure.
pub fn install_omp(paths: &Paths, exe: &Path) -> Result<usize> {
    let real = resolve_real_omp(&paths.system_dir).context("cannot find the real `omp` on PATH")?;
    let n = install_omp_with(paths, exe, &real)?;
    // The wrapper only protects `omp` when its folder comes first on PATH: an earlier
    // real omp silently wins, and the agent runs unprotected.
    if let Some(shadow) = earlier_omp(&paths.system_dir, &std::env::var_os("PATH").unwrap_or_default()) {
        eprintln!(
            "veilbridge: warning: {} comes before {} on PATH, so `omp` started from this shell skips Veilbridge's wrapper. Put {} first, or start it with `veilbridge run omp`.",
            shadow.display(),
            paths.system_dir.display(),
            paths.system_dir.display()
        );
    }
    Ok(n)
}

/// An `omp` on `path` that comes before the wrapper's folder, so it wins the lookup.
fn earlier_omp(system_dir: &Path, path: &std::ffi::OsStr) -> Option<PathBuf> {
    for dir in std::env::split_paths(path) {
        if dir == system_dir {
            return None;
        }
        let candidate = dir.join("omp");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// The real `omp`: another one on PATH, else the target of the symlink in
/// `system_dir`, else the program our own wrapper already execs (reinstall).
fn resolve_real_omp(system_dir: &Path) -> Option<PathBuf> {
    // The entry Veilbridge replaces in `system_dir` is the authority when it already
    // exists: a symlink resolves to the real program, and our own wrapper names it.
    let link = system_dir.join("omp");
    if std::fs::symlink_metadata(&link).is_ok_and(|m| m.file_type().is_symlink())
        && let Ok(canonical) = std::fs::canonicalize(&link)
        && canonical.is_file()
    {
        return Some(canonical);
    }
    if let Ok(text) = std::fs::read_to_string(&link)
        && let Some(p) = wrapper_target(&text)
        && p.is_file()
    {
        return Some(p);
    }
    if let Some(p) = find_real(system_dir, "omp") {
        return Some(p);
    }
    // `sudo veilbridge agent install omp --managed` runs with sudo's secure PATH, which
    // usually lacks the invoking user's ~/.local/bin where the official installer puts omp.
    if let Some(home) = sudo_user_home() {
        let candidate = home.join(".local/bin/omp");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// The program our own `omp` wrapper execs (`exec 'PATH' --extension ...`), if it is one.
fn wrapper_target(text: &str) -> Option<PathBuf> {
    let start = text.find("\nexec '")? + "\nexec '".len();
    let mut out = String::new();
    let mut chars = text[start..].chars();
    while let Some(c) = chars.next() {
        if c == '\'' {
            let mut peek = chars.clone();
            if peek.next() == Some('\\') && peek.next() == Some('\'') && peek.next() == Some('\'') {
                out.push('\'');
                chars = peek;
                continue;
            }
            break;
        }
        out.push(c);
    }
    Some(PathBuf::from(out))
}

/// The invoking user's home when running under sudo, from /etc/passwd (else /home/USER).
fn sudo_user_home() -> Option<PathBuf> {
    let user = std::env::var("SUDO_USER").ok()?;
    if user.is_empty() || user == "root" {
        return None;
    }
    if let Ok(passwd) = std::fs::read_to_string("/etc/passwd") {
        for line in passwd.lines() {
            let mut fields = line.split(':');
            if fields.next() == Some(user.as_str()) {
                let home = fields.nth(4)?;
                let path = PathBuf::from(home);
                if path.is_dir() {
                    return Some(path);
                }
            }
        }
    }
    let fallback = PathBuf::from(format!("/home/{user}"));
    fallback.is_dir().then_some(fallback)
}

/// `install_omp` with the real program already found, so a test needs no `omp` on PATH.
fn install_omp_with(paths: &Paths, exe: &Path, real: &Path) -> Result<usize> {
    install_binary(paths, exe)?;
    std::fs::create_dir_all(&paths.system_dir).with_context(|| format!("cannot create {} (run with sudo?)", paths.system_dir.display()))?;
    let shim = paths.managed_dir.join(OMP_SHIM);
    write_atomic(&shim, &crate::install::render_system_shim("omp", &paths.managed_dir.join(BINARY)))?;
    std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o644))?;
    let wrapper = paths.system_dir.join("omp");
    if let Ok(target) = std::fs::read_link(&wrapper) {
        std::fs::write(paths.managed_dir.join(OMP_LINK), std::os::unix::ffi::OsStrExt::as_bytes(target.as_os_str()))?;
    }
    let script = format!(
        "#!/bin/sh\n# Installed by Veilbridge: starts oh-my-pi with the Veilbridge plugin loaded.\nexec {} --extension {} \"$@\"\n",
        crate::sh_quote(real),
        crate::sh_quote(&shim)
    );
    write_atomic(&wrapper, &script)?;
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755))?;
    Ok(2)
}

pub fn uninstall_omp(paths: &Paths) -> Result<usize> {
    let mut removed = 0;
    for f in [paths.system_dir.join("omp"), paths.managed_dir.join(OMP_SHIM)] {
        if f.exists() {
            std::fs::remove_file(&f)?;
            removed += 1;
        }
    }
    // Put back the symlink the wrapper replaced, if there was one.
    let marker = paths.managed_dir.join(OMP_LINK);
    if let Ok(target) = std::fs::read_to_string(&marker) {
        std::os::unix::fs::symlink(target.trim(), paths.system_dir.join("omp"))?;
        std::fs::remove_file(&marker)?;
        removed += 1;
    }
    remove_program(paths, "omp");
    Ok(removed)
}

/// The first `name` on PATH that is not in `skip`.
fn find_real(skip: &Path, name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).filter(|d| d != skip).map(|d| d.join(name)).find(|f| f.is_file())
}

/// The policy file Veilbridge owns. Copilot loads `policy.d` in alphabetical order.
pub const COPILOT_POLICY: &str = "50-veilbridge.json";

pub fn uninstall_claude(paths: &Paths) -> Result<usize> {
    let file = paths.system_dir.join("managed-settings.d").join(CLAUDE_DROP_IN);
    let removed = if file.exists() { std::fs::remove_file(&file)?; crate::install::events_for("claude-code").len() } else { 0 };
    remove_program(paths, "claude-code");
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
    for (event, _) in crate::install::events_for("codex") {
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
        assert_eq!(install_codex(&p, Path::new("/bin/sh")).unwrap(), 3);
        let doc: DocumentMut = std::fs::read_to_string(p.requirements()).unwrap().parse().unwrap();
        assert_eq!(doc["features"]["hooks"].as_bool(), Some(true));
        assert_eq!(doc["features"]["fast_mode"].as_bool(), Some(false));
        assert!(doc["allowed_sandbox_modes"].is_array());
        assert_eq!(doc["hooks"]["managed_dir"].as_str(), Some(p.managed_dir.to_str().unwrap()));
        let cmd = doc["hooks"]["PostToolUse"][0]["hooks"][0]["command"].as_str().unwrap();
        assert_eq!(cmd, p.wrapper("codex").to_str().unwrap());
        assert_eq!(doc["hooks"]["PreToolUse"][0]["matcher"].as_str(), Some("*"));
        assert_eq!(doc["hooks"]["PreToolUse"][0]["hooks"][0]["onFailure"].as_str(), Some("block"));
        assert!(doc["hooks"]["UserPromptSubmit"][0].get("matcher").is_none());
        assert!(p.wrapper("codex").exists() && p.managed_dir.join(BINARY).exists());
    }

    #[test]
    fn opencode_gets_one_root_owned_plugin_listed_in_the_system_config() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        std::fs::create_dir_all(&p.system_dir).unwrap();
        std::fs::write(p.system_dir.join("opencode.json"), r#"{"model":"x","plugin":["other"]}"#).unwrap();
        assert_eq!(install_opencode(&p, Path::new("/bin/sh")).unwrap(), 2);
        install_opencode(&p, Path::new("/bin/sh")).unwrap();
        let root: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p.system_dir.join("opencode.json")).unwrap()).unwrap();
        let list = root["plugin"].as_array().unwrap();
        assert_eq!(list.len(), 2, "installing twice must not list it twice: {list:?}");
        assert_eq!(root["model"], "x");
        let js = std::fs::read_to_string(p.system_dir.join("plugins").join(OPENCODE_PLUGIN)).unwrap();
        assert!(js.contains(p.managed_dir.join(BINARY).to_str().unwrap()) && js.contains("VEILBRIDGE_HOME") && !js.contains("__HOME__"));
        assert_eq!(uninstall_opencode(&p).unwrap(), 2);
        let root: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p.system_dir.join("opencode.json")).unwrap()).unwrap();
        assert_eq!(root["plugin"], serde_json::json!(["other"]));
        assert!(!p.managed_dir.join(BINARY).exists());
    }

    #[test]
    fn omp_gets_a_wrapper_that_loads_the_plugin() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let real_omp = d.path().join("real-omp");
        std::fs::write(&real_omp, "#!/bin/sh\n").unwrap();
        assert_eq!(install_omp_with(&p, Path::new("/bin/sh"), &real_omp).unwrap(), 2);
        let w = std::fs::read_to_string(p.system_dir.join("omp")).unwrap();
        assert!(w.contains("--extension") && w.contains(OMP_SHIM) && w.contains("\"$@\"") && w.contains(&real_omp.display().to_string()), "{w}");
        assert!(!w.contains(p.system_dir.join("omp").to_str().unwrap()), "the wrapper must not run itself");
        assert_eq!(uninstall_omp(&p).unwrap(), 2);
        assert!(!p.system_dir.join("omp").exists());
    }

    #[test]
    fn an_earlier_omp_on_path_is_reported() {
        let d = tempfile::tempdir().unwrap();
        let wrapper_dir = d.path().join("system");
        std::fs::create_dir_all(&wrapper_dir).unwrap();
        let earlier = d.path().join("earlier");
        std::fs::create_dir_all(&earlier).unwrap();
        std::fs::write(earlier.join("omp"), "#!/bin/sh\n").unwrap();
        let path = |parts: &[&Path]| std::env::join_paths(parts.iter().map(|p| p.to_path_buf())).unwrap();
        // An earlier omp shadows the wrapper.
        assert_eq!(earlier_omp(&wrapper_dir, &path(&[&earlier, &wrapper_dir])), Some(earlier.join("omp")));
        // The wrapper first: nothing shadows it.
        assert_eq!(earlier_omp(&wrapper_dir, &path(&[&wrapper_dir, &earlier])), None);
        // The wrapper missing from PATH: the only omp still wins.
        assert_eq!(earlier_omp(&wrapper_dir, &path(&[&earlier])), Some(earlier.join("omp")));
        // Nothing anywhere.
        assert_eq!(earlier_omp(&wrapper_dir, &path(&[&wrapper_dir])), None);
    }

    #[test]
    fn omp_resolves_through_a_symlink_and_uninstall_puts_it_back() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        std::fs::create_dir_all(&p.system_dir).unwrap();
        let cli = d.path().join("cli.js");
        std::fs::write(&cli, "#!/usr/bin/env bun\n").unwrap();
        std::os::unix::fs::symlink(&cli, p.system_dir.join("omp")).unwrap();
        let resolved = resolve_real_omp(&p.system_dir).expect("the symlink resolves to the real program");
        assert_eq!(resolved, std::fs::canonicalize(&cli).unwrap());
        assert_eq!(install_omp_with(&p, Path::new("/bin/sh"), &resolved).unwrap(), 2);
        assert_eq!(std::fs::read_link(p.system_dir.join("omp")).ok(), None, "the wrapper replaced the symlink");
        assert_eq!(uninstall_omp(&p).unwrap(), 3, "wrapper, shim and restored symlink");
        assert_eq!(std::fs::read_link(p.system_dir.join("omp")).unwrap(), cli);
    }

    #[test]
    fn omp_resolves_through_our_own_wrapper_on_reinstall() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let real_omp = d.path().join("real-omp");
        std::fs::write(&real_omp, "#!/bin/sh\n").unwrap();
        install_omp_with(&p, Path::new("/bin/sh"), &real_omp).unwrap();
        // No other omp on PATH in this temp layout: resolution must parse the wrapper.
        let resolved = resolve_real_omp(&p.system_dir).expect("the wrapper names the real program");
        assert_eq!(resolved, real_omp);
    }

    #[test]
    fn integrity_sees_a_managed_omp_install_as_managed() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let real_omp = d.path().join("real-omp");
        std::fs::write(&real_omp, "#!/bin/sh\n").unwrap();
        install_omp_with(&p, Path::new("/bin/sh"), &real_omp).unwrap();
        // The tests mean a private folder; the umask must not decide the result.
        for dir in [&p.system_dir, &p.managed_dir] {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let w = crate::integrity::Where { config_dir: d.path().join("user"), paths: p, project: d.path().to_path_buf() };
        let v = crate::integrity::check("omp", &w);
        assert_eq!(v.layer, Some(crate::integrity::Layer::Managed));
        assert!(v.problems.is_empty(), "{:?}", v.problems);
    }

    #[test]
    fn installing_twice_changes_nothing_and_uninstall_leaves_the_rest() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        install_codex(&p, Path::new("/bin/sh")).unwrap();
        let once = std::fs::read_to_string(p.requirements()).unwrap();
        install_codex(&p, Path::new("/bin/sh")).unwrap();
        assert_eq!(std::fs::read_to_string(p.requirements()).unwrap(), once);
        assert_eq!(uninstall_codex(&p).unwrap(), 3);
        let doc: DocumentMut = std::fs::read_to_string(p.requirements()).unwrap().parse().unwrap();
        assert!(doc.get("hooks").and_then(|h| h.get("PreToolUse")).is_none());
        assert!(!p.wrapper("codex").exists());
    }

    #[test]
    fn the_wrapper_blocks_on_every_unclean_outcome() {
        use std::process::{Command, Stdio};
        let d = tempfile::tempdir().unwrap();
        let managed = d.path().join("m");
        std::fs::create_dir_all(&managed).unwrap();
        let wrapper = managed.join("codex-hook");
        std::fs::write(&wrapper, wrapper_script(&managed, "codex")).unwrap();
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let run = || {
            // A freshly written script can hit ETXTBSY for a moment on some filesystems.
            for _ in 0..20 {
                match Command::new(&wrapper).stdin(Stdio::null()).output() {
                    Ok(out) => return out.status.code(),
                    Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) => std::thread::sleep(std::time::Duration::from_millis(25)),
                    Err(e) => panic!("spawning the wrapper failed: {e}"),
                }
            }
            panic!("the wrapper stayed busy (ETXTBSY)");
        };
        // The program is missing.
        assert_eq!(run(), Some(2));
        for (script, expected) in [("exit 0", Some(0)), ("exit 2", Some(2)), ("exit 1", Some(2)), ("exit 127", Some(2)), ("kill -9 $$", Some(2))] {
            std::fs::write(managed.join(BINARY), format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(managed.join(BINARY), std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(run(), expected, "{script}");
        }
    }

    #[test]
    fn claude_gets_its_own_drop_in_file_and_leaves_the_rest_of_the_policy() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        std::fs::create_dir_all(&p.system_dir).unwrap();
        std::fs::write(p.system_dir.join("managed-settings.json"), "{\"model\":\"x\"}").unwrap();
        assert_eq!(install_claude(&p, Path::new("/bin/sh")).unwrap(), 4);
        assert_eq!(std::fs::read_to_string(p.system_dir.join("managed-settings.json")).unwrap(), "{\"model\":\"x\"}");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p.system_dir.join("managed-settings.d").join(CLAUDE_DROP_IN)).unwrap()).unwrap();
        let hook = &v["hooks"]["PreToolUse"][0]["hooks"][0];
        assert_eq!(hook["onFailure"], "block");
        assert_eq!(hook["command"].as_str().unwrap(), p.wrapper("claude-code").to_str().unwrap());
        assert_eq!(v["hooks"]["PreToolUse"][0]["matcher"], "*");
        // Both agents share one program; removing one keeps it for the other.
        install_codex(&p, Path::new("/bin/sh")).unwrap();
        assert_eq!(uninstall_claude(&p).unwrap(), 4);
        assert!(p.managed_dir.join(BINARY).exists() && p.wrapper("codex").exists());
        assert!(!p.wrapper("claude-code").exists());
        uninstall_codex(&p).unwrap();
        assert!(!p.managed_dir.join(BINARY).exists());
    }

    #[test]
    fn gemini_system_settings_carry_the_hooks_and_pin_them_on() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        std::fs::create_dir_all(&p.system_dir).unwrap();
        std::fs::write(p.system_dir.join("settings.json"), r#"{"model":{"name":"x"},"hooksConfig":{"enabled":false,"notifications":true}}"#).unwrap();
        assert_eq!(install_gemini(&p, Path::new("/bin/sh")).unwrap(), 4);
        install_gemini(&p, Path::new("/bin/sh")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p.system_dir.join("settings.json")).unwrap()).unwrap();
        assert_eq!(v["hooksConfig"]["enabled"], true);
        assert_eq!(v["hooksConfig"]["notifications"], true);
        assert_eq!(v["model"]["name"], "x");
        assert_eq!(v["hooks"]["BeforeModel"].as_array().unwrap().len(), 1, "installing twice must not duplicate");
        assert!(v["hooks"]["BeforeModel"][0]["hooks"][0]["command"].as_str().unwrap().ends_with(" BeforeModel"), "{v}");
        assert_eq!(v["hooks"]["BeforeTool"][0]["matcher"], ".*");
        assert_eq!(uninstall_gemini(&p).unwrap(), 4);
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p.system_dir.join("settings.json")).unwrap()).unwrap();
        assert!(v.get("hooks").is_none_or(|h| h.get("BeforeTool").is_none()));
        assert_eq!(v["model"]["name"], "x");
    }

    #[test]
    fn the_gemini_wrapper_turns_a_failed_hook_into_a_block() {
        use std::process::{Command, Stdio};
        let d = tempfile::tempdir().unwrap();
        let managed = d.path().join("m");
        std::fs::create_dir_all(&managed).unwrap();
        let wrapper = managed.join("gemini-cli-hook");
        std::fs::write(&wrapper, wrapper_script(&managed, "gemini-cli")).unwrap();
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let run = |event: &str| {
            // A freshly written script can hit ETXTBSY for a moment on some filesystems.
            for _ in 0..20 {
                match Command::new(&wrapper).arg(event).stdin(Stdio::null()).output() {
                    Ok(o) => return o,
                    Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) => std::thread::sleep(std::time::Duration::from_millis(25)),
                    Err(e) => panic!("spawning the wrapper failed: {e}"),
                }
            }
            panic!("the wrapper stayed busy (ETXTBSY)");
        };
        // The program is missing: still a block, not a warning the agent would ignore.
        for (event, decision) in [("BeforeAgent", "block"), ("BeforeTool", "deny"), ("BeforeModel", "deny")] {
            let o = run(event);
            assert_eq!(o.status.code(), Some(0), "{event}");
            let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
            assert_eq!(v["decision"], decision, "{event}: {v}");
        }
        // An abnormal exit from the hook is answered the same way.
        std::fs::write(managed.join(BINARY), "#!/bin/sh\nexit 1\n").unwrap();
        std::fs::set_permissions(managed.join(BINARY), std::fs::Permissions::from_mode(0o755)).unwrap();
        let o = run("BeforeTool");
        assert_eq!(o.status.code(), Some(0));
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&o.stdout).unwrap()["decision"], "deny");
    }

    #[test]
    fn the_table_routes_managed_installs_and_uninstalls() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        std::fs::create_dir_all(&p.system_dir).unwrap();
        for agent in ["copilot-cli", "cursor"] {
            assert!(install(agent, &p, Path::new("/bin/sh")).unwrap() > 0, "{agent}");
            assert!(uninstall(agent, &p).unwrap() > 0, "{agent}");
        }
        assert!(install("fish", &p, Path::new("/bin/sh")).is_err());
        assert!(uninstall("fish", &p).is_err());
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
