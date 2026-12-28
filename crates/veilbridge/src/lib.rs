//! `veilbridge`: the daemon and its command line.
//!
//! `veilbridge serve daemon` runs the long-lived process that holds the secrets. Every
//! other command is a client that connects to it over a private local socket.
//!
//! Veilbridge: keep secrets and personal data on this machine while using AI coding agents.

use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::{Command as Command_, ExitCode, Stdio};
use std::sync::{Arc, Mutex};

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

use anyhow::{Context, Result, bail};
use clap::{ColorChoice, CommandFactory, FromArgMatches, Parser, Subcommand};
use vb_core::Core;
use vb_ipc::{
    Body, Client, DiscoverData, IpcError, Outcome, PROTOCOL_VERSION, Response, SanitizeData, ScanData, SecretAddData, SecretImportData, SecretListData,
    SecretRemoveData, ServeConfig, Server, StatusData, bind,
};

/// The commands a new user needs first.
const QUICK_START: &str = "\
Quick start:
  veilbridge setup
  veilbridge doctor
  veilbridge hooks install claude-code
  veilbridge run claude-code
";

/// The command groups shown after the options by `--help`. The
/// hidden `hook` command (agents run it) is left out on purpose. Kept in sync with the
/// enum by `grouped_help_lists_every_command`.
const HELP_FOOTER: &str = "\
Commands (each has its own --help; `veilbridge help <command>` prints it):
  Start:      setup, status, doctor
  Use:        run, shell, secret, approvals
  Agents:     hooks, mcp, skill
  Tools:      scan, sanitize, scrub, display, exec
  System:     serve, service, dashboard, update, uninstall";

