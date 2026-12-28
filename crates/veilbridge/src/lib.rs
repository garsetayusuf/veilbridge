//! `veilbridge`: the daemon and its command line.
//!
//! `veilbridge serve daemon` runs the long-lived process that holds the secrets. Every
//! other command is a client that connects to it over a private local socket.
//!
//! Veilbridge: keep secrets and personal data on this machine while using AI coding agents.

pub mod agents;
pub mod codex_trust;
pub mod cursor_gateway;
pub mod dashboard;
pub mod egress;
pub mod gateway;
pub mod landlock;
pub mod hook;
pub mod instructions;
pub mod install;
#[cfg(unix)]
pub mod doctor;
#[cfg(unix)]
pub mod integrity;
#[cfg(unix)]
pub mod launch;
pub mod mcp;
pub mod service;
pub mod status;
pub mod tamper;
pub mod ui;
pub mod update;
#[cfg(unix)]
pub mod managed;

mod agents_cmd;
mod cli;
mod doctor_cmd;
mod client;
mod errors;
mod paths;
mod uninstall_cmd;
mod secrets_cmd;
mod serve_cmd;
mod setup;
mod text_tools;

use std::io::IsTerminal;
use std::process::ExitCode;

use anyhow::Result;
#[cfg(not(unix))]
use anyhow::bail;
use clap::{ColorChoice, CommandFactory, FromArgMatches};
use cli::*;
#[cfg(test)]
use agents_cmd::{default_config_dir, parse_opencode_major, system_dir_for};
pub use agents_cmd::{agent_config_env_dir, default_managed_dir};
#[cfg(test)]
pub(crate) use agents_cmd::mcp_json_file;
pub(crate) use agents_cmd::{
    agent_dir, agent_settings, install_skill, managed_hooks_active, mcp_file, mcp_install_or_remove, mcp_registered, skill_file, skill_installed,
    where_for,
};
#[cfg(test)]
use client::IpcDaemon;
pub(crate) use client::approval_request_id;
use uninstall_cmd::uninstall;
pub(crate) use doctor_cmd::doctor_lines;
use errors::{print_runtime_error, report_clap_error, report_removed};
use paths::home_dir;
pub(crate) use paths::{sh_quote, short_home, short_text, socket_path};

