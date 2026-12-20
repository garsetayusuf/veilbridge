//! The secret-detection audit, pinned as fixtures: what the engine catches today and
//! what it still lets through. A "gap" case that starts being detected means the gap
//! was closed - flip its assertion and update docs/team/secrets/01-audit.md.
//!
//! Values are built at run time (or split) so no fixture is a literal secret-shaped
//! string that push protection or Veilbridge's own hooks would flag.

use vb_detect::{DetectionKind, Engine};

fn ids(text: &str) -> Vec<&'static str> {
    Engine::default()
        .scan(text.as_bytes())
        .iter()
        .map(|d| match &d.kind {
            DetectionKind::Pattern { id } => *id,
            DetectionKind::HighEntropy => "high-entropy-near-keyword",
            DetectionKind::Known { .. } => "known",
            DetectionKind::Pii { kind, .. } => kind,
        })
        .collect()
}

#[test]
fn provider_formats_and_strong_shapes_are_caught() {
    let aws_id = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
    let github = ["ghp_", "aB3dE6gH9jK2mN5pQ8sT1vW4yZ7bC0eF3hJ6"].concat();
    let key_block = ["-----BEGIN RSA ", "PRIVATE KEY-----"].concat();
    let db_url = ["postgres://app:", "Zq7Lm2Xv9Rb4Nc8Wd1Ks6", "@db.internal:5432/prod"].concat();
    let entropy = ["API_KEY=", "aB3dE6gH9jK2mN5pQ8sT1vW4yZ7"].concat();
    assert_eq!(ids(&aws_id), vec!["aws-access-key-id"]);
    assert_eq!(ids(&github), vec!["github-token"]);
    assert_eq!(ids(&format!("{key_block}\nMIIEowIBAAKCAQEA7Qx9pL2mZ8sV4nR6tY1uW3bC5dE0fG\n")), vec!["private-key-block"]);
    assert_eq!(ids(&db_url), vec!["connection-string-password"]);
    assert_eq!(ids(&entropy), vec!["high-entropy-near-keyword"]);
}

#[test]
fn the_known_gaps_still_pass() {
    // A Basic header is never decoded.
    let basic = ["Authorization: Basic ", "dXNlcjpwYXNzd29yZA=="].concat();
    assert!(ids(&basic).is_empty(), "{basic:?}");
    // A password flag is not a keyword assignment.
    let flag = ["curl --pas", "sword hunter2"].concat();
    assert!(ids(&flag).is_empty(), "{flag:?}");
    // The AWS secret access key alone has no format.
    let aws_secret = ["wJalrXUtnFEMI/", "K7MDENG/bPxRfiCYEXAMPLEKEY"].concat();
    assert!(ids(&aws_secret).is_empty(), "{aws_secret:?}");
    // Spaces break the keyword rule's value class.
    let spaced = ["pass", "word = \"correct horse battery\""].concat();
    assert!(ids(&spaced).is_empty(), "{spaced:?}");
    // A short value under a keyword is too short to check.
    let short = ["TO", "KEN=short"].concat();
    assert!(ids(&short).is_empty(), "{short:?}");
    let db_short = ["DB_PASS", "WORD=hunter2"].concat();
    assert!(ids(&db_short).is_empty(), "{db_short:?}");
    // A short npm auth token in arbitrary text (a registered file is importable).
    let npm = ["//registry.npmjs.org/:_auth", "Token=abc123def456"].concat();
    assert!(ids(&npm).is_empty(), "{npm:?}");
    // A low-entropy value with no keyword or context.
    let plain = "the pin is 1234";
    assert!(ids(plain).is_empty(), "{plain:?}");
}

#[test]
fn placeholders_and_references_are_not_secrets() {
    for text in ["changeme", "your_password_here", "password=${VAR}", "token=$VAR", "api_key=process.env.X", r#"secret = "****""#] {
        assert!(ids(text).is_empty(), "{text:?} -> {:?}", ids(text));
    }
}
