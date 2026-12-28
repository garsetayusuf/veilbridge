//! The policy read model: three layers merged for one project, with where each value
//! came from and which keys a managed file locks.
//!
//! Layers, lowest precedence first:
//!
//! - project: `<project>/.veilbridge.toml` (committed, agent-writable)
//! - user: `<daemon home>/policy.toml`
//! - managed: `<system dir>/policy.d/*.toml`, sorted, later files winning
//!
//! The highest layer that defines a key wins; a key set by the managed layer is locked.
//!
//! `egress_allow`, `providers_allow` and `require_managed` are enforced, by the
//! launcher, the egress proxy and the gateway, from the user and managed layers only
//! ([`load_enforced`]): the project file is agent-writable and must never widen or
//! weaken a control. Enforcement fails closed. A layer file that cannot be read, parsed
//! or validated is reported in [`Loaded::errors`] and its keys are not applied: a
//! consumer must refuse to run when there is any error rather than trust the entries.
//! `mode`, `strict`, `restore_in_responses` and `classes` are still a read model: merged
//! and reported, never applied.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::json;
use vb_ipc::PolicyData;
use vb_vault::ValueClass;

use crate::core::Core;

/// The project layer: a file in the project folder.
pub const PROJECT_POLICY_FILE: &str = ".veilbridge.toml";
/// The user layer: a file in the daemon home, out of the agent's reach.
pub const USER_POLICY_FILE: &str = "policy.toml";
/// The managed layer: root-owned files, the highest precedence.
pub const MANAGED_POLICY_DIR: &str = "/etc/veilbridge/policy.d";

/// Who decides what the agent may do automatically.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Policy,
    HumanOnly,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Policy => "policy",
            Mode::HumanOnly => "human_only",
        }
    }

    fn parse(s: &str) -> Option<Mode> {
        match s {
            "policy" => Some(Mode::Policy),
            "human_only" => Some(Mode::HumanOnly),
            _ => None,
        }
    }
}

/// How hard integration is pushed towards a sealed agent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Strict {
    #[default]
    Off,
    Preferred,
    Required,
}

impl Strict {
    pub fn as_str(self) -> &'static str {
        match self {
            Strict::Off => "off",
            Strict::Preferred => "preferred",
            Strict::Required => "required",
        }
    }

    fn parse(s: &str) -> Option<Strict> {
        match s {
            "off" => Some(Strict::Off),
            "preferred" => Some(Strict::Preferred),
            "required" => Some(Strict::Required),
            _ => None,
        }
    }
}

/// Whether originals may ever be shown on the user's screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Restore {
    #[default]
    Never,
    DisplayOnly,
}

impl Restore {
    pub fn as_str(self) -> &'static str {
        match self {
            Restore::Never => "never",
            Restore::DisplayOnly => "display_only",
        }
    }

    fn parse(s: &str) -> Option<Restore> {
        match s {
            "never" => Some(Restore::Never),
            "display_only" => Some(Restore::DisplayOnly),
            _ => None,
        }
    }
}

/// How sensitive personal-data detection is: it selects per-kind confidence
/// thresholds (see [`crate::pii`]). Accepted from the user and managed layers only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PiiSensitivity {
    Low,
    #[default]
    Standard,
    High,
}

impl PiiSensitivity {
    pub fn as_str(self) -> &'static str {
        match self {
            PiiSensitivity::Low => "low",
            PiiSensitivity::Standard => "standard",
            PiiSensitivity::High => "high",
        }
    }

    fn parse(s: &str) -> Option<PiiSensitivity> {
        match s {
            "low" => Some(PiiSensitivity::Low),
            "standard" => Some(PiiSensitivity::Standard),
            "high" => Some(PiiSensitivity::High),
            _ => None,
        }
    }
}

/// Where the effective `restore_in_responses` value came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreSource {
    Default,
    DisplayFile,
    User,
    Managed,
    /// A policy layer has errors, so restoration is off and cannot be edited here.
    Error,
}

impl RestoreSource {
    pub fn as_str(self) -> &'static str {
        match self {
            RestoreSource::Default => "default",
            RestoreSource::DisplayFile => "display_file",
            RestoreSource::User => "user",
            RestoreSource::Managed => "managed",
            RestoreSource::Error => "error",
        }
    }
}

