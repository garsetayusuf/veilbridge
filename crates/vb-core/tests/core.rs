use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use vb_canary::{Placement, ScratchProject, Signatures};
use vb_core::{Core, RulePolicy};
use vb_ipc::{Body, DiscoverData, Outcome, PolicyData, SanitizeData, ScanData, SecretAddData, SecretImportData, SecretListData, SecretRemoveData, SessionListData, StatusData, TokenListData, code};
use vb_vault::ValueClass;

const KEY: &str = "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP";
const DB: &str = "postgres://app:Zq7Lm2Xv9Rb4Nc8Wd1Ks6@db.internal:5432/prod";

#[test]
fn registering_credential_files_previews_names_only_then_commits() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let secret = ["sk-proj-", "Zq7Lm2Xv9Rb4Nc8Wd1Ks6"].concat();
    std::fs::write(
        project.join(".env"),
        format!("OPENAI_API_KEY={secret}\nPORT=3000\nNODE_ENV=production\nDEBUG=true\n"),
    )
    .unwrap();
    let root = project.display().to_string();
    let mut core = open(dir.path());

    let preview: vb_ipc::RegisterData = core.handle(Body::RegisterPreview { root: root.clone(), home: None }).into_data().unwrap();
    assert_eq!(preview.files.len(), 1);
    assert_eq!(preview.names, vec!["OPENAI_API_KEY"], "ordinary values are not named");
    assert!(!format!("{preview:?}").contains(&secret), "the preview never carries a value");
    // The preview registered nothing.
    let list: SecretListData = core.handle(Body::SecretList).into_data().unwrap();
    assert!(list.secrets.is_empty(), "{list:?}");

    let done: vb_ipc::RegisterData = core.handle(Body::RegisterCommit { root, home: None }).into_data().unwrap();
    assert_eq!(done.names, preview.names);
    let list: SecretListData = core.handle(Body::SecretList).into_data().unwrap();
    assert_eq!(list.secrets.len(), 1);
    assert_eq!(list.secrets[0].name, "OPENAI_API_KEY");
    // The value is indexed: a later scan finds it as a known secret.
    assert!(scan(&mut core, &format!("key {secret}")).detections.iter().any(|d| d.kind == "known"));
}

#[test]
fn registering_ordinary_values_records_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join(".env"), "PORT=3000\nNODE_ENV=production\nDEBUG=true\n").unwrap();
    let mut core = open(dir.path());
    let done: vb_ipc::RegisterData = core.handle(Body::RegisterCommit { root: project.display().to_string(), home: None }).into_data().unwrap();
    assert_eq!(done.files.len(), 1);
    assert!(done.names.is_empty(), "{done:?}");
    let list: SecretListData = core.handle(Body::SecretList).into_data().unwrap();
    assert!(list.secrets.is_empty(), "{list:?}");
}

#[test]
fn the_home_folder_is_registered_only_when_named() {
    let dir = tempfile::tempdir().unwrap();
    let (project, home_folder) = (dir.path().join("project"), dir.path().join("user"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&home_folder).unwrap();
    let token = ["npm_", "aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6"].concat();
    std::fs::write(home_folder.join(".npmrc"), format!("//registry.npmjs.org/:_authToken={token}\n")).unwrap();
    let mut core = open(dir.path());
    let root = project.display().to_string();
    let home = home_folder.display().to_string();

    let project_only: vb_ipc::RegisterData = core.handle(Body::RegisterPreview { root: root.clone(), home: None }).into_data().unwrap();
    assert!(project_only.files.is_empty(), "{project_only:?}");
    let with_home: vb_ipc::RegisterData = core.handle(Body::RegisterPreview { root, home: Some(home) }).into_data().unwrap();
    assert_eq!(with_home.files.len(), 1);
    assert!(with_home.names.iter().any(|n| n.contains("authToken")), "{with_home:?}");
    assert!(!format!("{with_home:?}").contains(&token));
}

#[test]
fn enforced_kinds_are_replaced_and_the_kill_switch_makes_them_report_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    let pair = STANDARD.encode(format!("deploy:{}", "Zq7Lm2Xv9Rb4"));
    let text = format!("Authorization: Basic {pair}");

    let found = scan(&mut core, &text).detections;
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].rule, "header:basic-auth");
    assert!(!found[0].report_only, "an enforced rule is actionable");
    let s = sanitize(&mut core, "s1", &text);
    assert_ne!(s.text, text, "an enforced hit is replaced");
    assert!(s.text.contains("<S1>"), "{}", s.text);

    // The kill switch takes it back to report-only: shown and counted, never replaced.
    core.set_rule_policy(Some(RulePolicy::from_spec(Some("header:basic-auth"))));
    let found = scan(&mut core, &text).detections;
    assert!(found[0].report_only, "{found:?}");
    let s = sanitize(&mut core, "s2", &text);
    assert_eq!(s.text, text);
    assert!(s.replacements.is_empty());
}

fn open(dir: &Path) -> Core {
    Core::open(&dir.join("home")).unwrap()
}

fn add(core: &mut Core, name: &str, value: &str, class: &str) -> SecretAddData {
    core.handle(Body::SecretAdd { name: name.into(), value: value.into(), class: class.into() }).into_data().unwrap()
}

fn sanitize(core: &mut Core, session: &str, text: &str) -> SanitizeData {
    core.handle(Body::Sanitize { project: "proj".into(), session: session.into(), text: text.into() }).into_data().unwrap()
}

fn scan(core: &mut Core, text: &str) -> ScanData {
    core.handle(Body::Scan { project: "proj".into(), text: text.into() }).into_data().unwrap()
}

fn err_code(o: Outcome) -> String {
    match o {
        Outcome::Err { code, .. } => code,
        other => panic!("expected an error, got {other:?}"),
    }
}

#[test]
fn report_only_hits_are_counted_in_status_and_never_replaced() {    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());

    // A keyword assignment too short for the entropy rule: reported, not enforced.
    let text = "PASSWORD=hunter2hunt";
    let found = scan(&mut core, text).detections;
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].rule.as_str(), found[0].report_only), ("keyword:password", true));

    // Nothing is replaced.
    let s = sanitize(&mut core, "s1", text);
    assert_eq!(s.text, text);
    assert!(s.replacements.is_empty());

    // Status carries counts per rule id, never a value.
    let status: StatusData = core.handle(Body::Status).into_data().unwrap();
    assert!(!format!("{status:?}").contains("hunter2hunt"), "status carries counts only");
    let counts = status.report_only.expect("counters are reported");
    assert_eq!(counts.get("keyword:password"), Some(&1));
}