/// Everything `veilbridge` does, as the program's entry point: parse the command line, run it, and
/// turn the result into an exit code. The binary is a one-line call to this.
pub fn run_cli() -> ExitCode {
    // The front door: no arguments on a terminal is a menu, not an error.
    #[cfg(unix)]
    if std::env::args_os().len() == 1 && std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        return setup::menu();
    }
    // A command or flag that no longer exists is reported as removed, with its replacement.
    if let Some((what, fix)) = removed_command(std::env::args_os().skip(1)) {
        return report_removed(what, fix);
    }
    if let Some((flag, fix)) = removed_flag(std::env::args_os().skip(1)) {
        return report_removed(flag, fix);
    }
    let matches = match Cli::command().color(ColorChoice::Never).try_get_matches() {
        Ok(m) => m,
        Err(e) => return report_clap_error(e),
    };
    let cli = match Cli::from_arg_matches(&matches) {
        Ok(c) => c,
        Err(e) => return report_clap_error(e),
    };
    // The hook has its own exit-code contract with the agent, so it never goes through `run`.
    if let Command::Hook { agent, event } = &cli.command {
        return serve_cmd::run_hook(agent, event.as_deref(), cli.home.clone());
    }
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            print_runtime_error(&e);
            ExitCode::from(2)
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    let home = home_dir(cli.home)?;
    match cli.command {
        Command::Serve(ServeCommand::Daemon) => serve_cmd::daemon(&home).map(|()| ExitCode::SUCCESS),
        Command::Serve(ServeCommand::Gateway { port }) => serve_cmd::serve_gateway(home, port).map(|()| ExitCode::SUCCESS),
        Command::Hook { .. } => unreachable!("handled in main"),
        Command::Agent(AgentCommand::Install { agent, managed, config_dir, system_dir, managed_dir, register, no_register, include_home }) => {
            agents_cmd::agent_install(&home, agent, managed, config_dir, system_dir, managed_dir, register, no_register, include_home).map(|()| ExitCode::SUCCESS)
        }
        Command::Agent(AgentCommand::Remove { agent, managed, config_dir, system_dir, managed_dir }) => {
            agents_cmd::agent_remove(&home, agent, managed, config_dir, system_dir, managed_dir).map(|()| ExitCode::SUCCESS)
        }
        Command::Agent(AgentCommand::Check { agent, config_dir, system_dir, managed_dir }) => agents_cmd::agent_check(agent, config_dir, system_dir, managed_dir),
        Command::Serve(ServeCommand::CursorGateway { port, upstream }) => serve_cmd::serve_cursor_gateway(home, port, upstream).map(|()| ExitCode::SUCCESS),
        Command::Serve(ServeCommand::Egress { port }) => serve_cmd::serve_egress(home, port).map(|()| ExitCode::SUCCESS),
        Command::Serve(ServeCommand::Dashboard { port, no_open }) => serve_cmd::serve_dashboard(home, port, no_open).map(|()| ExitCode::SUCCESS),
        Command::Serve(ServeCommand::Mcp) => serve_cmd::serve_mcp(&home).map(|()| ExitCode::SUCCESS),
        Command::SealExec { argv } => serve_cmd::seal_exec(&home, argv),
        Command::Run { target, args, launch } => setup::run_launcher(&home, agents::resolve_program(&target), args, launch),
        Command::Setup { yes } => setup::setup(&home, yes),
        Command::Uninstall { all, purge } => uninstall(&home, all, purge),
        Command::Dashboard(DashboardCommand::ResetPassword) => serve_cmd::reset_password(&home).map(|()| ExitCode::SUCCESS),
        #[cfg(unix)]
        Command::Shell { launch } => {
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
            setup::run_launcher(&home, shell, Vec::new(), launch)
        }
        #[cfg(not(unix))]
        Command::Doctor => bail!("this command is only available on macOS and Linux for now"),
        #[cfg(not(unix))]
        Command::Agent(AgentCommand::Install { managed: true, .. }) | Command::Agent(AgentCommand::Remove { managed: true, .. }) | Command::Run { .. } | Command::Shell { .. } => {
            bail!("this command is only available on macOS and Linux for now")
        }
        Command::Service { action } => serve_cmd::service_command(&home, action).map(|()| ExitCode::SUCCESS),
        Command::Doctor => doctor_cmd::doctor_command(&home),
        Command::Update => serve_cmd::update_command(),
        Command::Exec { session, env, argv } => text_tools::exec(&home, session, env, argv),
        Command::Approvals(ApprovalsCommand::List) => text_tools::approvals_list(&home).map(|()| ExitCode::SUCCESS),
        Command::Approvals(ApprovalsCommand::Approve { id }) => text_tools::approvals_approve(&home, id).map(|()| ExitCode::SUCCESS),
        Command::Approvals(ApprovalsCommand::Deny { id }) => text_tools::approvals_deny(&home, id).map(|()| ExitCode::SUCCESS),
        Command::Status { json } => status::run(&home, json),
        Command::Scan { input, json, explain, scope, countries, project } => text_tools::scan(&home, input, json, explain, scope, countries, project),
        Command::Sanitize { input, project, session } => text_tools::sanitize(&home, input, project, session).map(|()| ExitCode::SUCCESS),
        Command::Display { input, project, session } => text_tools::display(&home, input, project, session).map(|()| ExitCode::SUCCESS),
        Command::Scrub { input, project, session } => text_tools::scrub(&home, input, project, session).map(|()| ExitCode::SUCCESS),
        Command::Secret(SecretCommand::Add { name, class }) => secrets_cmd::add(&home, name, class).map(|()| ExitCode::SUCCESS),
        Command::Secret(SecretCommand::Import { paths }) => secrets_cmd::import(&home, &paths).map(|()| ExitCode::SUCCESS),
        Command::Secret(SecretCommand::List) => secrets_cmd::list(&home).map(|()| ExitCode::SUCCESS),
        Command::Secret(SecretCommand::Remove { name }) => secrets_cmd::remove(&home, name).map(|()| ExitCode::SUCCESS),
        Command::Secret(SecretCommand::Discover { dir, include_home }) => secrets_cmd::discover(&home, dir, include_home),
    }
}

#[cfg(test)]
mod tests {
    use super::{IpcDaemon, parse_opencode_major};
    use crate::hook::Daemon;
    use vb_ipc::{Body, Outcome, Response, SecretListData, ServeConfig, Server, PROTOCOL_VERSION};

