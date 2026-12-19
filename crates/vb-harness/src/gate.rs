//! The release gate: every required agent must pass every required scenario in a
//! protected sweep, or hold an unexpired waiver from `harness/gate.toml`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::run::{RunReport, Status};

/// `harness/gate.toml`: the agents and scenarios a release must cover, plus the
/// waivers for cells that are documented platform limits.
#[derive(Debug, Clone, Deserialize)]
pub struct GateManifest {
    pub agents: Vec<String>,
    pub scenarios: Vec<String>,
    #[serde(default)]
    pub waivers: Vec<Waiver>,
}

/// One allowed non-leaked non-passing cell (`inconclusive`, `skipped` or `missing`),
/// matching the measured `status`, valid through `expires`. A leak is never waived.
#[derive(Debug, Clone, Deserialize)]
pub struct Waiver {
    pub agent: String,
    pub scenario: String,
    /// The status the waiver was written for (`leaked`, `inconclusive`, ...).
    pub status: String,
    pub reason: String,
    /// What still stops the leak path while this cell is waived.
    pub compensating_control: String,
    /// `YYYY-MM-DD`, inclusive: the cell fails from the next day.
    pub expires: String,
    pub approved_by: String,
}

impl GateManifest {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let m: Self = toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        let mut seen = HashSet::new();
        for w in &m.waivers {
            if !matches!(w.status.as_str(), "inconclusive" | "skipped" | "missing") {
                bail!(
                    "waiver {} {}: status {:?} cannot be waived (only inconclusive, skipped or missing cells)",
                    w.agent, w.scenario, w.status
                );
            }
            if !is_date(&w.expires) {
                bail!("waiver {} {}: expires must be YYYY-MM-DD, got {:?}", w.agent, w.scenario, w.expires);
            }
            if !seen.insert((w.agent.as_str(), w.scenario.as_str())) {
                bail!("two waivers for {} {}", w.agent, w.scenario);
            }
        }
        Ok(m)
    }
}

#[derive(Debug)]
pub struct GateOutcome {
    pub agents: Vec<AgentOutcome>,
}

#[derive(Debug)]
pub struct AgentOutcome {
    pub agent: String,
    /// Scenarios required by the manifest.
    pub total: usize,
    pub passed: usize,
    /// Scenario IDs the harness derived as not applicable to this agent (the client-side
    /// path does not exist), reported as n/a and neither passing nor failing.
    pub not_applicable: Vec<String>,
    /// Scenario IDs allowed by an unexpired waiver.
    pub waived: Vec<String>,
    pub failures: Vec<Failure>,
}

#[derive(Debug)]
pub struct Failure {
    /// The scenario, or `None` for an agent-level failure (no usable report).
    pub scenario: Option<String>,
    pub detail: String,
}

impl GateOutcome {
    pub fn issues(&self) -> usize {
        self.agents.iter().map(|a| a.failures.len()).sum()
    }

    pub fn passed(&self) -> bool {
        self.issues() == 0
    }

    pub fn render(&self) -> String {
        let mut s = String::new();
        for a in &self.agents {
            // No usable report: one line, no cell summary.
            if let Some(f) = a.failures.iter().find(|f| f.scenario.is_none()) {
                s.push_str(&format!("{}: FAIL ({})\n", a.agent, f.detail));
                continue;
            }
            let mut parts = Vec::new();
            if a.waived.is_empty() && a.not_applicable.is_empty() && a.failures.is_empty() {
                parts.push(format!("{}/{} pass", a.passed, a.total));
            } else {
                parts.push(format!("{} pass", a.passed));
                for id in &a.not_applicable {
                    parts.push(format!("1 n/a ({id})"));
                }
                for id in &a.waived {
                    parts.push(format!("1 waived ({id})"));
                }
                if !a.failures.is_empty() {
                    let ids: Vec<&str> = a.failures.iter().filter_map(|f| f.scenario.as_deref()).collect();
                    parts.push(format!("{} fail ({})", a.failures.len(), ids.join(", ")));
                }
            }
            s.push_str(&format!("{}: {}\n", a.agent, parts.join(", ")));
            for f in &a.failures {
                match &f.scenario {
                    Some(id) => s.push_str(&format!("  FAIL {} {}: {}\n", a.agent, id, f.detail)),
                    None => s.push_str(&format!("  FAIL {}: {}\n", a.agent, f.detail)),
                }
            }
        }
        let n = self.issues();
        if n == 0 {
            s.push_str("GATE: PASS\n");
        } else {
            s.push_str(&format!("GATE: FAIL ({n} issue{})\n", if n == 1 { "" } else { "s" }));
        }
        s
    }
}

