//! `veilbridge run` and `veilbridge shell`: start an agent (or a shell) with the secrets
//! taken out of its environment, after checking that its hooks are in place, and keep
//! checking while it runs.
//!
//! What this does and does not seal. The agent's environment no longer holds the user's
//! secrets: each is replaced with a placeholder, or removed. The agent's own provider
//! credential stays and is forwarded unchanged by the gateway. The agent can still reach
//! the network directly, and nothing here stops that.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, IsTerminal};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use vb_core::policy::{MANAGED_POLICY_DIR, Policy, Strict, load_enforced};
use vb_ipc::{Body, RegisterData, SanitizeData, ScanData, SecretAddData};

use crate::agents::GatewayKind;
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
    /// Whether the run starts the egress proxy for this agent.
    pub egress_proxy: bool,
    /// The flag that strips the plugin carrying the hooks, if the agent has one.
    pub strip_flag: Option<&'static str>,
    /// How the provider gateway is wired into the agent, if at all.
    pub gateway: GatewayKind,
}

/// The launch target for a canonical agent id (aliases are resolved by
/// [`crate::agents`]) or any other program.
pub fn target(name: &str) -> Target {
    match crate::agents::spec(name) {
        Some(spec) => Target {
            agent: Some(spec.id),
            program: spec.program.into(),
            keep: spec.keep,
            egress: spec.egress,
            egress_proxy: spec.egress_proxy,
            strip_flag: spec.strip_flag,
            gateway: spec.gateway,
        },
        None => Target { agent: None, program: name.into(), keep: &[], egress: &[], egress_proxy: true, strip_flag: None, gateway: GatewayKind::None },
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
            found.detections.iter().any(|d| !d.report_only && d.kind != "high_entropy").then_some("its value is a known or recognizable secret")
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
    /// `--config-dir` as given: also exported to the agent, so it reads the folder the hooks were checked in.
    pub config_dir: Option<PathBuf>,
    pub keep: Vec<String>,
    pub remove_only: bool,
    pub allow_unprotected: bool,
    pub require_managed: bool,
    /// `--strict`: the policy's `required` mode for this run, on the same code path.
    pub strict: bool,
    pub dry_run: bool,
    pub keep_daemon: bool,
    pub gateway: bool,
    pub egress_allow: Vec<String>,
    pub dashboard: bool,
    pub landlock: bool,
    pub require_seal: bool,
    pub check_every: Duration,
    /// Look for credential files in the home folder too, not only the project.
    pub include_home: bool,
    /// Register without asking (the default off a terminal).
    pub register: bool,
    /// Never register credential files.
    pub no_register: bool,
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
fn start_gateway(home: &Path, anthropic_upstream: Option<&str>) -> Result<(std::process::Child, u16)> {
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let mut cmd = Command::new(exe);
    cmd.arg("--home").arg(home).args(["serve", "gateway", "--port", "0"]);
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

/// The Cursor CLI's production endpoint: the default of its `--endpoint` flag
/// (`https://api2.cursor.sh`, from its bundled `service-urls` code).
const CURSOR_DEFAULT_ENDPOINT: &str = "https://api2.cursor.sh";

/// Remove the Cursor CLI's endpoint flags from `args`, returning the rest and the
/// endpoint the user chose (the last one wins, as the CLI's own parser does).
fn take_endpoint_args(args: Vec<String>) -> (Vec<String>, Option<String>) {
    let mut rest = Vec::with_capacity(args.len());
    let mut endpoint = None;
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--endpoint" | "-e" => endpoint = it.next().or(endpoint),
            _ => {
                if let Some(v) = arg.strip_prefix("--endpoint=").or_else(|| arg.strip_prefix("-e=")) {
                    endpoint = Some(v.to_string());
                } else if let Some(v) = arg.strip_prefix("-e") {
                    // shortcut: -e is the Cursor CLI's only short option starting with
                    // "e" (2026.12.10); revisit if another one appears.
                    endpoint = Some(v.to_string());
                } else {
                    rest.push(arg);
                }
            }
        }
    }
    (rest, endpoint)
}

fn env_value(env: &[(String, String)], name: &str) -> Option<String> {
    env.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).filter(|v| !v.trim().is_empty())
}

/// The endpoint the Cursor CLI would use without our override, by the CLI's own
/// precedence: its `--endpoint` flag (already taken from the args), then
/// `CURSOR_API_ENDPOINT`, then the base-URL variables its calls read, then the
/// production default.
fn cursor_endpoint(flag: Option<String>, env: &[(String, String)]) -> String {
    flag.or_else(|| env_value(env, "CURSOR_API_ENDPOINT"))
        .or_else(|| env_value(env, "CURSOR_API_BASE_URL"))
        .or_else(|| env_value(env, "CURSOR_BACKEND_URL"))
        .unwrap_or_else(|| CURSOR_DEFAULT_ENDPOINT.to_string())
}

