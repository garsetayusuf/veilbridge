//! Checking that an agent's Veilbridge hooks are installed, intact and not switched off.
//!
//! This is stateless: it works out what a correct installation looks like and compares the
//! files on disk with it, so it needs no manifest that could itself go stale or be edited.
//! It runs before a launch, and again every few seconds while the agent runs.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::managed::{self, Paths};

/// Where an agent's hooks are installed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Layer {
    /// System policy that the user and the agent cannot edit or turn off (when root owns it).
    Managed,
    /// The user's own settings folder: the agent can edit it.
    User,
}

#[derive(Debug)]
pub struct Verdict {
    pub layer: Option<Layer>,
    pub problems: Vec<String>,
}

impl Verdict {
    pub fn ok(&self) -> bool {
        self.layer.is_some() && self.problems.is_empty()
    }
}

/// The folders to look in.
#[derive(Clone)]
pub struct Where {
    /// Claude Code's `CLAUDE_CONFIG_DIR`, or Codex's `CODEX_HOME`.
    pub config_dir: PathBuf,
    pub paths: Paths,
    /// The project folder the agent starts in.
    pub project: PathBuf,
}

pub fn check(agent: &str, w: &Where) -> Verdict {
    use crate::agents::CheckKind;
    let Some(spec) = crate::agents::spec(agent) else {
        return Verdict { layer: None, problems: vec![format!("no hooks are known for {agent}")] };
    };
    match spec.check {
        CheckKind::Claude => claude(w),
        CheckKind::Codex => codex(w),
        CheckKind::Gemini => gemini(w),
        CheckKind::Copilot => copilot(w),
        CheckKind::Cursor => cursor(w),
        CheckKind::Shim => shim(agent, w),
    }
}

fn is_executable(p: &Path) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The wrapper, the program and their folders: shared by both agents' managed installs.
fn managed_files(agent: &str, paths: &Paths, problems: &mut Vec<String>) {
    let wrapper = paths.wrapper(agent);
    match std::fs::read_to_string(&wrapper) {
        Ok(text) if text == managed::wrapper_script(&paths.managed_dir, agent) => {}
        Ok(_) => problems.push(format!("{} was changed", wrapper.display())),
        Err(_) => problems.push(format!("{} is missing", wrapper.display())),
    }
    if !is_executable(&wrapper) {
        problems.push(format!("{} is not executable", wrapper.display()));
    }
    let bin = paths.managed_dir.join(managed::BINARY);
    if !is_executable(&bin) {
        problems.push(format!("{} is missing or not executable", bin.display()));
    }
    for dir in [&paths.managed_dir, &paths.system_dir] {
        if managed::check_not_writable_by_others(dir).is_err() {
            problems.push(format!("{} can be written by other users, so the agent could change the hooks", dir.display()));
        }
    }
}

/// An entry of ours in a JSON settings document, event by event. Returns the command it runs.
fn our_json_commands(settings: &Value, suffix: &str, events: &[(&str, Option<&str>)]) -> Vec<(String, Option<String>, bool)> {
    let mut out = Vec::new();
    for (event, _) in events {
        let found = settings["hooks"][event].as_array().into_iter().flatten().flat_map(|g| g["hooks"].as_array().into_iter().flatten()).find(|h| h["command"].as_str().is_some_and(|c| c.trim_end().ends_with(suffix)));
        match found {
            Some(h) => out.push((event.to_string(), h["command"].as_str().map(String::from), h["onFailure"] == "block")),
            None => out.push((event.to_string(), None, false)),
        }
    }
    out
}

/// The program a user-level hook command starts: its first token, with the quotes removed.
fn command_program(command: &str) -> String {
    let c = command.trim();
    if let Some(rest) = c.strip_prefix('\'') {
        rest.split('\'').next().unwrap_or("").to_string()
    } else {
        c.split_whitespace().next().unwrap_or("").to_string()
    }
}

fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

fn claude(w: &Where) -> Verdict {
    let mut problems = Vec::new();
    let claude_events = crate::install::events_for("claude-code");
    let dropin = w.paths.system_dir.join("managed-settings.d").join(managed::CLAUDE_DROP_IN);
    if dropin.exists() {
        match read_json(&dropin) {
            None => problems.push(format!("{} is not valid JSON", dropin.display())),
            Some(v) => {
                let wrapper = w.paths.wrapper("claude-code").display().to_string();
                for (event, command, blocks) in our_json_commands(&v, "claude-code-hook", &claude_events) {
                    if command.as_deref() != Some(wrapper.as_str()) {
                        problems.push(format!("the managed {event} hook is missing or points elsewhere"));
                    } else if !blocks {
                        problems.push(format!("the managed {event} hook does not block when it fails"));
                    }
                }
            }
        }
        managed_files("claude-code", &w.paths, &mut problems);
        return Verdict { layer: Some(Layer::Managed), problems };
    }
    // User-level.
    let settings_path = w.config_dir.join("settings.json");
    let Some(v) = read_json(&settings_path) else {
        return Verdict { layer: None, problems: vec![format!("no Veilbridge hooks: {} is missing or not valid JSON", settings_path.display())] };
    };
    let mut any = false;
    for (event, command, blocks) in our_json_commands(&v, "hook claude-code", &claude_events) {
        match command {
            None => problems.push(format!("the {event} hook is not installed")),
            Some(c) => {
                any = true;
                if !is_executable(Path::new(&command_program(&c))) {
                    problems.push(format!("the {event} hook runs {}, which is missing", command_program(&c)));
                }
                if !blocks {
                    problems.push(format!("the {event} hook does not block when it fails"));
                }
            }
        }
    }
    if v["disableAllHooks"] == true {
        problems.push(format!("{} sets disableAllHooks, so Claude Code runs no hooks", settings_path.display()));
    }
    for f in [".claude/settings.json", ".claude/settings.local.json"] {
        if read_json(&w.project.join(f)).is_some_and(|p| p["disableAllHooks"] == true) {
            problems.push(format!("{} in the project sets disableAllHooks", f));
        }
    }
    Verdict { layer: any.then_some(Layer::User), problems }
}

