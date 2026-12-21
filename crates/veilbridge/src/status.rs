//! `veilbridge status`: a fast, read-only snapshot of the daemon, the boot service, the
//! dashboard, recent refusals and every agent's hooks.
//!
//! It never starts, stops or repairs anything, and it never checks for updates: `doctor`
//! is the diagnose-and-fix command. The only probe is a local TCP connect to the
//! dashboard's default port; a per-run dashboard on another port is not detectable.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde_json::json;
use vb_ipc::{Body, Client, IpcError, StatusData};

use crate::agents;

/// The port `veilbridge serve dashboard` listens on unless told otherwise.
const DASHBOARD_PORT: u16 = 8666;
/// Hard limit for one agent's hook check: Codex's trust query starts a process.
const AGENT_CHECK: Duration = Duration::from_secs(2);
const DAY: u64 = 24 * 60 * 60;

struct ServiceRow {
    installed: bool,
    active: Option<bool>,
}

struct AgentRow {
    id: &'static str,
    /// protected, withheld, not installed or unknown.
    hooks: &'static str,
    /// user-level, system-wide, or none when no hooks are installed.
    scope: Option<&'static str>,
}

struct Refusals {
    total: u64,
    by_kind: BTreeMap<String, u64>,
}

struct Snapshot {
    home: PathBuf,
    daemon: Option<StatusData>,
    service: ServiceRow,
    dashboard: bool,
    refusals: Option<Refusals>,
    agents: Vec<AgentRow>,
}

pub fn run(home: &Path, as_json: bool) -> Result<ExitCode> {
    let snapshot = gather(home)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&to_json(&snapshot))?);
    } else {
        print!("{}", render(&snapshot));
    }
    // Unchanged: 0 when the daemon answers, 2 when it does not.
    // 1, not 2: the snapshot was printed, so it worked and found something (the daemon is down).
    Ok(if snapshot.daemon.is_some() { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

fn gather(home: &Path) -> Result<Snapshot> {
    let daemon = match Client::connect(&crate::socket_path(home)) {
        Ok(mut client) => match client.call(Body::Status) {
            Ok(outcome) => Some(outcome.into_data::<StatusData>().map_err(|(code, message)| anyhow::anyhow!("{code} {message}"))?),
            Err(_) => None,
        },
        Err(IpcError::DaemonNotRunning(_)) => None,
        Err(e) => return Err(e.into()),
    };
    let exe = std::env::current_exe().context("cannot find this program's own path")?;
    let (_, state) = crate::service::status(&exe, home, None).unwrap_or((PathBuf::new(), None));
    let service = ServiceRow { installed: state.is_some(), active: if state.is_some() { crate::service::active() } else { None } };
    let dashboard = std::net::TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], DASHBOARD_PORT)), Duration::from_millis(150)).is_ok();
    let refusals = refusals(home);
    let agents = agent_rows();
    Ok(Snapshot { home: home.to_path_buf(), daemon, service, dashboard, refusals, agents })
}

/// The last 24 hours of denials.log, counted by kind. Kinds and numbers only: a reason
/// (which can hold a matched value) is never read out.
fn refusals(home: &Path) -> Option<Refusals> {
    let text = std::fs::read_to_string(home.join("denials.log")).ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut by_kind: BTreeMap<String, u64> = BTreeMap::new();
    for line in text.lines() {
        let mut fields = line.splitn(4, ' ');
        let (Some(when), Some(_agent), Some(event)) = (fields.next(), fields.next(), fields.next()) else { continue };
        let Ok(when) = when.parse::<u64>() else { continue };
        if now.saturating_sub(when) > DAY {
            continue;
        }
        *by_kind.entry(refusal_kind(event)).or_default() += 1;
    }
    Some(Refusals { total: by_kind.values().sum(), by_kind })
}

fn refusal_kind(event: &str) -> String {
    let event = event.to_ascii_lowercase();
    if event.contains("prompt") || event.contains("submit") {
        "prompt".into()
    } else if event.contains("tool") || event.contains("command") || event.contains("exec") {
        "tool call".into()
    } else {
        event
    }
}

fn agent_rows() -> Vec<AgentRow> {
    agents::AGENTS.iter().map(|agent| agent_row(agent)).collect()
}

