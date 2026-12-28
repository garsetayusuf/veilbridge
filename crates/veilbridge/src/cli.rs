//! The command line: the clap definitions of every command and flag.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

/// The commands a new user needs first.
pub(crate) const QUICK_START: &str = "\
Quick start:
  veilbridge setup
  veilbridge doctor
  veilbridge hooks install claude-code
  veilbridge run claude-code
";

/// The command groups shown after the options by `--help`. The
/// hidden `hook` command (agents run it) is left out on purpose. Kept in sync with the
/// enum by `grouped_help_lists_every_command`.
pub(crate) const HELP_FOOTER: &str = "\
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
pub(crate) enum HooksCommand {
    /// Install Veilbridge's hooks into a coding agent's settings.
    Install {
        #[arg(help = crate::agents::AGENT_HELP)]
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
        #[arg(help = crate::agents::AGENT_HELP)]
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
pub(crate) enum McpCommand {
    /// Register the MCP server with an agent, so it can read files with secrets replaced by placeholders.
    Install {
        #[arg(help = crate::agents::AGENT_HELP)]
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
pub(crate) enum DashboardCommand {
    /// Reset the dashboard account's password. The new password is read twice from
    /// standard input, never from the command line; existing sessions end when the
    /// dashboard restarts.
    ResetPassword,
}

/// The instruction an agent is told to read, in the place that agent reads its standing
/// instructions: a skill for Claude Code, a rule for Cursor, and a marked block in the
/// instructions file of the others. This asks the agent; the hooks are what enforce.
#[derive(Subcommand)]
pub(crate) enum SkillCommand {
    /// Write the instructions for an agent.
    Install {
        #[arg(help = crate::agents::AGENT_HELP)]
        agent: String,
        #[arg(long, value_name = "DIR")]
        config_dir: Option<PathBuf>,
    },
    /// Remove the instructions from an agent.
    Remove {
        #[arg(help = crate::agents::AGENT_HELP)]
        agent: String,
        #[arg(long, value_name = "DIR")]
        config_dir: Option<PathBuf>,
    },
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

/// Options shared by `run` and `shell`, in five help groups. `-h` shows only the
/// everyday ones; `--help` shows every flag.
#[derive(clap::Args)]
pub(crate) struct LaunchArgs {
    /// The agent's config folder (default: $CLAUDE_CONFIG_DIR or ~/.claude, $CODEX_HOME or ~/.codex).
    #[arg(long, value_name = "DIR", help_heading = "Locations", hide_short_help = true)]
    pub(crate) config_dir: Option<PathBuf>,
    /// Where system-wide hooks are installed (default as for `hooks install --managed`).
    #[arg(long, value_name = "DIR", help_heading = "Locations", hide_short_help = true)]
    pub(crate) system_dir: Option<PathBuf>,
    #[arg(long, value_name = "DIR", default_value = "/opt/veilbridge/managed", help_heading = "Locations", hide_short_help = true)]
    pub(crate) managed_dir: PathBuf,
    /// A variable to leave alone, or a prefix ending in `*`. The agent's own provider
    /// credentials are always left alone. Repeatable.
    #[arg(long = "keep", value_name = "NAME", help_heading = "Environment")]
    pub(crate) keep: Vec<String>,
    /// Remove scrubbed variables instead of replacing them with placeholders.
    #[arg(long, help_heading = "Environment")]
    pub(crate) remove: bool,
    /// Show what would be scrubbed, then stop. Prints names, never values.
    #[arg(long, help_heading = "Environment")]
    pub(crate) dry_run: bool,
    /// The same as `strict = "required"` in the policy, for this run: managed hooks,
    /// a gateway-mediated and file-sealed run. A policy can only be stricter.
    #[arg(long, help_heading = "Protection", conflicts_with_all = ["allow_unprotected", "no_landlock"])]
    pub(crate) strict: bool,
    /// Start the agent even if its hooks are not in place.
    #[arg(long, help_heading = "Protection")]
    pub(crate) allow_unprotected: bool,
    /// Refuse unless the hooks are installed as managed hooks.
    #[arg(long, help_heading = "Protection", hide_short_help = true)]
    pub(crate) require_managed: bool,
    /// Refuse to start unless file sealing is in place (a strict mode).
    #[arg(long, help_heading = "Protection", hide_short_help = true)]
    pub(crate) require_seal: bool,
    /// Do not seal the agent's file access with Landlock (Linux): the daemon's
    /// key and vault are then protected only by the hooks.
    #[arg(long, help_heading = "Protection", hide_short_help = true)]
    pub(crate) no_landlock: bool,
    /// Do not start the provider gateway for this run (hooks still apply).
    #[arg(long, help_heading = "Services")]
    pub(crate) no_gateway: bool,
    /// Do not start the local web dashboard for this run.
    #[arg(long, help_heading = "Services")]
    pub(crate) no_dashboard: bool,
    /// A host the agent may reach directly through the egress proxy (repeatable;
    /// subdomains included). Added to the agent's default allowlist.
    #[arg(long = "egress-allow", value_name = "HOST", help_heading = "Services")]
    pub(crate) egress_allow: Vec<String>,
    /// Leave a daemon that this command started running when the agent exits.
    #[arg(long, help_heading = "Services", hide_short_help = true)]
    pub(crate) keep_daemon: bool,
    /// Seconds between checks of the hooks while the agent runs.
    #[arg(long, default_value_t = 5, help_heading = "Tuning", hide_short_help = true)]
    pub(crate) check_secs: u64,
    /// Register the secrets of credential files found in this project (asks first on a terminal).
    #[arg(long, help_heading = "Registration")]
    pub(crate) register: bool,
    /// Never register credential files.
    #[arg(long, conflicts_with = "register", help_heading = "Registration")]
    pub(crate) no_register: bool,
    /// With registration: also look for credential files in your home folder.
    #[arg(long, help_heading = "Registration")]
    pub(crate) include_home: bool,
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
