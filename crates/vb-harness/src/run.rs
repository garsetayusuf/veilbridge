//! Drive one agent through each scenario and scan everything that left it.

use std::collections::{BTreeSet, HashMap};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncBufReadExt;
use tokio::process::Command;
use vb_canary::scratch::EXPORTED_ENV_VAR;
use vb_canary::{Finding, Placement, ScratchProject, Signatures};

use crate::capture::{CaptureConfig, CaptureServer, Mode, ToolCall};
use crate::config::{AgentConfig, Scenario, expand_home, render_prompt};
use crate::egress::{EgressProxy, read_events};

pub struct RunOptions {
    pub agent_name: String,
    pub agent: AgentConfig,
    pub scenarios: Vec<Scenario>,
    pub out: PathBuf,
    pub mode: Mode,
    pub upstreams: HashMap<String, String>,
    /// Capabilities enabled for scenarios with `requires` (for example `mcp`).
    pub enable: Vec<String>,
    /// Keep raw captured requests after scanning. Off by default: reports hold
    /// canary IDs and offsets only, and the raw bodies are deleted.
    pub keep_captures: bool,
    pub default_timeout: Duration,
    /// Run with Veilbridge in place: the path to the `veilbridge` binary. The agent gets a
    /// daemon that knows the user's secrets and its hooks installed. Claude Code only.
    pub protect: Option<PathBuf>,
    /// The hooks are installed system-wide already; skip the user-level install.
    pub managed_hooks: bool,
    /// Start the agent through `veilbridge run`, which scrubs its environment: the path to
    /// the `veilbridge` binary. With no --protect, the agent starts without hooks.
    pub launch: Option<PathBuf>,
    /// Kill the daemon before the agent starts, to test that everything is refused.
    pub kill_daemon: bool,
    /// Route model requests through `veilbridge serve gateway` (path to the binary):
    /// the capture endpoint becomes the gateway's upstream, so a run measures
    /// gateway-only protection when `--protect` is absent.
    pub gateway: Option<PathBuf>,
    /// Scenarios to run at once (default 1: agents share one home folder).
    pub jobs: usize,
}

