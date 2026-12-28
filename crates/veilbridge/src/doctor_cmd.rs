//! `veilbridge doctor` and the hook check it shares with the dashboard.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command as Command_, ExitCode, Stdio};

use anyhow::{Context, Result, bail};
use vb_ipc::{Body, Client, StatusData};

use crate::agents;
use crate::agent_settings;
use crate::agents_cmd::{default_managed_dir, where_for};
use crate::client::daemon_answers;
use crate::doctor;
use crate::install;
use crate::integrity;
use crate::managed;
use crate::paths::{home_abs, short_text, socket_path};
use crate::service;
use crate::ui;


/// `veilbridge doctor`: the report, then (on a terminal only) an offer to apply the
/// safe fixes one by one.
#[cfg(unix)]
pub(crate) fn doctor_command(home: &Path) -> Result<ExitCode> {
    let managed = default_managed_dir();
    let lines = doctor_lines(home, &managed)?;
    let (text, bad) = doctor::render(&lines);
    print!("{text}");
    if !(std::io::stdout().is_terminal() && ui::interactive()) {
        return Ok(if bad { ExitCode::from(1) } else { ExitCode::SUCCESS });
    }
    // The safe fixes, one exact command each, in report order.
    let mut fixes: Vec<(String, String)> = Vec::new();
    for l in &lines {
        let Some(fix) = &l.fix else { continue };
        if safe_fix(&l.what, fix) && !fixes.iter().any(|(_, c)| c == fix) {
            fixes.push((l.what.clone(), fix.clone()));
        }
    }
    if fixes.is_empty() {
        return Ok(if bad { ExitCode::from(1) } else { ExitCode::SUCCESS });
    }
    ui::install_interrupt_handler();
    if ui::confirm("Apply fixes? ", false) != Some(true) {
        return Ok(if bad { ExitCode::from(1) } else { ExitCode::SUCCESS });
    }
    for (what, command) in &fixes {
        eprintln!("fix: {command}");
        match apply_fix(home, what, command) {
            Ok(()) => eprintln!("{} fix: {command}", ui::OK),
            Err(e) => {
                eprintln!("{} fix: {command}", ui::FAIL);
                for line in format!("{e:#}").lines() {
                    eprintln!("  {line}");
                }
            }
        }
    }
    eprintln!("next: veilbridge doctor");
    let lines = doctor_lines(home, &managed)?;
    let (text, bad) = doctor::render(&lines);
    print!("\n{text}");
    Ok(if bad { ExitCode::from(1) } else { ExitCode::SUCCESS })
}

/// The doctor's checks for this machine: the daemon's answer, the boot service and the
/// hooks of every agent. Shared by `veilbridge doctor` and the dashboard, so the two
/// cannot drift. Unix only, like the checks themselves.
#[cfg(unix)]
pub(crate) fn doctor_lines(home: &Path, managed_dir: &Path) -> Result<Vec<doctor::Line>> {
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let up = Client::connect(&socket_path(home)).ok().and_then(|mut c| c.call(Body::Status).ok().and_then(|o| o.into_data::<StatusData>().ok())).map(|s| s.secrets);
    let service = if service::require_supported().is_ok() {
        service::status(&exe, &std::fs::canonicalize(home).unwrap_or(home.to_path_buf()), None).ok().map(|(_, s)| s)
    } else {
        None
    };
    let where_ = |agent: &str| {
        where_for(agent, None, None, managed_dir.to_path_buf()).unwrap_or_else(|_| integrity::Where {
            config_dir: PathBuf::new(),
            paths: managed::Paths { system_dir: PathBuf::new(), managed_dir: managed_dir.to_path_buf() },
            project: PathBuf::new(),
        })
    };
    Ok(doctor::run(home, up, &where_, service))
}

/// Check one agent's hooks: one result line, the problems under it, one fix line.
#[cfg(unix)]
pub(crate) fn hooks_check(agent: &str, config_dir: Option<PathBuf>, system_dir: Option<PathBuf>, managed_dir: PathBuf) -> Result<ExitCode> {
    let agent = agents::resolve_for("hooks", agent, &[])?;
    let w = where_for(&agent, config_dir, system_dir, managed_dir)?;
    let v = integrity::check(&agent, &w);
    let style = ui::Style::stdout();
    match (v.layer, v.ok()) {
        (Some(integrity::Layer::Managed), true) => println!("{} {agent}: hooks installed as managed hooks (system-wide; user-level hooks cannot override them)", style.ok(ui::OK)),
        (Some(_), true) => println!("{} {agent}: hooks installed as user-level hooks", style.ok(ui::OK)),
        (Some(integrity::Layer::Managed), false) => println!("{} {agent}: managed hooks are installed but not intact", style.fail(ui::FAIL)),
        (Some(_), false) => println!("{} {agent}: hooks are installed but not intact", style.fail(ui::FAIL)),
        (None, _) => println!("{} {agent}: no Veilbridge hooks found", style.fail(ui::FAIL)),
    }
    for p in &v.problems {
        // The summary already says "no Veilbridge hooks"; the detail keeps only where and why.
        let p = p.strip_prefix("no Veilbridge hooks: ").unwrap_or(p);
        println!("  {}", short_text(p));
    }
    if !v.ok() {
        println!("fix: veilbridge hooks install {agent}");
    }
    Ok(if v.ok() { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

/// The fixes doctor may apply by itself: nothing that needs root, restores a value or
/// changes a secret.
#[cfg(unix)]
fn safe_fix(what: &str, fix: &str) -> bool {
    fix == "veilbridge serve daemon"
        || fix == "veilbridge service install"
        || (agents::resolve(what).is_some() && fix.starts_with("veilbridge hooks install ") && !fix.contains("--managed"))
        || (what == "home folder" && fix.starts_with("chmod 700 "))
}

#[cfg(unix)]
fn apply_fix(home: &Path, what: &str, command: &str) -> Result<()> {
    use std::os::unix::process::CommandExt;
    if command == "veilbridge serve daemon" {
        if daemon_answers(home) {
            return Ok(());
        }
        let exe = std::env::current_exe().context("cannot find this program's own path")?;
        let mut cmd = Command_::new(exe);
        cmd.arg("--home").arg(home).args(["serve", "daemon"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // Its own process group: a Ctrl-C meant for the doctor must not stop the daemon.
        cmd.process_group(0);
        cmd.spawn().context("cannot start the daemon")?;
        for _ in 0..100 {
            if daemon_answers(home) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        bail!("the daemon did not answer after starting");
    }
    if command == "veilbridge service install" {
        service::require_supported()?;
        let exe = std::env::current_exe().context("cannot find this program's own path")?;
        let canonical = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
        service::install(&exe, &canonical, None, true, daemon_answers(home))?;
        return Ok(());
    }
    if let Some(agent) = command.strip_prefix("veilbridge hooks install ") {
        // No credential-file registration here: doctor only installs the hooks it found missing.
        let agent = agents::resolve_for("hooks", agent, &[])?;
        let settings = agent_settings(&agent, None)?;
        let exe = std::env::current_exe().context("cannot find this program's own path")?;
        let canonical = home_abs(home);
        install::install_for(&agent, &settings, &exe, &canonical)?;
        return Ok(());
    }
    if what == "home folder" && command.starts_with("chmod 700 ") {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(home, std::fs::Permissions::from_mode(0o700))?;
        return Ok(());
    }
    bail!("no safe way to run this fix");
}
