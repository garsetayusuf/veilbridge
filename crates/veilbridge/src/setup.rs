//! `veilbridge setup`, the terminal menu, and the launcher behind `run` and `shell`.

use std::path::{Path, PathBuf};
use std::process::{Command as Command_, ExitCode, Stdio};

use anyhow::{Context, Result};
#[cfg(not(unix))]
use anyhow::bail;
use vb_ipc::{Body, SecretImportData};

use crate::LaunchArgs;
use crate::agents;
use crate::agents_cmd::file_bytes;
use crate::agent_settings;
use crate::client::{IpcDaemon, call, daemon_answers};
use crate::codex_trust;
use crate::default_managed_dir;
use crate::doctor;
use crate::doctor_cmd::{doctor_command, hooks_check};
use crate::errors::print_runtime_error;
use crate::install;
use crate::install_skill;
use crate::launch;
use crate::mcp_install_or_remove;
use crate::paths::{expand_home, home_abs, home_dir, short_home, socket_path};
use crate::secrets_cmd;
use crate::service;
use crate::status;
use crate::ui;
use crate::uninstall_cmd::uninstall;
use crate::where_for;


/// The front door on a terminal: a small menu. Everything but the agent runs
/// in-process; the agent is handed to a child so its own signal handling stays intact.
#[cfg(unix)]
pub(crate) fn menu() -> ExitCode {
    let home = match home_dir(None) {
        Ok(home) => home,
        Err(e) => {
            print_runtime_error(&e);
            return ExitCode::from(2);
        }
    };
    ui::install_interrupt_handler();
    ui::say(&format!("veilbridge {} · {}\n\n", env!("CARGO_PKG_VERSION"), short_home(&home)));
    print_menu();
    loop {
        let Some(answer) = ui::line("Choose [q]: ") else { return ExitCode::SUCCESS };
        match answer.trim() {
            "" | "q" => return ExitCode::SUCCESS,
            "?" => ui::say("veilbridge --help\n"),
            "1" => {
                let _ = setup(&home, None, false, false, None);
                menu_again();
            }
            "2" => {
                let _ = status::run(&home, false);
                menu_again();
            }
            "3" => {
                let _ = doctor_command(&home);
                menu_again();
            }
            "4" => {
                menu_run_agent(&home);
                menu_again();
            }
            "5" => {
                menu_secrets(&home);
                menu_again();
            }
            "6" => {
                menu_agents(&home);
                menu_again();
            }
            "7" => {
                let _ = uninstall(&home, false, false);
                menu_again();
            }
            _ => ui::say("Choose 1-7, or q to quit.\n"),
        }
    }
}

#[cfg(unix)]
fn print_menu() {
    ui::say(
        "1. Set up Veilbridge\n\
2. Show status\n\
3. Run doctor\n\
4. Run an agent\n\
5. Manage secrets\n\
6. Manage agents\n\
7. Uninstall Veilbridge\n\
q. Quit\n",
    );
}

/// One blank line after an action, then the menu again (the header is not repeated).
#[cfg(unix)]
fn menu_again() {
    ui::say("\n");
    print_menu();
}

/// Start an agent exactly as `veilbridge run <target>` would, as a child process.
#[cfg(unix)]
fn menu_run_agent(home: &Path) {
    let detected: Vec<&str> = agents::AGENTS.iter().filter(|s| doctor::which(&launch::target(s.id).program).is_some()).map(|s| s.id).collect();
    let prompt = if detected.is_empty() {
        "Agent or program to run: ".to_string()
    } else {
        format!("Agent or program to run ({}): ", detected.join(", "))
    };
    let Some(target) = ui::line(&prompt) else { return };
    let target = target.trim();
    if target.is_empty() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let _ = Command_::new(exe).arg("--home").arg(home).arg("run").arg(target).status();
}

#[cfg(unix)]
fn menu_secrets(home: &Path) {
    ui::say("\nSecrets\n");
    loop {
        ui::say("1. List secrets\n2. Add a secret\n3. Import a credential file\n4. Discover credential files\nb. Back\n\n");
        let Some(answer) = ui::line("Choose [b]: ") else { return };
        match answer.trim() {
            "" | "b" => return,
            "1" => {
                if let Err(e) = secrets_cmd::list(home) {
                    print_runtime_error(&e);
                }
            }
            "2" => {
                let Some(name) = ui::line("Secret name: ") else { return };
                let name = name.trim().to_string();
                if name.is_empty() {
                    continue;
                }
                // The value is read from the terminal with echo off, until Ctrl-D, and never printed.
                let Some(value) = ui::hidden("Value (not shown; finish with Ctrl-D): ") else { return };
                if value.is_empty() {
                    ui::say("Nothing was added.\n");
                    continue;
                }
                if let Err(e) = secrets_cmd::add_value(home, name, value, "use_only".into()) {
                    print_runtime_error(&e);
                }
            }
            "3" => {
                let Some(path) = ui::line("Credential file: ") else { return };
                let path = path.trim();
                if path.is_empty() {
                    continue;
                }
                if let Err(e) = secrets_cmd::import(home, &[expand_home(path)]) {
                    print_runtime_error(&e);
                }
            }
            "4" => {
                if let Err(e) = secrets_cmd::discover(home, None, false) {
                    print_runtime_error(&e);
                }
            }
            _ => ui::say("Choose 1-4, or b to go back.\n"),
        }
    }
}

