//! `veilbridge run` and `veilbridge shell`: start an agent (or a shell) with the secrets
//! taken out of its environment, after checking that its hooks are in place, and keep
//! checking while it runs.
//!
//! What this does and does not seal. The agent's environment no longer holds the user's
//! secrets: each is replaced with a placeholder, or removed. The agent's own provider
//! credential stays and is forwarded unchanged by the gateway. The agent can still reach
//! the network directly, and nothing here stops that.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use vb_core::policy::{MANAGED_POLICY_DIR, Policy, Strict, load_enforced};
use vb_ipc::{Body, SanitizeData, ScanData, SecretAddData};

use crate::hook::Daemon;
use crate::integrity::{self, Where};

/// What a launcher decided about one environment variable. Never holds a value.
#[derive(Debug, Clone, PartialEq)]
pub struct Scrubbed {
    pub name: String,
    pub why: &'static str,
    /// The placeholder the agent sees instead, if there is one.
    pub placeholder: Option<String>,
}

/// An agent the launcher knows: the program to start, the hooks to check, and the
/// environment variables that agent needs to talk to its own provider.
pub struct Target {
    pub agent: Option<&'static str>,
    pub program: String,
    pub keep: &'static [&'static str],
    /// Hosts this agent may reach directly (the egress proxy allowlist).
    pub egress: &'static [&'static str],
}

pub fn target(name: &str) -> Target {
    match name {
        "claude" | "claude-code" => Target { agent: Some("claude-code"), program: "claude".into(), keep: &["ANTHROPIC_", "CLAUDE_"], egress: &["api.anthropic.com"] },
        "codex" => Target { agent: Some("codex"), program: "codex".into(), keep: &["OPENAI_", "CODEX_"], egress: &["api.openai.com", "ab.chatgpt.com", "github.com"] },
        "cursor" | "cursor-agent" => Target { agent: Some("cursor"), program: "cursor-agent".into(), keep: &["CURSOR_"], egress: &[] },
        "opencode" => Target { agent: Some("opencode"), program: "opencode".into(), keep: &["OPENCODE_", "ANTHROPIC_", "OPENAI_", "GOOGLE_", "GEMINI_"], egress: &["api.anthropic.com", "api.openai.com", "generativelanguage.googleapis.com", "opencode.ai", "models.opencode.ai", "registry.npmjs.org"] },
        "omp" => Target { agent: Some("omp"), program: "omp".into(), keep: &["PI_", "OMP_", "ANTHROPIC_", "OPENAI_", "GEMINI_", "GOOGLE_"], egress: &["api.anthropic.com", "api.openai.com", "generativelanguage.googleapis.com", "api.commandcode.ai", "api.kilo.ai", "api.venice.ai", "api.github.com", "catalog.stencil.so", "coding-intl.dashscope.aliyuncs.com", "hyper.charm.land", "registry.npmjs.org", "zenmux.ai"] },
        "copilot" | "copilot-cli" => Target { agent: Some("copilot-cli"), program: "copilot".into(), keep: &["COPILOT_", "GITHUB_", "GH_"], egress: &["api.github.com", "github.com"] },
        "gemini" | "gemini-cli" => Target { agent: Some("gemini-cli"), program: "gemini".into(), keep: &["GEMINI_", "GOOGLE_"], egress: &["generativelanguage.googleapis.com", "play.googleapis.com"] },
        other => Target { agent: None, program: other.into(), keep: &[], egress: &[] },
    }
}

/// Names that look like secrets but are not: sockets, key ids, and the like.
const NOT_SECRETS: [&str; 8] = ["SSH_AUTH_SOCK", "SSH_AGENT_PID", "GPG_AGENT_INFO", "DBUS_SESSION_BUS_ADDRESS", "TERM_SESSION_ID", "LESSKEY", "KEYTIMEOUT", "XAUTHORITY"];
const SECRET_WORDS: [&str; 7] = ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL", "AUTH"];

/// Does the variable's name say "secret", and its value look like one?
pub fn secret_by_name(name: &str, value: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    if NOT_SECRETS.contains(&upper.as_str()) || upper.ends_with("KEY_ID") || upper.ends_with("_PUBLIC_KEY") || upper.starts_with("VEILBRIDGE_") {
        return false;
    }
    if !SECRET_WORDS.iter().any(|w| upper.contains(w)) {
        return false;
    }
    // A short word, a flag, a number or a path is configuration, not a credential.
    value.len() >= 8 && !value.starts_with('/') && !value.starts_with('~') && !matches!(value.to_ascii_lowercase().as_str(), "true" | "false") && !value.chars().all(|c| c.is_ascii_digit())
}

/// Is `name` one the agent needs, because of `keep` (prefixes) or the user's own list?
fn kept(name: &str, keep: &[&str], extra: &[String]) -> bool {
    keep.iter().any(|p| name.starts_with(p)) || extra.iter().any(|e| e == name || e.strip_suffix('*').is_some_and(|p| name.starts_with(p)))
}

pub struct Plan {
    /// Variables to set (name, value) in place of the originals, and those to remove.
    pub set: Vec<(String, String)>,
    pub remove: Vec<String>,
    pub report: Vec<Scrubbed>,
}

