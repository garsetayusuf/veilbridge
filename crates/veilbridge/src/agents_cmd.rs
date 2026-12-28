//! `veilbridge agent`: the command, and the settings paths it shares with the dashboard.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command as Command_, ExitCode};

use anyhow::{Context, Result, bail};

use crate::agents;
use crate::client::IpcDaemon;
use crate::codex_trust;
use crate::install;
use crate::instructions;
use crate::integrity;
use crate::uninstall_cmd::keep_settings;
use crate::launch;
use crate::managed;
use crate::paths::{short_home, short_text, socket_path};

pub(crate) fn agent_settings(agent: &str, config_dir: Option<PathBuf>) -> Result<PathBuf> {
    let Some(spec) = agents::spec(agent) else {
        bail!("hooks for {agent:?} are not supported yet (claude-code, codex, gemini-cli, copilot-cli, opencode, omp and cursor)");
    };
    // Gemini CLI's environment variable names the folder that holds `.gemini`, not `.gemini` itself.
    let dir = match config_dir {
        Some(d) => d,
        None => match std::env::var_os(spec.config_env) {
            Some(d) if spec.config_env_names_parent => PathBuf::from(d).join(spec.default_dir),
            Some(d) => PathBuf::from(d),
            None => {
                let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).context("cannot find your home folder; pass --config-dir")?;
                default_config_dir(spec, &home, std::env::var_os("XDG_CONFIG_HOME").as_deref())
            }
        },
    };
    Ok(dir.join(spec.settings_rel))
}
/// The agent's config folder under the home folder - except OpenCode, which follows
/// `XDG_CONFIG_HOME` when it is set, since its folder lives under it.
pub(crate) fn default_config_dir(spec: &agents::AgentSpec, home: &std::ffi::OsStr, xdg: Option<&std::ffi::OsStr>) -> PathBuf {
    match (spec.xdg_subdir, xdg) {
        (Some(sub), Some(xdg)) => PathBuf::from(xdg).join(sub),
        _ => PathBuf::from(home).join(spec.default_dir),
    }
}
/// A desktop app's config folder on this OS (macOS: Application Support, else
/// `~/.config`), or exactly `given` when the caller named one.
fn desktop_dir(app: &str, given: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(d) = given {
        return Ok(d);
    }
    let home = PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).context("cannot find your home folder; pass --config-dir")?);
    Ok(if cfg!(target_os = "macos") { home.join("Library/Application Support").join(app) } else { home.join(".config").join(app) })
}
/// The folder an agent keeps its own files in.
pub(crate) fn agent_dir(agent: &str, config_dir: Option<PathBuf>) -> Result<PathBuf> {
    let file = agent_settings(agent, config_dir)?;
    let up = agents::spec(agent).map(|s| s.dir_up).unwrap_or(1);
    let mut p = file;
    for _ in 0..up {
        p = p.parent().map(Path::to_path_buf).context("the settings file has no parent folder")?;
    }
    Ok(p)
}
/// The `.claude.json` file that holds Claude Code's user-scope MCP servers, exactly where
/// `mcp install claude-code` writes them.
fn claude_mcp_file(config_dir: Option<PathBuf>) -> Result<PathBuf> {
    let explicit = config_dir.is_some() || std::env::var_os("CLAUDE_CONFIG_DIR").is_some();
    Ok(if explicit {
        agent_settings("claude-code", config_dir)?.with_file_name(".claude.json")
    } else {
        PathBuf::from(std::env::var_os("HOME").context("cannot find your home folder; pass --config-dir")?).join(".claude.json")
    })
}
/// The JSON file `mcp install` writes for a JSON-registered agent.
pub(crate) fn mcp_json_file(agent: &str, config_dir: Option<PathBuf>) -> Result<PathBuf> {
    // Desktop apps register the same MCP server (and so the broker's exec tool);
    // they share a CLI config where they have one.
    if agent == "claude-desktop" {
        return Ok(desktop_dir("Claude", config_dir)?.join("claude_desktop_config.json"));
    }
    if agent == "vscode" {
        // The folder VS Code keeps its MCP file in is the `User` one.
        let dir = match config_dir { Some(d) => d, None => desktop_dir("Code", None)?.join("User") };
        return Ok(dir.join("mcp.json"));
    }
    let spec = agents::spec(agent).with_context(|| format!("no MCP file for {agent:?}"))?;
    Ok(agent_dir(agent, config_dir)?.join(spec.mcp.file))
}
/// The file [`mcp_registered`] reads for `agent`.
pub(crate) fn mcp_file(agent: &str) -> Result<PathBuf> {
    match agents::spec(agent).map(|s| s.mcp.kind) {
        Some(agents::McpKind::ClaudeJson) => claude_mcp_file(None),
        Some(agents::McpKind::CodexToml) => Ok(agent_settings(agent, None)?.with_file_name("config.toml")),
        _ => mcp_json_file(agent, None),
    }
}
/// Whether Veilbridge's MCP server is registered for `agent`, read from the same file
/// `agent install` writes. Read-only; a missing or unreadable file reads as false.
pub(crate) fn mcp_registered(agent: &str) -> bool {
    mcp_registered_in(agent, None)
}

