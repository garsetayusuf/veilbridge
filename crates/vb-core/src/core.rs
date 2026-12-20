use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use vb_detect::{DetectionKind, Engine, KnownSecrets, RulePolicy};
use vb_ipc::{
    Body, CandidateView, DetectionView, DiscoverData, Outcome, RegisterData, ScanData, SecretAddData, SecretImportData, SecretListData, SecretRemoveData, SecretView,
    SessionListData, StatusData, TokenListData, TokenView, code,
};
use vb_registry::{Registry, Source, candidates};
use vb_vault::{Error as VaultError, Keys, ValueClass, Vault};
use zeroize::Zeroize;

use crate::error::CoreError;
use crate::keyfile::load_or_create_root_key;
use crate::sessions::{Sessions, unix_now};

/// Secrets the user added or imported are stored in the vault under this project, so they
/// survive a restart. Tokens made while sanitizing text belong to the caller's project.
pub(crate) const REGISTRY_PROJECT: &str = "_registry";
const REGISTRY_SCOPE: &str = "registry";

const MAX_NAME: usize = 256;
const MAX_VALUE: usize = 64 * 1024;
/// Project names are folder paths, so this is the path limit, not a name limit.
pub(crate) const MAX_PROJECT: usize = 4096;
/// How many recent request durations the Status percentiles cover.
const LATENCY_SAMPLES: usize = 256;

/// The last [`LATENCY_SAMPLES`] request durations, in microseconds.
#[derive(Default)]
struct Latencies(VecDeque<u64>);

impl Latencies {
    fn record(&mut self, took: Duration) {
        if self.0.len() == LATENCY_SAMPLES {
            self.0.pop_front();
        }
        self.0.push_back(took.as_micros() as u64);
    }

    /// Nearest-rank percentile in whole milliseconds, 0 with no samples.
    fn percentile_ms(&self, p: f64) -> u64 {
        if self.0.is_empty() {
            return 0;
        }
        let mut sorted: Vec<u64> = self.0.iter().copied().collect();
        sorted.sort_unstable();
        let rank = ((p * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
        (sorted[rank - 1] + 500) / 1000
    }
}

/// Resident memory in bytes, from `/proc/self/status` on Linux.
fn rss_bytes() -> u64 {
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        status
            .lines()
            .find_map(|l| l.strip_prefix("VmRSS:"))
            .and_then(|v| v.split_whitespace().next())
            .and_then(|kb| kb.parse::<u64>().ok())
            .map(|kb| kb * 1024)
            .unwrap_or(0)
    }
    // Not implemented on other platforms: 0 rather than a guess.
    #[cfg(not(target_os = "linux"))]
    {
        0
    }
}

/// The file in the daemon home where pending approvals survive a daemon restart.
pub const APPROVALS_FILE: &str = "approvals.json";

/// The capability an approval must present: a random key only the daemon writes, in the
/// sealed home. The agent's sandbox cannot read it, so the agent cannot approve itself.
pub const APPROVAL_KEY_FILE: &str = "approvals.key";

/// One pending human-only restore request; keeps no secret values (argv/env hold
/// placeholders and environment names only, as the caller sent them).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct PendingApproval {
    pub id: u64,
    pub project: String,
    pub session: String,
    pub cwd: String,
    pub argv: Vec<String>,
    pub env: Vec<(String, String)>,
    pub status: String,
    pub created_at: u64,
}

const APPROVAL_TTL_SECS: u64 = 600;

/// Applies the daemon's file seal to a broker child before it execs. The daemon sets it
/// (the seal itself belongs to the platform layer); a Core without one runs children
/// unsealed, as tests do.
pub type ChildSealer = std::sync::Arc<dyn Fn(&mut std::process::Command) -> std::io::Result<()> + Send + Sync>;

