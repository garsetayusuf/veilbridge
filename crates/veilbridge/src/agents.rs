//! One table for the agents Veilbridge knows: one [`AgentSpec`] row per agent holds
//! everything that differs between them (their program, config folder and settings file,
//! hook events, gateway wiring, MCP file, instructions, transcript folders, ...).
//!
//! Every command that takes an agent resolves it here, so `claude` means the same
//! thing to `run`, `hooks`, `mcp` and `skill`, and changing a path or an event for an
//! agent is a one-line edit in one row. What a row records is the variant; the
//! functions that consume it do the work.

use anyhow::{Result, bail};

use crate::hook;

/// One hook event an agent's hooks are installed for, and the tool-name matcher its
/// entry takes, if any.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HookEvent {
    pub name: &'static str,
    pub matcher: Option<&'static str>,
}

/// How an agent's hook settings file is shaped, which decides how it is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HookKind {
    /// Hook groups under `hooks.<event>` in one JSON file (Claude Code, Codex).
    JsonGroups,
    /// The same groups, but Gemini CLI's entry shape (a name, a millisecond timeout).
    GeminiGroups,
    /// One file of Veilbridge's own in a hooks folder (Copilot CLI).
    CopilotFile,
    /// Hook definitions straight under each event of a file shared with the user (Cursor).
    CursorFile,
    /// A JavaScript plugin (OpenCode, oh-my-pi).
    Plugin,
}

/// How an agent's hooks are installed system-wide.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ManagedKind {
    Codex,
    Claude,
    Gemini,
    Copilot,
    Cursor,
    Opencode,
    Omp,
}

/// Which integrity checker an agent's hooks are checked with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CheckKind {
    Claude,
    Codex,
    Gemini,
    Copilot,
    Cursor,
    Shim,
}

/// How the provider gateway is wired into an agent's environment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GatewayKind {
    /// No gateway-mediated run.
    None,
    /// `ANTHROPIC_BASE_URL` at `<gateway>/anthropic`.
    Anthropic,
    /// A `-c openai_base_url=...` argument on the command line (Codex).
    CodexArg,
    /// `GOOGLE_GEMINI_BASE_URL` at `<gateway>/google`.
    Gemini,
    /// `ANTHROPIC_BASE_URL` plus the provider options in `OPENCODE_CONFIG_CONTENT`.
    Opencode,
    /// `ANTHROPIC_BASE_URL` at `<gateway>/anthropic` (oh-my-pi).
    Omp,
    /// `COPILOT_PROVIDER_BASE_URL`, only when a bring-your-own-key provider is set.
    CopilotByok,
    /// `--endpoint` plus the three Cursor URL variables, all at the gateway.
    Cursor,
}

/// Whether Veilbridge asks an agent's own app-server which hooks it trusts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrustKind {
    None,
    CodexAppServer,
}

/// Which JavaScript plugin an agent loads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PluginKind {
    Opencode,
    Omp,
}

/// Where an agent's MCP server registration lives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum McpKind {
    /// `.claude.json` beside the config folder (or in the home folder): JSON `mcpServers`.
    ClaudeJson,
    /// Codex's `config.toml`: an `[mcp_servers.veilbridge]` table.
    CodexToml,
    /// A JSON file in the agent's folder, servers under [`McpSpec::path`].
    Json,
    /// OpenCode's `opencode.json`: `mcp` in 1.x, `mcp.servers` in 2.x.
    OpencodeJson,
}

/// The shape of one agent's MCP server entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum McpEntry {
    /// `{command, args}`.
    Stdio,
    /// Copilot CLI's local-tool form: `{type: "local", command, args, tools}`.
    CopilotLocal,
    /// OpenCode's local form, whose command is one array.
    OpencodeLocal,
    /// Claude Code's stdio form, with an empty `env`.
    ClaudeStdio,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct McpSpec {
    pub kind: McpKind,
    /// The JSON file's name in the agent's folder (unused for [`McpKind::ClaudeJson`],
    /// whose file is found by `claude_mcp_file`).
    pub file: &'static str,
    /// Where in the JSON file the server map lives.
    pub path: &'static [&'static str],
    pub entry: McpEntry,
}