/// [`mcp_registered`] with the config folder named.
pub(crate) fn mcp_registered_in(agent: &str, config_dir: Option<PathBuf>) -> bool {
    match agents::spec(agent).map(|s| s.mcp.kind) {
        Some(agents::McpKind::ClaudeJson) => claude_mcp_file(config_dir).is_ok_and(|file| install::mcp_registered_json(&file, &["mcpServers"])),
        Some(agents::McpKind::CodexToml) => agent_settings(agent, config_dir).is_ok_and(|file| install::mcp_registered_codex(&file.with_file_name("config.toml"))),
        Some(agents::McpKind::OpencodeJson) => {
            // Either layout counts: 1.x keeps servers under `mcp`, 2.x under `mcp.servers`.
            mcp_json_file(agent, config_dir).is_ok_and(|file| install::mcp_registered_json(&file, &["mcp", "servers"]) || install::mcp_registered_json(&file, &["mcp"]))
        }
        _ => mcp_json_file(agent, config_dir)
            .is_ok_and(|file| install::mcp_json_path(agent, 1).is_some_and(|path| install::mcp_registered_json(&file, &path))),
    }
}
/// Registers or removes the MCP server for one agent. Returns whether it changed anything
/// and the file it wrote. Prints nothing; callers report one line.
pub(crate) fn mcp_install_or_remove(agent: &str, config_dir: Option<PathBuf>, remove: bool, home: &Path) -> Result<(bool, PathBuf)> {
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    match agents::spec(agent).map(|s| s.mcp.kind) {
        Some(agents::McpKind::ClaudeJson) => {
            let file = claude_mcp_file(config_dir)?;
            if remove { Ok((install::uninstall_mcp_claude(&file)?, file)) } else { let before = file_bytes(&file); install::install_mcp_claude(&file, &exe, &home)?; Ok((file_bytes(&file) != before, file)) }
        }
        Some(agents::McpKind::CodexToml) => {
            let file = agent_settings(agent, config_dir)?.with_file_name("config.toml");
            if remove { Ok((install::uninstall_mcp_codex(&file)?, file)) } else { let before = file_bytes(&file); install::install_mcp_codex(&file, &exe, &home)?; Ok((file_bytes(&file) != before, file)) }
        }
        _ => {
            let major = opencode_major();
            let Some((path, entry)) = install::mcp_shape(agent, major, &exe, &home) else { bail!("no MCP registration for {agent:?}") };
            let file = mcp_json_file(agent, config_dir)?;
            let legacy = (agents::spec(agent).is_some_and(|s| s.mcp.kind == agents::McpKind::OpencodeJson) && major >= 2).then_some(["mcp"]);
            if remove {
                let gone = install::uninstall_mcp_json(&file, &path)?;
                let old = match legacy { Some(p) => install::uninstall_mcp_json(&file, &p)?, None => false };
                Ok((gone || old, file))
            } else {
                let before = file_bytes(&file);
                if let Some(p) = legacy { install::uninstall_mcp_json(&file, &p)?; }
                install::install_mcp_json(&file, &path, entry)?;
                Ok((file_bytes(&file) != before, file))
            }
        }
    }
}
/// The file that carries the instructions for one agent, and its whole text when the
/// file is Veilbridge's own (otherwise only a marked block in it is).
pub(crate) fn skill_file(agent: &str, config_dir: Option<PathBuf>) -> Result<(PathBuf, Option<String>)> {
    if agent == "agents" {
        // The shared folder, found like every other agent's config folder.
        let dir = match config_dir {
            Some(d) => d,
            None => PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).context("cannot find your home folder; pass --config-dir")?).join(".agents"),
        };
        return Ok((dir.join("skills/veilbridge/SKILL.md"), Some(instructions::claude_skill())));
    }
    let spec = agents::spec(agent).with_context(|| format!("no instructions for {agent:?}"))?;
    let dir = agent_dir(agent, config_dir)?;
    Ok((dir.join(spec.instructions.rel), spec.instructions.whole.map(|text| text())))
}
/// Whether the instructions are in place for `agent`. Read-only.
pub(crate) fn skill_installed(agent: &str) -> bool {
    skill_installed_in(agent, None)
}