/// The OpenCode and oh-my-pi plugin must be there, unchanged, and pointing at a program that exists.
/// A managed (system-wide) install outranks the user's plugin, as the other agents' managed layers do:
/// OpenCode's plugin sits in the system folder, oh-my-pi's shim with the managed program.
fn shim(agent: &str, w: &Where) -> Verdict {
    let managed_file = if agent == "opencode" {
        w.paths.system_dir.join("plugins").join(managed::OPENCODE_PLUGIN)
    } else {
        w.paths.managed_dir.join(managed::OMP_SHIM)
    };
    let (file, layer) = if managed_file.exists() {
        (managed_file, Layer::Managed)
    } else {
        // `config_dir` is the folder the plugin sits in (`plugin` or `hooks/pre`).
        (w.config_dir.join("veilbridge.js"), Layer::User)
    };
    let Ok(text) = std::fs::read_to_string(&file) else {
        return Verdict { layer: None, problems: vec![format!("no Veilbridge plugin: {} is missing", file.display())] };
    };
    let mut problems = Vec::new();
    // OpenCode 2.x reads its own folder; the same file must be there too.
    if let Some(v2) = crate::install::opencode_v2_path(agent, &file)
        && std::fs::read_to_string(&v2).ok().as_deref() != Some(text.as_str())
    {
        problems.push(format!("{} is missing or differs from the plugin OpenCode 1.x reads", v2.display()));
    }
    // The plugin is a template with two paths filled in; compare everything around them.
    let template = crate::install::shim_template(agent);
    let shape = |s: &str| s.lines().filter(|l| !l.contains("const VEILBRIDGE =") && !l.contains("const HOME =")).collect::<Vec<_>>().join("\n");
    if shape(&text) != shape(template) {
        problems.push(format!("{} was changed", file.display()));
    }
    let program = text.lines().find_map(|l| l.strip_prefix("const VEILBRIDGE = ")).and_then(|l| serde_json::from_str::<String>(l.trim_end_matches(';')).ok());
    if !program.as_deref().is_some_and(|p| is_executable(Path::new(p))) {
        problems.push("the plugin runs a Veilbridge program that is missing".into());
    }
    if layer == Layer::Managed {
        for dir in [&w.paths.managed_dir, &w.paths.system_dir] {
            if managed::check_not_writable_by_others(dir).is_err() {
                problems.push(format!("{} is writable by others, so the managed plugin there can be replaced", dir.display()));
            }
        }
        if agent == "opencode" {
            let listed = std::fs::read_to_string(w.paths.system_dir.join("opencode.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v.get("plugin").and_then(Value::as_array).map(|a| a.iter().any(|e| e.as_str() == Some(&format!("file://{}", file.display()))))).unwrap_or(false);
            if !listed {
                problems.push(format!("the system opencode.json does not list {}; OpenCode 1.x will not load it", file.display()));
            }
        } else {
            let wrapper = w.paths.system_dir.join("omp");
            let ok = std::fs::read_to_string(&wrapper).map(|s| is_executable(&wrapper) && s.contains("--extension") && s.contains(&file.display().to_string()) && s.contains("\"$@\"")).unwrap_or(false);
            if !ok {
                problems.push(format!("{} is not a wrapper that starts the real omp with this plugin", wrapper.display()));
            }
        }
    }
    Verdict { layer: Some(layer), problems }
}

/// Cursor: enterprise hooks win; otherwise the user's own `hooks.json`.
fn cursor(w: &Where) -> Verdict {
    let mut problems = Vec::new();
    let system = w.paths.system_dir.join("hooks.json");
    let wrapper = w.paths.wrapper("cursor").display().to_string();
    let (file, layer) = if read_json(&system).is_some_and(|v| v.to_string().contains("cursor-hook")) { (system, Layer::Managed) } else { (w.config_dir.join("hooks.json"), Layer::User) };
    let Some(v) = read_json(&file) else {
        return Verdict { layer: None, problems: vec![format!("no Veilbridge hooks: {} is missing or not valid JSON", file.display())] };
    };
    for (event, _) in crate::install::events_for("cursor") {
        let entry = v["hooks"][event].as_array().into_iter().flatten().find(|d| d["command"].as_str().is_some_and(|c| c.contains(if layer == Layer::Managed { "cursor-hook " } else { "hook cursor " })));
        match entry {
            None => problems.push(format!("the {event} hook is not installed")),
            Some(d) => {
                if d["failClosed"] != true {
                    problems.push(format!("the {event} hook does not block when it fails"));
                }
                let c = d["command"].as_str().unwrap_or("");
                if layer == Layer::Managed && !c.starts_with(&wrapper) {
                    problems.push(format!("the managed {event} hook points elsewhere"));
                }
                if layer == Layer::User && !is_executable(Path::new(&command_program(c))) {
                    problems.push(format!("the {event} hook runs {}, which is missing", command_program(c)));
                }
            }
        }
    }
    if layer == Layer::Managed {
        managed_files("cursor", &w.paths, &mut problems);
    }
    Verdict { layer: Some(layer), problems }
}

/// Copilot CLI: a policy file wins; otherwise the user's own hooks file.
fn copilot(w: &Where) -> Verdict {
    let mut problems = Vec::new();
    let policy = w.paths.system_dir.join("policy.d").join(managed::COPILOT_POLICY);
    let (file, layer, expect_wrapper) = if policy.exists() { (policy, Layer::Managed, Some(w.paths.wrapper("copilot-cli").display().to_string())) } else { (w.config_dir.join("veilbridge.json"), Layer::User, None) };
    let Some(v) = read_json(&file) else {
        return Verdict { layer: None, problems: vec![format!("no Veilbridge hooks: {} is missing or not valid JSON", file.display())] };
    };
    for (event, _) in crate::install::events_for("copilot-cli") {
        let hook = &v["hooks"][event][0];
        match &expect_wrapper {
            Some(wrapper) => {
                if hook["exec"].as_str() != Some(wrapper.as_str()) || hook["args"][0] != event {
                    problems.push(format!("the managed {event} hook is missing or points elsewhere"));
                }
            }
            None => match hook["bash"].as_str() {
                Some(c) if c.trim_end().ends_with(&format!("hook copilot-cli {event}")) => {
                    if !is_executable(Path::new(&command_program(c))) {
                        problems.push(format!("the {event} hook runs {}, which is missing", command_program(c)));
                    }
                }
                _ => problems.push(format!("the {event} hook is not installed")),
            },
        }
    }
    if layer == Layer::Managed {
        managed_files("copilot-cli", &w.paths, &mut problems);
    } else {
        // `disableAllHooks` in the user's or the project's settings turns user-level hooks off.
        let user_settings = w.config_dir.parent().map(|p| p.join("settings.json"));
        for f in user_settings.into_iter().chain([w.project.join(".github/copilot/settings.json"), w.project.join(".github/copilot/settings.local.json")]) {
            if read_json(&f).is_some_and(|s| s["disableAllHooks"] == true) {
                problems.push(format!("{} sets disableAllHooks, so Copilot CLI runs no user-level hooks", f.display()));
            }
        }
    }
    Verdict { layer: Some(layer), problems }
}

/// Gemini CLI has no system-level hook layer to rely on, so only the user's settings count.
fn gemini(w: &Where) -> Verdict {
    let mut problems = Vec::new();
    // A system settings file that carries our hooks wins over the user's settings.
    let system = w.paths.system_dir.join("settings.json");
    if let Some(v) = read_json(&system).filter(|v| v["hooks"]["BeforeModel"].to_string().contains("gemini-cli-hook")) {
        let wrapper = w.paths.wrapper("gemini-cli").display().to_string();
        for (event, _) in crate::install::events_for("gemini-cli") {
            // The wrapper is given the event as its argument to shape a failed-hook block.
            let expected = format!("{wrapper} {event}");
            let ours = v["hooks"][event].as_array().into_iter().flatten().flat_map(|g| g["hooks"].as_array().into_iter().flatten()).any(|h| h["command"].as_str() == Some(expected.as_str()));
            if !ours {
                problems.push(format!("the managed {event} hook is missing or points elsewhere"));
            }
        }
        if v["hooksConfig"]["enabled"] != true {
            problems.push("the system settings do not pin hooksConfig.enabled to true".into());
        }
        managed_files("gemini-cli", &w.paths, &mut problems);
        return Verdict { layer: Some(Layer::Managed), problems };
    }
    let settings_path = w.config_dir.join("settings.json");
    let Some(v) = read_json(&settings_path) else {
        return Verdict { layer: None, problems: vec![format!("no Veilbridge hooks: {} is missing or not valid JSON", settings_path.display())] };
    };
    let mut any = false;
    for (event, _) in crate::install::events_for("gemini-cli") {
        let found = v["hooks"][event].as_array().into_iter().flatten().flat_map(|g| g["hooks"].as_array().into_iter().flatten()).find(|h| h["command"].as_str().is_some_and(|c| c.trim_end().ends_with("hook gemini-cli")));
        match found {
            None => problems.push(format!("the {event} hook is not installed")),
            Some(h) => {
                any = true;
                let c = h["command"].as_str().unwrap_or("");
                if !is_executable(Path::new(&command_program(c))) {
                    problems.push(format!("the {event} hook runs {}, which is missing", command_program(c)));
                }
            }
        }
    }
    for (name, file) in [("the user settings", settings_path.clone()), ("the project's .gemini/settings.json", w.project.join(".gemini/settings.json"))] {
        if let Some(s) = read_json(&file) {
            if s["hooksConfig"]["enabled"] == false {
                problems.push(format!("{name} set hooksConfig.enabled to false, so Gemini CLI runs no hooks"));
            }
            if s["hooksConfig"]["disabled"].as_array().is_some_and(|d| d.iter().any(|n| n == "veilbridge")) {
                problems.push(format!("{name} disable the veilbridge hook"));
            }
        }
    }
    Verdict { layer: any.then_some(Layer::User), problems }
}

fn codex(w: &Where) -> Verdict {
    let mut problems = Vec::new();
    let req = w.paths.requirements();
    let managed_doc = std::fs::read_to_string(&req).ok().and_then(|t| t.parse::<toml_edit::DocumentMut>().ok());
    let wrapper = w.paths.wrapper("codex").display().to_string();
    let has_managed = managed_doc.as_ref().is_some_and(|d| {
        d.get("hooks").and_then(|h| h.get("PreToolUse")).and_then(|g| g.as_array_of_tables()).is_some_and(|gs| gs.iter().any(|g| g.get("hooks").and_then(|h| h.as_array_of_tables()).is_some_and(|hs| hs.iter().any(|h| h.get("command").and_then(|c| c.as_str()) == Some(wrapper.as_str())))))
    });
    if has_managed {
        let doc = managed_doc.expect("checked");
        for (event, _) in crate::install::events_for("codex") {
            let ours = doc["hooks"].get(event).and_then(|g| g.as_array_of_tables()).is_some_and(|gs| gs.iter().any(|g| g.get("hooks").and_then(|h| h.as_array_of_tables()).is_some_and(|hs| hs.iter().any(|h| h.get("command").and_then(|c| c.as_str()) == Some(wrapper.as_str()) && h.get("onFailure").and_then(|c| c.as_str()) == Some("block")))));
            if !ours {
                problems.push(format!("the managed {event} hook is missing or does not block when it fails"));
            }
        }
        if doc.get("features").and_then(|f| f.get("hooks")).and_then(|h| h.as_bool()) != Some(true) {
            problems.push("requirements.toml does not pin features.hooks = true".into());
        }
        managed_files("codex", &w.paths, &mut problems);
        return Verdict { layer: Some(Layer::Managed), problems };
    }
    let hooks_path = w.config_dir.join("hooks.json");
    let Some(v) = read_json(&hooks_path) else {
        return Verdict { layer: None, problems: vec![format!("no Veilbridge hooks: {} is missing or not valid JSON", hooks_path.display())] };
    };
    let mut any = false;
    for (event, command, blocks) in our_json_commands(&Value::Object([("hooks".to_string(), v["hooks"].clone())].into_iter().collect()), "hook codex", &crate::install::events_for("codex")) {
        match command {
            None => problems.push(format!("the {event} hook is not installed")),
            Some(c) => {
                any = true;
                if !is_executable(Path::new(&command_program(&c))) {
                    problems.push(format!("the {event} hook runs {}, which is missing", command_program(&c)));
                }
                if !blocks {
                    problems.push(format!("the {event} hook does not block when it fails"));
                }
            }
        }
    }
    let config = std::fs::read_to_string(w.config_dir.join("config.toml")).ok().and_then(|t| t.parse::<toml_edit::DocumentMut>().ok());
    if config.as_ref().and_then(|d| d.get("features")).and_then(|f| f.get("hooks")).and_then(|h| h.as_bool()) == Some(false) {
        problems.push("config.toml sets features.hooks = false, so Codex runs no hooks".into());
    }
    if any && problems.is_empty() {
        match crate::codex_trust::list_our_hooks(&w.config_dir) {
            Ok(list) if list.is_empty() => problems.push("Codex does not list the Veilbridge hooks".into()),
            Ok(list) => {
                for h in list.iter().filter(|h| h.status != "trusted" && h.status != "managed") {
                    problems.push(format!("Codex has not trusted the hook {} (it is {})", h.key, h.status));
                }
            }
            Err(e) => problems.push(format!("could not ask Codex whether it trusts the hooks: {e:#}")),
        }
    }
    Verdict { layer: any.then_some(Layer::User), problems }
}

#[cfg(test)]
mod tests {
    /// The tests mean a private folder; create_dir_all would otherwise inherit the umask.
    fn private(dir: &std::path::Path) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    use super::*;

    #[test]
    fn a_managed_copilot_install_passes_the_integrity_check() {
        let d = tempfile::tempdir().unwrap();
        let paths = managed::Paths { system_dir: d.path().join("etc"), managed_dir: d.path().join("managed") };
        std::fs::create_dir_all(&paths.system_dir).unwrap();
        private(&paths.system_dir);
        managed::install_copilot(&paths, Path::new("/bin/sh")).unwrap();
        private(&paths.system_dir);
        private(&paths.managed_dir);
        let w = Where { config_dir: d.path().join("user"), paths, project: d.path().to_path_buf() };
        let v = check("copilot-cli", &w);
        assert_eq!(v.layer, Some(Layer::Managed));
        assert!(v.problems.is_empty(), "{:?}", v.problems);
    }

    #[test]
    fn a_managed_cursor_install_passes_the_integrity_check() {
        let d = tempfile::tempdir().unwrap();
        let paths = managed::Paths { system_dir: d.path().join("etc"), managed_dir: d.path().join("managed") };
        std::fs::create_dir_all(&paths.system_dir).unwrap();
        private(&paths.system_dir);
        managed::install_cursor(&paths, Path::new("/bin/sh")).unwrap();
        private(&paths.system_dir);
        private(&paths.managed_dir);
        let w = Where { config_dir: d.path().join("user"), paths, project: d.path().to_path_buf() };
        let v = check("cursor", &w);
        assert_eq!(v.layer, Some(Layer::Managed));
        assert!(v.problems.is_empty(), "{:?}", v.problems);
    }

    #[test]
    fn a_managed_opencode_plugin_counts_as_managed_even_without_a_user_one() {
        let d = tempfile::tempdir().unwrap();
        let paths = managed::Paths { system_dir: d.path().join("etc"), managed_dir: d.path().join("managed") };
        std::fs::create_dir_all(&paths.system_dir).unwrap();
        private(&paths.system_dir);
        managed::install_opencode(&paths, Path::new("/bin/sh")).unwrap();
        private(&paths.system_dir);
        private(&paths.managed_dir);
        let w = Where { config_dir: d.path().join("user"), paths, project: d.path().to_path_buf() };
        let v = check("opencode", &w);
        assert_eq!(v.layer, Some(Layer::Managed));
        assert!(v.problems.is_empty(), "{:?}", v.problems);
    }

    #[test]
    fn a_managed_gemini_install_passes_the_integrity_check() {
        let d = tempfile::tempdir().unwrap();
        let paths = managed::Paths { system_dir: d.path().join("etc"), managed_dir: d.path().join("managed") };
        std::fs::create_dir_all(&paths.system_dir).unwrap();
        private(&paths.system_dir);
        managed::install_gemini(&paths, Path::new("/bin/sh")).unwrap();
        private(&paths.system_dir);
        private(&paths.managed_dir);
        let w = Where { config_dir: d.path().join("user"), paths, project: d.path().to_path_buf() };
        let v = check("gemini-cli", &w);
        assert_eq!(v.layer, Some(Layer::Managed));
        assert!(v.problems.is_empty(), "{:?}", v.problems);
    }
}
