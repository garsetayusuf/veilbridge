//! The messages. Every request is `{"v": 1, "id": 7, "op": "scan", ...}` and every reply is
//! `{"v": 1, "id": 7, "status": "ok", "data": ...}` or `{"v": 1, "id": 7, "status": "err",
//! "code": "...", "message": "..."}`.
//!
//! Request bodies hold text and secret values, so their `Debug` output shows only the
//! operation and sizes. Replies do not carry secret values: `display` is the one operation
//! that returns originals, and only reversible values, for a user-facing display path.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub v: u32,
    /// Correlation ID, echoed in the reply.
    pub id: u64,
    #[serde(flatten)]
    pub body: Body,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Body {
    Ping,
    Status,
    /// Find secrets in `text` and describe them. Nothing is stored.
    Scan { project: String, text: String },
    /// Replace every secret in `text` with its placeholder for `session`.
    Sanitize { project: String, session: String, text: String },
    /// Replace only registered secret values (raw and their common encodings) in
    /// `text` with placeholders, for scrubbing stored transcripts and logs after the
    /// fact. Pattern and personal-data detectors do not run, so ordinary text is kept.
    Scrub { project: String, session: String, text: String },
    /// Restore reversible session aliases in `text` for a user-facing display path:
    /// only reversible values, and only when the user's display policy
    /// (`<daemon home>/display-policy.toml`) allows display-only restoration. The reply
    /// is for the screen and must never enter the agent's context.
    Display { project: String, session: String, text: String },
    /// Add a secret by hand. `class` is `use_only`, `reversible` or `redact`.
    SecretAdd { name: String, value: String, class: String },
    /// Read one credential file the user named, and record its secrets.
    SecretImport { path: String },
    SecretList,
    /// Remove a stored secret by name: its registry entry and its vault token.
    SecretRemove { name: String },
    /// The merged policy for `project`: every key any layer defines, with its source.
    /// `egress_allow` and `providers_allow` are enforced elsewhere from the user and
    /// managed layers only; the other keys are a read model.
    PolicyGet { project: String },
    /// The sessions the daemon has seen, newest first.
    SessionList,
    /// List stored tokens' metadata (never values), for one project or all of them.
    TokenList { project: Option<String> },
    /// List credential files under `root` (and in `home`) without reading them.
    Discover { root: String, home: Option<String> },
    /// Read the credential files under `root` (and `home` when set) and report what
    /// registering them would record. Nothing is stored.
    RegisterPreview { root: String, home: Option<String> },
    /// The same files, registered: their secrets are stored under the registry's
    /// existing decision logic and indexed for detection.
    RegisterCommit { root: String, home: Option<String> },
    /// Run a command in the broker: `$VB{<S1>}` and bare `<S1>`/`<E1>` alias
    /// references in argv/env are resolved for `session`, the child runs, and
    /// its output comes back sanitized. Resolved values never leave the daemon.
    /// Under `mode = "human_only"`, a command that references an alias answers
    /// `approval_required` instead of running; the caller approves it and retries
    /// with [`Body::ExecApproved`].
    Exec {
        project: String,
        session: String,
        cwd: String,
        argv: Vec<String>,
        env: Vec<(String, String)>,
    },
    /// Execute a previously approved human-only broker command (same fields as `Exec`).
    ExecApproved {
        /// Named `approval_id` so it does not collide with the request envelope's `id`.
        approval_id: u64,
        project: String,
        session: String,
        cwd: String,
        argv: Vec<String>,
        env: Vec<(String, String)>,
    },
    /// Pending and recent human-only approval requests (no secret values).
    ApprovalList,
    /// The status of one approval request.
    ApprovalStatus { approval_id: u64 },
    /// Approve or deny one pending human-only restore. `capability` is the daemon's
    /// approval key, held in its sealed home: only a channel a human drives (the
    /// dashboard, or the CLI in a terminal) can read it and approve. Denying needs none.
    ApprovalDecide { approval_id: u64, approve: bool, capability: String },
}