/// [`skill_installed`] with the config folder named.
pub(crate) fn skill_installed_in(agent: &str, config_dir: Option<PathBuf>) -> bool {
    skill_file(agent, config_dir).is_ok_and(|(file, whole)| match whole {
        Some(_) => file.is_file(),
        None => std::fs::read_to_string(file).is_ok_and(|text| text.contains(instructions::BEGIN)),
    })
}
/// Write or remove the instructions for one agent, or (`all`) for every one of them.
/// Returns the files that changed. Prints nothing; callers report one line.
pub(crate) fn install_skill(agent: &str, config_dir: Option<PathBuf>, remove: bool) -> Result<Vec<PathBuf>> {
    if agent == "all" {
        let mut changed = Vec::new();
        for a in agents::AGENTS.iter().map(|s| s.id).chain(["agents"]) {
            changed.extend(install_skill(a, config_dir.clone(), remove)?);
        }
        return Ok(changed);
    }
    let (file, whole) = skill_file(agent, config_dir)?;
    match (remove, whole) {
        (false, Some(text)) => {
            if std::fs::read_to_string(&file).ok().as_deref() == Some(text.as_str()) { return Ok(vec![]); }
            if let Some(parent) = file.parent() { std::fs::create_dir_all(parent)?; }
            std::fs::write(&file, text)?;
            Ok(vec![file])
        }
        (false, None) => {
            let before = std::fs::read_to_string(&file).ok();
            instructions::install_block(&file)?;
            Ok(if std::fs::read_to_string(&file).ok() == before { vec![] } else { vec![file] })
        }
        (true, Some(_)) => {
            if file.exists() { std::fs::remove_file(&file)?; Ok(vec![file]) } else { Ok(vec![]) }
        }
        (true, None) => Ok(if instructions::remove_block(&file)? { vec![file] } else { vec![] }),
    }
}
/// The major version of the `opencode` on the path (1 unless it says 2 or more), or the one in
/// `VEILBRIDGE_OPENCODE_MAJOR`, for a machine that has both.
fn opencode_major() -> u32 {
    if let Some(n) = std::env::var("VEILBRIDGE_OPENCODE_MAJOR").ok().and_then(|v| v.parse().ok()) {
        return n;
    }
    // "1.19.6" and "opencode v2.6.4" both occur.
    Command_::new("opencode").arg("--version").output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).map(|s| parse_opencode_major(&s)).unwrap_or(1)
}
pub(crate) fn parse_opencode_major(text: &str) -> u32 {
    text.split_whitespace().last().unwrap_or("").trim_start_matches('v').split('.').next().and_then(|n| n.parse().ok()).unwrap_or(1)
}
/// The file's bytes, or `None` when it cannot be read.
pub(crate) fn file_bytes(file: &Path) -> Option<Vec<u8>> {
    std::fs::read(file).ok()
}
/// The variable each agent reads its config folder from, and the value that makes it read `dir`.
pub fn agent_config_env_dir(agent: &str, dir: &Path) -> Option<(&'static str, PathBuf)> {
    let spec = agents::spec(agent)?;
    // Gemini CLI's variable names the folder that holds `.gemini`, not `.gemini` itself.
    let value = if spec.config_env_names_parent && dir.file_name().and_then(|n| n.to_str()) == Some(spec.default_dir) {
        dir.parent().unwrap_or(dir).to_path_buf()
    } else {
        dir.to_path_buf()
    };
    Some((spec.config_env, value))
}
/// Where the system-wide hook program and wrappers live, unless the folder is given.
pub fn default_managed_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("VEILBRIDGE_MANAGED_DIR").unwrap_or_else(|| "/opt/veilbridge/managed".into()))
}
/// The settings file for an agent's hooks.
/// Where an agent reads system-wide policy from, unless the caller said.
pub(crate) fn system_dir_for(agent: &str, given: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(dir) = given {
        return Ok(dir);
    }
    if let Some(dir) = std::env::var_os("VEILBRIDGE_SYSTEM_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let Some(spec) = agents::spec(agent) else { return Ok(PathBuf::from("/etc/codex")) };
    let macos = if cfg!(target_os = "macos") { spec.system_dir_macos.map(PathBuf::from) } else { None };
    Ok(macos.unwrap_or_else(|| PathBuf::from(spec.system_dir_linux)))
}
/// Where an agent's hooks should be, for the checks.
#[cfg(unix)]
pub(crate) fn where_for(agent: &str, config_dir: Option<PathBuf>, system_dir: Option<PathBuf>, managed_dir: PathBuf) -> Result<integrity::Where> {
    let config_dir = if agents::resolve(agent).is_some() {
        agent_settings(agent, config_dir)?.parent().map(Path::to_path_buf).unwrap_or_default()
    } else {
        PathBuf::new()
    };
    Ok(integrity::Where { config_dir, paths: managed::Paths { system_dir: system_dir_for(agent, system_dir)?, managed_dir }, project: std::env::current_dir().unwrap_or_default() })
}
/// True when user-level hooks are installed for `agent`, ignoring any system-wide ones.
#[cfg(unix)]
fn user_hooks_installed(agent: &str, config_dir: Option<PathBuf>) -> bool {
    let empty = std::env::temp_dir().join(format!("vb-no-managed-{}", std::process::id()));
    let Ok(w) = where_for(agent, config_dir, Some(empty.clone()), empty.join("managed")) else { return false };
    integrity::check(agent, &w).layer == Some(integrity::Layer::User)
}
/// True when system-wide (managed) hooks are installed for `agent`. User-level
/// commands cannot override or remove them; callers print or return that status.
#[cfg(unix)]
pub(crate) fn managed_hooks_active(agent: &str, system_dir: Option<PathBuf>, managed_dir: &Path) -> bool {
    where_for(agent, None, system_dir, managed_dir.to_path_buf())
        .ok()
        .and_then(|w| integrity::check(agent, &w).layer)
        .is_some_and(|l| l == integrity::Layer::Managed)
}
#[cfg(not(unix))]
pub(crate) fn managed_hooks_active(_agent: &str, _system_dir: Option<PathBuf>, _managed_dir: &Path) -> bool {
    false
}

/// `veilbridge agent install <agent> --managed`.
#[cfg(unix)]
pub(crate) fn hooks_install_managed(agent: String, config_dir: Option<PathBuf>, system_dir: Option<PathBuf>, managed_dir: PathBuf) -> Result<()> {
    let agent = agents::resolve_for("hooks", &agent, &[])?;
    let user_before = user_hooks_installed(&agent, config_dir);
    let paths = managed::Paths { system_dir: system_dir_for(&agent, system_dir)?, managed_dir };
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let n = managed::install(&agent, &paths, &exe)?;
    managed::check_not_writable_by_others(&paths.managed_dir)?;
    println!("declared {n} managed hooks under {}", paths.system_dir.display());
    if agents::spec(&agent).is_some_and(|s| s.managed == agents::ManagedKind::Omp) {
        println!("The wrapper named `omp` now loads the Veilbridge plugin for every user who starts `omp` from PATH. Running the real program by its full path skips the wrapper; `veilbridge run omp` is the way to be sure.");
    } else {
        println!("The agent now runs them for every user of this machine and ignores the ways of switching hooks off (`disableAllHooks`, `features.hooks = false`, `--settings`, `--disable hooks`).");
    }
    println!("They look for each user's daemon in ~/.veilbridge. Keep {} and {} owned by root.", paths.system_dir.display(), paths.managed_dir.display());
    if user_before {
        println!("Note: user-level hooks for {agent} are present but are ignored while managed hooks are installed.");
    }
    Ok(())
}

/// `veilbridge agent remove <agent> --managed`.
#[cfg(unix)]
pub(crate) fn hooks_uninstall_managed(agent: String, config_dir: Option<PathBuf>, system_dir: Option<PathBuf>, managed_dir: PathBuf) -> Result<()> {
    let agent = agents::resolve_for("hooks", &agent, &[])?;
    let paths = managed::Paths { system_dir: system_dir_for(&agent, system_dir)?, managed_dir };
    let n = managed::uninstall(&agent, &paths)?;
    if n == 0 {
        println!("no managed hooks were installed for {agent}");
    } else {
        println!("removed {n} managed hook entries");
    }
    if user_hooks_installed(&agent, config_dir) {
        println!("User-level hooks for {agent} remain installed and are active again.");
    } else if n > 0 {
        println!("No hooks are installed for {agent} now.");
    }
    Ok(())
}

/// `veilbridge agent install <agent>`: user-level hooks, and the credential-file registration.
#[allow(clippy::too_many_arguments)] // the flags of one command, passed through unchanged
pub(crate) fn hooks_install(home: &Path, agent: String, config_dir: Option<PathBuf>, system_dir: Option<PathBuf>, managed_dir: PathBuf, register: bool, no_register: bool, include_home: bool) -> Result<()> {
    let agent = agents::resolve_for("hooks", &agent, &[])?;
    if managed_hooks_active(&agent, system_dir, &managed_dir) {
        println!("{agent} has system-wide (managed) hooks installed; user-level hooks cannot override them, so nothing was changed.");
        println!("To update the managed hooks: sudo veilbridge agent install {agent} --managed");
        println!("To remove them: sudo veilbridge agent remove {agent} --managed");
        return Ok(());
    }
    let settings = agent_settings(&agent, config_dir)?;
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let n = install::install_for(&agent, &settings, &exe, &std::fs::canonicalize(home).unwrap_or(home.to_path_buf()))?;
    println!("ok {agent}: hooked {n} events in {}", short_home(&settings));
    if agents::spec(&agent).is_some_and(|s| s.trust == agents::TrustKind::CodexAppServer) {
        let codex_home = settings.parent().map(Path::to_path_buf).unwrap_or_default();
        match codex_trust::trust_our_hooks(&codex_home) {
            Ok(k) => println!("trusted {k} Codex hooks in {}", codex_home.join("config.toml").display()),
            Err(e) => println!("Codex does not run hooks it has not been told to trust, and trusting them failed ({e:#}). Open Codex, run /hooks and trust the Veilbridge entries."),
        }
    }
    // Registration reads credential files, so it needs the running daemon.
    if !no_register {
        let socket = socket_path(home);
        if socket.exists() {
            let mut daemon = IpcDaemon { socket, client: None };
            let project = std::env::current_dir().context("cannot find the current folder")?;
            launch::register_credential_files(&mut daemon, &project, include_home, register, no_register, std::io::stdin().is_terminal())?;
        } else if register || std::io::stdin().is_terminal() {
            println!("Start the daemon (`veilbridge serve daemon`) and rerun to register credential files.");
        }
    }
    println!("Start the daemon with `veilbridge serve daemon`. Until it runs, the hooks block prompts and withhold tool output, because they cannot check anything.");
    Ok(())
}

/// `veilbridge agent remove <agent>`: user-level hooks only.
pub(crate) fn hooks_uninstall(agent: String, config_dir: Option<PathBuf>, system_dir: Option<PathBuf>, managed_dir: PathBuf) -> Result<()> {
    let agent = agents::resolve_for("hooks", &agent, &[])?;
    let managed = managed_hooks_active(&agent, system_dir, &managed_dir);
    let settings = agent_settings(&agent, config_dir)?;
    println!("ok {agent}: removed {} hook entries from {}", install::uninstall_for(&agent, &settings, !keep_settings(&settings)?)?, short_home(&settings));
    if managed {
        println!("{agent} still has system-wide (managed) hooks installed; user-level commands cannot remove them.");
        println!("To remove them as root: sudo veilbridge agent remove {agent} --managed");
    }
    Ok(())
}

/// Extra ids `agent` accepts: the union of what the old `mcp` and `skill` commands
/// took (the desktop apps' MCP files and the shared instructions folder).
const AGENT_EXTRAS: [&str; 4] = ["claude-desktop", "vscode", "agents", "all"];

fn has_hooks(agent: &str) -> bool {
    agents::spec(agent).is_some()
}

fn has_mcp(agent: &str) -> bool {
    agents::spec(agent).is_some() || agents::MCP_EXTRAS.contains(&agent)
}

fn has_instructions(agent: &str) -> bool {
    agents::spec(agent).is_some() || matches!(agent, "agents" | "all")
}

/// The three install steps for one agent, shared by `agent install`, `setup` and the
/// menu so they cannot drift. Returns whether anything changed.
#[allow(clippy::too_many_arguments)] // the flags of one command, passed through unchanged
pub(crate) fn install_agent(home: &Path, agent: &str, config_dir: Option<PathBuf>, system_dir: Option<PathBuf>, managed_dir: PathBuf, register: bool, no_register: bool, include_home: bool) -> Result<bool> {
    let mut changed = false;
    if has_hooks(agent) {
        let settings = agent_settings(agent, config_dir.clone())?;
        let before = file_bytes(&settings);
        hooks_install(home, agent.to_string(), config_dir.clone(), system_dir, managed_dir, register, no_register, include_home)?;
        changed |= file_bytes(&settings) != before;
    }
    if has_mcp(agent) {
        let (mcp, file) = mcp_install_or_remove(agent, config_dir.clone(), false, home)?;
        changed |= mcp;
        println!("registered MCP server in {}", short_home(&file));
    }
    if has_instructions(agent) {
        let files = install_skill(agent, config_dir, false)?;
        changed |= !files.is_empty();
        if files.is_empty() { println!("instructions are already up to date"); } else { println!("added instructions to {}", short_home(&files[0])); }
    }
    Ok(changed)
}

/// `veilbridge agent install <agent>`. With `--managed` it is the system-wide hooks
/// install only: MCP registration and instructions are per-user files.
#[allow(clippy::too_many_arguments)] // the flags of one command, passed through unchanged
pub(crate) fn agent_install(home: &Path, agent: String, managed: bool, config_dir: Option<PathBuf>, system_dir: Option<PathBuf>, managed_dir: PathBuf, register: bool, no_register: bool, include_home: bool) -> Result<()> {
    if managed {
        #[cfg(unix)]
        return hooks_install_managed(agent, config_dir, system_dir, managed_dir);
        #[cfg(not(unix))]
        {
            let _ = (agent, config_dir, system_dir, managed_dir);
            bail!("this command is only available on macOS and Linux for now")
        }
    }
    let agent = agents::resolve_for("agent", &agent, &AGENT_EXTRAS)?;
    install_agent(home, &agent, config_dir, system_dir, managed_dir, register, no_register, include_home)?;
    Ok(())
}

/// `veilbridge agent remove <agent>`: the reverse of the three install steps. With
/// `--managed` it is the system-wide hooks removal only.
pub(crate) fn agent_remove(home: &Path, agent: String, managed: bool, config_dir: Option<PathBuf>, system_dir: Option<PathBuf>, managed_dir: PathBuf) -> Result<()> {
    if managed {
        #[cfg(unix)]
        return hooks_uninstall_managed(agent, config_dir, system_dir, managed_dir);
        #[cfg(not(unix))]
        {
            let _ = (agent, config_dir, system_dir, managed_dir);
            bail!("this command is only available on macOS and Linux for now")
        }
    }
    let agent = agents::resolve_for("agent", &agent, &AGENT_EXTRAS)?;
    if has_hooks(&agent) {
        hooks_uninstall(agent.clone(), config_dir.clone(), system_dir, managed_dir)?;
    }
    if has_mcp(&agent) {
        let (changed, file) = mcp_install_or_remove(&agent, config_dir.clone(), true, home)?;
        println!("{}", if changed { format!("removed MCP server from {}", short_home(&file)) } else { "nothing to remove".into() });
    }
    if has_instructions(&agent) {
        let files = install_skill(&agent, config_dir, true)?;
        if files.is_empty() { println!("nothing to remove"); } else { println!("removed instructions from {}", short_home(&files[0])); }
    }
    Ok(())
}

/// `veilbridge agent check <agent>`: one line each for hooks, MCP and instructions,
/// then one fix line. Exits 1 unless everything is in place.
pub(crate) fn agent_check(agent: String, config_dir: Option<PathBuf>, system_dir: Option<PathBuf>, managed_dir: PathBuf) -> Result<ExitCode> {
    let agent = agents::resolve_for("agent", &agent, &AGENT_EXTRAS)?;
    let mut ok = true;
    if has_hooks(&agent) {
        #[cfg(unix)]
        {
            let w = where_for(&agent, config_dir.clone(), system_dir, managed_dir)?;
            let v = integrity::check(&agent, &w);
            match (v.layer, v.ok()) {
                (Some(integrity::Layer::Managed), true) => println!("ok   {agent}: hooks installed as managed hooks"),
                (Some(_), true) => println!("ok   {agent}: hooks installed as user-level hooks"),
                (Some(_), false) => {
                    ok = false;
                    println!("FAIL {agent}: hooks are installed but not intact");
                }
                (None, _) => {
                    ok = false;
                    println!("FAIL {agent}: no Veilbridge hooks found");
                }
            }
            for p in &v.problems {
                // The summary already says "no Veilbridge hooks"; the detail keeps only where and why.
                let p = p.strip_prefix("no Veilbridge hooks: ").unwrap_or(p);
                println!("     {}", short_text(p));
            }
        }
        #[cfg(not(unix))]
        {
            let _ = (system_dir, managed_dir);
            ok = false;
            println!("warn {agent}: hooks cannot be checked on this platform");
        }
    }
    if has_mcp(&agent) {
        if mcp_registered_in(&agent, config_dir.clone()) {
            println!("ok   {agent}: MCP server registered");
        } else {
            ok = false;
            println!("warn {agent}: MCP server not registered");
        }
    }
    if has_instructions(&agent) {
        if agent == "all" {
            let missing: Vec<&str> = agents::AGENTS.iter().map(|s| s.id).chain(["agents"]).filter(|a| !skill_installed_in(a, config_dir.clone())).collect();
            if missing.is_empty() {
                println!("ok   all: instructions installed for every agent");
            } else {
                ok = false;
                println!("warn all: instructions missing for {}", missing.join(", "));
            }
        } else if skill_installed_in(&agent, config_dir.clone()) {
            println!("ok   {agent}: instructions installed");
        } else {
            ok = false;
            println!("warn {agent}: instructions not installed");
        }
    }
    if !ok {
        println!("fix: veilbridge agent install {agent}");
    }
    Ok(if ok { ExitCode::SUCCESS } else { ExitCode::from(1) })
}
