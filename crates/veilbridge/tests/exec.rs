//! `veilbridge exec`: the broker restores a session alias only inside the child
//! process, and its output comes back sanitized.

#![cfg(unix)]

mod common;

use common::{KEY, run, setup, text};

#[test]
fn exec_restores_the_value_inside_the_command_and_sanitizes_its_output() {
    let (_dir, home, _daemon) = setup();
    // Mint <S1> for session s1.
    let clean = run(&home, &["sanitize", "--session", "s1"], KEY);
    assert!(text(&clean).contains("<S1>"), "{}", text(&clean));

    // The child receives the real value: `test` compares it equal (via /bin/sh, as
    // macOS has no /usr/bin/test).
    let probe = run(&home, &["exec", "--session", "s1", "--", "/bin/sh", "-c", "test \"$1\" = \"$2\"", "sh", "<S1>", KEY], "");
    assert_eq!(probe.status.code(), Some(0), "{}", text(&probe));

    // Echoing it back returns the placeholder, never the value.
    let echo = run(&home, &["exec", "--session", "s1", "--", "/bin/sh", "-c", "echo <S1>"], "");
    assert_eq!(echo.status.code(), Some(0), "{}", text(&echo));
    let out = String::from_utf8_lossy(&echo.stdout).to_string();
    assert!(out.contains("<S1>") && !out.contains(KEY), "{out}");
}

#[test]
fn exec_refuses_another_sessions_alias_and_runs_nothing() {
    let (_dir, home, _daemon) = setup();
    let clean = run(&home, &["sanitize", "--session", "s1"], KEY);
    assert!(text(&clean).contains("<S1>"));
    let marker = home.join("must-not-exist");
    let script = format!("touch {} # <S1>", marker.display());
    let refused = run(&home, &["exec", "--session", "other", "--", "/bin/sh", "-c", &script], "");
    assert_eq!(refused.status.code(), Some(2), "{}", text(&refused));
    assert!(!marker.exists(), "the command ran despite the refusal");
}