impl fmt::Debug for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Body::Ping => write!(f, "Ping"),
            Body::Status => write!(f, "Status"),
            Body::Scan { project, text } => write!(f, "Scan {{ project: {project:?}, text: [{} bytes] }}", text.len()),
            Body::Sanitize { project, session, text } => {
                write!(f, "Sanitize {{ project: {project:?}, session: {session:?}, text: [{} bytes] }}", text.len())
            }
            Body::Scrub { project, session, text } => {
                write!(f, "Scrub {{ project: {project:?}, session: {session:?}, text: [{} bytes] }}", text.len())
            }
            Body::Display { project, session, text } => {
                write!(f, "Display {{ project: {project:?}, session: {session:?}, text: [{} bytes] }}", text.len())
            }
            Body::SecretAdd { name, class, .. } => write!(f, "SecretAdd {{ name: {name:?}, class: {class:?}, value: [hidden] }}"),
            Body::SecretImport { path } => write!(f, "SecretImport {{ path: {path:?} }}"),
            Body::SecretList => write!(f, "SecretList"),
            Body::SecretRemove { name } => write!(f, "SecretRemove {{ name: {name:?} }}"),
            Body::PolicyGet { project } => write!(f, "PolicyGet {{ project: {project:?} }}"),
            Body::SessionList => write!(f, "SessionList"),
            Body::TokenList { project } => write!(f, "TokenList {{ project: {project:?} }}"),
            Body::Exec { argv, env, .. } => write!(f, "Exec {{ argv: {} items, env: {} items }}", argv.len(), env.len()),
            Body::ExecApproved { argv, env, .. } => write!(f, "ExecApproved {{ argv: {} items, env: {} items }}", argv.len(), env.len()),
            Body::ApprovalList => write!(f, "ApprovalList"),
            Body::ApprovalStatus { approval_id } => write!(f, "ApprovalStatus {{ approval_id: {approval_id} }}"),
            Body::ApprovalDecide { approval_id, approve, .. } => write!(f, "ApprovalDecide {{ approval_id: {approval_id}, approve: {approve} }}"),
            Body::Discover { root, .. } => write!(f, "Discover {{ root: {root:?} }}"),
            Body::RegisterPreview { root, home } => write!(f, "RegisterPreview {{ root: {root:?}, home: {home:?} }}"),
            Body::RegisterCommit { root, home } => write!(f, "RegisterCommit {{ root: {root:?}, home: {home:?} }}"),
        }
    }
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Request {{ v: {}, id: {}, {:?} }}", self.v, self.id, self.body)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub v: u32,
    pub id: u64,
    #[serde(flatten)]
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Outcome {
    Ok { data: serde_json::Value },
    Err { code: String, message: String },
}

impl Outcome {
    pub fn ok<T: Serialize>(data: &T) -> Outcome {
        Outcome::Ok { data: serde_json::to_value(data).expect("reply data serializes") }
    }

    pub fn err(code: &str, message: impl Into<String>) -> Outcome {
        Outcome::Err { code: code.to_string(), message: message.into() }
    }

    /// The reply data as a typed value, or the error as `(code, message)`.
    pub fn into_data<T: for<'de> Deserialize<'de>>(self) -> Result<T, (String, String)> {
        match self {
            Outcome::Ok { data } => serde_json::from_value(data).map_err(|e| ("bad_reply".into(), e.to_string())),
            Outcome::Err { code, message } => Err((code, message)),
        }
    }
}

/// Error codes the daemon uses.
pub mod code {
    pub const BAD_REQUEST: &str = "bad_request";
    pub const UNSUPPORTED_VERSION: &str = "unsupported_version";
    pub const NOT_FOUND: &str = "not_found";
    pub const NOT_PERMITTED: &str = "not_permitted";
    pub const APPROVAL_REQUIRED: &str = "approval_required";
    pub const INTERNAL: &str = "internal";
}