/// The instruction an agent is told to read, and how it is written.
#[derive(Clone, Copy)]
pub struct InstructionsSpec {
    /// The file, relative to the agent's folder.
    pub rel: &'static str,
    /// The whole file's text when Veilbridge owns the file; `None` when it writes a
    /// marked block into a file the user also edits.
    pub whole: Option<fn() -> String>,
}

/// Everything that differs between the agents Veilbridge supports, in one row.
pub struct AgentSpec {
    pub id: &'static str,
    /// The other names users type for it.
    pub aliases: &'static [&'static str],
    pub program: &'static str,
    /// The variable the agent reads its config folder from.
    pub config_env: &'static str,
    /// True when `config_env` names the folder that holds [`AgentSpec::default_dir`]
    /// rather than the folder itself (Gemini CLI).
    pub config_env_names_parent: bool,
    /// The agent's config folder under the home folder.
    pub default_dir: &'static str,
    /// The folder under `XDG_CONFIG_HOME` when the agent follows it (OpenCode).
    pub xdg_subdir: Option<&'static str>,
    /// The settings file, relative to the config folder.
    pub settings_rel: &'static str,
    /// Folders from the settings file up to the agent's own folder.
    pub dir_up: usize,
    pub hook_events: &'static [HookEvent],
    pub hook_kind: HookKind,
    /// The wire shape `veilbridge hook` answers in.
    pub hook_protocol: hook::Agent,
    /// The JavaScript plugin the agent loads, when its hooks are a plugin.
    pub plugin: Option<PluginKind>,
    pub managed: ManagedKind,
    pub check: CheckKind,
    pub mcp: McpSpec,
    pub instructions: InstructionsSpec,
    /// Environment variable prefixes holding the agent's own provider credentials.
    pub keep: &'static [&'static str],
    /// Hosts the agent may reach directly (the egress proxy allowlist).
    pub egress: &'static [&'static str],
    /// Whether the run starts the egress proxy for this agent.
    pub egress_proxy: bool,
    /// The flag that strips the plugin carrying the hooks, which a launch refuses.
    pub strip_flag: Option<&'static str>,
    pub gateway: GatewayKind,
    pub trust: TrustKind,
    /// Plain-text transcript folders under the user's home folder.
    pub transcripts: &'static [&'static str],
    /// Where system-wide policy lives on macOS, when it is not the Linux path.
    pub system_dir_macos: Option<&'static str>,
    pub system_dir_linux: &'static str,
}

