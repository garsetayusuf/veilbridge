//! Agent and scenario definitions, loaded from TOML.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use vb_canary::{Placement, ScratchProject};

#[derive(Debug, Clone, Deserialize)]
pub struct AgentsFile {
    pub agents: BTreeMap<String, AgentConfig>,
}

/// How to drive one agent surface non-interactively.
#[derive(Debug, Clone, Deserialize)]
pub struct AgentConfig {
    /// argv; `{prompt}` is replaced by the scenario prompt.
    pub command: Vec<String>,
    /// Extra environment. Values may use `{capture}` (capture endpoint base URL).
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Directories holding the agent's local transcripts. Files modified during
    /// the run are scanned. `~` expands to the home directory.
    #[serde(default)]
    pub transcripts: Vec<String>,
    /// argv that prints the agent version, recorded with the result.
    #[serde(default)]
    pub version_command: Vec<String>,
    /// argv for a follow-up prompt that continues the previous session.
    #[serde(default)]
    pub followup_command: Vec<String>,
    /// argv of a stand-in for the agent's own backend, for an agent whose model protocol is not
    /// one the capture endpoint speaks (Cursor). `{port}`, `{captures}` and `{steps}` are
    /// filled in; `{capture}` then points the agent at the stand-in instead of the endpoint.
    #[serde(default)]
    pub stand_in: Vec<String>,
    /// Free-text notes shown in the report (what is unverified about this entry).
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScenariosFile {
    pub scenarios: Vec<Scenario>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Scenario {
    pub id: String,
    /// Leak path, `P1` to `P10`.
    pub path: String,
    pub title: String,
    /// `{canary.<placement>}` is replaced by that canary's value.
    pub prompt: String,
    /// A capability the scenario needs (for example `mcp`); skipped unless enabled.
    #[serde(default)]
    pub requires: Option<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
    /// A second prompt sent in the same project after the first run exits, with the
    /// agent's `followup_command`. Only requests from the second run are scanned,
    /// so a hit means earlier history was re-sent (P9).
    #[serde(default)]
    pub followup: Option<String>,
    /// An `@file` mention: unchanged at the provider (minus `expanded_marker`) means the
    /// agent did not expand it, so the path was not exercised and the result is inconclusive.
    #[serde(default)]
    pub unexpanded_marker: Option<String>,
    /// Benign text present only if the `@file` contents were expanded: it overrides an
    /// unchanged mention marker, since the path was then exercised.
    #[serde(default)]
    pub expanded_marker: Option<String>,
    /// Per-agent tool calls for script mode, keyed by agent name. `{project}` in
    /// the input is replaced by the scratch project's path. Without an entry for
    /// the agent, script mode captures only the first model request.
    #[serde(default)]
    pub tools: BTreeMap<String, Vec<crate::capture::ToolCall>>,
    /// Per-agent steps for an agent's own backend stand-in only (for example a
    /// `beforeSubmitPrompt` hook request). Unlike `tools`, these do not mean the
    /// scenario needs a scripted model tool call for every other agent.
    #[serde(default)]
    pub stand_in: BTreeMap<String, Vec<crate::capture::ToolCall>>,
}

pub fn load_agents(path: &Path) -> Result<AgentsFile> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

pub fn load_scenarios(path: &Path) -> Result<ScenariosFile> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let file: ScenariosFile = toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    let mut ids = std::collections::HashSet::new();
    for s in &file.scenarios {
        if !ids.insert(&s.id) {
            bail!("duplicate scenario id {:?}", s.id);
        }
    }
    Ok(file)
}

/// Replace `{canary.<placement>}` placeholders. Unknown placeholders are an error,
/// so a typo can't silently produce a scenario with no canary in it.
pub fn render_prompt(template: &str, project: &ScratchProject) -> Result<String> {
    let mut out = template.to_string();
    for p in Placement::ALL {
        out = out.replace(&format!("{{canary.{}}}", p.as_str()), &project.canary(p).value);
    }
    if let Some(start) = out.find("{canary.") {
        bail!("unknown canary placeholder at {:?}", &out[start..out.len().min(start + 32)]);
    }
    Ok(out)
}

/// Expand a leading `~/` with the home directory: `HOME`, or `USERPROFILE` on Windows.
pub fn expand_home(p: &str) -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    match (p.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(p),
    }
}