#[cfg(unix)]
fn menu_agents(home: &Path) {
    ui::say("\nAgents\n");
    loop {
        ui::say("1. Set up agents\n2. Check an agent's hooks\nb. Back\n\n");
        let Some(answer) = ui::line("Choose [b]: ") else { return };
        match answer.trim() {
            "" | "b" => return,
            "1" => {
                let detected: Vec<bool> = agents::AGENTS.iter().map(|s| doctor::which(&launch::target(s.id).program).is_some()).collect();
                let ids: Vec<&str> = agents::AGENTS.iter().map(|s| s.id).collect();
                let Some(chosen) = ui::select_agents(&ids, &detected) else { return };
                let Ok(exe) = std::env::current_exe() else { return };
                let canonical = home_abs(home);
                for agent in chosen {
                    match set_up_agent(home, &agent, &exe, &canonical) {
                        Ok(true) => println!("{} {agent}: set up (hooks, MCP and instructions)", ui::OK),
                        Ok(false) => {}
                        Err(e) => {
                            println!("{} {agent}: {e:#}", ui::FAIL);
                            println!("fix: veilbridge hooks install {agent}");
                        }
                    }
                }
            }
            "2" => {
                let Some(name) = ui::line("Agent: ") else { return };
                let name = name.trim();
                if name.is_empty() {
                    continue;
                }
                if let Err(e) = hooks_check(name, None, None, default_managed_dir()) {
                    print_runtime_error(&e);
                }
            }
            _ => ui::say("Choose 1-2, or b to go back.\n"),
        }
    }
}

#[cfg(unix)]
pub(crate) fn run_launcher(home: &Path, target: String, args: Vec<String>, l: LaunchArgs) -> Result<ExitCode> {
    let agent = launch::target(&target).agent.unwrap_or("none");
    let where_ = where_for(agent, l.config_dir.clone(), l.system_dir, l.managed_dir)?;
    let socket = socket_path(home);
    let mut daemon = IpcDaemon { socket: socket.clone(), client: None };
    launch::run(
        launch::RunOptions {
            target,
            args,
            home: std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf()),
            where_,
            config_dir: l.config_dir.clone(),
            keep: l.keep,
            remove_only: l.remove,
            allow_unprotected: l.allow_unprotected,
            require_managed: l.require_managed,
            strict: l.strict,
            dry_run: l.dry_run,
            keep_daemon: l.keep_daemon,
            gateway: !l.no_gateway,
            egress_allow: l.egress_allow.clone(),
            dashboard: !l.no_dashboard,
            landlock: !l.no_landlock,
            require_seal: l.require_seal,
            check_every: std::time::Duration::from_secs(l.check_secs.max(1)),
            include_home: l.include_home,
            register: l.register,
            no_register: l.no_register,
        },
        &mut daemon,
        &socket,
    )
}

/// The agent ids whose program is on PATH.
#[cfg(unix)]
fn detected_agents() -> Vec<String> {
    agents::AGENTS.iter().filter(|s| doctor::which(&crate::launch::target(s.id).program).is_some()).map(|s| s.id.to_string()).collect()
}