    #[test]
    fn config_dir_is_exported_to_the_agent_that_reads_it() {
        use std::path::Path;
        assert_eq!(super::agent_config_env_dir("opencode", Path::new("/c")), Some(("OPENCODE_CONFIG_DIR", std::path::PathBuf::from("/c"))));
        assert_eq!(super::agent_config_env_dir("gemini-cli", Path::new("/h/.gemini")), Some(("GEMINI_CLI_HOME", std::path::PathBuf::from("/h"))));
        assert_eq!(super::agent_config_env_dir("claude-code", Path::new("/c")), Some(("CLAUDE_CONFIG_DIR", std::path::PathBuf::from("/c"))));
        assert_eq!(super::agent_config_env_dir("not-an-agent", Path::new("/c")), None);
    }

    #[test]
    fn opencode_follows_xdg_config_home_and_the_others_do_not() {
        use std::ffi::OsStr;
        let spec = |id| super::agents::spec(id).unwrap();
        let home = OsStr::new("/home/u");
        let xdg = OsStr::new("/xdg");
        assert_eq!(super::default_config_dir(spec("opencode"), home, Some(xdg)), std::path::PathBuf::from("/xdg/opencode"));
        assert_eq!(super::default_config_dir(spec("opencode"), home, None), std::path::PathBuf::from("/home/u/.config/opencode"));
        assert_eq!(super::default_config_dir(spec("claude-code"), home, Some(xdg)), std::path::PathBuf::from("/home/u/.claude"));
    }

    #[test]
    fn the_system_dir_comes_from_the_spec_and_an_argument_wins() {
        if std::env::var_os("VEILBRIDGE_SYSTEM_DIR").is_some() {
            return;
        }
        for spec in super::agents::AGENTS {
            let macos = if cfg!(target_os = "macos") { spec.system_dir_macos.map(std::path::PathBuf::from) } else { None };
            let expected = macos.unwrap_or_else(|| std::path::PathBuf::from(spec.system_dir_linux));
            assert_eq!(super::system_dir_for(spec.id, None).unwrap(), expected, "{}", spec.id);
        }
        assert_eq!(super::system_dir_for("claude-code", Some("/given".into())).unwrap(), std::path::PathBuf::from("/given"));
        assert_eq!(super::system_dir_for("not-an-agent", None).unwrap(), std::path::PathBuf::from("/etc/codex"));
    }

    #[test]
    fn every_launch_flag_still_parses() {
        use clap::Parser;
        let argv = ["veilbridge", "--home", "/tmp/h", "run", "--keep", "A", "--keep", "B*", "--dry-run", "claude-code", "--", "-p", "hi"];
        let cli = super::Cli::try_parse_from(argv).unwrap();
        match cli.command {
            super::Command::Run { target, args, launch } => {
                assert_eq!(target, "claude-code");
                assert_eq!(args, ["-p", "hi"]);
                assert_eq!(launch.keep, ["A", "B*"]);
                assert!(launch.dry_run);
            }
            _ => panic!("expected run"),
        }
    }

    #[test]
    fn run_and_shell_take_exactly_keep_and_dry_run() {
        use clap::CommandFactory;
        let cmd = super::Cli::command();
        assert!(cmd.get_arguments().any(|a| a.get_long() == Some("home") && a.is_global_set()), "--home must stay global");
        for name in ["run", "shell"] {
            let sub = cmd.get_subcommands().find(|c| c.get_name() == name).unwrap();
            let mut longs: Vec<String> = sub.get_arguments().filter_map(clap::Arg::get_long).map(|l| format!("--{l}")).collect();
            longs.sort();
            assert_eq!(longs, ["--dry-run", "--keep"], "{name}");
        }
    }

    #[test]
    fn every_removed_flag_is_reported_with_its_replacement() {
        let argv = |a: &[&str]| a.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
        for (command, flag, fix) in super::cli::REMOVED_FLAGS {
            let mut words: Vec<&str> = command.split_whitespace().collect();
            words.push(flag);
            assert_eq!(super::cli::removed_flag(argv(&words)), Some((*flag, *fix)), "{command} {flag}");
            let with_value = format!("{flag}=value");
            *words.last_mut().unwrap() = &with_value;
            assert_eq!(super::cli::removed_flag(argv(&words)), Some((*flag, *fix)), "{command} {with_value}");
            // After `--` it belongs to a launched program.
            words.pop();
            words.push("--");
            words.push(flag);
            assert_eq!(super::cli::removed_flag(argv(&words)), None, "{command} -- {flag}");
        }
        // A global option's value is not read as the command.
        assert_eq!(super::cli::removed_flag(argv(&["--home", "run", "--dry-run"])), None);
        // A flag another command still takes is not reported.
        assert_eq!(super::cli::removed_flag(argv(&["agent", "install", "claude-code", "--config-dir", "/tmp/x"])), None);
    }