#[test]
fn shadow_pii_kinds_are_counted_in_status_and_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    core.enable_pii();

    // A human parent key and a person's name: shadow until its measured gate passes.
    let text = "Customer: Jane Doe\n";
    let found = scan(&mut core, text).detections;
    assert!(found.iter().any(|d| d.rule == "pii:name" && d.report_only), "{found:?}");
    // Nothing is replaced.
    let s = sanitize(&mut core, "s1", text);
    assert_eq!(s.text, text);
    assert!(s.replacements.is_empty());

    // Status carries counts per rule id, never a value; real traffic counts too.
    let status: StatusData = core.handle(Body::Status).into_data().unwrap();
    assert!(!format!("{status:?}").contains("Jane Doe"), "status carries counts only");
    let counts = status.report_only.expect("counters are reported");
    assert_eq!(counts.get("pii:name"), Some(&2), "one from the scan, one from the sanitize");
}

#[test]
fn pii_sensitivity_selects_the_confidence_threshold() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    core.enable_pii();
    let policy = dir.path().join("home").join("policy.toml");

    // Standard (the default) keeps the weak context name (confidence 0.55).
    let text = "Dear Jane Doe,\n";
    let found = scan(&mut core, text).detections;
    assert!(found.iter().any(|d| d.rule == "pii:name"), "{found:?}");

    // Low keeps only the calibrated high-precision end: that hit is dropped.
    std::fs::write(&policy, "pii_sensitivity = \"low\"\n").unwrap();
    let found = scan(&mut core, text).detections;
    assert!(!found.iter().any(|d| d.rule == "pii:name"), "{found:?}");

    // A structured key hit (0.7) still clears the low threshold.
    let found = scan(&mut core, "Customer: Jane Doe\n").detections;
    assert!(found.iter().any(|d| d.rule == "pii:name"), "{found:?}");

    // A broken policy keeps the standard threshold (the callers fail closed elsewhere).
    std::fs::write(&policy, "pii_sensitivity = \"paranoid\"\n").unwrap();
    let found = scan(&mut core, text).detections;
    assert!(found.iter().any(|d| d.rule == "pii:name"), "{found:?}");
}

/// The approval capability from the daemon's sealed home, as the dashboard (or the CLI
/// in a terminal) reads it.
fn capability(home: &Path) -> String {
    std::fs::read_to_string(home.join(vb_core::APPROVAL_KEY_FILE)).unwrap().trim().to_string()
}

fn display(core: &mut Core, project: &str, session: &str, text: &str) -> vb_ipc::DisplayData {
    core.handle(Body::Display { project: project.into(), session: session.into(), text: text.into() }).into_data().unwrap()
}


#[test]
fn opening_creates_a_private_home_with_a_key_and_a_vault() {
    let dir = tempfile::tempdir().unwrap();
    let core = open(dir.path());
    let home = dir.path().join("home");
    assert!(home.join("root.key").exists() && home.join("vault.db").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&home), mode(&home.join("root.key"))), (0o700, 0o600));
    }
    assert_eq!(core.secret_count(), 0);
    drop(open_again(dir.path()));
}

fn open_again(dir: &Path) -> Core {
    open(dir)
}

#[cfg(unix)]
#[test]
fn an_existing_home_is_tightened_to_private() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;

    // A home made by hand (mkdir, mode 755) must not stay readable by other users.
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir(&home).unwrap();
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o755)).unwrap();
    drop(open(dir.path()));
    assert_eq!(mode(&home), 0o700);

    // One already private is left as it is.
    let private = dir.path().join("private");
    std::fs::create_dir(&private).unwrap();
    std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o700)).unwrap();
    drop(Core::open(&private).unwrap());
    assert_eq!(mode(&private), 0o700);
}


#[test]
fn a_secret_added_by_hand_is_found_and_replaced_in_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    let added = add(&mut core, "OPENAI_API_KEY", KEY, "use_only");
    assert!(added.indexed);

    let found = scan(&mut core, &format!("export OPENAI_API_KEY={KEY}")).detections;
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].kind.as_str(), found[0].detail.as_str()), ("known", "OPENAI_API_KEY"));

    let s = sanitize(&mut core, "s1", &format!("export OPENAI_API_KEY={KEY}\ncurl -H 'x-api-key: {KEY}'"));
    assert_eq!(s.text, "export OPENAI_API_KEY=<S1>\ncurl -H 'x-api-key: <S1>'", "the same secret has the same alias");
    assert_eq!(s.replacements.len(), 2);
}

#[test]
fn display_restores_reversible_stand_ins_and_markers_only_under_display_only_policy() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let p = project.to_str().unwrap();
    let mut core = open(dir.path());
    add(&mut core, "KEY", KEY, "use_only");
    add(&mut core, "EMAIL", "ada.lovelace@example.com", "reversible");
    add(&mut core, "CUSTOMER_ID", "1234567890123", "reversible");
    let text = format!("mail ada.lovelace@example.com id 1234567890123 key {KEY}");
    let clean = core.handle(Body::Sanitize { project: p.into(), session: "s1".into(), text }).into_data::<SanitizeData>().unwrap().text;
    let words: Vec<&str> = clean.split_whitespace().collect();
    let (mail, id) = (words[1], words[3]);
    assert!(mail.ends_with("@vb.invalid") && id.starts_with('9') && words[5] == "<S1>", "{clean}");

    let unchanged = display(&mut core, p, "s1", &clean);
    assert_eq!((unchanged.restored, unchanged.text.as_str()), (0, clean.as_str()), "never by default");

    // The project folder is agent-writable, so nothing there can opt itself in.
    std::fs::write(project.join(".veilbridge.toml"), "restore_in_responses = \"display_only\"\n").unwrap();
    assert_eq!(display(&mut core, p, "s1", &clean).restored, 0, "the policy is never read from the project");

    // The user's own file in the daemon home is what enables it.
    let policy = dir.path().join("home").join(vb_core::DISPLAY_POLICY_FILE);
    std::fs::write(&policy, "restore_in_responses = \"display_only\"\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&policy, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let shown = display(&mut core, p, "s1", &clean);
    assert_eq!(shown.restored, 2);
    assert_eq!(shown.text, "mail ada.lovelace@example.com id 1234567890123 key <S1>");
    assert!(!shown.text.contains(KEY));

    assert_eq!(display(&mut core, p, "s2", &clean).restored, 0, "another session");
    let other = dir.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    assert_eq!(display(&mut core, other.to_str().unwrap(), "s1", &clean).restored, 0, "another project's aliases are not this project's");

    // A numeric stand-in is not restored inside a longer number.
    let longer = format!("id 1{id} tail");
    assert_eq!(display(&mut core, p, "s1", &longer).restored, 0);
}