/// Keep secrets and personal data on this machine while using AI coding agents.
#[derive(Parser)]
#[command(
    name = "veilbridge",
    version,
    about,
    long_about = None,
    // The default template prints the subcommands as one flat list; the grouped list
    // above replaces it, so the template leaves that section out.
    help_template = "{about-with-newline}\n{usage-heading} {usage}\n\n{before-help}{options}{after-help}",
    before_help = QUICK_START,
    after_help = HELP_FOOTER,
)]
struct Cli {
    /// Where the daemon keeps its key, vault and socket (default: $VEILBRIDGE_HOME, else ~/.veilbridge).
    #[arg(long, global = true, value_name = "DIR")]
    home: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run one of the long-lived processes: the daemon, the gateway, the egress proxy,
    /// the dashboard or the MCP server.
    #[command(subcommand)]
    Serve(ServeCommand),
    /// Run a command in the broker: alias references in its arguments are resolved
    /// by the daemon for this session, and its output comes back sanitized.
    Exec {
        /// Session whose aliases may be resolved (default: $VEILBRIDGE_SESSION).
        #[arg(long)]
        session: Option<String>,
        /// Extra environment for the command, NAME=value (values may reference aliases).
        /// Values given here are visible to `ps` and in your shell history; prefer a
        /// placeholder (NAME=<S1>) or the agent's own environment.
        #[arg(long = "env", value_name = "NAME=VALUE")]
        env: Vec<String>,
        /// The command and its arguments, after `--`.
        #[arg(last = true, required = true)]
        argv: Vec<String>,
    },
    /// Approve or deny value restorations requested under `mode = "human_only"`.
    #[command(subcommand)]
    Approvals(ApprovalsCommand),
    /// Internal: apply file sealing to this process, then exec the command.
    /// The launcher starts agents through it; not meant to be run by hand.
    #[command(hide = true)]
    SealExec {
        /// The command and its arguments, after `--`.
        #[arg(last = true, required = true)]
        argv: Vec<String>,
    },
    /// Show whether the daemon is running and what it holds, plus the service, the
    /// dashboard, refusals and each agent's hooks. Read-only: doctor is the command
    /// that diagnoses and fixes.
    Status {
        /// Print the snapshot as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Find secrets in a file or standard input. Exits 1 if any are found.
    Scan {
        /// A file to read, or `-` for standard input.
        #[arg(default_value = "-")]
        input: String,
        /// Print the result as JSON.
        #[arg(long)]
        json: bool,
        /// Also name the rule that matched each detection (never a value).
        #[arg(long)]
        explain: bool,
        /// Only report personal data from these region groups (comma-separated:
        /// EU, EEA, EMEA, APAC, LATAM, NA). Global kinds (email, card, ...) always pass.
        #[arg(long, value_name = "GROUPS")]
        scope: Option<String>,
        /// Only report personal data from these ISO 3166-1 alpha-2 countries
        /// (comma-separated), in addition to --scope.
        #[arg(long, value_name = "CODES")]
        countries: Option<String>,
        /// The project the text belongs to (default: the current directory).
        #[arg(long)]
        project: Option<String>,
    },
    /// Print a file or standard input with every secret replaced by a placeholder.
    Sanitize {
        #[arg(default_value = "-")]
        input: String,
        #[arg(long)]
        project: Option<String>,
        /// Placeholders are stable within a session and numbered from 1 in each new one.
        #[arg(long, default_value = "default")]
        session: String,
    },
    /// Restore reversible values for a user-facing display only (never for the agent):
    /// the same display policy and value classes as Claude Code's MessageDisplay hook.
    /// Secrets and redacted values are never restored.
    Display {
        #[arg(default_value = "-")]
        input: String,
        #[arg(long)]
        project: Option<String>,
        /// Session whose reversible aliases may be shown (required: aliases are
        /// restored from that session).
        #[arg(long)]
        session: String,
    },
    /// Replace registered secret values (raw and encoded copies) in a file or standard
    /// input with placeholders, leaving ordinary text untouched. For scrubbing a stored
    /// transcript or log after the fact; `veilbridge run` does this for its agent's
    /// transcript folders on exit.
    Scrub {
        #[arg(default_value = "-")]
        input: String,
        #[arg(long)]
        project: Option<String>,
        /// Session the placeholders belong to (default: scrub).
        #[arg(long, default_value = "scrub")]
        session: String,
    },
    /// Manage the secrets the daemon knows.
    #[command(subcommand)]
    Secret(SecretCommand),
    /// Handle one event from a coding agent's hooks. Not run by hand: the agent runs it.
    #[command(hide = true)]
    Hook {
        /// The agent: claude-code, codex, gemini-cli, copilot-cli, cursor, or `shim` (the OpenCode and oh-my-pi plugins).
        agent: String,
        /// The event, for an agent whose payloads do not name it (copilot-cli, cursor, shim).
        event: Option<String>,
    },
    /// Install, remove or check Veilbridge's hooks in a coding agent's settings.
    #[command(subcommand)]
    Hooks(HooksCommand),
    /// Start a coding agent with the secrets taken out of its environment, after checking
    /// that its hooks are in place, and keep checking while it runs.
    #[command(after_help = "More flags (locations, sealing, tuning): veilbridge run --help")]
    Run {
        /// claude-code, codex, gemini-cli, copilot-cli, opencode, omp or cursor (hooks are
        /// checked), or any other program (only its environment is scrubbed).
        target: String,
        /// Arguments for the agent, after `--`.
        #[arg(last = true)]
        args: Vec<String>,
        #[command(flatten)]
        launch: LaunchArgs,
    },
    /// Start a shell with the secrets taken out of its environment, for agents Veilbridge
    /// has no hooks for.
    #[command(after_help = "More flags (locations, sealing, tuning): veilbridge shell --help")]
    Shell {
        #[command(flatten)]
        launch: LaunchArgs,
    },
    /// The MCP server, and its registration with an agent.
    #[command(subcommand)]
    Mcp(McpCommand),
    /// The local web dashboard's settings.
    #[command(subcommand)]
    Dashboard(DashboardCommand),
    /// Tell an agent to use the MCP `read_file` tool for files that may hold credentials.
    #[command(subcommand)]
    Skill(SkillCommand),
    /// Check the whole setup (home folder, daemon, boot service, every agent) and say how to fix
    /// what is wrong. Exits 1 if something is.
    Doctor,
    /// Replace this program with a published release (checksum-verified), without reinstalling.
    Update {
        /// Only report whether a newer release exists; change nothing.
        #[arg(long)]
        check: bool,
        /// The release tag to install (default: latest; pre-releases must be named).
        #[arg(long)]
        version: Option<String>,
        /// The releases URL (for mirrors and tests).
        #[arg(long)]
        base_url: Option<String>,
        /// Install here instead of replacing this binary.
        #[arg(long)]
        dest: Option<PathBuf>,
        /// Restart the installed daemon service after updating.
        #[arg(long)]
        restart: bool,
    },
    /// Start the daemon at login or boot: a systemd user service on Linux, a launchd agent on macOS.
    Service {
        /// What to do: install, uninstall or status.
        #[arg(value_enum)]
        action: ServiceAction,
        /// Write the service file here instead of the usual folder (for tests and packaging).
        #[arg(long, value_name = "DIR")]
        dir: Option<PathBuf>,
        /// Write the file but do not tell systemd or launchd about it.
        #[arg(long)]
        no_activate: bool,
    },
    /// Set up the daemon, boot service and the coding agents on this machine.
    Setup {
        /// Comma-separated agent ids (default: the agents installed here).
        #[arg(long, value_name = "A,B")]
        agents: Option<String>,
        /// Do not ask anything: detect agents and boot service. Imports only with --import.
        #[arg(long)]
        yes: bool,
        /// Do not install the boot service.
        #[arg(long)]
        no_service: bool,
        /// Import secrets from this file (never done automatically).
        #[arg(long, value_name = "FILE")]
        import: Option<PathBuf>,
    },
    /// Remove Veilbridge from every agent on this machine: its hooks, MCP registration and skill.
    Uninstall {
        /// Also remove the boot service, the installed binary and the PATH lines the installer added.
        #[arg(long)]
        all: bool,
        /// Also delete the vault and root key; ask for 'delete my secrets' on a terminal.
        #[arg(long)]
        purge: bool,
    },
}

#[derive(Subcommand)]
enum HooksCommand {
    /// Install Veilbridge's hooks into a coding agent's settings.
    Install {
        #[arg(help = agents::AGENT_HELP)]
        agent: String,
        /// The agent's config folder (default: its own variable, such as $CLAUDE_CONFIG_DIR or $CODEX_HOME, else its folder under your home).
        #[arg(long, value_name = "DIR")]
        config_dir: Option<PathBuf>,
        /// Install as managed hooks, set by the system and not by the user: an agent
        /// running as you cannot switch them off or edit them. Needs root. All seven
        /// agents (oh-my-pi through a root-owned wrapper). This is the setting to rely on.
        #[arg(long)]
        managed: bool,
        /// With --managed: the system config folder (default /etc/claude-code, /etc/codex,
        /// /etc/gemini-cli, /etc/github-copilot or /etc/cursor, or the macOS equivalent).
        #[arg(long, value_name = "DIR")]
        system_dir: Option<PathBuf>,
        /// With --managed: where the hook program and wrapper go (default /opt/veilbridge/managed).
        #[arg(long, value_name = "DIR", default_value = "/opt/veilbridge/managed")]
        managed_dir: PathBuf,
        /// Register the secrets of credential files found in this project (asks first on a terminal).
        #[arg(long)]
        register: bool,
        /// Never register credential files.
        #[arg(long, conflicts_with = "register")]
        no_register: bool,
        /// With registration: also look for credential files in your home folder.
        #[arg(long)]
        include_home: bool,
    },
    /// Remove Veilbridge's hooks from a coding agent's settings, leaving everything else.
    Uninstall {
        #[arg(help = agents::AGENT_HELP)]
        agent: String,
        #[arg(long, value_name = "DIR")]
        config_dir: Option<PathBuf>,
        /// Remove the managed hooks.
        #[arg(long)]
        managed: bool,
        #[arg(long, value_name = "DIR")]
        system_dir: Option<PathBuf>,
        #[arg(long, value_name = "DIR", default_value = "/opt/veilbridge/managed")]
        managed_dir: PathBuf,
    },
    /// Check that an agent's hooks are installed, intact and not switched off.
    Check {
        #[arg(help = agents::AGENT_HELP)]
        agent: String,
        #[arg(long, value_name = "DIR")]
        config_dir: Option<PathBuf>,
        #[arg(long, value_name = "DIR")]
        system_dir: Option<PathBuf>,
        #[arg(long, value_name = "DIR", default_value = "/opt/veilbridge/managed")]
        managed_dir: PathBuf,
    },
}

#[derive(Subcommand)]
enum ServeCommand {
    /// Run the daemon in the foreground. Stop it with Ctrl-C.
    Daemon,
    /// Run the provider gateway: sanitizes model requests, then forwards them upstream.
    Gateway {
        /// Port to listen on (0 = ephemeral; the chosen port is printed).
        #[arg(long, default_value_t = 0)]
        port: u16,
        /// Anthropic upstream base URL.
        #[arg(long)]
        upstream_anthropic: Option<String>,
        /// OpenAI upstream base URL.
        #[arg(long)]
        upstream_openai: Option<String>,
        /// Google upstream base URL.
        #[arg(long)]
        upstream_google: Option<String>,
    },
    /// Run the Cursor gateway: Cursor's Connect-RPC traffic is sanitized, then
    /// forwarded to its endpoint. `veilbridge run cursor` starts one per run.
    CursorGateway {
        /// Port to listen on (0 = ephemeral; the chosen port is printed).
        #[arg(long, default_value_t = 0)]
        port: u16,
        /// The Cursor endpoint to forward to (the CLI's own `--endpoint`).
        #[arg(long)]
        upstream: String,
    },
    /// Run the egress proxy: only allowlisted hosts may be reached directly, and
    /// plain-HTTP bodies are scanned for secrets. `veilbridge run` starts one per run.
    Egress {
        /// Port to listen on (0 = ephemeral; the chosen port is printed).
        #[arg(long, default_value_t = 0)]
        port: u16,
        /// A host the agent may reach directly (repeatable; subdomains included).
        #[arg(long = "allow", value_name = "HOST")]
        allow: Vec<String>,
    },
    /// Run the local web dashboard: a loopback-only page and API for the daemon.
    /// `veilbridge run` starts one per run.
    Dashboard {
        /// Port to listen on (0 = ephemeral; the chosen port is printed).
        #[arg(long, default_value_t = 8666)]
        port: u16,
        /// Do not open the dashboard in a browser.
        #[arg(long)]
        no_open: bool,
    },
    /// Run the MCP server on stdio: tools that return files with secrets replaced by
    /// placeholders. An agent starts this itself; see `mcp install`.
    Mcp,
}

#[derive(Subcommand)]
enum McpCommand {
    /// Register the MCP server with an agent, so it can read files with secrets replaced by placeholders.
    Install {
        #[arg(help = agents::AGENT_HELP)]
        agent: String,
        #[arg(long, value_name = "DIR")]
        config_dir: Option<PathBuf>,
    },
    /// Remove the MCP server from an agent, leaving everything else in its file.
    Remove {
        /// claude-code, codex, gemini-cli, copilot-cli, opencode, omp or cursor.
        agent: String,
        #[arg(long, value_name = "DIR")]
        config_dir: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum DashboardCommand {
    /// Reset the dashboard account's password. The new password is read twice from
    /// standard input, never from the command line; existing sessions end when the
    /// dashboard restarts.
    ResetPassword,
}

/// The instruction an agent is told to read, in the place that agent reads its standing
/// instructions: a skill for Claude Code, a rule for Cursor, and a marked block in the
/// instructions file of the others. This asks the agent; the hooks are what enforce.
#[derive(Subcommand)]
enum SkillCommand {
    /// Write the instructions for an agent.
    Install {
        #[arg(help = agents::AGENT_HELP)]
        agent: String,
        #[arg(long, value_name = "DIR")]
        config_dir: Option<PathBuf>,
    },
    /// Remove the instructions from an agent.
    Remove {
        #[arg(help = agents::AGENT_HELP)]
        agent: String,
        #[arg(long, value_name = "DIR")]
        config_dir: Option<PathBuf>,
    },
}

/// What to do with the boot service.
#[derive(clap::ValueEnum, Clone, Copy)]
enum ServiceAction {
    /// Write the service file and start it now and at every login.
    Install,
    /// Stop it and remove the service file.
    Uninstall,
    /// Say whether the service file is there and what the service manager thinks of it.
    Status,
}

/// Options shared by `run` and `shell`, in five help groups. `-h` shows only the
/// everyday ones; `--help` shows every flag.
#[derive(clap::Args)]
struct LaunchArgs {
    /// The agent's config folder (default: $CLAUDE_CONFIG_DIR or ~/.claude, $CODEX_HOME or ~/.codex).
    #[arg(long, value_name = "DIR", help_heading = "Locations", hide_short_help = true)]
    config_dir: Option<PathBuf>,
    /// Where system-wide hooks are installed (default as for `hooks install --managed`).
    #[arg(long, value_name = "DIR", help_heading = "Locations", hide_short_help = true)]
    system_dir: Option<PathBuf>,
    #[arg(long, value_name = "DIR", default_value = "/opt/veilbridge/managed", help_heading = "Locations", hide_short_help = true)]
    managed_dir: PathBuf,
    /// A variable to leave alone, or a prefix ending in `*`. The agent's own provider
    /// credentials are always left alone. Repeatable.
    #[arg(long = "keep", value_name = "NAME", help_heading = "Environment")]
    keep: Vec<String>,
    /// Remove scrubbed variables instead of replacing them with placeholders.
    #[arg(long, help_heading = "Environment")]
    remove: bool,
    /// Show what would be scrubbed, then stop. Prints names, never values.
    #[arg(long, help_heading = "Environment")]
    dry_run: bool,
    /// The same as `strict = "required"` in the policy, for this run: managed hooks,
    /// a gateway-mediated and file-sealed run. A policy can only be stricter.
    #[arg(long, help_heading = "Protection", conflicts_with_all = ["allow_unprotected", "no_landlock"])]
    strict: bool,
    /// Start the agent even if its hooks are not in place.
    #[arg(long, help_heading = "Protection")]
    allow_unprotected: bool,
    /// Refuse unless the hooks are installed as managed hooks.
    #[arg(long, help_heading = "Protection", hide_short_help = true)]
    require_managed: bool,
    /// Refuse to start unless file sealing is in place (a strict mode).
    #[arg(long, help_heading = "Protection", hide_short_help = true)]
    require_seal: bool,
    /// Do not seal the agent's file access with Landlock (Linux): the daemon's
    /// key and vault are then protected only by the hooks.
    #[arg(long, help_heading = "Protection", hide_short_help = true)]
    no_landlock: bool,
    /// Do not start the provider gateway for this run (hooks still apply).
    #[arg(long, help_heading = "Services")]
    no_gateway: bool,
    /// Do not start the local web dashboard for this run.
    #[arg(long, help_heading = "Services")]
    no_dashboard: bool,
    /// A host the agent may reach directly through the egress proxy (repeatable;
    /// subdomains included). Added to the agent's default allowlist.
    #[arg(long = "egress-allow", value_name = "HOST", help_heading = "Services")]
    egress_allow: Vec<String>,
    /// Leave a daemon that this command started running when the agent exits.
    #[arg(long, help_heading = "Services", hide_short_help = true)]
    keep_daemon: bool,
    /// Seconds between checks of the hooks while the agent runs.
    #[arg(long, default_value_t = 5, help_heading = "Tuning", hide_short_help = true)]
    check_secs: u64,
    /// Register the secrets of credential files found in this project (asks first on a terminal).
    #[arg(long, help_heading = "Registration")]
    register: bool,
    /// Never register credential files.
    #[arg(long, conflicts_with = "register", help_heading = "Registration")]
    no_register: bool,
    /// With registration: also look for credential files in your home folder.
    #[arg(long, help_heading = "Registration")]
    include_home: bool,
}

#[derive(Subcommand)]
enum ApprovalsCommand {
    /// List pending and recent human-only restore requests.
    List,
    /// Approve one request (the waiting command then runs once).
    Approve {
        id: u64,
    },
    /// Deny one request.
    Deny {
        id: u64,
    },
}

#[derive(Subcommand)]
enum SecretCommand {
    /// Add a secret. The value is read from standard input, never from the command line.
    Add {
        name: String,
        /// use_only (default), reversible, or redact.
        #[arg(long, default_value = "use_only")]
        class: String,
    },
    /// Read credential files and record their secrets.
    Import {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    /// List the secrets, with where each came from. Values are never shown.
    List,
    /// Remove a stored secret by name.
    Remove { name: String },
    /// List credential files (.env, .npmrc, ...) without reading them.
    Discover {
        /// The folder to look in (default: the current directory).
        dir: Option<PathBuf>,
        /// Also look for the usual credential files in your home folder.
        #[arg(long)]
        include_home: bool,
    },
}

/// Everything `veilbridge` does, as the program's entry point: parse the command line, run it, and
/// turn the result into an exit code. The binary is a one-line call to this.
pub fn run_cli() -> ExitCode {
    // The front door: no arguments on a terminal is a menu, not an error.
    #[cfg(unix)]
    if std::env::args_os().len() == 1 && std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        return menu();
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
        return run_hook(agent, event.as_deref(), cli.home.clone());
    }
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            print_runtime_error(&e);
            ExitCode::from(2)
        }
    }
}

/// `veilbridge: <what happened>.` and a `fix:` line, wrapped to 80 columns with
/// hanging indents. Never prints a secret value: the messages come from the daemon
/// and name kinds, files and variables only.
fn print_runtime_error(e: &anyhow::Error) {
    let what = format!("{e:#}");
    let what = what.trim().trim_end_matches('.');
    let message = format!("veilbridge: {what}.");
    eprintln!("{}", ui::wrap(&message, 0, &ui::hanging("veilbridge: ")));
    let fix = format!("fix: {}", runtime_fix(what));
    eprintln!("{}", ui::wrap(&fix, 0, &ui::hanging("fix: ")));
}

fn report_clap_error(e: clap::Error) -> ExitCode {
    use clap::error::ErrorKind;
    if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) {
        let _ = e.print();
        return ExitCode::SUCCESS;
    }
    if e.kind() == ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand {
        // No arguments at all: the full help, and the usual 2 for "nothing was run".
        let mut cmd = Cli::command().color(ColorChoice::Never);
        print!("{}", cmd.render_help());
        return ExitCode::from(2);
    }
    let rendered = e.to_string();
    let mut lines = rendered.lines();
    let first = lines.next().unwrap_or("").trim();
    let what = first.strip_prefix("error: ").unwrap_or(first).trim_end_matches('.');
    let what = if what.ends_with(':') { what.to_string() } else { format!("{what}.") };
    eprintln!("veilbridge: {what}");
    // Clap's own detail lines (the missing arguments, Usage, ...) verbatim; the
    // trailing "For more information" line is replaced by our fix line.
    let details: Vec<&str> = rendered.lines().skip(1).filter(|l| !l.trim_start().starts_with("For more information")).collect();
    let start = details.iter().position(|l| !l.trim().is_empty()).unwrap_or(details.len());
    let end = details.iter().rposition(|l| !l.trim().is_empty()).map(|i| i + 1).unwrap_or(start);
    if start < end {
        eprintln!("{}", details[start..end].join("\n"));
    }
    eprintln!("fix: {}", clap_fix(&rendered, what.as_str()));
    ExitCode::from(2)
}

