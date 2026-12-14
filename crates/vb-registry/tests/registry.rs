//! The registry end to end: discovery, reading, classification, and hand-off to the
//! detection engine and the vault.

use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use vb_canary::{Placement, ScratchProject};
use vb_detect::{DetectionKind, Engine, KnownSecrets};
use vb_registry::{Classifier, Error, Overrides, Reason, Registry, Source, SourceKind, Verdict, candidates};
use vb_vault::{Keys, ValueClass, Vault};

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn scan_all(reg: &mut Registry, root: &Path, home: Option<&Path>) {
    for s in candidates(root, home) {
        reg.scan_source(&s).unwrap();
    }
}

fn names(reg: &Registry) -> Vec<String> {
    let mut n: Vec<String> = reg.items().iter().map(|i| i.name().to_string()).collect();
    n.sort();
    n
}

// ---- the M0 canary project: the registry must find what the harness plants ----

#[test]
fn it_finds_the_canary_in_the_scratch_project_and_the_engine_then_detects_it_everywhere() {
    let dir = tempfile::tempdir().unwrap();
    let project = ScratchProject::create(&dir.path().join("p")).unwrap();
    let canary = project.canary(Placement::EnvFile).clone();

    let mut reg = Registry::default();
    scan_all(&mut reg, &project.root, None);
    assert_eq!(names(&reg), vec!["OPENAI_API_KEY"], "APP_ENV and LOG_LEVEL are configuration, not secrets");
    assert_eq!(reg.items()[0].value(), canary.value);

    let mut known = KnownSecrets::new();
    let report = reg.index_into(&mut known);
    assert_eq!((report.indexed, report.unindexable.len()), (1, 0));
    let engine = Engine::new(known);
    for (label, text) in [
        ("raw", format!("key {}", canary.value)),
        ("base64 of the whole file", STANDARD.encode(std::fs::read(project.root.join(".env")).unwrap())),
        ("hex", hex::encode(&canary.value)),
        ("a truncated print", format!("{}...", &canary.value[..20])),
    ] {
        let hit = engine.scan(text.as_bytes()).iter().any(|d| matches!(d.kind, DetectionKind::Known { .. }));
        assert!(hit, "{label}: the registry's secret was not detected");
    }
}

// ---- a whole machine at once ----