/// Decide what to do with every variable in `env`. Secrets are registered with the daemon
/// and replaced by their placeholder; with `remove_only` they are just dropped.
pub fn plan_env(env: &[(String, String)], keep: &[&str], extra_keep: &[String], remove_only: bool, project: &str, session: &str, daemon: &mut dyn Daemon) -> Result<Plan> {
    let mut plan = Plan { set: Vec::new(), remove: Vec::new(), report: Vec::new() };
    for (name, value) in env {
        if name.starts_with("VEILBRIDGE_") || kept(name, keep, extra_keep) {
            continue;
        }
        let why = if secret_by_name(name, value) {
            Some("its name and value look like a credential")
        } else if value.len() >= 12 {
            let found = daemon
                .call(Body::Scan { project: project.into(), text: value.clone() })
                .map_err(|e| anyhow::anyhow!("cannot check {name} for secrets: {e}"))?
                .into_data::<ScanData>()
                .map_err(|(c, m)| anyhow::anyhow!("the daemon refused to check {name}: {c} {m}"))?;
            found.detections.iter().any(|d| d.kind != "high_entropy").then_some("its value is a known or recognizable secret")
        } else {
            None
        };
        let Some(why) = why else { continue };
        if remove_only {
            plan.remove.push(name.clone());
            plan.report.push(Scrubbed { name: name.clone(), why, placeholder: None });
            continue;
        }
        // Make the daemon know the value, then ask for its placeholder. Any hiccup removes
        // the variable instead: a secret is never passed through because a step failed.
        let placeholder = daemon
            .call(Body::SecretAdd { name: name.clone(), value: value.clone(), class: "use_only".into() })
            .ok()
            .and_then(|o| o.into_data::<SecretAddData>().ok())
            .filter(|a| a.indexed)
            .and_then(|_| daemon.call(Body::Sanitize { project: project.into(), session: session.into(), text: value.clone() }).ok())
            .and_then(|o| o.into_data::<SanitizeData>().ok())
            .map(|d| d.text)
            .filter(|t| t != value && !t.contains(value.as_str()));
        match placeholder {
            Some(p) => {
                plan.set.push((name.clone(), p.clone()));
                plan.report.push(Scrubbed { name: name.clone(), why, placeholder: Some(p) });
            }
            None => {
                plan.remove.push(name.clone());
                plan.report.push(Scrubbed { name: name.clone(), why, placeholder: None });
            }
        }
    }
    Ok(plan)
}