/// The effective `restore_in_responses` for screen display and the dashboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectiveRestore {
    pub restore: Restore,
    pub source: RestoreSource,
    /// Whether the dashboard may change it by writing the legacy display-policy file.
    /// False when a policy layer sets the key explicitly or the policy has errors.
    pub editable: bool,
}

/// The enforced `restore_in_responses`: user + managed layers win when they set the key
/// explicitly; otherwise the legacy private display-policy file applies. Any policy
/// error means `never` and no dashboard edit can change that (fail closed).
pub fn effective_restore(home: &Path, managed: &Path) -> EffectiveRestore {
    let Ok(loaded) = load_enforced_loaded(home, managed) else {
        return EffectiveRestore { restore: Restore::Never, source: RestoreSource::Error, editable: false };
    };
    let explicit = loaded
        .entries
        .iter()
        .find(|e| e.key == "restore_in_responses")
        .filter(|e| matches!(e.source, Source::User | Source::Managed));
    if let Some(e) = explicit {
        let restore = if e.value.as_str() == Some("display_only") { Restore::DisplayOnly } else { Restore::Never };
        let source = if e.source == Source::Managed { RestoreSource::Managed } else { RestoreSource::User };
        return EffectiveRestore { restore, source, editable: false };
    }
    if crate::display::display_policy_allows(home) {
        return EffectiveRestore { restore: Restore::DisplayOnly, source: RestoreSource::DisplayFile, editable: true };
    }
    let source = if home.join(crate::display::DISPLAY_POLICY_FILE).exists() { RestoreSource::DisplayFile } else { RestoreSource::Default };
    EffectiveRestore { restore: Restore::Never, source, editable: true }
}

/// The effective policy values.
///
/// `egress_allow`, `providers_allow` and `require_managed` are enforced (user and
/// managed layers only, fail closed) by the launcher, the egress proxy and the gateway.
/// The other keys are a read model: nothing reads them to make decisions yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    pub mode: Mode,
    pub strict: Strict,
    /// Refuse to launch an agent unless its hooks are installed as managed hooks.
    pub require_managed: bool,
    pub restore_in_responses: Restore,
    pub providers_allow: Vec<String>,
    pub egress_allow: Vec<String>,
    pub classes: BTreeMap<String, ValueClass>,
    pub pii_sensitivity: PiiSensitivity,
}

impl Policy {
    /// The class a policy layer assigns to an entity type (`DATABASE_URL`, `pii_email`,
    /// ...), if any. An exact name wins; otherwise a `*` wildcard in a name matches any
    /// run of characters (the longest matching pattern wins, ties broken lexically).
    pub fn class_for(&self, entity: &str) -> Option<ValueClass> {
        if let Some(class) = self.classes.get(entity) {
            return Some(*class);
        }
        let mut matches: Vec<(&String, &ValueClass)> =
            self.classes.iter().filter(|(name, _)| glob_match(name, entity)).collect();
        matches.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(b.0)));
        matches.first().map(|(_, class)| **class)
    }
}

/// A simple `*` glob: `*` matches any run of characters.
fn glob_match(pattern: &str, text: &str) -> bool {
    let (p, t) = (pattern.as_bytes(), text.as_bytes());
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && p[pi] == b'*' {
            star = Some(pi);
            pi += 1;
            mark = ti;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

/// The layer a value came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Default,
    Project,
    User,
    Managed,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Default => "default",
            Source::Project => "project",
            Source::User => "user",
            Source::Managed => "managed",
        }
    }
}

/// One key as the layers leave it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub key: String,
    pub value: serde_json::Value,
    pub source: Source,
    pub locked: bool,
}

/// The merged policy, the entries the dashboard shows, and every layer problem.
#[derive(Clone, Debug, Default)]
pub struct Loaded {
    pub policy: Policy,
    pub entries: Vec<Entry>,
    pub errors: Vec<String>,
}

/// Load the three layers for `project`, with the system managed folder.
pub fn load(project: &Path, home: &Path) -> Loaded {
    load_with(project, home, Path::new(MANAGED_POLICY_DIR))
}

