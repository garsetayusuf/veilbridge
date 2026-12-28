//! `veilbridge` text tools: scan, sanitize, display, scrub, exec and approvals.

use std::io::IsTerminal;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use vb_ipc::{Body, Client, Outcome, SanitizeData, ScanData};

use crate::client::{approval_request_id, call};
use crate::paths::{project_name, read_input, socket_path};
/// Region groups for `scan --scope`. Only the regions the detector supports are
/// listed, so a group means "the known regions in it", not every ISO country.
fn region_groups(region: &str) -> &'static [&'static str] {
    match region {
        "US" | "CA" => &["NA"],
        "BR" | "CL" | "MX" => &["LATAM"],
        "JP" | "KR" | "CN" | "SG" | "IN" | "AU" | "TH" | "TW" | "ID" => &["APAC"],
        "DE" | "FR" | "IT" | "ES" | "NL" | "SE" | "FI" | "PL" | "BE" | "PT" => &["EU", "EEA", "EMEA"],
        "NO" => &["EEA", "EMEA"],
        _ => &["EMEA"],
    }
}

fn active_scope(scope: Option<&str>, countries: Option<&str>) -> Result<std::collections::BTreeSet<String>> {
    let groups: Vec<String> = scope
        .unwrap_or("")
        .split(',')
        .map(|g| g.trim().to_ascii_uppercase())
        .filter(|g| !g.is_empty())
        .collect();
    for g in &groups {
        if !matches!(g.as_str(), "EU" | "EEA" | "EMEA" | "APAC" | "LATAM" | "NA") {
            bail!("unknown region group {g:?}; use EU, EEA, EMEA, APAC, LATAM or NA");
        }
    }
    let mut active: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for c in countries.unwrap_or("").split(',').map(|c| c.trim().to_ascii_uppercase()).filter(|c| !c.is_empty()) {
        if c.len() != 2 || !c.chars().all(|ch| ch.is_ascii_alphabetic()) {
            bail!("{c:?} is not an ISO 3166-1 alpha-2 country code");
        }
        active.insert(c);
    }
    if !groups.is_empty() {
        const SUPPORTED: [&str; 30] = ["US", "CA", "BR", "CL", "MX", "JP", "KR", "CN", "SG", "IN", "AU", "TH", "TW", "ID", "GB", "DE", "FR", "IT", "ES", "NL", "SE", "NO", "FI", "PL", "CH", "BE", "PT", "TR", "IL", "ZA"];
        for region in SUPPORTED {
            if region_groups(region).iter().any(|g| groups.iter().any(|wanted| wanted == g)) {
                active.insert(region.to_string());
            }
        }
    }
    Ok(active)
}

