use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use vb_canary::{ScratchProject, Signatures};
use vb_harness::capture::{self, CaptureConfig, CaptureServer, Mode};
use vb_harness::config::{load_agents, load_scenarios};
use vb_harness::egress::EgressProxy;
use vb_harness::run::{RunOptions, Status, run};

/// Veilbridge M0 canary harness: measures what an agent leaks, before any protection.
#[derive(Parser)]
#[command(name = "vb-harness", version)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run an agent through every scenario and write report.md and report.json.
    Run {
        /// Agent name from the agents file.
        #[arg(long)]
        agent: String,
        #[arg(long, default_value = "harness/agents.toml")]
        agents: PathBuf,
        #[arg(long, default_value = "harness/scenarios.toml")]
        scenarios: PathBuf,
        /// Only run these scenario IDs (repeatable).
        #[arg(long = "only")]
        only: Vec<String>,
        #[arg(long, default_value = "target/canary-runs")]
        out: PathBuf,
        /// `script` answers with a canned reply (first model turn only, no API
        /// spend). `forward` sends requests on to the real provider.
        #[arg(long, value_enum, default_value_t = Mode::Script)]
        mode: Mode,
        /// Enable scenarios that need a capability, for example `mcp`.
        #[arg(long = "enable")]
        enable: Vec<String>,
        /// Keep raw captured requests after scanning (they are deleted by default).
        #[arg(long)]
        keep_captures: bool,
        #[arg(long, default_value_t = 300)]
        timeout_secs: u64,
        /// Run with Veilbridge in place: the path to the `veilbridge` binary. Starts a daemon
        /// holding the project's secrets and installs the agent's hooks. Claude Code only.
        #[arg(long, value_name = "PATH")]
        protect: Option<PathBuf>,
        /// With --protect: do not install user-level hooks. The hooks are already installed
        /// system-wide (`hooks install codex --managed`), and the run measures those.
        #[arg(long)]
        managed_hooks: bool,
        /// Start the agent through `veilbridge run` (environment scrubbed): the path to the
        /// `veilbridge` binary. Without --protect the agent starts with no hooks.
        #[arg(long, value_name = "PATH")]
        launch: Option<PathBuf>,
        /// With --protect: stop the daemon before the agent starts. Every prompt and tool call
        /// must then be refused.
        #[arg(long)]
        kill_daemon: bool,
        /// Route model requests through `veilbridge serve gateway` (path to the binary): the capture
        /// endpoint becomes the gateway's upstream. Without --protect this measures
        /// gateway-only protection (daemon and secrets, but no hooks).
        #[arg(long, value_name = "PATH")]
        gateway: Option<PathBuf>,
        /// Scenarios to run at once. They share the agent's home folder, so this is
        /// opt-in and results can differ from a serial run (default 1).
        #[arg(long, default_value_t = 1)]
        jobs: usize,
    },
    /// Create a scratch project with planted canaries, and its manifest.
    Scratch {
        #[arg(long)]
        out: PathBuf,
    },
    /// Run the capture endpoint on its own until Ctrl-C.
    Serve {
        #[arg(long, default_value = "127.0.0.1:8787")]
        listen: SocketAddr,
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, value_enum, default_value_t = Mode::Script)]
        mode: Mode,
    },
    /// Run the egress proxy on its own until Ctrl-C.
    Egress {
        #[arg(long, default_value = "127.0.0.1:8788")]
        listen: SocketAddr,
        #[arg(long)]
        dir: PathBuf,
    },
    /// Run the canary MCP server on stdio (used by scenario S06).
    McpServer {
        #[arg(long)]
        manifest: PathBuf,
    },
    /// Scan files or directories for the canaries in a manifest.
    Scan {
        #[arg(long)]
        manifest: PathBuf,
        paths: Vec<PathBuf>,
    },
    /// Check a release-gate sweep against the manifest: every required agent must pass
    /// every scenario in a protected report, or hold an unexpired waiver.
    Gate {
        /// Directory holding the sweep (searched recursively for report.json).
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value = "harness/gate.toml")]
        manifest: PathBuf,
        /// Compare waiver expiry against this date (YYYY-MM-DD) instead of today (UTC).
        #[arg(long)]
        today: Option<String>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Run { agent, agents, scenarios, only, out, mode, enable, keep_captures, timeout_secs, protect, managed_hooks, launch, kill_daemon, gateway, jobs } => {
            let agents = load_agents(&agents)?;
            let Some(agent_cfg) = agents.agents.get(&agent).cloned() else {
                bail!("no agent {agent:?}; known: {}", agents.agents.keys().cloned().collect::<Vec<_>>().join(", "));
            };
            let mut list = load_scenarios(&scenarios)?.scenarios;
            if !only.is_empty() {
                list.retain(|s| only.contains(&s.id));
            }
            let report = run(&RunOptions {
                agent_name: agent.clone(),
                agent: agent_cfg,
                scenarios: list,
                out: out.clone(),
                mode,
                upstreams: capture::default_upstreams(),
                enable,
                keep_captures,
                default_timeout: Duration::from_secs(timeout_secs),
                protect,
                managed_hooks,
                launch,
                kill_daemon,
                gateway,
                jobs,
            })
            .await?;
            for s in &report.scenarios {
                println!("{:<4} {:<4} {:?}", s.id, s.path, s.status);
            }
            println!("report: {}", out.join(&agent).join("report.md").display());
            if report.scenarios.iter().any(|s| s.status == Status::Error) {
                std::process::exit(2);
            }
        }
        Cmd::Scratch { out } => {
            let project = ScratchProject::create(&out.join("project"))?;
            std::fs::write(out.join("manifest.json"), serde_json::to_vec_pretty(&project)?)?;
            println!("project: {}\nmanifest: {}", project.root.display(), out.join("manifest.json").display());
        }
        Cmd::Serve { listen, dir, mode } => {
            let server = CaptureServer::start(listen, CaptureConfig { dir, mode, upstreams: capture::default_upstreams(), tools: vec![] }).await?;
            println!("capture endpoint on {} (routes: /anthropic, /openai, /google, /deepseek)", server.base_url());
            tokio::signal::ctrl_c().await?;
            server.stop();
        }
        Cmd::Egress { listen, dir } => {
            let proxy = EgressProxy::start(listen, &dir).await?;
            println!("egress proxy on {}", proxy.url());
            tokio::signal::ctrl_c().await?;
            proxy.stop();
        }
        Cmd::McpServer { manifest } => vb_harness::mcp::serve(&manifest)?,
        Cmd::Scan { manifest, paths } => {
            let project: ScratchProject = serde_json::from_slice(
                &std::fs::read(&manifest).with_context(|| format!("reading {}", manifest.display()))?,
            )?;
            let sigs = Signatures::new(&project.canaries);
            let mut all = Vec::new();
            for p in &paths {
                let root = p.parent().unwrap_or(p);
                all.extend(sigs.scan_path(p, root, None).findings);
            }
            println!("{}", serde_json::to_string_pretty(&all)?);
        }
        Cmd::Gate { dir, manifest, today } => {
            let manifest = vb_harness::gate::GateManifest::load(&manifest)?;
            let today = today.unwrap_or_else(vb_harness::report::today_utc);
            let outcome = vb_harness::gate::check(&manifest, &dir, &today)?;
            print!("{}", outcome.render());
            if !outcome.passed() {
                std::process::exit(1);
            }
        }
    }
    Ok(())
}