/// Start the Cursor gateway sibling process in front of `upstream`; its first stdout
/// line names the chosen port.
fn start_cursor_gateway(home: &Path, upstream: &str) -> Result<(std::process::Child, u16)> {
    // Checked here so a bad endpoint is a clear launch error, not a child that exits
    // before printing a port. The value itself is not echoed: a URL may carry a token.
    match reqwest::Url::parse(upstream) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => {}
        _ => bail!("the Cursor endpoint is not an http or https URL"),
    }
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let mut cmd = Command::new(exe);
    cmd.arg("--home").arg(home).args(["serve", "cursor-gateway", "--port", "0", "--upstream", upstream]);
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().context("cannot start the Cursor gateway")?;
    let mut reader = BufReader::new(child.stdout.take().expect("stdout was piped"));
    let mut line = String::new();
    reader.read_line(&mut line).context("the Cursor gateway did not start")?;
    let port: u16 = line.rsplit(':').next().and_then(|p| p.trim().parse().ok()).context("the Cursor gateway did not report a port")?;
    Ok((child, port))
}

fn start_egress(home: &Path, allow: &[String]) -> Result<(std::process::Child, u16)> {
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let mut cmd = Command::new(exe);
    cmd.arg("--home").arg(home).args(["serve", "egress", "--port", "0"]);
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

/// Register the secrets of credential files under `root` (the project; the home folder
/// only with `include_home`). A preview of names is printed first and committed when
/// `register` was given or the user says yes on an interactive terminal (`interactive`);
/// `no_register` opts out. Names and counts only, never a value.
pub(crate) fn register_credential_files(
    daemon: &mut dyn Daemon,
    root: &Path,
    include_home: bool,
    register: bool,
    no_register: bool,
    interactive: bool,
) -> Result<()> {
    if no_register {
        return Ok(());
    }
    if !register && !interactive {
        return Ok(());
    }
    let home = if include_home {
        std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).ok().filter(|h| !h.is_empty())
    } else {
        None
    };
    let root = root.display().to_string();
    let preview: RegisterData = daemon
        .call(Body::RegisterPreview { root: root.clone(), home: home.clone() })
        .map_err(|e| anyhow::anyhow!("cannot look for credential files: {e}"))?
        .into_data()
        .map_err(|(c, m)| anyhow::anyhow!("the daemon refused to look for credential files: {c} {m}"))?;
    if preview.files.is_empty() {
        return Ok(());
    }
    if preview.names.is_empty() {
        eprintln!("veilbridge: {} credential file{} read, no secret to register", preview.files.len(), plural(preview.files.len()));
        return Ok(());
    }
    eprintln!(
        "veilbridge: {} credential file{} read; {} secret name{}: {}",
        preview.files.len(),
        plural(preview.files.len()),
        preview.names.len(),
        if preview.names.len() == 1 { "" } else { "s" },
        preview.names.join(", ")
    );
    if !register && !confirm("Register them? [y/N] ")? {
        return Ok(());
    }
    let done: RegisterData = daemon
        .call(Body::RegisterCommit { root, home })
        .map_err(|e| anyhow::anyhow!("cannot register credential files: {e}"))?
        .into_data()
        .map_err(|(c, m)| anyhow::anyhow!("the daemon refused to register credential files: {c} {m}"))?;
    eprintln!(
        "veilbridge: registered {} secret{} from {} file{}. `veilbridge secret remove NAME` undoes one.",
        done.names.len(),
        if done.names.len() == 1 { "" } else { "s" },
        done.files.len(),
        plural(done.files.len())
    );
    Ok(())
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// Read a yes/no answer from the terminal. Anything but an explicit yes is no.
fn confirm(prompt: &str) -> Result<bool> {
    eprint!("{prompt}");
    std::io::Write::flush(&mut std::io::stderr())?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes"))
}

/// Whether this run starts the gateway: every wiring but Copilot's (which needs a
/// bring-your-own-key provider) and none.
fn gateway_wanted(kind: GatewayKind, copilot_byok: bool) -> bool {
    match kind {
        GatewayKind::None => false,
        GatewayKind::CopilotByok => copilot_byok,
        _ => true,
    }
}

/// The environment that points an agent at the gateway, per its wiring, and the
/// rewritten OpenCode config content when that is part of it.
fn gateway_env(kind: GatewayKind, base: &str, opencode_content: Option<String>) -> (Vec<(&'static str, String)>, Option<String>) {
    match kind {
        GatewayKind::Anthropic | GatewayKind::Omp => (vec![("ANTHROPIC_BASE_URL", format!("{base}/anthropic"))], None),
        GatewayKind::Gemini => (vec![("GOOGLE_GEMINI_BASE_URL", format!("{base}/google"))], None),
        GatewayKind::Opencode => {
            let mut content: serde_json::Value = opencode_content.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_else(|| serde_json::json!({}));
            let obj = content.as_object_mut().expect("config content is an object");
            let provider = obj.entry("provider").or_insert_with(|| serde_json::json!({}));
            let anthropic = provider.as_object_mut().expect("provider is an object").entry("anthropic").or_insert_with(|| serde_json::json!({}));
            let options = anthropic.as_object_mut().expect("anthropic config is an object").entry("options").or_insert_with(|| serde_json::json!({}));
            options.as_object_mut().expect("options is an object").insert("baseURL".into(), serde_json::json!(format!("{base}/anthropic/v1")));
            (vec![("ANTHROPIC_BASE_URL", format!("{base}/anthropic/v1"))], Some(content.to_string()))
        }
        GatewayKind::CopilotByok => (vec![("COPILOT_PROVIDER_BASE_URL", format!("{base}/anthropic"))], None),
        // The CLI reads these besides --endpoint (its service URLs fall back to them),
        // so all of them name the gateway: nothing may still point at the backend directly.
        GatewayKind::Cursor => (vec![("CURSOR_API_ENDPOINT", base.to_string()), ("CURSOR_API_BASE_URL", base.to_string()), ("CURSOR_BACKEND_URL", base.to_string())], None),
        GatewayKind::CodexArg | GatewayKind::None => (vec![], None),
    }
}

pub fn run(opts: RunOptions, daemon: &mut dyn Daemon, socket: &Path) -> Result<ExitCode> {
    let t = target(&opts.target);
    // These flags strip the plugin or extension that carries Veilbridge's hooks, so the
    // agent would start unprotected: refuse rather than run with no checks.
    let strips_plugin = t.strip_flag.unwrap_or("");
    if !strips_plugin.is_empty() && opts.args.iter().any(|a| a == strips_plugin || a.starts_with(&format!("{strips_plugin}="))) {
        eprintln!("veilbridge: not starting {}: {strips_plugin} disables the plugin that carries Veilbridge's hooks.", opts.target);
        eprintln!("fix: veilbridge run {}", opts.target);
        return Ok(ExitCode::from(2));
    }
    let project = opts.where_.project.display().to_string();
    let session = session_id();

    // The enforced policy (user + managed layers only) is read before anything starts:
    // a broken policy stops the run, and `strict` can require hooks and sealing. This is
    // checked even for agents that get no egress proxy (Cursor), so every launch fails closed.
    let policy = enforced_policy(&opts.home)?;
    // `--strict` is the policy's own `required` mode for this run: one code path, and a
    // policy can only be stricter, never weaker.
    let strict = if opts.strict { Strict::Required } else { policy.strict };
    let seal_opts = match apply_strict(strict, &opts) {
        Ok(s) => s,
        Err(why) => {
            eprintln!("veilbridge: not starting {}: {why}.", opts.target);
            eprintln!("fix: veilbridge run --help");
            return Ok(ExitCode::from(2));
        }
    };
    // Copilot CLI in bring-your-own-key mode also has a base URL that the gateway can
    // front, like the other agents' provider settings.
    let copilot_byok: Option<String> = (t.gateway == GatewayKind::CopilotByok).then(|| std::env::var("COPILOT_PROVIDER_BASE_URL").ok().filter(|u| !u.trim().is_empty())).flatten();
    // The gateway applies to agents with a base-URL setting that reaches a standard
    // provider, and to Cursor through its own endpoint flag; unknown programs skip it.
    let gateway_wanted = opts.gateway && gateway_wanted(t.gateway, copilot_byok.is_some());
    if strict == Strict::Required && !gateway_wanted {
        eprintln!("veilbridge: not starting {}: strict = required needs a gateway-mediated run, and this target has none.", opts.target);
        eprintln!("fix: veilbridge run {}", opts.target);
        return Ok(ExitCode::from(2));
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
                eprintln!("veilbridge: the hooks are not installed as managed hooks.");
                eprintln!("fix: sudo veilbridge hooks install {agent} --managed");
            }
            if !seal_opts.allow_unprotected {
                eprintln!("veilbridge: not starting {}: its hooks are not in place.", opts.target);
                eprintln!("fix: veilbridge hooks install {agent}");
                return Ok(ExitCode::from(2));
            }
            eprintln!("veilbridge: going on without protection, as asked.");
            layer = None;
        }
        if seal_opts.warn_unsealed && layer != Some(integrity::Layer::Managed) {
            eprintln!(
                "veilbridge: strict = preferred: the hooks for {agent} are not managed (the agent can switch off user-level hooks); install them as root to lock them in."
            );
        }
    } else if !seal_opts.allow_unprotected && opts.target != "shell" {
        eprintln!("veilbridge: {} has no hooks Veilbridge knows, so only its environment is scrubbed.", opts.target);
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
        let firm: Vec<_> = found.detections.iter().filter(|d| !d.report_only && d.kind != "high_entropy").collect();
        if !firm.is_empty() {
            let mut names: Vec<String> = firm.iter().map(|d| if d.kind == "known" { d.detail.clone() } else { format!("a {}", d.detail.replace('_', "-")) }).collect();
            names.sort();
            names.dedup();
            eprintln!("veilbridge: not starting {}: its arguments contain {} ({}). Nothing was sent.", opts.target, if firm.len() == 1 { "a secret".to_string() } else { format!("{} secrets", firm.len()) }, names.join(", "));
            eprintln!("fix: refer to the secret by name instead of pasting its value");
            stop_daemon(started, opts.keep_daemon, socket);
            return Ok(ExitCode::from(2));
        }
    }
    let plan = plan_env(&env, t.keep, &opts.keep, opts.remove_only, &project, &session, daemon)?;
    // Register the project's credential files (and the home folder's only when asked)
    // before the agent starts, so they are protected from its first request on.
    if !opts.dry_run {
        register_credential_files(
            daemon,
            &opts.where_.project,
            opts.include_home,
            opts.register,
            opts.no_register,
            std::io::stdin().is_terminal(),
        )?;
    }
    let egress_wanted = t.egress_proxy;
    // Cursor: the endpoint the CLI would use without us becomes the gateway's
    // upstream, and the CLI is pointed at the gateway instead (its endpoint flags are
    // taken out of its arguments).
    let mut agent_args = opts.args.clone();
    let cursor_upstream: Option<String> = if t.gateway == GatewayKind::Cursor && gateway_wanted {
        let (rest, flag) = take_endpoint_args(std::mem::take(&mut agent_args));
        agent_args = rest;
        Some(cursor_endpoint(flag, &env))
    } else {
        None
    };
    let mut gateway_child: Option<std::process::Child> = None;
    let gateway_port: Option<u16> = if gateway_wanted && !opts.dry_run {
        let gateway_started = match &cursor_upstream {
            Some(upstream) => start_cursor_gateway(&opts.home, upstream),
            None => start_gateway(&opts.home, copilot_byok.as_deref()),
        };
        match gateway_started {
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
    if t.gateway == GatewayKind::Cursor && gateway_port.is_none() && !opts.dry_run {
        eprintln!("veilbridge: the gateway is off, so Cursor's traffic is not sanitized: a secret pasted into a prompt reaches its backend (see the Cursor limits).");
    }
    let mut egress_child: Option<std::process::Child> = None;
    let egress_port: Option<u16> = if egress_wanted && !opts.dry_run {
        let byok_host = copilot_byok.as_deref().and_then(host_of);
        let allow = egress_allowlist(&t, &opts.egress_allow, gateway_port.is_some(), byok_host.as_deref(), &policy);
        match start_egress(&opts.home, &allow) {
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
    let mut dashboard_child: Option<std::process::Child> = None;
    let dashboard_url: Option<String> = if opts.dashboard && !opts.dry_run {
        // The dashboard protects nothing, so the agent starts without it if it fails.
        match start_dashboard(&opts.home) {
            Ok((child, url)) => {
                dashboard_child = Some(child);
                Some(url)
            }
            Err(e) => {
                eprintln!("veilbridge: no dashboard for this run: {e:#}");
                None
            }
        }
    } else {
        None
    };
    eprintln!("{}", banner(&session, layer, &plan, gateway_port, egress_port));
    if let Some(url) = &dashboard_url {
        eprintln!("veilbridge: dashboard {url}");
        // Only the first visit needs the browser: the account can only be created
        // through this one-time link. After that the URL is enough.
        if !crate::dashboard::has_account(&opts.home) {
            crate::dashboard::open_browser(url);
        }
    }
    if opts.dry_run {
        for s in &plan.report {
            eprintln!("  {} ({}){}", s.name, s.why, s.placeholder.as_ref().map(|p| format!(" -> {p}")).unwrap_or_else(|| " -> removed".into()));
        }
        stop_daemon(started, opts.keep_daemon, socket);
        return Ok(ExitCode::SUCCESS);
    }

    // 3. Start the agent, and watch the hooks while it runs.
    let mut agent_argv: Vec<String> = Vec::new();
    if let Some(port) = gateway_port {
        match t.gateway {
            GatewayKind::Cursor => {
                // First, before any subcommand or `--` of the user's: a root option there
                // is only understood in front. The user's own endpoint flags were taken out.
                agent_argv.push("--endpoint".into());
                agent_argv.push(format!("http://127.0.0.1:{port}"));
            }
            GatewayKind::CodexArg => {
                agent_argv.push("-c".into());
                agent_argv.push(format!("openai_base_url=\"http://127.0.0.1:{port}/openai/v1\""));
            }
            _ => {}
        }
    }
    agent_argv.extend(agent_args);
    // File sealing (key and vault unreadable even if hooks are bypassed) is applied
    // by a single-threaded helper that then execs, not between fork and exec here.
    let seal = seal_opts.landlock && crate::landlock::abi().is_some();
    if seal_opts.require_seal && !seal {
        eprintln!("veilbridge: not starting {}: file sealing is unavailable here (Linux with Landlock is needed), and --require-seal was given.", opts.target);
        eprintln!("fix: veilbridge run --help");
        stop_gateway(&mut dashboard_child);
        stop_gateway(&mut gateway_child);
        stop_gateway(&mut egress_child);
        stop_daemon(started, opts.keep_daemon, socket);
        return Ok(ExitCode::from(2));
    }
    if !seal && seal_opts.warn_unsealed {
        eprintln!("veilbridge: strict = preferred: file sealing is unavailable here (Linux with Landlock is needed); running unsealed.");
    }
    let mut cmd = if seal {
        let exe = std::env::current_exe().context("cannot find this program's own path")?;
        let mut c = Command::new(exe);
        c.arg("--home").arg(&opts.home).arg("seal-exec").arg("--").arg(&t.program).args(&agent_argv);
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
    if let Some(dir) = &opts.config_dir
        && let Some(agent) = t.agent
        && let Some((var, value)) = crate::agent_config_env_dir(agent, dir)
    {
        // The hooks were checked in this folder, so the agent must read it too.
        cmd.env(var, value);
    }
    cmd.env("VEILBRIDGE_SESSION", &session).env("VEILBRIDGE_HOME", &opts.home);
    if let Some(port) = gateway_port {
        let base = format!("http://127.0.0.1:{port}");
        let (env, content) = gateway_env(t.gateway, &base, std::env::var("OPENCODE_CONFIG_CONTENT").ok());
        for (name, value) in env {
            cmd.env(name, value);
        }
        if let Some(content) = content {
            cmd.env("OPENCODE_CONFIG_CONTENT", content);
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
    let scrub_since = std::time::SystemTime::now();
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
    // At-exit transcript cleanup: replace registered secrets (and their encoded copies)
    // in the agent's plain-text transcript folders, for files touched during this run.
    if let (Some(agent), Some(home)) = (t.agent, std::env::var_os("HOME").map(PathBuf::from)) {
        let report = scrub_transcripts(daemon, &home, agent, &project, &session, scrub_since);
        if report.replaced > 0 {
            eprintln!(
                "veilbridge: scrubbed {} registered secret occurrence{} from {} transcript file{} on exit. This is at-exit cleanup of plain-text transcript folders only: database-backed stores and unregistered secrets are not covered.",
                report.replaced,
                if report.replaced == 1 { "" } else { "s" },
                report.files,
                if report.files == 1 { "" } else { "s" },
            );
        }
        if report.errors > 0 {
            eprintln!("veilbridge: transcript scrub could not read or rewrite {} path(s) on exit.", report.errors);
        }
    }
    stop_gateway(&mut dashboard_child);
    stop_gateway(&mut gateway_child);
    stop_gateway(&mut egress_child);
    stop_daemon(started, opts.keep_daemon, socket);
    Ok(code)
}

/// Plain-text transcript folders the known agents keep under the user's home. Only
/// folders that exist are scanned; database-backed stores are not plain text and are skipped.
fn transcript_roots(user_home: &Path, agent: &str) -> Vec<PathBuf> {
    crate::agents::spec(agent)
        .map(|spec| spec.transcripts.iter().map(|rel| user_home.join(rel)).filter(|r| r.is_dir()).collect())
        .unwrap_or_default()
}

/// Per-file size cap for transcript scrubbing; larger files are skipped, not loaded.
const SCRUB_FILE_CAP: u64 = 16 * 1024 * 1024;
const SCRUB_DEPTH_CAP: usize = 8;

#[derive(Default)]
struct ScrubReport {
    files: usize,
    replaced: usize,
    errors: usize,
}

/// Scrub registered secret values from the agent's plain-text transcript files that were
/// modified during this run. Never fails the launch: unreadable or unwritable files are
/// counted and reported.
fn scrub_transcripts(daemon: &mut dyn Daemon, user_home: &Path, agent: &str, project: &str, session: &str, since: std::time::SystemTime) -> ScrubReport {
    let mut report = ScrubReport::default();
    for root in transcript_roots(user_home, agent) {
        scrub_dir(daemon, &root, 0, project, session, since, &mut report);
    }
    report
}

fn scrub_dir(daemon: &mut dyn Daemon, dir: &Path, depth: usize, project: &str, session: &str, since: std::time::SystemTime, report: &mut ScrubReport) {
    if depth > SCRUB_DEPTH_CAP {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        report.errors += 1;
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            report.errors += 1;
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            scrub_dir(daemon, &path, depth + 1, project, session, since, report);
            continue;
        }
        if !meta.is_file() || meta.len() == 0 || meta.len() > SCRUB_FILE_CAP {
            continue;
        }
        let Ok(modified) = meta.modified() else { continue };
        // Two seconds of slack for coarse filesystem timestamps.
        if modified + Duration::from_secs(2) < since {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            report.errors += 1;
            continue;
        };
        let Ok(text) = String::from_utf8(bytes) else { continue };
        let Ok(outcome) = daemon.call(Body::Scrub { project: project.to_string(), session: session.to_string(), text }) else {
            report.errors += 1;
            continue;
        };
        let Ok(data) = outcome.into_data::<SanitizeData>() else {
            report.errors += 1;
            continue;
        };
        if data.replacements.is_empty() {
            continue;
        }
        match atomic_rewrite(&path, &data.text, &meta) {
            Ok(()) => {
                report.files += 1;
                report.replaced += data.replacements.len();
            }
            Err(_) => report.errors += 1,
        }
    }
}

/// Write a sibling temp file, copy the original's permissions, then rename over the
/// original so a reader never sees a half-written transcript.
fn atomic_rewrite(path: &Path, text: &str, meta: &std::fs::Metadata) -> std::io::Result<()> {
    let Some(dir) = path.parent() else { return Err(std::io::Error::other("no parent folder")) };
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("transcript");
    let tmp = dir.join(format!(".{name}.vb-scrub-{}", std::process::id()));
    std::fs::write(&tmp, text)?;
    if let Err(e) = std::fs::set_permissions(&tmp, meta.permissions()) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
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
        let t = target("claude-code");
        assert!(kept("ANTHROPIC_API_KEY", t.keep, &[]));
        assert!(!kept("OPENAI_API_KEY", t.keep, &[]));
        assert!(kept("OPENAI_API_KEY", target("codex").keep, &[]));
        assert!(kept("MY_TOKEN", &[], &["MY_TOKEN".to_string()]));
        assert!(kept("MY_TOKEN_2", &[], &["MY_*".to_string()]));
        assert_eq!(target("claude-code").agent, Some("claude-code"));
        assert_eq!(target("cursor").program, "cursor-agent");
        assert_eq!(target("fish").agent, None);
    }

    #[test]
    fn the_gateway_is_wanted_for_each_wiring() {
        assert!(!gateway_wanted(GatewayKind::None, false));
        for kind in [GatewayKind::Anthropic, GatewayKind::CodexArg, GatewayKind::Gemini, GatewayKind::Opencode, GatewayKind::Omp, GatewayKind::Cursor] {
            assert!(gateway_wanted(kind, false), "{kind:?}");
        }
        assert!(!gateway_wanted(GatewayKind::CopilotByok, false));
        assert!(gateway_wanted(GatewayKind::CopilotByok, true));
        for spec in crate::agents::AGENTS {
            assert_eq!(target(spec.id).gateway, spec.gateway, "{}", spec.id);
        }
    }

    #[test]
    fn each_wiring_points_the_agent_at_the_gateway() {
        let base = "http://127.0.0.1:9";
        let env = |kind| gateway_env(kind, base, None).0;
        for kind in [GatewayKind::Anthropic, GatewayKind::Omp] {
            assert_eq!(env(kind), [("ANTHROPIC_BASE_URL", format!("{base}/anthropic"))], "{kind:?}");
        }
        assert_eq!(env(GatewayKind::Gemini), [("GOOGLE_GEMINI_BASE_URL", format!("{base}/google"))]);
        assert_eq!(env(GatewayKind::CopilotByok), [("COPILOT_PROVIDER_BASE_URL", format!("{base}/anthropic"))]);
        let cursor = env(GatewayKind::Cursor);
        for name in ["CURSOR_API_ENDPOINT", "CURSOR_API_BASE_URL", "CURSOR_BACKEND_URL"] {
            assert!(cursor.iter().any(|(n, v)| *n == name && v == base), "{name}: {cursor:?}");
        }
        assert!(env(GatewayKind::CodexArg).is_empty() && env(GatewayKind::None).is_empty());
        // OpenCode keeps the base URL in its config content as well, and keeps the rest.
        let (vars, content) = gateway_env(GatewayKind::Opencode, base, Some(r#"{"model":"x"}"#.into()));
        assert_eq!(vars, [("ANTHROPIC_BASE_URL", format!("{base}/anthropic/v1"))]);
        let content: serde_json::Value = serde_json::from_str(&content.unwrap()).unwrap();
        assert_eq!(content["provider"]["anthropic"]["options"]["baseURL"], format!("{base}/anthropic/v1"));
        assert_eq!(content["model"], "x");
    }

    #[test]
    fn every_agent_transcript_folder_comes_from_its_row() {
        let d = tempfile::tempdir().unwrap();
        for spec in crate::agents::AGENTS {
            for rel in spec.transcripts {
                std::fs::create_dir_all(d.path().join(rel)).unwrap();
            }
            let expected: Vec<_> = spec.transcripts.iter().map(|rel| d.path().join(rel)).collect();
            assert_eq!(transcript_roots(d.path(), spec.id), expected, "{}", spec.id);
        }
        assert!(transcript_roots(d.path(), "fish").is_empty());
    }

    #[test]
    fn the_egress_allowlist_keeps_a_byok_provider_and_drops_gateway_fronted_hosts() {
        let t = target("claude-code");
        let fronted = egress_allowlist(&t, &[], true, Some("api.byok.example"), &Policy::default());
        assert!(fronted.contains(&"api.byok.example".to_string()), "{fronted:?}");
        assert!(!fronted.contains(&"api.anthropic.com".to_string()), "the gateway fronts it: {fronted:?}");
        let direct = egress_allowlist(&t, &["extra.example".to_string()], false, None, &Policy::default());
        assert!(direct.contains(&"api.anthropic.com".to_string()) && direct.contains(&"extra.example".to_string()), "{direct:?}");
    }

    #[test]
    fn a_policy_egress_allowlist_is_authoritative_and_keeps_extras_and_loopback() {
        let t = target("claude-code");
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
            target: "claude-code".into(),
            args: vec![],
            home: PathBuf::from("/tmp/vb-home"),
            where_: Where {
                config_dir: PathBuf::from("/tmp/vb-config"),
                paths: crate::managed::Paths { system_dir: PathBuf::from("/tmp/vb-sys"), managed_dir: PathBuf::from("/tmp/vb-managed") },
                project: PathBuf::from("/tmp/vb-proj"),
            },
            config_dir: None,
            keep: vec![],
            remove_only: false,
            allow_unprotected,
            require_managed,
            strict: false,
            dry_run: true,
            keep_daemon: false,
            gateway: true,
            egress_allow: vec![],
            dashboard: false,
            landlock,
            require_seal,
            check_every: Duration::from_secs(5),
            include_home: false,
            register: false,
            no_register: false,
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
    }

    /// Answers every registration call with one file and one name, and records what it
    /// was asked.
    #[derive(Default)]
    struct RegisterFake {
        calls: Vec<String>,
    }

    impl Daemon for RegisterFake {
        fn call(&mut self, body: Body) -> Result<vb_ipc::Outcome, String> {
            self.calls.push(format!("{body:?}"));
            Ok(vb_ipc::Outcome::ok(&RegisterData {
                files: vec!["/project/.env".into()],
                names: vec!["OPENAI_API_KEY".into()],
                ignored: 1,
            }))
        }
    }

    #[test]
    fn registration_is_opt_in_and_previews_before_committing() {
        let root = tempfile::tempdir().unwrap();
        let mut none = RegisterFake::default();
        register_credential_files(&mut none, root.path(), false, false, true, true).unwrap();
        assert!(none.calls.is_empty(), "--no-register touches nothing");
        let mut quiet = RegisterFake::default();
        register_credential_files(&mut quiet, root.path(), false, false, false, false).unwrap();
        assert!(quiet.calls.is_empty(), "off a terminal, nothing is read without --register");
        let mut on = RegisterFake::default();
        register_credential_files(&mut on, root.path(), false, true, false, false).unwrap();
        assert_eq!(on.calls.len(), 2, "{:?}", on.calls);
        assert!(on.calls[0].starts_with("RegisterPreview") && on.calls[1].starts_with("RegisterCommit"), "{:?}", on.calls);
    }

    #[test]
    fn the_cursor_endpoint_is_taken_from_the_args_then_the_environment() {
        // Every form the CLI's parser accepts, the last one winning.
        let args: Vec<String> = ["-p", "hi", "--endpoint", "http://a.example:1", "-e", "http://b.example:2"].map(String::from).to_vec();
        let (rest, flag) = take_endpoint_args(args);
        assert_eq!(rest, ["-p", "hi"]);
        assert_eq!(flag.as_deref(), Some("http://b.example:2"));
        let (rest, flag) = take_endpoint_args(["--endpoint=http://c.example:3", "-e=http://d.example:4", "-ehttp://e.example:5"].map(String::from).to_vec());
        assert!(rest.is_empty(), "{rest:?}");
        assert_eq!(flag.as_deref(), Some("http://e.example:5"));
        // No flag: the environment, in the CLI's own order, then the default.
        let env = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
        assert_eq!(cursor_endpoint(None, &env(&[("CURSOR_API_ENDPOINT", "http://env.example:1"), ("CURSOR_API_BASE_URL", "http://base.example:2")])), "http://env.example:1");
        assert_eq!(cursor_endpoint(None, &env(&[("CURSOR_API_BASE_URL", "http://base.example:2")])), "http://base.example:2");
        assert_eq!(cursor_endpoint(None, &env(&[("CURSOR_BACKEND_URL", "http://backend.example:3")])), "http://backend.example:3");
        assert_eq!(cursor_endpoint(None, &[]), CURSOR_DEFAULT_ENDPOINT);
        // An empty value is not an endpoint.
        assert_eq!(cursor_endpoint(None, &env(&[("CURSOR_API_ENDPOINT", "")])), CURSOR_DEFAULT_ENDPOINT);
        // The flag beats the environment.
        assert_eq!(cursor_endpoint(Some("http://flag.example:4".into()), &env(&[("CURSOR_API_ENDPOINT", "http://env.example:1")])), "http://flag.example:4");
    }

    #[test]
    fn session_ids_are_random_hex() {
        let (a, b) = (session_id(), session_id());
        assert_eq!(a.len(), 16);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    struct ScrubFake {
        secret: &'static str,
    }
    impl Daemon for ScrubFake {
        fn call(&mut self, body: Body) -> Result<vb_ipc::Outcome, String> {
            match body {
                Body::Scrub { text, .. } => {
                    let n = text.matches(self.secret).count();
                    let replacements = vec![vb_ipc::ReplacementView { start: 0, end: 1, placeholder: "<S1>".into() }; n];
                    Ok(vb_ipc::Outcome::ok(&SanitizeData { text: text.replace(self.secret, "<S1>"), replacements }))
                }
                other => Err(format!("unexpected call {other:?}")),
            }
        }
    }

    #[test]
    fn transcripts_are_scrubbed_only_in_known_folders_and_only_when_recent() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let projects = home.join(".claude/projects/-tmp-proj");
        std::fs::create_dir_all(&projects).unwrap();
        let fresh = projects.join("session.jsonl");
        let old = projects.join("old.jsonl");
        let body = format!("before {} after\n", "sk-proj-TESTSECRET1234567890");
        std::fs::write(&fresh, &body).unwrap();
        std::fs::write(&old, &body).unwrap();
        let unrelated = home.join("notes.txt");
        std::fs::write(&unrelated, &body).unwrap();

        let mut fake = ScrubFake { secret: "sk-proj-TESTSECRET1234567890" };
        // A `since` far in the future skips both files.
        let future = std::time::SystemTime::now() + Duration::from_secs(3600);
        let skipped = scrub_transcripts(&mut fake, home, "claude-code", "proj", "s1", future);
        assert_eq!((skipped.files, skipped.replaced), (0, 0));
        assert_eq!(std::fs::read_to_string(&fresh).unwrap(), body);

        // A recent `since` rewrites files under the agent's transcript folder only.
        let since = std::time::SystemTime::now() - Duration::from_secs(10);
        let report = scrub_transcripts(&mut fake, home, "claude-code", "proj", "s1", since);
        assert_eq!((report.files, report.replaced), (2, 2));
        assert_eq!(std::fs::read_to_string(&fresh).unwrap(), "before <S1> after\n");
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "before <S1> after\n");
        assert!(std::fs::read_to_string(&unrelated).unwrap().contains("TESTSECRET"));
        // Folder lists exist for all known agents and none for unknown programs.
        for agent in ["claude-code", "codex", "gemini-cli", "cursor", "copilot-cli", "opencode", "omp"] {
            let roots = transcript_roots(home, agent);
            assert!(roots.iter().all(|r| r.is_dir()));
        }
        assert!(transcript_roots(home, "fish").is_empty());
    }

    #[test]
    fn a_transcript_symlink_or_non_utf8_file_is_not_rewritten() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let projects = home.join(".claude/projects");
        std::fs::create_dir_all(&projects).unwrap();
        let outside = home.join("outside.txt");
        let body = "secret sk-proj-TESTSECRET1234567890";
        std::fs::write(&outside, body).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, projects.join("link.jsonl")).unwrap();
        let binary = projects.join("binary.bin");
        std::fs::write(&binary, [0xff, 0xfe, b'a']).unwrap();
        let mut fake = ScrubFake { secret: "sk-proj-TESTSECRET1234567890" };
        let since = std::time::SystemTime::now() - Duration::from_secs(10);
        let report = scrub_transcripts(&mut fake, home, "claude-code", "proj", "s1", since);
        assert_eq!((report.files, report.replaced), (0, 0));
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), body);
        assert_eq!(std::fs::read(&binary).unwrap(), [0xff, 0xfe, b'a']);
    }
}