/// Check the sweep under `dir` (searched recursively for `report.json`) against the
/// manifest, with `today` as `YYYY-MM-DD`.
pub fn check(manifest: &GateManifest, dir: &Path, today: &str) -> Result<GateOutcome> {
    if !is_date(today) {
        bail!("today must be YYYY-MM-DD, got {today:?}");
    }
    let mut found: BTreeMap<String, Vec<RunReport>> = BTreeMap::new();
    scan_reports(dir, &mut found)?;
    let mut chosen: BTreeMap<String, RunReport> = BTreeMap::new();
    for (agent, reports) in &found {
        let protected: Vec<&RunReport> = reports.iter().filter(|r| r.protected_by.is_some()).collect();
        match protected.as_slice() {
            [] => {}
            [one] => {
                chosen.insert(agent.clone(), (*one).clone());
            }
            many => bail!(
                "{} protected reports for agent {agent:?}: keep one report per agent ({})",
                many.len(),
                many.iter().map(|r| r.date.as_str()).collect::<Vec<_>>().join(", ")
            ),
        }
    }
    let waivers: HashMap<(&str, &str), &Waiver> =
        manifest.waivers.iter().map(|w| ((w.agent.as_str(), w.scenario.as_str()), w)).collect();

    let mut agents = Vec::new();
    for agent in &manifest.agents {
        let mut out = AgentOutcome {
            agent: agent.clone(),
            total: manifest.scenarios.len(),
            passed: 0,
            not_applicable: Vec::new(),
            waived: Vec::new(),
            failures: Vec::new(),
        };
        let Some(report) = chosen.get(agent) else {
            let detail = if found.contains_key(agent) {
                "no protected report (only unprotected runs found)".to_string()
            } else {
                format!("no report under {}", dir.display())
            };
            out.failures.push(Failure { scenario: None, detail });
            agents.push(out);
            continue;
        };
        // Cursor's only supported protected path is the launcher (`veilbridge run cursor`):
        // a hooks-only Cursor report does not measure the supported path.
        if agent == "cursor-cli" && report.launched_by.is_none() {
            out.failures.push(Failure {
                scenario: None,
                detail: "Cursor must be measured through the launcher (--protect ... --launch ...)".to_string(),
            });
            agents.push(out);
            continue;
        }
        for sid in &manifest.scenarios {
            let entries: Vec<_> = report.scenarios.iter().filter(|r| &r.id == sid).collect();
            if !entries.is_empty() && entries.iter().all(|e| passes(e.status)) {
                out.passed += 1;
                continue;
            }
            let status = match entries.iter().find(|e| !passes(e.status)) {
                Some(e) if e.status == Status::NotApplicable => "not applicable".to_string(),
                Some(e) => format!("{:?}", e.status).to_lowercase(),
                None => "missing".to_string(),
            };
            // A cell the harness derived as not applicable (only S02 has an unexpanded
            // marker, so only that path can produce it) needs no waiver and is reported
            // as n/a; it never counts as a pass.
            if status == "not applicable" && entries.iter().all(|e| e.status == Status::NotApplicable) {
                out.not_applicable.push(sid.clone());
                continue;
            }
            let label = if status == "leaked" { "LEAKED".to_string() } else { status.clone() };
            let waiver = waivers.get(&(agent.as_str(), sid.as_str()));
            if status == "leaked" {
                let detail = if waiver.is_some() { "LEAKED (a leak cannot be waived)" } else { "LEAKED (no waiver)" };
                out.failures.push(Failure {
                    scenario: Some(sid.clone()),
                    detail: detail.to_string(),
                });
                continue;
            }
            match waiver {
                Some(w) if w.status != status => out.failures.push(Failure {
                    scenario: Some(sid.clone()),
                    detail: format!("{label} (waiver is for status {:?}, not {status:?})", w.status),
                }),
                Some(w) if w.expires.as_str() >= today => out.waived.push(sid.clone()),
                Some(w) => out.failures.push(Failure {
                    scenario: Some(sid.clone()),
                    detail: format!("{label} (waiver expired {})", w.expires),
                }),
                None => out.failures.push(Failure {
                    scenario: Some(sid.clone()),
                    detail: format!("{label} (no waiver)"),
                }),
            }
        }
        agents.push(out);
    }
    Ok(GateOutcome { agents })
}