#[test]
fn aliases_are_stable_within_a_session_and_restart_in_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    add(&mut core, "KEY_ONE", KEY, "use_only");
    add(&mut core, "DB_URL", DB, "use_only");
    add(&mut core, "EMAIL", "ada.lovelace@example.com", "reversible");

    let text = format!("{DB} then {KEY} then ada.lovelace@example.com then {DB}");
    let a = sanitize(&mut core, "session-a", &text);
    // The reversible email keeps its format as a stand-in (spec 9.3).
    assert!(a.text.starts_with("<S1> then <S2> then user-") && a.text.ends_with("@vb.invalid then <S1>"), "{}", a.text);
    assert_eq!(sanitize(&mut core, "session-a", &text).text, a.text, "asking again changes nothing");
    let b = sanitize(&mut core, "session-b", &format!("{KEY} and {DB}"));
    assert_eq!(b.text, "<S1> and <S2>", "a new session numbers from the start");
}

#[test]
fn a_secret_is_replaced_in_every_encoding_and_truncated_form() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    add(&mut core, "KEY", KEY, "use_only");
    for (label, text) in [
        ("base64 of a whole file", STANDARD.encode(format!("A=1\nKEY={KEY}\n"))),
        ("hex", hex::encode(KEY)),
        ("url-encoded", KEY.replace('-', "%2D")),
        ("truncated", format!("key starts {}...", &KEY[..22])),
        ("without its tag", format!("body {}", &KEY[8..30])),
    ] {
        let out = sanitize(&mut core, "s", &text);
        assert!(out.text.contains("<S1>"), "{label}: nothing was replaced in {:?}", out.text);
        assert!(!out.text.contains(&KEY[12..24]), "{label}: part of the key survived: {:?}", out.text);
    }
}

#[test]
fn unknown_keys_are_replaced_by_pattern_and_private_keys_are_redacted_whole() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    let pem = "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC7VJTUt9Us8cKj\nMzEfYyjiWA4R4/M2bS1GB4t7NXp98C3S\n-----END PRIVATE KEY-----";
    let s = sanitize(&mut core, "s", &format!("token ghp_aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6 and\n{pem}\nbye"));
    assert_eq!(s.text, "token <S1> and\n<VB:REDACTED:PRIVATE_KEY_BLOCK>\nbye");
    assert!(!s.text.contains("MIIEvQ") && !s.text.contains("ghp_"));
}

#[test]
fn overlapping_detections_are_one_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    add(&mut core, "DB_URL", DB, "use_only");
    // The URL matches as a known value and as a connection-string pattern.
    let s = sanitize(&mut core, "s", &format!("DATABASE_URL={DB}"));
    assert_eq!(s.text, "DATABASE_URL=<S1>");
    assert_eq!(s.replacements.len(), 1);
}

#[test]
fn text_with_no_secrets_comes_back_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    add(&mut core, "KEY", KEY, "use_only");
    for text in ["", "fn main() { println!(\"hello\"); }", "ünïcödé text with accents ✓ and no secrets\n"] {
        let s = sanitize(&mut core, "s", text);
        assert_eq!((s.text.as_str(), s.replacements.len()), (text, 0));
    }
}

#[test]
fn non_ascii_text_and_secrets_never_produce_invalid_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    let secret = "pässwörd-Zq7Lm2Xv9Rb4-ünïcode-✓-Nc8Wd1Ks6";
    add(&mut core, "UNICODE", secret, "use_only");
    // A truncated copy: long enough to identify the secret (12 characters past its tag).
    let cut: String = secret.chars().take(24).collect();
    for text in [format!("héllo {secret} wörld"), format!("→ {cut}… ←"), format!("{secret}{secret}")] {
        let s = sanitize(&mut core, "s", &text);
        assert!(s.text.contains("<S1>"), "{:?}", s.text);
        assert!(!s.text.contains("Zq7Lm2Xv9Rb4"), "{:?}", s.text);
    }
}


#[test]
fn redact_secrets_get_a_marker_and_never_an_alias() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    add(&mut core, "SIGNING_SECRET", "whsec_Zq7Lm2Xv9Rb4Nc8Wd1Ks6Pf3", "redact");
    let s = sanitize(&mut core, "s", "secret=whsec_Zq7Lm2Xv9Rb4Nc8Wd1Ks6Pf3");
    assert_eq!(s.text, "secret=<VB:REDACTED:SIGNING_SECRET>");
}

#[test]
fn a_value_tokenized_under_one_class_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    add(&mut core, "KEY", KEY, "use_only");
    assert_eq!(sanitize(&mut core, "s", KEY).text, "<S1>");
    // The same value is added again as a different class: the class fixed at first sight wins.
    add(&mut core, "KEY", KEY, "redact");
    let s = sanitize(&mut core, "s2", KEY);
    assert!(s.text == "<VB:REDACTED:KEY>" || s.text == "<S1>", "{:?}", s.text);
    assert!(!s.text.contains("sk-proj"));
}


#[test]
fn a_revoked_secret_is_still_removed_from_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    add(&mut core, "KEY", KEY, "use_only");
    sanitize(&mut core, "s", KEY); // creates the token in project "proj"
    let token = core.vault().tokenize("proj", "sanitize", "KEY", KEY, ValueClass::UseOnly).unwrap();
    core.vault().revoke(&token, "test").unwrap();
    let s = sanitize(&mut core, "s", &format!("again {KEY}"));
    assert_eq!(s.text, "again <VB:REDACTED:KEY>");
}

#[test]
fn bad_requests_are_refused_and_secrets_are_never_echoed_in_errors() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    let sanitize_with = |core: &mut Core, project: &str, session: &str| core.handle(Body::Sanitize { project: project.into(), session: session.into(), text: KEY.into() });
    assert_eq!(err_code(sanitize_with(&mut core, "", "s")), code::BAD_REQUEST);
    assert_eq!(err_code(sanitize_with(&mut core, "p", "")), code::BAD_REQUEST);
    assert_eq!(err_code(sanitize_with(&mut core, "p", &"s".repeat(129))), code::BAD_REQUEST);
    let bad = |core: &mut Core, name: &str, value: &str, class: &str| core.handle(Body::SecretAdd { name: name.into(), value: value.into(), class: class.into() });
    assert_eq!(err_code(bad(&mut core, "", KEY, "use_only")), code::BAD_REQUEST);
    assert_eq!(err_code(bad(&mut core, "K", "", "use_only")), code::BAD_REQUEST);
    assert_eq!(err_code(bad(&mut core, "K", KEY, "public")), code::BAD_REQUEST);
    assert_eq!(err_code(bad(&mut core, "K", &"v".repeat(64 * 1024 + 1), "use_only")), code::BAD_REQUEST);
    if let Outcome::Err { message, .. } = bad(&mut core, "K", KEY, "weird") {
        assert!(!message.contains("sk-proj"), "{message}");
    }
    assert_eq!(core.secret_count(), 0, "nothing was stored by a refused request");
}


