//! Installing and removing the Claude Code hooks in its `settings.json`.
//!
//! The installer merges: it adds Veilbridge's three hook entries and leaves every other
//! setting and hook as it was. It is idempotent (running it twice changes nothing), keeps
//! a one-time backup of the original file, and refuses to touch a settings file that is
//! not valid JSON rather than guess.

use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

/// The events an agent's hook handles, and the tool-name matcher each takes, if any.
pub fn events_for(agent: &str) -> Vec<(&'static str, Option<&'static str>)> {
    crate::agents::spec(agent).map(|spec| spec.hook_events.iter().map(|e| (e.name, e.matcher)).collect()).unwrap_or_default()
}

/// A hook command always ends `hook <agent>`, which is how the installer recognizes its own entries.
fn marker(agent: &str) -> String {
    format!("hook {agent}")
}

/// Seconds Claude Code waits for the hook. Well above the hook's own two-second limit on
/// each daemon call, so the hook always answers before Claude Code gives up on it.
const HOOK_TIMEOUT_SECS: u64 = 10;

/// Add Veilbridge's hooks to the settings file at `settings`, creating it if needed.
/// Returns the number of events now hooked.
#[cfg(test)]
pub fn install(settings: &Path, exe: &Path, home: &Path) -> Result<usize> {
    install_for("claude-code", settings, exe, home)
}

/// Add the hooks for `agent`. Codex reads the same file layout as Claude Code.
pub fn install_for(agent: &str, settings: &Path, exe: &Path, home: &Path) -> Result<usize> {
    use crate::agents::HookKind;
    let Some(spec) = crate::agents::spec(agent) else { bail!("hooks for {agent:?} are not supported") };
    match spec.hook_kind {
        HookKind::CopilotFile => return install_copilot(settings, exe, home),
        HookKind::Plugin => return install_shim(agent, settings, exe, home),
        HookKind::CursorFile => {
            let commands = events_for(agent).into_iter().map(|(e, _)| (e, format!("{} --home {} hook cursor {e}", quote(exe), quote(home)))).collect::<Vec<_>>();
            return merge_cursor_hooks(settings, &commands, "hook cursor ");
        }
        HookKind::JsonGroups | HookKind::GeminiGroups => {}
    }
    let marker = marker(agent);
    let mut root = read_settings(settings)?;
    if settings.exists() {
        let backup = settings.with_extension("json.veilbridge-backup");
        if !backup.exists() {
            std::fs::copy(settings, &backup).with_context(|| format!("cannot back up {}", settings.display()))?;
        }
    }
    let command = format!("{} --home {} {marker}", quote(exe), quote(home));
    let hooks = root.as_object_mut().expect("checked to be an object").entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().context("\"hooks\" in the settings file is not an object")?;
    let events = events_for(agent);
    for (event, matcher) in &events {
        let groups = hooks.entry(*event).or_insert_with(|| json!([]));
        let groups = groups.as_array_mut().with_context(|| format!("hooks.{event} in the settings file is not a list"))?;
        groups.retain(|g| !is_ours(g, &marker));
        let hook = if spec.hook_kind == HookKind::GeminiGroups {
            // Gemini CLI counts the timeout in milliseconds and has no failure setting; a
            // failed hook is a warning there, so the hook itself never fails (see run_hook).
            json!({ "name": "veilbridge", "type": "command", "command": command, "timeout": HOOK_TIMEOUT_SECS * 1000 })
        } else {
            json!({ "type": "command", "command": command, "timeout": HOOK_TIMEOUT_SECS, "onFailure": "block" })
        };
        let mut group = json!({ "hooks": [hook] });
        if let Some(m) = matcher {
            group["matcher"] = json!(m);
        }
        groups.push(group);
    }
    write_settings(settings, &root)?;
    Ok(events.len())
}

