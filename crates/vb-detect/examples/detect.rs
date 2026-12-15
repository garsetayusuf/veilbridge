//! Runnable sample from the root README; `tests/readme_example.rs` runs it.

use vb_detect::{DetectionKind, Engine, KnownSecrets};

fn main() -> Result<(), Box<dyn std::error::Error>> {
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
