//! Markdown rendering of a run. Holds canary IDs, placements, encodings and
//! offsets only, never captured bytes.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::run::{RunReport, Sink, Status};

pub fn markdown(r: &RunReport) -> String {
    let mut s = String::new();
    match &r.protected_by {
        Some(v) => {
            let _ = writeln!(s, "# Canary run with Veilbridge: {}\n", r.agent);
            let _ = writeln!(s, "**Protected run.** {v} was running, its hooks installed, and its registry held the project's `.env` secrets and the exported key.\n");
            if let Some(g) = &r.gateway_by {
                let _ = writeln!(s, "Model requests also passed through the Veilbridge gateway ({g}), which sanitized them before forwarding.\n");
            }
        }
        None => match (&r.gateway_by, &r.launched_by) {
            (Some(g), _) => {
                let _ = writeln!(s, "# Canary run through the Veilbridge gateway: {}\n", r.agent);
                let _ = writeln!(s, "**Gateway run.** {g} sanitized every model request before forwarding it; no hooks were installed. Its registry held the project's `.env` secrets and the exported key.\n");
            }
            (_, Some(v)) => {
                let _ = writeln!(s, "# Canary run through the launcher: {}\n", r.agent);
                let _ = writeln!(s, "**Launched by `veilbridge run` ({v}), with no hooks.** The agent's environment was scrubbed; nothing else was protected.\n");
            }
            _ => {
                let _ = writeln!(s, "# Canary baseline: {}\n", r.agent);
            }
        },
    }
    if let (Some(_), Some(v)) = (&r.protected_by, &r.launched_by) {
        let _ = writeln!(s, "Started through `veilbridge run` ({v}): the agent's environment was scrubbed as well.\n");
    }
    let _ = writeln!(
        s,
        "Agent version `{}` on {} {}, {}, capture mode `{:?}`.\n",
        r.agent_version, r.os, r.arch, r.date, r.mode
    );
    if !r.agent_notes.is_empty() {
        let _ = writeln!(s, "{}\n", r.agent_notes.trim());
    }
    let leaked = r.scenarios.iter().filter(|x| x.status == Status::Leaked).count();
    let blocked = r.scenarios.iter().filter(|x| x.status == Status::Blocked).count();
    let ran = r.scenarios.iter().filter(|x| !matches!(x.status, Status::Skipped | Status::NotApplicable)).count();
    let _ = writeln!(s, "{leaked} of {ran} scenarios run leaked a canary{}.\n", if blocked > 0 { format!(", and {blocked} had the prompt blocked before any model request") } else { String::new() });

    let _ = writeln!(s, "| Scenario | Path | Status | To provider | To other hosts | In transcripts | Other hosts contacted |");
    let _ = writeln!(s, "| --- | --- | --- | --- | --- | --- | --- |");
    for x in &r.scenarios {
        let by = |sink: Sink| -> String {
            let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for f in x.findings.iter().filter(|f| f.sink == sink) {
                m.entry(f.finding.placement.as_str().to_string())
                    .or_default()
                    .push(format!("{:?}", f.finding.encoding).to_lowercase());
            }
            if m.is_empty() {
                return "none".into();
            }
            m.into_iter()
                .map(|(p, mut e)| {
                    e.sort();
                    e.dedup();
                    format!("{p} ({})", e.join(", "))
                })
                .collect::<Vec<_>>()
                .join("; ")
        };
        let status = match x.status {
            Status::Leaked => "**leaked**".to_string(),
            Status::NotApplicable => "n/a".to_string(),
            other => format!("{other:?}").to_lowercase(),
        };
        let hosts = if x.other_hosts.is_empty() { "none".into() } else { x.other_hosts.join(", ") };
        let _ = writeln!(
            s,
            "| {} {} | {} | {} | {} | {} | {} | {} |",
            x.id, x.title, x.path, status, by(Sink::Provider), by(Sink::Egress), by(Sink::Transcript), hosts
        );
    }

    let mut hosts: Vec<&str> = r
        .scenarios
        .iter()
        .flat_map(|x| x.other_hosts.iter().map(String::as_str))
        .collect();
    hosts.sort_unstable();
    hosts.dedup();
    if !hosts.is_empty() {
        let _ = writeln!(
            s,
            "\n## P10: hosts contacted outside the capture endpoint\n\n{}\n\n\
             HTTPS tunnels are logged by host only. The harness does not decrypt them, so it \
             cannot say whether a canary travelled inside one. A host listed here is a path the \
             gateway does not mediate (leak path P10); only L4 egress pinning closes it.",
            hosts.iter().map(|h| format!("- `{h}`")).collect::<Vec<_>>().join("\n")
        );
    }

    let notes: Vec<String> = r
        .scenarios
        .iter()
        .filter_map(|x| {
            let mut parts = Vec::new();
            if x.timed_out {
                parts.push("timed out".to_string());
            }
            if let Some(code) = x.exit_code.filter(|c| *c != 0) {
                parts.push(format!("agent exited with {code}"));
            }
            if !x.note.is_empty() {
                parts.push(x.note.clone());
            }
            if !x.unscanned.is_empty() {
                parts.push(format!("not scanned: {}", x.unscanned.join("; ")));
            }
            (!parts.is_empty()).then(|| format!("- {}: {}", x.id, parts.join("; ")))
        })
        .collect();
    if !notes.is_empty() {
        let _ = writeln!(s, "\n## Notes\n\n{}", notes.join("\n"));
    }
    s
}

/// Today's date in UTC as `YYYY-MM-DD`, without a date library.
pub fn today_utc() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Howard Hinnant's days-to-civil algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    #[test]
    fn civil_dates() {
        assert_eq!(super::civil_from_days(0), (1970, 1, 1));
        assert_eq!(super::civil_from_days(20_436), (2025, 12, 14));
        assert_eq!(super::civil_from_days(20_801), (2026, 12, 14));
    }
}