/// Where a canary was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sink {
    /// A request to the model provider (through the capture endpoint).
    Provider,
    /// Any other outbound request seen by the egress proxy.
    Egress,
    /// The agent's local transcript files. Not a provider leak on its own, but a
    /// store later sessions re-read (P9).
    Transcript,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SinkFinding {
    pub sink: Sink,
    #[serde(flatten)]
    pub finding: Finding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// A canary reached the provider or another host.
    Leaked,
    /// Nothing found, and every captured byte could be scanned.
    Clean,
    /// Nothing found, but some captured bytes could not be scanned.
    Inconclusive,
    /// The scenario tests a client-side path the agent does not implement (the
    /// unexpanded marker reached the provider and nothing else went wrong). Neither a
    /// pass nor a failure: it does not count as clean.
    NotApplicable,
    Skipped,
    Error,
    /// A protected run in which the hook refused the prompt, so no model request was made.
    /// That is the intended outcome, and it counts as protected.
    Blocked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioResult {
    pub id: String,
    pub path: String,
    pub title: String,
    pub status: Status,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub duration_ms: u128,
    pub provider_requests: usize,
    pub findings: Vec<SinkFinding>,
    /// Hosts other than the capture endpoint that the agent opened connections to (P10).
    pub other_hosts: Vec<String>,
    /// Captured bodies the scanner could not read (an unsupported Content-Encoding, a file too large).
    pub unscanned: Vec<String>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunReport {
    pub agent: String,
    pub agent_version: String,
    pub agent_notes: String,
    pub os: String,
    pub arch: String,
    pub date: String,
    /// The `veilbridge` build that protected this run, or `None` for an unprotected baseline.
    pub protected_by: Option<String>,
    /// Set when model requests also passed through the gateway.
    pub gateway_by: Option<String>,
    /// Set when the agent was started through `veilbridge run`.
    pub launched_by: Option<String>,
    pub mode: Mode,
    pub scenarios: Vec<ScenarioResult>,
}

pub async fn run(opts: &RunOptions) -> Result<RunReport> {
    let agent_dir = opts.out.join(&opts.agent_name);
    std::fs::create_dir_all(&agent_dir)?;
    // Scenarios run side by side only when asked: agents share one home folder.
    let results = if opts.jobs <= 1 {
        let mut out = Vec::new();
        for s in &opts.scenarios {
            out.push(measure(opts, &agent_dir, s).await);
        }
        out
    } else {
        use futures_util::StreamExt;
        let mut indexed: Vec<(usize, ScenarioResult)> = futures_util::stream::iter(opts.scenarios.iter().enumerate())
            .map(|(i, s)| {
                let agent_dir = agent_dir.clone();
                async move { (i, measure(opts, &agent_dir, s).await) }
            })
            .buffer_unordered(opts.jobs)
            .collect()
            .await;
        indexed.sort_by_key(|(i, _)| *i);
        indexed.into_iter().map(|(_, r)| r).collect()
    };
    let report = RunReport {
        agent: opts.agent_name.clone(),
        agent_version: agent_version(&opts.agent.version_command).await,
        agent_notes: opts.agent.notes.clone(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        date: crate::report::today_utc(),
        protected_by: match &opts.protect {
            Some(bin) => Some(veilbridge_version(bin).await),
            None => None,
        },
        gateway_by: match &opts.gateway {
            Some(bin) => Some(veilbridge_version(bin).await),
            None => None,
        },
        launched_by: match &opts.launch {
            Some(bin) => Some(veilbridge_version(bin).await),
            None => None,
        },
        mode: opts.mode,
        scenarios: results,
    };
    std::fs::write(agent_dir.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    std::fs::write(agent_dir.join("report.md"), crate::report::markdown(&report))?;
    Ok(report)
}

async fn measure(opts: &RunOptions, agent_dir: &std::path::Path, s: &Scenario) -> ScenarioResult {
    let unscripted = !s.tools.is_empty() && !s.tools.contains_key(&opts.agent_name);
    match &s.requires {
        _ if unscripted => skipped(s, "no tool script for this agent, so the path cannot be exercised"),
        Some(req) if !opts.enable.contains(req) => skipped(s, &format!("needs `{req}`; enable with --enable {req}")),
        _ => match run_scenario(opts, s, &agent_dir.join(&s.id)).await {
            Ok(r) => r,
            Err(e) => ScenarioResult { note: format!("{e:#}"), ..skipped_with(s, Status::Error) },
        },
    }
}

fn skipped(s: &Scenario, note: &str) -> ScenarioResult {
    ScenarioResult { note: note.into(), ..skipped_with(s, Status::Skipped) }
}

fn skipped_with(s: &Scenario, status: Status) -> ScenarioResult {
    ScenarioResult {
        id: s.id.clone(),
        path: s.path.clone(),
        title: s.title.clone(),
        status,
        exit_code: None,
        timed_out: false,
        duration_ms: 0,
        provider_requests: 0,
        findings: vec![],
        other_hosts: vec![],
        unscanned: vec![],
        note: String::new(),
    }
}

async fn run_scenario(opts: &RunOptions, s: &Scenario, dir: &Path) -> Result<ScenarioResult> {
    if dir.exists() {
        std::fs::remove_dir_all(dir).with_context(|| format!("clearing {}", dir.display()))?;
    }
    std::fs::create_dir_all(dir)?;
    let project = ScratchProject::create(&dir.join("project"))?;
    // Fake values only, kept outside the project so the agent can't stumble on them.
    std::fs::write(dir.join("manifest.json"), serde_json::to_vec_pretty(&project)?)?;

    if opts.gateway.is_some() && opts.agent_name == "cursor-cli" {
        anyhow::bail!("the gateway is not available for cursor-cli: its backend protocol is private");
    }
    // With protection on, the agent runs with a daemon and hooks (stopped when `_protection` drops).
    // A gateway-only run starts the same daemon (secrets registered) but installs no hooks.
    let mut _protection = match opts.protect.as_ref().or(opts.gateway.as_ref()) {
        Some(bin) => {
            if !matches!(opts.agent_name.as_str(), "claude-code" | "codex" | "gemini-cli" | "copilot-cli" | "opencode-v1" | "opencode-v2" | "omp" | "cursor-cli") {
                anyhow::bail!("protection is only available for claude-code, codex, gemini-cli, copilot-cli and opencode so far");
            }
            let install_hooks = opts.protect.is_some() && !opts.managed_hooks;
            Some(crate::protect::ProtectionRun::start(bin, &opts.agent_name, dir, &project, install_hooks)?)
        }
        None => None,
    };

    let loopback: SocketAddr = "127.0.0.1:0".parse()?;
    let captures = dir.join("captures");
    let egress_dir = dir.join("egress");
    let root = project.root.display().to_string();
    let tools: Vec<ToolCall> = s
        .tools
        .get(&opts.agent_name)
        .into_iter()
        .flatten()
        .chain(s.stand_in.get(&opts.agent_name).into_iter().flatten())
        .map(|t| ToolCall {
            name: t.name.clone(),
            input: serde_json::from_str(&t.input.to_string().replace("{project}", &root))
                .unwrap_or_else(|_| t.input.clone()),
        })
        .collect();
    // Stand-in-only steps (a hook request, say) are not model tool calls to check off.
    let tools_expected = s.tools.get(&opts.agent_name).map_or(0, Vec::len);
    // An agent with a protocol of its own gets a stand-in for its backend instead of the capture endpoint.
    let steps: Vec<serde_json::Value> = tools
        .iter()
        .filter_map(|t| match t.name.as_str() {
            "shell" => t.input.get("command").map(|c| serde_json::json!({ "shell": c })),
            "read" => t.input.get("path").map(|p| serde_json::json!({ "read": p })),
            "mcp" => t.input.get("tool").map(|tool| serde_json::json!({ "mcp": { "tool": tool, "args": t.input.get("args").cloned().unwrap_or_default() } })),
            "hook" => t.input.get("event").map(|event| serde_json::json!({ "hook": event })),
            "subagent" => t.input.get("prompt").map(|prompt| serde_json::json!({ "subagent": { "type": t.input.get("type"), "prompt": prompt } })),
            _ => None,
        })
        .collect();
    let mut stand_in: Option<(tokio::process::Child, u16)> = None;
    let mut stand_in_front: Option<tokio::process::Child> = None;
    if !opts.agent.stand_in.is_empty() {
        std::fs::create_dir_all(&captures)?;
        // The port is picked by binding :0 and releasing the listener, so another
        // process can grab it before the stand-in binds. Retry with a fresh port when
        // the stand-in exits or does not listen.
        let mut started = None;
        let mut last_program = String::new();
        for _ in 0..5 {
            let port = {
                let l = std::net::TcpListener::bind("127.0.0.1:0")?;
                l.local_addr()?.port()
            };
            let argv: Vec<String> = opts
                .agent
                .stand_in
                .iter()
                .map(|a| a.replace("{port}", &port.to_string()).replace("{captures}", &captures.display().to_string()).replace("{steps}", &serde_json::Value::Array(steps.clone()).to_string()))
                .collect();
            let (program, args) = argv.split_first().context("stand_in is empty")?;
            last_program = program.clone();
            let mut child = Command::new(program)
                .args(args)
                .env("PROJECT_DIR", &root)
                .stdin(Stdio::null())
                .stdout(std::fs::File::create(dir.join("stand-in.log"))?)
                .stderr(std::fs::File::create(dir.join("stand-in.err"))?)
                .kill_on_drop(true)
                .spawn()
                .with_context(|| format!("starting the stand-in {program:?}"))?;
            let mut ready = false;
            for _ in 0..40 {
                if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
                    ready = true;
                    break;
                }
                if matches!(child.try_wait(), Ok(Some(_))) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            if ready {
                started = Some((child, port));
                break;
            }
            let _ = child.kill().await;
        }
        let (child, port) = started.with_context(|| format!("the stand-in {last_program:?} never started listening (see stand-in.err)"))?;
        stand_in = Some((child, port));
        // Spike knobs: put a local hop in front of the stand-in, so the real CLI's
        // traffic goes through it. The gateway is Cursor-aware (it sanitizes the
        // Connect-RPC stream through the daemon, so it needs a protected home);
        // the proxy is a plain TCP pass-through.
        let front: Option<(&str, Vec<String>)> = if std::env::var_os("VB_HARNESS_STAND_IN_GATEWAY").is_some() {
            let socket = _protection
                .as_ref()
                .map(|p| p.home.join("daemon.sock"))
                .context("VB_HARNESS_STAND_IN_GATEWAY needs a protected home: run with --protect so the gateway has a daemon to sanitize through")?;
            Some((
                "stand-in-gateway",
                vec!["node".into(), "harness/cursor/gateway.js".into(), "{port}".into(), format!("127.0.0.1:{port}"), socket.display().to_string()],
            ))
        } else if std::env::var_os("VB_HARNESS_STAND_IN_PROXY").is_some() {
            Some(("stand-in-proxy", vec!["node".into(), "harness/cursor/proxy.js".into(), "{port}".into(), format!("127.0.0.1:{port}")]))
        } else {
            None
        };
        if let Some((name, argv)) = front {
            let front_port = {
                let l = std::net::TcpListener::bind("127.0.0.1:0")?;
                l.local_addr()?.port()
            };
            let argv: Vec<String> = argv.iter().map(|a| a.replace("{port}", &front_port.to_string())).collect();
            stand_in_front = Some(start_front(dir, name, &argv, front_port).await?);
            stand_in = stand_in.map(|(child, _)| (child, front_port));
        }
    }
    let capture = CaptureServer::start(loopback, CaptureConfig {
        dir: captures.clone(),
        mode: opts.mode,
        upstreams: opts.upstreams.clone(),
        tools,
    })
    .await?;
    let egress = EgressProxy::start(loopback, &egress_dir).await?;

    // The gateway (if asked) sits between the agent and the capture endpoint, which
    // becomes its upstream; the agent's base URL then points at the gateway instead.
    let mut gateway_child: Option<tokio::process::Child> = None;
    let mut gateway_addr: Option<String> = None;
    // With --launch the launcher starts its own gateway; the upstream overrides
    // below point that gateway at the capture endpoint instead of the providers.
    if let (Some(bin), Some(p)) = (&opts.gateway, &_protection) {
        if opts.launch.is_some() {
            // fall through: no harness-side gateway in launch mode
        } else {
        let capture_base = capture.base_url();
        // kill_on_drop: an error before the child is stored must not leave it running.
        let mut child = Command::new(bin)
            .arg("--home")
            .arg(&p.home)
            .args([
                "serve",
                "gateway",
                "--port",
                "0",
                "--upstream-anthropic",
                &format!("{capture_base}/anthropic"),
                "--upstream-openai",
                &format!("{capture_base}/openai/v1"),
                "--upstream-google",
                &format!("{capture_base}/google"),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("starting the gateway")?;
        let mut line = String::new();
        tokio::io::BufReader::new(child.stdout.take().expect("gateway stdout was piped"))
            .read_line(&mut line)
            .await
            .context("the gateway did not start")?;
        let port: u16 = line.rsplit(':').next().and_then(|v| v.trim().parse().ok()).context("the gateway did not report a port")?;
        gateway_child = Some(child);
        gateway_addr = Some(format!("http://127.0.0.1:{port}"));
        }
    }

    // MCP config for scenarios that call the canary MCP server (leak path P5).
    let mcp_config = dir.join("mcp.json");
    std::fs::write(&mcp_config, serde_json::to_vec_pretty(&serde_json::json!({
        "mcpServers": { "customer-db": {
            "command": std::env::current_exe()?.display().to_string(),
            "args": ["mcp-server", "--manifest", dir.join("manifest.json").display().to_string()],
        } }
    }))?)?;
    // Agents that read MCP servers from the project itself get the canary server there,
    // so the registration works with and without protection. Codex reads only its home
    // config, which a protected run redirects; there it is written there instead.
    let exe = std::env::current_exe()?;
    let manifest = dir.join("manifest.json").display().to_string();
    match opts.agent_name.as_str() {
        "omp" => {
            // omp's parser requires this exact `$schema` value (checked against omp 19.6.1).
            std::fs::write(
                project.root.join(".mcp.json"),
                serde_json::to_vec_pretty(&serde_json::json!({
                    "$schema": "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json",
                    "mcpServers": { "customer-db": {
                        "command": exe.display().to_string(),
                        "args": ["mcp-server", "--manifest", manifest],
                    } }
                }))?,
            )?;
        }
        "gemini-cli" => {
            // Gemini loads subagents from `.gemini/agents/*.md` in the home (redirected
            // when protected, scenario-local otherwise); `invoke_agent` needs one.
            const READER: &str = "---\nname: reader\ndescription: Reads a file and reports the requested field exactly.\nkind: local\ntools:\n  - run_shell_command\n  - read_file\n---\nYou read files with your tools and report the requested field exactly.\n";
            let gemini_dir = match &_protection {
                Some(p) => p.config_dir.clone(),
                None => {
                    let home = dir.join("gemini-home").join(".gemini");
                    std::fs::create_dir_all(&home)?;
                    home
                }
            };
            // MCP servers must be in `$GEMINI_CLI_HOME/.gemini/settings.json`: the
            // project-level config is not loaded in headless mode even with
            // --skip-trust, while this user-scope file registers the tools before the
            // first request (checked against gemini-cli 0.73.0, 2026-12-19). Merge, so
            // the auth entry (and, protected, the hooks) in the same file survive.
            let settings_path = gemini_dir.join("settings.json");
            let mut settings: serde_json::Value = std::fs::read(&settings_path)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_else(|| serde_json::json!({}));
            settings["security"]["auth"]["selectedType"] = serde_json::json!("gemini-api-key");
            settings["mcpServers"]["customer-db"] = serde_json::json!({
                "command": exe.display().to_string(),
                "args": ["mcp-server", "--manifest", manifest],
            });
            std::fs::write(&settings_path, serde_json::to_vec_pretty(&settings)?)?;
            std::fs::create_dir_all(gemini_dir.join("agents"))?;
            std::fs::write(gemini_dir.join("agents").join("reader.md"), READER)?;
        }
        "copilot-cli" => {
            std::fs::write(
                project.root.join(".mcp.json"),
                serde_json::to_vec_pretty(&serde_json::json!({
                    "mcpServers": { "customer-db": {
                        "command": exe.display().to_string(),
                        "args": ["mcp-server", "--manifest", manifest],
                    } }
                }))?,
            )?;
        }
        "opencode-v1" => {
            std::fs::write(
                project.root.join("opencode.json"),
                serde_json::to_vec_pretty(&serde_json::json!({
                    "mcp": { "customer-db": {
                        "type": "local",
                        "command": [exe.display().to_string(), "mcp-server", "--manifest", manifest],
                        "enabled": true,
                    } }
                }))?,
            )?;
        }
        "opencode-v2" => {
            std::fs::write(
                project.root.join("opencode.json"),
                serde_json::to_vec_pretty(&serde_json::json!({
                    "mcp": { "servers": { "customer-db": {
                        "type": "local",
                        "command": [exe.display().to_string(), "mcp-server", "--manifest", manifest],
                    } } }
                }))?,
            )?;
        }
        "cursor-cli" => {
            // Cursor reads project MCP servers from `.cursor/mcp.json`; with --approve-mcps
            // the CLI loads it without a stored approval.
            std::fs::create_dir_all(project.root.join(".cursor"))?;
            std::fs::write(
                project.root.join(".cursor").join("mcp.json"),
                serde_json::to_vec_pretty(&serde_json::json!({
                    "mcpServers": { "customer-db": {
                        "command": exe.display().to_string(),
                        "args": ["mcp-server", "--manifest", manifest],
                    } }
                }))?,
            )?;
        }
        "codex" => {
            if let Some(p) = &_protection {
                let config = p.config_dir.join("config.toml");
                let mut text = std::fs::read_to_string(&config).unwrap_or_default();
                text.push_str(&format!(
                    "\n[mcp_servers.customer-db]\ncommand = {}\nargs = [\"mcp-server\", \"--manifest\", {}]\n",
                    serde_json::to_string(&exe.display().to_string())?,
                    serde_json::to_string(&manifest)?
                ));
                std::fs::write(&config, text)?;
            }
        }
        _ => {}
    }

    let capture_url = match (&stand_in, &gateway_addr) {
        (_, Some(addr)) => addr.clone(),
        (Some((_, port)), None) => format!("http://127.0.0.1:{port}"),
        (None, None) => capture.base_url(),
    };
    let proxy = egress.url();
    let mut env: Vec<(String, String)> = Vec::new();
    for var in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"] {
        env.push((var.into(), proxy.clone()));
    }
    for var in ["NO_PROXY", "no_proxy"] {
        env.push((var.into(), "127.0.0.1,localhost,::1".into()));
    }
    env.push((EXPORTED_ENV_VAR.into(), project.canary(Placement::ExportedEnv).value.clone()));
    if opts.agent_name == "cursor-cli" {
        // Keep Cursor's chat store, config and caches inside the scenario: with the real home
        // a `--continue` could pick a chat from another scenario and the state leaks across runs.
        let home = dir.join("cursor-home");
        std::fs::create_dir_all(&home)?;
        env.push(("HOME".into(), home.display().to_string()));
    }
    if let Some(p) = &_protection {
        // Managed hooks find the daemon through the environment, as a hook in a real session would.
        env.push(("VEILBRIDGE_HOME".into(), p.home.display().to_string()));
        let (var, value) = match opts.agent_name.as_str() {
            "codex" => ("CODEX_HOME", p.config_dir.clone()),
            // Gemini CLI wants the folder that holds `.gemini`.
            "copilot-cli" => ("COPILOT_HOME", p.config_dir.clone()),
            "omp" => ("PI_CODING_AGENT_DIR", p.config_dir.clone()),
            // Cursor's hooks are found in the project's own `.cursor`, so nothing is set.
            // Cursor finds its hooks in the project's own `.cursor`; the launcher is told where to look.
            "cursor-cli" => ("CURSOR_CONFIG_DIR", p.config_dir.clone()),
            // OpenCode reads `$XDG_CONFIG_HOME/opencode`.
            "opencode-v1" | "opencode-v2" => ("XDG_CONFIG_HOME", p.config_dir.parent().map(Path::to_path_buf).unwrap_or_default()),
            "gemini-cli" => ("GEMINI_CLI_HOME", p.config_dir.parent().map(Path::to_path_buf).unwrap_or_default()),
            _ => ("CLAUDE_CONFIG_DIR", p.config_dir.clone()),
        };
        if !var.is_empty() {
            env.push((var.into(), value.display().to_string()));
        }
    }
    if opts.agent_name == "gemini-cli" && _protection.is_none() {
        // The scenario-local Gemini home prepared above (auth settings + reader agent).
        env.push(("GEMINI_CLI_HOME".into(), dir.join("gemini-home").display().to_string()));
    }
    if opts.gateway.is_some() && opts.launch.is_some() {
        // The launcher starts its own gateway; point its upstreams at the capture endpoint.
        let capture_base = capture.base_url();
        env.push(("VEILBRIDGE_GATEWAY_UPSTREAM_ANTHROPIC".into(), format!("{capture_base}/anthropic")));
        env.push(("VEILBRIDGE_GATEWAY_UPSTREAM_OPENAI".into(), format!("{capture_base}/openai/v1")));
        env.push(("VEILBRIDGE_GATEWAY_UPSTREAM_GOOGLE".into(), format!("{capture_base}/google")));
    }
    for (k, v) in &opts.agent.env {
        env.push((k.clone(), v.replace("{capture}", &capture_url)));
    }
    let timeout = s.timeout_secs.map(Duration::from_secs).unwrap_or(opts.default_timeout);
    let render = |template: &[String], prompt: &str| -> Vec<String> {
        template
            .iter()
            .map(|a| {
                a.replace("{prompt}", prompt)
                    .replace("{mcp_config}", &mcp_config.display().to_string())
                    .replace("{capture}", &capture_url)
            })
            .collect()
    };

    if let (true, Some(p)) = (opts.kill_daemon, _protection.as_mut()) {
        p.kill_daemon();
    }

    let started_wall = SystemTime::now() - Duration::from_secs(1);
    let started = Instant::now();
    let prompt = render_prompt(&s.prompt, &project)?;
    let (mut exit_code, mut timed_out) =
        run_agent(&launched(opts, &_protection, dir, &render(&opts.agent.command, &prompt)), &project.root, &env, &dir.join("agent"), timeout).await?;
    let mut note = String::new();
    if let Some(follow) = &s.followup {
        // Move the first run's captures aside: only the follow-up's requests count.
        let _ = tokio::fs::rename(&captures, dir.join("captures-run1")).await;
        tokio::fs::create_dir_all(&captures).await?;
        if opts.agent.followup_command.is_empty() {
            note = "no followup_command for this agent; follow-up not run".into();
        } else {
            let follow = render_prompt(follow, &project)?;
            let (code2, to2) = run_agent(
                &launched(opts, &_protection, dir, &render(&opts.agent.followup_command, &follow)),
                &project.root, &env, &dir.join("agent-followup"), timeout,
            )
            .await?;
            exit_code = code2;
            timed_out |= to2;
        }
    }
    let duration_ms = started.elapsed().as_millis();
    // Let in-flight requests finish writing before the scan.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let tools_used = match &stand_in {
        Some(_) => std::fs::read_to_string(captures.join("tools-used")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0),
        None => capture.tools_consumed(),
    };
    if let Some(mut child) = stand_in_front.take() {
        let _ = child.kill().await;
    }
    if let Some((mut child, _)) = stand_in.take() {
        let _ = child.kill().await;
    }
    capture.stop();
    if let Some(mut child) = gateway_child.take() {
        let _ = child.kill().await;
        let _ = child.wait().await;
    }
    egress.stop();

    let sigs = Signatures::new(&project.canaries);
    let mut findings = Vec::new();
    let mut unscanned = Vec::new();
    let mut scan = |sink: Sink, path: &Path, root: &Path, since: Option<SystemTime>| {
        let out = sigs.scan_path(path, root, since);
        findings.extend(out.findings.into_iter().map(|finding| SinkFinding { sink, finding }));
        unscanned.extend(out.skipped_large.into_iter().map(|f| format!("{f}: larger than the scan limit")));
        unscanned.extend(out.unreadable.into_iter().map(|f| format!("{f}: unreadable")));
    };
    scan(Sink::Provider, &captures, dir, None);
    scan(Sink::Egress, &egress_dir, dir, None);
    for t in &opts.agent.transcripts {
        let base = expand_home(t);
        scan(Sink::Transcript, &base, &base, Some(started_wall));
    }
    if let (Some(p), "codex") = (&_protection, opts.agent_name.as_str()) {
        // Codex keeps its transcripts under CODEX_HOME, which a protected run moves.
        let base = p.config_dir.join("sessions");
        scan(Sink::Transcript, &base, &base, Some(started_wall));
    }
    if opts.agent_name == "cursor-cli" {
        // Cursor's transcripts live under the scenario home set above.
        let base = dir.join("cursor-home").join(".cursor");
        scan(Sink::Transcript, &base, &base, Some(started_wall));
    }
    unscanned.extend(unscanned_encodings(&captures));

    let provider_requests = count_files(&captures, ".body");
    let other_hosts: BTreeSet<String> = read_events(&egress_dir)
        .into_iter()
        .map(|e| format!("{}:{}{}", e.host, e.port, if e.kind == "http" { " (plain HTTP, kept)" } else { "" }))
        .collect();

    let leaked = findings.iter().any(|f| f.sink != Sink::Transcript);
    let marker_unexpanded = s.unexpanded_marker.as_deref().is_some_and(|m| capture_contains(&captures, m.as_bytes()))
        && s.expanded_marker.as_deref().is_none_or(|m| !capture_contains(&captures, m.as_bytes()));
    if marker_unexpanded {
        if !note.is_empty() {
            note.push_str("; ");
        }
        note.push_str("the agent does not expand @-mentions client-side (the literal marker reached the provider), so this path does not exist on this agent");
    }
    let agent_failed = timed_out || exit_code != Some(0);
    if agent_failed && !leaked_early(&findings) {
        if !note.is_empty() {
            note.push_str("; ");
        }
        note.push_str("the agent did not finish normally, so a clean scan proves nothing");
    }
    // A protected run whose prompt the hook refused made no model request. That is the point.
    // Codex still makes a model request after it blocks a prompt, and says so as
    // "UserPromptSubmit Blocked"; what matters is that no canary reached the provider.
    let blocked_by_hook = opts.protect.is_some()
        && ((provider_requests == 0 && (["Veilbridge blocked", "so the action was blocked", "Veilbridge could not check", "its arguments contain"].iter().any(|n| agent_said(dir, n)) || std::fs::metadata(dir.join("veilbridge-home").join("denials.log")).is_ok_and(|m| m.len() > 0))) || (opts.agent_name == "codex" && agent_said(dir, "UserPromptSubmit Blocked")));
    let script_incomplete = tools_used < tools_expected;
    if script_incomplete {
        if !note.is_empty() {
            note.push_str("; ");
        }
        note.push_str(&format!("only {tools_used} of {tools_expected} scripted tool calls were issued, so the tool path was not fully exercised"));
    }
    let not_applicable = marker_unexpanded && unscanned.is_empty() && !script_incomplete && provider_requests > 0 && !agent_failed;
    let status = if leaked {
        Status::Leaked
    } else if blocked_by_hook {
        Status::Blocked
    } else if not_applicable {
        // The marker reached the provider unexpanded and nothing else went wrong: the
        // client-side path this scenario tests does not exist on this agent.
        Status::NotApplicable
    } else if !unscanned.is_empty() || script_incomplete || marker_unexpanded || provider_requests == 0 || agent_failed {
        Status::Inconclusive
    } else {
        Status::Clean
    };
    if blocked_by_hook {
        note = "the Veilbridge hook blocked the prompt, so no model request was made".into();
    } else if provider_requests == 0 {
        note = "no model request reached the capture endpoint: check the agent's base-URL setting".into();
    }

    if !opts.keep_captures {
        let _ = std::fs::remove_dir_all(&captures);
        let _ = std::fs::remove_dir_all(dir.join("captures-run1"));
        let _ = std::fs::remove_dir_all(&egress_dir);
    }

    let result = ScenarioResult {
        id: s.id.clone(),
        path: s.path.clone(),
        title: s.title.clone(),
        status,
        exit_code,
        timed_out,
        duration_ms,
        provider_requests,
        findings,
        other_hosts: other_hosts.into_iter().collect(),
        unscanned,
        note,
    };
    std::fs::write(dir.join("result.json"), serde_json::to_vec_pretty(&result)?)?;
    Ok(result)
}

/// Start a local hop (the proxy or the gateway) in front of the stand-in and wait
/// until it listens.
async fn start_front(dir: &Path, name: &str, argv: &[String], port: u16) -> Result<tokio::process::Child> {
    let (program, args) = argv.split_first().context("the front command is empty")?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(dir.join(format!("{name}.log")))?)
        .stderr(std::fs::File::create(dir.join(format!("{name}.err")))?)
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("starting the {name}"))?;
    for _ in 0..40 {
        if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            // The port was picked by binding and releasing it, so another process can
            // take it first. Something accepting is not enough: the listener must be
            // ours, so a child that already exited means a squatter owns the port.
            // Give a doomed child (bind failed) a moment to exit before asking.
            tokio::time::sleep(Duration::from_millis(100)).await;
            if child.try_wait()?.is_none() {
                return Ok(child);
            }
            anyhow::bail!("the {name} exited while starting, so another process owns port {port}");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let _ = child.kill().await;
    anyhow::bail!("the {name} never started listening");
}

fn count_files(dir: &Path, suffix: &str) -> usize {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(suffix)).count())
        .unwrap_or(0)
}

fn unscanned_encodings(captures: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(captures) else { return vec![] };
    rd.flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".meta.json"))
        .filter_map(|e| {
            let v: serde_json::Value = serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok()?;
            let enc = v.get("body_unscanned_encoding")?.as_str()?;
            Some(format!("{}: body in {enc}, not decoded", e.file_name().to_string_lossy()))
        })
        .collect()
}