fn machine(dir: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    let (project, home) = (dir.join("project"), dir.join("home"));
    let auth = STANDARD.encode("alice:Zq7Lm2Xv9Rb4Nc8Wd1Ks6");
    write(&project, ".env", &format!("APP_ENV=production\nPORT=8080\nSTRIPE_SECRET_KEY=sk_{}live_9aF3kQ7mL2xV8nR4tY6wB1cD\nDATABASE_URL=postgres://app:Zq7Lm2Xv9Rb4Nc8Wd1Ks6@db.internal:5432/prod\nAPI_URL=https://api.example.com\n", ""));
    write(&project, ".env.example", "STRIPE_SECRET_KEY=your_key_here\nDATABASE_URL=postgres://user:password@localhost/db\n");
    write(&project, "infra/prod.tfvars", "region = \"eu-west-1\"\ndb_password = \"hunter2hunter2\"\ntags = {\n");
    write(&project, "infra/terraform.tfstate", r#"{"resources":[{"instances":[{"attributes":{"master_password":"StatePw9xKq2Lm7Vb3","id":"db-1","engine":"postgres"}}]}]}"#);
    write(&home, ".npmrc", "registry=https://registry.npmjs.org/\n//registry.npmjs.org/:_authToken=npm_Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP\n");
    write(&home, ".aws/credentials", "[default]\naws_access_key_id = AKIAIOSFODNN7ABCDEFG\naws_secret_access_key = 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\nregion = us-east-1\n");
    write(&home, ".docker/config.json", &format!(r#"{{"auths":{{"ghcr.io":{{"auth":"{auth}"}}}}}}"#));
    write(&home, ".git-credentials", "https://octocat:ghp_aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6@github.com\n");
    write(&home, ".kube/config", "clusters:\n- cluster:\n    certificate-authority-data: LS0tLS1CRUdJTiBDRVJUSUZJQ0FURS0tLS0tCk1JSUM\n    server: https://k8s.example.com\nusers:\n- user:\n    token: eyJhbGciOiJSUzI1NiIsImtpZCI6Ik1sd\n");
    write(&home, ".pypirc", "[pypi]\nusername = __token__\npassword = pypi-AgEIcHlwaS5vcmcCJGM0YjFkZGE\n");
    (project, home)
}

#[test]
fn it_finds_the_secrets_in_every_supported_format_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let (project, home) = machine(dir.path());
    let mut reg = Registry::default();
    scan_all(&mut reg, &project, Some(&home));

    // Every key a secret was seen under. One value can have several: the database password
    // here is also the Docker login password, so the two are one item with two sources.
    let found: Vec<String> = reg.items().iter().flat_map(|i| i.provenance.iter().map(|p| p.key.clone())).collect();
    for expected in [
        "STRIPE_SECRET_KEY",
        "DATABASE_URL",
        "DATABASE_URL#password",
        "db_password",
        "resources.0.instances.0.attributes.master_password",
        "//registry.npmjs.org/:_authToken",
        "default.aws_access_key_id",
        "default.aws_secret_access_key",
        "auths.ghcr.io.auth",
        "auths.ghcr.io.password",
        "octocat@github.com",
        "token",
        "pypi.password",
    ] {
        assert!(found.contains(&expected.to_string()), "missing {expected}; found {found:?}");
    }
    for forbidden in ["APP_ENV", "PORT", "API_URL", "region", "default.region", "server", "certificate-authority-data", "pypi.username", "registry"] {
        assert!(!found.contains(&forbidden.to_string()), "{forbidden} must not be treated as a secret; found {found:?}");
    }
    for suffix in [".attributes.id", ".attributes.engine"] {
        assert!(!found.iter().any(|k| k.ends_with(suffix)), "{suffix} must not be treated as a secret");
    }
    let shared = reg.items().iter().find(|i| i.provenance.iter().any(|p| p.key == "DATABASE_URL#password")).unwrap();
    assert!(shared.provenance.len() >= 2, "the database password and the Docker password are the same value, so one item");
    assert!(!reg.items().iter().any(|i| i.value().contains("your_key_here")), ".env.example is a template and is not read");
}

#[test]
fn every_item_remembers_where_it_came_from() {
    let dir = tempfile::tempdir().unwrap();
    let (project, home) = machine(dir.path());
    let mut reg = Registry::default();
    scan_all(&mut reg, &project, Some(&home));
    let stripe = reg.items().iter().find(|i| i.name() == "STRIPE_SECRET_KEY").unwrap();
    let p = &stripe.provenance[0];
    assert!(p.source.ends_with("project/.env"));
    assert_eq!((p.kind, p.line), (Some(SourceKind::DotEnv), 3));
    assert!(p.last_seen > 1_700_000_000);
    assert_eq!(stripe.reason, Reason::ProviderKey("stripe-key"));
    let url = reg.items().iter().find(|i| i.name() == "DATABASE_URL").unwrap();
    assert_eq!((url.class, url.reason.clone()), (ValueClass::UseOnly, Reason::ConnectionString));
}

#[test]
fn the_same_value_in_two_places_is_one_item_with_two_sources() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".env", "SHARED_TOKEN=q8Zx3Lm2Vb7NcT1yRk5Wd9Pf4Hs6Jg0A\n");
    write(dir.path(), "api/.env.local", "OTHER_NAME_TOKEN=q8Zx3Lm2Vb7NcT1yRk5Wd9Pf4Hs6Jg0A\n");
    let mut reg = Registry::default();
    scan_all(&mut reg, dir.path(), None);
    assert_eq!(reg.items().len(), 1);
    assert_eq!(reg.items()[0].provenance.len(), 2);
    // Scanning again changes nothing but the time.
    scan_all(&mut reg, dir.path(), None);
    assert_eq!((reg.items().len(), reg.items()[0].provenance.len()), (1, 2));
}

