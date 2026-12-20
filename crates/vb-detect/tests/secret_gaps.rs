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
    // A Basic header's pair is not decoded; A3 reports it only when the password part
    // is not a placeholder, so `user:password` stays a header value (A2).
    let basic = ["Authorization: Basic ", "dXNlcjpwYXNzd29yZA=="].concat();
    assert_eq!(ids(&basic), vec!["header:authorization"], "{basic:?}");
    // A password flag is now a report-only hit (A3), never enforced.
    let flag = ["curl --pas", "sword hunter2"].concat();
    assert_eq!(ids(&flag), vec!["flag:password"], "{flag:?}");
    // The AWS secret access key alone has no format.
    let aws_secret = ["wJalrXUtnFEMI/", "K7MDENG/bPxRfiCYEXAMPLEKEY"].concat();
    assert!(ids(&aws_secret).is_empty(), "{aws_secret:?}");
    // A quoted value with spaces after a password key is reported (A3).
    let spaced = ["pass", "word = \"correct horse battery\""].concat();
    assert_eq!(ids(&spaced), vec!["keyword:password"], "{spaced:?}");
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

/// (rule id, report-only) per detection, for the A2 fixtures.
fn rules(text: &str) -> Vec<(&'static str, bool)> {
    Engine::default()
        .scan(text.as_bytes())
        .iter()
        .map(|d| {
            let id = match &d.kind {
                DetectionKind::Pattern { id } => *id,
                DetectionKind::HighEntropy => "high-entropy-near-keyword",
                DetectionKind::Known { .. } => "known",
                DetectionKind::Pii { kind, .. } => kind,
            };
            (id, d.report_only)
        })
        .collect()
}

#[test]
fn a2_keyword_and_header_rules_report_only_and_their_exclusions_stay_clean() {
    // Positives: a report-only hit with its rule id, never an enforceable one.
    for (text, rule) in [
        ("PASSWORD=hunter2hunt", "keyword:password"),
        ("export API_KEY=abc123def456", "keyword:api_key"),
        ("{\"token\": \"abcdefgh1234\"}", "keyword:token"),
        ("secret: abcdefgh1234", "keyword:secret"),
        ("passwd = abcdefgh1234", "keyword:passwd"),
        ("Authorization: Bearer abcdefgh123456", "header:authorization"),
    ] {
        assert_eq!(rules(text), vec![(rule, true)], "{text:?}");
    }
    // Exclusions: structure and references, never secrets.
    let git_sha = format!("token={}", "0123456789abcdef0123456789abcdef01234567");
    for text in [
        git_sha.as_str(),
        // A UUID.
        "token = \"123e4567-e89b-12d3-a456-426614174000\"",
        // A lockfile integrity digest, beside its keyword.
        "token = \"sha512-Zm9vYmFyYmF6cXV4MTIzNDU2Nzg5MGFiY2RlZmdoaWo=\"",
        "password=changeme",
        "password=example123",
        "password=your_password_here",
        "password=${VAR}",
        "token=$VAR",
        "api_key=process.env.SOME_LONG_NAME",
        "token=os.getenv(\"SOME_LONG_NAME\")",
        "token=os.environ[\"SOME_LONG_NAME\"]",
        "password=<password>",
        "secret = \"****\"",
    ] {
        assert!(rules(text).is_empty(), "{text:?} -> {:?}", rules(text));
    }
}

#[test]
fn a3_shapes_report_only_with_their_context() {
    use base64::Engine as _;
    // A Basic pair with a real-looking password, built at run time.
    let pair = base64::engine::general_purpose::STANDARD.encode(format!("deploy:{}", "Zq7Lm2Xv9Rb4"));
    let basic = format!("Authorization: Basic {pair}");
    assert_eq!(rules(&basic), vec![("header:basic-auth", true)], "{basic:?}");

    // Flag values.
    for (text, rule) in [
        ("curl --password hunter2hunter2 https://x.test", "flag:password"),
        ("curl --token=abc123def456 https://x.test", "flag:token"),
    ] {
        assert_eq!(rules(text), vec![(rule, true)], "{text:?}");
    }
    // A placeholder behind a flag is not a credential.
    assert!(rules("curl --password changeme https://x.test").is_empty());

    // The AWS secret access key is a secret only near a marker, never alone.
    let aws = ["wJalrXUtnFEMI/", "K7MDENG/bPxRfiCYEXAMPLEKEY"].concat();
    let akia = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
    let near_id = format!("aws_access_key_id = {akia}\nregion = us-east-1\naws_secret = {aws}");
    assert!(rules(&near_id).iter().any(|&(id, report)| id == "aws-secret-access-key" && report), "{near_id:?}");
    assert_eq!(rules(&format!("aws_secret_access_key = {aws}")), vec![("aws-secret-access-key", true)]);
    assert!(rules(&aws).is_empty(), "never alone");
    // A 40-char hex git SHA near an id is still a git SHA.
    let sha = format!("{akia}\n{}", "0123456789abcdef0123456789abcdef01234567");
    assert!(!rules(&sha).iter().any(|&(id, _)| id == "aws-secret-access-key"), "{sha:?}");
    // Far in both lines and bytes is not near.
    let far = format!("{akia}\n{}{aws}", "y = 1\n".repeat(4) + &"y".repeat(600));
    assert!(!rules(&far).iter().any(|&(id, _)| id == "aws-secret-access-key"), "far from the id");

    // A quoted phrase after a password key is reported; the same phrase in code is not.
    assert_eq!(rules("password = \"correct horse battery\""), vec![("keyword:password", true)]);
    assert!(rules("let password = \"correct horse battery\";").is_empty());
}