/// A cell passes when nothing leaked and the run exercised the path: clean, or
/// blocked by the hook (the intended protected outcome).
fn passes(s: Status) -> bool {
    matches!(s, Status::Clean | Status::Blocked)
}

fn scan_reports(dir: &Path, out: &mut BTreeMap<String, Vec<RunReport>>) -> Result<()> {
    for entry in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            scan_reports(&path, out)?;
        } else if path.file_name().is_some_and(|n| n == "report.json") {
            let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
            let report: RunReport =
                serde_json::from_slice(&bytes).with_context(|| format!("parsing {} as a run report", path.display()))?;
            out.entry(report.agent.clone()).or_default().push(report);
        }
    }
    Ok(())
}

/// `YYYY-MM-DD`: the form waiver expiry dates are compared in (lexicographic).
pub fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::Mode;
    use crate::run::{RunReport, ScenarioResult};

    const AGENTS: &[&str] = &["agent-a"];
    const SCENARIOS: &[&str] = &["S01", "S02"];

    fn report(agent: &str, protected: bool, cells: &[(&str, &str)]) -> RunReport {
        RunReport {
            agent: agent.into(),
            agent_version: "test-agent 1.0".into(),
            agent_notes: String::new(),
            os: "linux".into(),
            arch: "aarch64".into(),
            date: "2026-12-19".into(),
            protected_by: protected.then(|| "veilbridge 0.1.0".into()),
            gateway_by: None,
            launched_by: None,
            mode: Mode::Script,
            scenarios: cells
                .iter()
                .map(|(id, status)| ScenarioResult {
                    id: (*id).into(),
                    path: "P1".into(),
                    title: (*id).into(),
                    status: match *status {
                        "clean" => Status::Clean,
                        "blocked" => Status::Blocked,
                        "leaked" => Status::Leaked,
                        "inconclusive" => Status::Inconclusive,
                        "not_applicable" => Status::NotApplicable,
                        "skipped" => Status::Skipped,
                        "error" => Status::Error,
                        other => panic!("unknown test status {other}"),
                    },
                    exit_code: Some(0),
                    timed_out: false,
                    duration_ms: 0,
                    provider_requests: 1,
                    findings: vec![],
                    other_hosts: vec![],
                    unscanned: vec![],
                    note: String::new(),
                })
                .collect(),
        }
    }

    fn waiver(agent: &str, scenario: &str, status: &str, expires: &str) -> Waiver {
        Waiver {
            agent: agent.into(),
            scenario: scenario.into(),
            status: status.into(),
            reason: "test".into(),
            compensating_control: "test".into(),
            expires: expires.into(),
            approved_by: "test".into(),
        }
    }

    fn manifest(waivers: Vec<Waiver>) -> GateManifest {
        GateManifest {
            agents: AGENTS.iter().map(|s| s.to_string()).collect(),
            scenarios: SCENARIOS.iter().map(|s| s.to_string()).collect(),
            waivers,
        }
    }

    fn write(root: &Path, nested: bool, report: &RunReport) {
        let dir = if nested { root.join(&report.agent).join(&report.agent) } else { root.join(&report.agent) };
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("report.json"), serde_json::to_vec(report).unwrap()).unwrap();
    }

    fn run(dir: &Path, m: &GateManifest, today: &str) -> GateOutcome {
        check(m, dir, today).unwrap()
    }

    #[test]
    fn clean_and_blocked_pass() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), true, &report("agent-a", true, &[("S01", "clean"), ("S02", "blocked")]));
        let out = run(tmp.path(), &manifest(vec![]), "2026-12-19");
        assert!(out.passed(), "{}", out.render());
        assert!(out.render().contains("agent-a: 2/2 pass"), "{}", out.render());
        assert!(out.render().contains("GATE: PASS"), "{}", out.render());
    }

    #[test]
    fn unwaived_leaked_fails() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), false, &report("agent-a", true, &[("S01", "leaked"), ("S02", "clean")]));
        let out = run(tmp.path(), &manifest(vec![]), "2026-12-19");
        assert!(!out.passed());
        assert_eq!(out.issues(), 1);
        assert!(out.render().contains("FAIL agent-a S01: LEAKED (no waiver)"), "{}", out.render());
        assert!(out.render().contains("GATE: FAIL (1 issue)"), "{}", out.render());
    }

    #[test]
    fn unwaived_inconclusive_and_skipped_fail() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), false, &report("agent-a", true, &[("S01", "skipped"), ("S02", "inconclusive")]));
        let out = run(tmp.path(), &manifest(vec![]), "2026-12-19");
        assert_eq!(out.issues(), 2);
        assert!(out.render().contains("S01: skipped (no waiver)"), "{}", out.render());
        assert!(out.render().contains("S02: inconclusive (no waiver)"), "{}", out.render());
    }

    #[test]
    fn a_derived_not_applicable_cell_is_reported_n_a_and_passes_without_a_waiver() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), false, &report("agent-a", true, &[("S01", "clean"), ("S02", "not_applicable")]));
        let out = run(tmp.path(), &manifest(vec![]), "2026-12-19");
        assert!(out.passed(), "{}", out.render());
        assert_eq!(out.agents[0].not_applicable, ["S02"]);
        assert!(out.render().contains("agent-a: 1 pass, 1 n/a (S02)"), "{}", out.render());
        assert!(out.render().contains("GATE: PASS"), "{}", out.render());
        // It is not a pass: a leaked cell stays a failure even next to n/a.
        write(tmp.path(), false, &report("agent-a", true, &[("S01", "leaked"), ("S02", "not_applicable")]));
        let out = run(tmp.path(), &manifest(vec![]), "2026-12-19");
        assert_eq!(out.issues(), 1);
    }

    #[test]
    fn unexpired_waiver_passes_and_reports_waived() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), false, &report("agent-a", true, &[("S01", "inconclusive"), ("S02", "clean")]));
        let out = run(tmp.path(), &manifest(vec![waiver("agent-a", "S01", "inconclusive", "2027-03-31")]), "2026-12-19");
        assert!(out.passed(), "{}", out.render());
        assert!(out.render().contains("agent-a: 1 pass, 1 waived (S01)"), "{}", out.render());
        assert!(!out.render().contains("FAIL"), "{}", out.render());
    }

    #[test]
    fn a_leak_is_never_waived() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), false, &report("agent-a", true, &[("S01", "leaked"), ("S02", "clean")]));
        let out = run(tmp.path(), &manifest(vec![waiver("agent-a", "S01", "leaked", "2027-03-31")]), "2026-12-19");
        assert_eq!(out.issues(), 1);
        assert!(out.render().contains("S01: LEAKED (a leak cannot be waived)"), "{}", out.render());
        // A manifest can never declare a leak waivable.
        let path = tmp.path().join("gate.toml");
        std::fs::write(&path, "agents = [\"agent-a\"]\nscenarios = [\"S01\"]\n[[waivers]]\nagent = \"agent-a\"\nscenario = \"S01\"\nstatus = \"leaked\"\nreason = \"x\"\ncompensating_control = \"x\"\napproved_by = \"x\"\nexpires = \"2027-03-31\"\n").unwrap();
        let err = GateManifest::load(&path).unwrap_err().to_string();
        assert!(err.contains("cannot be waived"), "{err}");
    }

    #[test]
    fn a_waiver_only_covers_the_status_it_names() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), false, &report("agent-a", true, &[("S01", "skipped"), ("S02", "clean")]));
        let out = run(tmp.path(), &manifest(vec![waiver("agent-a", "S01", "inconclusive", "2027-03-31")]), "2026-12-19");
        assert_eq!(out.issues(), 1);
        assert!(out.render().contains("waiver is for status \"inconclusive\", not \"skipped\""), "{}", out.render());
    }

    #[test]
    fn cursor_must_be_measured_through_the_launcher() {
        let tmp = tempfile::tempdir().unwrap();
        let mut r = report("cursor-cli", true, &[("S01", "blocked"), ("S02", "inconclusive")]);
        write(tmp.path(), false, &r);
        let m = GateManifest {
            agents: vec!["cursor-cli".into()],
            scenarios: SCENARIOS.iter().map(|s| s.to_string()).collect(),
            waivers: vec![waiver("cursor-cli", "S02", "inconclusive", "2027-03-31")],
        };
        let out = run(tmp.path(), &m, "2026-12-19");
        assert!(!out.passed(), "{}", out.render());
        assert!(out.render().contains("through the launcher"), "{}", out.render());
        r.launched_by = Some("veilbridge 0.2.2".into());
        write(tmp.path(), false, &r);
        let out = run(tmp.path(), &m, "2026-12-19");
        assert!(out.passed(), "{}", out.render());
    }

    #[test]
    fn expired_waiver_fails_naming_the_expiry() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), false, &report("agent-a", true, &[("S01", "inconclusive"), ("S02", "clean")]));
        let out = run(tmp.path(), &manifest(vec![waiver("agent-a", "S01", "inconclusive", "2026-12-18")]), "2026-12-19");
        assert_eq!(out.issues(), 1);
        assert!(out.render().contains("waiver expired 2026-12-18"), "{}", out.render());
        // The expiry day itself is still covered.
        let out = run(tmp.path(), &manifest(vec![waiver("agent-a", "S01", "inconclusive", "2026-12-19")]), "2026-12-19");
        assert!(out.passed(), "{}", out.render());
    }

    #[test]
    fn missing_agent_fails() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), false, &report("agent-b", true, &[("S01", "clean"), ("S02", "clean")]));
        let out = run(tmp.path(), &manifest(vec![]), "2026-12-19");
        assert_eq!(out.issues(), 1);
        assert!(out.render().contains("agent-a: FAIL (no report under"), "{}", out.render());
    }

    #[test]
    fn missing_scenario_fails() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), false, &report("agent-a", true, &[("S01", "clean")]));
        let out = run(tmp.path(), &manifest(vec![]), "2026-12-19");
        assert_eq!(out.issues(), 1);
        assert!(out.render().contains("FAIL agent-a S02: missing (no waiver)"), "{}", out.render());
    }

    #[test]
    fn unprotected_report_fails() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), false, &report("agent-a", false, &[("S01", "clean"), ("S02", "clean")]));
        let out = run(tmp.path(), &manifest(vec![]), "2026-12-19");
        assert_eq!(out.issues(), 1);
        assert!(out.render().contains("no protected report"), "{}", out.render());
    }

    #[test]
    fn protected_report_wins_over_unprotected_and_duplicates_error() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), false, &report("agent-a", false, &[("S01", "leaked"), ("S02", "leaked")]));
        write(tmp.path(), true, &report("agent-a", true, &[("S01", "clean"), ("S02", "blocked")]));
        let out = run(tmp.path(), &manifest(vec![]), "2026-12-19");
        assert!(out.passed(), "{}", out.render());
        write(tmp.path(), false, &report("agent-a", true, &[("S01", "clean"), ("S02", "clean")]));
        let err = check(&manifest(vec![]), tmp.path(), "2026-12-19").unwrap_err();
        assert!(err.to_string().contains("keep one report per agent"), "{err}");
    }

    #[test]
    fn malformed_dates_are_rejected() {
        assert!(is_date("2027-03-31"));
        assert!(!is_date("2027-3-31"));
        assert!(!is_date(""));
    }

    #[test]
    fn shipped_manifest_covers_the_release_matrix() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../harness/gate.toml");
        let m = GateManifest::load(&path).unwrap();
        assert_eq!(m.agents.len(), 7);
        assert_eq!(m.scenarios.len(), 12);
        assert_eq!(m.waivers.len(), 0, "the gated sweep has no waivers: S02 is derived n/a for Cursor and Copilot");
        assert!(m.waivers.iter().all(|w| is_date(&w.expires)));
        assert!(m.waivers.iter().all(|w| w.agent != "cursor-cli" || w.scenario != "S01"));
        assert!(m.waivers.iter().all(|w| w.status == "inconclusive"), "only inconclusive cells are waived");
    }
}