/// The closest command to fix a mistyped one, or the command path for a missing
/// argument, from what clap printed.
fn clap_fix(rendered: &str, what: &str) -> String {
    if what.starts_with("unrecognized subcommand") {
        let typed = quoted(what).first().cloned().unwrap_or_default();
        let candidates: Vec<String> = rendered
            .lines()
            .filter(|l| l.trim_start().starts_with("tip:"))
            .flat_map(quoted)
            .collect();
        if let Some(best) = closest(&typed, &candidates) {
            return format!("veilbridge {best}");
        }
        return "veilbridge --help".into();
    }
    let path = usage_command_path(rendered);
    if path.is_empty() { "veilbridge --help".into() } else { format!("veilbridge {path} --help") }
}

/// Every `'quoted'` word in a line.
fn quoted(line: &str) -> Vec<String> {
    line.split('\'').skip(1).step_by(2).map(str::to_string).collect()
}

/// The command path in clap's `Usage: veilbridge <path> [OPTIONS] ...` line.
fn usage_command_path(rendered: &str) -> String {
    let Some(usage) = rendered.lines().find_map(|l| l.trim().strip_prefix("Usage:")) else { return String::new() };
    let mut words = usage.split_whitespace();
    if words.next() != Some("veilbridge") {
        return String::new();
    }
    words.take_while(|w| !w.starts_with('-') && !w.starts_with('<') && !w.starts_with('[')).collect::<Vec<_>>().join(" ")
}

/// The candidate closest to `typed`, or None when none is close enough: a prefix
/// match (from 3 letters) or a Levenshtein distance of at most 2. A tie means no
/// clear winner, so the caller falls back to the help.
fn closest(typed: &str, candidates: &[String]) -> Option<String> {
    let score = |candidate: &str| {
        let distance = edit_distance(typed, candidate);
        if typed.chars().count() >= 3 && candidate.starts_with(typed) { 0 } else { distance }
    };
    let scored: Vec<(usize, &String)> = candidates.iter().map(|c| (score(c), c)).filter(|(s, _)| *s <= 2).collect();
    let best = scored.iter().map(|(s, _)| *s).min()?;
    let mut winners = scored.iter().filter(|(s, _)| *s == best);
    let (_, first) = winners.next()?;
    if winners.next().is_some() { None } else { Some((*first).clone()) }
}

/// Levenshtein distance, one row at a time.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let current = row[j + 1];
            row[j + 1] = (row[j + 1] + 1).min(row[j] + 1).min(previous + usize::from(ca != *cb));
            previous = current;
        }
    }
    row[b.len()]
}

fn runtime_fix(what: &str) -> &'static str {
    if what.contains("daemon is not running") || what.contains("daemon did not start") { "veilbridge serve daemon" }
    else if what.contains("boot service") { "veilbridge service install" }
    else if what.contains("no published binary") || what.contains("update failed") { "veilbridge update --check" }
    else { "veilbridge --help" }
}

