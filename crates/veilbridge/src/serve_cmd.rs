//! `veilbridge serve`, `service`, `update`, `dashboard reset-password`, and the hook dispatch.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use vb_core::Core;
use vb_ipc::{Client, PROTOCOL_VERSION, Response, ServeConfig, Server, bind};

use crate::agents;
use crate::cli::ServiceAction;
use crate::client::IpcDaemon;
use crate::dashboard;
use crate::egress;
use crate::gateway;
use crate::hook;
use crate::landlock;
use crate::mcp;
use crate::paths::{home_dir, protected_files, short_home, socket_path};
use crate::service;
use crate::tamper;
use crate::ui;
use crate::update;

/// How long the hook may run before it blocks. Below the 10 s Claude Code and the 12 s Codex wait.
const WATCHDOG_SECS: u64 = 8;

pub(crate) fn daemon(home: &Path) -> Result<()> {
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

pub(crate) fn run_hook(agent: &str, event: Option<&str>, home: Option<PathBuf>) -> ExitCode {
    const MAX_EVENT: u64 = 64 * 1024 * 1024;
    let kind = match agent {
        "shim" => hook::Agent::Shim,
        other => match agents::hook_protocol(other) {
            Some(protocol) => protocol,
            None => {
                eprintln!("Veilbridge: hooks for {agent:?} are not supported, so the action was blocked.");
                return ExitCode::from(2);
            }
        },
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

/// `veilbridge serve gateway`. The upstream base URLs come from the environment, so a
/// launcher can point a per-run gateway at another endpoint without a flag.
pub(crate) fn serve_gateway(home: PathBuf, port: u16) -> Result<()> {
    let upstream = |var: &str, default: &str| std::env::var(var).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| default.to_string());
    gateway::run(gateway::GatewayConfig {
        port,
        home,
        upstream_anthropic: upstream("VEILBRIDGE_GATEWAY_UPSTREAM_ANTHROPIC", "https://api.anthropic.com"),
        upstream_openai: upstream("VEILBRIDGE_GATEWAY_UPSTREAM_OPENAI", "https://api.openai.com/v1"),
        upstream_google: upstream("VEILBRIDGE_GATEWAY_UPSTREAM_GOOGLE", "https://generativelanguage.googleapis.com"),
    })
}

/// `veilbridge serve cursor-gateway`.
pub(crate) fn serve_cursor_gateway(home: PathBuf, port: u16, upstream: String) -> Result<()> {
    crate::cursor_gateway::run(crate::cursor_gateway::CursorGatewayConfig { port, home, upstream })
}

/// `veilbridge serve egress`: the allowed hosts are the policy's `egress_allow`.
pub(crate) fn serve_egress(home: PathBuf, port: u16) -> Result<()> {
    egress::run(egress::EgressConfig { port, home })
}

/// `veilbridge serve dashboard`.
pub(crate) fn serve_dashboard(home: PathBuf, port: u16, no_open: bool) -> Result<()> {
    dashboard::run(dashboard::DashboardConfig { port, home, open: !no_open })
}

/// `veilbridge serve mcp`.
pub(crate) fn serve_mcp(home: &Path) -> Result<()> {
    let socket = socket_path(home);
    let mut daemon = IpcDaemon { socket, client: None };
    let project = std::env::current_dir().context("cannot find the current folder")?;
    let session = std::env::var("VEILBRIDGE_SESSION").unwrap_or_else(|_| "mcp".into());
    let mut server = mcp::Server { daemon: &mut daemon, project, session };
    mcp::serve(std::io::stdin().lock(), std::io::stdout().lock(), &mut server)?;
    Ok(())
}

/// `veilbridge seal-exec`: seal this process, then exec.
pub(crate) fn seal_exec(home: &Path, argv: Vec<String>) -> Result<ExitCode> {
    #[cfg(unix)]
    {
        let protected = protected_files(home);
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
        let _ = (home, argv);
        bail!("sealing is only available on Unix")
    }
}

/// `veilbridge service install|uninstall|status`. `VEILBRIDGE_SERVICE_DIR` moves the
/// file and `VEILBRIDGE_SERVICE_NO_ACTIVATE=1` writes it without telling the manager.
pub(crate) fn service_command(home: &Path, action: ServiceAction) -> Result<()> {
    service::require_supported()?;
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    let activate = std::env::var("VEILBRIDGE_SERVICE_NO_ACTIVATE").ok().as_deref() != Some("1");
    match action {
        ServiceAction::Install => {
            let running = Client::connect(&socket_path(&home)).is_ok();
            for l in service::install(&exe, &home, None, activate, running)? {
                println!("{l}");
            }
        }
        ServiceAction::Uninstall => {
            for l in service::uninstall(None, activate)? {
                println!("{l}");
            }
        }
        ServiceAction::Status => {
            let (file, state) = service::status(&exe, &home, None)?;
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
    Ok(())
}

/// `veilbridge update`.
pub(crate) fn update_command() -> Result<ExitCode> {
    let code = update::update()?;
    Ok(ExitCode::from(code as u8))
}

/// `veilbridge dashboard reset-password`.
pub(crate) fn reset_password(home: &Path) -> Result<()> {
    dashboard::reset_password(home)
}