/// Copilot CLI reads every `*.json` file in its hooks folder, so Veilbridge writes a file of
/// its own and never edits the user's. Each event's command names the event, because
/// Copilot's payloads do not.
fn install_copilot(file: &Path, exe: &Path, home: &Path) -> Result<usize> {
    let events = events_for("copilot-cli");
    let mut hooks = serde_json::Map::new();
    for (event, _) in &events {
        let command = format!("{} --home {} hook copilot-cli {event}", quote(exe), quote(home));
        hooks.insert((*event).into(), json!([{ "type": "command", "bash": command, "timeoutSec": HOOK_TIMEOUT_SECS }]));
    }
    write_settings(file, &json!({ "version": 1, "hooks": hooks }))?;
    Ok(events.len())
}

/// Cursor's hook files list hook definitions straight under each event (no groups), and the
/// same file holds the user's own hooks, so entries are merged in by command.
pub fn merge_cursor_hooks(file: &Path, commands: &[(&str, String)], ours: &str) -> Result<usize> {
    let mut root = read_settings(file)?;
    if file.exists() {
        let backup = file.with_extension("json.veilbridge-backup");
        if !backup.exists() {
            std::fs::copy(file, &backup).with_context(|| format!("cannot back up {}", file.display()))?;
        }
    }
    root.as_object_mut().expect("checked to be an object").entry("version").or_insert_with(|| json!(1));
    let hooks = root.as_object_mut().expect("object").entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().context("\"hooks\" in the hooks file is not an object")?;
    for (event, command) in commands {
        let list = hooks.entry(*event).or_insert_with(|| json!([]));
        let list = list.as_array_mut().with_context(|| format!("hooks.{event} is not a list"))?;
        list.retain(|d| !d["command"].as_str().is_some_and(|c| c.contains(ours)));
        // failClosed: if the hook crashes or times out, Cursor blocks instead of letting it through.
        list.push(json!({ "command": command, "failClosed": true, "timeout": HOOK_TIMEOUT_SECS }));
    }
    write_settings(file, &root)?;
    Ok(commands.len())
}

pub fn remove_cursor_hooks(file: &Path, ours: &str, cleanup: bool) -> Result<usize> {
    if !file.exists() {
        return Ok(0);
    }
    let mut root = read_settings(file)?;
    let mut removed = 0;
    if let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) {
        for list in hooks.values_mut().filter_map(Value::as_array_mut) {
            let before = list.len();
            list.retain(|d| !d["command"].as_str().is_some_and(|c| c.contains(ours)));
            removed += before - list.len();
        }
        hooks.retain(|_, v| v.as_array().is_none_or(|a| !a.is_empty()));
    }
    if removed > 0 && cleanup {
        let backup = file.with_extension("json.veilbridge-backup");
        let original = std::fs::read_to_string(&backup).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
        if let Some(root) = root.as_object_mut() {
            // Tidy up: an empty hooks object goes.
            if root.get("hooks").and_then(Value::as_object).is_some_and(|h| h.is_empty()) {
                root.remove("hooks");
            }
            // The install added "version" to a file that had none; put the original back exactly.
            if let Some(original) = &original {
                let mut without_version = root.clone();
                if without_version.get("version") == Some(&json!(1)) && original.get("version").is_none() {
                    without_version.remove("version");
                }
                if Value::Object(without_version) == *original {
                    write_settings(file, original)?;
                    let _ = std::fs::remove_file(&backup);
                    return Ok(removed);
                }
            }
            if root.is_empty() || (root.len() == 1 && root.contains_key("version")) {
                std::fs::remove_file(file)?;
                let _ = std::fs::remove_file(&backup);
                return Ok(removed);
            }
        }
        let _ = std::fs::remove_file(&backup);
    }
    write_settings(file, &root)?;
    Ok(removed)
}

/// The JavaScript shim for OpenCode or oh-my-pi, with the paths filled in.
pub fn render_shim(agent: &str, exe: &Path, home: &Path) -> String {
    let template = shim_template(agent);
    let literal = |p: &Path| serde_json::to_string(&p.display().to_string()).expect("a path serializes");
    template.replace("__VEILBRIDGE__", &literal(exe)).replace("__HOME__", &literal(home))
}

/// The plugin script an agent loads: oh-my-pi's has its own event names.
pub fn shim_template(agent: &str) -> &'static str {
    match crate::agents::spec(agent).and_then(|s| s.plugin) {
        Some(crate::agents::PluginKind::Omp) => include_str!("shims/omp.js"),
        _ => include_str!("shims/opencode.js"),
    }
}