#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusData {
    pub version: String,
    pub uptime_secs: u64,
    pub secrets: usize,
    pub tokens: u64,
    pub requests: u64,
    /// Requests whose reply was an error.
    pub requests_failed: u64,
    /// Request latency over the last 256 requests, in whole milliseconds.
    pub latency_ms_p50: u64,
    pub latency_ms_p99: u64,
    /// Resident memory in bytes; 0 where the platform does not report it.
    pub memory_rss_bytes: u64,
    /// Distinct projects with stored tokens.
    pub projects: u64,
    /// `vault.db` plus its `-wal` file, in bytes.
    pub vault_bytes: u64,
    // The fields below are optional so a new CLI against an old daemon (and an old CLI
    // against a new one) still works: a missing field reads as unknown.
    /// Agent sessions the daemon has seen (in-memory metadata).
    #[serde(default)]
    pub sessions: Option<u64>,
    /// The effective policy mode (`policy` or `human_only`).
    #[serde(default)]
    pub policy_mode: Option<String>,
    /// The effective policy strictness (`off`, `preferred` or `required`).
    #[serde(default)]
    pub policy_strict: Option<String>,
    /// How many policy errors the read model has; any error means failing closed.
    #[serde(default)]
    pub policy_errors: Option<u64>,
    /// `human_only` restore requests still waiting for a decision.
    #[serde(default)]
    pub approvals_pending: Option<u64>,
    /// Report-only detections since the daemon started, by rule id: counts only.
    #[serde(default)]
    pub report_only: Option<BTreeMap<String, u64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetectionView {
    pub start: usize,
    pub end: usize,
    /// `known`, `pattern`, `high_entropy` or `pii`.
    pub kind: String,
    /// What matched: the secret's name, the pattern's id, or the entropy rule.
    pub detail: String,
    pub confidence: f32,
    /// ISO 3166-1 alpha-2 for national personal data, `--` otherwise.
    pub region: String,
    /// The rule that matched (`provider-format:github-token`, `entropy`, `known-value`,
    /// `pii:iban`, ...). Empty from a daemon older than the field.
    #[serde(default)]
    pub rule: String,
    /// A weak structure or keyword hit: shown and counted, never replaced or blocked.
    #[serde(default)]
    pub report_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScanData {
    pub detections: Vec<DetectionView>,
}

/// What a registration pass found or recorded. Names only, never values.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RegisterData {
    /// The credential files that were read.
    pub files: Vec<String>,
    /// Secret names, sorted and deduplicated.
    pub names: Vec<String>,
    /// Entries the registry's decision logic judged not to be secrets.
    pub ignored: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplacementView {
    pub start: usize,
    pub end: usize,
    pub placeholder: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecData {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

/// One human-only approval request as shown to the user. Never holds a secret value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalView {
    pub id: u64,
    pub project: String,
    pub session: String,
    pub command: String,
    /// Environment variable names only, never values.
    pub env: Vec<String>,
    /// pending, approved, denied or expired.
    pub status: String,
    pub created_at: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalListData {
    pub approvals: Vec<ApprovalView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalData {
    pub id: u64,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SanitizeData {
    pub text: String,
    pub replacements: Vec<ReplacementView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayData {
    pub text: String,
    pub restored: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecretAddData {
    pub name: String,
    /// False when the value is under 12 bytes: it is stored but cannot be matched by value.
    pub indexed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecretImportData {
    pub entries: usize,
    pub secrets: usize,
    pub uncertain: usize,
    pub ignored: usize,
    pub indexed: usize,
    pub unindexable: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecretView {
    pub name: String,
    pub class: String,
    pub verdict: String,
    pub reason: String,
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecretListData {
    pub secrets: Vec<SecretView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecretRemoveData {
    pub name: String,
    /// True when the secret (and its vault token) was removed.
    pub removed: bool,
}

/// One stored token's metadata. No value, envelope, fingerprint or token ID.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TokenView {
    pub project: String,
    pub entity_type: String,
    pub class: String,
    pub created_at: u64,
    pub revoked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TokenListData {
    pub tokens: Vec<TokenView>,
}

/// One policy key as the merged layers leave it.
///
/// `egress_allow` and `providers_allow` are enforced from the user and managed layers;
/// the other keys are a read model. A non-empty `PolicyData::errors` is not a warning:
/// at least one layer file could not be applied, so the effective entries must not be
/// trusted and a consumer must fail closed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyEntry {
    /// `mode`, `strict`, `restore_in_responses`, `providers_allow`, `egress_allow`, or
    /// `classes.<name>`.
    pub key: String,
    /// The effective value: a string for the scalar keys and each class, an array for the
    /// allow lists.
    pub value: serde_json::Value,
    /// `project`, `user`, `managed`, or `default` when no layer defines the key.
    pub source: String,
    /// True when a managed file set this value: the dashboard must not offer to change it.
    pub locked: bool,
}

/// The merged policy for one project. See [`PolicyEntry`]: two keys are enforced, the
/// rest are a read model, and errors mean the entries cannot be trusted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyData {
    pub entries: Vec<PolicyEntry>,
    pub errors: Vec<String>,
}

/// One session the daemon has served, with its project and request count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionView {
    pub session: String,
    pub project: String,
    /// Unix seconds.
    pub first_seen: u64,
    /// Unix seconds of the latest request.
    pub last_seen: u64,
    pub requests: u64,
}

/// The daemon's in-memory sessions, newest first. Bounded, never persisted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionListData {
    pub sessions: Vec<SessionView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CandidateView {
    pub path: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiscoverData {
    pub candidates: Vec<CandidateView>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_use_a_flat_tagged_wire_format() {
        let r = Request { v: 1, id: 7, body: Body::Scan { project: "p".into(), text: "hi".into() } };
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json, serde_json::json!({"v": 1, "id": 7, "op": "scan", "project": "p", "text": "hi"}));
        assert_eq!(serde_json::from_value::<Request>(json).unwrap(), r);
        assert_eq!(serde_json::to_value(Request { v: 1, id: 1, body: Body::Ping }).unwrap(), serde_json::json!({"v": 1, "id": 1, "op": "ping"}));
    }

    #[test]
    fn replies_are_ok_or_err_with_the_id_echoed() {
        let ok = Response { v: 1, id: 9, outcome: Outcome::ok(&ScanData { detections: vec![] }) };
        assert_eq!(serde_json::to_value(&ok).unwrap(), serde_json::json!({"v": 1, "id": 9, "status": "ok", "data": {"detections": []}}));
        let err = Response { v: 1, id: 9, outcome: Outcome::err(code::NOT_FOUND, "no such file") };
        assert_eq!(serde_json::to_value(&err).unwrap(), serde_json::json!({"v": 1, "id": 9, "status": "err", "code": "not_found", "message": "no such file"}));
    }

    #[test]
    fn unknown_operations_and_missing_fields_do_not_parse() {
        assert!(serde_json::from_str::<Request>(r#"{"v":1,"id":1,"op":"reveal_secret"}"#).is_err());
        assert!(serde_json::from_str::<Request>(r#"{"v":1,"id":1,"op":"scan","project":"p"}"#).is_err());
        assert!(serde_json::from_str::<Request>(r#"{"v":1,"op":"ping"}"#).is_err());
    }

    #[test]
    fn debug_shows_sizes_and_never_text_or_values() {
        let text = format!(
            "{:?} {:?} {:?}",
            Body::Scan { project: "p".into(), text: "sk-proj-SECRETSECRET".into() },
            Body::Sanitize { project: "p".into(), session: "s".into(), text: "sk-proj-SECRETSECRET".into() },
            Body::SecretAdd { name: "KEY".into(), value: "sk-proj-SECRETSECRET".into(), class: "use_only".into() }
        );
        assert!(!text.contains("SECRETSECRET"), "{text}");
        assert!(text.contains("20 bytes"));
    }

    #[test]
    fn token_list_carries_metadata_only() {
        let r = Request { v: 1, id: 3, body: Body::TokenList { project: Some("p".into()) } };
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json, serde_json::json!({"v": 1, "id": 3, "op": "token_list", "project": "p"}));
        assert_eq!(serde_json::from_value::<Request>(json).unwrap(), r);
        assert_eq!(serde_json::to_value(Body::TokenList { project: None }).unwrap(), serde_json::json!({"op": "token_list", "project": null}));
        let data = TokenListData {
            tokens: vec![TokenView { project: "p".into(), entity_type: "api_key".into(), class: "use_only".into(), created_at: 7, revoked: true }],
        };
        assert_eq!(
            serde_json::to_value(&data).unwrap(),
            serde_json::json!({"tokens": [{"project": "p", "entity_type": "api_key", "class": "use_only", "created_at": 7, "revoked": true}]})
        );
    }

    #[test]
    fn secret_remove_round_trips_and_hides_nothing_but_values() {
        let r = Request { v: 1, id: 5, body: Body::SecretRemove { name: "OPENAI_API_KEY".into() } };
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json, serde_json::json!({"v": 1, "id": 5, "op": "secret_remove", "name": "OPENAI_API_KEY"}));
        assert_eq!(serde_json::from_value::<Request>(json).unwrap(), r);
        assert_eq!(format!("{:?}", Body::SecretRemove { name: "K".into() }), "SecretRemove { name: \"K\" }");
        let data = SecretRemoveData { name: "OPENAI_API_KEY".into(), removed: true };
        assert_eq!(serde_json::to_value(&data).unwrap(), serde_json::json!({"name": "OPENAI_API_KEY", "removed": true}));
    }

    #[test]
    fn policy_and_session_messages_round_trip() {
        let r = Request { v: 1, id: 4, body: Body::PolicyGet { project: "/p".into() } };
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json, serde_json::json!({"v": 1, "id": 4, "op": "policy_get", "project": "/p"}));
        assert_eq!(serde_json::from_value::<Request>(json).unwrap(), r);
        assert_eq!(serde_json::to_value(Body::SessionList).unwrap(), serde_json::json!({"op": "session_list"}));
        assert!(format!("{:?}", Body::PolicyGet { project: "/p".into() }).contains("PolicyGet"));
        assert_eq!(format!("{:?}", Body::SessionList), "SessionList");

        let policy = PolicyData {
            entries: vec![PolicyEntry { key: "mode".into(), value: serde_json::json!("policy"), source: "default".into(), locked: false }],
            errors: vec!["/p/.veilbridge.toml: strict: unknown value".into()],
        };
        assert_eq!(
            serde_json::to_value(&policy).unwrap(),
            serde_json::json!({"entries": [{"key": "mode", "value": "policy", "source": "default", "locked": false}], "errors": ["/p/.veilbridge.toml: strict: unknown value"]})
        );
        let sessions = SessionListData { sessions: vec![SessionView { session: "s".into(), project: "p".into(), first_seen: 1, last_seen: 2, requests: 3 }] };
        assert_eq!(
            serde_json::to_value(&sessions).unwrap(),
            serde_json::json!({"sessions": [{"session": "s", "project": "p", "first_seen": 1, "last_seen": 2, "requests": 3}]})
        );
    }

    #[test]
    fn typed_data_comes_back_out_of_an_outcome() {
        let o = Outcome::ok(&StatusData {
            version: "0.1".into(),
            uptime_secs: 5,
            secrets: 2,
            tokens: 3,
            requests: 4,
            requests_failed: 1,
            latency_ms_p50: 2,
            latency_ms_p99: 9,
            memory_rss_bytes: 1024,
            projects: 2,
            vault_bytes: 4096,
            sessions: Some(1),
            policy_mode: Some("policy".into()),
            policy_strict: Some("preferred".into()),
            policy_errors: Some(0),
            approvals_pending: Some(0),
            report_only: None,
        });
        assert_eq!(o.into_data::<StatusData>().unwrap().secrets, 2);
        assert_eq!(Outcome::err("x", "boom").into_data::<StatusData>().unwrap_err(), ("x".into(), "boom".into()));
    }
}