// ---- reading is restricted to what it is given ----

#[test]
fn only_regular_files_within_size_limits_and_valid_text_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut reg = Registry::default();
    let src = |p: std::path::PathBuf| Source { path: p, kind: SourceKind::DotEnv };

    assert!(matches!(reg.scan_source(&src(dir.path().to_path_buf())), Err(Error::NotAFile)), "a directory");
    assert!(matches!(reg.scan_source(&src(dir.path().join("missing"))), Err(Error::Io(_))));

    std::fs::write(dir.path().join("big"), vec![b'a'; 1024 * 1024 + 1]).unwrap();
    assert!(matches!(reg.scan_source(&src(dir.path().join("big"))), Err(Error::TooLarge { .. })));

    std::fs::write(dir.path().join("binary"), [0xff, 0xfe, 0x00, 0x80]).unwrap();
    assert!(matches!(reg.scan_source(&src(dir.path().join("binary"))), Err(Error::NotUtf8)));

    #[cfg(unix)]
    {
        write(dir.path(), "real.env", "API_TOKEN=q8Zx3Lm2Vb7NcT1yRk5Wd9Pf4Hs6Jg0A\n");
        std::os::unix::fs::symlink(dir.path().join("real.env"), dir.path().join("link.env")).unwrap();
        assert!(matches!(reg.scan_source(&src(dir.path().join("link.env"))), Err(Error::NotAFile)), "a symlink is refused");
    }
    assert!(reg.items().is_empty());
}

#[test]
fn a_source_the_caller_does_not_pass_is_never_read() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".env", "API_TOKEN=q8Zx3Lm2Vb7NcT1yRk5Wd9Pf4Hs6Jg0A\n");
    write(dir.path(), "other/.env", "OTHER_TOKEN=Zx81KqL0aV3mN7pRt92BcDeF45gHiJkL\n");
    let listed = candidates(dir.path(), None);
    assert_eq!(listed.len(), 2, "both are offered");
    let mut reg = Registry::default();
    reg.scan_source(&listed.iter().find(|s| !s.path.to_string_lossy().contains("other")).unwrap().clone()).unwrap();
    assert_eq!(names(&reg), vec!["API_TOKEN"], "the user permitted one source, so only that one was read");
}

// ---- hand-off ----

#[test]
fn short_secrets_are_reported_not_silently_dropped() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".env", "DB_PASSWORD=hunter2\nAPI_TOKEN=q8Zx3Lm2Vb7NcT1yRk5Wd9Pf4Hs6Jg0A\n");
    let mut reg = Registry::default();
    scan_all(&mut reg, dir.path(), None);
    let mut known = KnownSecrets::new();
    let report = reg.index_into(&mut known);
    assert_eq!(report.indexed, 1);
    assert_eq!(report.unindexable.len(), 1);
    assert_eq!(report.unindexable[0].name, "DB_PASSWORD");
    assert!(report.unindexable[0].source.ends_with(".env"));
}

#[test]
fn a_database_urls_password_is_detected_on_its_own() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".env", "DATABASE_URL=postgres://app:Zq7Lm2Xv9Rb4Nc8Wd1Ks6@db.internal:5432/prod\n");
    let mut reg = Registry::default();
    scan_all(&mut reg, dir.path(), None);
    let mut known = KnownSecrets::new();
    reg.index_into(&mut known);
    let engine = Engine::new(known);
    let log = "2026-12-14 connection failed for password=Zq7Lm2Xv9Rb4Nc8Wd1Ks6 retrying";
    assert!(engine.scan(log.as_bytes()).iter().any(|d| matches!(d.kind, DetectionKind::Known { .. })));
}