/// The plugin for a system-wide install. It is shared by every user, so it finds the daemon
/// of whoever runs the agent: `$VEILBRIDGE_HOME`, else `~/.veilbridge`.
pub fn render_system_shim(agent: &str, program: &Path) -> String {
    let template = shim_template(agent);
    let literal = serde_json::to_string(&program.display().to_string()).expect("a path serializes");
    template.replace("__VEILBRIDGE__", &literal).replace("__HOME__", r#"(process.env.VEILBRIDGE_HOME || (process.env.HOME || "") + "/.veilbridge")"#)
}

/// OpenCode and oh-my-pi load every script in a plugins folder, so Veilbridge writes one of
/// its own and never edits the user's.
fn install_shim(agent: &str, file: &Path, exe: &Path, home: &Path) -> Result<usize> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let tmp = file.with_extension("js.veilbridge-tmp");
    std::fs::write(&tmp, render_shim(agent, exe, home)).with_context(|| format!("cannot write {}", tmp.display()))?;
    std::fs::rename(&tmp, file).with_context(|| format!("cannot replace {}", file.display()))?;
    // OpenCode 1.x reads `plugin/`, 2.x reads `plugins/`; the one file serves both.
    if let Some(v2) = opencode_v2_path(agent, file) {
        if let Some(dir) = v2.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        }
        std::fs::copy(file, &v2).with_context(|| format!("cannot write {}", v2.display()))?;
    }
    Ok(1)
}

/// Where OpenCode 2.x looks for the plugin that 1.x finds at `file`.
pub fn opencode_v2_path(agent: &str, file: &Path) -> Option<std::path::PathBuf> {
    (agent == "opencode").then(|| file.parent().and_then(Path::parent).map(|p| p.join("plugins").join("veilbridge.js"))).flatten()
}

/// Remove Veilbridge's hook entries, leaving everything else. Returns how many were removed.
#[cfg(test)]
pub fn uninstall(settings: &Path) -> Result<usize> {
    uninstall_for("claude-code", settings, true)
}

pub fn uninstall_for(agent: &str, settings: &Path, cleanup: bool) -> Result<usize> {
    use crate::agents::HookKind;
    let Some(spec) = crate::agents::spec(agent) else { bail!("hooks for {agent:?} are not supported") };
    if spec.hook_kind == HookKind::CursorFile {
        return remove_cursor_hooks(settings, "hook cursor ", cleanup);
    }
    if let Some(v2) = opencode_v2_path(agent, settings) {
        let _ = std::fs::remove_file(v2);
    }
    if spec.hook_kind == HookKind::CopilotFile || spec.hook_kind == HookKind::Plugin {
        // The file holds nothing but our hooks, so removing it removes exactly them.
        return Ok(if settings.exists() { std::fs::remove_file(settings)?; events_for(agent).len() } else { 0 });
    }
    let marker = marker(agent);
    if !settings.exists() {
        return Ok(0);
    }
    let mut root = read_settings(settings)?;
    let mut removed = 0;
    if let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) {
        for (event, _) in events_for(agent) {
            if let Some(groups) = hooks.get_mut(event).and_then(Value::as_array_mut) {
                let before = groups.len();
                groups.retain(|g| !is_ours(g, &marker));
                removed += before - groups.len();
            }
        }
        // Tidy up: an event with no hooks left, and an empty hooks object, are removed.
        hooks.retain(|_, v| v.as_array().is_none_or(|a| !a.is_empty()));
    }
    if root.get("hooks").and_then(Value::as_object).is_some_and(|h| h.is_empty()) {
        root.as_object_mut().expect("object").remove("hooks");
    }
    if removed == 0 {
        // Nothing of ours was in the file: leave it exactly as it is.
        return Ok(0);
    }
    if cleanup {
        if root.as_object().is_some_and(|m| m.is_empty()) {
            // Nothing of the user's was in the file, so there is nothing left to keep.
            std::fs::remove_file(settings)?;
        } else {
            write_settings(settings, &root)?;
        }
        // The backup exists only for our edits; with them gone it is our leftover too.
        let _ = std::fs::remove_file(settings.with_extension("json.veilbridge-backup"));
    } else {
        write_settings(settings, &root)?;
    }
    Ok(removed)
}