fn run(cli: Cli) -> Result<ExitCode> {
    let home = home_dir(cli.home)?;
    match cli.command {
        Command::Serve(ServeCommand::Daemon) => daemon(&home).map(|_| ExitCode::SUCCESS),
        Command::Serve(ServeCommand::Gateway { port, upstream_anthropic, upstream_openai, upstream_google }) => gateway::run(gateway::GatewayConfig {
            port,
            home,
            upstream_anthropic: upstream_anthropic.unwrap_or_else(|| "https://api.anthropic.com".into()),
            upstream_openai: upstream_openai.unwrap_or_else(|| "https://api.openai.com/v1".into()),
            upstream_google: upstream_google.unwrap_or_else(|| "https://generativelanguage.googleapis.com".into()),
        })
        .map(|_| ExitCode::SUCCESS),
        Command::Hook { .. } => unreachable!("handled in main"),
        #[cfg(unix)]
        Command::Hooks(HooksCommand::Install { agent, managed: true, config_dir, system_dir, managed_dir, .. }) => {
            let agent = agents::resolve_for("hooks", &agent, &[])?;
            let user_before = user_hooks_installed(&agent, config_dir);
            let paths = managed::Paths { system_dir: system_dir_for(&agent, system_dir)?, managed_dir };
            let exe = std::env::current_exe().context("cannot find this program's own path")?;
            let n = match agent.as_str() {
                "codex" => managed::install_codex(&paths, &exe)?,
                "claude-code" => managed::install_claude(&paths, &exe)?,
                "gemini-cli" => managed::install_gemini(&paths, &exe)?,
                "copilot-cli" => managed::install_copilot(&paths, &exe)?,
                "cursor" => managed::install_cursor(&paths, &exe)?,
                "opencode" => managed::install_opencode(&paths, &exe)?,
                "omp" => managed::install_omp(&paths, &exe)?,
                other => bail!("--managed is not supported for {other:?}"),
            };
            managed::check_not_writable_by_others(&paths.managed_dir)?;
            println!("declared {n} managed hooks under {}", paths.system_dir.display());
            if agent == "omp" {
                println!("The wrapper named `omp` now loads the Veilbridge plugin for every user who starts `omp` from PATH. Running the real program by its full path skips the wrapper; `veilbridge run omp` is the way to be sure.");
            } else {
                println!("The agent now runs them for every user of this machine and ignores the ways of switching hooks off (`disableAllHooks`, `features.hooks = false`, `--settings`, `--disable hooks`).");
            }
            println!("They look for each user's daemon in ~/.veilbridge. Keep {} and {} owned by root.", paths.system_dir.display(), paths.managed_dir.display());
            if user_before {
                println!("Note: user-level hooks for {agent} are present but are ignored while managed hooks are installed.");
            }
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(unix)]
        Command::Hooks(HooksCommand::Uninstall { agent, managed: true, config_dir, system_dir, managed_dir, .. }) => {
            let agent = agents::resolve_for("hooks", &agent, &[])?;
            let paths = managed::Paths { system_dir: system_dir_for(&agent, system_dir)?, managed_dir };
            let n = match agent.as_str() {
                "codex" => managed::uninstall_codex(&paths)?,
                "claude-code" => managed::uninstall_claude(&paths)?,
                "gemini-cli" => managed::uninstall_gemini(&paths)?,
                "copilot-cli" => managed::uninstall_copilot(&paths)?,
                "cursor" => managed::uninstall_cursor(&paths)?,
                "opencode" => managed::uninstall_opencode(&paths)?,
                "omp" => managed::uninstall_omp(&paths)?,
                other => bail!("--managed is not supported for {other:?}"),
            };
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
            Ok(ExitCode::SUCCESS)
        }
        Command::Hooks(HooksCommand::Install { agent, config_dir, system_dir, managed_dir, register, no_register, include_home, .. }) => {
            let agent = agents::resolve_for("hooks", &agent, &[])?;
            if managed_hooks_active(&agent, system_dir, &managed_dir) {
                println!("{agent} has system-wide (managed) hooks installed; user-level hooks cannot override them, so nothing was changed.");
                println!("To update the managed hooks: sudo veilbridge hooks install {agent} --managed");
                println!("To remove them: sudo veilbridge hooks uninstall {agent} --managed");
                return Ok(ExitCode::SUCCESS);
            }
            let settings = agent_settings(&agent, config_dir)?;
            let exe = std::env::current_exe().context("cannot find this program's own path")?;
            let n = install::install_for(&agent, &settings, &exe, &std::fs::canonicalize(&home).unwrap_or(home.clone()))?;
            println!("ok {agent}: hooked {n} events in {}", short_home(&settings));
            if agent == "codex" {
                let codex_home = settings.parent().map(Path::to_path_buf).unwrap_or_default();
                match codex_trust::trust_our_hooks(&codex_home) {
                    Ok(k) => println!("trusted {k} Codex hooks in {}", codex_home.join("config.toml").display()),
                    Err(e) => println!("Codex does not run hooks it has not been told to trust, and trusting them failed ({e:#}). Open Codex, run /hooks and trust the Veilbridge entries."),
                }
            }
            // Registration reads credential files, so it needs the running daemon.
            if !no_register {
                let socket = socket_path(&home);
                if socket.exists() {
                    let mut daemon = IpcDaemon { socket, client: None };
                    let project = std::env::current_dir().context("cannot find the current folder")?;
                    launch::register_credential_files(&mut daemon, &project, include_home, register, no_register, std::io::stdin().is_terminal())?;
                } else if register || std::io::stdin().is_terminal() {
                    println!("Start the daemon (`veilbridge serve daemon`) and rerun to register credential files.");
                }
            }
            println!("Start the daemon with `veilbridge serve daemon`. Until it runs, the hooks block prompts and withhold tool output, because they cannot check anything.");
            Ok(ExitCode::SUCCESS)
        }
        Command::Hooks(HooksCommand::Uninstall { agent, config_dir, system_dir, managed_dir, .. }) => {
            let agent = agents::resolve_for("hooks", &agent, &[])?;
            let managed = managed_hooks_active(&agent, system_dir, &managed_dir);
            let settings = agent_settings(&agent, config_dir)?;
            println!("ok {agent}: removed {} hook entries from {}", install::uninstall_for(&agent, &settings, !keep_settings(&settings)?)?, short_home(&settings));
            if managed {
                println!("{agent} still has system-wide (managed) hooks installed; user-level commands cannot remove them.");
                println!("To remove them as root: sudo veilbridge hooks uninstall {agent} --managed");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Serve(ServeCommand::CursorGateway { port, upstream }) => cursor_gateway::run(cursor_gateway::CursorGatewayConfig { port, home, upstream }).map(|_| ExitCode::SUCCESS),
        Command::Serve(ServeCommand::Egress { port, allow }) => egress::run(egress::EgressConfig { port, home, allow }).map(|_| ExitCode::SUCCESS),
        Command::Serve(ServeCommand::Dashboard { port, no_open }) => dashboard::run(dashboard::DashboardConfig { port, home, open: !no_open }).map(|_| ExitCode::SUCCESS),
        Command::Serve(ServeCommand::Mcp) => {
            let socket = socket_path(&home);
            let mut daemon = IpcDaemon { socket, client: None };
            let project = std::env::current_dir().context("cannot find the current folder")?;
            let session = std::env::var("VEILBRIDGE_SESSION").unwrap_or_else(|_| "mcp".into());
            let mut server = mcp::Server { daemon: &mut daemon, project, session };
            mcp::serve(std::io::stdin().lock(), std::io::stdout().lock(), &mut server)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::SealExec { argv } => {
            #[cfg(unix)]
            {
                let protected = protected_files(&home);
                let require_seal = std::env::var_os("VEILBRIDGE_REQUIRE_SEAL").is_some();
                if let Err(e) = landlock::seal(&protected) {
                    if require_seal {
                        bail!("could not seal file access ({e}), and --require-seal was given");
                    }
                    eprintln!("veilbridge: could not seal file access ({e}); running unsealed");
                }
                use std::os::unix::process::CommandExt;
                let err = std::process::Command::new(&argv[0]).args(&argv[1..]).exec();
                Err(err).with_context(|| format!("cannot run {}", argv[0]))
            }
            #[cfg(not(unix))]
            {
                let _ = argv;
                bail!("sealing is only available on Unix")
            }
        }
        #[cfg(unix)]
        Command::Run { target, args, launch } => run_launcher(&home, agents::resolve_program(&target), args, launch),
        Command::Mcp(cmd) => {
            let (agent, config_dir, remove) = match cmd {
                McpCommand::Install { agent, config_dir } => (agent, config_dir, false),
                McpCommand::Remove { agent, config_dir } => (agent, config_dir, true),
            };
            let agent = agents::resolve_for("mcp", &agent, &agents::MCP_EXTRAS)?;
            let (changed, file) = mcp_install_or_remove(&agent, config_dir, remove, &home)?;
            if remove {
                println!("{}", if changed { format!("removed MCP server from {}", short_home(&file)) } else { "nothing to remove".into() });
            } else {
                println!("registered MCP server in {}", short_home(&file));
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Setup { agents, yes, no_service, import } => setup(&home, agents, yes, no_service, import),
        Command::Uninstall { all, purge } => uninstall(&home, all, purge),
        Command::Dashboard(DashboardCommand::ResetPassword) => {
            dashboard::reset_password(&home)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Skill(SkillCommand::Install { agent, config_dir }) => {
            let files = install_skill(&agents::resolve_for("skill", &agent, &agents::SKILL_EXTRAS)?, config_dir, false)?;
            if files.is_empty() { println!("instructions are already up to date"); } else { println!("added instructions to {}", short_home(&files[0])); }
            Ok(ExitCode::SUCCESS)
        }
        Command::Skill(SkillCommand::Remove { agent, config_dir }) => {
            let files = install_skill(&agents::resolve_for("skill", &agent, &agents::SKILL_EXTRAS)?, config_dir, true)?;
            if files.is_empty() { println!("nothing to remove"); } else { println!("removed instructions from {}", short_home(&files[0])); }
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(unix)]
        Command::Shell { launch } => {
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
            run_launcher(&home, shell, Vec::new(), launch)
        }
        #[cfg(unix)]
        Command::Hooks(HooksCommand::Check { agent, config_dir, system_dir, managed_dir }) => hooks_check(&agent, config_dir, system_dir, managed_dir),
        #[cfg(not(unix))]
        Command::Doctor => bail!("this command is only available on macOS and Linux for now"),
        #[cfg(not(unix))]
        Command::Hooks(HooksCommand::Install { managed: true, .. }) | Command::Hooks(HooksCommand::Uninstall { managed: true, .. }) | Command::Run { .. } | Command::Shell { .. } | Command::Hooks(HooksCommand::Check { .. }) => {
            bail!("this command is only available on macOS and Linux for now")
        }
        Command::Service { action, dir, no_activate } => {
            service::require_supported()?;
            let exe = std::env::current_exe().context("cannot find this program's own path")?;
            let home = std::fs::canonicalize(&home).unwrap_or(home.clone());
            match action {
                ServiceAction::Install => {
                    let running = Client::connect(&socket_path(&home)).is_ok();
                    for l in service::install(&exe, &home, dir.as_deref(), !no_activate, running)? {
                        println!("{l}");
                    }
                }
                ServiceAction::Uninstall => {
                    for l in service::uninstall(dir.as_deref(), !no_activate)? {
                        println!("{l}");
                    }
                }
                ServiceAction::Status => {
                    let (file, state) = service::status(&exe, &home, dir.as_deref())?;
                    match state {
                        None => println!("{} service: not installed ({} would be created)", ui::WARN, short_home(&file)),
                        Some(true) => println!("{} service: installed at {}", ui::OK, short_home(&file)),
                        Some(false) => println!("{} service: installed, but for a different program or home: {}", ui::WARN, short_home(&file)),
                    }
                    if state.is_some() {
                        match service::manager_state() {
                            Some(s) => println!("{s}"),
                            None => println!("the service manager cannot be asked here (no systemd/launchd)"),
                        }
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(unix)]
        Command::Doctor => doctor_command(&home),
        Command::Update { check, version, base_url, dest, restart } => {
            let code = update::update(update::UpdateOptions { check, version, base_url, dest, restart })?;
            Ok(ExitCode::from(code as u8))
        }
        Command::Exec { session, env, argv } => {
            let session = session.or_else(|| std::env::var("VEILBRIDGE_SESSION").ok()).context("no session: pass --session or run through `veilbridge run`")?;
            let mut pairs = Vec::with_capacity(env.len());
            for e in &env {
                let (k, v) = e.split_once('=').with_context(|| format!("--env {e:?} is not NAME=value"))?;
                pairs.push((k.to_string(), v.to_string()));
            }
            let cwd = std::env::current_dir().context("cannot find the current folder")?;
            let mut client = Client::connect(&socket_path(&home))?;
            client.set_timeouts(std::time::Duration::from_secs(600))?;
            let project = cwd.display().to_string();
            let outcome = client.call(Body::Exec { project: project.clone(), session: session.clone(), cwd: project.clone(), argv: argv.clone(), env: pairs.clone() })?;
            let outcome = match outcome {
                Outcome::Err { code, message } if code == vb_ipc::code::APPROVAL_REQUIRED => {
                    let id: u64 = approval_request_id(&message).context("the daemon asked for approval without a request id")?;
                    eprintln!("veilbridge: the policy is human_only: this command needs your approval before values are restored.");
                    if let Ok(list) = call::<vb_ipc::ApprovalListData>(&home, Body::ApprovalList)
                        && let Some(a) = list.approvals.iter().find(|a| a.id == id)
                    {
                        eprintln!("  command: {}", a.command);
                        if !a.env.is_empty() {
                            eprintln!("  environment names: {}", a.env.join(", "));
                        }
                    }
                    eprintln!("  approve in the dashboard Approvals page, or run: veilbridge approvals approve {id}");
                    let timeout: u64 = std::env::var("VEILBRIDGE_APPROVAL_TIMEOUT_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(120);
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout);
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        let status: vb_ipc::ApprovalData = call(&home, Body::ApprovalStatus { approval_id: id })?;
                        match status.status.as_str() {
                            "approved" => break,
                            "denied" | "expired" => bail!("approval request {id} was {}", status.status),
                            _ if std::time::Instant::now() >= deadline => bail!("approval request {id} timed out after {timeout}s; nothing was restored"),
                            _ => {}
                        }
                    }
                    client.call(Body::ExecApproved { approval_id: id, project, session, cwd: cwd.display().to_string(), argv, env: pairs })?
                }
                other => other,
            };
            let data = outcome.into_data::<vb_ipc::ExecData>().map_err(|(code, message)| anyhow::anyhow!("{code} {message}"))?;
            print!("{}", data.stdout);
            eprint!("{}", data.stderr);
            Ok(ExitCode::from(data.exit_code.clamp(0, 255) as u8))
        }
        Command::Approvals(ApprovalsCommand::List) => {
            let list: vb_ipc::ApprovalListData = call(&home, Body::ApprovalList)?;
            if list.approvals.is_empty() {
                println!("no approval requests");
            } else {
                for a in list.approvals {
                    println!("{}  {:<8}  {}  (session {})", a.id, a.status, a.command, a.session);
                    if !a.env.is_empty() {
                        println!("    environment names: {}", a.env.join(", "));
                    }
                    if a.status == "pending" {
                        println!("    approve: veilbridge approvals approve {}   deny: veilbridge approvals deny {}", a.id, a.id);
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Approvals(ApprovalsCommand::Approve { id }) => {
            // Approving restores a secret, so it must be the human's act: a terminal (the
            // agent has none) and the daemon's sealed key. The dashboard is the other way.
            if !std::io::stdin().is_terminal() {
                bail!("approving needs an interactive terminal: run it yourself in one, or use the dashboard's Approvals page");
            }
            let capability = std::fs::read_to_string(home.join(vb_core::APPROVAL_KEY_FILE)).context("the daemon's approval key is missing; is the daemon running?")?;
            let d: vb_ipc::ApprovalData = call(&home, Body::ApprovalDecide { approval_id: id, approve: true, capability: capability.trim().to_string() })?;
            println!("approval request {} is {}", d.id, d.status);
            Ok(ExitCode::SUCCESS)
        }
        Command::Approvals(ApprovalsCommand::Deny { id }) => {
            // Denying restores nothing: no terminal or key is needed.
            let d: vb_ipc::ApprovalData = call(&home, Body::ApprovalDecide { approval_id: id, approve: false, capability: String::new() })?;
            println!("approval request {} is {}", d.id, d.status);
            Ok(ExitCode::SUCCESS)
        }
        Command::Status { json } => status::run(&home, json),
        Command::Scan { input, json, explain, scope, countries, project } => {
            let text = read_input(&input)?;
            let mut data: ScanData = call(&home, Body::Scan { project: project_name(project)?, text })?;
            if scope.is_some() || countries.is_some() {
                let active = active_scope(scope.as_deref(), countries.as_deref())?;
                // Global kinds (no region) always pass; national ones only in scope.
                data.detections.retain(|d| d.region == "--" || active.contains(&d.region));
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&data)?);
            } else if data.detections.is_empty() {
                println!("no secrets found");
            } else {
                println!("{} secret{} found:", data.detections.len(), if data.detections.len() == 1 { "" } else { "s" });
                for d in &data.detections {
                    if explain {
                        // Kind, offsets and rule only: a known secret's name is not a
                        // rule id, so it is left out here on purpose.
                        println!(
                            "  {:>8}..{:<8} {:<13} confidence {:.2}  {}{}",
                            d.start,
                            d.end,
                            d.kind,
                            d.confidence,
                            d.rule,
                            if d.report_only { " (report only)" } else { "" }
                        );
                    } else {
                        println!("  {:>8}..{:<8} {:<13} {:<28} confidence {:.2}", d.start, d.end, d.kind, d.detail, d.confidence);
                    }
                }
            }
            Ok(if data.detections.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
        Command::Sanitize { input, project, session } => {
            let text = read_input(&input)?;
            let data: SanitizeData = call(&home, Body::Sanitize { project: project_name(project)?, session, text })?;
            print!("{}", data.text);
            eprintln!("veilbridge: {} secret{} replaced", data.replacements.len(), if data.replacements.len() == 1 { "" } else { "s" });
            Ok(ExitCode::SUCCESS)
        }
        Command::Display { input, project, session } => {
            let text = read_input(&input)?;
            let data: vb_ipc::DisplayData = call(&home, Body::Display { project: project_name(project)?, session, text })?;
            print!("{}", data.text);
            if data.restored > 0 {
                eprintln!("veilbridge: {} reversible value{} shown (display-only; never returned to the agent)", data.restored, if data.restored == 1 { "" } else { "s" });
            } else {
                eprintln!("veilbridge: nothing restored (display policy is off, or the text holds no reversible aliases)");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Scrub { input, project, session } => {
            let text = read_input(&input)?;
            let mut client = Client::connect(&socket_path(&home))?;
            client.set_timeouts(std::time::Duration::from_secs(60))?;
            let outcome = client.call(Body::Scrub { project: project_name(project)?, session, text })?;
            let data = outcome.into_data::<vb_ipc::SanitizeData>().map_err(|(code, message)| anyhow::anyhow!("{message} ({code})"))?;
            print!("{}", data.text);
            eprintln!("veilbridge: replaced {} registered secret occurrence{} (ordinary text is left untouched)", data.replacements.len(), if data.replacements.len() == 1 { "" } else { "s" });
            Ok(ExitCode::SUCCESS)
        }
        Command::Secret(SecretCommand::Add { name, class }) => {
            if std::io::stdin().is_terminal() {
                eprintln!("Paste the value, then press Ctrl-D. (It is shown as you type; pipe it in to avoid that.)");
            }
            let mut value = String::new();
            std::io::stdin().read_to_string(&mut value)?;
            let value = value.strip_suffix('\n').map(|v| v.strip_suffix('\r').unwrap_or(v)).unwrap_or(&value).to_string();
            secret_add(&home, name, value, class)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Secret(SecretCommand::Import { paths }) => {
            secret_import(&home, &paths)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Secret(SecretCommand::List) => {
            secret_list(&home)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Secret(SecretCommand::Remove { name }) => {
            let r: SecretRemoveData = call(&home, Body::SecretRemove { name })?;
            println!("{} {}", if r.removed { "removed" } else { "not found:" }, r.name);
            Ok(ExitCode::SUCCESS)
        }
        Command::Secret(SecretCommand::Discover { dir, include_home }) => discover(&home, dir, include_home),
    }
}

/// The front door on a terminal: a small menu. Everything but the agent runs
/// in-process; the agent is handed to a child so its own signal handling stays intact.
#[cfg(unix)]
fn menu() -> ExitCode {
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
    let detected: Vec<&str> = agents::AGENTS.iter().copied().filter(|a| doctor::which(&launch::target(a).program).is_some()).collect();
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
                if let Err(e) = secret_list(home) {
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
                if let Err(e) = secret_add(home, name, value, "use_only".into()) {
                    print_runtime_error(&e);
                }
            }
            "3" => {
                let Some(path) = ui::line("Credential file: ") else { return };
                let path = path.trim();
                if path.is_empty() {
                    continue;
                }
                if let Err(e) = secret_import(home, &[expand_home(path)]) {
                    print_runtime_error(&e);
                }
            }
            "4" => {
                if let Err(e) = discover(home, None, false) {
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
                let detected: Vec<bool> = agents::AGENTS.iter().map(|a| doctor::which(&launch::target(a).program).is_some()).collect();
                let Some(chosen) = ui::select_agents(&agents::AGENTS, &detected) else { return };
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

/// `veilbridge doctor`: the report, then (on a terminal only) an offer to apply the
/// safe fixes one by one.
#[cfg(unix)]
fn doctor_command(home: &Path) -> Result<ExitCode> {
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

/// A path the user typed, with a leading `~/` expanded.
#[cfg(unix)]
fn expand_home(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(path)
}

/// Add one secret and say only its name.
fn secret_add(home: &Path, name: String, value: String, class: String) -> Result<()> {
    let r: SecretAddData = call(home, Body::SecretAdd { name, value, class })?;
    println!("added {}", r.name);
    if !r.indexed {
        eprintln!("veilbridge: warning: the value is under 12 bytes, so it is stored but cannot be found in text by its value");
    }
    Ok(())
}

/// Import credential files and report what each held, never a value.
fn secret_import(home: &Path, paths: &[PathBuf]) -> Result<()> {
    for path in paths {
        let abs = std::fs::canonicalize(path).with_context(|| format!("cannot find {}", path.display()))?;
        let r: SecretImportData = call(home, Body::SecretImport { path: abs.display().to_string() })?;
        println!("{}: {} entries, {} secrets ({} uncertain), {} ignored", short_home(&abs), r.entries, r.secrets, r.uncertain, r.ignored);
        for name in r.unindexable {
            eprintln!("veilbridge: warning: {name} is under 12 bytes and cannot be found in text by its value");
        }
    }
    Ok(())
}

/// List the secrets, with where each came from. Values are never shown.
fn secret_list(home: &Path) -> Result<()> {
    let r: SecretListData = call(home, Body::SecretList)?;
    if r.secrets.is_empty() {
        println!("no secrets");
    }
    for s in &r.secrets {
        println!("{:<32} {:<10} {:<9} {}", s.name, s.class, s.verdict, s.sources.join(", "));
        println!("{:<32} {}", "", s.reason);
    }
    Ok(())
}

/// List credential files under `dir` (or the current folder) without reading them.
fn discover(home: &Path, dir: Option<PathBuf>, include_home: bool) -> Result<ExitCode> {
    let root = match dir {
        Some(d) => d,
        None => std::env::current_dir()?,
    };
    let home_folder = if include_home { std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|h| h.to_string_lossy().into_owned()) } else { None };
    let r: DiscoverData = call(home, Body::Discover { root: std::fs::canonicalize(&root)?.display().to_string(), home: home_folder })?;
    if r.candidates.is_empty() {
        println!("no credential files found");
    }
    for c in &r.candidates {
        println!("{:<16} {}", c.kind, short_home(Path::new(&c.path)));
    }
    if !r.candidates.is_empty() {
        eprintln!("veilbridge: nothing was read. Use `veilbridge secret import <file>` for the ones you want.");
    }
    Ok(ExitCode::SUCCESS)
}

fn daemon(home: &Path) -> Result<()> {
    let mut core = Core::open(home).with_context(|| format!("cannot open {}", home.display()))?;
    core.enable_pii();
    if core.load_failed() > 0 {
        eprintln!(
            "veilbridge: warning: {} stored secret(s) could not be opened. The root key in {} is not the one they were sealed with.",
            core.load_failed(),
            home.join("root.key").display()
        );
    }
    let socket = socket_path(home);
    let listener = bind(&socket).with_context(|| format!("cannot listen on {}", socket.display()))?;
    // Broker commands run for the agent, so they get the agent's file seal too: the
    // daemon's own files stay unreadable even from a command it runs on the agent's behalf.
    if let Some(prepared) = landlock::prepare(&protected_files(home))? {
        let prepared = Arc::new(prepared);
        core.set_child_sealer(Some(Arc::new(move |cmd| {
            landlock::seal_command(cmd, &prepared);
            Ok(())
        })));
    }
    let core = Arc::new(Mutex::new(core));
    let server = Server::start(listener, socket.clone(), ServeConfig::default(), {
        let core = core.clone();
        move |req| {
            // A handler that panicked leaves the lock poisoned; keep serving rather than fail every later request.
            let mut core = core.lock().unwrap_or_else(|e| e.into_inner());
            Response { v: PROTOCOL_VERSION, id: req.id, outcome: core.handle(req.body) }
        }
    })?;
    let (tx, rx) = std::sync::mpsc::channel();
    ctrlc::set_handler(move || {
        let _ = tx.send(());
    })?;
    eprintln!("ok daemon: listening on {} ({} secrets loaded). Press Ctrl-C to stop.", short_home(&socket), core.lock().map(|c| c.secret_count()).unwrap_or(0));
    let _ = rx.recv();
    eprintln!("veilbridge: stopping");
    server.stop();
    Ok(())
}

/// The request id the daemon puts in an `approval_required` error message.
pub(crate) fn approval_request_id(message: &str) -> Option<u64> {
    message.split("approval_id=").nth(1).and_then(|s| s.split_whitespace().next()).and_then(|s| s.parse().ok())
}

fn call<T: for<'de> serde::Deserialize<'de>>(home: &Path, body: Body) -> Result<T> {
    let mut client = match Client::connect(&socket_path(home)) {
        Ok(c) => c,
        Err(IpcError::DaemonNotRunning(p)) => bail!("the daemon is not running (nothing is listening at {})", p.display()),
        Err(e) => return Err(e.into()),
    };
    match client.call(body)? {
        Outcome::Err { code, message } => bail!("{message} ({code})"),
        ok => ok.into_data().map_err(|(code, message)| anyhow::anyhow!("{message} ({code})")),
    }
}

/// Region groups for `scan --scope`. Only the regions the detector supports are
/// listed, so a group means "the known regions in it", not every ISO country.
fn region_groups(region: &str) -> &'static [&'static str] {
    match region {
        "US" | "CA" => &["NA"],
        "BR" | "CL" | "MX" => &["LATAM"],
        "JP" | "KR" | "CN" | "SG" | "IN" | "AU" | "TH" | "TW" | "ID" => &["APAC"],
        "DE" | "FR" | "IT" | "ES" | "NL" | "SE" | "FI" | "PL" | "BE" | "PT" => &["EU", "EEA", "EMEA"],
        "NO" => &["EEA", "EMEA"],
        _ => &["EMEA"],
    }
}

fn active_scope(scope: Option<&str>, countries: Option<&str>) -> Result<std::collections::BTreeSet<String>> {
    let groups: Vec<String> = scope
        .unwrap_or("")
        .split(',')
        .map(|g| g.trim().to_ascii_uppercase())
        .filter(|g| !g.is_empty())
        .collect();
    for g in &groups {
        if !matches!(g.as_str(), "EU" | "EEA" | "EMEA" | "APAC" | "LATAM" | "NA") {
            bail!("unknown region group {g:?}; use EU, EEA, EMEA, APAC, LATAM or NA");
        }
    }
    let mut active: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for c in countries.unwrap_or("").split(',').map(|c| c.trim().to_ascii_uppercase()).filter(|c| !c.is_empty()) {
        if c.len() != 2 || !c.chars().all(|ch| ch.is_ascii_alphabetic()) {
            bail!("{c:?} is not an ISO 3166-1 alpha-2 country code");
        }
        active.insert(c);
    }
    if !groups.is_empty() {
        const SUPPORTED: [&str; 30] = ["US", "CA", "BR", "CL", "MX", "JP", "KR", "CN", "SG", "IN", "AU", "TH", "TW", "ID", "GB", "DE", "FR", "IT", "ES", "NL", "SE", "NO", "FI", "PL", "CH", "BE", "PT", "TR", "IL", "ZA"];
        for region in SUPPORTED {
            if region_groups(region).iter().any(|g| groups.iter().any(|wanted| wanted == g)) {
                active.insert(region.to_string());
            }
        }
    }
    Ok(active)
}

/// The daemon's files the agent's process tree must never read. The socket is not
/// one of them: the agent's hooks have to connect to it.
/// Shell-quote a path for a POSIX command line.
pub(crate) fn sh_quote(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "'\\''"))
}

fn protected_files(home: &Path) -> Vec<PathBuf> {
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    ["root.key", "vault.db", "vault.db-wal", "vault.db-shm", vb_core::APPROVALS_FILE, vb_core::APPROVAL_KEY_FILE, vb_core::DISPLAY_POLICY_FILE, vb_core::policy::USER_POLICY_FILE, dashboard::ACCOUNT_FILE]
        .iter()
        .map(|n| home.join(n))
        .collect()
}

fn socket_path(home: &Path) -> PathBuf {
    home.join("daemon.sock")
}

fn home_dir(arg: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(h) = arg {
        return Ok(h);
    }
    if let Some(h) = std::env::var_os("VEILBRIDGE_HOME") {
        return Ok(PathBuf::from(h));
    }
    let user_home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).context("cannot find your home folder; pass --home")?;
    Ok(PathBuf::from(user_home).join(".veilbridge"))
}

fn project_name(arg: Option<String>) -> Result<String> {
    match arg {
        Some(p) => Ok(p),
        None => Ok(std::env::current_dir()?.display().to_string()),
    }
}

/// Read a file or, for `-`, standard input, as UTF-8 text within the daemon's message limit.
fn read_input(input: &str) -> Result<String> {
    const LIMIT: u64 = 3 * 1024 * 1024;
    let mut buf = Vec::new();
    if input == "-" {
        std::io::stdin().take(LIMIT + 1).read_to_end(&mut buf)?;
    } else {
        std::fs::File::open(input).with_context(|| format!("cannot read {input}"))?.take(LIMIT + 1).read_to_end(&mut buf)?;
    }
    if buf.len() as u64 > LIMIT {
        bail!("input is over {} MB; split it up", LIMIT / 1024 / 1024);
    }
    String::from_utf8(buf).context("input is not valid UTF-8 text")
}

/// The settings file for an agent's hooks.
/// Where an agent reads system-wide policy from, unless the caller said.
fn system_dir_for(agent: &str, given: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(dir) = given {
        return Ok(dir);
    }
    if let Some(dir) = std::env::var_os("VEILBRIDGE_SYSTEM_DIR") {
        return Ok(PathBuf::from(dir));
    }
    Ok(match agent {
        "claude-code" if cfg!(target_os = "macos") => PathBuf::from("/Library/Application Support/ClaudeCode"),
        "claude-code" => PathBuf::from("/etc/claude-code"),
        "gemini-cli" if cfg!(target_os = "macos") => PathBuf::from("/Library/Application Support/GeminiCli"),
        "gemini-cli" => PathBuf::from("/etc/gemini-cli"),
        "copilot-cli" => PathBuf::from("/etc/github-copilot"),
        "cursor" if cfg!(target_os = "macos") => PathBuf::from("/Library/Application Support/Cursor"),
        "cursor" => PathBuf::from("/etc/cursor"),
        "opencode" if cfg!(target_os = "macos") => PathBuf::from("/Library/Application Support/opencode"),
        "opencode" => PathBuf::from("/etc/opencode"),
        "omp" => PathBuf::from("/usr/local/bin"),
        _ => PathBuf::from("/etc/codex"),
    })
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

/// True when user-level hooks are installed for `agent`, ignoring any system-wide ones.
#[cfg(unix)]
fn user_hooks_installed(agent: &str, config_dir: Option<PathBuf>) -> bool {
    let empty = std::env::temp_dir().join(format!("vb-no-managed-{}", std::process::id()));
    let Ok(w) = where_for(agent, config_dir, Some(empty.clone()), empty.join("managed")) else { return false };
    integrity::check(agent, &w).layer == Some(integrity::Layer::User)
}

/// Where an agent's hooks should be, for the checks.
#[cfg(unix)]
fn where_for(agent: &str, config_dir: Option<PathBuf>, system_dir: Option<PathBuf>, managed_dir: PathBuf) -> Result<integrity::Where> {
    let config_dir = if agents::resolve(agent).is_some() {
        agent_settings(agent, config_dir)?.parent().map(Path::to_path_buf).unwrap_or_default()
    } else {
        PathBuf::new()
    };
    Ok(integrity::Where { config_dir, paths: managed::Paths { system_dir: system_dir_for(agent, system_dir)?, managed_dir }, project: std::env::current_dir().unwrap_or_default() })
}

/// Check one agent's hooks: one result line, the problems under it, one fix line.
#[cfg(unix)]
fn hooks_check(agent: &str, config_dir: Option<PathBuf>, system_dir: Option<PathBuf>, managed_dir: PathBuf) -> Result<ExitCode> {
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

#[cfg(unix)]
fn run_launcher(home: &Path, target: String, args: Vec<String>, l: LaunchArgs) -> Result<ExitCode> {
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


/// An absolute path to home even before it exists (resolving a symlinked parent such as /tmp).
#[cfg(unix)]
fn home_abs(home: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut cur = home;
    loop {
        if let Ok(mut p) = std::fs::canonicalize(cur) {
            for part in missing.iter().rev() {
                p.push(part);
            }
            return p;
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_os_string());
                cur = parent;
            }
            _ => return home.to_path_buf(),
        }
    }
}

/// The agent ids whose program is on PATH.
#[cfg(unix)]
fn detected_agents() -> Vec<String> {
    agents::AGENTS.iter().filter(|a| doctor::which(&crate::launch::target(a).program).is_some()).map(|a| (*a).to_string()).collect()
}

/// Whether the daemon answers on this home's socket.
fn daemon_answers(home: &Path) -> bool {
    Client::connect(&socket_path(home)).ok().and_then(|mut c| c.call(Body::Status).ok()).is_some()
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

/// The commands a non-interactive `setup` would run, for a user without a terminal.
fn setup_commands(agents: &[String], no_service: bool, import: Option<&Path>) -> String {
    let mut out = String::from("veilbridge serve daemon\n");
    if !no_service { out.push_str("veilbridge service install\n"); }
    for agent in agents { out.push_str(&format!("veilbridge hooks install {agent}\n")); }
    if let Some(file) = import { out.push_str(&format!("veilbridge secret import {}\n", short_home(file))); }
    out
}

#[cfg(unix)]
fn setup(home: &Path, agents_arg: Option<String>, yes: bool, no_service: bool, import: Option<PathBuf>) -> Result<ExitCode> {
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
            let detected: Vec<bool> = agents::AGENTS.iter().map(|a| doctor::which(&crate::launch::target(a).program).is_some()).collect();
            match ui::select_agents(&agents::AGENTS, &detected) {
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
                if agent == "codex"
                    && let Err(e) = codex_trust::trust_our_hooks(&agent_settings(&agent, None)?.parent().map(Path::to_path_buf).unwrap_or_default())
                {
                    report(ui::WARN, "codex", &format!("trust failed ({e:#})"), Some("veilbridge hooks install codex"));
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
fn setup(_home: &Path, _agents: Option<String>, _yes: bool, _no_service: bool, _import: Option<PathBuf>) -> Result<ExitCode> {
    bail!("setup is only available on macOS and Linux for now")
}

fn uninstall(home: &Path, all: bool, purge: bool) -> Result<ExitCode> {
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
    let any_settings = agents::AGENTS.iter().any(|a| agent_settings(a, None).is_ok_and(|p| p.exists()));
    let keep = if any_settings { ask_keep("the agents' settings files and backups")? } else { true };
    let mut changed = false;
    for agent in agents::AGENTS {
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

/// Asks one yes/no question about keeping something. Only a person at the terminal is
/// asked; without one, or at EOF, the files are kept.
fn ask_keep(what: &str) -> Result<bool> {
    if !ui::interactive() {
        return Ok(true);
    }
    Ok(ui::confirm(&format!("Keep {what}? "), true).unwrap_or(true))
}

/// Asks whether to keep the settings file and backup the uninstall would delete.
fn keep_settings(settings: &Path) -> Result<bool> {
    if !settings.exists() {
        return Ok(false);
    }
    ask_keep(&format!("the settings file and backup for {}", settings.display()))
}

/// Where the system-wide hook program and wrappers live, unless the folder is given.
pub fn default_managed_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("VEILBRIDGE_MANAGED_DIR").unwrap_or_else(|| "/opt/veilbridge/managed".into()))
}

/// Shorten a path under the user's home folder to `~/...` for human output only.
fn short_home(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let canonical = std::fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
        for h in [home, canonical] {
            if let Ok(rest) = path.strip_prefix(&h) {
                return if rest.as_os_str().is_empty() { "~".into() } else { format!("~/{}", rest.display()) };
            }
        }
    }
    path.display().to_string()
}

/// Replace the user's home folder prefix with `~` inside a human message.
pub(crate) fn short_text(text: &str) -> String {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return text.to_string() };
    let canonical = std::fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    let mut out = text.to_string();
    for h in [home, canonical] {
        let prefix = format!("{}/", h.display());
        out = out.replace(&prefix, "~/");
    }
    out
}

/// The folder an agent keeps its own files in.
fn agent_dir(agent: &str, config_dir: Option<PathBuf>) -> Result<PathBuf> {
    let file = agent_settings(agent, config_dir)?;
    let up = match agent {
        "copilot-cli" | "opencode" => 2,
        "omp" => 3,
        _ => 1,
    };
    let mut p = file;
    for _ in 0..up {
        p = p.parent().map(Path::to_path_buf).context("the settings file has no parent folder")?;
    }
    Ok(p)
}

/// The file's bytes, or `None` when it cannot be read.
fn file_bytes(file: &Path) -> Option<Vec<u8>> {
    std::fs::read(file).ok()
}

/// Registers or removes the MCP server for one agent. Returns whether it changed anything
/// and the file it wrote. Prints nothing; callers report one line.
fn mcp_install_or_remove(agent: &str, config_dir: Option<PathBuf>, remove: bool, home: &Path) -> Result<(bool, PathBuf)> {
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    match agent {
        "claude-code" => {
            let file = claude_mcp_file(config_dir)?;
            if remove { Ok((install::uninstall_mcp_claude(&file)?, file)) } else { let before = file_bytes(&file); install::install_mcp_claude(&file, &exe, &home)?; Ok((file_bytes(&file) != before, file)) }
        }
        "codex" => {
            let file = agent_settings(agent, config_dir)?.with_file_name("config.toml");
            if remove { Ok((install::uninstall_mcp_codex(&file)?, file)) } else { let before = file_bytes(&file); install::install_mcp_codex(&file, &exe, &home)?; Ok((file_bytes(&file) != before, file)) }
        }
        other => {
            let major = opencode_major();
            let Some((path, entry)) = install::mcp_shape(other, major, &exe, &home) else { bail!("no MCP registration for {other:?}") };
            let file = mcp_json_file(other, config_dir)?;
            let legacy = (other == "opencode" && major >= 2).then_some(["mcp"]);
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
fn skill_file(agent: &str, config_dir: Option<PathBuf>) -> Result<(PathBuf, Option<String>)> {
    let dir = if agent == "agents" {
        // The shared folder, found like every other agent's config folder.
        match config_dir {
            Some(d) => d,
            None => PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).context("cannot find your home folder; pass --config-dir")?).join(".agents"),
        }
    } else {
        agent_dir(agent, config_dir)?
    };
    Ok(match agent {
        "claude-code" | "agents" => (dir.join("skills/veilbridge/SKILL.md"), Some(instructions::claude_skill())),
        "cursor" => (dir.join("rules/veilbridge.mdc"), Some(instructions::cursor_rule())),
        "codex" | "omp" | "opencode" => (dir.join("AGENTS.md"), None),
        "gemini-cli" => (dir.join("GEMINI.md"), None),
        "copilot-cli" => (dir.join("copilot-instructions.md"), None),
        other => bail!("no instructions for {other:?}"),
    })
}

/// Whether the instructions are in place for `agent`. Read-only.
fn skill_installed(agent: &str) -> bool {
    skill_file(agent, None).is_ok_and(|(file, whole)| match whole {
        Some(_) => file.is_file(),
        None => std::fs::read_to_string(file).is_ok_and(|text| text.contains(instructions::BEGIN)),
    })
}

/// The file [`mcp_registered`] reads for `agent`.
fn mcp_file(agent: &str) -> Result<PathBuf> {
    match agent {
        "claude-code" => claude_mcp_file(None),
        "codex" => Ok(agent_settings(agent, None)?.with_file_name("config.toml")),
        other => mcp_json_file(other, None),
    }
}

/// Write or remove the instructions for one agent, or (`all`) for every one of them.
/// Returns the files that changed. Prints nothing; callers report one line.
fn install_skill(agent: &str, config_dir: Option<PathBuf>, remove: bool) -> Result<Vec<PathBuf>> {
    if agent == "all" {
        let mut changed = Vec::new();
        for a in ["claude-code", "codex", "gemini-cli", "copilot-cli", "opencode", "omp", "cursor", "agents"] {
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

fn parse_opencode_major(text: &str) -> u32 {
    text.split_whitespace().last().unwrap_or("").trim_start_matches('v').split('.').next().and_then(|n| n.parse().ok()).unwrap_or(1)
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

fn agent_settings(agent: &str, config_dir: Option<PathBuf>) -> Result<PathBuf> {
    // Gemini CLI's environment variable names the folder that holds `.gemini`, not `.gemini` itself.
    let (env_var, folder, file) = match agent {
        "claude-code" => ("CLAUDE_CONFIG_DIR", ".claude", "settings.json"),
        "codex" => ("CODEX_HOME", ".codex", "hooks.json"),
        "gemini-cli" => ("GEMINI_CLI_HOME", ".gemini", "settings.json"),
        "copilot-cli" => ("COPILOT_HOME", ".copilot", "hooks/veilbridge.json"),
        // OpenCode keeps plugins under `$XDG_CONFIG_HOME/opencode` (default `~/.config/opencode`).
        "cursor" => ("CURSOR_CONFIG_DIR", ".cursor", "hooks.json"),
        "opencode" => ("OPENCODE_CONFIG_DIR", ".config/opencode", "plugin/veilbridge.js"),
        "omp" => ("PI_CODING_AGENT_DIR", ".omp/agent", "hooks/pre/veilbridge.js"),
        other => bail!("hooks for {other:?} are not supported yet (claude-code, codex, gemini-cli, copilot-cli, opencode, omp and cursor)"),
    };
    let dir = match config_dir {
        Some(d) => d,
        None => match std::env::var_os(env_var) {
            Some(d) if agent == "gemini-cli" => PathBuf::from(d).join(".gemini"),
            Some(d) => PathBuf::from(d),
            None => {
                let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).context("cannot find your home folder; pass --config-dir")?;
                default_config_dir(agent, folder, &home, std::env::var_os("XDG_CONFIG_HOME").as_deref())
            }
        },
    };
    Ok(dir.join(file))
}

/// The variable each agent reads its config folder from, and the value that makes it read `dir`.
pub fn agent_config_env_dir(agent: &str, dir: &Path) -> Option<(&'static str, PathBuf)> {
    let var = match agent {
        "claude-code" => "CLAUDE_CONFIG_DIR",
        "codex" => "CODEX_HOME",
        "gemini-cli" => "GEMINI_CLI_HOME",
        "copilot-cli" => "COPILOT_HOME",
        "opencode" => "OPENCODE_CONFIG_DIR",
        "omp" => "PI_CODING_AGENT_DIR",
        "cursor" => "CURSOR_CONFIG_DIR",
        _ => return None,
    };
    // Gemini CLI's variable names the folder that holds `.gemini`, not `.gemini` itself.
    let value = if agent == "gemini-cli" && dir.file_name().is_some_and(|n| n == ".gemini") {
        dir.parent().unwrap_or(dir).to_path_buf()
    } else {
        dir.to_path_buf()
    };
    Some((var, value))
}

/// The agent's config folder under the home folder - except OpenCode, which follows
/// `XDG_CONFIG_HOME` when it is set, since its folder lives under it.
fn default_config_dir(agent: &str, folder: &str, home: &std::ffi::OsStr, xdg: Option<&std::ffi::OsStr>) -> PathBuf {
    match (agent, xdg) {
        ("opencode", Some(xdg)) => PathBuf::from(xdg).join("opencode"),
        _ => PathBuf::from(home).join(folder),
    }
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
fn mcp_json_file(agent: &str, config_dir: Option<PathBuf>) -> Result<PathBuf> {
    // Desktop apps register the same MCP server (and so the broker's exec tool);
    // they share a CLI config where they have one.
    let (dir, name) = match agent {
        "claude-desktop" => (desktop_dir("Claude", config_dir)?, "claude_desktop_config.json"),
        // The folder VS Code keeps its MCP file in is the `User` one.
        "vscode" => (match config_dir { Some(d) => d, None => desktop_dir("Code", None)?.join("User") }, "mcp.json"),
        _ => (agent_dir(agent, config_dir)?, match agent {
            "gemini-cli" => "settings.json",
            "copilot-cli" => "mcp-config.json",
            "opencode" => "opencode.json",
            _ => "mcp.json",
        }),
    };
    Ok(dir.join(name))
}

/// Whether Veilbridge's MCP server is registered for `agent`, read from the same file
/// `mcp install` writes. Read-only; a missing or unreadable file reads as false.
fn mcp_registered(agent: &str) -> bool {
    match agent {
        "claude-code" => claude_mcp_file(None).is_ok_and(|file| install::mcp_registered_json(&file, &["mcpServers"])),
        "codex" => agent_settings(agent, None).is_ok_and(|file| install::mcp_registered_codex(&file.with_file_name("config.toml"))),
        "opencode" => {
            // Either layout counts: 1.x keeps servers under `mcp`, 2.x under `mcp.servers`.
            mcp_json_file(agent, None).is_ok_and(|file| install::mcp_registered_json(&file, &["mcp", "servers"]) || install::mcp_registered_json(&file, &["mcp"]))
        }
        other => mcp_json_file(other, None)
            .is_ok_and(|file| install::mcp_json_path(other, 1).is_some_and(|path| install::mcp_registered_json(&file, &path))),
    }
}

/// Talks to the daemon for the hook. One connection, opened on first use.
struct IpcDaemon {
    socket: PathBuf,
    client: Option<Client>,
}

impl hook::Daemon for IpcDaemon {
    fn call(&mut self, body: Body) -> Result<Outcome, String> {
        let retry = !matches!(body, Body::Exec { .. } | Body::ExecApproved { .. });
        for attempt in 0..2 {
            if self.client.is_none() {
                self.client = Some(Client::connect(&self.socket).map_err(|e| match e {
                    IpcError::DaemonNotRunning(_) => "the daemon is not running".to_string(),
                    other => other.to_string(),
                })?);
            }
            let client = self.client.as_mut().expect("just connected");
            // Broker commands and scrubs can take time; everything else answers in milliseconds.
            let _ = client.set_timeouts(if matches!(body, Body::Exec { .. } | Body::ExecApproved { .. } | Body::Scrub { .. }) { std::time::Duration::from_secs(600) } else { std::time::Duration::from_secs(2) });
            match client.call(body.clone()) {
                Ok(outcome) => return Ok(outcome),
                Err(_) if attempt == 0 && retry => {
                    // The daemon closes a connection that has been idle for a few seconds, so a
                    // cached one (MCP server, launcher at agent exit) can be stale: reconnect once.
                    self.client = None;
                }
                Err(e) => {
                    self.client = None;
                    return Err(e.to_string());
                }
            }
        }
        unreachable!("the loop returns on every path")
    }
}

/// Run the hook: read the event, decide, answer. Anything unexpected, a panic included,
/// ends in exit code 2 (a block, never an approval). Every refusal is logged to
/// `<home>/denials.log` with the reason: a kind of secret, never a value.
fn log_denial(home: &Path, agent: &str, event: Option<&str>, r: &hook::HookResult) {
    use std::io::Write;
    let out = r.stdout.as_ref().map(ToString::to_string).unwrap_or_default();
    let refused = r.exit_code == 2
        || ["\"decision\":\"block\"", "\"decision\":\"deny\"", "\"permissionDecision\":\"deny\"", "\"permission\":\"deny\"", "\"continue\":false"].iter().any(|m| out.contains(m));
    if !refused {
        return;
    }
    let reason: String = out.chars().take(300).collect::<String>().replace('\n', " ");
    let reason = if reason.is_empty() { r.stderr.clone().unwrap_or_default() } else { reason };
    let reason = reason.replace(['\r', '\n'], " ");
    let event = event.unwrap_or("-").replace(['\r', '\n'], " ");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let _ = std::fs::create_dir_all(home);
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    if let Ok(mut f) = options.open(home.join("denials.log")) {
        let _ = writeln!(f, "{now} {agent} {event} {reason}");
    }
}

/// How long the hook may run before it blocks. Below the 10 s Claude Code and the 12 s Codex wait.
const WATCHDOG_SECS: u64 = 8;

fn run_hook(agent: &str, event: Option<&str>, home: Option<PathBuf>) -> ExitCode {
    const MAX_EVENT: u64 = 64 * 1024 * 1024;
    let kind = match agent {
        "claude-code" => hook::Agent::ClaudeCode,
        "codex" => hook::Agent::Codex,
        "gemini-cli" => hook::Agent::Gemini,
        "copilot-cli" => hook::Agent::Copilot,
        "shim" => hook::Agent::Shim,
        "cursor" => hook::Agent::Cursor,
        _ => {
            eprintln!("Veilbridge: hooks for {agent:?} are not supported, so the action was blocked.");
            return ExitCode::from(2);
        }
    };
    // A failure is answered the way the agent reads a block. That is exit code 2 for most,
    // but Gemini CLI ignores a failed hook, so there the answer is its own JSON instead.
    let fail = |event: Option<&str>, why: &str| -> ExitCode {
        let r = hook::closed(kind, event, why);
        if let Some(out) = r.stdout {
            println!("{out}");
        }
        if let Some(err) = r.stderr {
            eprintln!("{err}");
        }
        ExitCode::from(r.exit_code as u8)
    };
    let Ok(home) = home_dir(home) else { return fail(event, "cannot find the Veilbridge home folder") };
    let mut raw = String::new();
    if std::io::stdin().take(MAX_EVENT + 1).read_to_string(&mut raw).is_err() || raw.len() as u64 > MAX_EVENT {
        return fail(event, "could not read the event");
    }
    // The event name a failure answer uses: the command line's, or the payload's own.
    let event_name = event.map(str::to_string).or_else(|| {
        serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|v| v.get("hook_event_name").and_then(serde_json::Value::as_str).map(str::to_string))
    });
    // A hook that outlives the agent's timeout is treated by Codex as no answer, and the
    // action goes ahead. So give up first, and block.
    let watchdog_event = event_name.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(WATCHDOG_SECS));
        let r = hook::closed(kind, watchdog_event.as_deref(), &format!("took longer than {WATCHDOG_SECS} s to check"));
        if let Some(out) = r.stdout {
            println!("{out}");
        }
        if let Some(err) = r.stderr {
            eprintln!("{err}");
        }
        std::process::exit(r.exit_code);
    });
    tamper::set_home(&home);
    let socket = socket_path(&home);
    let shim = std::env::current_exe().ok().map(|exe| hook::ShimEnv { exe, home: home.clone() });
    let log_agent = if agent == "shim" {
        // The OpenCode and oh-my-pi plugins name their agent so Activity says which one it was.
        serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|v| v.get("agent").and_then(serde_json::Value::as_str).map(str::to_string))
            .filter(|a| matches!(a.as_str(), "opencode" | "omp"))
            .unwrap_or_else(|| agent.to_string())
    } else {
        agent.to_string()
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| hook::handle_for_with(kind, event, &raw, &mut IpcDaemon { socket, client: None }, shim.as_ref())));
    match result {
        Ok(r) => {
            log_denial(&home, &log_agent, event, &r);
            if let Some(out) = r.stdout {
                println!("{out}");
            }
            if let Some(err) = r.stderr {
                eprintln!("{err}");
            }
            ExitCode::from(r.exit_code as u8)
        }
        Err(_) => fail(event_name.as_deref(), "hit an internal error"),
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
        let home = OsStr::new("/home/u");
        let xdg = OsStr::new("/xdg");
        assert_eq!(super::default_config_dir("opencode", ".config/opencode", home, Some(xdg)), std::path::PathBuf::from("/xdg/opencode"));
        assert_eq!(super::default_config_dir("opencode", ".config/opencode", home, None), std::path::PathBuf::from("/home/u/.config/opencode"));
        assert_eq!(super::default_config_dir("claude-code", ".claude", home, Some(xdg)), std::path::PathBuf::from("/home/u/.claude"));
    }

    #[test]
    fn every_launch_flag_still_parses() {
        use clap::Parser;
        let argv = [
            "veilbridge", "--home", "/tmp/h", "run", "--config-dir", "/tmp/c", "--system-dir", "/tmp/s", "--managed-dir", "/tmp/m",
            "--keep", "A", "--keep", "B*", "--remove", "--allow-unprotected", "--require-managed", "--require-seal", "--no-landlock",
            "--no-gateway", "--no-dashboard", "--egress-allow", "h.example", "--keep-daemon", "--check-secs", "3", "--dry-run", "claude-code",
            "--", "-p", "hi",
        ];
        let cli = super::Cli::try_parse_from(argv).unwrap();
        match cli.command {
            super::Command::Run { target, args, launch } => {
                assert_eq!(target, "claude-code");
                assert_eq!(args, ["-p", "hi"]);
                assert_eq!(launch.keep, ["A", "B*"]);
                assert!(launch.remove && launch.allow_unprotected && launch.require_managed && launch.require_seal && launch.no_landlock);
                assert!(launch.no_gateway && launch.no_dashboard && launch.keep_daemon && launch.dry_run);
                assert_eq!(launch.egress_allow, ["h.example"]);
                assert_eq!(launch.check_secs, 3);
                assert_eq!(launch.managed_dir, std::path::PathBuf::from("/tmp/m"));
                assert!(!launch.strict);
            }
            _ => panic!("expected run"),
        }
        // --strict parses, and conflicts with the two opt-outs it forbids.
        assert!(super::Cli::try_parse_from(["veilbridge", "run", "--strict", "--dry-run", "claude-code"]).is_ok());
        for opt in ["--allow-unprotected", "--no-landlock"] {
            let Err(err) = super::Cli::try_parse_from(["veilbridge", "run", "--strict", opt, "claude-code"]) else {
                panic!("{opt} must conflict with --strict");
            };
            assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict, "{opt}");
        }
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