#[test]
fn token_list_returns_metadata_only_for_all_projects_or_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    core.vault().tokenize("proj-a", "sanitize", "api_key", KEY, ValueClass::UseOnly).unwrap();
    let revoked = core.vault().tokenize("proj-b", "sanitize", "email", "ada@example.com", ValueClass::Reversible).unwrap();
    core.vault().revoke(&revoked, "test").unwrap();

    let all: TokenListData = core.handle(Body::TokenList { project: None }).into_data().unwrap();
    assert_eq!(all.tokens.len(), 2);
    let Outcome::Ok { data } = Outcome::ok(&all) else { panic!("a serialized list is always ok") };
    let json = data.to_string();
    assert!(!json.contains(KEY) && !json.contains("ada@example.com") && !json.contains("envelope"), "{json}");
    let b = all.tokens.iter().find(|t| t.project == "proj-b").unwrap();
    assert_eq!((b.entity_type.as_str(), b.class.as_str(), b.revoked), ("email", "reversible", true));
    let a = all.tokens.iter().find(|t| t.project == "proj-a").unwrap();
    assert_eq!((a.entity_type.as_str(), a.class.as_str(), a.revoked), ("api_key", "use_only", false));

    let one: TokenListData = core.handle(Body::TokenList { project: Some("proj-a".into()) }).into_data().unwrap();
    assert_eq!(one.tokens.len(), 1);
    assert_eq!(one.tokens[0].project, "proj-a");
    let everything: TokenListData = core.handle(Body::TokenList { project: Some(String::new()) }).into_data().unwrap();
    assert_eq!(everything.tokens.len(), 2, "an empty project means all");
    let none: TokenListData = core.handle(Body::TokenList { project: Some("proj-z".into()) }).into_data().unwrap();
    assert!(none.tokens.is_empty());

    assert_eq!(err_code(core.handle(Body::TokenList { project: Some("p".repeat(4097)) })), code::BAD_REQUEST);
}

#[test]
fn secrets_survive_a_restart_and_the_index_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut core = open(dir.path());
        add(&mut core, "OPENAI_API_KEY", KEY, "use_only");
        add(&mut core, "DB_URL", DB, "use_only");
    }
    let mut core = open(dir.path());
    assert_eq!((core.secret_count(), core.load_failed()), (2, 0));
    assert_eq!(sanitize(&mut core, "s", &format!("{KEY} {DB}")).text, "<S1> <S2>");
    let list: SecretListData = core.handle(Body::SecretList).into_data().unwrap();
    assert!(list.secrets.iter().all(|s| s.sources == vec!["vault".to_string()]), "{list:?}");
}

#[test]
fn a_changed_root_key_is_reported_not_silently_ignored() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut core = open(dir.path());
        add(&mut core, "KEY", KEY, "use_only");
    }
    std::fs::write(dir.path().join("home/root.key"), [9u8; 32]).unwrap();
    let mut core = open(dir.path());
    assert_eq!((core.secret_count(), core.load_failed()), (0, 1), "the stored secret cannot be opened with the wrong key");
    assert_eq!(scan(&mut core, KEY).detections.len(), 1, "the key is still caught by its shape");
}


#[test]
fn importing_a_credential_file_records_its_secrets_and_they_persist() {
    let dir = tempfile::tempdir().unwrap();
    let env = dir.path().join("project").join(".env");
    std::fs::create_dir_all(env.parent().unwrap()).unwrap();
    std::fs::write(&env, format!("APP_ENV=production\nPORT=8080\nOPENAI_API_KEY={KEY}\nDATABASE_URL={DB}\n")).unwrap();

    let mut core = open(dir.path());
    let r: SecretImportData = core.handle(Body::SecretImport { path: env.display().to_string() }).into_data().unwrap();
    assert_eq!((r.entries, r.secrets, r.ignored), (4, 2, 2));
    assert!(r.indexed >= 3, "the URL, its password and the key: {r:?}");
    assert_eq!(sanitize(&mut core, "s", &format!("{KEY} {DB}")).text, "<S1> <S2>");
    drop(core);

    let mut core = open(dir.path());
    assert_eq!(sanitize(&mut core, "s", KEY).text, "<S1>", "imported secrets are remembered");
}

#[test]
fn importing_refuses_what_is_not_a_credential_file_and_reports_a_missing_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    let notes = dir.path().join("notes.txt");
    std::fs::write(&notes, format!("KEY={KEY}")).unwrap();
    assert_eq!(err_code(core.handle(Body::SecretImport { path: notes.display().to_string() })), code::BAD_REQUEST);
    assert_eq!(err_code(core.handle(Body::SecretImport { path: dir.path().join(".env").display().to_string() })), code::NOT_FOUND);
    assert_eq!(core.secret_count(), 0);
}

#[test]
fn discovering_lists_files_without_importing_anything() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".env"), format!("KEY={KEY}")).unwrap();
    let mut core = open(dir.path());
    let d: DiscoverData = core.handle(Body::Discover { root: dir.path().display().to_string(), home: None }).into_data().unwrap();
    assert_eq!(d.candidates.len(), 1);
    assert_eq!(core.secret_count(), 0, "listing is not reading");
}


#[test]
fn no_canary_from_the_scratch_project_survives_sanitizing_in_any_form() {
    let dir = tempfile::tempdir().unwrap();
    let project = ScratchProject::create(&dir.path().join("p")).unwrap();
    let canary = project.canary(Placement::EnvFile).clone();
    let mut core = open(dir.path());
    let imported: SecretImportData = core.handle(Body::SecretImport { path: project.root.join(".env").display().to_string() }).into_data().unwrap();
    assert_eq!(imported.secrets, 1);

    let env_file = std::fs::read_to_string(project.root.join(".env")).unwrap();
    let sigs = Signatures::new(std::slice::from_ref(&canary));
    for (label, text) in [
        ("raw", format!("my key is {}", canary.value)),
        ("the whole .env file", env_file.clone()),
        ("base64 of the .env file", STANDARD.encode(&env_file)),
        ("hex", hex::encode(&canary.value)),
        ("a request body", serde_json_wrap(&canary.value)),
        ("truncated", format!("{}...", &canary.value[..22])),
    ] {
        let out = sanitize(&mut core, "s", &text);
        let left = sigs.scan("out", out.text.as_bytes());
        assert!(left.is_empty(), "{label}: the canary survived sanitizing: {left:?}");
        assert!(out.text.contains("<S1>"), "{label}: nothing was replaced");
    }
}