fn is_ours(group: &Value, marker: &str) -> bool {
    group
        .get("hooks")
        .and_then(Value::as_array)
        .is_some_and(|hs| hs.iter().any(|h| h.get("command").and_then(Value::as_str).is_some_and(|c| c.trim_end().ends_with(marker))))
}

fn read_settings(path: &Path) -> Result<Value> {
    if !path.exists() {
        return Ok(json!({}));
    }
    let text = std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    let v: Value = serde_json::from_str(&text).with_context(|| format!("{} is not valid JSON, so it was left untouched", path.display()))?;
    if !v.is_object() {
        bail!("{} does not hold a JSON object, so it was left untouched", path.display());
    }
    Ok(v)
}

/// Write through a temporary file and rename, so a crash never leaves half a settings file.
fn write_settings(path: &Path, value: &Value) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let tmp = path.with_extension("json.veilbridge-tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(value)? + "\n").with_context(|| format!("cannot write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("cannot replace {}", path.display()))?;
    Ok(())
}

/// Single-quote a path for the shell the hook command runs in.
fn quote(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "'\\''"))
}

/// Add a server under `path` (for example `["mcpServers"]`) in a JSON file, keeping everything
/// else. Gemini CLI, Cursor, oh-my-pi, Copilot CLI and OpenCode all keep a map of servers in one.
pub fn install_mcp_json(file: &Path, path: &[&str], entry: Value) -> Result<()> {
    let mut root = read_settings(file)?;
    let mut node = root.as_object_mut().expect("checked to be an object");
    for key in path {
        node = node.entry(*key).or_insert_with(|| json!({})).as_object_mut().with_context(|| format!("\"{key}\" in {} is not an object", file.display()))?;
    }
    node.insert(MCP_NAME.into(), entry);
    write_settings(file, &root)
}

pub fn uninstall_mcp_json(file: &Path, path: &[&str]) -> Result<bool> {
    if !file.exists() {
        return Ok(false);
    }
    let mut root = read_settings(file)?;
    let mut node = Some(&mut root);
    for key in path {
        node = node.and_then(|n| n.get_mut(*key));
    }
    let removed = node.and_then(Value::as_object_mut).is_some_and(|m| m.remove(MCP_NAME).is_some());
    if removed {
        prune_empty_maps(&mut root, path);
        if root.as_object().is_some_and(|m| m.is_empty()) {
            // The install created this file; with its last server gone there is nothing to keep.
            std::fs::remove_file(file)?;
        } else {
            write_settings(file, &root)?;
        }
    }
    Ok(removed)
}

/// Drop the parent maps along `path` once they are empty, so removing the last server
/// leaves no `{"mcp": {}}` behind.
fn prune_empty_maps(root: &mut Value, path: &[&str]) {
    let Some((first, rest)) = path.split_first() else { return };
    let Some(obj) = root.as_object_mut() else { return };
    if let Some(child) = obj.get_mut(*first) {
        prune_empty_maps(child, rest);
    }
    if obj.get(*first).is_some_and(|c| c.as_object().is_some_and(|m| m.is_empty())) {
        obj.remove(*first);
    }
}

/// Where in a JSON config file the server map lives for `agent` (OpenCode's layout
/// depends on its major version).
pub fn mcp_json_path(agent: &str, opencode_major: u32) -> Option<Vec<&'static str>> {
    use crate::agents::McpKind;
    match agent {
        // VS Code's own MCP file keeps servers under `servers`.
        "vscode" => return Some(vec!["servers"]),
        "claude-desktop" => return Some(vec!["mcpServers"]),
        _ => {}
    }
    let spec = crate::agents::spec(agent)?;
    match spec.mcp.kind {
        // OpenCode 1.x keeps servers directly under `mcp`; 2.x under `mcp.servers`.
        McpKind::OpencodeJson if opencode_major >= 2 => Some(vec!["mcp", "servers"]),
        McpKind::OpencodeJson | McpKind::Json => Some(spec.mcp.path.to_vec()),
        McpKind::ClaudeJson | McpKind::CodexToml => None,
    }
}