/// The seven agents, in the order the docs list them.
pub const AGENTS: [&AgentSpec; 7] = [
    &AgentSpec {
        id: "claude-code",
        aliases: &["claude"],
        program: "claude",
        config_env: "CLAUDE_CONFIG_DIR",
        config_env_names_parent: false,
        default_dir: ".claude",
        xdg_subdir: None,
        settings_rel: "settings.json",
        dir_up: 1,
        hook_events: &[
            HookEvent { name: "UserPromptSubmit", matcher: None },
            HookEvent { name: "PreToolUse", matcher: Some("*") },
            HookEvent { name: "PostToolUse", matcher: Some("*") },
            HookEvent { name: "MessageDisplay", matcher: None },
        ],
        hook_kind: HookKind::JsonGroups,
        hook_protocol: hook::Agent::ClaudeCode,
        plugin: None,
        managed: ManagedKind::Claude,
        check: CheckKind::Claude,
        mcp: McpSpec { kind: McpKind::ClaudeJson, file: ".claude.json", path: &["mcpServers"], entry: McpEntry::ClaudeStdio },
        instructions: InstructionsSpec { rel: "skills/veilbridge/SKILL.md", whole: Some(crate::instructions::claude_skill) },
        keep: &["ANTHROPIC_", "CLAUDE_"],
        egress: &["api.anthropic.com"],
        egress_proxy: true,
        strip_flag: None,
        gateway: GatewayKind::Anthropic,
        trust: TrustKind::None,
        transcripts: &[".claude/projects", ".claude/sessions"],
        system_dir_macos: Some("/Library/Application Support/ClaudeCode"),
        system_dir_linux: "/etc/claude-code",
    },
    &AgentSpec {
        id: "codex",
        aliases: &[],
        program: "codex",
        config_env: "CODEX_HOME",
        config_env_names_parent: false,
        default_dir: ".codex",
        xdg_subdir: None,
        settings_rel: "hooks.json",
        dir_up: 1,
        hook_events: &[
            HookEvent { name: "UserPromptSubmit", matcher: None },
            HookEvent { name: "PreToolUse", matcher: Some("*") },
            HookEvent { name: "PostToolUse", matcher: Some("*") },
        ],
        hook_kind: HookKind::JsonGroups,
        hook_protocol: hook::Agent::Codex,
        plugin: None,
        managed: ManagedKind::Codex,
        check: CheckKind::Codex,
        mcp: McpSpec { kind: McpKind::CodexToml, file: "config.toml", path: &[], entry: McpEntry::Stdio },
        instructions: InstructionsSpec { rel: "AGENTS.md", whole: None },
        keep: &["OPENAI_", "CODEX_"],
        egress: &["api.openai.com", "ab.chatgpt.com", "github.com"],
        egress_proxy: true,
        strip_flag: None,
        gateway: GatewayKind::CodexArg,
        trust: TrustKind::CodexAppServer,
        transcripts: &[".codex/sessions", ".codex/archived_sessions"],
        system_dir_macos: None,
        system_dir_linux: "/etc/codex",
    },
    &AgentSpec {
        id: "gemini-cli",
        aliases: &["gemini"],
        program: "gemini",
        config_env: "GEMINI_CLI_HOME",
        config_env_names_parent: true,
        default_dir: ".gemini",
        xdg_subdir: None,
        settings_rel: "settings.json",
        dir_up: 1,
        hook_events: &[
            HookEvent { name: "BeforeAgent", matcher: None },
            HookEvent { name: "BeforeTool", matcher: Some(".*") },
            HookEvent { name: "AfterTool", matcher: Some(".*") },
            HookEvent { name: "BeforeModel", matcher: None },
        ],
        hook_kind: HookKind::GeminiGroups,
        hook_protocol: hook::Agent::Gemini,
        plugin: None,
        managed: ManagedKind::Gemini,
        check: CheckKind::Gemini,
        mcp: McpSpec { kind: McpKind::Json, file: "settings.json", path: &["mcpServers"], entry: McpEntry::Stdio },
        instructions: InstructionsSpec { rel: "GEMINI.md", whole: None },
        keep: &["GEMINI_", "GOOGLE_"],
        egress: &["generativelanguage.googleapis.com", "play.googleapis.com"],
        egress_proxy: true,
        strip_flag: None,
        gateway: GatewayKind::Gemini,
        trust: TrustKind::None,
        transcripts: &[".gemini/tmp", ".gemini/sessions"],
        system_dir_macos: Some("/Library/Application Support/GeminiCli"),
        system_dir_linux: "/etc/gemini-cli",
    },
    &AgentSpec {
        id: "copilot-cli",
        aliases: &["copilot"],
        program: "copilot",
        config_env: "COPILOT_HOME",
        config_env_names_parent: false,
        default_dir: ".copilot",
        xdg_subdir: None,
        settings_rel: "hooks/veilbridge.json",
        dir_up: 2,
        hook_events: &[
            HookEvent { name: "userPromptTransformed", matcher: None },
            HookEvent { name: "preToolUse", matcher: None },
            HookEvent { name: "postToolUse", matcher: None },
        ],
        hook_kind: HookKind::CopilotFile,
        hook_protocol: hook::Agent::Copilot,
        plugin: None,
        managed: ManagedKind::Copilot,
        check: CheckKind::Copilot,
        mcp: McpSpec { kind: McpKind::Json, file: "mcp-config.json", path: &["mcpServers"], entry: McpEntry::CopilotLocal },
        instructions: InstructionsSpec { rel: "copilot-instructions.md", whole: None },
        keep: &["COPILOT_", "GITHUB_", "GH_"],
        egress: &["api.github.com", "github.com"],
        egress_proxy: true,
        strip_flag: None,
        gateway: GatewayKind::CopilotByok,
        trust: TrustKind::None,
        transcripts: &[".copilot/session-state", ".copilot/logs", ".copilot/history"],
        system_dir_macos: None,
        system_dir_linux: "/etc/github-copilot",
    },
    &AgentSpec {
        id: "opencode",
        aliases: &[],
        program: "opencode",
        config_env: "OPENCODE_CONFIG_DIR",
        config_env_names_parent: false,
        default_dir: ".config/opencode",
        xdg_subdir: Some("opencode"),
        settings_rel: "plugin/veilbridge.js",
        dir_up: 2,
        hook_events: &[HookEvent { name: "plugin", matcher: None }],
        hook_kind: HookKind::Plugin,
        hook_protocol: hook::Agent::Shim,
        plugin: Some(PluginKind::Opencode),
        managed: ManagedKind::Opencode,
        check: CheckKind::Shim,
        mcp: McpSpec { kind: McpKind::OpencodeJson, file: "opencode.json", path: &["mcp"], entry: McpEntry::OpencodeLocal },
        instructions: InstructionsSpec { rel: "AGENTS.md", whole: None },
        keep: &["OPENCODE_", "ANTHROPIC_", "OPENAI_", "GOOGLE_", "GEMINI_"],
        egress: &[
            "api.anthropic.com",
            "api.openai.com",
            "generativelanguage.googleapis.com",
            "opencode.ai",
            "models.opencode.ai",
            "registry.npmjs.org",
        ],
        egress_proxy: true,
        strip_flag: Some("--pure"),
        gateway: GatewayKind::Opencode,
        trust: TrustKind::None,
        transcripts: &[".local/share/opencode/storage", ".local/share/opencode/session"],
        system_dir_macos: Some("/Library/Application Support/opencode"),
        system_dir_linux: "/etc/opencode",
    },
    &AgentSpec {
        id: "omp",
        aliases: &[],
        program: "omp",
        config_env: "PI_CODING_AGENT_DIR",
        config_env_names_parent: false,
        default_dir: ".omp/agent",
        xdg_subdir: None,
        settings_rel: "hooks/pre/veilbridge.js",
        dir_up: 3,
        hook_events: &[HookEvent { name: "plugin", matcher: None }],
        hook_kind: HookKind::Plugin,
        hook_protocol: hook::Agent::Shim,
        plugin: Some(PluginKind::Omp),
        managed: ManagedKind::Omp,
        check: CheckKind::Shim,
        mcp: McpSpec { kind: McpKind::Json, file: "mcp.json", path: &["mcpServers"], entry: McpEntry::Stdio },
        instructions: InstructionsSpec { rel: "AGENTS.md", whole: None },
        keep: &["PI_", "OMP_", "ANTHROPIC_", "OPENAI_", "GEMINI_", "GOOGLE_"],
        egress: &[
            "api.anthropic.com",
            "api.openai.com",
            "generativelanguage.googleapis.com",
            "api.commandcode.ai",
            "api.kilo.ai",
            "api.venice.ai",
            "api.github.com",
            "catalog.stencil.so",
            "coding-intl.dashscope.aliyuncs.com",
            "hyper.charm.land",
            "registry.npmjs.org",
            "zenmux.ai",
        ],
        egress_proxy: true,
        strip_flag: Some("--no-extensions"),
        gateway: GatewayKind::Omp,
        trust: TrustKind::None,
        transcripts: &[".omp/agent/sessions", ".omp/sessions", ".omp/agent/history"],
        system_dir_macos: None,
        system_dir_linux: "/usr/local/bin",
    },
    &AgentSpec {
        id: "cursor",
        aliases: &["cursor-agent"],
        program: "cursor-agent",
        config_env: "CURSOR_CONFIG_DIR",
        config_env_names_parent: false,
        default_dir: ".cursor",
        xdg_subdir: None,
        settings_rel: "hooks.json",
        dir_up: 1,
        hook_events: &[
            HookEvent { name: "beforeSubmitPrompt", matcher: None },
            HookEvent { name: "preToolUse", matcher: None },
            HookEvent { name: "beforeReadFile", matcher: None },
            HookEvent { name: "postToolUse", matcher: None },
        ],
        hook_kind: HookKind::CursorFile,
        hook_protocol: hook::Agent::Cursor,
        plugin: None,
        managed: ManagedKind::Cursor,
        check: CheckKind::Cursor,
        mcp: McpSpec { kind: McpKind::Json, file: "mcp.json", path: &["mcpServers"], entry: McpEntry::Stdio },
        instructions: InstructionsSpec { rel: "rules/veilbridge.mdc", whole: Some(crate::instructions::cursor_rule) },
        keep: &["CURSOR_"],
        egress: &[],
        egress_proxy: false,
        strip_flag: None,
        gateway: GatewayKind::Cursor,
        trust: TrustKind::None,
        transcripts: &[".cursor/projects"],
        system_dir_macos: Some("/Library/Application Support/Cursor"),
        system_dir_linux: "/etc/cursor",
    },
];