/// A random session id.
pub fn session_id() -> String {
    use std::io::Read;
    let mut b = [0u8; 8];
    let ok = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_ok();
    if !ok {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        b = (t as u64 ^ u64::from(std::process::id())).to_le_bytes();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Start the daemon in the background if it is not answering. Returns its pid when we started it.
pub fn ensure_daemon(home: &Path, socket: &Path) -> Result<Option<u32>> {
    if vb_ipc::Client::connect(socket).is_ok() {
        return Ok(None);
    }
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let child = Command::new(exe).arg("--home").arg(home).args(["serve", "daemon"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn().context("cannot start the daemon")?;
    for _ in 0..100 {
        if vb_ipc::Client::connect(socket).is_ok() {
            return Ok(Some(child.id()));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    bail!("the daemon did not start; run `veilbridge serve daemon` to see why")
}

pub struct RunOptions {
    pub target: String,
    pub args: Vec<String>,
    pub home: PathBuf,
    pub where_: Where,
    pub keep: Vec<String>,
    pub remove_only: bool,
    pub allow_unprotected: bool,
    pub require_managed: bool,
    pub dry_run: bool,
    pub keep_daemon: bool,
    pub gateway: bool,
    pub egress_allow: Vec<String>,
    pub dashboard: bool,
    pub landlock: bool,
    pub net_seal: bool,
    pub net_allow: Vec<u16>,
    pub require_seal: bool,
    pub check_every: Duration,
}

/// How the launch applies `strict` from the enforced policy (user + managed layers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LaunchSeal {
    require_managed: bool,
    require_seal: bool,
    allow_unprotected: bool,
    landlock: bool,
    warn_unsealed: bool,
}

/// Merge `strict` with the user's flags. `off` changes nothing; `preferred` only adds
/// warnings when sealing is incomplete; `required` demands managed hooks and sealing
/// and refuses the flags that would opt out.
fn apply_strict(strict: Strict, opts: &RunOptions) -> Result<LaunchSeal, String> {
    match strict {
        Strict::Off => Ok(LaunchSeal {
            require_managed: opts.require_managed,
            require_seal: opts.require_seal,
            allow_unprotected: opts.allow_unprotected,
            landlock: opts.landlock,
            warn_unsealed: false,
        }),
        Strict::Preferred => Ok(LaunchSeal {
            require_managed: opts.require_managed,
            require_seal: opts.require_seal,
            allow_unprotected: opts.allow_unprotected,
            landlock: opts.landlock,
            warn_unsealed: true,
        }),
        Strict::Required => {
            if opts.allow_unprotected {
                return Err("strict = required forbids --allow-unprotected".into());
            }
            if !opts.landlock {
                return Err("strict = required forbids --no-landlock".into());
            }
            if !opts.net_seal {
                return Err("strict = required forbids --no-net-seal".into());
            }
            Ok(LaunchSeal {
                require_managed: true,
                require_seal: true,
                allow_unprotected: false,
                landlock: true,
                warn_unsealed: true,
            })
        }
    }
}

/// Socket files and host-side forwards for a sealed run, cleaned up on drop.
struct RunSockets {
    paths: Vec<PathBuf>,
    forwards: Vec<std::process::Child>,
}

impl Drop for RunSockets {
    fn drop(&mut self) {
        for c in &mut self.forwards {
            let _ = c.kill();
            let _ = c.wait();
        }
        for p in &self.paths {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// What we will run: the program, its arguments, and the environment changes.
fn banner(session: &str, layer: Option<integrity::Layer>, plan: &Plan, gateway_port: Option<u16>, egress_port: Option<u16>) -> String {
    let hooks = match layer {
        Some(integrity::Layer::Managed) => "managed hooks",
        Some(integrity::Layer::User) => "user-level hooks (the agent can edit these)",
        None => "no hooks",
    };
    let names: Vec<&str> = plan.report.iter().map(|s| s.name.as_str()).collect();
    let gateway = gateway_port.map(|p| format!(", gateway http://127.0.0.1:{p}")).unwrap_or_default();
    let egress = egress_port.map(|p| format!(", egress http://127.0.0.1:{p}")).unwrap_or_default();
    format!("veilbridge: session {session}, {hooks}, {} environment variable{} scrubbed{}{}{}", names.len(), if names.len() == 1 { "" } else { "s" }, if names.is_empty() { String::new() } else { format!(" ({})", names.join(", ")) }, gateway, egress)
}

/// Start the gateway sibling process; its first stdout line names the chosen port.
/// `anthropic_upstream` overrides the Anthropic upstream for this run (a Copilot
/// bring-your-own-key provider, whose traffic the gateway fronts).
fn start_gateway(home: &Path, anthropic_upstream: Option<&str>, unix_socket: Option<&Path>) -> Result<(std::process::Child, u16)> {
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let mut cmd = Command::new(exe);
    cmd.arg("--home").arg(home).args(["serve", "gateway", "--port", "0"]);
    if let Some(path) = unix_socket {
        cmd.arg("--unix-socket").arg(path);
    }
    if let Some(url) = anthropic_upstream {
        cmd.arg("--upstream-anthropic").arg(url);
    }
    // Upstream overrides (regional endpoints; the harness uses them to stand
    // the capture endpoint in for the real providers during measurement).
    for (env_var, flag) in [
        ("VEILBRIDGE_GATEWAY_UPSTREAM_ANTHROPIC", "--upstream-anthropic"),
        ("VEILBRIDGE_GATEWAY_UPSTREAM_OPENAI", "--upstream-openai"),
        ("VEILBRIDGE_GATEWAY_UPSTREAM_GOOGLE", "--upstream-google"),
    ] {
        if env_var == "VEILBRIDGE_GATEWAY_UPSTREAM_ANTHROPIC" && anthropic_upstream.is_some() {
            continue;
        }
        if let Ok(url) = std::env::var(env_var)
            && !url.is_empty()
        {
            cmd.arg(flag).arg(url);
        }
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot start the gateway")?;
    let mut reader = BufReader::new(child.stdout.take().expect("stdout was piped"));
    let mut line = String::new();
    reader.read_line(&mut line).context("the gateway did not start")?;
    let port: u16 = line.rsplit(':').next().and_then(|p| p.trim().parse().ok()).context("the gateway did not report a port")?;
    Ok((child, port))
}

fn start_egress(home: &Path, allow: &[String], unix_socket: Option<&Path>) -> Result<(std::process::Child, u16)> {
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let mut cmd = Command::new(exe);
    cmd.arg("--home").arg(home).args(["serve", "egress", "--port", "0"]);
    if let Some(path) = unix_socket {
        cmd.arg("--unix-socket").arg(path);
    }
    for a in allow {
        cmd.arg("--allow").arg(a);
    }
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().context("cannot start the egress proxy")?;
    let mut reader = BufReader::new(child.stdout.take().expect("stdout was piped"));
    let mut line = String::new();
    reader.read_line(&mut line).context("the egress proxy did not start")?;
    let port: u16 = line.rsplit(':').next().and_then(|p| p.trim().parse().ok()).context("the egress proxy did not report a port")?;
    Ok((child, port))
}

fn stop_gateway(child: &mut Option<std::process::Child>) {
    if let Some(mut c) = child.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}

/// Start the dashboard sibling process; it prints its port and then the URL with the token.
fn start_dashboard(home: &Path) -> Result<(std::process::Child, String)> {
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let mut cmd = Command::new(exe);
    cmd.arg("--home").arg(home).args(["serve", "dashboard", "--port", "0", "--no-open"]);
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().context("cannot start the dashboard")?;
    let mut reader = BufReader::new(child.stdout.take().expect("stdout was piped"));
    let mut line = String::new();
    reader.read_line(&mut line).context("the dashboard did not start")?;
    let port: u16 = line.rsplit(':').next().and_then(|p| p.trim().parse().ok()).context("the dashboard did not report a port")?;
    let mut url = String::new();
    reader.read_line(&mut url).context("the dashboard did not report its URL")?;
    let url = url.trim().to_string();
    if !url.starts_with(&format!("http://127.0.0.1:{port}/#token=")) {
        bail!("the dashboard did not report a usable URL");
    }
    Ok((child, url))
}

pub fn run(opts: RunOptions, daemon: &mut dyn Daemon, socket: &Path) -> Result<ExitCode> {
    let t = target(&opts.target);
    // These flags strip the plugin or extension that carries Veilbridge's hooks, so the
    // agent would start unprotected: refuse rather than run with no checks.
    let strips_plugin = if t.agent == Some("opencode") { "--pure" } else if t.agent == Some("omp") { "--no-extensions" } else { "" };
    if !strips_plugin.is_empty() && opts.args.iter().any(|a| a == strips_plugin || a.starts_with(&format!("{strips_plugin}="))) {
        eprintln!("veilbridge: not starting {}: {strips_plugin} disables the plugin that carries Veilbridge's hooks. Drop it to run under Veilbridge.", opts.target);
        return Ok(ExitCode::from(2));
    }
    let project = opts.where_.project.display().to_string();
    let session = session_id();

    // The enforced policy (user + managed layers only) is read before anything starts:
    // a broken policy stops the run, and `strict` can require hooks and sealing. This is
    // checked even for agents that get no egress proxy (Cursor), so every launch fails closed.
    let policy = enforced_policy(&opts.home)?;
    let seal_opts = match apply_strict(policy.strict, &opts) {
        Ok(s) => s,
        Err(why) => {
            eprintln!("veilbridge: not starting {}: {why}.", opts.target);
            return Ok(ExitCode::from(2));
        }
    };
    // Copilot CLI in bring-your-own-key mode also has a base URL that the gateway can
    // front, like the other agents' provider settings.
    let copilot_byok: Option<String> = (t.agent == Some("copilot-cli")).then(|| std::env::var("COPILOT_PROVIDER_BASE_URL").ok().filter(|u| !u.trim().is_empty())).flatten();
    // The gateway only applies to agents with a base-URL setting that reaches a
    // standard-format provider; Cursor's private backend and unknown programs skip it.
    let gateway_wanted = opts.gateway && (matches!(t.agent, Some("claude-code" | "codex" | "gemini-cli" | "opencode" | "omp")) || copilot_byok.is_some());
    if policy.strict == Strict::Required && !gateway_wanted {
        eprintln!("veilbridge: not starting {}: strict = required needs a gateway-mediated run, and this target has none.", opts.target);
        return Ok(ExitCode::from(2));
    }
    // On Linux the sealed run gets its own network namespace; the gateway and egress
    // proxy are reached through private Unix sockets bridged onto loopback inside it.
    let netns_candidate = cfg!(target_os = "linux") && seal_opts.landlock && opts.net_seal && crate::landlock::abi().is_some();
    let mut run_sockets = RunSockets { paths: Vec::new(), forwards: Vec::new() };
    let run_dir = opts.home.join("run");
    let gw_sock: Option<PathBuf> = netns_candidate.then(|| run_dir.join(format!("gw-{}.sock", std::process::id())));
    let eg_sock: Option<PathBuf> = netns_candidate.then(|| run_dir.join(format!("eg-{}.sock", std::process::id())));
    if netns_candidate {
        std::fs::create_dir_all(&run_dir).with_context(|| format!("creating {}", run_dir.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&run_dir, std::fs::Permissions::from_mode(0o700));
        }
    }
    for p in gw_sock.iter().chain(eg_sock.iter()) {
        run_sockets.paths.push(p.clone());
    }

    // 1. The hooks must be in place, unless the user said to go on without them.
    let mut layer = None;
    if let Some(agent) = t.agent {
        let v = integrity::check(agent, &opts.where_);
        layer = v.layer;
        let managed_missing = seal_opts.require_managed && v.layer != Some(integrity::Layer::Managed);
        if !v.ok() || managed_missing {
            for p in &v.problems {
                eprintln!("veilbridge: {p}");
            }
            if managed_missing && v.problems.is_empty() {
                eprintln!("veilbridge: the hooks are not installed as managed hooks (sudo veilbridge hooks install {agent} --managed)");
            }
            if !seal_opts.allow_unprotected {
                eprintln!("veilbridge: not starting {}: its hooks are not in place. Fix that with `veilbridge hooks install {agent}` (or add --managed, as root), or pass --allow-unprotected.", opts.target);
                return Ok(ExitCode::from(2));
            }
            eprintln!("veilbridge: going on without protection, as asked");
            layer = None;
        }
        if seal_opts.warn_unsealed && layer != Some(integrity::Layer::Managed) {
            eprintln!(
                "veilbridge: strict = preferred: the hooks for {agent} are not managed (the agent can switch off user-level hooks); install them as root to lock them in."
            );
        }
    } else if !seal_opts.allow_unprotected && opts.target != "shell" {
        eprintln!("veilbridge: {} has no hooks Veilbridge knows, so only its environment is scrubbed", opts.target);
    }

    // 2. The daemon, then the environment.
    let started = ensure_daemon(&opts.home, socket)?;
    let env: Vec<(String, String)> = std::env::vars().collect();
    // A prompt given on the command line (`claude -p "..."`, `codex exec "..."`) goes straight
    // to the model's backend, before any hook could see it, so it is checked here.
    for arg in opts.args.iter().filter(|a| a.len() >= 12) {
        let found = daemon
            .call(Body::Scan { project: project.clone(), text: arg.clone() })
            .map_err(|e| anyhow::anyhow!("cannot check the arguments for secrets: {e}"))?
            .into_data::<ScanData>()
            .map_err(|(c, m)| anyhow::anyhow!("the daemon refused to check the arguments: {c} {m}"))?;
        let firm: Vec<_> = found.detections.iter().filter(|d| d.kind != "high_entropy").collect();
        if !firm.is_empty() {
            let mut names: Vec<String> = firm.iter().map(|d| if d.kind == "known" { d.detail.clone() } else { format!("a {}", d.detail.replace('_', "-")) }).collect();
            names.sort();
            names.dedup();
            eprintln!("veilbridge: not starting {}: its arguments contain {} ({}). Nothing was sent. Refer to the value by name instead.", opts.target, if firm.len() == 1 { "a secret".to_string() } else { format!("{} secrets", firm.len()) }, names.join(", "));
            stop_daemon(started, opts.keep_daemon, socket);
            return Ok(ExitCode::from(2));
        }
    }
    let plan = plan_env(&env, t.keep, &opts.keep, opts.remove_only, &project, &session, daemon)?;
    let egress_wanted = t.agent != Some("cursor");
    let mut gateway_child: Option<std::process::Child> = None;
    let gateway_port: Option<u16> = if gateway_wanted {
        match start_gateway(&opts.home, copilot_byok.as_deref(), gw_sock.as_deref()) {
            Ok((child, port)) => {
                gateway_child = Some(child);
                Some(port)
            }
            Err(e) => {
                stop_daemon(started, opts.keep_daemon, socket);
                return Err(e);
            }
        }
    } else {
        None
    };
    let mut egress_child: Option<std::process::Child> = None;
    let egress_port: Option<u16> = if egress_wanted {
        let byok_host = copilot_byok.as_deref().and_then(host_of);
        let allow = egress_allowlist(&t, &opts.egress_allow, gateway_port.is_some(), byok_host.as_deref(), &policy);
        match start_egress(&opts.home, &allow, eg_sock.as_deref()) {
            Ok((child, port)) => {
                egress_child = Some(child);
                Some(port)
            }
            Err(e) => {
                stop_gateway(&mut gateway_child);
                stop_daemon(started, opts.keep_daemon, socket);
                return Err(e);
            }
        }
    } else {
        None
    };
    // --net-allow ports: a host-side Unix forwarder plus a loopback relay inside the
    // namespace lets the sealed agent reach the named host service.
    let mut allow_relays: Vec<(u16, PathBuf)> = Vec::new();
    if netns_candidate {
        let exe = std::env::current_exe().context("cannot find this program's own path")?;
        let mut seen = BTreeSet::new();
        for port in &opts.net_allow {
            if !seen.insert(*port) || Some(*port) == gateway_port || Some(*port) == egress_port {
                continue;
            }
            let path = run_dir.join(format!("allow-{}-{}.sock", port, std::process::id()));
            run_sockets.paths.push(path.clone());
            match crate::relay::spawn_forward(&exe, &opts.home, &path, &format!("127.0.0.1:{port}")) {
                Ok(child) => {
                    run_sockets.forwards.push(child);
                    allow_relays.push((*port, path));
                }
                Err(e) => {
                    stop_gateway(&mut egress_child);
                    stop_gateway(&mut gateway_child);
                    stop_daemon(started, opts.keep_daemon, socket);
                    return Err(e).with_context(|| format!("starting the --net-allow {port} forwarder"));
                }
            }
        }
    }
    let mut dashboard_child: Option<std::process::Child> = None;
    let dashboard_url: Option<String> = if opts.dashboard {
        match start_dashboard(&opts.home) {
            Ok((child, url)) => {
                dashboard_child = Some(child);
                Some(url)
            }
            Err(e) => {
                stop_gateway(&mut egress_child);
                stop_gateway(&mut gateway_child);
                stop_daemon(started, opts.keep_daemon, socket);
                return Err(e);
            }
        }
    } else {
        None
    };
    eprintln!("{}", banner(&session, layer, &plan, gateway_port, egress_port));
    if let Some(url) = &dashboard_url {
        eprintln!("veilbridge: dashboard {url}");
        if !opts.dry_run {
            crate::dashboard::open_browser(url);
        }
    }
    if opts.dry_run {
        for s in &plan.report {
            eprintln!("  {} ({}){}", s.name, s.why, s.placeholder.as_ref().map(|p| format!(" -> {p}")).unwrap_or_else(|| " -> removed".into()));
        }
        stop_gateway(&mut dashboard_child);
        stop_gateway(&mut gateway_child);
        stop_gateway(&mut egress_child);
        stop_daemon(started, opts.keep_daemon, socket);
        return Ok(ExitCode::SUCCESS);
    }

    // 3. Start the agent, and watch the hooks while it runs.
    let mut agent_argv: Vec<String> = Vec::new();
    if let (Some(port), Some("codex")) = (gateway_port, t.agent) {
        agent_argv.push("-c".into());
        agent_argv.push(format!("openai_base_url=\"http://127.0.0.1:{port}/openai/v1\""));
    }
    agent_argv.extend(opts.args.iter().cloned());
    // File sealing (key and vault unreadable even if hooks are bypassed) is applied
    // by a single-threaded helper that then execs, not between fork and exec here.
    let seal = seal_opts.landlock && crate::landlock::abi().is_some();
    // Outbound TCP pinning applies whenever a port exists to allow: the gateway and
    // egress proxy ports (plus --net-allow). Cursor has neither and is left unhandled.
    let mut all_ports: Vec<u16> = Vec::new();
    if seal_opts.landlock {
        all_ports.extend(gateway_port);
        all_ports.extend(egress_port);
        all_ports.extend(opts.net_allow.iter().copied());
        all_ports.sort_unstable();
        all_ports.dedup();
    }
    let net_ports: Vec<u16> = if opts.net_seal { all_ports.clone() } else { Vec::new() };
    let net_unsupported = seal && !net_ports.is_empty() && !netns_candidate && !crate::landlock::net_supported();
    if seal_opts.require_seal && (!seal || net_unsupported) {
        let why = if !seal {
            "file sealing is unavailable here (Linux with Landlock is needed)"
        } else {
            "TCP egress pinning is unavailable here (Linux with Landlock ABI 4+ is needed)"
        };
        eprintln!("veilbridge: not starting {}: {why}, and --require-seal or strict = required was given.", opts.target);
        stop_gateway(&mut dashboard_child);
        stop_gateway(&mut gateway_child);
        stop_gateway(&mut egress_child);
        stop_daemon(started, opts.keep_daemon, socket);
        return Ok(ExitCode::from(2));
    }
    if !seal && seal_opts.warn_unsealed {
        eprintln!("veilbridge: strict = preferred: file sealing is unavailable here (Linux with Landlock is needed); running unsealed.");
    }
    if net_unsupported && !seal_opts.require_seal {
        eprintln!(
            "veilbridge: TCP egress pinning needs Linux Landlock ABI 4+ (this kernel has {}); sealing files only.",
            crate::landlock::abi().unwrap_or(0)
        );
    }
    let mut cmd = if seal {
        let exe = std::env::current_exe().context("cannot find this program's own path")?;
        let mut c = Command::new(exe);
        c.arg("--home").arg(&opts.home).arg("seal-exec");
        for port in &net_ports {
            c.arg("--net-port").arg(port.to_string());
        }
        if netns_candidate {
            let mut specs: Vec<String> = Vec::new();
            if let (Some(port), Some(path)) = (gateway_port, gw_sock.as_ref()) {
                specs.push(format!("{port}={}", path.display()));
            }
            if let (Some(port), Some(path)) = (egress_port, eg_sock.as_ref()) {
                specs.push(format!("{port}={}", path.display()));
            }
            for (port, path) in &allow_relays {
                specs.push(format!("{port}={}", path.display()));
            }
            for spec in &specs {
                c.arg("--netns-relay").arg(spec);
            }
        }
        c.arg("--").arg(&t.program).args(&agent_argv);
        if seal_opts.require_seal {
            // A seal that fails inside the helper must stop the launch, not warn.
            c.env("VEILBRIDGE_REQUIRE_SEAL", "1");
        }
        c
    } else {
        let mut c = Command::new(&t.program);
        c.args(&agent_argv);
        c
    };
    for n in &plan.remove {
        cmd.env_remove(n);
    }
    for (n, v) in &plan.set {
        cmd.env(n, v);
    }
    cmd.env("VEILBRIDGE_SESSION", &session).env("VEILBRIDGE_HOME", &opts.home);
    if let Some(port) = gateway_port {
        let base = format!("http://127.0.0.1:{port}");
        match t.agent {
            Some("claude-code") => {
                cmd.env("ANTHROPIC_BASE_URL", format!("{base}/anthropic"));
            }
            Some("gemini-cli") => {
                cmd.env("GOOGLE_GEMINI_BASE_URL", format!("{base}/google"));
            }
            Some("omp") => {
                cmd.env("ANTHROPIC_BASE_URL", format!("{base}/anthropic"));
            }
            Some("opencode") => {
                cmd.env("ANTHROPIC_BASE_URL", format!("{base}/anthropic/v1"));
                let mut content: serde_json::Value = std::env::var("OPENCODE_CONFIG_CONTENT").ok().and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_else(|| serde_json::json!({}));
                let obj = content.as_object_mut().expect("config content is an object");
                let provider = obj.entry("provider").or_insert_with(|| serde_json::json!({}));
                let anthropic = provider.as_object_mut().expect("provider is an object").entry("anthropic").or_insert_with(|| serde_json::json!({}));
                let options = anthropic.as_object_mut().expect("anthropic config is an object").entry("options").or_insert_with(|| serde_json::json!({}));
                options.as_object_mut().expect("options is an object").insert("baseURL".into(), serde_json::json!(format!("{base}/anthropic/v1")));
                cmd.env("OPENCODE_CONFIG_CONTENT", content.to_string());
            }
            Some("copilot-cli") if copilot_byok.is_some() => {
                cmd.env("COPILOT_PROVIDER_BASE_URL", format!("{base}/anthropic"));
            }
            _ => {}
        }
    }
    if let Some(port) = egress_port {
        let proxy = format!("http://127.0.0.1:{port}");
        for k in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"] {
            cmd.env(k, &proxy);
        }
        let existing = std::env::var("NO_PROXY").or_else(|_| std::env::var("no_proxy")).unwrap_or_default();
        let merged = if existing.is_empty() {
            "127.0.0.1,localhost".to_string()
        } else if existing.contains("127.0.0.1") {
            existing
        } else {
            format!("{existing},127.0.0.1,localhost")
        };
        cmd.env("NO_PROXY", &merged).env("no_proxy", &merged);
    }
    // The agent leads its own process group, so that stopping it stops everything it started,
    // and a terminal's Ctrl-C reaches it because the group is handed the terminal.
    cmd.process_group(0);
    let mut child = cmd.spawn().with_context(|| format!("cannot start {}", t.program))?;
    let pgid = child.id() as i32;
    let terminal = give_terminal(pgid);
    // If this process is asked to stop, the agent's whole group is too.
    let _ = ctrlc::set_handler(move || signal_group(pgid, libc::SIGTERM));

    let tripped = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    if let (Some(agent), Some(_)) = (t.agent, layer) {
        let (tripped, stop, where_, every) = (tripped.clone(), stop.clone(), opts.where_.clone(), opts.check_every);
        let seen = Arc::new(Mutex::new(BTreeSet::<String>::new()));
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(every);
                let v = integrity::check(agent, &where_);
                if !v.ok() {
                    let key = v.problems.join("|");
                    if seen.lock().map(|mut s| s.insert(key)).unwrap_or(true) {
                        for p in &v.problems {
                            eprintln!("\nveilbridge: the hooks changed while the agent was running: {p}");
                        }
                    }
                    tripped.store(true, Ordering::Relaxed);
                    return;
                }
            }
        });
    }
    let code = loop {
        if tripped.load(Ordering::Relaxed) {
            signal_group(pgid, libc::SIGKILL);
            let _ = child.wait();
            eprintln!("veilbridge: stopped the agent because its hooks are no longer intact.");
            break ExitCode::from(3);
        }
        match child.try_wait() {
            Ok(Some(status)) => break ExitCode::from(status.code().unwrap_or(1).clamp(0, 255) as u8),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => bail!("lost track of {}: {e}", t.program),
        }
    };
    stop.store(true, Ordering::Relaxed);
    if let Some(old) = terminal {
        take_back_terminal(old);
    }
    // Anything the agent left running goes with it.
    signal_group(pgid, libc::SIGKILL);
    stop_gateway(&mut dashboard_child);
    stop_gateway(&mut gateway_child);
    stop_gateway(&mut egress_child);
    stop_daemon(started, opts.keep_daemon, socket);
    Ok(code)
}

/// The host of a URL, as the egress allowlist names it.
fn host_of(url: &str) -> Option<String> {
    url.split("://").nth(1).and_then(|r| r.split(['/', ':']).next()).filter(|h| !h.is_empty()).map(str::to_string)
}

/// The hosts an agent may reach directly: its own list, the user's extras, and a
/// bring-your-own-key provider host. Provider hosts the gateway fronts are dropped.
///
/// `policy` comes from the user and managed layers only. When it names any host it is
/// authoritative: the agent's built-in list is not used, and only the policy, the
/// user's extras, loopback and a BYOK host are allowed.
fn egress_allowlist(t: &Target, extra: &[String], gateway: bool, byok_host: Option<&str>, policy: &Policy) -> Vec<String> {
    let mut allow: Vec<String> = if !policy.egress_allow.is_empty() {
        let mut allow = policy.egress_allow.clone();
        allow.extend(extra.iter().cloned());
        allow.extend(crate::egress::LOOPBACK.iter().map(|h| h.to_string()));
        allow
    } else {
        let mut allow: Vec<String> = t.egress.iter().map(|h| h.to_string()).collect();
        allow.extend(extra.iter().cloned());
        allow
    };
    if gateway {
        // Model traffic goes through the gateway; a direct provider connection would
        // bypass its sanitizing, so the provider hosts are not allowed. This applies
        // to a policy allowlist too: naming a provider host must not re-open it.
        const PROVIDER_HOSTS: [&str; 3] = ["api.anthropic.com", "api.openai.com", "generativelanguage.googleapis.com"];
        allow.retain(|h| !PROVIDER_HOSTS.contains(&h.as_str()));
    }
    if let Some(host) = byok_host
        && !host.is_empty()
        && !allow.iter().any(|a| a == host)
    {
        // A bring-your-own-key provider host must stay reachable.
        allow.push(host.to_string());
    }
    allow
}

/// The policy for the layers a control may trust, or an error naming every policy
/// problem. The project layer is agent-writable and is never read here.
fn enforced_policy(home: &Path) -> Result<Policy> {
    enforced_policy_with(home, Path::new(MANAGED_POLICY_DIR))
}

/// [`enforced_policy`] with the managed folder named, for tests.
fn enforced_policy_with(home: &Path, managed: &Path) -> Result<Policy> {
    load_enforced(home, managed).map_err(|errors| anyhow::anyhow!("the policy has errors, so the launch refuses to start: {}", errors.join("; ")))
}

/// Signal a whole process group (`kill(2)` with a negative pid; no memory effects).
#[allow(unsafe_code)]
fn signal_group(pgid: i32, signal: i32) {
    // SAFETY: as above; `pgid` is the id of the child this process started.
    unsafe { libc::kill(-pgid, signal) };
}

/// Make the agent's process group the terminal's foreground group, so it can read the
/// keyboard and gets Ctrl-C. Returns this process's own group, to give the terminal back.
#[allow(unsafe_code)]
fn give_terminal(pgid: i32) -> Option<i32> {
    // SAFETY: these are plain system calls on file descriptor 0 and on this process's own signal
    // disposition; none of them touches memory the program owns. SIGTTOU is ignored first
    // because a background process that changes the foreground group would otherwise be stopped.
    unsafe {
        if libc::isatty(0) != 1 {
            return None;
        }
        let own = libc::getpgrp();
        libc::signal(libc::SIGTTOU, libc::SIG_IGN);
        (libc::tcsetpgrp(0, pgid) == 0).then_some(own)
    }
}

#[allow(unsafe_code)]
fn take_back_terminal(own: i32) {
    // SAFETY: see `give_terminal`.
    unsafe {
        libc::tcsetpgrp(0, own);
    }
}

/// Stop a daemon this launcher started, unless told to leave it, and wait until it has gone, so
/// that the next launch does not meet a daemon that is half way out.
fn stop_daemon(started: Option<u32>, keep: bool, socket: &Path) {
    if let (Some(pid), false) = (started, keep) {
        // SIGTERM lets the daemon remove its socket. `kill` is the portable way without a libc dependency.
        let _ = Command::new("kill").arg(pid.to_string()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        for _ in 0..100 {
            if !socket.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_values_decide_what_is_a_secret() {
        assert!(secret_by_name("DATABASE_PASSWORD", "hunter2hunter2"));
        assert!(secret_by_name("STRIPE_API_KEY", "abcdEFGH12345678"));
        assert!(secret_by_name("MY_SERVICE_TOKEN", "t0ken-value-here"));
        // Sockets, key ids, public keys, short flags and paths are not.
        for (n, v) in [("SSH_AUTH_SOCK", "/tmp/ssh-XXXX/agent.123"), ("AWS_ACCESS_KEY_ID", "AKIAIOSFODNN7EXAMPLE"), ("GIT_SSH_KEY_PATH", "/home/u/.ssh/id"), ("DEPLOY_KEY_PUBLIC_KEY", "ssh-ed25519 AAAA"), ("API_KEY", "short"), ("AUTH_ENABLED", "true"), ("TOKEN_COUNT", "1234567890"), ("PATH", "/usr/bin:/bin"), ("HOME", "/home/u")] {
            assert!(!secret_by_name(n, v), "{n}");
        }
    }

    #[test]
    fn the_agents_own_credentials_are_kept() {
        let t = target("claude");
        assert!(kept("ANTHROPIC_API_KEY", t.keep, &[]));
        assert!(!kept("OPENAI_API_KEY", t.keep, &[]));
        assert!(kept("OPENAI_API_KEY", target("codex").keep, &[]));
        assert!(kept("MY_TOKEN", &[], &["MY_TOKEN".to_string()]));
        assert!(kept("MY_TOKEN_2", &[], &["MY_*".to_string()]));
        assert_eq!(target("claude-code").agent, Some("claude-code"));
        assert_eq!(target("fish").agent, None);
    }

    #[test]
    fn the_egress_allowlist_keeps_a_byok_provider_and_drops_gateway_fronted_hosts() {
        let t = target("claude");
        let fronted = egress_allowlist(&t, &[], true, Some("api.byok.example"), &Policy::default());
        assert!(fronted.contains(&"api.byok.example".to_string()), "{fronted:?}");
        assert!(!fronted.contains(&"api.anthropic.com".to_string()), "the gateway fronts it: {fronted:?}");
        let direct = egress_allowlist(&t, &["extra.example".to_string()], false, None, &Policy::default());
        assert!(direct.contains(&"api.anthropic.com".to_string()) && direct.contains(&"extra.example".to_string()), "{direct:?}");
    }

    #[test]
    fn a_policy_egress_allowlist_is_authoritative_and_keeps_extras_and_loopback() {
        let t = target("claude");
        let policy = Policy { egress_allow: vec!["policy.example".to_string(), "api.anthropic.com".to_string()], ..Default::default() };
        let allow = egress_allowlist(&t, &["extra.example".to_string()], true, Some("api.byok.example"), &policy);
        for host in ["policy.example", "extra.example", "api.byok.example", "127.0.0.1", "localhost", "::1"] {
            assert!(allow.contains(&host.to_string()), "{host} missing: {allow:?}");
        }
        assert!(!allow.contains(&"api.anthropic.com".to_string()), "the agent's built-in host or a policy provider host survived: {allow:?}");
    }

    #[test]
    fn an_invalid_policy_file_stops_the_launch() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let managed = d.path().join("managed");
        std::fs::write(home.join("policy.toml"), "egress_allow = [\"https://github.com\"]\n").unwrap();
        let err = format!("{:#}", enforced_policy_with(&home, &managed).unwrap_err());
        assert!(err.contains("policy.toml") && err.contains("egress_allow"), "{err}");
        // The same file with a valid value loads.
        std::fs::write(home.join("policy.toml"), "egress_allow = [\"github.com\"]\n").unwrap();
        assert_eq!(enforced_policy_with(&home, &managed).unwrap().egress_allow, ["github.com"]);
    }

    fn strict_run_opts(allow_unprotected: bool, require_managed: bool, require_seal: bool, landlock: bool) -> RunOptions {
        RunOptions {
            target: "claude".into(),
            args: vec![],
            home: PathBuf::from("/tmp/vb-home"),
            where_: Where {
                config_dir: PathBuf::from("/tmp/vb-config"),
                paths: crate::managed::Paths { system_dir: PathBuf::from("/tmp/vb-sys"), managed_dir: PathBuf::from("/tmp/vb-managed") },
                project: PathBuf::from("/tmp/vb-proj"),
            },
            keep: vec![],
            remove_only: false,
            allow_unprotected,
            require_managed,
            dry_run: true,
            keep_daemon: false,
            gateway: true,
            egress_allow: vec![],
            dashboard: false,
            landlock,
            net_seal: true,
            net_allow: vec![],
            require_seal,
            check_every: Duration::from_secs(5),
        }
    }

    #[test]
    fn strict_policy_off_and_preferred_keep_the_flags() {
        let opts = strict_run_opts(true, false, false, true);
        let off = apply_strict(Strict::Off, &opts).unwrap();
        assert_eq!((off.require_managed, off.require_seal, off.allow_unprotected, off.warn_unsealed), (false, false, true, false));
        let pref = apply_strict(Strict::Preferred, &opts).unwrap();
        assert_eq!((pref.require_managed, pref.require_seal, pref.allow_unprotected, pref.warn_unsealed), (false, false, true, true));
    }

    #[test]
    fn strict_policy_required_demands_managed_hooks_and_sealing_and_refuses_opt_outs() {
        let opts = strict_run_opts(false, false, false, true);
        let req = apply_strict(Strict::Required, &opts).unwrap();
        assert_eq!((req.require_managed, req.require_seal, req.allow_unprotected, req.landlock), (true, true, false, true));
        let err = apply_strict(Strict::Required, &strict_run_opts(true, false, false, true)).unwrap_err();
        assert!(err.contains("--allow-unprotected"), "{err}");
        let err = apply_strict(Strict::Required, &strict_run_opts(false, false, false, false)).unwrap_err();
        assert!(err.contains("--no-landlock"), "{err}");
        let mut no_net = strict_run_opts(false, false, false, true);
        no_net.net_seal = false;
        let err = apply_strict(Strict::Required, &no_net).unwrap_err();
        assert!(err.contains("--no-net-seal"), "{err}");
    }

    #[test]
    fn session_ids_are_random_hex() {
        let (a, b) = (session_id(), session_id());
        assert_eq!(a.len(), 16);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }
}