/// What each agent wants for a local server, and where in its file the map is.
pub fn mcp_shape(agent: &str, opencode_major: u32, exe: &Path, home: &Path) -> Option<(Vec<&'static str>, Value)> {
    use crate::agents::McpEntry;
    let path = mcp_json_path(agent, opencode_major)?;
    let args = json!(["--home", home.display().to_string(), "serve", "mcp"]);
    let command = exe.display().to_string();
    let entry = match agent {
        "claude-desktop" => json!({ "command": command, "args": args }),
        "vscode" => json!({ "type": "stdio", "command": command, "args": args }),
        _ => match crate::agents::spec(agent)?.mcp.entry {
            McpEntry::Stdio => json!({ "command": command, "args": args }),
            McpEntry::CopilotLocal => json!({ "type": "local", "command": command, "args": args, "tools": ["*"] }),
            McpEntry::OpencodeLocal if opencode_major >= 2 => json!({ "type": "local", "command": [command, "--home", home.display().to_string(), "serve", "mcp"] }),
            McpEntry::OpencodeLocal => json!({ "type": "local", "command": [command, "--home", home.display().to_string(), "serve", "mcp"], "enabled": true }),
            McpEntry::ClaudeStdio => return None,
        },
    };
    Some((path, entry))
}

/// Whether the JSON file at `file` registers the Veilbridge server under `path`.
/// A missing or unparsable file is not a registration.
pub fn mcp_registered_json(file: &Path, path: &[&str]) -> bool {
    let Ok(root) = read_settings(file) else { return false };
    let mut node = Some(&root);
    for key in path {
        node = node.and_then(|n| n.get(*key));
    }
    node.and_then(Value::as_object).is_some_and(|servers| servers.contains_key(MCP_NAME))
}

/// Whether Codex's `config.toml` has a `[mcp_servers.veilbridge]` table.
pub fn mcp_registered_codex(config: &Path) -> bool {
    std::fs::read_to_string(config)
        .ok()
        .and_then(|text| text.parse::<toml_edit::DocumentMut>().ok())
        .is_some_and(|doc| doc.get("mcp_servers").and_then(|s| s.as_table()).is_some_and(|t| t.contains_key(MCP_NAME)))
}

/// The name the MCP server is registered under.
const MCP_NAME: &str = "veilbridge";

/// Register `veilbridge serve mcp` as an MCP server for Claude Code, in the JSON file that holds its
/// user-scope servers (`~/.claude.json`, or `.claude.json` in `CLAUDE_CONFIG_DIR`).
pub fn install_mcp_claude(file: &Path, exe: &Path, home: &Path) -> Result<()> {
    let mut root = read_settings(file)?;
    let servers = root.as_object_mut().expect("checked to be an object").entry("mcpServers").or_insert_with(|| json!({}));
    let servers = servers.as_object_mut().context("\"mcpServers\" is not an object")?;
    servers.insert(MCP_NAME.into(), json!({ "type": "stdio", "command": exe.display().to_string(), "args": ["--home", home.display().to_string(), "serve", "mcp"], "env": {} }));
    write_settings(file, &root)
}

pub fn uninstall_mcp_claude(file: &Path) -> Result<bool> {
    if !file.exists() {
        return Ok(false);
    }
    let mut root = read_settings(file)?;
    let removed = root.get_mut("mcpServers").and_then(Value::as_object_mut).is_some_and(|s| s.remove(MCP_NAME).is_some());
    if removed {
        prune_empty_maps(&mut root, &["mcpServers"]);
        if root.as_object().is_some_and(|m| m.is_empty()) {
            // The install created this file; with its last server gone there is nothing to keep.
            std::fs::remove_file(file)?;
        } else {
            write_settings(file, &root)?;
        }
    }
    Ok(removed)
}

