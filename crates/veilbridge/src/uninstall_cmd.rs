//! `veilbridge uninstall`: removing Veilbridge from agents, the machine, or both.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};

use crate::agent_settings;
use crate::agents;
use crate::client::daemon_answers;
use crate::install;
use crate::install_skill;
use crate::mcp_install_or_remove;
use crate::paths::short_home;
use crate::service;
use crate::ui;

pub(crate) fn uninstall(home: &Path, all: bool, purge: bool) -> Result<ExitCode> {
    // The same Ctrl-C report as setup and doctor while a prompt is open.
    if ui::interactive() {
        ui::install_interrupt_handler();
    }
    // On a terminal with no flags, one clear choice instead of two booleans.
    let (all, purge) = if !all && !purge && ui::interactive() {
        ui::say(
            "What should be removed?\n\
  1. From your agents only (hooks, MCP and instructions)\n\
  2. From this machine (also the boot service, binary and PATH lines)\n\
  3. Everything (also the vault and root key: your secrets are deleted)\n\
  q. Quit\n\n",
        );
        loop {
            let Some(answer) = ui::line("Remove [q]: ") else { return Ok(ExitCode::SUCCESS) };
            match answer.trim() {
                "" | "q" => return Ok(ExitCode::SUCCESS),
                "1" => break (false, false),
                "2" => break (true, false),
                "3" => break (true, true),
                _ => ui::say("Choose 1-3, or q to quit.\n"),
            }
        }
    } else {
        (all, purge)
    };
    let all = all || purge;
    let confirmation = if purge {
        if !ui::interactive() {
            eprintln!("veilbridge: purge needs a terminal to confirm.");
            eprintln!("fix: veilbridge uninstall --all");
            return Ok(ExitCode::from(2));
        }
        match ui::line("Type 'delete my secrets' to remove the vault and root key: ") {
            Some(answer) if answer == "delete my secrets" => true,
            Some(_) => {
                eprintln!("veilbridge: purge was not confirmed.");
                eprintln!("fix: veilbridge uninstall --purge");
                return Ok(ExitCode::from(2));
            }
            None => {
                // There was a terminal, but it ended (Ctrl-D) before the phrase.
                eprintln!("veilbridge: purge was not confirmed.");
                eprintln!("fix: veilbridge uninstall --purge");
                return Ok(ExitCode::from(2));
            }
        }
    } else { false };
    // The aggregate keep question only makes sense when there is something to keep.
    let any_settings = agents::AGENTS.iter().any(|s| agent_settings(s.id, None).is_ok_and(|p| p.exists()));
    let keep = if any_settings { ask_keep("the agents' settings files and backups")? } else { true };
    let mut changed = false;
    for spec in agents::AGENTS {
        let agent = spec.id;
        let settings = agent_settings(agent, None)?;
        let hooks = install::uninstall_for(agent, &settings, !keep)?;
        let (mcp, _) = mcp_install_or_remove(agent, None, true, home)?;
        let skills = install_skill(agent, None, true)?;
        let mut parts = Vec::new();
        if hooks > 0 { parts.push(format!("{hooks} hook entr{}", if hooks == 1 { "y" } else { "ies" })); }
        if mcp { parts.push("MCP registration".into()); }
        if !skills.is_empty() { parts.push(format!("{} instruction file{}", skills.len(), if skills.len() == 1 { "" } else { "s" })); }
        if !parts.is_empty() {
            changed = true;
            println!("{agent}: removed {}", parts.join(", "));
        }
    }
    if all {
        let canonical_home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
        match service::uninstall(None, true) {
            Ok(lines) => if lines.iter().any(|l| l.starts_with("removed ")) { changed = true; println!("removed the boot service"); },
            Err(e) => { eprintln!("veilbridge: could not remove the boot service ({e:#})."); eprintln!("fix: veilbridge service uninstall"); }
        }
        if remove_path_links(&canonical_home)? {
            changed = true;
        }
        let bin = canonical_home.join("bin/veilbridge");
        if bin.exists() && std::fs::remove_file(&bin).is_ok() {
            changed = true;
            println!("removed {}", short_home(&bin));
        }
        if remove_installer_path_lines()? { changed = true; println!("removed the installer PATH lines"); }
    }
    if confirmation && home.exists() {
        if daemon_answers(home) {
            eprintln!("{} daemon: still running; the secrets it holds may stay in its memory after {} is deleted.", ui::WARN, short_home(home));
        }
        std::fs::remove_dir_all(home).with_context(|| format!("cannot remove {}", short_home(home)))?;
        changed = true;
        println!("removed {}", short_home(home));
    }
    if !changed { println!("nothing to remove"); }
    if !all { println!("The daemon, boot service and your secrets in {} are left alone.", short_home(home)); }
    Ok(ExitCode::SUCCESS)
}

/// Asks whether to keep the settings file and backup the uninstall would delete.
pub(crate) fn keep_settings(settings: &Path) -> Result<bool> {
    if !settings.exists() {
        return Ok(false);
    }
    ask_keep(&format!("the settings file and backup for {}", settings.display()))
}

/// Asks one yes/no question about keeping something. Only a person at the terminal is
/// asked; without one, or at EOF, the files are kept.
fn ask_keep(what: &str) -> Result<bool> {
    if !ui::interactive() {
        return Ok(true);
    }
    Ok(ui::confirm(&format!("Keep {what}? "), true).unwrap_or(true))
}

/// Remove the symlinks the installer put in PATH folders under the user's home,
/// when they point at this home's binary. Never removes a file that is not ours.
fn remove_path_links(home: &Path) -> Result<bool> {
    let Some(user_home) = std::env::var_os("HOME").map(PathBuf::from) else { return Ok(false) };
    let bin = home.join("bin/veilbridge");
    let mut changed = false;
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        if !dir.starts_with(&user_home) {
            continue;
        }
        let link = dir.join("veilbridge");
        let Ok(meta) = std::fs::symlink_metadata(&link) else { continue };
        if !meta.file_type().is_symlink() {
            continue;
        }
        let Ok(target) = std::fs::read_link(&link) else { continue };
        let target = if target.is_absolute() { target } else { dir.join(target) };
        if target == bin && std::fs::remove_file(&link).is_ok() {
            changed = true;
            println!("removed {}", short_home(&link));
        }
    }
    Ok(changed)
}

/// Delete the exact PATH lines the installer added to the user's shell files.
fn remove_installer_path_lines() -> Result<bool> {
    let Some(user_home) = std::env::var_os("HOME") else { return Ok(false) };
    let user_home = PathBuf::from(user_home);
    let mut files = vec![user_home.join(".zshrc"), user_home.join(".config/fish/config.fish")];
    let bash = if cfg!(target_os = "macos") {
        [".bash_profile", ".bash_login", ".profile"].iter().map(|f| user_home.join(f)).find(|f| f.exists()).unwrap_or_else(|| user_home.join(".bash_profile"))
    } else { user_home.join(".bashrc") };
    files.push(bash);
    let mut changed = false;
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let kept: Vec<&str> = text.lines().filter(|line| {
            !(line.contains(".veilbridge/bin") && (line.starts_with("export PATH=\"") || line.starts_with("fish_add_path ")))
        }).collect();
        let next = format!("{}\n", kept.join("\n"));
        if next != text {
            std::fs::write(&file, next)?;
            changed = true;
        }
    }
    Ok(changed)
}