pub struct Core {
    pub(crate) engine: Engine,
    pub(crate) registry: Registry,
    pub(crate) vault: Vault,
    /// The daemon home: where the user's own policy files live, out of the agent's reach.
    pub(crate) home: PathBuf,
    /// Seals broker children off from the daemon's files, when the daemon has a seal to apply.
    pub(crate) child_sealer: Option<ChildSealer>,
    /// For each secret the engine was given, the index of its item in the registry.
    pub(crate) indexed_items: Vec<usize>,
    /// Sessions seen, for the dashboard. Bounded, in memory only.
    pub(crate) sessions: Sessions,
    started: Instant,
    requests: u64,
    requests_failed: u64,
    latencies: Latencies,
    load_failed: usize,
    /// Human-only restore requests awaiting a user decision (bounded, in memory).
    pub(crate) approvals: std::cell::RefCell<Vec<PendingApproval>>,
    next_approval: std::cell::Cell<u64>,
    /// Report-only detections seen, by rule id: counts only, never values.
    pub(crate) report_only: std::cell::RefCell<std::collections::BTreeMap<String, u64>>,
    /// A test override of the rule policy; `None` reads the environment per request.
    rules: Option<RulePolicy>,
    /// The capability a human-driven channel presents to approve (see [`APPROVAL_KEY_FILE`]).
    approval_key: zeroize::Zeroizing<String>,
}

impl Core {
    /// Open (or create) a daemon home: a private folder holding the root key and the vault.
    /// Secrets stored before are read back and the detection index is rebuilt from them.
    pub fn open(home: &Path) -> Result<Core, CoreError> {
        create_private_dir(home)?;
        // Both policy files exist from the start (private, empty) so the launcher can
        // seal them: a missing file could be created by the agent instead.
        ensure_private_file(&home.join(crate::policy::USER_POLICY_FILE))?;
        ensure_private_file(&home.join(crate::display::DISPLAY_POLICY_FILE))?;
        // Approvals outlive a daemon restart; the file is private and sealed like the policy.
        ensure_private_file(&home.join(APPROVALS_FILE))?;
        let approval_key = load_or_create_approval_key(home)?;
        let (approvals, next_approval) = load_approvals(home);
        let key = load_or_create_root_key(&home.join("root.key"))?;
        let mut raw = *key;
        let keys = Keys::new(1, raw);
        raw.zeroize();
        let vault = Vault::open(&home.join("vault.db"), keys)?;

        let mut registry = Registry::default();
        let report = vault.for_each_live_value(REGISTRY_PROJECT, |entity, class, value| registry.add_with_source(entity, value, class, "vault"))?;
        let mut core = Core {
            engine: Engine::default(),
            registry,
            vault,
            home: home.to_path_buf(),
            child_sealer: None,
            indexed_items: Vec::new(),
            sessions: Sessions::default(),
            started: Instant::now(),
            requests: 0,
            requests_failed: 0,
            latencies: Latencies::default(),
            load_failed: report.failed,
            approvals: std::cell::RefCell::new(approvals),
            next_approval: std::cell::Cell::new(next_approval),
            report_only: std::cell::RefCell::new(std::collections::BTreeMap::new()),
            rules: None,
            approval_key,
        };
        core.reindex();
        Ok(core)
    }

    /// Stored secrets that could not be read back, which means the root key is not the one
    /// they were sealed with. The caller should warn the user.
    pub fn load_failed(&self) -> usize {
        self.load_failed
    }

    /// Turn on personal-data detection for every scan and sanitize.
    pub fn enable_pii(&mut self) {
        self.engine.enable_pii();
    }

    /// Seal every broker child with the daemon's file protection (the platform layer
    /// supplies it). Without one, children run unsealed.
    pub fn set_child_sealer(&mut self, sealer: Option<ChildSealer>) {
        self.child_sealer = sealer;
    }

    pub fn secret_count(&self) -> usize {
        self.registry.items().len()
    }

    /// The vault, for tests that need to revoke a token or inspect rows.
    #[doc(hidden)]
    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    /// Override the rule policy (tests). `None` reads `VEILBRIDGE_RULES_REPORT_ONLY`
    /// from the environment on every request.
    #[doc(hidden)]
    pub fn set_rule_policy(&mut self, policy: Option<RulePolicy>) {
        self.rules = policy;
    }