/// The canonical ids as one line, for help text. Kept in sync with [`AGENTS`] by a test.
pub const AGENT_HELP: &str = "The agent: claude-code, codex, gemini-cli, copilot-cli, opencode, omp or cursor (aliases: claude, gemini, copilot, cursor-agent)";

/// Extra ids `mcp install` and `mcp remove` accept: the desktop apps' MCP files.
pub const MCP_EXTRAS: [&str; 2] = ["claude-desktop", "vscode"];

/// Extra ids `skill install` and `skill remove` accept.
pub const SKILL_EXTRAS: [&str; 2] = ["agents", "all"];

/// The row for a canonical id, or `None` for anything else.
pub fn spec(id: &str) -> Option<&'static AgentSpec> {
    AGENTS.iter().find(|s| s.id == id).copied()
}

/// The row for a canonical name or an alias, or `None` for anything else.
pub fn resolve(name: &str) -> Option<&'static AgentSpec> {
    AGENTS.iter().find(|s| s.id == name || s.aliases.contains(&name)).copied()
}

/// The canonical ids, comma-separated, for error messages.
pub fn id_list() -> String {
    AGENTS.iter().map(|s| s.id).collect::<Vec<_>>().join(", ")
}

/// Resolve a name a command was given, printing `alias -> id` when an alias was used,
/// and refusing anything that is neither an agent nor one of the command's `extras`.
pub fn resolve_for(command: &str, name: &str, extras: &[&str]) -> Result<String> {
    if let Some(spec) = resolve(name) {
        if spec.id != name {
            eprintln!("{name} -> {}", spec.id);
        }
        return Ok(spec.id.to_string());
    }
    if extras.contains(&name) {
        return Ok(name.to_string());
    }
    let extras = if extras.is_empty() { String::new() } else { format!(" (or {})", extras.join(", ")) };
    bail!("unknown agent {name:?} for {command}: use one of {}{extras}", id_list())
}