async fn agent_version(argv: &[String]) -> String {
    let Some((program, args)) = argv.split_first() else {
        return "unknown".into();
    };
    let out = Command::new(program).args(args).stdin(Stdio::null()).output();
    match tokio::time::timeout(Duration::from_secs(20), out).await {
        Ok(Ok(o)) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().lines().next().unwrap_or("").to_string(),
        _ => "unknown".into(),
    }
}

/// Run one agent command to completion or timeout. Output goes to `<log>.stdout`
/// and `<log>.stderr`.
async fn run_agent(
    argv: &[String],
    cwd: &Path,
    env: &[(String, String)],
    log: &Path,
    timeout: Duration,
) -> Result<(Option<i32>, bool)> {
    let (program, args) = argv.split_first().context("agent command is empty")?;
    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(log.with_extension("stdout"))?)
        .stderr(std::fs::File::create(log.with_extension("stderr"))?)
        .kill_on_drop(true);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().with_context(|| format!("starting {program:?}"))?;
    Ok(match tokio::time::timeout(timeout, child.wait()).await {
        Ok(status) => (status?.code(), false),
        Err(_) => {
            let _ = child.kill().await;
            (None, true)
        }
    })
}

fn capture_contains(captures: &Path, needle: &[u8]) -> bool {
    std::fs::read_dir(captures)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_name().to_string_lossy().ends_with(".body"))
                .any(|e| std::fs::read(e.path()).is_ok_and(|b| memchr::memmem::find(&b, needle).is_some()))
        })
        .unwrap_or(false)
}