fn agent_row(agent: &'static str) -> AgentRow {
    #[cfg(unix)]
    {
        let program = crate::launch::target(agent).program;
        if agent == "codex" && crate::doctor::which(&program).is_none() {
            // The trust query starts the real binary; without it the state is unknown.
            return AgentRow { id: agent, hooks: "unknown", scope: None };
        }
        let Ok(where_) = crate::where_for(agent, None, None, PathBuf::from("/opt/veilbridge/managed")) else {
            return AgentRow { id: agent, hooks: "unknown", scope: None };
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::integrity::check(agent, &where_));
        });
        let Ok(verdict) = rx.recv_timeout(AGENT_CHECK) else {
            return AgentRow { id: agent, hooks: "unknown", scope: None };
        };
        let scope = match verdict.layer {
            Some(crate::integrity::Layer::Managed) => Some("system-wide"),
            Some(crate::integrity::Layer::User) => Some("user-level"),
            None => None,
        };
        let hooks = match (scope, verdict.ok()) {
            (Some(_), true) => "protected",
            (Some(_), false) => "withheld",
            (None, _) => "not installed",
        };
        AgentRow { id: agent, hooks, scope }
    }
    #[cfg(not(unix))]
    {
        AgentRow { id: agent, hooks: "unknown", scope: None }
    }
}

fn uptime(secs: u64) -> String {
    match secs {
        s if s >= 86_400 => format!("{}d {}h", s / 86_400, (s % 86_400) / 3_600),
        s if s >= 3_600 => format!("{}h {}m", s / 3_600, (s % 3_600) / 60),
        s if s >= 60 => format!("{}m {}s", s / 60, s % 60),
        s => format!("{s}s"),
    }
}

fn short_home(home: &Path) -> String {
    if let Some(user) = std::env::var_os("HOME")
        && let Ok(rest) = home.strip_prefix(&user)
    {
        return format!("~/{}", rest.display());
    }
    home.display().to_string()
}

fn render(s: &Snapshot) -> String {
    let mut out = String::new();
    out.push_str(&format!("veilbridge {}    home {}\n\n", env!("CARGO_PKG_VERSION"), short_home(&s.home)));
    let mut row = |label: &str, value: String| out.push_str(&format!("{label:<12}{value}\n"));
    match &s.daemon {
        Some(d) => row("Daemon", format!("running · up {}", uptime(d.uptime_secs))),
        None => row("Daemon", "offline · veilbridge serve daemon (or veilbridge service install)".into()),
    }
    row(
        "Service",
        match (s.service.installed, s.service.active) {
            (false, _) => "not installed · veilbridge service install".into(),
            (true, Some(true)) => "installed · starts at login".into(),
            (true, Some(false)) => "installed · inactive".into(),
            (true, None) => "installed · state unknown".into(),
        },
    );
    row("Dashboard", if s.dashboard { format!("listening · http://127.0.0.1:{DASHBOARD_PORT}") } else { format!("not detected on port {DASHBOARD_PORT}") });
    match &s.daemon {
        Some(d) => {
            row("Vault", format!("{} secrets · {} tokens", d.secrets, d.tokens));
            row("Sessions", d.sessions.map(|n| format!("{n} active")).unwrap_or_else(|| "-".into()));
            let mode = d.policy_mode.as_deref().unwrap_or("unknown");
            let strict = d.policy_strict.as_deref().unwrap_or("unknown");
            let errors = match d.policy_errors {
                Some(0) => "no errors".to_string(),
                Some(_) => "errors (failing closed)".to_string(),
                None => "errors unknown".to_string(),
            };
            row("Policy", format!("mode {mode} · strict {strict} · {errors}"));
            row("Approvals", d.approvals_pending.map(|n| format!("{n} pending")).unwrap_or_else(|| "-".into()));
            // Counts per rule id only: a report-only hit is never acted on.
            let report = match &d.report_only {
                Some(m) if !m.is_empty() => m.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", "),
                Some(_) => "none".into(),
                None => "-".into(),
            };
            row("Report-only", report);
        }
        None => {
            for label in ["Vault", "Sessions", "Approvals", "Report-only"] {
                row(label, "-".into());
            }
            row("Policy", "unknown".into());
        }
    }
    match &s.refusals {
        Some(r) if r.total == 0 => row("Refusals", "0 in the last 24h".into()),
        Some(r) => {
            let kinds: Vec<String> = r.by_kind.iter().map(|(k, n)| format!("{k} {n}")).collect();
            row("Refusals", format!("{} in the last 24h ({})", r.total, kinds.join(", ")));
        }
        None => row("Refusals", "-".into()),
    }
    out.push_str("\nAgents      hooks          scope\n");
    for a in &s.agents {
        out.push_str(&format!("  {:<14}{:<15}{}\n", a.id, a.hooks, a.scope.unwrap_or("")));
    }
    let unhealthy = s.daemon.is_none() || s.daemon.as_ref().and_then(|d| d.policy_errors).unwrap_or(0) > 0 || s.agents.iter().any(|a| matches!(a.hooks, "withheld" | "unknown"));
    if unhealthy {
        out.push_str("\nSomething wrong? Run: veilbridge doctor\n");
    }
    out
}

