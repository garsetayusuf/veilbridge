//! The code sample in the root README, run as a test so it cannot rot.

use vb_detect::{DetectionKind, Engine, KnownSecrets};

#[test]
fn readme_example() -> Result<(), Box<dyn std::error::Error>> {
    let mut known = KnownSecrets::new();
    known.add("OPENAI_API_KEY", ".env", "sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP")?;
    let engine = Engine::new(known);

    let text = b"curl -H 'Authorization: Bearer sk-proj-Zx81KqL0aV3mN7pRt92BcDeF45gHiJkLmNoP' ...";
    let found = engine.scan(text);
    for d in &found {
        println!("bytes {}..{}: {:?} (confidence {:.2})", d.start, d.end, d.kind, d.confidence);
    }
    assert_eq!(found.len(), 1);
    assert!(matches!(found[0].kind, DetectionKind::Known { .. }));
    assert_eq!(found[0].confidence, 1.0);
    Ok(())
}

#[test]
fn a_short_secret_error_is_a_normal_error() {
    let err: Box<dyn std::error::Error> = KnownSecrets::new().add("PIN", "env", "1234").unwrap_err().into();
    assert!(err.to_string().contains("cannot be indexed"));
}