    /// The rule policy for this request: the test override, else the environment.
    pub(crate) fn rule_policy(&self) -> RulePolicy {
        self.rules.clone().unwrap_or_else(RulePolicy::from_env)
    }

    /// Rebuild the detection index from the registry, whole and with a fresh key, after
    /// every change (rare; tens of milliseconds for thousands of secrets).
    fn reindex(&mut self) {
        let mut known = KnownSecrets::new();
        let report = self.registry.index_into(&mut known);
        self.indexed_items = report.indexed_items;
        // Only the secrets change; the compiled patterns are kept.
        self.engine.known = known;
    }

    fn persist(&self, name: &str, value: &str, class: ValueClass) -> Result<(), VaultError> {
        match self.vault.tokenize(REGISTRY_PROJECT, REGISTRY_SCOPE, &entity_name(name), value, class) {
            // Already stored under another class, or revoked by the user: leave it as it is.
            Ok(_) | Err(VaultError::ClassConflict { .. }) | Err(VaultError::Revoked) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Answer one request, timing it for the Status percentiles. Replies never carry
    /// a secret value.
    pub fn handle(&mut self, body: Body) -> Outcome {
        let started = Instant::now();
        self.requests += 1;
        let outcome = self.dispatch(body);
        self.latencies.record(started.elapsed());
        if matches!(outcome, Outcome::Err { .. }) {
            self.requests_failed += 1;
        }
        outcome
    }

    /// Count a request in the session list when it names a usable session.
    fn record_session(&mut self, project: &str, session: &str) {
        if !project.is_empty() && !session.is_empty() && session.len() <= 128 {
            self.sessions.record(session, project, unix_now());
        }
    }

    fn dispatch(&mut self, body: Body) -> Outcome {
        match body {
            Body::Ping => Outcome::ok(&"pong"),
            Body::Status => {
                // The policy read model keeps its source of truth: the user + managed
                // layers, fail closed. Any error count above zero means enforcement refuses.
                let (policy_mode, policy_strict, policy_errors) = match crate::policy::load_enforced_loaded(&self.home, Path::new(crate::policy::MANAGED_POLICY_DIR)) {
                    Ok(loaded) => (Some(loaded.policy.mode.as_str().to_string()), Some(loaded.policy.strict.as_str().to_string()), Some(loaded.errors.len() as u64)),
                    Err(errors) => (None, None, Some(errors.len().max(1) as u64)),
                };
                self.expire_approvals();
                let approvals_pending = self.approvals.borrow().iter().filter(|a| a.status == "pending").count() as u64;
                Outcome::ok(&StatusData {
                    version: env!("CARGO_PKG_VERSION").to_string(),
                    uptime_secs: self.started.elapsed().as_secs(),
                    secrets: self.registry.items().len(),
                    tokens: self.vault.token_count().unwrap_or(0),
                    requests: self.requests,
                    requests_failed: self.requests_failed,
                    latency_ms_p50: self.latencies.percentile_ms(0.50),
                    latency_ms_p99: self.latencies.percentile_ms(0.99),
                    memory_rss_bytes: rss_bytes(),
                    projects: self.vault.project_count().unwrap_or(0),
                    vault_bytes: self.vault.disk_bytes(),
                    sessions: Some(self.sessions.list().len() as u64),
                    policy_mode,
                    policy_strict,
                    policy_errors,
                    approvals_pending: Some(approvals_pending),
                    report_only: Some(self.report_only.borrow().clone()),
                })
            }
            Body::Scan { project, text } => {
                if project.is_empty() {
                    return Outcome::err(code::BAD_REQUEST, "project must not be empty");
                }
                Outcome::ok(&ScanData { detections: self.scan_views(&text) })
            }
            Body::Sanitize { project, session, text } => {
                self.record_session(&project, &session);
                if project.is_empty() || session.is_empty() || session.len() > 128 {
                    return Outcome::err(code::BAD_REQUEST, "project and session must be set (session at most 128 bytes)");
                }
                match self.sanitize(&project, &session, &text) {
                    Ok(data) => Outcome::ok(&data),
                    Err(outcome) => outcome,
                }
            }
            Body::Display { project, session, text } => {
                self.record_session(&project, &session);
                match self.display(&project, &session, &text) {
                    Ok(data) => Outcome::ok(&data),
                    Err(outcome) => outcome,
                }
            }
            Body::Scrub { project, session, text } => {
                if project.is_empty() || session.is_empty() || session.len() > 128 {
                    return Outcome::err(code::BAD_REQUEST, "project and session must be set (session at most 128 bytes)");
                }
                match self.scrub(&project, &session, &text) {
                    Ok(data) => Outcome::ok(&data),
                    Err(outcome) => outcome,
                }
            }
            Body::SecretAdd { name, value, class } => self.secret_add(&name, &value, &class),
            Body::SecretImport { path } => self.secret_import(&path),
            Body::SecretRemove { name } => self.secret_remove(&name),
            Body::SecretList => Outcome::ok(&SecretListData {
                secrets: self
                    .registry
                    .items()
                    .iter()
                    .map(|i| {
                        let mut sources: Vec<String> = i.provenance.iter().map(|p| p.source.clone()).collect();
                        sources.sort();
                        sources.dedup();
                        SecretView {
                            name: i.name().to_string(),
                            class: i.class.as_str().to_string(),
                            verdict: format!("{:?}", i.verdict).to_lowercase(),
                            reason: i.reason.to_string(),
                            sources,
                        }
                    })
                    .collect(),
            }),
            Body::TokenList { project } => self.token_list(project.as_deref()),
            Body::PolicyGet { project } => self.policy_get(&project),
            Body::SessionList => Outcome::ok(&SessionListData { sessions: self.sessions.list() }),
            Body::Exec { project, session, cwd, argv, env } => {
                self.record_session(&project, &session);
                match self.exec(&project, &session, &cwd, &argv, &env) {
                    Ok(data) => Outcome::ok(&data),
                    Err(outcome) => outcome,
                }
            }
            Body::ExecApproved { approval_id, project, session, cwd, argv, env } => {
                self.record_session(&project, &session);
                match self.consume_approval(approval_id, &project, &session, &cwd, &argv, &env) {
                    Ok(()) => match self.exec_approved(&project, &session, &cwd, &argv, &env) {
                        Ok(data) => Outcome::ok(&data),
                        Err(outcome) => outcome,
                    },
                    Err(outcome) => outcome,
                }
            }
            Body::ApprovalList => Outcome::ok(&vb_ipc::ApprovalListData { approvals: self.approval_views() }),
            Body::ApprovalStatus { approval_id } => match self.approval_data(approval_id) {
                Some(d) => Outcome::ok(&d),
                None => Outcome::err(code::NOT_FOUND, format!("no approval request {approval_id}")),
            },
            Body::ApprovalDecide { approval_id, approve, capability } => match self.approval_decide(approval_id, approve, &capability) {
                Ok(d) => Outcome::ok(&d),
                Err(outcome) => outcome,
            },
            Body::Discover { root, home } => {
                let found = candidates(Path::new(&root), home.as_deref().map(Path::new));
                Outcome::ok(&DiscoverData {
                    candidates: found.into_iter().map(|s| CandidateView { path: s.path.display().to_string(), kind: format!("{:?}", s.kind) }).collect(),
                })
            }
            Body::RegisterPreview { root, home } => self.register(&root, home.as_deref(), false),
            Body::RegisterCommit { root, home } => self.register(&root, home.as_deref(), true),
        }
    }

    /// Queue a human-only restore request and return its id.
    pub(crate) fn request_approval(&self, project: &str, session: &str, cwd: &str, argv: &[String], env: &[(String, String)]) -> u64 {
        let mut approvals = self.approvals.borrow_mut();
        let now = unix_now();
        approvals.retain(|a| now.saturating_sub(a.created_at) < APPROVAL_TTL_SECS * 2);
        let id = self.next_approval.get();
        self.next_approval.set(id + 1);
        if approvals.len() >= 64 {
            approvals.remove(0);
        }
        approvals.push(PendingApproval {
            id,
            project: project.to_string(),
            session: session.to_string(),
            cwd: cwd.to_string(),
            argv: argv.to_vec(),
            env: env.to_vec(),
            status: "pending".to_string(),
            created_at: now,
        });
        drop(approvals);
        self.save_approvals();
        id
    }

    /// Write the queue to the daemon home (0600, atomic). Best effort: the in-memory
    /// queue is the authority while the daemon runs, and the file only makes pending
    /// requests survive a restart.
    fn save_approvals(&self) {
        let Ok(text) = serde_json::to_string_pretty(&*self.approvals.borrow()) else { return };
        let path = self.home.join(APPROVALS_FILE);
        let tmp = self.home.join(format!(".{APPROVALS_FILE}.tmp"));
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        use std::io::Write as _;
        if let Ok(mut f) = opts.open(&tmp)
            && f.write_all(text.as_bytes()).is_ok()
        {
            let _ = std::fs::rename(&tmp, &path);
        }
    }

    fn expire_approvals(&self) {
        let now = unix_now();
        let mut changed = false;
        for a in self.approvals.borrow_mut().iter_mut() {
            if matches!(a.status.as_str(), "pending" | "approved") && now.saturating_sub(a.created_at) > APPROVAL_TTL_SECS {
                a.status = "expired".to_string();
                changed = true;
            }
        }
        if changed {
            self.save_approvals();
        }
    }

    pub(crate) fn approval_views(&self) -> Vec<vb_ipc::ApprovalView> {
        self.expire_approvals();
        self.approvals
            .borrow()
            .iter()
            .map(|a| vb_ipc::ApprovalView {
                id: a.id,
                project: a.project.clone(),
                session: a.session.clone(),
                command: a.argv.join(" "),
                env: a.env.iter().map(|(k, _)| k.clone()).collect(),
                status: a.status.clone(),
                created_at: a.created_at,
            })
            .collect()
    }

    fn approval_data(&self, id: u64) -> Option<vb_ipc::ApprovalData> {
        self.expire_approvals();
        self.approvals.borrow().iter().find(|a| a.id == id).map(|a| vb_ipc::ApprovalData { id: a.id, status: a.status.clone() })
    }

    pub(crate) fn approval_decide(&self, id: u64, approve: bool, capability: &str) -> Result<vb_ipc::ApprovalData, Outcome> {
        self.expire_approvals();
        // Approving is the human's act. The key is in the sealed home, so a plain socket
        // client (the agent, or a command it runs) has no way to present it. Denying is
        // always allowed: it only takes the request away.
        if approve && !same_key(capability, &self.approval_key) {
            return Err(Outcome::err(
                code::NOT_PERMITTED,
                "an approval must come from the dashboard or from `veilbridge approvals approve` in a terminal",
            ));
        }
        let mut approvals = self.approvals.borrow_mut();
        let Some(a) = approvals.iter_mut().find(|a| a.id == id) else {
            return Err(Outcome::err(code::NOT_FOUND, format!("no approval request {id}")));
        };
        if a.status == "pending" {
            a.status = if approve { "approved" } else { "denied" }.to_string();
        }
        let data = vb_ipc::ApprovalData { id: a.id, status: a.status.clone() };
        drop(approvals);
        self.save_approvals();
        Ok(data)
    }

    /// An approval is single-use and bound to the exact request it was shown for.
    pub(crate) fn consume_approval(&self, id: u64, project: &str, session: &str, cwd: &str, argv: &[String], env: &[(String, String)]) -> Result<(), Outcome> {
        self.expire_approvals();
        let mut approvals = self.approvals.borrow_mut();
        let Some(pos) = approvals.iter().position(|a| a.id == id) else {
            return Err(Outcome::err(code::NOT_FOUND, format!("no approval request {id}")));
        };
        if approvals[pos].status != "approved" {
            return Err(Outcome::err(code::NOT_PERMITTED, format!("approval {id} is {}", approvals[pos].status)));
        }
        let a = &approvals[pos];
        if a.project != project || a.session != session || a.cwd != cwd || a.argv != argv || a.env != env {
            return Err(Outcome::err(code::BAD_REQUEST, format!("approval {id} was granted for a different command or session")));
        }
        approvals.remove(pos);
        Ok(())
    }

    fn scan_views(&self, text: &str) -> Vec<DetectionView> {
        let rules = self.rule_policy();
        let sensitivity = self.enforced_policy().map(|p| p.pii_sensitivity).unwrap_or_default();
        let mut detections = self.engine.scan(text.as_bytes());
        // A personal-data hit below the sensitivity threshold is not shown or counted.
        detections.retain(|d| match &d.kind {
            DetectionKind::Pii { kind, .. } => d.confidence >= crate::pii::min_confidence(kind, sensitivity),
            _ => true,
        });
        // A report-only hit stays report-only unless its rule is enforced. Counts are
        // per rule id, and a value is never part of them.
        {
            let mut counts = self.report_only.borrow_mut();
            for d in detections.iter().filter(|d| d.report_only && !rules.enforces(&d.kind.rule_id())) {
                *counts.entry(d.kind.rule_id()).or_default() += 1;
            }
        }
        detections
            .into_iter()
            .map(|d| {
                let (kind, detail, region) = match &d.kind {
                    DetectionKind::Known { secret, .. } => ("known", self.engine.known.meta(*secret).name.clone(), "--"),
                    DetectionKind::Pattern { id } => ("pattern", (*id).to_string(), "--"),
                    DetectionKind::HighEntropy => ("high_entropy", "high_entropy_near_keyword".to_string(), "--"),
                    DetectionKind::Pii { kind, region } => ("pii", format!("{kind} ({region})"), *region),
                };
                let rule = d.kind.rule_id();
                let report_only = d.report_only && !rules.enforces(&rule);
                DetectionView {
                    start: d.start,
                    end: d.end,
                    kind: kind.to_string(),
                    detail,
                    confidence: d.confidence,
                    region: region.to_string(),
                    rule,
                    report_only,
                }
            })
            .collect()
    }

    fn secret_add(&mut self, name: &str, value: &str, class: &str) -> Outcome {
        let Some(class) = parse_class(class) else {
            return Outcome::err(code::BAD_REQUEST, "class must be use_only, reversible or redact");
        };
        if name.trim().is_empty() || name.len() > MAX_NAME {
            return Outcome::err(code::BAD_REQUEST, format!("name must be 1 to {MAX_NAME} bytes"));
        }
        if value.is_empty() || value.len() > MAX_VALUE {
            return Outcome::err(code::BAD_REQUEST, format!("value must be 1 to {MAX_VALUE} bytes"));
        }
        self.registry.add_manual(name, value, class);
        if let Err(e) = self.persist(name, value, class) {
            return Outcome::err(code::INTERNAL, format!("could not store the secret: {e}"));
        }
        self.reindex();
        Outcome::ok(&SecretAddData { name: name.to_string(), indexed: value.len() >= 12 })
    }

    /// Remove one stored secret: its registry entries and its vault token. A name that
    /// is not stored is an explicit not-found, not a silent success.
    fn secret_remove(&mut self, name: &str) -> Outcome {
        if name.trim().is_empty() || name.len() > MAX_NAME {
            return Outcome::err(code::BAD_REQUEST, format!("name must be 1 to {MAX_NAME} bytes"));
        }
        let items = self.registry.items();
        let resolved = match items.iter().find(|i| i.name() == name) {
            Some(i) => i.name().to_string(),
            None => {
                // Names restored from a vault written by an older version come back lowercase.
                let mut matches = items.iter().filter(|i| i.name().eq_ignore_ascii_case(name));
                match (matches.next(), matches.next()) {
                    (Some(one), None) => one.name().to_string(),
                    _ => return Outcome::err(code::NOT_FOUND, format!("no secret named {name:?}")),
                }
            }
        };
        // The vault first: if it fails, the registry entry (and the index) is untouched.
        for entity in [entity_name(&resolved), legacy_entity_name(&resolved)] {
            if let Err(e) = self.vault.remove_entity(REGISTRY_PROJECT, REGISTRY_SCOPE, &entity) {
                return Outcome::err(code::INTERNAL, format!("could not remove the secret: {e}"));
            }
        }
        let removed = self.registry.remove(&resolved);
        self.reindex();
        Outcome::ok(&SecretRemoveData { name: resolved, removed: removed > 0 })
    }

    fn secret_import(&mut self, path: &str) -> Outcome {
        let path = Path::new(path);
        let Some(source) = Source::detect(path) else {
            return Outcome::err(code::BAD_REQUEST, "not a known credential file name (.env, .npmrc, .pypirc, .git-credentials, ...)");
        };
        let scan = match self.registry.scan_source(&source) {
            Ok(r) => r,
            Err(vb_registry::Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => return Outcome::err(code::NOT_FOUND, "no such file"),
            Err(vb_registry::Error::Io(e)) => return Outcome::err(code::NOT_PERMITTED, format!("cannot read the file: {e}")),
            Err(e) => return Outcome::err(code::BAD_REQUEST, e.to_string()),
        };
        let index = match self.persist_registry() {
            Ok(index) => index,
            Err(outcome) => return outcome,
        };
        Outcome::ok(&SecretImportData {
            entries: scan.entries,
            secrets: scan.secrets,
            uncertain: scan.uncertain,
            ignored: scan.ignored,
            indexed: self.indexed_items.len(),
            unindexable: index.unindexable.into_iter().map(|u| u.name).collect(),
        })
    }

    /// Store every registry item in the vault and rebuild the detection index.
    fn persist_registry(&mut self) -> Result<vb_registry::IndexReport, Outcome> {
        for item in self.registry.items() {
            if let Err(e) = self.persist(item.name(), item.value(), item.class) {
                return Err(Outcome::err(code::INTERNAL, format!("could not store the secrets: {e}")));
            }
        }
        let mut known = KnownSecrets::new();
        let index = self.registry.index_into(&mut known);
        self.indexed_items = index.indexed_items.clone();
        // Only the secrets change; the compiled patterns are kept.
        self.engine.known = known;
        Ok(index)
    }

    /// Read the credential files under `root` (and `home` when given) and, when
    /// `commit`, register their secrets. The preview runs the same registry decision
    /// logic on a scratch registry, so a preview never changes what the daemon holds;
    /// the reply carries names and counts, never values.
    fn register(&mut self, root: &str, home: Option<&str>, commit: bool) -> Outcome {
        if root.is_empty() || root.len() > MAX_PROJECT {
            return Outcome::err(code::BAD_REQUEST, format!("root must be 1 to {MAX_PROJECT} bytes"));
        }
        if home.is_some_and(|h| h.len() > MAX_PROJECT) {
            return Outcome::err(code::BAD_REQUEST, format!("home must be at most {MAX_PROJECT} bytes"));
        }
        let sources = candidates(Path::new(root), home.map(Path::new));

        // The preview reads the same files into a throwaway registry: its items are
        // wiped when it drops, and the real registry is untouched.
        let mut preview = Registry::default();
        let mut files = Vec::new();
        let mut ignored = 0;
        for source in &sources {
            match preview.scan_source(source) {
                Ok(report) => {
                    files.push(source.path.display().to_string());
                    ignored += report.ignored;
                }
                // An unreadable file is skipped, not fatal: the others still register.
                Err(e) => eprintln!("veilbridge: skipping {}: {e}", source.path.display()),
            }
        }
        let mut names: Vec<String> = preview.items().iter().map(|i| i.name().to_string()).collect();
        names.sort();
        names.dedup();

        if commit {
            for source in &sources {
                if let Err(e) = self.registry.scan_source(source) {
                    return Outcome::err(code::NOT_PERMITTED, format!("cannot read {}: {e}", source.path.display()));
                }
            }
            if let Err(outcome) = self.persist_registry() {
                return outcome;
            }
        }
        Outcome::ok(&RegisterData { files, names, ignored })
    }

    /// Stored tokens' metadata, newest first: one project, or all when it is empty.
    /// Nothing is decrypted, so no value can come back.
    fn token_list(&self, project: Option<&str>) -> Outcome {
        let project = project.unwrap_or("");
        if project.len() > MAX_PROJECT {
            return Outcome::err(code::BAD_REQUEST, format!("project must be at most {MAX_PROJECT} bytes"));
        }
        let filter = (!project.is_empty()).then_some(project);
        match self.vault.list_tokens(filter) {
            Ok(tokens) => Outcome::ok(&TokenListData {
                tokens: tokens
                    .into_iter()
                    .map(|t| TokenView { project: t.project, entity_type: t.entity_type, class: t.class, created_at: t.created_at, revoked: t.revoked })
                    .collect(),
            }),
            Err(e) => Outcome::err(code::INTERNAL, format!("could not list tokens: {e}")),
        }
    }
}

pub(crate) fn parse_class(s: &str) -> Option<ValueClass> {
    s.parse().ok()
}

/// A name for the vault's entity type: letters, digits and underscores. Case is kept
/// so a name added as `MIXED_CASE_KEY` is still listed and removable after a restart.
pub(crate) fn entity_name(name: &str) -> String {
    let mut s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    s.truncate(64);
    s
}

/// The lowercase form earlier versions stored entity names in; removal checks it too.
fn legacy_entity_name(name: &str) -> String {
    entity_name(name).to_ascii_lowercase()
}

fn ensure_private_file(path: &Path) -> std::io::Result<()> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    match opts.open(path) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

/// Compare two capabilities without an early exit on the first differing byte.
fn same_key(given: &str, expected: &str) -> bool {
    given.len() == expected.len() && given.bytes().zip(expected.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

/// The approval capability: read it, or mint one (32 random bytes as hex) on first start.
/// Private like the key file; the agent's seal keeps it out of the agent's reach.
fn load_or_create_approval_key(home: &Path) -> std::io::Result<zeroize::Zeroizing<String>> {
    let path = home.join(APPROVAL_KEY_FILE);
    if let Ok(text) = std::fs::read_to_string(&path) {
        let text = text.trim().to_string();
        if text.len() >= 32 {
            return Ok(zeroize::Zeroizing::new(text));
        }
    }
    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw).map_err(|e| std::io::Error::other(e.to_string()))?;
    let key: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    use std::io::Write as _;
    opts.open(&path)?.write_all(key.as_bytes())?;
    Ok(zeroize::Zeroizing::new(key))
}

/// The saved approvals and the next id, which continues after the highest stored one.
fn load_approvals(home: &Path) -> (Vec<PendingApproval>, u64) {
    let list: Vec<PendingApproval> = std::fs::read_to_string(home.join(APPROVALS_FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let next = list.iter().map(|a| a.id).max().unwrap_or(0) + 1;
    (list, next)
}

fn create_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(path)?;
        // The mode above only applies when we create the folder: a home made earlier by hand
        // can be group/other-readable, and the owner can still tighten it.
        if std::fs::metadata(path)?.permissions().mode() & 0o077 != 0
            && let Err(e) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
        {
            eprintln!("warning: {} is readable by other users and could not be restricted to mode 700: {e}", path.display());
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(path)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{LATENCY_SAMPLES, Latencies};

    #[test]
    fn latency_percentiles_cover_only_the_last_samples() {
        let mut l = Latencies::default();
        assert_eq!((l.percentile_ms(0.50), l.percentile_ms(0.99)), (0, 0), "no samples is 0, not a guess");
        for ms in 1..=300 {
            l.record(Duration::from_millis(ms));
        }
        assert_eq!(l.0.len(), LATENCY_SAMPLES, "the ring keeps its bound");
        // 45..=300 ms survive; nearest rank makes p50 the 128th value and p99 the 254th.
        assert_eq!(l.percentile_ms(0.50), 172);
        assert_eq!(l.percentile_ms(0.99), 298);
        let mut one = Latencies::default();
        one.record(Duration::from_millis(2));
        assert_eq!((one.percentile_ms(0.50), one.percentile_ms(0.99)), (2, 2));
    }
}
