//! Runs `examples/detect.rs`, which holds the root README sample.

use vb_detect::KnownSecrets;

/// `CARGO_BIN_EXE_detect` is set for binaries, not always for examples.
fn example_bin() -> String {
    std::env::var("CARGO_BIN_EXE_detect").unwrap_or_else(|_| {
        let target = match std::env::var("CARGO_TARGET_DIR") {
            Ok(dir) => std::path::PathBuf::from(dir),
            // Tests run with the crate folder as the working directory.
            Err(_) => std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"),
        };
        target.join("debug/examples/detect").display().to_string()
    })
}

#[test]
fn the_readme_example_runs() {
    let out = std::process::Command::new(example_bin()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("confidence 1.00"), "{text}");
}

#[test]
fn a_short_secret_error_is_a_normal_error() {
    let err: Box<dyn std::error::Error> = KnownSecrets::new().add("PIN", "env", "1234").unwrap_err().into();
    assert!(err.to_string().contains("cannot be indexed"));
}