/// [`load`] with the managed folder named, for tests and alternate installs.
pub fn load_with(project: &Path, home: &Path, managed: &Path) -> Loaded {
    let mut layers = Layers::default();
    if !project.as_os_str().is_empty() {
        layers.read(Source::Project, &project.join(PROJECT_POLICY_FILE));
    }
    layers.read(Source::User, &home.join(USER_POLICY_FILE));
    match std::fs::read_dir(managed) {
        Ok(dir) => {
            let mut files = Vec::new();
            for entry in dir {
                let entry = match entry {
                    Ok(e) => e,
                    Err(e) => {
                        layers.errors.push(format!("{}: cannot read the managed policy folder: {e}", managed.display()));
                        continue;
                    }
                };
                let p = entry.path();
                if !p.extension().is_some_and(|e| e == "toml") {
                    continue;
                }
                // Symlinks are read (and a dangling one is an error, not silently skipped);
                // anything that is not a file or link to one is reported instead of skipped.
                if entry.file_type().is_ok_and(|t| t.is_file() || t.is_symlink()) {
                    if let Err(e) = std::fs::metadata(&p) {
                        layers.errors.push(format!("{}: cannot read: {e}", p.display()));
                    } else {
                        files.push(p);
                    }
                } else {
                    layers.errors.push(format!("{}: not a regular policy file", p.display()));
                }
            }
            // Sorted so a later file can override an earlier one, like conf.d.
            files.sort();
            for file in files {
                layers.read(Source::Managed, &file);
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => layers.errors.push(format!(
            "{}: cannot read the managed policy folder: {e}",
            managed.display()
        )),
    }
    layers.finish()
}

/// Load the layers a control may enforce: user and managed only, never the
/// agent-writable project file. Returns the policy, or every layer error: a consumer
/// enforcing a control must fail closed rather than trust a partial merge.
pub fn load_enforced(home: &Path, managed: &Path) -> Result<Policy, Vec<String>> {
    load_enforced_loaded(home, managed).map(|loaded| loaded.policy)
}

/// [`load_enforced`] keeping the entries and their sources, so a consumer can tell
/// whether a key was set explicitly by a layer it trusts (the display policy needs
/// this to fall back to its legacy file when no layer sets `restore_in_responses`).
pub fn load_enforced_loaded(home: &Path, managed: &Path) -> Result<Loaded, Vec<String>> {
    let loaded = load_with(Path::new(""), home, managed);
    if loaded.errors.is_empty() {
        Ok(loaded)
    } else {
        Err(loaded.errors)
    }
}

#[derive(Default)]
struct Layers {
    policy: Policy,
    /// Where each effective value came from. `classes.<name>` entries are per class.
    sources: BTreeMap<String, Source>,
    errors: Vec<String>,
}

impl Layers {
    fn read(&mut self, source: Source, path: &Path) {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) => {
                self.error(path, None, format!("cannot read: {e}"));
                return;
            }
        };
        let table: toml::Table = match toml::from_str(&text) {
            Ok(table) => table,
            Err(e) => {
                self.error(path, None, format!("not valid TOML: {e}"));
                return;
            }
        };
        for (key, value) in &table {
            self.key(source, path, key, value);
        }
    }

    fn key(&mut self, source: Source, path: &Path, key: &str, value: &toml::Value) {
        match key {
            "mode" => {
                if let Some(s) = self.string(path, key, value) {
                    match Mode::parse(s) {
                        Some(mode) => {
                            self.policy.mode = mode;
                            self.set(source, "mode");
                        }
                        None => self.error(
                            path,
                            Some(key),
                            format!("unknown mode {s:?} (policy or human_only)"),
                        ),
                    }
                }
            }
            "strict" => {
                if let Some(s) = self.string(path, key, value) {
                    match Strict::parse(s) {
                        Some(strict) => {
                            self.policy.strict = strict;
                            self.set(source, "strict");
                        }
                        None => self.error(
                            path,
                            Some(key),
                            format!("unknown strictness {s:?} (off, preferred or required)"),
                        ),
                    }
                }
            }
            "require_managed" => {
                if let Some(on) = self.boolean(path, key, value) {
                    self.policy.require_managed = on;
                    self.set(source, key);
                }
            }
            "restore_in_responses" => {
                if let Some(s) = self.string(path, key, value) {
                    match Restore::parse(s) {
                        Some(restore) => {
                            self.policy.restore_in_responses = restore;
                            self.set(source, "restore_in_responses");
                        }
                        None => self.error(
                            path,
                            Some(key),
                            format!("unknown value {s:?} (never or display_only)"),
                        ),
                    }
                }
            }
            "pii_sensitivity" => {
                // The project file is agent-writable, so it may never tune a
                // detection control; the key is not even accepted there.
                if source == Source::Project {
                    self.error(path, Some(key), "not accepted in the project layer (set it in policy.toml or a managed file)");
                    return;
                }
                if let Some(s) = self.string(path, key, value) {
                    match PiiSensitivity::parse(s) {
                        Some(sensitivity) => {
                            self.policy.pii_sensitivity = sensitivity;
                            self.set(source, key);
                        }
                        None => self.error(path, Some(key), format!("unknown sensitivity {s:?} (low, standard or high)")),
                    }
                }
            }
            "providers_allow" => {
                if let Some(list) = self.strings(path, key, value) {
                    let bad: Vec<&String> = list.iter().filter(|p| !valid_provider(p)).collect();
                    for p in bad {
                        self.error(path, Some(key), format!("{p:?} is not a provider name (lowercase letters, digits, '.', '_' or '-')"));
                    }
                    if list.iter().all(|p| valid_provider(p)) {
                        self.policy.providers_allow = list.clone();
                        self.set(source, key);
                    }
                }
            }
            "egress_allow" => {
                if let Some(list) = self.strings(path, key, value) {
                    for host in list.iter().filter(|h| !valid_host(h)) {
                        self.error(path, Some(key), format!("{host:?} is not a hostname (lowercase, no scheme, path, port or space)"));
                    }
                    if list.iter().all(|h| valid_host(h)) {
                        self.policy.egress_allow = list.clone();
                        self.set(source, key);
                    }
                }
            }
            "classes" => {
                let Some(table) = value.as_table() else {
                    self.error(
                        path,
                        Some(key),
                        "expected a table of class names to use_only, reversible or redact",
                    );
                    return;
                };
                for (name, class) in table {
                    if name.trim().is_empty() || name.chars().any(char::is_control) {
                        self.error(path, Some(key), format!("{name:?} is not a class name"));
                        continue;
                    }
                    let Some(class) = class.as_str().and_then(|s| s.parse::<ValueClass>().ok())
                    else {
                        self.error(
                            path,
                            Some(key),
                            format!("{name}: expected use_only, reversible or redact"),
                        );
                        continue;
                    };
                    self.policy.classes.insert(name.clone(), class);
                    self.set(source, &format!("classes.{name}"));
                }
            }
            other => self.error(path, Some(other), "unknown policy key"),
        }
    }

    /// A string value, or an error when the key is not one.
    fn string<'a>(&mut self, path: &Path, key: &str, value: &'a toml::Value) -> Option<&'a str> {
        match value.as_str() {
            Some(s) => Some(s),
            None => {
                self.error(path, Some(key), "expected a string");
                None
            }
        }
    }

    /// An array of strings, or an error when the key is not one.
    fn strings(&mut self, path: &Path, key: &str, value: &toml::Value) -> Option<Vec<String>> {
        let Some(items) = value.as_array() else {
            self.error(path, Some(key), "expected an array of strings");
            return None;
        };
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            match item.as_str() {
                Some(s) => out.push(s.to_string()),
                None => {
                    self.error(path, Some(key), "expected an array of strings");
                    return None;
                }
            }
        }
        Some(out)
    }

    /// A boolean value, or an error when the key is not one.
    fn boolean(&mut self, path: &Path, key: &str, value: &toml::Value) -> Option<bool> {
        match value.as_bool() {
            Some(b) => Some(b),
            None => {
                self.error(path, Some(key), "expected true or false");
                None
            }
        }
    }

    fn set(&mut self, source: Source, key: &str) {
        self.sources.insert(key.to_string(), source);
    }

    fn error(&mut self, path: &Path, key: Option<&str>, why: impl std::fmt::Display) {
        self.errors.push(match key {
            Some(key) => format!("{}: {key}: {why}", path.display()),
            None => format!("{}: {why}", path.display()),
        });
    }

    fn finish(self) -> Loaded {
        let mut entries = Vec::new();
        for (key, value) in [
            ("mode", json!(self.policy.mode.as_str())),
            ("strict", json!(self.policy.strict.as_str())),
            ("require_managed", json!(self.policy.require_managed)),
            (
                "restore_in_responses",
                json!(self.policy.restore_in_responses.as_str()),
            ),
            ("pii_sensitivity", json!(self.policy.pii_sensitivity.as_str())),
            ("providers_allow", json!(self.policy.providers_allow)),
            ("egress_allow", json!(self.policy.egress_allow)),
        ] {
            entries.push(self.entry(key, value));
        }
        // Classes have no default rows: each entry exists because a layer set it.
        for (name, class) in &self.policy.classes {
            entries.push(self.entry(&format!("classes.{name}"), json!(class.as_str())));
        }
        Loaded {
            policy: self.policy,
            entries,
            errors: self.errors,
        }
    }

    fn entry(&self, key: &str, value: serde_json::Value) -> Entry {
        let source = self.sources.get(key).copied().unwrap_or(Source::Default);
        Entry {
            key: key.to_string(),
            value,
            source,
            locked: source == Source::Managed,
        }
    }
}

