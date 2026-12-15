//! Runs `examples/vault.rs`, which holds the root README sample.

/// `CARGO_BIN_EXE_vault` is set for binaries, not always for examples.
fn example_bin() -> String {
    std::env::var("CARGO_BIN_EXE_vault").unwrap_or_else(|_| {
        let target = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".into());
        format!("{target}/debug/examples/vault")
    })
}

#[test]
fn the_readme_example_runs() {
    let out = std::process::Command::new(example_bin()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("alias: <S1>") && text.contains("resolved: postgres://app:s3cret@db.internal/prod"), "{text}");
}