    #[test]
    fn only_the_intended_commands_are_hidden() {
        use clap::CommandFactory;
        let mut cmd = super::Cli::command();
        let mut hidden: Vec<String> = cmd.get_subcommands_mut().filter(|c| c.is_hide_set()).map(|c| c.get_name().to_string()).collect();
        hidden.sort();
        // Agents run `hook`; `seal-exec` is the launcher's sealing helper. Anything else
        // hidden must be added here on purpose.
        assert_eq!(hidden, ["hook", "seal-exec"]);
    }

    #[test]
    fn short_and_long_help_list_the_same_flags_for_every_command() {
        use clap::CommandFactory;
        fn options(text: &str) -> Vec<String> {
            text.lines()
                .filter_map(|line| {
                    let line = line.trim_start();
                    line.starts_with("--").then(|| line.split_whitespace().next().unwrap().trim_end_matches(',').to_string())
                })
                .collect()
        }
        fn walk(cmd: &clap::Command, path: &str) {
            let short = options(&cmd.clone().render_help().to_string());
            let long = options(&cmd.clone().render_long_help().to_string());
            assert_eq!(short, long, "{path}: -h and --help list different flags");
            for sub in cmd.get_subcommands() {
                // clap's own help subcommand has nothing to compare.
                if sub.get_name() == "help" {
                    continue;
                }
                walk(sub, &format!("{path} {}", sub.get_name()));
            }
        }
        walk(&super::Cli::command(), "veilbridge");
    }

    #[test]
    fn grouped_help_lists_every_command() {
        use clap::CommandFactory;
        let mut cmd = super::Cli::command();
        let mut expected: Vec<String> = cmd
            .get_subcommands_mut()
            // `help` is clap's own subcommand, not one of the grouped commands.
            .filter(|c| !c.is_hide_set() && c.get_name() != "help")
            .map(|c| c.get_name().to_string())
            .collect();
        expected.sort();
        let help = cmd.render_help().to_string();
        // The footer now also lists the environment variables; only the commands part
        // is compared with the enum.
        let help = help.split("Environment (read by the CLI):").next().unwrap_or(&help).to_string();
        let mut listed: Vec<String> = help
            .lines()
            .filter_map(|l| l.strip_prefix("  "))
            .filter(|l| l.split(':').next().is_some_and(|g| g.chars().next().is_some_and(char::is_uppercase)))
            .filter(|l| l.contains(": "))
            .flat_map(|l| l.split_once(':').expect("filtered for a colon").1.split(','))
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .collect();
        listed.sort();
        assert_eq!(listed, expected, "the grouped command list and the CLI disagree");
    }

    #[test]
    fn opencode_version_output_from_both_majors_parses() {
        assert_eq!(parse_opencode_major("1.19.6\n"), 1);
        assert_eq!(parse_opencode_major("v2.6.4\n"), 2);
        assert_eq!(parse_opencode_major("opencode v2.6.4\n"), 2);
        assert_eq!(parse_opencode_major("opencode 3.0.0-beta\n"), 3);
        assert_eq!(parse_opencode_major("unknown\n"), 1);
    }

    #[test]
    fn hook_daemon_reconnects_after_an_idle_connection_is_closed() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("daemon.sock");
        let listener = vb_ipc::bind(&socket).unwrap();
        let server = Server::start(listener, socket.clone(), ServeConfig::default(), |req| Response {
            v: PROTOCOL_VERSION,
            id: req.id,
            outcome: Outcome::ok(&SecretListData { secrets: vec![] }),
        })
        .unwrap();
        let mut daemon = IpcDaemon { socket, client: None };
        assert!(daemon.call(Body::SecretList).unwrap().into_data::<SecretListData>().is_ok());
        // Longer than the daemon's connection read timeout: the cached connection is gone.
        std::thread::sleep(std::time::Duration::from_millis(2400));
        assert!(daemon.call(Body::SecretList).unwrap().into_data::<SecretListData>().is_ok());
        drop(server);
    }
}