/// Start the daemon in the background and wait until it answers. Returns whether it did.
#[cfg(unix)]
fn start_daemon(home: &Path) -> Result<bool> {
    use std::os::unix::process::CommandExt;
    if daemon_answers(home) {
        return Ok(true);
    }
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let mut cmd = Command_::new(&exe);
    cmd.arg("--home").arg(home).args(["serve", "daemon"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Its own process group: a Ctrl-C meant for setup must not stop the daemon it started.
    cmd.process_group(0);
    cmd.spawn().with_context(|| format!("cannot start the daemon for {}", short_home(home)))?;
    for _ in 0..100 {
        if daemon_answers(home) {
            return Ok(true);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Ok(false)
}

/// Whether the boot service file already starts this program for this home.
#[cfg(unix)]
fn boot_service_current(home: &Path) -> Result<bool> {
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let canonical_home = home_abs(home);
    let expected = if cfg!(target_os = "macos") {
        service::launchd_plist(&exe, &canonical_home, &canonical_home.join("daemon.log"))
    } else {
        service::systemd_unit(&exe, &canonical_home)
    };
    let (file, _) = service::status(&exe, &canonical_home, None)?;
    Ok(std::fs::read_to_string(&file).ok().as_deref() == Some(expected.as_str()))
}

/// The commands a non-interactive `setup` would run, for a user without a terminal.
/// Install hooks, MCP registration and instructions for one agent. Returns whether
/// anything changed. Prints nothing; callers report.
#[cfg(unix)]
fn set_up_agent(home: &Path, agent: &str, exe: &Path, canonical_home: &Path) -> Result<bool> {
    let settings = agent_settings(agent, None)?;
    let before_hooks = file_bytes(&settings);
    install::install_for(agent, &settings, exe, canonical_home)?;
    let hooks_changed = file_bytes(&settings) != before_hooks;
    let (mcp, _) = mcp_install_or_remove(agent, None, false, home)?;
    let skills = install_skill(agent, None, false)?;
    Ok(hooks_changed || mcp || !skills.is_empty())
}

fn setup_commands(agents: &[String], no_service: bool, import: Option<&Path>) -> String {
    let mut out = String::from("veilbridge serve daemon\n");
    if !no_service { out.push_str("veilbridge service install\n"); }
    for agent in agents { out.push_str(&format!("veilbridge hooks install {agent}\n")); }
    if let Some(file) = import { out.push_str(&format!("veilbridge secret import {}\n", short_home(file))); }
    out
}

#[cfg(unix)]
pub(crate) fn setup(home: &Path, agents_arg: Option<String>, yes: bool, no_service: bool, import: Option<PathBuf>) -> Result<ExitCode> {
    let mut no_service = no_service;
    let mut import = import;
    let mut requested: Vec<String> = match &agents_arg {
        Some(list) => list.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect(),
        None => detected_agents(),
    };
    if !yes && !ui::interactive() {
        let mut plan = Vec::new();
        for raw in &requested {
            match agents::resolve_for("hooks", raw, &[]) {
                Ok(agent) => plan.push(agent.to_string()),
                Err(e) => {
                    eprintln!("veilbridge: {e}.");
                    eprintln!("fix: veilbridge setup --yes");
                    return Ok(ExitCode::from(2));
                }
            }
        }
        print!("{}", setup_commands(&plan, no_service, import.as_deref()));
        eprintln!("veilbridge: setup needs a terminal, or run it with --yes.");
        eprintln!("fix: veilbridge setup --yes");
        return Ok(ExitCode::from(2));
    }
    // The one handler: it reports what was changed if the user interrupts a prompt.
    ui::install_interrupt_handler();
    if !yes {
        if agents_arg.is_none() {
            let detected: Vec<bool> = agents::AGENTS.iter().map(|s| doctor::which(&crate::launch::target(s.id).program).is_some()).collect();
            let ids: Vec<&str> = agents::AGENTS.iter().map(|s| s.id).collect();
            match ui::select_agents(&ids, &detected) {
                Some(list) => requested = list,
                // EOF on the terminal: stop without changing anything.
                None => {
                    println!("Nothing was changed.");
                    return Ok(ExitCode::SUCCESS);
                }
            }
        } else {
            // Explicit agents are resolved before the plan, so a typo fails the whole command.
            let mut resolved = Vec::new();
            for raw in &requested {
                match agents::resolve_for("hooks", raw, &[]) {
                    Ok(agent) => resolved.push(agent),
                    Err(e) => {
                        eprintln!("veilbridge: {e}.");
                        eprintln!("fix: veilbridge setup --yes");
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            requested = resolved;
        }
        // Only ask about the boot service when there is something to install.
        let service_current = boot_service_current(home)?;
        if !no_service && !service_current && ui::confirm("Install the boot service (starts the daemon at login)? ", true) != Some(true) {
            no_service = true;
        }
        while import.is_none() {
            let Some(path) = ui::line("Import secrets from a file? (.env or other credential file; Enter to skip): ") else { break };
            let path = path.trim();
            if path.is_empty() {
                break;
            }
            let expanded = expand_home(path);
            if expanded.is_file() {
                import = Some(expanded);
            } else {
                ui::say(&format!("No file at {}.\n", short_home(&expanded)));
            }
        }
        let mut steps = Vec::new();
        if !daemon_answers(home) {
            steps.push("start the daemon".to_string());
        }
        if !no_service && !service_current {
            steps.push("install the boot service".to_string());
        }
        for agent in &requested {
            steps.push(format!("set up {agent}"));
        }
        if let Some(file) = &import {
            steps.push(format!("import secrets from {}", short_home(file)));
        }
        if steps.is_empty() {
            println!("Nothing to set up.");
            return Ok(ExitCode::SUCCESS);
        }
        println!("Plan:");
        for step in &steps {
            println!("  {step}");
        }
        if ui::confirm("Set up now? ", true) != Some(true) {
            println!("Nothing was changed.");
            return Ok(ExitCode::SUCCESS);
        }
    }
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let canonical_home = home_abs(home);
    let mut failed = false;
    let mut changed = false;
    let mut first_agent: Option<String> = None;
    let style = ui::Style::stdout();
    let report = |level: &str, what: &str, detail: &str, fix: Option<&str>| {
        // Only the mark is colored; the step, detail and command stay plain.
        let mark = if level == ui::OK {
            style.ok(ui::OK)
        } else if level == ui::FAIL {
            style.fail(ui::FAIL)
        } else {
            style.warn(ui::WARN)
        };
        println!("{mark} {what}: {detail}");
        if let Some(fix) = fix { println!("fix: {fix}"); }
    };
    // 1. Daemon.
    if !daemon_answers(home) {
        match start_daemon(home) {
            Ok(true) => {
                changed = true;
                ui::record_change("started the daemon");
                report(ui::OK, "daemon", "started", None);
            }
            Ok(false) => {
                failed = true;
                report(ui::FAIL, "daemon", "did not answer after starting", Some("veilbridge serve daemon"));
            }
            Err(e) => {
                failed = true;
                report(ui::FAIL, "daemon", &format!("could not start ({e})"), Some("veilbridge serve daemon"));
            }
        }
    }
    // 2. Boot service: only write and load it when the service file is missing or stale.
    if !no_service && !boot_service_current(home)? {
        match service::install(&exe, &canonical_home, None, true, true) {
            Ok(_) => {
                changed = true;
                ui::record_change("installed the boot service");
                report(ui::OK, "boot service", "installed", None);
            }
            Err(e) => {
                failed = true;
                report(ui::FAIL, "boot service", &format!("{e:#}"), Some("veilbridge service install"));
            }
        }
    }
    // 3. Detected or requested agents. Each agent is independent of the others.
    for raw in &requested {
        let agent = match agents::resolve_for("hooks", raw, &[]) {
            Ok(agent) => agent,
            Err(e) => {
                failed = true;
                report(ui::FAIL, raw, &format!("{e:#}"), Some("veilbridge hooks install <agent>"));
                continue;
            }
        };
        match set_up_agent(home, &agent, &exe, &canonical_home) {
            Ok(true) => {
                changed = true;
                ui::record_change(format!("set up {agent}"));
                first_agent.get_or_insert_with(|| agent.clone());
                report(ui::OK, &agent, "set up (hooks, MCP and instructions)", None);
                if agents::spec(&agent).is_some_and(|s| s.trust == agents::TrustKind::CodexAppServer)
                    && let Err(e) = codex_trust::trust_our_hooks(&agent_settings(&agent, None)?.parent().map(Path::to_path_buf).unwrap_or_default())
                {
                    report(ui::WARN, &agent, &format!("trust failed ({e:#})"), Some(&format!("veilbridge hooks install {agent}")));
                }
            }
            Ok(false) => {}
            Err(e) => {
                failed = true;
                report(ui::FAIL, &agent, &format!("{e:#}"), Some(&format!("veilbridge hooks install {agent}")));
            }
        }
    }
    // 4. Explicit import only: --yes never imports secrets on its own.
    if let Some(file) = &import {
        match std::fs::canonicalize(file).with_context(|| format!("cannot find {}", short_home(file))) {
            Ok(abs) => match call::<SecretImportData>(home, Body::SecretImport { path: abs.display().to_string() }) {
                Ok(r) => {
                    if r.secrets > 0 {
                        changed = true;
                        ui::record_change(format!("imported {} secrets", r.secrets));
                        report(ui::OK, "secrets", &format!("{} imported from {}", r.secrets, short_home(&abs)), None);
                    }
                }
                Err(e) => {
                    failed = true;
                    report(ui::FAIL, "secrets", &format!("{e:#}"), Some(&format!("veilbridge secret import {}", short_home(&abs))));
                }
            },
            Err(e) => {
                failed = true;
                report(ui::FAIL, "secrets", &format!("{e:#}"), Some(&format!("veilbridge secret import {}", short_home(file))));
            }
        }
    }
    if !changed && !failed {
        println!("nothing to set up");
    } else {
        match first_agent {
            Some(agent) => println!("next: veilbridge run {agent}"),
            None if failed => println!("next: veilbridge doctor"),
            None => println!("next: veilbridge status"),
        }
    }
    Ok(if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

#[cfg(not(unix))]
pub(crate) fn setup(_home: &Path, _agents: Option<String>, _yes: bool, _no_service: bool, _import: Option<PathBuf>) -> Result<ExitCode> {
    bail!("setup is only available on macOS and Linux for now")
}