/// A provider name: lowercase, and no punctuation that is not part of a real name.
fn valid_provider(p: &str) -> bool {
    !p.is_empty()
        && p.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        })
}

/// A hostname as the egress allow list takes it: lowercase, no scheme, path, port or space.
pub fn valid_host(h: &str) -> bool {
    !h.is_empty()
        && h == h.to_ascii_lowercase()
        && !h.contains("://")
        && !h.contains('/')
        && !h.contains(':')
        && !h.chars().any(char::is_whitespace)
}

impl Core {
    /// The policy the daemon may enforce: user and managed layers only, every error
    /// joined into one message. Consumers fail closed on `Err`.
    pub(crate) fn enforced_policy(&self) -> Result<Policy, String> {
        load_enforced(&self.home, Path::new(MANAGED_POLICY_DIR)).map_err(|errors| errors.join("; "))
    }

    /// Merge the policy layers for `project` for the read model. `egress_allow` and
    /// `providers_allow` are enforced in the processes that act on them, from the user
    /// and managed layers only ([`load_enforced`]). An empty project reads just the
    /// user and managed layers.
    pub(crate) fn policy_get(&self, project: &str) -> vb_ipc::Outcome {
        if project.len() > crate::core::MAX_PROJECT {
            return vb_ipc::Outcome::err(
                vb_ipc::code::BAD_REQUEST,
                format!("project must be at most {} bytes", crate::core::MAX_PROJECT),
            );
        }
        let loaded = load(Path::new(project), &self.home);
        vb_ipc::Outcome::ok(&PolicyData {
            entries: loaded
                .entries
                .into_iter()
                .map(|e| vb_ipc::PolicyEntry {
                    key: e.key,
                    value: e.value,
                    source: e.source.as_str().to_string(),
                    locked: e.locked,
                })
                .collect(),
            errors: loaded.errors,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn entry<'a>(loaded: &'a Loaded, key: &str) -> &'a Entry {
        loaded
            .entries
            .iter()
            .find(|e| e.key == key)
            .unwrap_or_else(|| panic!("no entry {key}: {:?}", loaded.entries))
    }

    #[test]
    fn with_no_files_every_default_is_shown() {
        let d = tempfile::tempdir().unwrap();
        let loaded = load_with(
            &d.path().join("p"),
            &d.path().join("home"),
            &d.path().join("managed"),
        );
        assert_eq!(loaded.policy, Policy::default());
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
        let keys: Vec<&str> = loaded.entries.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "mode",
                "strict",
                "require_managed",
                "restore_in_responses",
                "pii_sensitivity",
                "providers_allow",
                "egress_allow"
            ]
        );
        assert!(
            loaded
                .entries
                .iter()
                .all(|e| e.source == Source::Default && !e.locked)
        );
        assert_eq!(
            (
                entry(&loaded, "mode").value.clone(),
                entry(&loaded, "strict").value.clone()
            ),
            (json!("policy"), json!("off"))
        );
        assert_eq!(entry(&loaded, "egress_allow").value, json!([]));
    }

    #[test]
    fn the_highest_layer_wins_and_a_managed_key_is_locked() {
        let d = tempfile::tempdir().unwrap();
        let (project, home, managed) = (
            d.path().join("p"),
            d.path().join("home"),
            d.path().join("managed"),
        );
        write(
            &project.join(PROJECT_POLICY_FILE),
            "mode = \"human_only\"\nstrict = \"preferred\"\nproviders_allow = [\"openai\"]\n[classes]\nDATABASE_URL = \"use_only\"\n",
        );
        write(
            &home.join(USER_POLICY_FILE),
            "mode = \"policy\"\negress_allow = [\"github.com\"]\n[classes]\nDATABASE_URL = \"reversible\"\n",
        );
        write(&managed.join("20-strict.toml"), "strict = \"required\"\n");
        write(&managed.join("10-mode.toml"), "mode = \"human_only\"\n");
        let loaded = load_with(&project, &home, &managed);
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
        // Managed beats user beats project.
        assert_eq!(entry(&loaded, "mode").value, json!("human_only"));
        assert_eq!(
            (entry(&loaded, "mode").source, entry(&loaded, "mode").locked),
            (Source::Managed, true)
        );
        assert_eq!(entry(&loaded, "strict").value, json!("required"));
        assert!(entry(&loaded, "strict").locked);
        // User beats project.
        assert_eq!(entry(&loaded, "egress_allow").value, json!(["github.com"]));
        assert_eq!(entry(&loaded, "egress_allow").source, Source::User);
        assert_eq!(
            entry(&loaded, "classes.DATABASE_URL").value,
            json!("reversible")
        );
        // Project only.
        assert_eq!(entry(&loaded, "providers_allow").value, json!(["openai"]));
        assert_eq!(
            (
                entry(&loaded, "providers_allow").source,
                entry(&loaded, "providers_allow").locked
            ),
            (Source::Project, false)
        );
        assert_eq!(
            loaded.policy.classes.get("DATABASE_URL"),
            Some(&ValueClass::Reversible)
        );
    }

    #[test]
    fn managed_files_are_sorted_so_the_last_one_wins() {
        let d = tempfile::tempdir().unwrap();
        let managed = d.path().join("managed");
        write(&managed.join("a.toml"), "strict = \"preferred\"\n");
        write(&managed.join("b.toml"), "strict = \"required\"\n");
        write(&managed.join("ignored.conf"), "strict = \"off\"\n");
        let loaded = load_with(&d.path().join("p"), &d.path().join("home"), &managed);
        assert_eq!(entry(&loaded, "strict").value, json!("required"));
        assert_eq!(entry(&loaded, "strict").source, Source::Managed);
    }

    #[test]
    fn pii_sensitivity_is_accepted_from_user_and_managed_never_project() {
        let d = tempfile::tempdir().unwrap();
        let (project, home, managed) = (d.path().join("p"), d.path().join("home"), d.path().join("managed"));

        // Default is standard.
        let loaded = load_with(&project, &home, &managed);
        assert_eq!(loaded.policy.pii_sensitivity, PiiSensitivity::Standard);
        assert_eq!(entry(&loaded, "pii_sensitivity").source, Source::Default);

        // User sets it; managed overrides it.
        write(&home.join(USER_POLICY_FILE), "pii_sensitivity = \"high\"\n");
        let loaded = load_with(&project, &home, &managed);
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
        assert_eq!(loaded.policy.pii_sensitivity, PiiSensitivity::High);
        assert_eq!(entry(&loaded, "pii_sensitivity").source, Source::User);
        write(&managed.join("10-pii.toml"), "pii_sensitivity = \"low\"\n");
        let loaded = load_with(&project, &home, &managed);
        assert_eq!(loaded.policy.pii_sensitivity, PiiSensitivity::Low);
        assert_eq!(entry(&loaded, "pii_sensitivity").source, Source::Managed);
        assert!(entry(&loaded, "pii_sensitivity").locked);

        // The project layer is rejected, and none of its keys are applied.
        write(&project.join(PROJECT_POLICY_FILE), "pii_sensitivity = \"high\"\n");
        let loaded = load_with(&project, &home, &managed);
        assert_eq!(loaded.policy.pii_sensitivity, PiiSensitivity::Low);
        assert_eq!(
            entry(&loaded, "pii_sensitivity").source,
            Source::Managed,
            "a project-layer value never wins"
        );
        assert!(
            loaded.errors.iter().any(|e| e.contains("pii_sensitivity") && e.contains("project")),
            "{:?}",
            loaded.errors
        );
        // The enforced view never reads the project file, so it stays clean.
        assert!(load_enforced(&home, &managed).is_ok());

        // An unknown value is reported and not applied.
        write(&home.join(USER_POLICY_FILE), "pii_sensitivity = \"paranoid\"\n");
        let loaded = load_with(&d.path().join("empty"), &home, &d.path().join("no-managed"));
        assert_eq!(loaded.policy.pii_sensitivity, PiiSensitivity::Standard);
        assert!(
            loaded.errors.iter().any(|e| e.contains("pii_sensitivity") && e.contains("paranoid")),
            "{:?}",
            loaded.errors
        );
    }

    #[test]
    fn enforced_loading_skips_the_project_layer_and_fails_closed() {
        let d = tempfile::tempdir().unwrap();
        let (home, managed) = (d.path().join("home"), d.path().join("managed"));
        write(&home.join(USER_POLICY_FILE), "egress_allow = [\"github.com\"]\n");
        let policy = load_enforced(&home, &managed).unwrap();
        assert_eq!(policy.egress_allow, ["github.com"]);
        write(&managed.join("10-bad.toml"), "providers_allow = [\"OpenAI\"]\n");
        let errors = load_enforced(&home, &managed).unwrap_err();
        assert!(
            errors.iter().any(|e| e.contains("10-bad.toml") && e.contains("providers_allow")),
            "{errors:?}"
        );
    }

    #[test]
    fn an_invalid_file_is_an_error_naming_the_file_and_key_and_is_not_applied() {
        let d = tempfile::tempdir().unwrap();
        let (project, home) = (d.path().join("p"), d.path().join("home"));
        let file = project.join(PROJECT_POLICY_FILE);
        write(&file, "mode = \"bogus\"\nstrict = \"required\"\n");
        let loaded = load_with(&project, &home, &d.path().join("managed"));
        assert_eq!(
            entry(&loaded, "mode").value,
            json!("policy"),
            "the bad value is not applied"
        );
        assert_eq!(
            entry(&loaded, "strict").value,
            json!("required"),
            "the good key beside it is"
        );
        assert_eq!(loaded.errors.len(), 1);
        assert!(
            loaded.errors[0].contains(&file.display().to_string())
                && loaded.errors[0].contains("mode"),
            "{:?}",
            loaded.errors
        );

        write(&home.join(USER_POLICY_FILE), "not = toml\n");
        let loaded = load_with(&project, &home, &d.path().join("managed"));
        assert!(
            loaded.errors.iter().any(|e| e.contains("not valid TOML")),
            "{:?}",
            loaded.errors
        );

        write(&home.join(USER_POLICY_FILE), "stric = \"required\"\n");
        let loaded = load_with(&project, &home, &d.path().join("managed"));
        assert!(
            loaded
                .errors
                .iter()
                .any(|e| e.contains("stric") && e.contains("unknown policy key")),
            "{:?}",
            loaded.errors
        );

        write(&home.join(USER_POLICY_FILE), "mode = 1\n");
        let loaded = load_with(&project, &home, &d.path().join("managed"));
        assert!(
            loaded
                .errors
                .iter()
                .any(|e| e.contains("mode") && e.contains("expected a string")),
            "{:?}",
            loaded.errors
        );
    }

    #[test]
    fn hosts_and_providers_are_validated() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let file = home.join(USER_POLICY_FILE);
        for (text, ok) in [
            (
                "egress_allow = [\"github.com\", \"registry.npmjs.org\"]\n",
                true,
            ),
            ("egress_allow = [\"GitHub.com\"]\n", false),
            ("egress_allow = [\"https://github.com\"]\n", false),
            ("egress_allow = [\"github.com/api\"]\n", false),
            ("egress_allow = [\"github.com 443\"]\n", false),
            ("egress_allow = [\"github.com:443\"]\n", false),
            ("egress_allow = []\n", true),
            ("providers_allow = [\"anthropic\", \"openai\"]\n", true),
            ("providers_allow = [\"Anthropic\"]\n", false),
            ("providers_allow = [\"openai/gpt\"]\n", false),
            ("providers_allow = \"openai\"\n", false),
        ] {
            write(&file, text);
            let loaded = load_with(&d.path().join("p"), &home, &d.path().join("managed"));
            assert_eq!(
                loaded.errors.is_empty(),
                ok,
                "{text:?}: {:?}",
                loaded.errors
            );
        }
    }

    #[test]
    fn classes_are_validated_per_name() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("home").join(USER_POLICY_FILE);
        write(
            &file,
            "[classes]\nA = \"use_only\"\nB = \"reversible\"\nC = \"redact\"\nD = \"allow\"\n",
        );
        let loaded = load_with(
            &d.path().join("p"),
            &d.path().join("home"),
            &d.path().join("managed"),
        );
        assert_eq!(loaded.policy.classes.len(), 3);
        assert_eq!(loaded.errors.len(), 1);
        assert!(
            loaded.errors[0].contains("D") && loaded.errors[0].contains("classes"),
            "{:?}",
            loaded.errors
        );
        assert_eq!(entry(&loaded, "classes.C").value, json!("redact"));
        assert!(!loaded.entries.iter().any(|e| e.key == "classes.D"));

        write(&file, "classes = [\"use_only\"]\n");
        let loaded = load_with(
            &d.path().join("p"),
            &d.path().join("home"),
            &d.path().join("managed"),
        );
        assert!(
            loaded.errors[0].contains("expected a table"),
            "{:?}",
            loaded.errors
        );
    }

    #[test]
    fn require_managed_merges_by_layer_and_the_project_layer_never_enforces_it() {
        let d = tempfile::tempdir().unwrap();
        let (project, home, managed) = (d.path().join("p"), d.path().join("home"), d.path().join("managed"));

        // Default is off.
        let loaded = load_with(&project, &home, &managed);
        assert!(!loaded.policy.require_managed);
        assert_eq!(entry(&loaded, "require_managed").value, json!(false));
        assert_eq!(entry(&loaded, "require_managed").source, Source::Default);

        // The project layer is a read model: it shows the value, but enforcement never sees it.
        write(&project.join(PROJECT_POLICY_FILE), "require_managed = true\n");
        let loaded = load_with(&project, &home, &managed);
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
        assert!(loaded.policy.require_managed);
        assert_eq!(entry(&loaded, "require_managed").source, Source::Project);
        assert!(!entry(&loaded, "require_managed").locked);
        assert!(!load_enforced(&home, &managed).unwrap().require_managed, "the project layer was enforced");

        // User and managed layers do enforce it, the managed one winning and locking the key.
        write(&home.join(USER_POLICY_FILE), "require_managed = true\n");
        assert!(load_enforced(&home, &managed).unwrap().require_managed);
        write(&managed.join("10-managed.toml"), "require_managed = false\n");
        let loaded = load_with(&project, &home, &managed);
        assert!(!loaded.policy.require_managed, "managed beats user");
        assert_eq!(entry(&loaded, "require_managed").source, Source::Managed);
        assert!(entry(&loaded, "require_managed").locked);
        assert!(!load_enforced(&home, &managed).unwrap().require_managed);

        // A non-boolean value is reported and not applied.
        write(&home.join(USER_POLICY_FILE), "require_managed = \"yes\"\n");
        let loaded = load_with(&d.path().join("empty"), &home, &d.path().join("no-managed"));
        assert!(!loaded.policy.require_managed);
        assert!(loaded.errors.iter().any(|e| e.contains("require_managed") && e.contains("expected true or false")), "{:?}", loaded.errors);
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_managed_symlink_is_an_error_not_skipped() {
        let d = tempfile::tempdir().unwrap();
        let managed = d.path().join("managed");
        std::fs::create_dir_all(&managed).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(d.path().join("missing.toml"), managed.join("x.toml")).unwrap();
        let loaded = load_with(&d.path().join("p"), &d.path().join("home"), &managed);
        assert!(!loaded.errors.is_empty(), "a dangling managed policy link was silently ignored");
    }
}