/// `veilbridge scan`: find secrets, optionally filtered by region scope.
pub(crate) fn scan(home: &Path, input: String, json: bool, explain: bool, scope: Option<String>, countries: Option<String>, project: Option<String>) -> Result<ExitCode> {
    let text = read_input(&input)?;
    let mut data: ScanData = call(home, Body::Scan { project: project_name(project)?, text })?;
    if scope.is_some() || countries.is_some() {
        let active = active_scope(scope.as_deref(), countries.as_deref())?;
        // Global kinds (no region) always pass; national ones only in scope.
        data.detections.retain(|d| d.region == "--" || active.contains(&d.region));
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&data)?);
    } else if data.detections.is_empty() {
        println!("no secrets found");
    } else {
        println!("{} secret{} found:", data.detections.len(), if data.detections.len() == 1 { "" } else { "s" });
        for d in &data.detections {
            if explain {
                // Kind, offsets and rule only: a known secret's name is not a
                // rule id, so it is left out here on purpose.
                println!(
                    "  {:>8}..{:<8} {:<13} confidence {:.2}  {}{}",
                    d.start,
                    d.end,
                    d.kind,
                    d.confidence,
                    d.rule,
                    if d.report_only { " (report only)" } else { "" }
                );
            } else {
                println!("  {:>8}..{:<8} {:<13} {:<28} confidence {:.2}", d.start, d.end, d.kind, d.detail, d.confidence);
            }
        }
    }
    Ok(if data.detections.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

/// `veilbridge sanitize`: replace secrets with placeholders.
pub(crate) fn sanitize(home: &Path, input: String, project: Option<String>, session: String) -> Result<()> {
    let text = read_input(&input)?;
    let data: SanitizeData = call(home, Body::Sanitize { project: project_name(project)?, session, text })?;
    print!("{}", data.text);
    eprintln!("veilbridge: {} secret{} replaced", data.replacements.len(), if data.replacements.len() == 1 { "" } else { "s" });
    Ok(())
}

/// `veilbridge display`: restore reversible values for a display only.
pub(crate) fn display(home: &Path, input: String, project: Option<String>, session: String) -> Result<()> {
    let text = read_input(&input)?;
    let data: vb_ipc::DisplayData = call(home, Body::Display { project: project_name(project)?, session, text })?;
    print!("{}", data.text);
    if data.restored > 0 {
        eprintln!("veilbridge: {} reversible value{} shown (display-only; never returned to the agent)", data.restored, if data.restored == 1 { "" } else { "s" });
    } else {
        eprintln!("veilbridge: nothing restored (display policy is off, or the text holds no reversible aliases)");
    }
    Ok(())
}

/// `veilbridge scrub`: replace registered secret values in stored text.
pub(crate) fn scrub(home: &Path, input: String, project: Option<String>, session: String) -> Result<()> {
    let text = read_input(&input)?;
    let mut client = Client::connect(&socket_path(home))?;
    client.set_timeouts(std::time::Duration::from_secs(60))?;
    let outcome = client.call(Body::Scrub { project: project_name(project)?, session, text })?;
    let data = outcome.into_data::<vb_ipc::SanitizeData>().map_err(|(code, message)| anyhow::anyhow!("{message} ({code})"))?;
    print!("{}", data.text);
    eprintln!("veilbridge: replaced {} registered secret occurrence{} (ordinary text is left untouched)", data.replacements.len(), if data.replacements.len() == 1 { "" } else { "s" });
    Ok(())
}

/// `veilbridge exec`: run a command through the daemon's broker, waiting out a human-only approval.
pub(crate) fn exec(home: &Path, session: Option<String>, env: Vec<String>, argv: Vec<String>) -> Result<ExitCode> {
    let session = session.or_else(|| std::env::var("VEILBRIDGE_SESSION").ok()).context("no session: pass --session or run through `veilbridge run`")?;
    let mut pairs = Vec::with_capacity(env.len());
    for e in &env {
        let (k, v) = e.split_once('=').with_context(|| format!("--env {e:?} is not NAME=value"))?;
        pairs.push((k.to_string(), v.to_string()));
    }
    let cwd = std::env::current_dir().context("cannot find the current folder")?;
    let mut client = Client::connect(&socket_path(home))?;
    client.set_timeouts(std::time::Duration::from_secs(600))?;
    let project = cwd.display().to_string();
    let outcome = client.call(Body::Exec { project: project.clone(), session: session.clone(), cwd: project.clone(), argv: argv.clone(), env: pairs.clone() })?;
    let outcome = match outcome {
        Outcome::Err { code, message } if code == vb_ipc::code::APPROVAL_REQUIRED => {
            let id: u64 = approval_request_id(&message).context("the daemon asked for approval without a request id")?;
            eprintln!("veilbridge: the policy is human_only: this command needs your approval before values are restored.");
            if let Ok(list) = call::<vb_ipc::ApprovalListData>(home, Body::ApprovalList)
                && let Some(a) = list.approvals.iter().find(|a| a.id == id)
            {
                eprintln!("  command: {}", a.command);
                if !a.env.is_empty() {
                    eprintln!("  environment names: {}", a.env.join(", "));
                }
            }
            eprintln!("  approve in the dashboard Approvals page, or run: veilbridge approvals approve {id}");
            let timeout: u64 = std::env::var("VEILBRIDGE_APPROVAL_TIMEOUT_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(120);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout);
            loop {
                std::thread::sleep(std::time::Duration::from_millis(250));
                let status: vb_ipc::ApprovalData = call(home, Body::ApprovalStatus { approval_id: id })?;
                match status.status.as_str() {
                    "approved" => break,
                    "denied" | "expired" => bail!("approval request {id} was {}", status.status),
                    _ if std::time::Instant::now() >= deadline => bail!("approval request {id} timed out after {timeout}s; nothing was restored"),
                    _ => {}
                }
            }
            client.call(Body::ExecApproved { approval_id: id, project, session, cwd: cwd.display().to_string(), argv, env: pairs })?
        }
        other => other,
    };
    let data = outcome.into_data::<vb_ipc::ExecData>().map_err(|(code, message)| anyhow::anyhow!("{code} {message}"))?;
    print!("{}", data.stdout);
    eprint!("{}", data.stderr);
    Ok(ExitCode::from(data.exit_code.clamp(0, 255) as u8))
}

/// `veilbridge approvals list`.
pub(crate) fn approvals_list(home: &Path) -> Result<()> {
    let list: vb_ipc::ApprovalListData = call(home, Body::ApprovalList)?;
    if list.approvals.is_empty() {
        println!("no approval requests");
    } else {
        for a in list.approvals {
            println!("{}  {:<8}  {}  (session {})", a.id, a.status, a.command, a.session);
            if !a.env.is_empty() {
                println!("    environment names: {}", a.env.join(", "));
            }
            if a.status == "pending" {
                println!("    approve: veilbridge approvals approve {}   deny: veilbridge approvals deny {}", a.id, a.id);
            }
        }
    }
    Ok(())
}

/// `veilbridge approvals approve`: only the human at a terminal, with the daemon's key.
pub(crate) fn approvals_approve(home: &Path, id: u64) -> Result<()> {
    // Approving restores a secret, so it must be the human's act: a terminal (the
    // agent has none) and the daemon's sealed key. The dashboard is the other way.
    if !std::io::stdin().is_terminal() {
        bail!("approving needs an interactive terminal: run it yourself in one, or use the dashboard's Approvals page");
    }
    let capability = std::fs::read_to_string(home.join(vb_core::APPROVAL_KEY_FILE)).context("the daemon's approval key is missing; is the daemon running?")?;
    let d: vb_ipc::ApprovalData = call(home, Body::ApprovalDecide { approval_id: id, approve: true, capability: capability.trim().to_string() })?;
    println!("approval request {} is {}", d.id, d.status);
    Ok(())
}

/// `veilbridge approvals deny`: restores nothing, so no terminal or key is needed.
pub(crate) fn approvals_deny(home: &Path, id: u64) -> Result<()> {
    let d: vb_ipc::ApprovalData = call(home, Body::ApprovalDecide { approval_id: id, approve: false, capability: String::new() })?;
    println!("approval request {} is {}", d.id, d.status);
    Ok(())
}