fn to_json(s: &Snapshot) -> serde_json::Value {
    json!({
        "schema": 1,
        "version": env!("CARGO_PKG_VERSION"),
        "home": s.home.display().to_string(),
        "daemon": match &s.daemon {
            Some(d) => json!({
                "state": "running",
                "version": d.version,
                "uptime_secs": d.uptime_secs,
                "sessions": d.sessions,
                "policy": { "mode": d.policy_mode, "strict": d.policy_strict, "errors": d.policy_errors },
                "approvals_pending": d.approvals_pending,
                "report_only": d.report_only,
                "secrets": d.secrets,
                "tokens": d.tokens,
            }),
            None => json!({ "state": "offline" }),
        },
        "service": {
            "state": if s.service.installed { "installed" } else { "not installed" },
            "active": s.service.active,
        },
        "dashboard": {
            "state": if s.dashboard { "listening" } else { "not detected" },
            "url": s.dashboard.then(|| format!("http://127.0.0.1:{DASHBOARD_PORT}")),
            "port": DASHBOARD_PORT,
        },
        "refusals": s.refusals.as_ref().map(|r| json!({ "last_24h": r.total, "by_kind": r.by_kind })),
        "agents": s.agents.iter().map(|a| json!({ "id": a.id, "hooks": a.hooks, "scope": a.scope })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_daemons_status_reply_still_renders() {
        // The new fields are optional on the wire: an old daemon sends none of them.
        let old = r#"{"version":"0.6.0","uptime_secs":3,"secrets":1,"tokens":2,"requests":3,
            "requests_failed":0,"latency_ms_p50":1,"latency_ms_p99":2,"memory_rss_bytes":0,
            "projects":1,"vault_bytes":10}"#;
        let data: StatusData = serde_json::from_str(old).unwrap();
        assert_eq!((data.sessions, &data.policy_mode, &data.policy_strict, data.policy_errors, data.approvals_pending), (None, &None, &None, None, None));
        let snapshot = Snapshot {
            home: PathBuf::from("/home/u/.veilbridge"),
            daemon: Some(data),
            service: ServiceRow { installed: false, active: None },
            dashboard: false,
            refusals: None,
            agents: vec![],
        };
        let text = render(&snapshot);
        assert!(text.contains("Sessions    -") && text.contains("mode unknown") && text.contains("Approvals   -"), "{text}");
        assert!(text.contains("Refusals    -"), "{text}");
    }

    #[test]
    fn an_offline_snapshot_keeps_the_cli_side_rows() {
        let snapshot = Snapshot {
            home: PathBuf::from("/home/u/.veilbridge"),
            daemon: None,
            service: ServiceRow { installed: true, active: Some(false) },
            dashboard: false,
            refusals: Some(Refusals { total: 0, by_kind: BTreeMap::new() }),
            agents: vec![AgentRow { id: "codex", hooks: "unknown", scope: None }],
        };
        let text = render(&snapshot);
        assert!(text.contains("offline · veilbridge serve daemon"), "{text}");
        assert!(text.contains("Service     installed · inactive"), "{text}");
        assert!(text.contains("Dashboard   not detected on port 8666"), "{text}");
        assert!(text.contains("Vault       -") && text.contains("Policy      unknown"), "{text}");
        assert!(text.contains("Refusals    0 in the last 24h"), "{text}");
        assert!(text.contains("veilbridge doctor"), "{text}");
    }

    #[test]
    fn refusal_kinds_are_grouped_and_never_carry_a_reason() {
        assert_eq!(refusal_kind("PreToolUse"), "tool call");
        assert_eq!(refusal_kind("UserPromptSubmit"), "prompt");
        assert_eq!(refusal_kind("beforeSubmitPrompt"), "prompt");
        assert_eq!(refusal_kind("SessionStart"), "sessionstart");
    }

    #[test]
    fn uptime_is_short_and_readable() {
        assert_eq!(uptime(0), "0s");
        assert_eq!(uptime(65), "1m 5s");
        assert_eq!(uptime(3 * 3600 + 12 * 60), "3h 12m");
        assert_eq!(uptime(86_400 + 2 * 3600), "1d 2h");
    }
}