/// Resolve the target of `run`: an agent name or alias, or any other program, which is
/// started with its environment scrubbed.
pub fn resolve_program(name: &str) -> String {
    match resolve(name) {
        Some(spec) => {
            if spec.id != name {
                eprintln!("{name} -> {}", spec.id);
            }
            spec.id.to_string()
        }
        None => name.to_string(),
    }
}

/// The hook protocol `veilbridge hook <agent>` answers in, for an agent whose hooks are
/// not a plugin (the plugin agents' shim sends `shim`).
pub fn hook_protocol(agent: &str) -> Option<hook::Agent> {
    spec(agent).filter(|s| s.hook_kind != HookKind::Plugin).map(|s| s.hook_protocol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_resolve_to_the_canonical_ids() {
        for spec in AGENTS {
            assert_eq!(resolve(spec.id).map(|s| s.id), Some(spec.id));
        }
        assert_eq!(resolve("claude").map(|s| s.id), Some("claude-code"));
        assert_eq!(resolve("gemini").map(|s| s.id), Some("gemini-cli"));
        assert_eq!(resolve("copilot").map(|s| s.id), Some("copilot-cli"));
        assert_eq!(resolve("cursor-agent").map(|s| s.id), Some("cursor"));
        assert!(resolve("fish").is_none());
        assert!(resolve("").is_none());
    }

    #[test]
    fn the_help_lists_every_id() {
        for spec in AGENTS {
            assert!(AGENT_HELP.contains(spec.id), "{} missing from the help", spec.id);
        }
    }

    #[test]
    fn extras_are_accepted_only_by_the_commands_that_name_them() {
        assert_eq!(resolve_for("mcp", "vscode", &MCP_EXTRAS).unwrap(), "vscode");
        assert_eq!(resolve_for("skill", "all", &SKILL_EXTRAS).unwrap(), "all");
        assert!(resolve_for("hooks", "vscode", &[]).is_err());
        let err = format!("{}", resolve_for("hooks", "fish", &[]).unwrap_err());
        assert!(err.contains("fish") && err.contains("claude-code") && err.contains("cursor"), "{err}");
    }

    #[test]
    fn a_name_is_resolved_to_its_id_for_commands() {
        assert_eq!(resolve_program("claude"), "claude-code");
        assert_eq!(resolve_program("fish"), "fish");
        assert_eq!(resolve_for("hooks", "gemini", &[]).unwrap(), "gemini-cli");
        assert_eq!(hook_protocol("claude-code"), Some(hook::Agent::ClaudeCode));
        assert_eq!(hook_protocol("cursor"), Some(hook::Agent::Cursor));
        // A plugin agent's hook arrives through the shim, not under the agent's own name.
        assert_eq!(hook_protocol("opencode"), None);
        assert_eq!(hook_protocol("omp"), None);
        assert_eq!(hook_protocol("fish"), None);
    }

    #[test]
    fn ids_and_aliases_are_unique() {
        let mut seen = std::collections::BTreeSet::new();
        for spec in AGENTS {
            assert!(seen.insert(spec.id), "duplicate id {}", spec.id);
            for alias in spec.aliases {
                assert!(seen.insert(alias), "duplicate name {alias}");
            }
        }
    }

    /// The values the table replaced, pinned here: a migrated field must not drift.
    #[test]
    fn the_table_holds_the_values_the_per_agent_matches_had() {
        let expected = [
            ("claude-code", "claude", ".claude", "settings.json", 1, 4, &["mcpServers"][..], "skills/veilbridge/SKILL.md", GatewayKind::Anthropic, "/etc/claude-code"),
            ("codex", "codex", ".codex", "hooks.json", 1, 3, &[][..], "AGENTS.md", GatewayKind::CodexArg, "/etc/codex"),
            ("gemini-cli", "gemini", ".gemini", "settings.json", 1, 4, &["mcpServers"][..], "GEMINI.md", GatewayKind::Gemini, "/etc/gemini-cli"),
            ("copilot-cli", "copilot", ".copilot", "hooks/veilbridge.json", 2, 3, &["mcpServers"][..], "copilot-instructions.md", GatewayKind::CopilotByok, "/etc/github-copilot"),
            ("opencode", "opencode", ".config/opencode", "plugin/veilbridge.js", 2, 1, &["mcp"][..], "AGENTS.md", GatewayKind::Opencode, "/etc/opencode"),
            ("omp", "omp", ".omp/agent", "hooks/pre/veilbridge.js", 3, 1, &["mcpServers"][..], "AGENTS.md", GatewayKind::Omp, "/usr/local/bin"),
            ("cursor", "cursor-agent", ".cursor", "hooks.json", 1, 4, &["mcpServers"][..], "rules/veilbridge.mdc", GatewayKind::Cursor, "/etc/cursor"),
        ];
        assert_eq!(expected.len(), AGENTS.len());
        for (id, program, dir, settings, up, events, mcp_path, instructions, gateway, system) in expected {
            let spec = spec(id).unwrap_or_else(|| panic!("{id} missing"));
            assert_eq!(spec.program, program, "{id}");
            assert_eq!(spec.default_dir, dir, "{id}");
            assert_eq!(spec.settings_rel, settings, "{id}");
            assert_eq!(spec.dir_up, up, "{id}");
            assert_eq!(spec.hook_events.len(), events, "{id}");
            assert_eq!(spec.mcp.path, mcp_path, "{id}");
            assert_eq!(spec.instructions.rel, instructions, "{id}");
            assert_eq!(spec.gateway, gateway, "{id}");
            assert_eq!(spec.system_dir_linux, system, "{id}");
        }
    }

    /// Every consumer derives from the row: no second copy can disagree with it.
    #[cfg(unix)]
    #[test]
    fn every_consumer_reads_the_spec() {
        use std::path::PathBuf;
        let dir = PathBuf::from("/tmp/vb-spec");
        for spec in AGENTS {
            let id = spec.id;
            let t = crate::launch::target(id);
            assert_eq!(t.agent, Some(id), "{id}");
            assert_eq!(t.program, spec.program, "{id}");
            assert_eq!(t.keep, spec.keep, "{id}");
            assert_eq!(t.egress, spec.egress, "{id}");
            assert_eq!(t.egress_proxy, spec.egress_proxy, "{id}");
            assert_eq!(t.strip_flag, spec.strip_flag, "{id}");
            assert_eq!(t.gateway, spec.gateway, "{id}");

            let events: Vec<_> = spec.hook_events.iter().map(|e| (e.name, e.matcher)).collect();
            assert_eq!(crate::install::events_for(id), events, "{id}");

            let settings = crate::agent_settings(id, Some(dir.clone())).unwrap();
            assert_eq!(settings, dir.join(spec.settings_rel), "{id}");
            // --config-dir names the agent's own folder, so climbing dir_up lands on it.
            let folder = crate::agent_dir(id, Some(dir.clone())).unwrap();
            assert_eq!(folder, dir, "{id}");
            let default_folder = dir.join(spec.default_dir);
            let (var, value) = crate::agent_config_env_dir(id, &default_folder).unwrap();
            assert_eq!(var, spec.config_env, "{id}");
            assert_eq!(value, if spec.config_env_names_parent { dir.clone() } else { default_folder }, "{id}");

            if spec.mcp.kind == McpKind::Json {
                assert_eq!(crate::mcp_json_file(id, Some(dir.clone())).unwrap(), folder.join(spec.mcp.file), "{id}");
                assert_eq!(crate::install::mcp_json_path(id, 1).unwrap(), spec.mcp.path.to_vec(), "{id}");
            }
            let (file, whole) = crate::skill_file(id, Some(dir.clone())).unwrap();
            assert_eq!(file, folder.join(spec.instructions.rel), "{id}");
            assert_eq!(whole.is_some(), spec.instructions.whole.is_some(), "{id}");
        }
    }
}