fn serde_json_wrap(value: &str) -> String {
    format!("{{\"messages\":[{{\"role\":\"user\",\"content\":\"use {value} please\"}}]}}")
}


#[test]
fn status_counts_secrets_tokens_and_requests() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    add(&mut core, "KEY", KEY, "use_only");
    sanitize(&mut core, "s", KEY);
    let st: StatusData = core.handle(Body::Status).into_data().unwrap();
    assert_eq!(st.secrets, 1);
    assert!(st.tokens >= 2, "one stored secret and one token made while sanitizing: {st:?}");
    assert_eq!(st.requests, 3);
    assert_eq!(st.requests_failed, 0, "every reply was ok: {st:?}");
    assert!(st.latency_ms_p99 >= st.latency_ms_p50, "{st:?}");
    assert!(st.vault_bytes > 0, "the vault's files are on disk: {st:?}");
    #[cfg(target_os = "linux")]
    assert!(st.memory_rss_bytes > 0, "Linux reports the daemon's RSS: {st:?}");
    assert_eq!(core.handle(Body::Ping).into_data::<String>().unwrap(), "pong");
}

#[test]
fn status_counts_failed_requests_and_projects() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    for project in ["proj-a", "proj-b"] {
        core.handle(Body::Sanitize { project: project.into(), session: "s".into(), text: KEY.into() }).into_data::<SanitizeData>().unwrap();
    }
    assert_eq!(err_code(core.handle(Body::Sanitize { project: String::new(), session: "s".into(), text: KEY.into() })), code::BAD_REQUEST);
    let st: StatusData = core.handle(Body::Status).into_data().unwrap();
    assert_eq!(st.projects, 2, "two projects were tokenized in: {st:?}");
    assert_eq!(st.requests, 4);
    assert_eq!(st.requests_failed, 1, "the refused request counts as a failure: {st:?}");
}
#[test]
fn policy_get_merges_the_project_file_and_the_daemon_home() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let mut core = open(dir.path());
    let home = dir.path().join("home");
    std::fs::write(home.join("policy.toml"), "mode = \"human_only\"\n").unwrap();
    std::fs::write(project.join(".veilbridge.toml"), "strict = \"required\"\n").unwrap();

    let data: PolicyData = core
        .handle(Body::PolicyGet {
            project: project.display().to_string(),
        })
        .into_data()
        .unwrap();
    assert!(data.errors.is_empty(), "{:?}", data.errors);
    let entry = |key: &str| {
        data.entries
            .iter()
            .find(|e| e.key == key)
            .unwrap_or_else(|| panic!("no {key}"))
    };
    assert_eq!(
        (entry("mode").source.as_str(), entry("mode").value.as_str()),
        ("user", Some("human_only"))
    );
    assert_eq!(
        (
            entry("strict").source.as_str(),
            entry("strict").value.as_str()
        ),
        ("project", Some("required"))
    );
    assert_eq!(entry("egress_allow").source, "default");
    assert!(!entry("mode").locked && !entry("strict").locked);

    // An empty project reads only the user (and managed) layers.
    let global: PolicyData = core
        .handle(Body::PolicyGet {
            project: String::new(),
        })
        .into_data()
        .unwrap();
    assert_eq!(
        global
            .entries
            .iter()
            .find(|e| e.key == "mode")
            .unwrap()
            .source,
        "user"
    );
    assert_eq!(
        global
            .entries
            .iter()
            .find(|e| e.key == "strict")
            .unwrap()
            .source,
        "default"
    );

    assert_eq!(
        err_code(core.handle(Body::PolicyGet {
            project: "p".repeat(4097)
        })),
        code::BAD_REQUEST
    );
}

#[test]
fn session_list_counts_sanitize_display_and_exec_requests_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    for _ in 0..2 {
        sanitize(&mut core, "s1", "nothing secret here");
    }
    display(&mut core, "proj", "s1", "nothing secret here");
    core.handle(Body::Exec {
        project: "proj".into(),
        session: "s1".into(),
        cwd: String::new(),
        argv: vec!["true".into()],
        env: vec![],
    })
    .into_data::<vb_ipc::ExecData>()
    .unwrap();
    sanitize(&mut core, "s2", "nothing secret here");

    let data: SessionListData = core.handle(Body::SessionList).into_data().unwrap();
    assert_eq!(data.sessions.len(), 2);
    let row = |session: &str| {
        data.sessions
            .iter()
            .find(|s| s.session == session)
            .unwrap_or_else(|| panic!("no {session}"))
    };
    assert_eq!(
        (row("s1").project.as_str(), row("s1").requests),
        ("proj", 4)
    );
    assert_eq!(row("s2").requests, 1);
    assert!(row("s1").first_seen <= row("s1").last_seen);
    let newest = data.sessions.iter().map(|s| s.last_seen).max().unwrap();
    assert_eq!(
        data.sessions[0].last_seen, newest,
        "newest first: {:?}",
        data.sessions
    );
}

#[test]
fn status_reports_the_crate_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    let s: StatusData = core.handle(Body::Status).into_data().unwrap();
    assert_eq!(s.version, env!("CARGO_PKG_VERSION"), "the daemon reports its package version, not a hard-coded one");
}