#[test]
fn the_vault_round_trip_gives_every_secret_a_stable_token_and_alias() {
    let dir = tempfile::tempdir().unwrap();
    let (project, home) = machine(dir.path());
    let mut reg = Registry::default();
    scan_all(&mut reg, &project, Some(&home));
    let vault = Vault::open_in_memory(Keys::generate()).unwrap();

    let first = reg.tokenize_into(&vault, "proj", "repo").unwrap();
    let again = reg.tokenize_into(&vault, "proj", "repo").unwrap();
    assert_eq!(first, again, "the same values get the same tokens");
    assert_eq!(first.len(), reg.items().len());

    for (i, token) in &first {
        let item = &reg.items()[*i];
        if item.class == ValueClass::Redact {
            continue;
        }
        let alias = vault.alias("session-1", token).unwrap();
        assert_eq!(vault.resolve_alias("session-1", "proj", &alias).unwrap().value(), item.value());
    }
}

#[test]
fn uncertain_values_are_kept_by_default_and_can_be_left_out() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".env", "BLOB=q8Zx3Lm2Vb7NcT1yRk5Wd9Pf4Hs6Jg0AaZx81KqL0aV3mN7p\nAPI_TOKEN=Zx81KqL0aV3mN7pRt92BcDeF45gHiJkL\n");
    let mut reg = Registry::default();
    scan_all(&mut reg, dir.path(), None);
    let verdicts: Vec<_> = reg.items().iter().map(|i| (i.name().to_string(), i.verdict)).collect();
    assert!(verdicts.contains(&("BLOB".into(), Verdict::Uncertain)), "{verdicts:?}");
    assert!(verdicts.contains(&("API_TOKEN".into(), Verdict::Secret)));

    let mut known = KnownSecrets::new();
    assert_eq!(reg.index_into(&mut known).indexed, 2, "the default is to treat a maybe as a yes");
    reg.include_uncertain(false);
    let mut known = KnownSecrets::new();
    assert_eq!(reg.index_into(&mut known).indexed, 1);
}

#[test]
fn user_rules_change_what_counts_as_a_secret() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".env", "SENTRY_DSN=https://abc123def456@o1.ingest.sentry.io/12345\nSESSION_SECRET_ID=q8Zx3Lm2Vb7NcT1yRk5Wd9Pf\n");
    let mut o = Overrides::new();
    o.add("SENTRY_DSN", Verdict::Secret).add("*_ID", Verdict::NotSecret);
    let mut reg = Registry::new(Classifier::new(o));
    scan_all(&mut reg, dir.path(), None);
    assert_eq!(names(&reg), vec!["SENTRY_DSN"]);
    assert_eq!(reg.items()[0].reason, Reason::Override);
}

#[test]
fn a_secret_added_by_hand_is_always_kept() {
    let mut reg = Registry::default();
    reg.add_manual("INTERNAL_PIN", "just-a-short-one", ValueClass::UseOnly);
    reg.add_manual("SIGNING_KEY", "-----BEGIN PRIVATE KEY-----\nMIIEvQ\n-----END PRIVATE KEY-----", ValueClass::Redact);
    assert_eq!(reg.items().len(), 2);
    assert_eq!(reg.items()[0].provenance[0].source, "manual");
    assert_eq!(reg.items()[1].class, ValueClass::Redact);
}

#[test]
fn private_keys_are_redact_and_never_use_only() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".env", "TLS_KEY=\"-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSj\n-----END PRIVATE KEY-----\"\n");
    let mut reg = Registry::default();
    scan_all(&mut reg, dir.path(), None);
    assert_eq!(reg.items().len(), 1);
    assert_eq!((reg.items()[0].class, reg.items()[0].reason.clone()), (ValueClass::Redact, Reason::PrivateKey));
}

// ---- hygiene ----

#[test]
fn nothing_prints_a_value() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".env", "API_TOKEN=q8Zx3Lm2Vb7NcT1yRk5Wd9Pf4Hs6Jg0A\n");
    let mut reg = Registry::default();
    scan_all(&mut reg, dir.path(), None);
    let text = format!("{:?} {:?}", reg.items()[0], reg.items()[0].provenance);
    assert!(!text.contains("q8Zx3Lm2"), "{text}");
    let err = format!("{:?}", reg.scan_source(&Source { path: dir.path().join("nope"), kind: SourceKind::DotEnv }).unwrap_err());
    assert!(!err.contains("q8Zx3Lm2"));
}