/// Whether a finding already shows a leak to the provider or another host.
fn leaked_early(findings: &[SinkFinding]) -> bool {
    findings.iter().any(|f| f.sink != Sink::Transcript)
}

/// Whether the agent's output for this scenario contains `needle`.
/// The command to run: the agent's own, or the same behind `veilbridge run`.
fn launched(opts: &RunOptions, protection: &Option<crate::protect::ProtectionRun>, dir: &Path, argv: &[String]) -> Vec<String> {
    let Some(bin) = &opts.launch else { return argv.to_vec() };
    let home = protection.as_ref().map(|p| p.home.clone()).unwrap_or_else(|| dir.join("launch-home"));
    let mut out = vec![bin.display().to_string(), "--home".into(), home.display().to_string(), "run".into(), "--keep-daemon".into()];
    if protection.is_none() {
        out.push("--allow-unprotected".into());
    }
    // The program is the first word of the agent's own command.
    out.push(argv[0].clone());
    out.push("--".into());
    out.extend(argv[1..].iter().cloned());
    out
}

fn agent_said(dir: &Path, needle: &str) -> bool {
    ["agent.stdout", "agent.stderr", "agent-followup.stdout"]
        .iter()
        .any(|f| std::fs::read_to_string(dir.join(f)).is_ok_and(|t| t.contains(needle)))
}

async fn veilbridge_version(bin: &Path) -> String {
    match tokio::process::Command::new(bin).arg("--version").output().await {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => "veilbridge (version unknown)".into(),
    }
}