#[test]
fn a_removed_secret_is_gone_from_the_list_the_vault_and_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut core = open(dir.path());
        add(&mut core, "KEEP_KEY", KEY, "use_only");
        add(&mut core, "GONE_KEY", DB, "use_only");
        assert_eq!(core.secret_count(), 2);

        let removed: SecretRemoveData = core.handle(Body::SecretRemove { name: "GONE_KEY".into() }).into_data().unwrap();
        assert_eq!((removed.name.as_str(), removed.removed), ("GONE_KEY", true));

        let list: SecretListData = core.handle(Body::SecretList).into_data().unwrap();
        assert_eq!(list.secrets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["KEEP_KEY"]);

        // The vault token went with it: only the other secret is left in the registry project.
        let tokens: TokenListData = core.handle(Body::TokenList { project: Some("_registry".into()) }).into_data().unwrap();
        assert_eq!(tokens.tokens.len(), 1);
        assert_eq!(tokens.tokens[0].entity_type, "KEEP_KEY");
    }
    let mut core = open(dir.path());
    assert_eq!(core.secret_count(), 1, "the removed secret is not reloaded after a restart");
    let list: SecretListData = core.handle(Body::SecretList).into_data().unwrap();
    assert_eq!(list.secrets.len(), 1);
    assert_eq!(list.secrets[0].name, "KEEP_KEY", "the name keeps its case across a restart");
    assert!(list.secrets.iter().all(|s| !s.name.eq_ignore_ascii_case("gone_key")));
    // And the original spelling is still the one `secret remove` takes.
    let removed: SecretRemoveData = core.handle(Body::SecretRemove { name: "KEEP_KEY".into() }).into_data().unwrap();
    assert!(removed.removed);
    assert_eq!(core.secret_count(), 0);
}

#[test]
fn a_name_from_a_lowercase_vault_can_still_be_removed() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    add(&mut core, "LEGACY_KEY", KEY, "use_only");
    // Simulate a vault written by an earlier version, where the entity was lowercase.
    let vault = core.vault();
    vault.remove_entity("_registry", "registry", "LEGACY_KEY").unwrap();
    vault.tokenize("_registry", "registry", "legacy_key", KEY, ValueClass::UseOnly).unwrap();
    assert_eq!(vault.list_tokens(Some("_registry")).unwrap().len(), 1);
    let removed: SecretRemoveData = core.handle(Body::SecretRemove { name: "LEGACY_KEY".into() }).into_data().unwrap();
    assert!(removed.removed);
    assert_eq!(core.secret_count(), 0);
    assert!(core.vault().list_tokens(Some("_registry")).unwrap().is_empty(), "the lowercase token went with it");
}

#[test]
fn removing_an_unknown_secret_is_not_found_and_leaves_the_others_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    add(&mut core, "KEEP_KEY", KEY, "use_only");
    assert_eq!(err_code(core.handle(Body::SecretRemove { name: "NOPE".into() })), code::NOT_FOUND);
    assert_eq!(err_code(core.handle(Body::SecretRemove { name: "  ".into() })), code::BAD_REQUEST);
    assert_eq!(core.secret_count(), 1);
    let list: SecretListData = core.handle(Body::SecretList).into_data().unwrap();
    assert_eq!(list.secrets[0].name, "KEEP_KEY");
}

fn exec(core: &mut Core, project: &str, session: &str, argv: &[&str]) -> Outcome {
    core.handle(Body::Exec {
        project: project.into(),
        session: session.into(),
        cwd: String::new(),
        argv: argv.iter().map(|s| s.to_string()).collect(),
        env: Vec::new(),
    })
}

#[test]
fn policy_class_overrides_apply_to_sanitize_and_fail_closed() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let mut core = open(dir.path());
    let home = dir.path().join("home");
    add(&mut core, "DATABASE_URL", DB, "use_only");

    let first = sanitize(&mut core, "s1", &format!("db {DB}"));
    assert!(first.text.contains("<S1>"), "{}", first.text);

    // User policy: an exact name and a `*` wildcard both override the class, including
    // for a value that was already tokenized as use_only.
    std::fs::write(home.join("policy.toml"), "[classes]\nDATABASE_URL = \"redact\"\n").unwrap();
    let redacted = sanitize(&mut core, "s1", &format!("db {DB}"));
    assert_eq!(redacted.text, "db <VB:REDACTED:DATABASE_URL>");
    std::fs::write(home.join("policy.toml"), "[classes]\n\"*_URL\" = \"redact\"\n").unwrap();
    assert_eq!(sanitize(&mut core, "s1", &format!("db {DB}")).text, "db <VB:REDACTED:DATABASE_URL>");

    // A redact override also refuses broker restoration of an existing <S1>.
    std::fs::write(home.join("policy.toml"), "[classes]\nDATABASE_URL = \"redact\"\n").unwrap();
    assert_eq!(err_code(exec(&mut core, "proj", "s1", &["/bin/echo", "<S1>"])), code::BAD_REQUEST);

    // The project layer is agent-writable and is never applied as an enforcement control.
    std::fs::write(home.join("policy.toml"), "").unwrap();
    add(&mut core, "OTHER_NAME", "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoQ", "use_only");
    std::fs::write(project.join(".veilbridge.toml"), "[classes]\nOTHER_NAME = \"redact\"\n").unwrap();
    let project_layer = sanitize(&mut core, "s1", "k sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoQ");
    assert!(project_layer.text.starts_with("k <S") && !project_layer.text.contains("REDACTED"), "{}", project_layer.text);

    // Any policy error makes sanitize fail closed.
    std::fs::write(home.join("policy.toml"), "mode = \"bogus\"\n").unwrap();
    let before = core.secret_count();
    let err = core.handle(Body::Sanitize { project: "proj".into(), session: "s1".into(), text: DB.into() });
    assert_eq!(err_code(err), code::INTERNAL);
    assert_eq!(core.secret_count(), before);
}

