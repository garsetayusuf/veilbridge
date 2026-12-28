//! The command line: the clap definitions of every command and flag.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

/// The commands a new user needs first.
pub(crate) const QUICK_START: &str = "\
Quick start:
  veilbridge setup
  veilbridge doctor
  veilbridge agent install claude-code
  veilbridge run claude-code
";

/// The command groups shown after the options by `--help`. The
/// hidden `hook` command (agents run it) is left out on purpose. Kept in sync with the
/// enum by `grouped_help_lists_every_command`.
pub(crate) const HELP_FOOTER: &str = "\
Commands (each has its own --help; `veilbridge help <command>` prints it):
  Start:      setup, status, doctor
  Use:        run, shell, secret, approvals
  Agents:     agent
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
pub(crate) struct Cli {
    /// Where the daemon keeps its key, vault and socket (default: $VEILBRIDGE_HOME, else ~/.veilbridge).
    #[arg(long, global = true, value_name = "DIR")]
    pub(crate) home: Option<PathBuf>,
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Subcommand)]
pub(crate) enum Command {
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
    /// Install, remove or check Veilbridge in a coding agent: its hooks, the MCP server
    /// and the instructions it reads.
    #[command(subcommand)]
    Agent(AgentCommand),
    /// Start a coding agent with the secrets taken out of its environment, after checking
    /// that its hooks are in place, and keep checking while it runs.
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
    Shell {
        #[command(flatten)]
        launch: LaunchArgs,
    },
    /// The local web dashboard's settings.
    #[command(subcommand)]
    Dashboard(DashboardCommand),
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
pub(crate) enum AgentCommand {
    /// Install Veilbridge into a coding agent: its hooks, the MCP server and the instructions.
    Install {
        #[arg(help = crate::agents::AGENT_HELP)]
        agent: String,
        /// Install the hooks as managed hooks, set by the system and not by the user: an agent
        /// running as you cannot switch them off or edit them. Needs root. All seven agents
        /// (oh-my-pi through a root-owned wrapper). This is the setting to rely on. MCP
        /// registration and instructions are per-user, so they are not touched here.
        #[arg(long)]
        managed: bool,
        /// The agent's config folder (default: its own variable, such as $CLAUDE_CONFIG_DIR or $CODEX_HOME, else its folder under your home).
        #[arg(long, value_name = "DIR")]
        config_dir: Option<PathBuf>,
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
    /// Remove Veilbridge from a coding agent: its hooks, MCP registration and instructions.
    Remove {
        #[arg(help = crate::agents::AGENT_HELP)]
        agent: String,
        /// Remove the managed hooks. MCP registration and instructions are per-user, so
        /// they are not touched here.
        #[arg(long)]
        managed: bool,
        #[arg(long, value_name = "DIR")]
        config_dir: Option<PathBuf>,
        #[arg(long, value_name = "DIR")]
        system_dir: Option<PathBuf>,
        #[arg(long, value_name = "DIR", default_value = "/opt/veilbridge/managed")]
        managed_dir: PathBuf,
    },
    /// Report an agent's hooks, MCP server and instructions: one line each, and how to fix it.
    Check {
        #[arg(help = crate::agents::AGENT_HELP)]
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
pub(crate) enum ServeCommand {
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
pub(crate) enum DashboardCommand {
    /// Reset the dashboard account's password. The new password is read twice from
    /// standard input, never from the command line; existing sessions end when the
    /// dashboard restarts.
    ResetPassword,
}

/// What to do with the boot service.
#[derive(clap::ValueEnum, Clone, Copy)]
pub(crate) enum ServiceAction {
    /// Write the service file and start it now and at every login.
    Install,
    /// Stop it and remove the service file.
    Uninstall,
    /// Say whether the service file is there and what the service manager thinks of it.
    Status,
}

/// Options shared by `run` and `shell`: everything else is policy or the agent's own
/// configuration.
#[derive(clap::Args)]
pub(crate) struct LaunchArgs {
    /// A variable to leave alone, or a prefix ending in `*`. The agent's own provider
    /// credentials are always left alone. Repeatable.
    #[arg(long = "keep", value_name = "NAME")]
    pub(crate) keep: Vec<String>,
    /// Show what would be scrubbed, then stop. Prints names, never values.
    #[arg(long)]
    pub(crate) dry_run: bool,
}

/// The `run`/`shell` flags removed in 0.9.0, each with the exact replacement to suggest.
/// Protection is no longer a flag: it is always on, and stricter behavior comes from
/// the policy file.
pub(crate) const REMOVED_LAUNCH_FLAGS: &[(&str, &str)] = &[
    ("--config-dir", "set the agent's own variable (CLAUDE_CONFIG_DIR, CODEX_HOME, GEMINI_CLI_HOME, COPILOT_HOME, CURSOR_CONFIG_DIR, OPENCODE_CONFIG_DIR, PI_CODING_AGENT_DIR)"),
    ("--system-dir", "VEILBRIDGE_SYSTEM_DIR"),
    ("--managed-dir", "VEILBRIDGE_MANAGED_DIR"),
    ("--strict", "policy strict = \"required\""),
    ("--require-seal", "policy strict = \"required\""),
    ("--require-managed", "policy require_managed = true"),
    ("--allow-unprotected", "protection is always on; veilbridge run --help"),
    ("--no-landlock", "protection is always on; veilbridge run --help"),
    ("--no-gateway", "the gateway always starts with run; veilbridge run --help"),
    ("--no-dashboard", "the dashboard always starts with run; veilbridge run --help"),
    ("--egress-allow", "policy egress_allow"),
    ("--register", "veilbridge secret discover, then veilbridge secret import"),
    ("--no-register", "veilbridge secret discover, then veilbridge secret import"),
    ("--include-home", "veilbridge secret discover, then veilbridge secret import"),
    ("--remove", "veilbridge run --help"),
    ("--keep-daemon", "veilbridge run --help"),
    ("--check-secs", "veilbridge run --help"),
];

/// The commands merged into `agent` in 0.9.0, with the replacement each form suggests.
fn removed_command_fix(command: &str, sub: Option<&str>) -> Option<(&'static str, &'static str)> {
    let command: &'static str = match command {
        "hooks" => "hooks",
        "mcp" => "mcp",
        "skill" => "skill",
        _ => return None,
    };
    let fix = match (command, sub) {
        ("hooks", Some("install")) | ("mcp", Some("install")) | ("skill", Some("install")) => "veilbridge agent install <agent>",
        ("hooks", Some("uninstall")) | ("mcp", Some("remove")) | ("skill", Some("remove")) => "veilbridge agent remove <agent>",
        ("hooks", Some("check")) => "veilbridge agent check <agent>",
        _ => "veilbridge agent install|remove|check <agent>",
    };
    Some((command, fix))
}

/// Before clap parses: `hooks`, `mcp` and `skill` (and their subcommands) were merged
/// into `agent`, so they get the 0.9.0 removal notice with the replacement. Everything
/// after `--` belongs to a launched program and is left alone.
pub(crate) fn removed_command(args: impl IntoIterator<Item = std::ffi::OsString>) -> Option<(&'static str, &'static str)> {
    // The words clap would read as commands, skipping options and the value of `--home`.
    let mut words = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let arg = arg.to_string_lossy();
        if arg == "--" {
            break;
        }
        if arg == "--home" {
            args.next();
            continue;
        }
        if !arg.starts_with('-') {
            words.push(arg.into_owned());
        }
    }
    match words.first().map(String::as_str)? {
        // `veilbridge help hooks` names the removed command too.
        "help" => removed_command_fix(words.get(1)?, words.get(2).map(String::as_str)),
        command => removed_command_fix(command, words.get(1).map(String::as_str)),
    }
}

/// Before clap parses: a `run` or `shell` command that still passes a removed flag gets
/// the 0.9.0 removal notice (and its replacement) instead of clap's "unexpected
/// argument". Flags after `--` belong to the agent, and the other commands keep their
/// own flags (hooks and mcp still take `--config-dir`), so both are left alone.
pub(crate) fn removed_launch_flag(args: impl IntoIterator<Item = std::ffi::OsString>) -> Option<(&'static str, &'static str)> {
    let mut args = args.into_iter();
    let mut launch = false;
    while let Some(arg) = args.next() {
        let arg = arg.to_string_lossy();
        if launch {
            if arg == "--" {
                return None;
            }
            let flag = arg.split('=').next().unwrap_or(&arg);
            if let Some(&(flag, fix)) = REMOVED_LAUNCH_FLAGS.iter().find(|(f, _)| *f == flag) {
                return Some((flag, fix));
            }
            continue;
        }
        // The one global option with a value: skip it so its value is not read as a command.
        if arg == "--home" {
            args.next();
            continue;
        }
        if arg.starts_with('-') {
            continue;
        }
        launch = arg == "run" || arg == "shell";
    }
    None
}

#[derive(Subcommand)]
pub(crate) enum ApprovalsCommand {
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
pub(crate) enum SecretCommand {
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