/// Register `veilbridge serve mcp` for Codex under `[mcp_servers.veilbridge]` in `config.toml`.
pub fn install_mcp_codex(config: &Path, exe: &Path, home: &Path) -> Result<()> {
    use toml_edit::{Array, DocumentMut, Item, Table, value};
    let text = if config.exists() { std::fs::read_to_string(config)? } else { String::new() };
    let mut doc: DocumentMut = text.parse().with_context(|| format!("{} is not valid TOML, so it was left untouched", config.display()))?;
    let servers = doc.as_table_mut().entry("mcp_servers").or_insert_with(|| Item::Table(Table::new()));
    let servers = servers.as_table_mut().context("`mcp_servers` is not a table")?;
    servers.set_implicit(true);
    let mut entry = Table::new();
    entry["command"] = value(exe.display().to_string());
    let mut args = Array::new();
    for a in ["--home", &home.display().to_string(), "serve", "mcp"] {
        args.push(a);
    }
    entry["args"] = value(args);
    servers.insert(MCP_NAME, Item::Table(entry));
    if let Some(dir) = config.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = config.with_extension("toml.veilbridge-tmp");
    std::fs::write(&tmp, doc.to_string())?;
    std::fs::rename(&tmp, config)?;
    Ok(())
}

pub fn uninstall_mcp_codex(config: &Path) -> Result<bool> {
    use toml_edit::DocumentMut;
    if !config.exists() {
        return Ok(false);
    }
    let mut doc: DocumentMut = std::fs::read_to_string(config)?.parse().with_context(|| format!("{} is not valid TOML", config.display()))?;
    let removed = doc.get_mut("mcp_servers").and_then(|s| s.as_table_mut()).is_some_and(|t| t.remove(MCP_NAME).is_some());
    if removed {
        std::fs::write(config, doc.to_string())?;
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("cfg").join("settings.json");
        (dir, settings)
    }

    fn read(p: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    }

    #[test]
    fn a_fresh_install_hooks_the_four_events() {
        let (_d, settings) = paths();
        assert_eq!(install(&settings, Path::new("/usr/bin/veilbridge"), Path::new("/home/u/.veilbridge")).unwrap(), 4);
        let v = read(&settings);
        for (event, matcher) in [("UserPromptSubmit", false), ("PreToolUse", true), ("PostToolUse", true), ("MessageDisplay", false)] {
            let group = &v["hooks"][event][0];
            assert_eq!(group.get("matcher").is_some(), matcher, "{event}");
            let hook = &group["hooks"][0];
            assert_eq!(hook["type"], "command");
            assert_eq!(hook["command"], "'/usr/bin/veilbridge' --home '/home/u/.veilbridge' hook claude-code");
            assert_eq!(hook["timeout"], HOOK_TIMEOUT_SECS);
        }
    }

    #[test]
    fn installing_twice_changes_nothing_and_other_settings_and_hooks_survive() {
        let (_d, settings) = paths();
        std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
        std::fs::write(
            &settings,
            r#"{"model":"opus","permissions":{"allow":["Bash(ls)"]},"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"/my/lint.sh"}]}],"Stop":[{"hooks":[{"type":"command","command":"/my/done.sh"}]}]}}"#,
        )
        .unwrap();
        install(&settings, Path::new("/v/veilbridge"), Path::new("/h")).unwrap();
        let once = read(&settings);
        install(&settings, Path::new("/v/veilbridge"), Path::new("/h")).unwrap();
        assert_eq!(read(&settings), once, "idempotent");
        assert_eq!(once["model"], "opus");
        assert_eq!(once["permissions"]["allow"][0], "Bash(ls)");
        assert_eq!(once["hooks"]["Stop"][0]["hooks"][0]["command"], "/my/done.sh");
        let pre = once["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(pre.len(), 2, "the user's own hook is kept beside ours");
        assert!(pre.iter().any(|g| g["hooks"][0]["command"] == "/my/lint.sh"));
    }

    #[test]
    fn the_original_is_backed_up_once_and_never_overwritten() {
        let (_d, settings) = paths();
        std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
        std::fs::write(&settings, "{\"model\":\"original\"}").unwrap();
        install(&settings, Path::new("/v"), Path::new("/h")).unwrap();
        install(&settings, Path::new("/v"), Path::new("/h")).unwrap();
        let backup = settings.with_extension("json.veilbridge-backup");
        assert_eq!(std::fs::read_to_string(backup).unwrap(), "{\"model\":\"original\"}", "the second install did not replace the backup");
    }

    #[test]
    fn uninstall_removes_the_backup_it_made() {
        let (_d, settings) = paths();
        std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
        std::fs::write(&settings, r#"{"model":"original"}"#).unwrap();
        install(&settings, Path::new("/v"), Path::new("/h")).unwrap();
        let backup = settings.with_extension("json.veilbridge-backup");
        assert!(backup.exists());
        uninstall(&settings).unwrap();
        assert!(settings.exists(), "the user's content stays");
        assert!(!backup.exists(), "the backup goes with the uninstall");
    }

    #[test]
    fn cursor_uninstall_takes_the_shell_it_created_with_it() {
        let (_d, file) = paths();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        merge_cursor_hooks(&file, &[("beforeShellExecution", "vb cursor-hook beforeShellExecution".to_string())], "cursor-hook ").unwrap();
        assert!(file.exists());
        assert!(remove_cursor_hooks(&file, "cursor-hook ", true).unwrap() > 0);
        assert!(!file.exists(), "the version-only file the install made is removed");
        // A user's own hooks stay, and so does the file.
        std::fs::write(&file, r#"{"hooks":{"beforeShellExecution":[{"command":"/my/lint.sh"}]},"version":1}"#).unwrap();
        merge_cursor_hooks(&file, &[("beforeShellExecution", "vb cursor-hook beforeShellExecution".to_string())], "cursor-hook ").unwrap();
        assert!(remove_cursor_hooks(&file, "cursor-hook ", true).unwrap() > 0);
        assert!(file.exists());
        assert_eq!(read(&file)["hooks"]["beforeShellExecution"][0]["command"], "/my/lint.sh");
    }

    #[test]
    fn uninstall_removes_only_our_entries_and_tidies_up() {
        let (_d, settings) = paths();
        std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
        std::fs::write(&settings, r#"{"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"/my/lint.sh"}]}]},"model":"x"}"#).unwrap();
        install(&settings, Path::new("/v"), Path::new("/h")).unwrap();
        assert_eq!(uninstall(&settings).unwrap(), 4);
        let v = read(&settings);
        assert_eq!(v["hooks"]["PreToolUse"].as_array().unwrap().len(), 1);
        assert_eq!(v["hooks"]["PreToolUse"][0]["hooks"][0]["command"], "/my/lint.sh");
        assert!(v["hooks"].get("UserPromptSubmit").is_none() && v["hooks"].get("PostToolUse").is_none() && v["hooks"].get("MessageDisplay").is_none());
        assert_eq!(v["model"], "x");

        // With nothing else hooked, the whole hooks object goes - and the file, since
        // nothing of the user's was in it.
        let (_d2, s2) = paths();
        install(&s2, Path::new("/v"), Path::new("/h")).unwrap();
        uninstall(&s2).unwrap();
        assert!(!s2.exists(), "the install-created file goes with its last hook");
        assert_eq!(uninstall(&s2).unwrap(), 0);
        assert_eq!(uninstall(Path::new("/no/such/file.json")).unwrap(), 0);
    }

    #[test]
    fn a_settings_file_that_is_not_json_is_left_untouched() {
        let (_d, settings) = paths();
        std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
        for text in ["{not json", "[1,2]", "\"string\""] {
            std::fs::write(&settings, text).unwrap();
            assert!(install(&settings, Path::new("/v"), Path::new("/h")).is_err());
            assert_eq!(std::fs::read_to_string(&settings).unwrap(), text, "untouched");
        }
        std::fs::write(&settings, r#"{"hooks":{"PreToolUse":"oops"}}"#).unwrap();
        assert!(install(&settings, Path::new("/v"), Path::new("/h")).is_err());
    }

    #[test]
    fn claude_mcp_removal_leaves_no_empty_map_or_file() {
        let (_d, file) = paths();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        install_mcp_claude(&file, Path::new("/v"), Path::new("/h")).unwrap();
        assert!(uninstall_mcp_claude(&file).unwrap());
        assert!(!file.exists(), "the file is removed with its last server");
        // A file with other servers keeps them, and loses the empty map only.
        write_settings(&file, &json!({"mcpServers":{"other":{"command":"/x"}},"projects":{"/p":{}}})).unwrap();
        assert!(!uninstall_mcp_claude(&file).unwrap());
        assert_eq!(read(&file), json!({"mcpServers":{"other":{"command":"/x"}},"projects":{"/p":{}}}));
        install_mcp_claude(&file, Path::new("/v"), Path::new("/h")).unwrap();
        assert!(uninstall_mcp_claude(&file).unwrap());
        assert_eq!(read(&file), json!({"mcpServers":{"other":{"command":"/x"}},"projects":{"/p":{}}}));
    }

    #[test]
    fn removing_the_last_mcp_server_leaves_the_file_as_it_was() {
        let (_d, file) = paths();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        // A server beside ours: only ours goes, and the parent map stays.
        write_settings(&file, &json!({"mcp":{"veilbridge":{"command":"/v"},"other":{"command":"/x"}},"model":"y"})).unwrap();
        assert!(uninstall_mcp_json(&file, &["mcp"]).unwrap());
        assert_eq!(read(&file), json!({"mcp":{"other":{"command":"/x"}},"model":"y"}));
        // The last server: the empty maps go, and so does the file the install created.
        write_settings(&file, &json!({"mcp":{"veilbridge":{"command":"/v"}}})).unwrap();
        assert!(uninstall_mcp_json(&file, &["mcp"]).unwrap());
        assert!(!file.exists(), "the file is removed with its last server");
        assert!(!uninstall_mcp_json(&file, &["mcp"]).unwrap());
    }

    #[test]
    fn opencode_mcp_layout_follows_the_installed_major() {
        let exe = Path::new("/usr/bin/veilbridge");
        let home = Path::new("/home/u/.veilbridge");
        let (path, entry) = mcp_shape("opencode", 1, exe, home).unwrap();
        assert_eq!(path, vec!["mcp"], "1.x keeps servers directly under `mcp`");
        assert_eq!(entry["type"], "local");
        assert_eq!(entry["enabled"], true);
        let (path, entry) = mcp_shape("opencode", 2, exe, home).unwrap();
        assert_eq!(path, vec!["mcp", "servers"], "2.x keeps them under `mcp.servers`");
        assert!(entry.get("enabled").is_none());
        assert_eq!(entry["command"][0], "/usr/bin/veilbridge");
    }

    #[test]
    fn mcp_presence_reads_registrations_without_writing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mcp.json");
        assert!(!mcp_registered_json(&file, &["mcpServers"]), "a missing file is not a registration");
        install_mcp_json(&file, &["mcpServers"], json!({ "command": "/v" })).unwrap();
        assert!(mcp_registered_json(&file, &["mcpServers"]));
        assert!(!mcp_registered_json(&file, &["mcp"]), "the path must match");
        let before = std::fs::read_to_string(&file).unwrap();
        assert!(mcp_registered_json(&file, &["mcpServers"]));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before, "checking writes nothing");
        uninstall_mcp_json(&file, &["mcpServers"]).unwrap();
        assert!(!mcp_registered_json(&file, &["mcpServers"]));
        std::fs::write(&file, "{not json").unwrap();
        assert!(!mcp_registered_json(&file, &["mcpServers"]), "an unparsable file is not a registration");

        let toml = dir.path().join("config.toml");
        assert!(!mcp_registered_codex(&toml));
        install_mcp_codex(&toml, Path::new("/v"), Path::new("/h")).unwrap();
        assert!(mcp_registered_codex(&toml));
        uninstall_mcp_codex(&toml).unwrap();
        assert!(!mcp_registered_codex(&toml));
    }

    #[test]
    fn paths_with_quotes_and_spaces_are_quoted_safely() {
        assert_eq!(quote(Path::new("/a b/it's")), "'/a b/it'\\''s'");
    }
}