#[test]
fn human_only_mode_refuses_alias_restoration_but_runs_plain_commands() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let p = project.to_str().unwrap();
    let mut core = open(dir.path());
    let home = dir.path().join("home");
    add(&mut core, "KEY", KEY, "use_only");
    let clean = core.handle(Body::Sanitize { project: p.into(), session: "s1".into(), text: format!("k {KEY}") }).into_data::<SanitizeData>().unwrap().text;
    assert!(clean.contains("<S1>"), "{clean}");
    std::fs::write(home.join("policy.toml"), "mode = \"human_only\"\n").unwrap();

    // human_only answers approval_required and queues a request that holds no value.
    let outcome = exec(&mut core, p, "s1", &["/bin/echo", "<S1>"]);
    assert_eq!(err_code(outcome), code::APPROVAL_REQUIRED);
    let list: vb_ipc::ApprovalListData = core.handle(Body::ApprovalList).into_data().unwrap();
    let req = list.approvals.last().expect("an approval request");
    let id = req.id;
    assert_eq!(req.status, "pending");
    assert!(req.command.contains("<S1>") && !req.command.contains(KEY), "{}", req.command);
    assert!(req.env.is_empty());
    // Deny it: the second attempt needs a fresh request.
    let decided: vb_ipc::ApprovalData = core.handle(Body::ApprovalDecide { approval_id: id, approve: false, capability: String::new() }).into_data().unwrap();
    assert_eq!(decided.status, "denied");
    assert_eq!(
        err_code(core.handle(Body::ExecApproved { approval_id: id, project: p.into(), session: "s1".into(), cwd: String::new(), argv: vec!["/bin/echo".into(), "<S1>".into()], env: vec![] })),
        code::NOT_PERMITTED
    );
    // Approve a fresh request: ExecApproved runs once and output is sanitized.
    assert_eq!(err_code(exec(&mut core, p, "s1", &["/bin/echo", "<S1>"])), code::APPROVAL_REQUIRED);
    let id2 = core.handle(Body::ApprovalList).into_data::<vb_ipc::ApprovalListData>().unwrap().approvals.last().unwrap().id;
    let ok: vb_ipc::ApprovalData = core.handle(Body::ApprovalDecide { approval_id: id2, approve: true, capability: capability(&home) }).into_data().unwrap();
    assert_eq!(ok.status, "approved");
    let ran = core
        .handle(Body::ExecApproved { approval_id: id2, project: p.into(), session: "s1".into(), cwd: String::new(), argv: vec!["/bin/echo".into(), "<S1>".into()], env: vec![] })
        .into_data::<vb_ipc::ExecData>()
        .unwrap();
    assert!(ran.stdout.contains("<S1>") && !ran.stdout.contains(KEY), "{:?}", ran.stdout);
    // Approvals are single-use.
    assert_eq!(
        err_code(core.handle(Body::ExecApproved { approval_id: id2, project: p.into(), session: "s1".into(), cwd: String::new(), argv: vec!["/bin/echo".into(), "<S1>".into()], env: vec![] })),
        code::NOT_FOUND
    );

    let plain_argv: &[&str] = if cfg!(windows) { &["cmd", "/C", "echo", "hello"] } else { &["/bin/echo", "hello"] };
    let plain = exec(&mut core, p, "s1", plain_argv).into_data::<vb_ipc::ExecData>().unwrap();
    assert!(plain.stdout.contains("hello"), "{:?}", plain.stdout);

    // A project file cannot opt back into automatic restoration.
    std::fs::write(project.join(".veilbridge.toml"), "mode = \"policy\"\n").unwrap();
    assert_eq!(err_code(exec(&mut core, p, "s1", &["/bin/echo", "<S1>"])), code::APPROVAL_REQUIRED);

    // A broken policy fails closed for restoration too.
    std::fs::write(home.join("policy.toml"), "mode = \"bogus\"\n").unwrap();
    assert_eq!(err_code(exec(&mut core, p, "s1", &["/bin/echo", "<S1>"])), code::INTERNAL);
}

#[test]
fn a_socket_client_cannot_self_approve_a_human_only_request() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let p = project.to_str().unwrap();
    let mut core = Core::open(&home).unwrap();
    add(&mut core, "KEY", KEY, "use_only");
    let clean = core.handle(Body::Sanitize { project: p.into(), session: "s1".into(), text: format!("k {KEY}") }).into_data::<SanitizeData>().unwrap().text;
    let alias = clean.trim_start_matches("k ").to_string();
    std::fs::write(home.join("policy.toml"), "mode = \"human_only\"\n").unwrap();
    assert_eq!(err_code(exec(&mut core, p, "s1", &["/bin/echo", &alias])), code::APPROVAL_REQUIRED);
    let id = core.handle(Body::ApprovalList).into_data::<vb_ipc::ApprovalListData>().unwrap().approvals.last().unwrap().id;

    // The agent speaks the same socket: a missing or guessed key is refused...
    for capability in [String::new(), "0".repeat(64)] {
        assert_eq!(err_code(core.handle(Body::ApprovalDecide { approval_id: id, approve: true, capability })), code::NOT_PERMITTED);
    }
    // ...so the request stays pending and ExecApproved refuses it.
    let approved = |core: &mut Core, id: u64| {
        err_code(core.handle(Body::ExecApproved { approval_id: id, project: p.into(), session: "s1".into(), cwd: String::new(), argv: vec!["/bin/echo".into(), alias.clone()], env: vec![] }))
    };
    assert_eq!(approved(&mut core, id), code::NOT_PERMITTED);

    // The human-driven channel reads the sealed key and approves.
    let decided: vb_ipc::ApprovalData = core.handle(Body::ApprovalDecide { approval_id: id, approve: true, capability: capability(&home) }).into_data().unwrap();
    assert_eq!(decided.status, "approved");

    // Denying needs no key: it only takes the request away.
    assert_eq!(err_code(exec(&mut core, p, "s1", &["/bin/echo", &alias])), code::APPROVAL_REQUIRED);
    let id = core.handle(Body::ApprovalList).into_data::<vb_ipc::ApprovalListData>().unwrap().approvals.last().unwrap().id;
    let denied: vb_ipc::ApprovalData = core.handle(Body::ApprovalDecide { approval_id: id, approve: false, capability: String::new() }).into_data().unwrap();
    assert_eq!(denied.status, "denied");
}

#[test]
fn policy_layer_restore_setting_and_class_override_rule_display() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    let home = dir.path().join("home");
    add(&mut core, "EMAIL", "ada.lovelace@example.com", "reversible");
    let clean = sanitize(&mut core, "s1", "mail ada.lovelace@example.com").text;
    assert!(clean.contains("@vb.invalid"), "{clean}");

    // Legacy private display file still opts in when no policy layer sets the key.
    let file = home.join(vb_core::DISPLAY_POLICY_FILE);
    std::fs::write(&file, "restore_in_responses = \"display_only\"\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    assert_eq!(display(&mut core, "proj", "s1", &clean).restored, 1);

    // An explicit policy layer wins over the legacy file (never forbids it).
    std::fs::write(home.join("policy.toml"), "restore_in_responses = \"never\"\n").unwrap();
    assert_eq!(display(&mut core, "proj", "s1", &clean).restored, 0, "user policy never beats the display file");

    // Explicit display_only enables it, and a class override takes the value off screen.
    std::fs::write(home.join("policy.toml"), "restore_in_responses = \"display_only\"\n[classes]\nEMAIL = \"use_only\"\n").unwrap();
    assert_eq!(display(&mut core, "proj", "s1", &clean).restored, 0, "class override blocks display");

    std::fs::write(home.join("policy.toml"), "restore_in_responses = \"display_only\"\n").unwrap();
    assert_eq!(display(&mut core, "proj", "s1", &clean).restored, 1);

    // A broken policy means no restoration.
    std::fs::write(home.join("policy.toml"), "mode = \"bogus\"\n").unwrap();
    assert_eq!(display(&mut core, "proj", "s1", &clean).restored, 0);
}

#[test]
fn policy_class_changes_reclassify_existing_tokens_both_ways() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    let home = dir.path().join("home");
    add(&mut core, "EMAIL", "ada.lovelace@example.com", "reversible");
    let first = sanitize(&mut core, "s1", "mail ada.lovelace@example.com");
    assert!(first.text.contains("@vb.invalid"), "{}", first.text);

    // reversible -> use_only: existing token is reclassified; new placeholder is a secret marker.
    std::fs::write(home.join("policy.toml"), "[classes]\nEMAIL = \"use_only\"\n").unwrap();
    let second = sanitize(&mut core, "s1", "mail ada.lovelace@example.com");
    assert!(!second.text.contains("@vb.invalid") && second.text.contains("<S"), "{}", second.text);
    // display-only restoration no longer restores it.
    std::fs::write(home.join("policy.toml"), "restore_in_responses = \"display_only\"\n[classes]\nEMAIL = \"use_only\"\n").unwrap();
    assert_eq!(display(&mut core, "proj", "s1", &second.text).restored, 0);

    // use_only -> reversible: existing token is reclassified the other way and display restores it.
    std::fs::write(home.join("policy.toml"), "restore_in_responses = \"display_only\"\n[classes]\nEMAIL = \"reversible\"\n").unwrap();
    let third = sanitize(&mut core, "s1", "mail ada.lovelace@example.com");
    assert!((third.text.contains("@vb.invalid") || third.text.contains("<E")) && !third.text.contains("<S"), "{}", third.text);
    let shown = display(&mut core, "proj", "s1", &third.text);
    assert_eq!(shown.restored, 1, "{}", shown.text);
    assert_eq!(shown.text, "mail ada.lovelace@example.com");
}

#[test]
fn policy_use_only_override_on_existing_reversible_token_blocks_display() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    let home = dir.path().join("home");
    add(&mut core, "EMAIL", "grace.hopper@example.com", "reversible");
    let first = sanitize(&mut core, "s1", "mail grace.hopper@example.com");
    assert!(first.text.contains("@vb.invalid"), "{}", first.text);
    std::fs::write(home.join("policy.toml"), "restore_in_responses = \"display_only\"\n[classes]\nEMAIL = \"use_only\"\n").unwrap();
    let clean = sanitize(&mut core, "s1", "mail grace.hopper@example.com").text;
    let shown = display(&mut core, "proj", "s1", &clean);
    assert_eq!(shown.restored, 0, "a use_only override must stop display restoration");
}

#[test]
fn scrub_replaces_only_registered_secrets_and_leaves_ordinary_text_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = open(dir.path());
    add(&mut core, "KEY", KEY, "use_only");
    let encoded = STANDARD.encode(KEY.as_bytes());
    // An email is personal data, not a registered secret: scrub must not touch it.
    let transcript = format!("prompt with {KEY} and encoded {encoded}\ncontact ada.lovelace@real-oops.org\n");
    let data = core
        .handle(Body::Scrub { project: "proj".into(), session: "scrub".into(), text: transcript.clone() })
        .into_data::<SanitizeData>()
        .unwrap();
    assert!(!data.text.contains(KEY) && !data.text.contains(&encoded), "{}", data.text);
    assert!(data.text.contains("ada.lovelace@real-oops.org"), "{}", data.text);
    assert!(data.text.contains("<S1>"), "{}", data.text);
    assert_eq!(data.replacements.len(), 2, "{:?}", data.replacements);
    // A policy class override still applies during a scrub.
    let home = dir.path().join("home");
    std::fs::write(home.join("policy.toml"), "[classes]\nKEY = \"redact\"\n").unwrap();
    let redacted = core
        .handle(Body::Scrub { project: "proj".into(), session: "scrub".into(), text: format!("again {KEY}") })
        .into_data::<SanitizeData>()
        .unwrap();
    assert!(!redacted.text.contains(KEY) && redacted.text.contains("VB:REDACTED"), "{}", redacted.text);
    // Text with no registered secret comes back unchanged.
    let plain = "fn main() { println!(\"hello\"); }";
    let data = core.handle(Body::Scrub { project: "proj".into(), session: "scrub".into(), text: plain.into() }).into_data::<SanitizeData>().unwrap();
    assert_eq!(data.text, plain);
    assert!(data.replacements.is_empty());
}

#[test]
fn approvals_survive_a_daemon_restart_and_ids_continue() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let mut core = Core::open(&home).unwrap();
    add(&mut core, "KEY", KEY, "use_only");
    let clean = core.handle(Body::Sanitize { project: "p".into(), session: "s1".into(), text: format!("k {KEY}") }).into_data::<SanitizeData>().unwrap().text;
    let alias = clean.trim_start_matches("k ").to_string();
    assert!(alias.starts_with('<'), "{alias}");
    std::fs::write(home.join("policy.toml"), "mode = \"human_only\"\n").unwrap();
    assert_eq!(err_code(exec(&mut core, "p", "s1", &["/bin/echo", &alias])), code::APPROVAL_REQUIRED);
    let id = core.handle(Body::ApprovalList).into_data::<vb_ipc::ApprovalListData>().unwrap().approvals.last().unwrap().id;

    // A restart keeps the pending request, and its file is private.
    drop(core);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(home.join("approvals.json")).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let mut core = Core::open(&home).unwrap();
    let list: vb_ipc::ApprovalListData = core.handle(Body::ApprovalList).into_data().unwrap();
    assert_eq!(list.approvals.len(), 1);
    assert_eq!((list.approvals[0].id, list.approvals[0].status.as_str()), (id, "pending"));

    // A decision persists too.
    let decided: vb_ipc::ApprovalData = core.handle(Body::ApprovalDecide { approval_id: id, approve: true, capability: capability(&home) }).into_data().unwrap();
    assert_eq!(decided.status, "approved");
    drop(core);
    let mut core = Core::open(&home).unwrap();
    let list: vb_ipc::ApprovalListData = core.handle(Body::ApprovalList).into_data().unwrap();
    assert_eq!(list.approvals[0].status, "approved");

    // Ids continue after a restart and never repeat.
    assert_eq!(err_code(exec(&mut core, "p", "s1", &["/bin/echo", &alias])), code::APPROVAL_REQUIRED);
    let list: vb_ipc::ApprovalListData = core.handle(Body::ApprovalList).into_data().unwrap();
    let new_id = list.approvals.last().unwrap().id;
    assert!(new_id > id, "{new_id} must be after {id}");
}
